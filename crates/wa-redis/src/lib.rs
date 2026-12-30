//! `wa-redis` 是 Redis 可视化客户端与命令执行引擎（Level 1）。
//!
//! 严禁依赖 `tauri`，通过 `wa-core` Trait 复用 SSH 隧道、读取 macOS Keychain 凭据，
//! 并内置 `SCAN` 命名空间树、5 大数据结构编辑、内置 CLI 与 `PROD`/只读安全护栏。

#![forbid(unsafe_code)]

pub mod client;
pub mod model;
pub mod parser;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use parking_lot::Mutex;
use secrecy::SecretString;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use tracing::info;
use wa_core::{
    evaluate_redis_safety, new_id, AppError, AppResult, ConnectionKind, ConnectionLookup,
    ConnectionOptions, EnvironmentTag, ErrorCode, SafetyDecision, SecretStore, SessionLifecycle,
    TunnelLease, TunnelProvider,
};

pub use model::{
    RedisCommandResult, RedisHashEntry, RedisKeyMutation, RedisKeySummary, RedisKeyType,
    RedisKeyValue, RedisNamespaceNode, RedisScanPage, RedisSessionInfo, RedisStreamEntry,
    RedisZSetEntry,
};

use crate::client::{RedisBackend, RedisConnectParams};

const CONFIRM_TOKEN_TTL: Duration = Duration::from_secs(300);

struct ActiveRedisSession {
    info: RedisSessionInfo,
    backend: RedisBackend,
    _tunnel_lease: Option<TunnelLease>,
    session_cancel: CancellationToken,
}

struct PendingRedisConfirm {
    session_id: String,
    command_digest: String,
    expires_at: Instant,
}

/// Redis 可视化会话与安全执行管理器。
pub struct RedisEngineManager {
    connections: Arc<dyn ConnectionLookup>,
    secrets: Arc<dyn SecretStore>,
    tunnel_provider: Arc<dyn TunnelProvider>,
    root_cancel: CancellationToken,
    sessions: Mutex<HashMap<String, Arc<ActiveRedisSession>>>,
    confirm_tokens: Mutex<HashMap<String, PendingRedisConfirm>>,
}

impl RedisEngineManager {
    /// 装配 Redis 引擎管理器。
    pub fn new(
        connections: Arc<dyn ConnectionLookup>,
        secrets: Arc<dyn SecretStore>,
        tunnel_provider: Arc<dyn TunnelProvider>,
        root_cancel: CancellationToken,
    ) -> Self {
        Self {
            connections,
            secrets,
            tunnel_provider,
            root_cancel,
            sessions: Mutex::new(HashMap::new()),
            confirm_tokens: Mutex::new(HashMap::new()),
        }
    }

    /// 打开 Redis 会话（支持直连、TLS、ACL 与 SSH 隧道穿透）。
    pub async fn open_session(
        &self,
        connection_id: &str,
        db_index_override: Option<u32>,
        one_time_secret: Option<SecretString>,
    ) -> AppResult<RedisSessionInfo> {
        let profile = self
            .connections
            .get_connection_profile(connection_id)
            .await?;

        if profile.kind != ConnectionKind::Redis {
            return Err(AppError::validation("目标连接类型不是 Redis"));
        }

        let ConnectionOptions::Redis(opts) = &profile.options else {
            return Err(AppError::validation("Redis 连接扩展参数不匹配"));
        };

        let password = match one_time_secret {
            Some(sec) => Some(sec),
            None => match profile
                .secret_refs
                .get("redis_password")
                .or_else(|| profile.secret_refs.get("password"))
            {
                Some(secret_ref) => self.secrets.get_secret(secret_ref)?,
                None => None,
            },
        };

        let db_index = db_index_override.unwrap_or(opts.db_index);
        let key_delimiter = opts
            .key_delimiter
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| ":".to_string());

        let session_cancel = self.root_cancel.child_token();
        let (connect_host, connect_port, tunnel_lease) =
            if let Some(ref ssh_id) = profile.ssh_tunnel_connection_id {
                let lease = self
                    .tunnel_provider
                    .open_tunnel(
                        ssh_id,
                        &profile.host,
                        profile.port,
                        session_cancel.child_token(),
                    )
                    .await?;
                (
                    lease.local_addr.ip().to_string(),
                    lease.local_addr.port(),
                    Some(lease),
                )
            } else {
                (profile.host.clone(), profile.port, None)
            };

        let (backend, server_version, db_size) = RedisBackend::connect(RedisConnectParams {
            connect_host,
            connect_port,
            username: profile.username.clone(),
            password,
            db_index,
            tls_mode: opts.tls_mode,
        })
        .await?;

        let session_id = new_id();
        let info = RedisSessionInfo {
            session_id: session_id.clone(),
            connection_id: profile.id,
            connection_name: profile.name,
            host: profile.host,
            port: profile.port,
            db_index,
            environment_tag: profile.environment_tag,
            read_only: profile.read_only,
            via_ssh_tunnel: tunnel_lease.is_some(),
            server_version,
            db_size,
            key_delimiter,
        };

        let active = Arc::new(ActiveRedisSession {
            info: info.clone(),
            backend,
            _tunnel_lease: tunnel_lease,
            session_cancel,
        });
        self.sessions.lock().insert(session_id.clone(), active);

        info!(
            module = "redis",
            session_id = %session_id,
            db_index,
            via_ssh_tunnel = info.via_ssh_tunnel,
            "Redis 连接会话已建立"
        );
        Ok(info)
    }

    /// 关闭指定 Redis 会话并释放关联 SSH 隧道租约。
    pub async fn close_session(&self, session_id: &str) -> AppResult<()> {
        if let Some(session) = self.sessions.lock().remove(session_id) {
            session.session_cancel.cancel();
            info!(module = "redis", session_id = %session_id, "Redis 会话已关闭");
        }
        Ok(())
    }

    /// 切换当前 Redis 会话的逻辑库编号并返回最新库信息。
    pub async fn select_db(&self, session_id: &str, db_index: u32) -> AppResult<RedisSessionInfo> {
        let session = self.get_session(session_id)?;
        let db_size = session.backend.select_db(db_index).await?;
        let mut updated = session.info.clone();
        updated.db_index = session.backend.current_db();
        updated.db_size = db_size;
        Ok(updated)
    }

    /// 基于 `SCAN` 渐进扫描当前逻辑库 Key 并构建命名空间树。
    pub async fn scan_keys(
        &self,
        session_id: &str,
        pattern: &str,
        cursor: &str,
        count: usize,
        delimiter: Option<&str>,
    ) -> AppResult<RedisScanPage> {
        let session = self.get_session(session_id)?;
        let delim = delimiter.unwrap_or(&session.info.key_delimiter);
        session
            .backend
            .scan_keys(pattern, cursor, count, delim)
            .await
    }

    /// 读取单个 Key 的类型、TTL 与分页值。
    pub async fn get_key_value(
        &self,
        session_id: &str,
        key: &str,
        cursor: Option<&str>,
        count: usize,
    ) -> AppResult<RedisKeyValue> {
        let session = self.get_session(session_id)?;
        session.backend.get_key_value(key, cursor, count).await
    }

    /// 执行可视化 Key 变更操作（内置只读保护与 `PROD` 删除二次确认护栏）。
    pub async fn mutate_key(
        &self,
        session_id: &str,
        key: &str,
        mutation: RedisKeyMutation,
        confirm_token: Option<String>,
        prod_guard_enabled: bool,
    ) -> AppResult<()> {
        if key.trim().is_empty() {
            return Err(AppError::validation("Key 名称不能为空"));
        }
        let session = self.get_session(session_id)?;
        let cmd_name = mutation.redis_command_name();

        if session.info.read_only {
            return Err(AppError::new(
                ErrorCode::WaRedisReadonlyBlocked,
                format!("当前 Redis 连接为只读模式，已拦截写操作 {cmd_name}"),
            ));
        }

        // 生产环境删除整个 Key 时强制二次确认
        if prod_guard_enabled
            && session.info.environment_tag == EnvironmentTag::Prod
            && matches!(mutation, RedisKeyMutation::Del)
        {
            let synthetic = format!("DEL {key}");
            let digest = hash_command(&synthetic);
            let approved = confirm_token
                .as_deref()
                .is_some_and(|tok| self.consume_confirm_token(tok, session_id, &digest));
            if !approved {
                let issued = new_id();
                self.store_confirm_token(&issued, session_id, digest);
                return Err(AppError::new(
                    ErrorCode::WaRedisSafetyBlocked,
                    format!("当前 Redis 为生产环境（PROD），删除 Key「{key}」需二次确认"),
                )
                .with_details(serde_json::json!({
                    "confirmToken": issued,
                    "statementType": "DEL",
                    "riskLevel": "HIGH",
                    "environmentTag": session.info.environment_tag,
                })));
            }
        }

        session.backend.mutate_key(key, &mutation).await
    }

    /// 在内置 CLI 中执行原生 Redis 命令（接入只读与 `PROD` 危险命令护栏）。
    pub async fn execute_command(
        &self,
        session_id: &str,
        command_line: &str,
        confirm_token: Option<String>,
        prod_guard_enabled: bool,
    ) -> AppResult<RedisCommandResult> {
        let trimmed = command_line.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation("Redis 命令不能为空"));
        }

        let session = self.get_session(session_id)?;
        let safety = evaluate_redis_safety(
            trimmed,
            session.info.environment_tag,
            session.info.read_only,
            prod_guard_enabled,
        );

        match safety.decision {
            SafetyDecision::BlockReadonly => {
                return Err(AppError::new(
                    ErrorCode::WaRedisReadonlyBlocked,
                    safety.reason,
                ));
            }
            SafetyDecision::RequireConfirm => {
                let digest = hash_command(trimmed);
                let approved = confirm_token
                    .as_deref()
                    .is_some_and(|tok| self.consume_confirm_token(tok, session_id, &digest));

                if !approved {
                    let issued = safety.confirm_token.unwrap_or_else(new_id);
                    self.store_confirm_token(&issued, session_id, digest);
                    return Err(
                        AppError::new(ErrorCode::WaRedisSafetyBlocked, safety.reason).with_details(
                            serde_json::json!({
                                "confirmToken": issued,
                                "statementType": safety.statement_type,
                                "riskLevel": safety.risk_level,
                                "environmentTag": session.info.environment_tag,
                            }),
                        ),
                    );
                }
            }
            SafetyDecision::Allow => {}
        }

        session.backend.execute_command(trimmed).await
    }

    fn get_session(&self, session_id: &str) -> AppResult<Arc<ActiveRedisSession>> {
        self.sessions
            .lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaSessionNotFound,
                    "Redis 会话不存在或已关闭，请重新连接",
                )
            })
    }

    fn store_confirm_token(&self, token: &str, session_id: &str, command_digest: String) {
        let now = Instant::now();
        let mut map = self.confirm_tokens.lock();
        map.retain(|_, v| v.expires_at > now);
        map.insert(
            token.to_string(),
            PendingRedisConfirm {
                session_id: session_id.to_string(),
                command_digest,
                expires_at: now + CONFIRM_TOKEN_TTL,
            },
        );
    }

    fn consume_confirm_token(&self, token: &str, session_id: &str, command_digest: &str) -> bool {
        let now = Instant::now();
        let mut map = self.confirm_tokens.lock();
        map.retain(|_, v| v.expires_at > now);
        if let Some(entry) = map.get(token) {
            if entry.session_id == session_id && entry.command_digest == command_digest {
                map.remove(token);
                return true;
            }
        }
        false
    }
}

fn hash_command(cmd: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(cmd.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[async_trait]
impl SessionLifecycle for RedisEngineManager {
    fn module_name(&self) -> &'static str {
        "redis"
    }

    fn active_count(&self) -> usize {
        self.sessions.lock().len()
    }

    async fn shutdown_all(&self) {
        let sessions: Vec<Arc<ActiveRedisSession>> = {
            let mut map = self.sessions.lock();
            map.drain().map(|(_, s)| s).collect()
        };
        for s in sessions {
            s.session_cancel.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wa_core::{ConnectionProfile, SecretRef};

    struct DummyLookup;
    #[async_trait]
    impl ConnectionLookup for DummyLookup {
        async fn get_connection_profile(&self, _: &str) -> AppResult<ConnectionProfile> {
            Err(AppError::not_found("none"))
        }
    }

    struct DummySecrets;
    impl SecretStore for DummySecrets {
        fn set_secret(&self, _: &SecretRef, _: &SecretString) -> AppResult<()> {
            Ok(())
        }
        fn get_secret(&self, _: &SecretRef) -> AppResult<Option<SecretString>> {
            Ok(None)
        }
        fn delete_secret(&self, _: &SecretRef) -> AppResult<()> {
            Ok(())
        }
    }

    struct DummyTunnel;
    #[async_trait]
    impl TunnelProvider for DummyTunnel {
        async fn open_tunnel(
            &self,
            _: &str,
            _: &str,
            _: u16,
            _: CancellationToken,
        ) -> AppResult<TunnelLease> {
            Err(AppError::internal("unused"))
        }
    }

    #[test]
    fn test_redis_confirm_token_is_single_use_and_scoped() {
        let mgr = RedisEngineManager::new(
            Arc::new(DummyLookup),
            Arc::new(DummySecrets),
            Arc::new(DummyTunnel),
            CancellationToken::new(),
        );
        let digest = hash_command("FLUSHDB");
        mgr.store_confirm_token("r-tok-1", "rs-1", digest.clone());

        assert!(!mgr.consume_confirm_token("r-tok-1", "rs-2", &digest));
        assert!(!mgr.consume_confirm_token("r-tok-1", "rs-1", &hash_command("FLUSHALL")));
        assert!(mgr.consume_confirm_token("r-tok-1", "rs-1", &digest));
        assert!(!mgr.consume_confirm_token("r-tok-1", "rs-1", &digest));
    }
}
