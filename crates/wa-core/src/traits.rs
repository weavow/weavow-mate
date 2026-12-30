//! 跨模块核心 Trait 契约。
//!
//! 通过在 `wa-core` 定义窄接口，确保各领域引擎（`wa-db`、`wa-redis`、`wa-ssh` 等）
//! 与底层存储、系统钥匙串及 Tauri 壳完全解耦。

use std::net::SocketAddr;

use async_trait::async_trait;
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;

use crate::{
    AppResult, ConnectionProfile, KnownHostRecord, ModuleId, QueryHistoryItem,
    RecordQueryHistoryInput, SecretRef,
};

/// 敏感凭据存储抽象（macOS 下由 Keychain 实现，单测由内存实现）。
///
/// 实现方必须保证零明文写入普通文件与日志。
pub trait SecretStore: Send + Sync {
    /// 写入或覆盖指定逻辑引用键对应的敏感凭据。
    fn set_secret(&self, key: &SecretRef, secret: &SecretString) -> AppResult<()>;

    /// 读取指定逻辑引用键对应的敏感凭据；不存在时返回 `Ok(None)`。
    fn get_secret(&self, key: &SecretRef) -> AppResult<Option<SecretString>>;

    /// 删除指定逻辑引用键对应的敏感凭据（条目不存在时须幂等返回 `Ok(())`）。
    fn delete_secret(&self, key: &SecretRef) -> AppResult<()>;

    /// 判断指定逻辑引用键是否存在有效凭据。
    fn has_secret(&self, key: &SecretRef) -> AppResult<bool> {
        Ok(self.get_secret(key)?.is_some())
    }
}

/// 已建立的本地 SSH 端口转发隧道租约。
///
/// 隧道仅允许监听回环地址 `127.0.0.1:<ephemeral_port>`，在 Drop 或显式取消时释放转发。
pub struct TunnelLease {
    /// 本地回环监听地址，供 `wa-db` / `wa-redis` 连接。
    pub local_addr: SocketAddr,
    /// 隧道释放取消令牌。
    cancel_token: CancellationToken,
}

impl TunnelLease {
    /// 创建新的隧道租约句柄。
    pub fn new(local_addr: SocketAddr, cancel_token: CancellationToken) -> Self {
        Self {
            local_addr,
            cancel_token,
        }
    }

    /// 显式关闭并释放该端口转发隧道。
    pub fn close(&self) {
        self.cancel_token.cancel();
    }
}

impl Drop for TunnelLease {
    fn drop(&mut self) {
        self.cancel_token.cancel();
    }
}

/// 跨模块 SSH 隧道供给接口，由 `wa-ssh` 实现并注入给 `wa-db` 与 `wa-redis`。
#[async_trait]
pub trait TunnelProvider: Send + Sync {
    /// 通过指定 SSH 连接建立到远端 `target_host:target_port` 的本地回环端口转发。
    async fn open_tunnel(
        &self,
        ssh_connection_id: &str,
        target_host: &str,
        target_port: u16,
        cancel: CancellationToken,
    ) -> AppResult<TunnelLease>;
}

/// 统一模块会话生命周期管理接口，供应用壳在退出时批量优雅清理资源。
#[async_trait]
pub trait SessionLifecycle: Send + Sync {
    /// 返回所属模块名称（用于日志追踪）。
    fn module_name(&self) -> &'static str;

    /// 返回当前活跃会话数量。
    fn active_count(&self) -> usize;

    /// 优雅关闭当前模块管理的全部活跃会话、连接池与后台任务。
    async fn shutdown_all(&self);
}

/// 应用受管 SSH `known_hosts` 主机指纹持久化抽象（由 `wa-storage` 实现）。
#[async_trait]
pub trait KnownHostStore: Send + Sync {
    /// 按 `(host, port, algorithm)` 查询已信任指纹。
    async fn find_known_host(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
    ) -> AppResult<Option<KnownHostRecord>>;

    /// 写入或更新已信任主机指纹（同时刷新最近核验时间）。
    async fn upsert_known_host(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
        fingerprint_sha256: &str,
    ) -> AppResult<KnownHostRecord>;

    /// 列出全部已信任主机指纹记录。
    async fn list_known_hosts(&self) -> AppResult<Vec<KnownHostRecord>>;

    /// 删除指定主机指纹记录。
    async fn delete_known_host(&self, id: &str) -> AppResult<()>;
}

/// 只读连接元数据查询抽象（供 `wa-ssh`、`wa-db`、`wa-redis` 解耦读取配置而不直接依赖 `wa-storage`）。
#[async_trait]
pub trait ConnectionLookup: Send + Sync {
    /// 按连接 ID 读取非敏感连接配置详情。
    async fn get_connection_profile(&self, connection_id: &str) -> AppResult<ConnectionProfile>;
}

/// 查询与命令执行历史持久化抽象（由 `wa-storage` 实现，写入前自动脱敏）。
#[async_trait]
pub trait QueryHistoryStore: Send + Sync {
    /// 记录一条执行历史。
    async fn record_query_history(
        &self,
        input: RecordQueryHistoryInput,
    ) -> AppResult<QueryHistoryItem>;

    /// 按模块、连接与关键词倒序查询历史记录。
    async fn list_query_history(
        &self,
        module: Option<ModuleId>,
        connection_id: Option<String>,
        keyword: Option<String>,
        limit: usize,
    ) -> AppResult<Vec<QueryHistoryItem>>;
}
