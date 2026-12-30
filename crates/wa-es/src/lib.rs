//! `wa-es` 是 Elasticsearch / OpenSearch 可视化与 REST/DSL 执行引擎（Level 1）。
//!
//! 严禁依赖 `tauri`，通过 `wa-core` Trait 复用 SSH 隧道、读取 macOS Keychain 凭据、
//! 写入脱敏历史并执行只读/`PROD` 生产安全护栏。

#![forbid(unsafe_code)]

pub mod client;
pub mod model;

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
    evaluate_es_safety, new_id, AppError, AppResult, ConnectionKind, ConnectionLookup,
    ConnectionOptions, ErrorCode, ModuleId, QueryHistoryItem, QueryHistoryStore,
    RecordQueryHistoryInput, SafetyDecision, SecretStore, SessionLifecycle, TunnelLease,
    TunnelProvider,
};

pub use model::{
    EsClusterOverview, EsFieldMeta, EsIndexAction, EsIndexDetail, EsIndexSummary, EsNodeInfo,
    EsRestResponse, EsSessionInfo,
};

use crate::client::{encode_path_segment, EsBackend, EsConnectParams};

const CONFIRM_TOKEN_TTL: Duration = Duration::from_secs(300);

struct ActiveEsSession {
    info: EsSessionInfo,
    backend: EsBackend,
    _tunnel_lease: Option<TunnelLease>,
    session_cancel: CancellationToken,
}

struct PendingEsConfirm {
    session_id: String,
    request_digest: String,
    expires_at: Instant,
}

/// Elasticsearch 会话与安全请求管理器。
pub struct EsEngineManager {
    connections: Arc<dyn ConnectionLookup>,
    secrets: Arc<dyn SecretStore>,
    tunnel_provider: Arc<dyn TunnelProvider>,
    history: Arc<dyn QueryHistoryStore>,
    root_cancel: CancellationToken,
    sessions: Mutex<HashMap<String, Arc<ActiveEsSession>>>,
    confirm_tokens: Mutex<HashMap<String, PendingEsConfirm>>,
}

impl EsEngineManager {
    /// 装配 Elasticsearch 引擎管理器。
    pub fn new(
        connections: Arc<dyn ConnectionLookup>,
        secrets: Arc<dyn SecretStore>,
        tunnel_provider: Arc<dyn TunnelProvider>,
        history: Arc<dyn QueryHistoryStore>,
        root_cancel: CancellationToken,
    ) -> Self {
        Self {
            connections,
            secrets,
            tunnel_provider,
            history,
            root_cancel,
            sessions: Mutex::new(HashMap::new()),
            confirm_tokens: Mutex::new(HashMap::new()),
        }
    }

    /// 打开 Elasticsearch 会话（自动处理 SSH 隧道、HTTPS/TLS 与 Keychain 凭据）。
    pub async fn open_session(
        &self,
        connection_id: &str,
        one_time_secret: Option<SecretString>,
    ) -> AppResult<EsSessionInfo> {
        let profile = self
            .connections
            .get_connection_profile(connection_id)
            .await?;

        if profile.kind != ConnectionKind::Elasticsearch {
            return Err(AppError::validation("目标连接类型不是 Elasticsearch"));
        }

        let ConnectionOptions::Elasticsearch(opts) = &profile.options else {
            return Err(AppError::validation("Elasticsearch 连接扩展参数不匹配"));
        };

        let secret = match one_time_secret {
            Some(sec) => Some(sec),
            None => match profile
                .secret_refs
                .get("es_secret")
                .or_else(|| profile.secret_refs.get("password"))
            {
                Some(secret_ref) => self.secrets.get_secret(secret_ref)?,
                None => None,
            },
        };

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

        let (backend, handshake) = EsBackend::connect(EsConnectParams {
            connect_host,
            connect_port,
            auth_method: opts.auth_method,
            username: profile.username.clone(),
            secret,
            tls_mode: opts.tls_mode,
            base_path: opts.base_path.clone(),
            ca_cert_path: opts.ca_cert_path.clone(),
            request_timeout_ms: opts.request_timeout_ms.unwrap_or(15_000),
        })
        .await?;

        let session_id = new_id();
        let info = EsSessionInfo {
            session_id: session_id.clone(),
            connection_id: profile.id,
            connection_name: profile.name,
            host: profile.host,
            port: profile.port,
            scheme: backend.scheme().to_string(),
            environment_tag: profile.environment_tag,
            read_only: profile.read_only,
            via_ssh_tunnel: tunnel_lease.is_some(),
            cluster_name: handshake.cluster_name,
            server_version: handshake.server_version,
            lucene_version: handshake.lucene_version,
            distribution: handshake.distribution,
        };

        let active = Arc::new(ActiveEsSession {
            info: info.clone(),
            backend,
            _tunnel_lease: tunnel_lease,
            session_cancel,
        });
        self.sessions.lock().insert(session_id.clone(), active);

        info!(
            module = "elasticsearch",
            session_id = %session_id,
            cluster = %info.cluster_name,
            version = %info.server_version,
            via_ssh_tunnel = info.via_ssh_tunnel,
            "Elasticsearch 会话已建立"
        );
        Ok(info)
    }

    /// 关闭指定 Elasticsearch 会话并释放 SSH 隧道租约。
    pub async fn close_session(&self, session_id: &str) -> AppResult<()> {
        if let Some(session) = self.sessions.lock().remove(session_id) {
            session.session_cancel.cancel();
            info!(
                module = "elasticsearch",
                session_id = %session_id,
                "Elasticsearch 会话已关闭"
            );
        }
        Ok(())
    }

    /// 获取集群健康概览与节点列表。
    pub async fn get_overview(&self, session_id: &str) -> AppResult<EsClusterOverview> {
        let session = self.get_session(session_id)?;
        session.backend.fetch_overview().await
    }

    /// 列出全部索引与别名。
    pub async fn list_indices(&self, session_id: &str) -> AppResult<Vec<EsIndexSummary>> {
        let session = self.get_session(session_id)?;
        session.backend.list_indices().await
    }

    /// 获取单个索引的 Mapping / Settings / Aliases 与提取字段表。
    pub async fn get_index_detail(
        &self,
        session_id: &str,
        index: &str,
    ) -> AppResult<EsIndexDetail> {
        if index.trim().is_empty() {
            return Err(AppError::validation("索引名称不能为空"));
        }
        let session = self.get_session(session_id)?;
        session.backend.get_index_detail(index).await
    }

    /// 执行索引生命周期操作（打开 / 关闭 / 刷新 / 刷盘 / 删除，统一过安全护栏）。
    pub async fn index_action(
        &self,
        session_id: &str,
        index: &str,
        action: EsIndexAction,
        confirm_token: Option<String>,
        prod_guard_enabled: bool,
    ) -> AppResult<EsRestResponse> {
        if index.trim().is_empty() {
            return Err(AppError::validation("索引名称不能为空"));
        }
        let enc = encode_path_segment(index);
        let (method, path) = match action {
            EsIndexAction::Open => ("POST", format!("/{enc}/_open")),
            EsIndexAction::Close => ("POST", format!("/{enc}/_close")),
            EsIndexAction::Refresh => ("POST", format!("/{enc}/_refresh")),
            EsIndexAction::Flush => ("POST", format!("/{enc}/_flush")),
            EsIndexAction::Delete => ("DELETE", format!("/{enc}")),
        };
        self.execute_rest(
            session_id,
            method,
            &path,
            None,
            confirm_token,
            prod_guard_enabled,
            true,
        )
        .await
    }

    /// 执行通用 REST / DSL 命令（内置只读与 `PROD` 二次确认护栏，并自动记录脱敏执行历史）。
    #[allow(clippy::too_many_arguments)]
    pub async fn execute_rest(
        &self,
        session_id: &str,
        method: &str,
        path: &str,
        body: Option<String>,
        confirm_token: Option<String>,
        prod_guard_enabled: bool,
        record_history: bool,
    ) -> AppResult<EsRestResponse> {
        let session = self.get_session(session_id)?;
        let safety = evaluate_es_safety(
            method,
            path,
            session.info.environment_tag,
            session.info.read_only,
            prod_guard_enabled,
        );

        match safety.decision {
            SafetyDecision::BlockReadonly => {
                return Err(AppError::new(ErrorCode::WaEsReadonlyBlocked, safety.reason));
            }
            SafetyDecision::RequireConfirm => {
                let digest = hash_request(method, path, body.as_deref());
                let approved = confirm_token
                    .as_deref()
                    .is_some_and(|tok| self.consume_confirm_token(tok, session_id, &digest));
                if !approved {
                    let issued = safety.confirm_token.unwrap_or_else(new_id);
                    self.store_confirm_token(&issued, session_id, digest);
                    return Err(AppError::new(ErrorCode::WaEsSafetyBlocked, safety.reason)
                        .with_details(serde_json::json!({
                            "confirmToken": issued,
                            "statementType": safety.statement_type,
                            "riskLevel": safety.risk_level,
                            "environmentTag": session.info.environment_tag,
                        })));
                }
            }
            SafetyDecision::Allow => {}
        }

        let res = session
            .backend
            .send_raw(method, path, body.as_deref())
            .await;

        if record_history {
            let stmt_preview = match body.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(b) => format!("{} {}\n{}", method.to_ascii_uppercase(), path.trim(), b),
                None => format!("{} {}", method.to_ascii_uppercase(), path.trim()),
            };
            match &res {
                Ok(ok_res) => {
                    let _ = self
                        .history
                        .record_query_history(RecordQueryHistoryInput {
                            connection_id: Some(session.info.connection_id.clone()),
                            module: ModuleId::Elasticsearch,
                            database_name: Some(session.info.cluster_name.clone()),
                            statement: stmt_preview,
                            status: if ok_res.ok {
                                format!("HTTP {}", ok_res.status)
                            } else {
                                format!("FAILED ({})", ok_res.status)
                            },
                            duration_ms: ok_res.duration_ms,
                            row_count: ok_res.size_bytes as u64,
                        })
                        .await;
                }
                Err(_) => {
                    let _ = self
                        .history
                        .record_query_history(RecordQueryHistoryInput {
                            connection_id: Some(session.info.connection_id.clone()),
                            module: ModuleId::Elasticsearch,
                            database_name: Some(session.info.cluster_name.clone()),
                            statement: stmt_preview,
                            status: "FAILED".to_string(),
                            duration_ms: 0,
                            row_count: 0,
                        })
                        .await;
                }
            }
        }

        res
    }

    /// 查询本地脱敏 Elasticsearch REST / DSL 执行历史。
    pub async fn list_history(
        &self,
        connection_id: Option<String>,
        keyword: Option<String>,
        limit: usize,
    ) -> AppResult<Vec<QueryHistoryItem>> {
        self.history
            .list_query_history(Some(ModuleId::Elasticsearch), connection_id, keyword, limit)
            .await
    }

    fn get_session(&self, session_id: &str) -> AppResult<Arc<ActiveEsSession>> {
        self.sessions
            .lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaSessionNotFound,
                    "Elasticsearch 会话不存在或已关闭，请重新连接",
                )
            })
    }

    fn store_confirm_token(&self, token: &str, session_id: &str, request_digest: String) {
        let now = Instant::now();
        let mut map = self.confirm_tokens.lock();
        map.retain(|_, v| v.expires_at > now);
        map.insert(
            token.to_string(),
            PendingEsConfirm {
                session_id: session_id.to_string(),
                request_digest,
                expires_at: now + CONFIRM_TOKEN_TTL,
            },
        );
    }

    fn consume_confirm_token(&self, token: &str, session_id: &str, request_digest: &str) -> bool {
        let now = Instant::now();
        let mut map = self.confirm_tokens.lock();
        map.retain(|_, v| v.expires_at > now);
        if let Some(entry) = map.get(token) {
            if entry.session_id == session_id && entry.request_digest == request_digest {
                map.remove(token);
                return true;
            }
        }
        false
    }
}

fn hash_request(method: &str, path: &str, body: Option<&str>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(method.trim().to_ascii_uppercase().as_bytes());
    hasher.update(b"\n");
    hasher.update(path.trim().as_bytes());
    hasher.update(b"\n");
    if let Some(b) = body {
        hasher.update(b.trim().as_bytes());
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[async_trait]
impl SessionLifecycle for EsEngineManager {
    fn module_name(&self) -> &'static str {
        "elasticsearch"
    }

    fn active_count(&self) -> usize {
        self.sessions.lock().len()
    }

    async fn shutdown_all(&self) {
        let sessions: Vec<Arc<ActiveEsSession>> = {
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

    struct DummyHistory;
    #[async_trait]
    impl QueryHistoryStore for DummyHistory {
        async fn record_query_history(
            &self,
            input: RecordQueryHistoryInput,
        ) -> AppResult<QueryHistoryItem> {
            Ok(QueryHistoryItem {
                id: "h-1".to_string(),
                connection_id: input.connection_id,
                module: input.module,
                database_name: input.database_name,
                statement: input.statement,
                status: input.status,
                duration_ms: input.duration_ms,
                row_count: input.row_count,
                executed_at_ms: 0,
            })
        }
        async fn list_query_history(
            &self,
            _: Option<ModuleId>,
            _: Option<String>,
            _: Option<String>,
            _: usize,
        ) -> AppResult<Vec<QueryHistoryItem>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn test_es_confirm_token_single_use_and_request_bound() {
        let mgr = EsEngineManager::new(
            Arc::new(DummyLookup),
            Arc::new(DummySecrets),
            Arc::new(DummyTunnel),
            Arc::new(DummyHistory),
            CancellationToken::new(),
        );
        let digest = hash_request("DELETE", "/orders-2026", None);
        mgr.store_confirm_token("es-tok-1", "es-sess-1", digest.clone());

        assert!(!mgr.consume_confirm_token("es-tok-1", "es-sess-2", &digest));
        assert!(!mgr.consume_confirm_token(
            "es-tok-1",
            "es-sess-1",
            &hash_request("DELETE", "/other", None)
        ));
        assert!(mgr.consume_confirm_token("es-tok-1", "es-sess-1", &digest));
        assert!(!mgr.consume_confirm_token("es-tok-1", "es-sess-1", &digest));
    }
}
