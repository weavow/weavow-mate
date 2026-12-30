//! 敏感凭据库实现：macOS Keychain 与单测用内存替身。
//!
//! 严禁在任何日志或错误文案中回显凭据原文。

use std::collections::HashMap;

use keyring::Entry;
use parking_lot::RwLock;
use secrecy::{ExposeSecret, SecretString};
use wa_core::{AppError, AppResult, ErrorCode, SecretRef, SecretStore};

use crate::KEYCHAIN_SERVICE_NAME;

/// 基于系统钥匙串（macOS Security.framework Keychain）的凭据库实现。
#[derive(Debug, Clone)]
pub struct KeychainSecretStore {
    service: String,
}

impl KeychainSecretStore {
    /// 使用标准服务名 `com.weavow.mate.credentials` 创建钥匙串客户端。
    pub fn new() -> Self {
        Self {
            service: KEYCHAIN_SERVICE_NAME.to_string(),
        }
    }

    /// 构造带自定义服务名的实例（仅限特殊隔离场景）。
    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &SecretRef) -> AppResult<Entry> {
        Entry::new(&self.service, key.as_str()).map_err(|err| {
            AppError::secret_denied(format!(
                "初始化系统钥匙串条目失败（{}），请检查 macOS 钥匙串状态：{err}",
                key.as_str()
            ))
        })
    }
}

impl Default for KeychainSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeychainSecretStore {
    fn set_secret(&self, key: &SecretRef, secret: &SecretString) -> AppResult<()> {
        let entry = self.entry(key)?;
        entry
            .set_password(secret.expose_secret())
            .map_err(map_keyring_error)
    }

    fn get_secret(&self, key: &SecretRef) -> AppResult<Option<SecretString>> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(raw) => Ok(Some(SecretString::from(raw))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(map_keyring_error(err)),
        }
    }

    fn delete_secret(&self, key: &SecretRef) -> AppResult<()> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(map_keyring_error(err)),
        }
    }
}

/// 将底层 `keyring::Error` 映射为规范脱敏的 `AppError`。
fn map_keyring_error(err: keyring::Error) -> AppError {
    match err {
        keyring::Error::NoEntry => {
            AppError::new(ErrorCode::WaSecretNotFound, "未在系统钥匙串中找到对应凭据")
        }
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => {
            AppError::secret_denied(
                "系统钥匙串拒绝访问或已锁定，请在 macOS“钥匙串访问”中解锁并允许 Weavow Mate 访问",
            )
        }
        keyring::Error::BadEncoding(_) => {
            AppError::secret_denied("钥匙串中存储的凭据编码异常，请重新保存连接密码")
        }
        other => AppError::secret_denied(format!("访问系统钥匙串失败：{other}")),
    }
}

/// 线程安全的内存凭据库，专用于单元测试与无头 CI，不污染宿主机 Keychain。
#[derive(Default)]
pub struct InMemorySecretStore {
    inner: RwLock<HashMap<String, SecretString>>,
}

impl InMemorySecretStore {
    /// 创建空的内存凭据库。
    pub fn new() -> Self {
        Self::default()
    }

    /// 返回当前内存中存储的凭据条目数（便于测试断言清理是否彻底）。
    pub fn len(&self) -> usize {
        self.inner.read().len()
    }

    /// 判断内存凭据库是否为空。
    pub fn is_empty(&self) -> bool {
        self.inner.read().is_empty()
    }
}

impl SecretStore for InMemorySecretStore {
    fn set_secret(&self, key: &SecretRef, secret: &SecretString) -> AppResult<()> {
        self.inner
            .write()
            .insert(key.as_str().to_string(), secret.clone());
        Ok(())
    }

    fn get_secret(&self, key: &SecretRef) -> AppResult<Option<SecretString>> {
        Ok(self.inner.read().get(key.as_str()).cloned())
    }

    fn delete_secret(&self, key: &SecretRef) -> AppResult<()> {
        self.inner.write().remove(key.as_str());
        Ok(())
    }
}
