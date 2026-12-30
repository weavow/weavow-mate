//! 工作台布局持久化与常用片段管理 IPC Commands（`workspace_*`）。

use tauri::State;
use wa_core::{IpcError, ModuleId, SaveSnippetInput, SavedSnippet, WorkspaceLayout};

use crate::state::AppState;

/// 保存当前工作台激活模块、侧栏宽度与静态标签页布局。
#[tauri::command]
pub async fn workspace_layout_save(
    state: State<'_, AppState>,
    layout: WorkspaceLayout,
) -> Result<(), IpcError> {
    state
        .storage
        .save_workspace_layout(layout)
        .await
        .map_err(IpcError::from)
}

/// 查询常用片段列表（支持按模块与搜索关键词筛选）。
#[tauri::command]
pub async fn workspace_snippet_list(
    state: State<'_, AppState>,
    module: Option<ModuleId>,
    query: Option<String>,
) -> Result<Vec<SavedSnippet>, IpcError> {
    state
        .storage
        .list_snippets(module, query)
        .await
        .map_err(IpcError::from)
}

/// 新增或更新常用片段。
#[tauri::command]
pub async fn workspace_snippet_save(
    state: State<'_, AppState>,
    snippet: SaveSnippetInput,
) -> Result<SavedSnippet, IpcError> {
    state
        .storage
        .save_snippet(snippet)
        .await
        .map_err(IpcError::from)
}

/// 删除指定常用片段。
#[tauri::command]
pub async fn workspace_snippet_delete(
    state: State<'_, AppState>,
    snippet_id: String,
) -> Result<(), IpcError> {
    state
        .storage
        .delete_snippet(snippet_id)
        .await
        .map_err(IpcError::from)
}
