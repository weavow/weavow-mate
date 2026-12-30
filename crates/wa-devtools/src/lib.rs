//! `wa-devtools` 是高频开发小工具箱引擎（Level 1，100% 本地离线纯计算）。
//!
//! 严禁依赖 `tauri`。涵盖时间戳、编解码、JWT 解析验签、线性时间正则测试、
//! Hash/HMAC/UUID/ULID 生成与双栏文本 Diff 六大工具。

#![forbid(unsafe_code)]

pub mod codec;
pub mod hash_id;
pub mod jwt;
pub mod regex_tool;
pub mod text_diff;
pub mod timestamp;

use async_trait::async_trait;
use wa_core::SessionLifecycle;

pub use codec::{transform_codec, CodecKind, CodecMode, CodecResult};
pub use hash_id::{generate_hash_or_id, HashAlgorithm, HashOrIdMode, HashOrIdResult};
pub use jwt::{inspect_jwt, JwtInspectResult, JwtSignatureStatus, JwtTimeStatus};
pub use regex_tool::{test_regex, RegexCaptureGroup, RegexMatchItem, RegexTestResult};
pub use text_diff::{diff_text, TextDiffKind, TextDiffLine, TextDiffResult};
pub use timestamp::{convert_timestamp, TimestampResult, TimestampUnit};

/// 开发小工具引擎管理器（无状态纯计算，实现统一生命周期接口）。
#[derive(Default)]
pub struct DevToolsManager;

impl DevToolsManager {
    /// 创建小工具引擎管理器。
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl SessionLifecycle for DevToolsManager {
    fn module_name(&self) -> &'static str {
        "devtools"
    }

    fn active_count(&self) -> usize {
        0
    }

    async fn shutdown_all(&self) {}
}
