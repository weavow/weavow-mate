//! 统一错误分类、稳定 `WA_*` 错误码与跨 IPC 错误信封。
//!
//! 严格对应 `_docs/reference/error-codes.md` 与 `_ai/conventions/rust/error-handling.md`。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// 全局错误分类枚举，决定前端交互提示与重试语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCategory {
    /// 参数、语法或表达式校验失败（不可重试）。
    ValidationError,
    /// 认证、Keychain 权限或主机指纹校验失败（不可重试）。
    AuthOrSecretError,
    /// 网络建连、TLS 或会话断开错误（可重试）。
    ConnectionError,
    /// 数据库查询、Redis 命令或远端 SFTP 协议报错（不可重试）。
    ProtocolOrQueryError,
    /// 本地 SQLite 或文件系统错误（不可重试）。
    FsOrStorageError,
    /// 只读模式或生产环境安全护栏拦截（需显式确认或解除只读）。
    SafetyBlocked,
    /// 操作被用户取消或超过超时阈值（可重试）。
    CanceledOrTimeout,
    /// 未预期内部错误或后台任务 Panic 捕获（不可重试）。
    InternalError,
}

/// 稳定业务错误码枚举（全量 `WA_*` 命名空间）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// 通用参数非法。
    WaValidationInvalidInput,
    /// JSON 语法解析失败。
    WaJsonSyntaxError,
    /// JSONPath 表达式非法。
    WaJsonPathInvalid,
    /// JSON 文件超过打开大小上限。
    WaJsonFileTooLarge,
    /// 正则表达式语法非法。
    WaDevtoolsInvalidRegex,
    /// 编解码或 JWT 格式非法。
    WaDevtoolsDecodeFailed,

    /// 系统钥匙串拒绝访问或已锁定。
    WaSecretStoreDenied,
    /// 关联凭据项在钥匙串中不存在。
    WaSecretNotFound,
    /// SSH 认证失败。
    WaSshAuthFailed,
    /// 首次连接未知主机指纹。
    WaSshHostKeyUntrusted,
    /// 远端主机指纹发生变更。
    WaSshHostKeyChanged,
    /// 数据库认证失败。
    WaDbAuthFailed,
    /// Redis 认证失败。
    WaRedisAuthFailed,
    /// Elasticsearch 认证或权限校验失败。
    WaEsAuthFailed,
    /// Kafka SASL 认证或权限校验失败。
    WaKafkaAuthFailed,

    /// 网络建连失败。
    WaNetConnectFailed,
    /// TLS 握手或证书校验失败。
    WaNetTlsHandshakeFailed,
    /// SSH 隧道建立或维持失败。
    WaSshTunnelFailed,
    /// 会话不存在或已关闭。
    WaSessionNotFound,
    /// 会话意外断开。
    WaSessionDisconnected,

    /// SQL 执行报错。
    WaDbQueryFailed,
    /// 未支持的数据库特殊列类型。
    WaDbUnsupportedType,
    /// Redis 服务端返回错误。
    WaRedisCommandFailed,
    /// SFTP 远端操作失败。
    WaSftpRemoteError,
    /// Elasticsearch 请求执行失败。
    WaEsRequestFailed,
    /// Kafka 协议或 Broker 返回错误。
    WaKafkaProtocolError,

    /// 本地 SQLite 读写或迁移失败。
    WaStorageDbError,
    /// 目标本地记录不存在。
    WaStorageNotFound,
    /// 本地文件系统读写失败。
    WaFsIoError,
    /// SFTP 拦截到路径穿越攻击。
    WaSftpPathTraversal,

    /// 数据库只读连接拦截写操作。
    WaDbReadonlyBlocked,
    /// 数据库生产高危语句护栏拦截。
    WaDbSafetyBlocked,
    /// Redis 只读连接拦截写命令。
    WaRedisReadonlyBlocked,
    /// Redis 生产高危命令护栏拦截。
    WaRedisSafetyBlocked,
    /// Elasticsearch 只读连接拦截写请求。
    WaEsReadonlyBlocked,
    /// Elasticsearch 生产高危请求护栏拦截。
    WaEsSafetyBlocked,
    /// Kafka 只读连接拦截写操作。
    WaKafkaReadonlyBlocked,
    /// Kafka 生产高危操作护栏拦截。
    WaKafkaSafetyBlocked,

    /// 操作被用户主动取消。
    WaOperationCanceled,
    /// 操作执行超时。
    WaOperationTimeout,

    /// 未预期内部错误。
    WaInternalUnexpected,
    /// 后台任务异常 Panic 已隔离捕获。
    WaInternalTaskPanicked,
}

impl ErrorCode {
    /// 返回该错误码所属的错误分类。
    pub const fn category(self) -> ErrorCategory {
        match self {
            Self::WaValidationInvalidInput
            | Self::WaJsonSyntaxError
            | Self::WaJsonPathInvalid
            | Self::WaJsonFileTooLarge
            | Self::WaDevtoolsInvalidRegex
            | Self::WaDevtoolsDecodeFailed => ErrorCategory::ValidationError,

            Self::WaSecretStoreDenied
            | Self::WaSecretNotFound
            | Self::WaSshAuthFailed
            | Self::WaSshHostKeyUntrusted
            | Self::WaSshHostKeyChanged
            | Self::WaDbAuthFailed
            | Self::WaRedisAuthFailed
            | Self::WaEsAuthFailed
            | Self::WaKafkaAuthFailed => ErrorCategory::AuthOrSecretError,

            Self::WaNetConnectFailed
            | Self::WaNetTlsHandshakeFailed
            | Self::WaSshTunnelFailed
            | Self::WaSessionNotFound
            | Self::WaSessionDisconnected => ErrorCategory::ConnectionError,

            Self::WaDbQueryFailed
            | Self::WaDbUnsupportedType
            | Self::WaRedisCommandFailed
            | Self::WaSftpRemoteError
            | Self::WaEsRequestFailed
            | Self::WaKafkaProtocolError => ErrorCategory::ProtocolOrQueryError,

            Self::WaStorageDbError
            | Self::WaStorageNotFound
            | Self::WaFsIoError
            | Self::WaSftpPathTraversal => ErrorCategory::FsOrStorageError,

            Self::WaDbReadonlyBlocked
            | Self::WaDbSafetyBlocked
            | Self::WaRedisReadonlyBlocked
            | Self::WaRedisSafetyBlocked
            | Self::WaEsReadonlyBlocked
            | Self::WaEsSafetyBlocked
            | Self::WaKafkaReadonlyBlocked
            | Self::WaKafkaSafetyBlocked => ErrorCategory::SafetyBlocked,

            Self::WaOperationCanceled | Self::WaOperationTimeout => {
                ErrorCategory::CanceledOrTimeout
            }

            Self::WaInternalUnexpected | Self::WaInternalTaskPanicked => {
                ErrorCategory::InternalError
            }
        }
    }

    /// 返回该错误码在默认语义下是否允许重试。
    pub const fn default_retryable(self) -> bool {
        matches!(
            self.category(),
            ErrorCategory::ConnectionError | ErrorCategory::CanceledOrTimeout
        )
    }
}

/// Rust 核心层统一领域错误类型。
#[derive(Debug, Error)]
#[error("[{code:?}] {message}")]
pub struct AppError {
    /// 稳定错误码。
    pub code: ErrorCode,
    /// 错误分类。
    pub category: ErrorCategory,
    /// 是否可重试。
    pub retryable: bool,
    /// 面向用户的脱敏中文提示文案。
    pub message: String,
    /// 可选结构化诊断附加信息（严禁包含明文凭据）。
    pub details: Option<Value>,
}

impl AppError {
    /// 按错误码与脱敏中文消息构造标准 `AppError`。
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            category: code.category(),
            retryable: code.default_retryable(),
            message: message.into(),
            details: None,
        }
    }

    /// 附加结构化诊断上下文（如行列号、风险评估摘要）。
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// 显式覆盖可重试标记。
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    /// 构造通用参数校验错误。
    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::WaValidationInvalidInput, message)
    }

    /// 构造本地记录不存在错误。
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::WaStorageNotFound, message)
    }

    /// 构造本地数据库错误。
    pub fn storage(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::WaStorageDbError, message)
    }

    /// 构造钥匙串访问被拒错误。
    pub fn secret_denied(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::WaSecretStoreDenied, message)
    }

    /// 构造内部异常错误。
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::WaInternalUnexpected, message)
    }
}

/// 核心统一返回结果别名。
pub type AppResult<T> = Result<T, AppError>;

/// 面向前端 Tauri IPC 的可序列化错误信封。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    /// 稳定 `WA_*` 错误码。
    pub code: ErrorCode,
    /// 顶层错误分类。
    pub category: ErrorCategory,
    /// 是否允许前端展示重试操作。
    pub retryable: bool,
    /// 面向用户的脱敏中文排障提示。
    pub message: String,
    /// 可选结构化扩展信息。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl From<AppError> for IpcError {
    fn from(value: AppError) -> Self {
        Self {
            code: value.code,
            category: value.category,
            retryable: value.retryable,
            message: value.message,
            details: value.details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_code_category_and_serialization() -> Result<(), serde_json::Error> {
        let err = AppError::new(
            ErrorCode::WaDbSafetyBlocked,
            "当前连接为生产环境，已拦截高危删除语句",
        )
        .with_details(serde_json::json!({ "statementType": "DELETE" }));

        let ipc_err: IpcError = err.into();
        let json = serde_json::to_string(&ipc_err)?;

        assert!(json.contains("\"code\":\"WA_DB_SAFETY_BLOCKED\""));
        assert!(json.contains("\"category\":\"SAFETY_BLOCKED\""));
        assert!(json.contains("\"retryable\":false"));
        Ok(())
    }
}
