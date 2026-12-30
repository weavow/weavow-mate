//! 应用启动、设置、前端异常上报与脱敏诊断导出 IPC Commands（`app_*`）。

use std::path::Path;

use tauri::State;
use tracing::{error, warn};
use wa_core::{
    redact_sensitive_text, AppSettings, AppSettingsPatch, BootstrapSnapshot, ExportFileResult,
    IpcError,
};

use crate::logging::export_sanitized_diagnostics;
use crate::state::AppState;

/// 前端启动时一次性获取应用元信息、设置、工作区布局、分组、脱敏连接列表与常用片段。
#[tauri::command]
pub async fn app_bootstrap(state: State<'_, AppState>) -> Result<BootstrapSnapshot, IpcError> {
    let settings = state.storage.get_settings().await?;
    let workspace = state
        .storage
        .get_startup_workspace_layout(settings.restore_tabs_on_launch)
        .await?;
    let groups = state.storage.list_groups(None).await?;
    let connections = state.storage.list_connections(None, None, None).await?;
    let snippets = state.storage.list_snippets(None, None).await?;

    Ok(BootstrapSnapshot {
        app_version: state.app_version.clone(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        data_dir: state.paths.data_dir.display().to_string(),
        log_dir: state.paths.log_dir.display().to_string(),
        settings,
        workspace,
        groups,
        connections,
        snippets,
    })
}

/// 读取当前全局应用设置。
#[tauri::command]
pub async fn app_settings_get(state: State<'_, AppState>) -> Result<AppSettings, IpcError> {
    state.storage.get_settings().await.map_err(IpcError::from)
}

/// 校验并局部更新全局应用设置。
#[tauri::command]
pub async fn app_settings_update(
    state: State<'_, AppState>,
    patch: AppSettingsPatch,
) -> Result<AppSettings, IpcError> {
    state
        .storage
        .update_settings(patch)
        .await
        .map_err(IpcError::from)
}

/// 导出经过脱敏处理的本地运行日志与环境诊断包。
#[tauri::command]
pub async fn app_diagnostics_export(
    state: State<'_, AppState>,
    target_path: String,
) -> Result<ExportFileResult, IpcError> {
    export_sanitized_diagnostics(
        &state.paths.log_dir,
        Path::new(&target_path),
        &state.app_version,
    )
    .await
    .map_err(IpcError::from)
}

/// 接收前端 ErrorBoundary 或未捕获异常摘要并写入统一脱敏日志。
#[tauri::command]
pub async fn app_log_frontend_error(
    level: String,
    module: String,
    message: String,
    stack: Option<String>,
) -> Result<(), IpcError> {
    let safe_msg = redact_sensitive_text(&message);
    let safe_stack = stack.as_deref().map(redact_sensitive_text);
    if level.eq_ignore_ascii_case("warn") {
        warn!(
            source = "frontend",
            module = %module,
            message = %safe_msg,
            stack = ?safe_stack,
            "前端上报告警"
        );
    } else {
        error!(
            source = "frontend",
            module = %module,
            message = %safe_msg,
            stack = ?safe_stack,
            "前端上报未捕获异常"
        );
    }
    Ok(())
}
