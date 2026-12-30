//! 高频开发小工具箱 IPC Commands（`devtools_*`，100% 本地离线纯计算）。
//!
//! 严禁在日志中打印用户输入的 JWT、密钥或文本正文。

use wa_core::{AppError, ErrorCode, IpcError};
use wa_devtools::{
    convert_timestamp, diff_text, generate_hash_or_id, inspect_jwt, test_regex, transform_codec,
    CodecKind, CodecMode, CodecResult, HashAlgorithm, HashOrIdMode, HashOrIdResult,
    JwtInspectResult, RegexTestResult, TextDiffResult, TimestampResult, TimestampUnit,
};

/// 时间戳与多时区日期互转。
#[tauri::command]
pub async fn devtools_timestamp_convert(
    input: String,
    timezone: Option<String>,
    unit: Option<TimestampUnit>,
) -> Result<TimestampResult, IpcError> {
    run_blocking(move || convert_timestamp(&input, timezone.as_deref(), unit.unwrap_or_default()))
        .await
}

/// Base64 / Base64URL / URL / Unicode / Hex 本地编解码。
#[tauri::command]
pub async fn devtools_codec_transform(
    kind: CodecKind,
    mode: CodecMode,
    input: String,
) -> Result<CodecResult, IpcError> {
    run_blocking(move || transform_codec(kind, mode, &input)).await
}

/// JWT 本地结构解析与可选 HS256 / HS384 / HS512 验签。
#[tauri::command]
pub async fn devtools_jwt_inspect(
    token: String,
    verify_secret: Option<String>,
) -> Result<JwtInspectResult, IpcError> {
    run_blocking(move || inspect_jwt(&token, verify_secret.as_deref())).await
}

/// 线性时间正则表达式测试、捕获组提取与可选替换预览。
#[tauri::command]
pub async fn devtools_regex_test(
    pattern: String,
    flags: Option<String>,
    text: String,
    replacement: Option<String>,
) -> Result<RegexTestResult, IpcError> {
    let eff_flags = flags.unwrap_or_default();
    run_blocking(move || test_regex(&pattern, &eff_flags, &text, replacement.as_deref())).await
}

/// Hash（MD5/SHA1/SHA256/384/512）、HMAC 与批量 UUID/ULID 生成。
#[tauri::command]
pub async fn devtools_hash_and_id(
    mode: HashOrIdMode,
    algorithm: Option<HashAlgorithm>,
    input: Option<String>,
    key: Option<String>,
    count: Option<usize>,
) -> Result<HashOrIdResult, IpcError> {
    run_blocking(move || {
        generate_hash_or_id(mode, algorithm, input.as_deref(), key.as_deref(), count)
    })
    .await
}

/// 行级双栏文本 Diff。
#[tauri::command]
pub async fn devtools_text_diff(
    left: String,
    right: String,
    ignore_whitespace: Option<bool>,
    ignore_case: Option<bool>,
) -> Result<TextDiffResult, IpcError> {
    let ws = ignore_whitespace.unwrap_or(false);
    let ic = ignore_case.unwrap_or(false);
    run_blocking(move || Ok(diff_text(&left, &right, ws, ic))).await
}

async fn run_blocking<F, T>(f: F) -> Result<T, IpcError>
where
    F: FnOnce() -> wa_core::AppResult<T> + Send + 'static,
    T: Send + 'static,
{
    let joined = tokio::task::spawn_blocking(f).await.map_err(|err| {
        IpcError::from(AppError::new(
            ErrorCode::WaInternalTaskPanicked,
            format!("小工具计算线程异常中止：{err}"),
        ))
    })?;
    joined.map_err(IpcError::from)
}
