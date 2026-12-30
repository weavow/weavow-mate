//! `wa-storage` 是本地存储与凭据托管适配层（Level 2）。
//!
//! 职责：
//! - 遵循 macOS 标准目录规范管理应用数据、缓存与日志路径（`paths`）
//! - 封装内嵌版 SQLite（WAL 模式 + 版本化自动迁移）（`db`）
//! - 封装 macOS Keychain `SecretStore` 实现与单测用内存实现（`secret`）
//! - 提供设置、工作区、连接分组、连接元数据（联动 Keychain）与常用片段仓储（`repo` / `connection_repo`）

#![forbid(unsafe_code)]

pub mod connection_repo;
pub mod db;
pub mod history_repo;
pub mod known_host_repo;
pub mod paths;
pub mod repo;
pub mod secret;

pub use db::SqliteDatabase;
pub use paths::{AppPaths, APP_BUNDLE_ID, KEYCHAIN_SERVICE_NAME};
pub use repo::StorageService;
pub use secret::{InMemorySecretStore, KeychainSecretStore};
