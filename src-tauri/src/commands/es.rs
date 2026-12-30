//! Elasticsearch 可视化与 REST / DSL 控制台 Tauri 2 IPC 薄适配层（`es_*`）。

use secrecy::SecretString;
use tauri::State;
use wa_core::{IpcError, QueryHistoryItem};
use wa_es::{
    EsClusterOverview, EsIndexAction, EsIndexDetail, EsIndexSummary, EsRestResponse, EsSessionInfo,
};

use crate::state::AppState;

/// 打开 Elasticsearch 会话（支持 HTTP/HTTPS、SSH 隧道与可选一次性密钥）。
#[tauri::command]
pub async fn es_session_open(
    state: State<'_, AppState>,
    connection_id: String,
    one_time_secret: Option<String>,
) -> Result<EsSessionInfo, IpcError> {
    let secret = one_time_secret
        .filter(|s| !s.is_empty())
        .map(SecretString::from);
    state
        .es_engine
        .open_session(&connection_id, secret)
        .await
        .map_err(IpcError::from)
}

/// 关闭指定 Elasticsearch 会话并释放关联 SSH 隧道。
#[tauri::command]
pub async fn es_session_close(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), IpcError> {
    state
        .es_engine
        .close_session(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 获取集群健康概览与节点列表。
#[tauri::command]
pub async fn es_cluster_overview(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<EsClusterOverview, IpcError> {
    state
        .es_engine
        .get_overview(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 列出集群内全部索引与别名摘要。
#[tauri::command]
pub async fn es_indices_list(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<EsIndexSummary>, IpcError> {
    state
        .es_engine
        .list_indices(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 读取单个索引的 Mapping / Settings / Aliases 与提取字段清单。
#[tauri::command]
pub async fn es_index_detail(
    state: State<'_, AppState>,
    session_id: String,
    index: String,
) -> Result<EsIndexDetail, IpcError> {
    state
        .es_engine
        .get_index_detail(&session_id, &index)
        .await
        .map_err(IpcError::from)
}

/// 执行索引生命周期操作（打开 / 关闭 / 刷新 / 刷盘 / 删除，受只读与 `PROD` 护栏保护）。
#[tauri::command]
pub async fn es_index_action(
    state: State<'_, AppState>,
    session_id: String,
    index: String,
    action: EsIndexAction,
    confirm_token: Option<String>,
) -> Result<EsRestResponse, IpcError> {
    let settings = state.storage.get_settings().await.map_err(IpcError::from)?;
    state
        .es_engine
        .index_action(
            &session_id,
            &index,
            action,
            confirm_token,
            settings.prod_safety_guard,
        )
        .await
        .map_err(IpcError::from)
}

/// 执行任意 Elasticsearch REST / DSL 命令（受只读与 `PROD` 护栏保护，自动记录脱敏历史）。
#[tauri::command]
pub async fn es_rest_execute(
    state: State<'_, AppState>,
    session_id: String,
    method: String,
    path: String,
    body: Option<String>,
    confirm_token: Option<String>,
    record_history: Option<bool>,
) -> Result<EsRestResponse, IpcError> {
    let settings = state.storage.get_settings().await.map_err(IpcError::from)?;
    state
        .es_engine
        .execute_rest(
            &session_id,
            &method,
            &path,
            body,
            confirm_token,
            settings.prod_safety_guard,
            record_history.unwrap_or(true),
        )
        .await
        .map_err(IpcError::from)
}

/// 查询本地脱敏 Elasticsearch REST / DSL 执行历史。
#[tauri::command]
pub async fn es_history_list(
    state: State<'_, AppState>,
    connection_id: Option<String>,
    keyword: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<QueryHistoryItem>, IpcError> {
    state
        .es_engine
        .list_history(connection_id, keyword, limit.unwrap_or(80))
        .await
        .map_err(IpcError::from)
}
