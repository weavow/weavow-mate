//! `wa-db` 是关系型数据库引擎（MySQL / MariaDB 与 PostgreSQL，Level 1）。
//!
//! 严禁依赖 `tauri`，仅通过 `wa-core` Trait（`ConnectionLookup`、`SecretStore`、`TunnelProvider`、
//! `QueryHistoryStore`）完成 SSH 隧道复用、凭据读取、只读/`PROD` 护栏、查询取消与结果导出。

#![forbid(unsafe_code)]

pub mod export;
pub mod model;
pub mod mysql;
pub mod postgres;
pub mod tls;

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use parking_lot::Mutex;
use secrecy::SecretString;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use tracing::info;
use wa_core::{
    evaluate_sql_safety, new_id, AppError, AppResult, ConnectionKind, ConnectionLookup,
    ConnectionOptions, ErrorCode, ModuleId, QueryHistoryItem, QueryHistoryStore,
    RecordQueryHistoryInput, SafetyDecision, SecretStore, SessionLifecycle, TunnelLease,
    TunnelProvider,
};

pub use model::{
    DbColumnMeta, DbEngineKind, DbExportFormat, DbExportResult, DbMetadataNode, DbMetadataScope,
    DbMetadataTarget, DbQueryResult, DbSessionInfo,
};

use crate::export::export_query_result_to_file;
use crate::mysql::{MysqlBackend, MysqlConnectParams};
use crate::postgres::{PostgresBackend, PostgresConnectParams};

/// 单会话保留的最近结果集上限（供导出功能引用）。
const MAX_CACHED_RESULTS_PER_SESSION: usize = 5;
/// `PROD` 高危确认令牌有效期（5 分钟）。
const CONFIRM_TOKEN_TTL: Duration = Duration::from_secs(300);

enum DbBackend {
    Mysql(MysqlBackend),
    Postgres(PostgresBackend),
}

struct ActiveDbSession {
    info: DbSessionInfo,
    backend: DbBackend,
    /// 可选 SSH 本地端口转发隧道租约，会话释放时自动关闭。
    _tunnel_lease: Option<TunnelLease>,
    session_cancel: CancellationToken,
    recent_results: Mutex<VecDeque<DbQueryResult>>,
}

struct PendingConfirmToken {
    session_id: String,
    sql_digest: String,
    expires_at: Instant,
}

/// 数据库执行与会话管理器（管理 MySQL / PostgreSQL 连接、隧道、取消与护栏确认令牌）。
pub struct DbEngineManager {
    connections: Arc<dyn ConnectionLookup>,
    secrets: Arc<dyn SecretStore>,
    tunnel_provider: Arc<dyn TunnelProvider>,
    history: Arc<dyn QueryHistoryStore>,
    root_cancel: CancellationToken,
    sessions: Mutex<HashMap<String, Arc<ActiveDbSession>>>,
    running_queries: Mutex<HashMap<String, CancellationToken>>,
    confirm_tokens: Mutex<HashMap<String, PendingConfirmToken>>,
}

impl DbEngineManager {
    /// 装配数据库引擎管理器。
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
            running_queries: Mutex::new(HashMap::new()),
            confirm_tokens: Mutex::new(HashMap::new()),
        }
    }

    /// 打开数据库连接会话（自动通过 `TunnelProvider` 穿透 SSH 隧道并从 Keychain 读取密码）。
    pub async fn open_session(
        &self,
        connection_id: &str,
        one_time_secret: Option<SecretString>,
    ) -> AppResult<DbSessionInfo> {
        let profile = self
            .connections
            .get_connection_profile(connection_id)
            .await?;

        let engine_kind = match profile.kind {
            ConnectionKind::Mysql => DbEngineKind::Mysql,
            ConnectionKind::Postgresql => DbEngineKind::Postgresql,
            _ => {
                return Err(AppError::validation("目标连接类型不是 MySQL 或 PostgreSQL"));
            }
        };

        let password = match one_time_secret {
            Some(sec) => Some(sec),
            None => match profile
                .secret_refs
                .get("db_password")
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

        let (backend, current_database, default_schema, server_version) = match &profile.options {
            ConnectionOptions::Mysql(opts) => {
                let (mysql, ver) = MysqlBackend::connect(MysqlConnectParams {
                    connect_host,
                    connect_port,
                    username: profile.username.clone(),
                    password,
                    default_database: opts.default_database.clone(),
                    tls_mode: opts.tls_mode,
                    ca_cert_path: opts.ca_cert_path.clone(),
                })
                .await?;
                let cur = mysql.current_database();
                (DbBackend::Mysql(mysql), cur, None, ver)
            }
            ConnectionOptions::Postgresql(opts) => {
                let (pg, ver) = PostgresBackend::connect(PostgresConnectParams {
                    connect_host,
                    connect_port,
                    username: profile.username.clone(),
                    password,
                    default_database: opts.default_database.clone(),
                    default_schema: opts.default_schema.clone(),
                    tls_mode: opts.tls_mode,
                    ca_cert_path: opts.ca_cert_path.clone(),
                })
                .await?;
                let cur = Some(pg.current_database());
                let sch = Some(pg.default_schema());
                (DbBackend::Postgres(pg), cur, sch, ver)
            }
            _ => {
                return Err(AppError::validation("数据库连接扩展参数与协议类型不匹配"));
            }
        };

        let session_id = new_id();
        let info = DbSessionInfo {
            session_id: session_id.clone(),
            connection_id: profile.id,
            connection_name: profile.name,
            kind: engine_kind,
            host: profile.host,
            port: profile.port,
            current_database,
            default_schema,
            environment_tag: profile.environment_tag,
            read_only: profile.read_only,
            via_ssh_tunnel: tunnel_lease.is_some(),
            server_version,
        };

        let active = Arc::new(ActiveDbSession {
            info: info.clone(),
            backend,
            _tunnel_lease: tunnel_lease,
            session_cancel,
            recent_results: Mutex::new(VecDeque::with_capacity(MAX_CACHED_RESULTS_PER_SESSION)),
        });
        self.sessions.lock().insert(session_id.clone(), active);

        info!(
            module = "database",
            session_id = %session_id,
            kind = ?engine_kind,
            via_ssh_tunnel = info.via_ssh_tunnel,
            "数据库连接会话已建立"
        );
        Ok(info)
    }

    /// 关闭指定数据库连接会话并释放连接池与 SSH 隧道。
    pub async fn close_session(&self, session_id: &str) -> AppResult<()> {
        let removed = self.sessions.lock().remove(session_id);
        if let Some(session) = removed {
            session.session_cancel.cancel();
            match &session.backend {
                DbBackend::Mysql(m) => m.close().await,
                DbBackend::Postgres(p) => p.close().await,
            }
            info!(module = "database", session_id = %session_id, "数据库连接会话已关闭");
        }
        Ok(())
    }

    /// 懒加载库/Schema/表/列/索引/建表 DDL 元数据。
    pub async fn list_metadata(
        &self,
        session_id: &str,
        scope: DbMetadataScope,
        target: DbMetadataTarget,
    ) -> AppResult<Vec<DbMetadataNode>> {
        let session = self.get_session(session_id)?;
        match &session.backend {
            DbBackend::Mysql(m) => m.list_metadata(scope, &target).await,
            DbBackend::Postgres(p) => p.list_metadata(scope, &target).await,
        }
    }

    /// 执行 SQL 查询（内置只读与 `PROD` 二次确认护栏、超时、行数上限、取消及脱敏历史写入）。
    #[allow(clippy::too_many_arguments)]
    pub async fn execute_query(
        &self,
        session_id: &str,
        database: Option<String>,
        sql: &str,
        limit: Option<usize>,
        timeout_ms: Option<u64>,
        confirm_token: Option<String>,
        prod_guard_enabled: bool,
        default_row_limit: usize,
        default_timeout_ms: u64,
    ) -> AppResult<DbQueryResult> {
        let trimmed = sql.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation("SQL 语句不能为空"));
        }

        let session = self.get_session(session_id)?;
        let safety = evaluate_sql_safety(
            trimmed,
            session.info.environment_tag,
            session.info.read_only,
            prod_guard_enabled,
        );

        match safety.decision {
            SafetyDecision::BlockReadonly => {
                return Err(AppError::new(ErrorCode::WaDbReadonlyBlocked, safety.reason));
            }
            SafetyDecision::RequireConfirm => {
                let digest = hash_statement(trimmed);
                let approved = confirm_token
                    .as_deref()
                    .is_some_and(|tok| self.consume_confirm_token(tok, session_id, &digest));

                if !approved {
                    let issued = safety.confirm_token.unwrap_or_else(new_id);
                    self.store_confirm_token(&issued, session_id, digest);
                    return Err(AppError::new(ErrorCode::WaDbSafetyBlocked, safety.reason)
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

        let query_id = new_id();
        let row_limit = limit.unwrap_or(default_row_limit).clamp(1, 50_000);
        let eff_timeout = timeout_ms
            .unwrap_or(default_timeout_ms)
            .clamp(1_000, 600_000);
        let query_cancel = session.session_cancel.child_token();

        self.running_queries
            .lock()
            .insert(query_id.clone(), query_cancel.clone());

        let result = match &session.backend {
            DbBackend::Mysql(m) => {
                m.execute_query(
                    &query_id,
                    database.as_deref(),
                    trimmed,
                    &safety.statement_type,
                    row_limit,
                    eff_timeout,
                    query_cancel,
                )
                .await
            }
            DbBackend::Postgres(p) => {
                p.execute_query(
                    &query_id,
                    database.as_deref(),
                    trimmed,
                    &safety.statement_type,
                    row_limit,
                    eff_timeout,
                    query_cancel,
                )
                .await
            }
        };

        self.running_queries.lock().remove(&query_id);

        match result {
            Ok(res) => {
                let _ = self
                    .history
                    .record_query_history(RecordQueryHistoryInput {
                        connection_id: Some(session.info.connection_id.clone()),
                        module: ModuleId::Database,
                        database_name: res.database.clone().or(database),
                        statement: trimmed.to_string(),
                        status: "SUCCESS".to_string(),
                        duration_ms: res.execution_ms,
                        row_count: if res.row_count > 0 {
                            res.row_count as u64
                        } else {
                            res.affected_rows
                        },
                    })
                    .await;

                let mut cache = session.recent_results.lock();
                if cache.len() >= MAX_CACHED_RESULTS_PER_SESSION {
                    cache.pop_front();
                }
                cache.push_back(res.clone());
                Ok(res)
            }
            Err(err) => {
                let status = if err.code == ErrorCode::WaOperationCanceled {
                    "CANCELED"
                } else {
                    "FAILED"
                };
                let _ = self
                    .history
                    .record_query_history(RecordQueryHistoryInput {
                        connection_id: Some(session.info.connection_id.clone()),
                        module: ModuleId::Database,
                        database_name: database.or_else(|| session.info.current_database.clone()),
                        statement: trimmed.to_string(),
                        status: status.to_string(),
                        duration_ms: 0,
                        row_count: 0,
                    })
                    .await;
                Err(err)
            }
        }
    }

    /// 主动取消正在运行的 SQL 查询。
    pub async fn cancel_query(&self, session_id: &str, query_id: &str) -> AppResult<()> {
        if let Some(cancel) = self.running_queries.lock().get(query_id).cloned() {
            cancel.cancel();
        }
        if let Ok(session) = self.get_session(session_id) {
            match &session.backend {
                DbBackend::Mysql(m) => m.cancel_query(query_id).await?,
                DbBackend::Postgres(p) => p.cancel_query(query_id).await?,
            }
        }
        Ok(())
    }

    /// 导出缓存的查询结果集至本地文件（CSV / JSON / SQL INSERT）。
    pub async fn export_result(
        &self,
        session_id: &str,
        query_id: &str,
        format: DbExportFormat,
        target_path: &Path,
        table_hint: Option<String>,
    ) -> AppResult<DbExportResult> {
        let session = self.get_session(session_id)?;
        let snapshot = {
            let cache = session.recent_results.lock();
            cache.iter().rev().find(|r| r.query_id == query_id).cloned()
        }
        .ok_or_else(|| AppError::not_found("未找到对应的查询结果缓存（请重新执行查询后再导出）"))?;

        let kind = session.info.kind;
        let path_buf = target_path.to_path_buf();
        tokio::task::spawn_blocking(move || {
            export_query_result_to_file(&snapshot, kind, format, &path_buf, table_hint.as_deref())
        })
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaInternalTaskPanicked,
                format!("导出结果集线程异常：{err}"),
            )
        })?
    }

    /// 查询本地脱敏 SQL 执行历史。
    pub async fn list_history(
        &self,
        connection_id: Option<String>,
        keyword: Option<String>,
        limit: usize,
    ) -> AppResult<Vec<QueryHistoryItem>> {
        self.history
            .list_query_history(Some(ModuleId::Database), connection_id, keyword, limit)
            .await
    }

    fn get_session(&self, session_id: &str) -> AppResult<Arc<ActiveDbSession>> {
        self.sessions
            .lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaSessionNotFound,
                    "数据库连接会话不存在或已关闭，请重新连接",
                )
            })
    }

    fn store_confirm_token(&self, token: &str, session_id: &str, sql_digest: String) {
        let now = Instant::now();
        let mut map = self.confirm_tokens.lock();
        map.retain(|_, v| v.expires_at > now);
        map.insert(
            token.to_string(),
            PendingConfirmToken {
                session_id: session_id.to_string(),
                sql_digest,
                expires_at: now + CONFIRM_TOKEN_TTL,
            },
        );
    }

    fn consume_confirm_token(&self, token: &str, session_id: &str, sql_digest: &str) -> bool {
        let now = Instant::now();
        let mut map = self.confirm_tokens.lock();
        map.retain(|_, v| v.expires_at > now);
        if let Some(entry) = map.get(token) {
            if entry.session_id == session_id && entry.sql_digest == sql_digest {
                map.remove(token);
                return true;
            }
        }
        false
    }
}

fn hash_statement(sql: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(sql.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[async_trait]
impl SessionLifecycle for DbEngineManager {
    fn module_name(&self) -> &'static str {
        "database"
    }

    fn active_count(&self) -> usize {
        self.sessions.lock().len()
    }

    async fn shutdown_all(&self) {
        let sessions: Vec<Arc<ActiveDbSession>> = {
            let mut map = self.sessions.lock();
            map.drain().map(|(_, s)| s).collect()
        };
        for s in sessions {
            s.session_cancel.cancel();
            match &s.backend {
                DbBackend::Mysql(m) => m.close().await,
                DbBackend::Postgres(p) => p.close().await,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wa_core::{ConnectionProfile, EnvironmentTag, SecretRef};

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
    fn test_confirm_token_single_use_and_statement_binding() {
        let mgr = DbEngineManager::new(
            Arc::new(DummyLookup),
            Arc::new(DummySecrets),
            Arc::new(DummyTunnel),
            Arc::new(DummyHistory),
            CancellationToken::new(),
        );
        let digest = hash_statement("DROP TABLE audit_logs;");
        mgr.store_confirm_token("tok-1", "sess-a", digest.clone());

        // 会话或语句不匹配时拒绝放行
        assert!(!mgr.consume_confirm_token("tok-1", "sess-b", &digest));
        assert!(!mgr.consume_confirm_token("tok-1", "sess-a", &hash_statement("TRUNCATE x;")));

        // 首次匹配放行，二次复用被拒绝
        assert!(mgr.consume_confirm_token("tok-1", "sess-a", &digest));
        assert!(!mgr.consume_confirm_token("tok-1", "sess-a", &digest));
    }

    #[test]
    fn test_env_tag_available_for_guard_checks() {
        let check =
            evaluate_sql_safety("TRUNCATE TABLE orders;", EnvironmentTag::Prod, false, true);
        assert_eq!(check.decision, SafetyDecision::RequireConfirm);
    }
}
