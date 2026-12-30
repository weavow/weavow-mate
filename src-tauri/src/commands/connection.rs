//! 连接分组、连接配置、连通性探活与钥匙串凭据管理 IPC Commands（`connection_*` / `secret_*`）。

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use secrecy::SecretString;
use tauri::State;
use tokio::net::TcpStream;
use wa_core::{
    validate_connection_input, AppError, ConnectionGroup, ConnectionKind, ConnectionProfile,
    ConnectionSummary, ConnectionTestResult, ErrorCode, ExportFileResult, GroupKind, IpcError,
    SaveConnectionInput, SaveGroupInput,
};

use crate::state::AppState;

/// 查询连接分组列表。
#[tauri::command]
pub async fn connection_group_list(
    state: State<'_, AppState>,
    kind: Option<GroupKind>,
) -> Result<Vec<ConnectionGroup>, IpcError> {
    state
        .storage
        .list_groups(kind)
        .await
        .map_err(IpcError::from)
}

/// 创建或更新连接分组。
#[tauri::command]
pub async fn connection_group_save(
    state: State<'_, AppState>,
    group: SaveGroupInput,
) -> Result<ConnectionGroup, IpcError> {
    state
        .storage
        .save_group(group)
        .await
        .map_err(IpcError::from)
}

/// 删除指定连接分组。
#[tauri::command]
pub async fn connection_group_delete(
    state: State<'_, AppState>,
    group_id: String,
) -> Result<(), IpcError> {
    state
        .storage
        .delete_group(group_id)
        .await
        .map_err(IpcError::from)
}

/// 查询脱敏连接摘要列表。
#[tauri::command]
pub async fn connection_list(
    state: State<'_, AppState>,
    kind: Option<ConnectionKind>,
    group_id: Option<String>,
    keyword: Option<String>,
) -> Result<Vec<ConnectionSummary>, IpcError> {
    state
        .storage
        .list_connections(kind, group_id, keyword)
        .await
        .map_err(IpcError::from)
}

/// 查询单个连接的非敏感详情（绝不返回密码明文）。
#[tauri::command]
pub async fn connection_get(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<ConnectionProfile, IpcError> {
    state
        .storage
        .get_connection(connection_id)
        .await
        .map_err(IpcError::from)
}

/// 保存连接元数据（SQLite）并单向写入非空敏感凭据至 macOS Keychain。
#[tauri::command]
pub async fn connection_save(
    state: State<'_, AppState>,
    profile: SaveConnectionInput,
    secrets: Option<BTreeMap<String, String>>,
) -> Result<ConnectionProfile, IpcError> {
    let secret_map: BTreeMap<String, SecretString> = secrets
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, val)| !val.is_empty())
        .map(|(k, v)| (k, SecretString::from(v)))
        .collect();

    state
        .storage
        .save_connection(profile, secret_map)
        .await
        .map_err(IpcError::from)
}

/// 删除指定连接及其关联的 macOS Keychain 凭据项。
#[tauri::command]
pub async fn connection_delete(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<(), IpcError> {
    state
        .storage
        .delete_connection(connection_id)
        .await
        .map_err(IpcError::from)
}

/// 测试连接目标主机端口的基础 TCP 连通性与往返延迟（M0 基线探活，M1b/M1c 升级为协议级握手）。
#[tauri::command]
pub async fn connection_test(
    state: State<'_, AppState>,
    profile: SaveConnectionInput,
    _secrets: Option<BTreeMap<String, String>>,
) -> Result<ConnectionTestResult, IpcError> {
    validate_connection_input(&profile)?;

    // 若配置了 SSH 隧道，M0 先探活上游跳板机端口可达性；M1b 起升级为完整隧道握手。
    let (target_host, target_port, via_tunnel) =
        if let Some(tunnel_id) = &profile.ssh_tunnel_connection_id {
            let ssh_conn = state.storage.get_connection(tunnel_id.clone()).await?;
            (ssh_conn.host, ssh_conn.port, true)
        } else {
            (profile.host.clone(), profile.port, false)
        };

    let addr = format!("{target_host}:{target_port}");
    let start = Instant::now();
    let timeout = Duration::from_secs(5);

    match tokio::time::timeout(timeout, TcpStream::connect(&addr)).await {
        Ok(Ok(stream)) => {
            drop(stream);
            let latency_ms = start.elapsed().as_millis() as u64;
            let summary = if via_tunnel {
                format!("SSH 隧道入口（{addr}）TCP 连通，延迟 {latency_ms}ms（协议级握手将在 M1 阶段启用）")
            } else {
                format!(
                    "目标地址（{addr}）TCP 连通，延迟 {latency_ms}ms（协议级握手将在 M1 阶段启用）"
                )
            };
            Ok(ConnectionTestResult {
                reachable: true,
                latency_ms,
                summary,
            })
        }
        Ok(Err(err)) => Err(AppError::new(
            ErrorCode::WaNetConnectFailed,
            format!("无法连接到 {addr}：{err}，请检查主机地址、端口或网络防火墙"),
        )
        .into()),
        Err(_) => Err(AppError::new(
            ErrorCode::WaOperationTimeout,
            format!("连接 {addr} 超时（5s），请确认网络可达或配置 SSH 隧道"),
        )
        .into()),
    }
}

/// 导出不含任何密码、私钥或 Keychain 密文的脱敏连接配置 JSON。
#[tauri::command]
pub async fn connection_export_sanitized(
    state: State<'_, AppState>,
    target_path: String,
    connection_ids: Option<Vec<String>>,
) -> Result<ExportFileResult, IpcError> {
    state
        .storage
        .export_sanitized_connections(Path::new(&target_path), connection_ids)
        .await
        .map_err(IpcError::from)
}

/// 显式删除指定 macOS Keychain 凭据条目。
#[tauri::command]
pub async fn secret_delete(state: State<'_, AppState>, secret_ref: String) -> Result<(), IpcError> {
    state
        .storage
        .delete_secret_ref(secret_ref)
        .await
        .map_err(IpcError::from)
}
