//! 关系型数据库客户端（MySQL / PostgreSQL）Tauri 2 IPC 薄适配层（`db_*`）。

use std::path::Path;

use secrecy::SecretString;
use tauri::State;
use wa_core::{IpcError, QueryHistoryItem};
use wa_db::{
    DbExportFormat, DbExportResult, DbMetadataNode, DbMetadataScope, DbMetadataTarget,
    DbQueryResult, DbSessionInfo,
};

use crate::state::AppState;

/// 打开 MySQL / PostgreSQL 连接会话（支持 SSH 隧道与可选一次性密码）。
#[tauri::command]
pub async fn db_session_open(
    state: State<'_, AppState>,
    connection_id: String,
    one_time_secret: Option<String>,
) -> Result<DbSessionInfo, IpcError> {
    let secret = one_time_secret
        .filter(|s| !s.is_empty())
        .map(SecretString::from);
    state
        .db_engine
        .open_session(&connection_id, secret)
        .await
        .map_err(IpcError::from)
}

/// 关闭指定数据库连接会话并释放连接池与关联 SSH 隧道。
#[tauri::command]
pub async fn db_session_close(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), IpcError> {
    state
        .db_engine
        .close_session(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 懒加载库 / Schema / 表 / 列 / 索引 / 建表 DDL 元数据。
#[tauri::command]
pub async fn db_metadata_list(
    state: State<'_, AppState>,
    session_id: String,
    scope: DbMetadataScope,
    target: Option<DbMetadataTarget>,
) -> Result<Vec<DbMetadataNode>, IpcError> {
    state
        .db_engine
        .list_metadata(&session_id, scope, target.unwrap_or_default())
        .await
        .map_err(IpcError::from)
}

/// 执行 SQL 语句（自动读取全局安全护栏与默认行上限/超时设置）。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn db_query_execute(
    state: State<'_, AppState>,
    session_id: String,
    database: Option<String>,
    sql: String,
    limit: Option<usize>,
    timeout_ms: Option<u64>,
    confirm_token: Option<String>,
) -> Result<DbQueryResult, IpcError> {
    let settings = state.storage.get_settings().await.map_err(IpcError::from)?;
    state
        .db_engine
        .execute_query(
            &session_id,
            database,
            &sql,
            limit,
            timeout_ms,
            confirm_token,
            settings.prod_safety_guard,
            settings.db_default_row_limit as usize,
            settings.db_query_timeout_ms,
        )
        .await
        .map_err(IpcError::from)
}

/// 主动取消运行中 SQL 查询（PostgreSQL `CancelToken` / MySQL `KILL QUERY`）。
#[tauri::command]
pub async fn db_query_cancel(
    state: State<'_, AppState>,
    session_id: String,
    query_id: String,
) -> Result<(), IpcError> {
    state
        .db_engine
        .cancel_query(&session_id, &query_id)
        .await
        .map_err(IpcError::from)
}

/// 将指定查询结果导出至本地文件（CSV / JSON / SQL INSERT）。
#[tauri::command]
pub async fn db_result_export(
    state: State<'_, AppState>,
    session_id: String,
    query_id: String,
    format: DbExportFormat,
    target_path: String,
    table_hint: Option<String>,
) -> Result<DbExportResult, IpcError> {
    state
        .db_engine
        .export_result(
            &session_id,
            &query_id,
            format,
            Path::new(&target_path),
            table_hint,
        )
        .await
        .map_err(IpcError::from)
}

/// 查询本地脱敏 SQL 执行历史。
#[tauri::command]
pub async fn db_history_list(
    state: State<'_, AppState>,
    connection_id: Option<String>,
    keyword: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<QueryHistoryItem>, IpcError> {
    state
        .db_engine
        .list_history(connection_id, keyword, limit.unwrap_or(100))
        .await
        .map_err(IpcError::from)
}
