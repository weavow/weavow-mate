//! macOS 标准应用目录路径解析与初始化。
//!
//! 严格对应 `_docs/reference/local-storage.md`：
//! - 元数据：`~/Library/Application Support/com.weavow.mate/`
//! - 缓存：`~/Library/Caches/com.weavow.mate/`
//! - 日志：`~/Library/Logs/com.weavow.mate/`

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use wa_core::{AppError, AppResult, ErrorCode};

/// 应用全局 Bundle Identifier。
pub const APP_BUNDLE_ID: &str = "com.weavow.mate";

/// macOS Keychain 凭据服务名。
pub const KEYCHAIN_SERVICE_NAME: &str = "com.weavow.mate.credentials";

/// 应用标准本地路径集合。
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// 核心元数据目录（存放 `weavow.db`）。
    pub data_dir: PathBuf,
    /// 临时缓存目录（SFTP 分片与大文件索引临时文件）。
    pub cache_dir: PathBuf,
    /// 滚动日志目录。
    pub log_dir: PathBuf,
    /// 主 SQLite 数据库文件完整路径。
    pub db_path: PathBuf,
}

impl AppPaths {
    /// 解析当前系统（macOS 优先）的标准目录，支持 `WEAVOW_DATA_DIR` 与 `WEAVOW_LOG_DIR` 覆盖。
    pub fn resolve() -> AppResult<Self> {
        let home = dirs::home_dir()
            .ok_or_else(|| AppError::new(ErrorCode::WaFsIoError, "无法定位当前用户主目录"))?;

        let data_dir = match env::var("WEAVOW_DATA_DIR") {
            Ok(custom) if !custom.trim().is_empty() => PathBuf::from(custom.trim()),
            _ => default_data_dir(&home),
        };

        let cache_dir = default_cache_dir(&home);

        let log_dir = match env::var("WEAVOW_LOG_DIR") {
            Ok(custom) if !custom.trim().is_empty() => PathBuf::from(custom.trim()),
            _ => default_log_dir(&home),
        };

        let db_path = data_dir.join("weavow.db");
        Ok(Self {
            data_dir,
            cache_dir,
            log_dir,
            db_path,
        })
    }

    /// 供自动化测试或自定义隔离目录使用。
    pub fn from_root(root: &Path) -> Self {
        let data_dir = root.join("data");
        let cache_dir = root.join("cache");
        let log_dir = root.join("logs");
        let db_path = data_dir.join("weavow.db");
        Self {
            data_dir,
            cache_dir,
            log_dir,
            db_path,
        }
    }

    /// 确保数据、缓存与日志目录全部存在。
    pub fn ensure_dirs(&self) -> AppResult<()> {
        for dir in [&self.data_dir, &self.cache_dir, &self.log_dir] {
            fs::create_dir_all(dir).map_err(|err| {
                AppError::new(
                    ErrorCode::WaFsIoError,
                    format!("创建应用目录失败（{}）：{err}", dir.display()),
                )
            })?;
        }
        Ok(())
    }
}

/// 解析平台默认数据目录（macOS 下为 `~/Library/Application Support/com.weavow.mate`）。
fn default_data_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library")
            .join("Application Support")
            .join(APP_BUNDLE_ID)
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs::data_local_dir()
            .unwrap_or_else(|| home.join(".local/share"))
            .join(APP_BUNDLE_ID)
    }
}

/// 解析平台默认缓存目录（macOS 下为 `~/Library/Caches/com.weavow.mate`）。
fn default_cache_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library").join("Caches").join(APP_BUNDLE_ID)
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs::cache_dir()
            .unwrap_or_else(|| home.join(".cache"))
            .join(APP_BUNDLE_ID)
    }
}

/// 解析平台默认日志目录（macOS 下为 `~/Library/Logs/com.weavow.mate`）。
fn default_log_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library").join("Logs").join(APP_BUNDLE_ID)
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs::data_local_dir()
            .unwrap_or_else(|| home.join(".local/share"))
            .join(APP_BUNDLE_ID)
            .join("logs")
    }
}
