//! JSON 格式化、大文件虚拟树索引、JSONPath 与结构化 Diff IPC Commands（`json_*`）。
//!
//! 所有解析、索引、查询与 Diff 均在 `tokio::task::spawn_blocking` 中执行，避免阻塞异步运行时与 UI 线程。

use std::path::PathBuf;
use std::sync::Arc;

use tauri::State;
use wa_core::{AppError, ErrorCode, IpcError};
use wa_json::{
    JsonDiffSummary, JsonDocumentMeta, JsonEngineManager, JsonFormatMode, JsonQueryMode,
    JsonQueryResult, JsonTextChunk, JsonTreeSlice, DEFAULT_MAX_OPEN_FILE_BYTES,
};

use crate::state::AppState;

/// 解析并索引文本 JSON，登记到 Rust 文档池。
#[tauri::command]
pub async fn json_document_open_text(
    state: State<'_, AppState>,
    content: String,
    tab_id: String,
) -> Result<JsonDocumentMeta, IpcError> {
    let settings = state.storage.get_settings().await?;
    let engine = Arc::clone(&state.json_engine);
    let threshold = settings.json_large_file_threshold_bytes;

    run_blocking(move || engine.open_text(content, tab_id, threshold)).await
}

/// 校验文件大小上限并流式索引本地 JSON 文件。
#[tauri::command]
pub async fn json_document_open_file(
    state: State<'_, AppState>,
    file_path: String,
    tab_id: String,
) -> Result<JsonDocumentMeta, IpcError> {
    let settings = state.storage.get_settings().await?;
    let engine = Arc::clone(&state.json_engine);
    let threshold = settings.json_large_file_threshold_bytes;
    let path = PathBuf::from(file_path);

    run_blocking(move || engine.open_file(&path, tab_id, threshold, DEFAULT_MAX_OPEN_FILE_BYTES))
        .await
}

/// 释放指定 JSON 文档的内存索引。
#[tauri::command]
pub async fn json_document_close(
    state: State<'_, AppState>,
    document_id: String,
) -> Result<(), IpcError> {
    state.json_engine.close_document(&document_id);
    Ok(())
}

/// 关闭标签页时同步释放该标签关联的 JSON 文档内存。
#[tauri::command]
pub async fn json_tab_close(state: State<'_, AppState>, tab_id: String) -> Result<(), IpcError> {
    state.json_engine.close_tab(&tab_id);
    Ok(())
}

/// 对已打开 JSON 文档执行格式化、压缩、键排序或转义（支持分页行窗口）。
#[tauri::command]
pub async fn json_format(
    state: State<'_, AppState>,
    document_id: String,
    mode: JsonFormatMode,
    indent: Option<u8>,
    sort_keys: Option<bool>,
    line_offset: Option<usize>,
    line_limit: Option<usize>,
) -> Result<JsonTextChunk, IpcError> {
    let engine = Arc::clone(&state.json_engine);
    let eff_indent = indent.unwrap_or(2);
    let eff_sort = sort_keys.unwrap_or(false);
    let offset = line_offset.unwrap_or(0);
    let limit = line_limit.unwrap_or(0);

    run_blocking(move || {
        engine.format_document(&document_id, mode, eff_indent, eff_sort, offset, limit)
    })
    .await
}

/// 对任意原始文本执行转义、去转义或快速美化/压缩。
#[tauri::command]
pub async fn json_transform_raw(
    raw_text: String,
    mode: JsonFormatMode,
    indent: Option<u8>,
    sort_keys: Option<bool>,
) -> Result<String, IpcError> {
    let eff_indent = indent.unwrap_or(2);
    let eff_sort = sort_keys.unwrap_or(false);

    run_blocking(move || {
        JsonEngineManager::transform_raw_text(&raw_text, mode, eff_indent, eff_sort)
    })
    .await
}

/// 按当前展开路径集合与视口偏移拉取虚拟树切片。
#[tauri::command]
pub async fn json_tree_slice(
    state: State<'_, AppState>,
    document_id: String,
    expanded_paths: Vec<String>,
    offset: usize,
    limit: usize,
) -> Result<JsonTreeSlice, IpcError> {
    let engine = Arc::clone(&state.json_engine);
    run_blocking(move || engine.tree_slice(&document_id, &expanded_paths, offset, limit)).await
}

/// 获取安全上限内全部可展开节点路径（用于一键展开）。
#[tauri::command]
pub async fn json_expandable_paths(
    state: State<'_, AppState>,
    document_id: String,
    max_count: Option<usize>,
) -> Result<Vec<String>, IpcError> {
    let engine = Arc::clone(&state.json_engine);
    let cap = max_count.unwrap_or(2000);
    run_blocking(move || engine.expandable_paths(&document_id, cap)).await
}

/// 在已打开 JSON 文档中执行关键词全文检索或 JSONPath 求值。
#[tauri::command]
pub async fn json_query(
    state: State<'_, AppState>,
    document_id: String,
    mode: JsonQueryMode,
    expression: String,
    limit: Option<usize>,
) -> Result<JsonQueryResult, IpcError> {
    let engine = Arc::clone(&state.json_engine);
    let cap = limit.unwrap_or(200);
    run_blocking(move || engine.query(&document_id, mode, &expression, cap)).await
}

/// 执行两份 JSON 文档或文本的结构化差异对比。
#[tauri::command]
pub async fn json_diff(
    state: State<'_, AppState>,
    left_document_id: Option<String>,
    left_text: Option<String>,
    right_document_id: Option<String>,
    right_text: Option<String>,
    ignore_key_order: Option<bool>,
) -> Result<JsonDiffSummary, IpcError> {
    let engine = Arc::clone(&state.json_engine);
    let ignore_order = ignore_key_order.unwrap_or(true);
    run_blocking(move || {
        engine.diff(
            left_document_id.as_deref(),
            left_text.as_deref(),
            right_document_id.as_deref(),
            right_text.as_deref(),
            ignore_order,
        )
    })
    .await
}

async fn run_blocking<F, T>(f: F) -> Result<T, IpcError>
where
    F: FnOnce() -> wa_core::AppResult<T> + Send + 'static,
    T: Send + 'static,
{
    let joined = tokio::task::spawn_blocking(f).await.map_err(|err| {
        IpcError::from(AppError::new(
            ErrorCode::WaInternalTaskPanicked,
            format!("JSON 计算线程异常中止：{err}"),
        ))
    })?;
    joined.map_err(IpcError::from)
}
