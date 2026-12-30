//! 结构化脱敏滚动日志初始化、过期清理、全局 Panic Hook 与脱敏诊断导出。

use std::env;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use tracing::{error, info, warn};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};
use wa_core::{now_ms, redact_sensitive_text, AppError, AppResult, ErrorCode, ExportFileResult};

/// 日志文件前缀，落盘为 `weavow-mate.YYYY-MM-DD.log`。
const LOG_FILE_PREFIX: &str = "weavow-mate";

/// 初始化按天滚动文件日志与开发态终端输出，返回需在主进程生命周期内持有的 `WorkerGuard`。
pub fn init_logging(log_dir: &Path, retention_days: u8) -> AppResult<WorkerGuard> {
    fs::create_dir_all(log_dir).map_err(|err| {
        AppError::new(
            ErrorCode::WaFsIoError,
            format!("创建日志目录失败（{}）：{err}", log_dir.display()),
        )
    })?;

    cleanup_expired_logs(log_dir, retention_days);

    let file_appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix("log")
        .build(log_dir)
        .map_err(|err| AppError::internal(format!("初始化滚动日志写入器失败：{err}")))?;

    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let default_level = if cfg!(debug_assertions) {
        "debug,tao=warn,wry=warn"
    } else {
        "info,tao=warn,wry=warn"
    };
    let level_spec = env::var("WEAVOW_LOG_LEVEL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default_level.to_string());

    let env_filter =
        EnvFilter::try_new(&level_spec).unwrap_or_else(|_| EnvFilter::new(default_level));

    let file_layer = fmt::layer()
        .json()
        .with_writer(non_blocking)
        .with_current_span(true)
        .with_span_list(false);

    let stderr_layer = fmt::layer()
        .compact()
        .with_target(true)
        .with_writer(std::io::stderr);

    let _ = tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init();

    install_panic_hook();
    info!(
        module = "shell",
        log_dir = %log_dir.display(),
        retention_days = retention_days,
        "日志系统与 Panic Hook 初始化完成"
    );

    Ok(guard)
}

/// 注册全局 Panic Hook，将脱敏后的崩溃位置记录至本地滚动日志。
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let location = panic_info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let raw_msg = panic_info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| {
                panic_info
                    .payload()
                    .downcast_ref::<String>()
                    .map(String::as_str)
            })
            .unwrap_or("non-string panic payload");
        let safe_msg = redact_sensitive_text(raw_msg);
        let thread_name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();

        error!(
            module = "shell",
            thread = %thread_name,
            location = %location,
            error_code = "WA_INTERNAL_TASK_PANICKED",
            message = %safe_msg,
            "捕获到未处理 Panic"
        );
        previous(panic_info);
    }));
}

/// 清理超过保留天数的历史滚动日志。
fn cleanup_expired_logs(log_dir: &Path, retention_days: u8) {
    let max_age = Duration::from_secs(u64::from(retention_days.max(1)) * 86_400);
    let now = SystemTime::now();

    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with(LOG_FILE_PREFIX) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if let Ok(age) = now.duration_since(modified) {
            if age > max_age {
                if let Err(err) = fs::remove_file(&path) {
                    warn!(
                        module = "shell",
                        file = %path.display(),
                        error = %err,
                        "清理过期滚动日志失败"
                    );
                }
            }
        }
    }
}

/// 导出经过二次脱敏的诊断信息与近期运行日志，便于排障且严禁泄漏敏感凭据。
pub async fn export_sanitized_diagnostics(
    log_dir: &Path,
    target_path: &Path,
    app_version: &str,
) -> AppResult<ExportFileResult> {
    let log_dir_owned = log_dir.to_path_buf();
    let target_owned = target_path.to_path_buf();
    let version_owned = app_version.to_string();

    tokio::task::spawn_blocking(move || -> AppResult<ExportFileResult> {
        let mut files: Vec<std::path::PathBuf> = fs::read_dir(&log_dir_owned)
            .map_err(|err| {
                AppError::new(ErrorCode::WaFsIoError, format!("读取日志目录失败：{err}"))
            })?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(LOG_FILE_PREFIX))
            })
            .collect();
        files.sort();

        // 仅汇总最近 3 个日志文件，并逐行再次脱敏防止任何敏感信息外泄。
        let recent_files: Vec<_> = files.into_iter().rev().take(3).collect();
        let mut sections = Vec::new();
        for file_path in &recent_files {
            if let Ok(raw) = fs::read_to_string(file_path) {
                let tail_lines: Vec<String> = raw
                    .lines()
                    .rev()
                    .take(500)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(redact_sensitive_text)
                    .collect();
                sections.push(serde_json::json!({
                    "file": file_path.file_name().and_then(|n| n.to_str()).unwrap_or("unknown"),
                    "lineCount": tail_lines.len(),
                    "lines": tail_lines,
                }));
            }
        }

        let bundle = serde_json::json!({
            "app": "Weavow Mate",
            "version": version_owned,
            "platform": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            "exportedAtMs": now_ms(),
            "sanitized": true,
            "logFiles": sections,
        });

        let content = serde_json::to_string_pretty(&bundle)
            .map_err(|err| AppError::internal(format!("序列化诊断包失败：{err}")))?;

        if let Some(parent) = target_owned.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                AppError::new(
                    ErrorCode::WaFsIoError,
                    format!("创建诊断导出目录失败：{err}"),
                )
            })?;
        }
        fs::write(&target_owned, content.as_bytes()).map_err(|err| {
            AppError::new(ErrorCode::WaFsIoError, format!("写入诊断包失败：{err}"))
        })?;

        Ok(ExportFileResult {
            file_path: target_owned.display().to_string(),
            count: recent_files.len(),
            size_bytes: content.len() as u64,
        })
    })
    .await
    .map_err(|err| {
        AppError::new(
            ErrorCode::WaInternalTaskPanicked,
            format!("导出诊断包任务异常：{err}"),
        )
    })?
}
