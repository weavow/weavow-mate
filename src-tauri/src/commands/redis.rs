//! Redis 可视化客户端与内置 CLI Tauri 2 IPC 薄适配层（`redis_*`）。

use secrecy::SecretString;
use tauri::State;
use wa_core::IpcError;
use wa_redis::{
    RedisCommandResult, RedisKeyMutation, RedisKeyValue, RedisScanPage, RedisSessionInfo,
};

use crate::state::AppState;

/// 打开 Redis 会话（支持直连、TLS、ACL 与 SSH 隧道）。
#[tauri::command]
pub async fn redis_session_open(
    state: State<'_, AppState>,
    connection_id: String,
    db_index: Option<u32>,
    one_time_secret: Option<String>,
) -> Result<RedisSessionInfo, IpcError> {
    let secret = one_time_secret
        .filter(|s| !s.is_empty())
        .map(SecretString::from);
    state
        .redis_engine
        .open_session(&connection_id, db_index, secret)
        .await
        .map_err(IpcError::from)
}

/// 关闭指定 Redis 会话并释放关联 SSH 隧道。
#[tauri::command]
pub async fn redis_session_close(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), IpcError> {
    state
        .redis_engine
        .close_session(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 切换当前 Redis 会话的逻辑库编号（0~15）并刷新 `DBSIZE`。
#[tauri::command]
pub async fn redis_select_db(
    state: State<'_, AppState>,
    session_id: String,
    db_index: u32,
) -> Result<RedisSessionInfo, IpcError> {
    state
        .redis_engine
        .select_db(&session_id, db_index)
        .await
        .map_err(IpcError::from)
}

/// 基于 `SCAN` 渐进扫描 Key 并按分隔符聚合成命名空间树。
#[tauri::command]
pub async fn redis_scan_keys(
    state: State<'_, AppState>,
    session_id: String,
    pattern: Option<String>,
    cursor: Option<String>,
    count: Option<usize>,
    delimiter: Option<String>,
) -> Result<RedisScanPage, IpcError> {
    state
        .redis_engine
        .scan_keys(
            &session_id,
            pattern.as_deref().unwrap_or("*"),
            cursor.as_deref().unwrap_or("0"),
            count.unwrap_or(200),
            delimiter.as_deref(),
        )
        .await
        .map_err(IpcError::from)
}

/// 获取单个 Key 的类型、TTL、底层编码与分页值内容。
#[tauri::command]
pub async fn redis_key_get(
    state: State<'_, AppState>,
    session_id: String,
    key: String,
    cursor: Option<String>,
    count: Option<usize>,
) -> Result<RedisKeyValue, IpcError> {
    state
        .redis_engine
        .get_key_value(&session_id, &key, cursor.as_deref(), count.unwrap_or(100))
        .await
        .map_err(IpcError::from)
}

/// 执行结构化 Key 写操作（新增/编辑/TTL/重命名/删除，内置只读与 `PROD` 护栏）。
#[tauri::command]
pub async fn redis_key_mutate(
    state: State<'_, AppState>,
    session_id: String,
    key: String,
    mutation: RedisKeyMutation,
    confirm_token: Option<String>,
) -> Result<(), IpcError> {
    let settings = state.storage.get_settings().await.map_err(IpcError::from)?;
    state
        .redis_engine
        .mutate_key(
            &session_id,
            &key,
            mutation,
            confirm_token,
            settings.prod_safety_guard,
        )
        .await
        .map_err(IpcError::from)
}

/// 在内置 CLI 中执行原生 Redis 命令（内置只读与 `PROD` 高危命令护栏）。
#[tauri::command]
pub async fn redis_command_execute(
    state: State<'_, AppState>,
    session_id: String,
    command_line: String,
    confirm_token: Option<String>,
) -> Result<RedisCommandResult, IpcError> {
    let settings = state.storage.get_settings().await.map_err(IpcError::from)?;
    state
        .redis_engine
        .execute_command(
            &session_id,
            &command_line,
            confirm_token,
            settings.prod_safety_guard,
        )
        .await
        .map_err(IpcError::from)
}
