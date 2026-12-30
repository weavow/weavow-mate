//! `wa-core` 是 Weavow Mate 的纯领域基础契约层（Level 3）。
//!
//! 本 crate 严禁依赖 `tauri`、网络/数据库具体驱动或本地 I/O，仅承载：
//! - 统一领域模型与序列化 DTO（`model`）
//! - 稳定 `WA_*` 错误码、分类与 IPC 错误信封（`error`）
//! - 跨模块抽象 Trait（`SecretStore`、`TunnelProvider` 等，`traits`）
//! - 脱敏、路径防穿越与 `PROD` 环境安全护栏纯规则（`security`）

#![forbid(unsafe_code)]

pub mod error;
pub mod model;
pub mod security;
pub mod traits;

pub use error::{AppError, AppResult, ErrorCategory, ErrorCode, IpcError};
pub use model::*;
pub use security::{
    evaluate_es_safety, evaluate_kafka_safety, evaluate_redis_safety, evaluate_sql_safety,
    redact_sensitive_text, validate_connection_input, validate_safe_subpath, Redactor, RiskLevel,
    SafetyCheckResult, SafetyDecision,
};
pub use traits::{
    ConnectionLookup, KnownHostStore, QueryHistoryStore, SecretStore, SessionLifecycle,
    TunnelLease, TunnelProvider,
};
