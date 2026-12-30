//! SSH 交互终端、Host Key 信任、本地端口转发与联动 SFTP IPC Commands（`ssh_*` / `sftp_*`）。
//!
//! 严禁在日志中打印终端输入字节流或用户一次性密码。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use secrecy::SecretString;
use tauri::ipc::Channel;
use tauri::State;
use wa_core::{AppError, IpcError, KnownHostRecord};
use wa_ssh::{
    PortForwardInfo, PortForwardRule, SftpDirListing, SftpFsMutation, SftpSessionInfo,
    SftpTextFile, SshOutputChunk, SshSessionInfo, TerminalOutputSink, TransferControlAction,
    TransferDirection, TransferProgress, TransferProgressSink,
};

use crate::state::AppState;

/// 将 `wa-ssh` 终端微批输出桥接至 Tauri 2 定向 `Channel`。
struct TauriTerminalSink(Channel<SshOutputChunk>);

impl TerminalOutputSink for TauriTerminalSink {
    fn send(&self, chunk: SshOutputChunk) {
        let _ = self.0.send(chunk);
    }
}

/// 将 `wa-ssh` SFTP 传输进度桥接至 Tauri 2 定向 `Channel`。
struct TauriTransferSink(Channel<TransferProgress>);

impl TransferProgressSink for TauriTransferSink {
    fn send(&self, progress: TransferProgress) {
        let _ = self.0.send(progress);
    }
}

/// 建立 SSH 连接（支持 ProxyJump 与严格 Host Key 校验）并启动 PTY 终端流。
#[tauri::command]
pub async fn ssh_session_open(
    state: State<'_, AppState>,
    connection_id: String,
    cols: u32,
    rows: u32,
    one_time_secret: Option<String>,
    on_output: Channel<SshOutputChunk>,
) -> Result<SshSessionInfo, IpcError> {
    let settings = state.storage.get_settings().await?;
    let secret = one_time_secret
        .filter(|s| !s.is_empty())
        .map(SecretString::from);
    let sink = Arc::new(TauriTerminalSink(on_output));

    state
        .ssh_engine
        .open_ssh_session(
            &connection_id,
            cols,
            rows,
            settings.strict_host_key_check,
            Duration::from_secs(15),
            secret,
            sink,
        )
        .await
        .map_err(IpcError::from)
}

/// 向活跃 SSH PTY 写入用户输入（Base64 编码字节）。
#[tauri::command]
pub async fn ssh_session_write(
    state: State<'_, AppState>,
    session_id: String,
    data_base64: String,
) -> Result<(), IpcError> {
    let bytes = STANDARD
        .decode(data_base64.as_bytes())
        .map_err(|_| IpcError::from(AppError::validation("终端输入 Base64 格式非法")))?;
    state
        .ssh_engine
        .write_ssh(&session_id, bytes)
        .await
        .map_err(IpcError::from)
}

/// 通知远端 PTY 调整终端行列尺寸。
#[tauri::command]
pub async fn ssh_session_resize(
    state: State<'_, AppState>,
    session_id: String,
    cols: u32,
    rows: u32,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .resize_ssh(&session_id, cols, rows)
        .await
        .map_err(IpcError::from)
}

/// 关闭指定 SSH 会话及其下挂载的显式端口转发。
#[tauri::command]
pub async fn ssh_session_close(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), IpcError> {
    state.ssh_engine.close_ssh_session(&session_id).await;
    Ok(())
}

/// 信任远端 SSH Host Key 指纹（`persist = true` 写入本地 SQLite `known_hosts`）。
#[tauri::command]
pub async fn ssh_host_key_trust(
    state: State<'_, AppState>,
    host: String,
    port: u16,
    algorithm: String,
    fingerprint_sha256: String,
    persist: bool,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .trust_host_key(&host, port, &algorithm, &fingerprint_sha256, persist)
        .await
        .map_err(IpcError::from)
}

/// 列出全部持久化信任的 SSH `known_hosts` 主机指纹。
#[tauri::command]
pub async fn ssh_known_hosts_list(
    state: State<'_, AppState>,
) -> Result<Vec<KnownHostRecord>, IpcError> {
    state
        .ssh_engine
        .list_known_hosts()
        .await
        .map_err(IpcError::from)
}

/// 删除指定 `known_hosts` 记录。
#[tauri::command]
pub async fn ssh_known_hosts_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .delete_known_host(&id)
        .await
        .map_err(IpcError::from)
}

/// 在活跃 SSH 会话上启动一条本地回环端口转发。
#[tauri::command]
pub async fn ssh_forward_start(
    state: State<'_, AppState>,
    session_id: String,
    rule: PortForwardRule,
) -> Result<PortForwardInfo, IpcError> {
    state
        .ssh_engine
        .start_port_forward(&session_id, rule)
        .await
        .map_err(IpcError::from)
}

/// 停止指定本地端口转发规则。
#[tauri::command]
pub async fn ssh_forward_stop(
    state: State<'_, AppState>,
    forward_id: String,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .stop_port_forward(&forward_id)
        .map_err(IpcError::from)
}

/// 列出指定 SSH 会话下所有运行中的端口转发规则。
#[tauri::command]
pub async fn ssh_forward_list(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<PortForwardInfo>, IpcError> {
    Ok(state.ssh_engine.list_port_forwards(&session_id))
}

/// 打开独立 SFTP 会话。
#[tauri::command]
pub async fn sftp_open(
    state: State<'_, AppState>,
    connection_id: String,
    one_time_secret: Option<String>,
) -> Result<SftpSessionInfo, IpcError> {
    let settings = state.storage.get_settings().await?;
    let secret = one_time_secret
        .filter(|s| !s.is_empty())
        .map(SecretString::from);

    state
        .ssh_engine
        .open_sftp_standalone(
            &connection_id,
            settings.strict_host_key_check,
            Duration::from_secs(15),
            secret,
        )
        .await
        .map_err(IpcError::from)
}

/// 从活跃 SSH 会话复用底层已认证连接开启 SFTP 子系统（免二次登录）。
#[tauri::command]
pub async fn sftp_open_from_ssh(
    state: State<'_, AppState>,
    ssh_session_id: String,
) -> Result<SftpSessionInfo, IpcError> {
    state
        .ssh_engine
        .open_sftp_from_ssh(&ssh_session_id)
        .await
        .map_err(IpcError::from)
}

/// 关闭指定 SFTP 会话。
#[tauri::command]
pub async fn sftp_close(
    state: State<'_, AppState>,
    sftp_session_id: String,
) -> Result<(), IpcError> {
    state.ssh_engine.close_sftp_session(&sftp_session_id).await;
    Ok(())
}

/// 列出远端目录内容。
#[tauri::command]
pub async fn sftp_list_dir(
    state: State<'_, AppState>,
    sftp_session_id: String,
    remote_path: String,
) -> Result<SftpDirListing, IpcError> {
    state
        .ssh_engine
        .sftp_list_dir(&sftp_session_id, &remote_path)
        .await
        .map_err(IpcError::from)
}

/// 执行远端 SFTP 文件系统变更（MKDIR / RENAME / DELETE / CHMOD）。
#[tauri::command]
pub async fn sftp_fs_mutate(
    state: State<'_, AppState>,
    sftp_session_id: String,
    mutation: SftpFsMutation,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .sftp_fs_mutate(&sftp_session_id, mutation)
        .await
        .map_err(IpcError::from)
}

/// 快捷读取远端小文本文件（受 2 MiB 上限保护）。
#[tauri::command]
pub async fn sftp_file_read_text(
    state: State<'_, AppState>,
    sftp_session_id: String,
    remote_path: String,
) -> Result<SftpTextFile, IpcError> {
    state
        .ssh_engine
        .sftp_read_text(&sftp_session_id, &remote_path)
        .await
        .map_err(IpcError::from)
}

/// 保存快捷编辑的远端小文本文件。
#[tauri::command]
pub async fn sftp_file_write_text(
    state: State<'_, AppState>,
    sftp_session_id: String,
    remote_path: String,
    content: String,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .sftp_write_text(&sftp_session_id, &remote_path, &content)
        .await
        .map_err(IpcError::from)
}

/// 启动分块上传或下载任务，并通过定向 `Channel` 推送实时进度与速率。
#[tauri::command]
pub async fn sftp_transfer_start(
    state: State<'_, AppState>,
    sftp_session_id: String,
    direction: TransferDirection,
    local_path: String,
    remote_path: String,
    on_progress: Channel<TransferProgress>,
) -> Result<String, IpcError> {
    let sink = Arc::new(TauriTransferSink(on_progress));
    state
        .ssh_engine
        .sftp_start_transfer(
            &sftp_session_id,
            direction,
            PathBuf::from(local_path),
            remote_path,
            sink,
        )
        .map_err(IpcError::from)
}

/// 暂停、继续或取消运行中的 SFTP 传输任务。
#[tauri::command]
pub async fn sftp_transfer_control(
    state: State<'_, AppState>,
    task_id: String,
    action: TransferControlAction,
) -> Result<(), IpcError> {
    state
        .ssh_engine
        .sftp_control_transfer(&task_id, action)
        .map_err(IpcError::from)
}
