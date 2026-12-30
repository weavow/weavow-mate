//! 纯 Rust 异步 PostgreSQL 执行与元数据探查后端（基于 `tokio-postgres` + `tokio-postgres-rustls`）。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{pin_mut, StreamExt};
use parking_lot::{Mutex, RwLock};
use secrecy::{ExposeSecret, SecretString};
use tokio::time::timeout;
use tokio_postgres::{CancelToken, Client, Config, NoTls, SimpleQueryMessage};
use tokio_postgres_rustls::MakeRustlsConnect;
use tokio_util::sync::CancellationToken;
use tracing::warn;
use wa_core::{redact_sensitive_text, AppError, AppResult, ErrorCode, TlsMode};

use crate::model::{
    DbColumnMeta, DbMetadataNode, DbMetadataScope, DbMetadataTarget, DbQueryResult,
};
use crate::tls::build_rustls_client_config;

/// PostgreSQL 建连参数。
#[derive(Clone)]
pub struct PostgresConnectParams {
    /// 实际 TCP 目标地址（直连主机或 SSH 本地回环 `127.0.0.1`）。
    pub connect_host: String,
    /// 实际 TCP 端口。
    pub connect_port: u16,
    /// 用户名。
    pub username: Option<String>,
    /// 密码（仅内存持有）。
    pub password: Option<SecretString>,
    /// 默认数据库名（通常为 `postgres`）。
    pub default_database: Option<String>,
    /// 默认 Schema（通常为 `public`）。
    pub default_schema: Option<String>,
    /// TLS 模式。
    pub tls_mode: TlsMode,
    /// 自定义 CA 证书路径。
    pub ca_cert_path: Option<String>,
}

struct PgClientHandle {
    client: Arc<Client>,
    cancel_token: CancelToken,
    driver_cancel: CancellationToken,
}

impl PgClientHandle {
    fn shutdown(&self) {
        self.driver_cancel.cancel();
    }
}

/// 活跃 PostgreSQL 会话后端（按库按需缓存 `Client` 句柄，支持无缝切库与 `CancelToken` 取消）。
pub struct PostgresBackend {
    params: PostgresConnectParams,
    current_database: RwLock<String>,
    default_schema: String,
    clients: RwLock<HashMap<String, Arc<PgClientHandle>>>,
    active_cancels: Mutex<HashMap<String, CancelToken>>,
}

impl PostgresBackend {
    /// 建立 PostgreSQL 初始连接并返回服务端版本摘要。
    pub async fn connect(params: PostgresConnectParams) -> AppResult<(Self, String)> {
        let initial_db = params
            .default_database
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "postgres".to_string());
        let default_schema = params
            .default_schema
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "public".to_string());

        let handle = open_pg_client(&params, &initial_db).await?;
        let version = handle
            .client
            .query_one("SELECT version()", &[])
            .await
            .map(|r| r.get::<_, String>(0))
            .unwrap_or_else(|_| "PostgreSQL".to_string());

        let mut clients = HashMap::new();
        clients.insert(initial_db.clone(), handle);

        Ok((
            Self {
                params,
                current_database: RwLock::new(initial_db),
                default_schema,
                clients: RwLock::new(clients),
                active_cancels: Mutex::new(HashMap::new()),
            },
            shorten_pg_version(&version),
        ))
    }

    /// 返回当前数据库名。
    pub fn current_database(&self) -> String {
        self.current_database.read().clone()
    }

    /// 返回默认 Schema 名。
    pub fn default_schema(&self) -> String {
        self.default_schema.clone()
    }

    async fn get_or_open_client(
        &self,
        database: Option<&str>,
    ) -> AppResult<(String, Arc<PgClientHandle>)> {
        let db_name = database
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| self.current_database());

        if let Some(existing) = self.clients.read().get(&db_name).cloned() {
            if !existing.client.is_closed() {
                *self.current_database.write() = db_name.clone();
                return Ok((db_name, existing));
            }
        }

        let handle = open_pg_client(&self.params, &db_name).await?;
        self.clients.write().insert(db_name.clone(), handle.clone());
        *self.current_database.write() = db_name.clone();
        Ok((db_name, handle))
    }

    /// 懒加载库 / Schema / 表 / 列 / 索引 / 建表 DDL 元数据。
    pub async fn list_metadata(
        &self,
        scope: DbMetadataScope,
        target: &DbMetadataTarget,
    ) -> AppResult<Vec<DbMetadataNode>> {
        let (db_name, handle) = self.get_or_open_client(target.database.as_deref()).await?;
        let schema_name = target
            .schema
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.default_schema);

        match scope {
            DbMetadataScope::Databases => {
                let rows = handle
                    .client
                    .query(
                        "SELECT datname FROM pg_database WHERE datistemplate = false ORDER BY datname",
                        &[],
                    )
                    .await
                    .map_err(map_pg_query_error)?;
                Ok(rows
                    .into_iter()
                    .map(|r| {
                        let name: String = r.get(0);
                        DbMetadataNode {
                            kind: "DATABASE".to_string(),
                            database: Some(name.clone()),
                            name,
                            schema: None,
                            data_type: None,
                            nullable: None,
                            is_primary_key: None,
                            default_value: None,
                            extra: None,
                            comment: None,
                            ddl: None,
                        }
                    })
                    .collect())
            }
            DbMetadataScope::Schemas => {
                let rows = handle
                    .client
                    .query(
                        "SELECT schema_name
                         FROM information_schema.schemata
                         WHERE schema_name NOT LIKE 'pg_toast%'
                           AND schema_name NOT LIKE 'pg_temp%'
                         ORDER BY schema_name",
                        &[],
                    )
                    .await
                    .map_err(map_pg_query_error)?;
                Ok(rows
                    .into_iter()
                    .map(|r| {
                        let name: String = r.get(0);
                        DbMetadataNode {
                            kind: "SCHEMA".to_string(),
                            schema: Some(name.clone()),
                            name,
                            database: Some(db_name.clone()),
                            data_type: None,
                            nullable: None,
                            is_primary_key: None,
                            default_value: None,
                            extra: None,
                            comment: None,
                            ddl: None,
                        }
                    })
                    .collect())
            }
            DbMetadataScope::Tables => {
                let rows = handle
                    .client
                    .query(
                        "SELECT table_name, table_type
                         FROM information_schema.tables
                         WHERE table_schema = $1
                         ORDER BY table_type, table_name",
                        &[&schema_name],
                    )
                    .await
                    .map_err(map_pg_query_error)?;
                Ok(rows
                    .into_iter()
                    .map(|r| {
                        let name: String = r.get(0);
                        let ttype: String = r.get(1);
                        DbMetadataNode {
                            kind: if ttype.to_ascii_uppercase().contains("VIEW") {
                                "VIEW".to_string()
                            } else {
                                "TABLE".to_string()
                            },
                            name,
                            database: Some(db_name.clone()),
                            schema: Some(schema_name.to_string()),
                            data_type: Some(ttype),
                            nullable: None,
                            is_primary_key: None,
                            default_value: None,
                            extra: None,
                            comment: None,
                            ddl: None,
                        }
                    })
                    .collect())
            }
            DbMetadataScope::Columns => {
                let table = target
                    .table
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::validation("查询列信息需要指定表名"))?;
                query_pg_columns(&handle.client, &db_name, schema_name, table).await
            }
            DbMetadataScope::Indexes => {
                let table = target
                    .table
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::validation("查询索引信息需要指定表名"))?;
                query_pg_indexes(&handle.client, &db_name, schema_name, table).await
            }
            DbMetadataScope::TableDdl => {
                let table = target
                    .table
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::validation("查询建表 DDL 需要指定表名"))?;

                let cols = query_pg_columns(&handle.client, &db_name, schema_name, table).await?;
                let idxs = query_pg_indexes(&handle.client, &db_name, schema_name, table).await?;
                let ddl = synthesize_postgres_ddl(schema_name, table, &cols, &idxs);

                Ok(vec![DbMetadataNode {
                    kind: "DDL".to_string(),
                    name: table.to_string(),
                    database: Some(db_name),
                    schema: Some(schema_name.to_string()),
                    data_type: None,
                    nullable: None,
                    is_primary_key: None,
                    default_value: None,
                    extra: None,
                    comment: None,
                    ddl: Some(ddl),
                }])
            }
        }
    }

    /// 执行 SQL（使用 `simple_query_raw` 文本协议流式拉取，确保 `BIGINT`/`NUMERIC`/`JSONB` 零精度丢失）。
    #[allow(clippy::too_many_arguments)]
    pub async fn execute_query(
        &self,
        query_id: &str,
        database: Option<&str>,
        sql: &str,
        statement_type: &str,
        row_limit: usize,
        timeout_ms: u64,
        cancel: CancellationToken,
    ) -> AppResult<DbQueryResult> {
        let start = Instant::now();
        let (db_name, handle) = self.get_or_open_client(database).await?;
        let pg_cancel = handle.cancel_token.clone();

        self.active_cancels
            .lock()
            .insert(query_id.to_string(), pg_cancel.clone());

        let exec_future = async {
            let stream = handle
                .client
                .simple_query_raw(sql)
                .await
                .map_err(map_pg_query_error)?;
            pin_mut!(stream);

            let mut columns: Vec<DbColumnMeta> = Vec::new();
            let mut rows: Vec<Vec<Option<String>>> = Vec::new();
            let mut affected_rows: u64 = 0;
            let mut truncated = false;

            while let Some(item) = stream.next().await {
                match item.map_err(map_pg_query_error)? {
                    SimpleQueryMessage::RowDescription(desc) => {
                        columns = desc
                            .iter()
                            .map(|c| DbColumnMeta {
                                name: c.name().to_string(),
                                type_name: "PG".to_string(),
                            })
                            .collect();
                        rows.clear();
                        truncated = false;
                    }
                    SimpleQueryMessage::Row(row) => {
                        if columns.is_empty() {
                            columns = row
                                .columns()
                                .iter()
                                .map(|c| DbColumnMeta {
                                    name: c.name().to_string(),
                                    type_name: "PG".to_string(),
                                })
                                .collect();
                        }
                        if rows.len() >= row_limit {
                            truncated = true;
                            continue;
                        }
                        let mut cells = Vec::with_capacity(columns.len());
                        for idx in 0..columns.len() {
                            cells.push(row.get(idx).map(ToString::to_string));
                        }
                        rows.push(cells);
                    }
                    SimpleQueryMessage::CommandComplete(count) => {
                        affected_rows = count;
                    }
                    _ => {}
                }
            }

            Ok::<DbQueryResult, AppError>(DbQueryResult {
                query_id: query_id.to_string(),
                row_count: rows.len(),
                columns,
                rows,
                affected_rows,
                truncated,
                execution_ms: start.elapsed().as_millis() as u64,
                statement_type: statement_type.to_string(),
                database: Some(db_name.clone()),
                message: None,
            })
        };

        let outcome = tokio::select! {
            _ = cancel.cancelled() => {
                self.dispatch_pg_cancel(&pg_cancel).await;
                Err(AppError::new(ErrorCode::WaOperationCanceled, "PostgreSQL 查询已由用户主动取消"))
            }
            res = timeout(Duration::from_millis(timeout_ms.max(1000)), exec_future) => {
                match res {
                    Ok(inner) => inner,
                    Err(_) => {
                        self.dispatch_pg_cancel(&pg_cancel).await;
                        Err(AppError::new(
                            ErrorCode::WaOperationTimeout,
                            format!("PostgreSQL 执行超过 {timeout_ms}ms 超时上限，已发送 CancelToken 中止"),
                        ))
                    }
                }
            }
        };

        self.active_cancels.lock().remove(query_id);
        outcome
    }

    /// 主动取消运行中的 PostgreSQL 查询。
    pub async fn cancel_query(&self, query_id: &str) -> AppResult<()> {
        let token = self.active_cancels.lock().get(query_id).cloned();
        if let Some(tok) = token {
            self.dispatch_pg_cancel(&tok).await;
        }
        Ok(())
    }

    async fn dispatch_pg_cancel(&self, token: &CancelToken) {
        if self.params.tls_mode == TlsMode::Disabled {
            let _ = token.cancel_query(NoTls).await;
        } else if let Ok(cfg) =
            build_rustls_client_config(self.params.tls_mode, self.params.ca_cert_path.as_deref())
        {
            let _ = token.cancel_query(MakeRustlsConnect::new(cfg)).await;
        }
    }

    /// 优雅关闭全部按库打开的 PostgreSQL 客户端后台驱动任务。
    pub async fn close(&self) {
        let handles: Vec<Arc<PgClientHandle>> = {
            let mut map = self.clients.write();
            map.drain().map(|(_, h)| h).collect()
        };
        for handle in handles {
            handle.shutdown();
        }
    }
}

async fn open_pg_client(
    params: &PostgresConnectParams,
    database: &str,
) -> AppResult<Arc<PgClientHandle>> {
    let mut cfg = Config::new();
    cfg.host(&params.connect_host);
    cfg.port(params.connect_port);
    cfg.dbname(database);
    cfg.connect_timeout(Duration::from_secs(12));
    if let Some(ref user) = params.username {
        cfg.user(user);
    }
    if let Some(ref pass) = params.password {
        cfg.password(pass.expose_secret());
    }

    let driver_cancel = CancellationToken::new();
    let driver_cancel_child = driver_cancel.clone();

    let client = if params.tls_mode == TlsMode::Disabled {
        let (client, connection) = timeout(Duration::from_secs(12), cfg.connect(NoTls))
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    "连接 PostgreSQL 超时（12 秒），请检查网络或 SSH 隧道",
                )
            })?
            .map_err(map_pg_connect_error)?;

        tokio::spawn(async move {
            tokio::select! {
                _ = driver_cancel_child.cancelled() => {}
                res = connection => {
                    if let Err(err) = res {
                        warn!(module = "database", error = %redact_sensitive_text(&err.to_string()), "PostgreSQL 连接后台驱动退出");
                    }
                }
            }
        });
        client
    } else {
        let tls_cfg = build_rustls_client_config(params.tls_mode, params.ca_cert_path.as_deref())?;
        let tls = MakeRustlsConnect::new(tls_cfg);
        let (client, connection) = timeout(Duration::from_secs(12), cfg.connect(tls))
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    "建立 PostgreSQL TLS 连接超时（12 秒）",
                )
            })?
            .map_err(map_pg_connect_error)?;

        tokio::spawn(async move {
            tokio::select! {
                _ = driver_cancel_child.cancelled() => {}
                res = connection => {
                    if let Err(err) = res {
                        warn!(module = "database", error = %redact_sensitive_text(&err.to_string()), "PostgreSQL TLS 后台驱动退出");
                    }
                }
            }
        });
        client
    };

    let cancel_token = client.cancel_token();
    Ok(Arc::new(PgClientHandle {
        client: Arc::new(client),
        cancel_token,
        driver_cancel,
    }))
}

async fn query_pg_columns(
    client: &Client,
    db_name: &str,
    schema_name: &str,
    table: &str,
) -> AppResult<Vec<DbMetadataNode>> {
    let rows = client
        .query(
            "SELECT c.column_name,
                    format_type(a.atttypid, a.atttypmod) AS formatted_type,
                    c.is_nullable,
                    c.column_default,
                    EXISTS (
                        SELECT 1
                        FROM pg_index i
                        WHERE i.indrelid = cls.oid
                          AND i.indisprimary
                          AND a.attnum = ANY(i.indkey)
                    ) AS is_pk,
                    col_description(cls.oid, a.attnum) AS col_comment
             FROM information_schema.columns c
             JOIN pg_namespace ns ON ns.nspname = c.table_schema
             JOIN pg_class cls ON cls.relname = c.table_name AND cls.relnamespace = ns.oid
             JOIN pg_attribute a ON a.attrelid = cls.oid AND a.attname = c.column_name
             WHERE c.table_schema = $1 AND c.table_name = $2
             ORDER BY c.ordinal_position",
            &[&schema_name, &table],
        )
        .await
        .map_err(map_pg_query_error)?;

    Ok(rows
        .into_iter()
        .map(|r| DbMetadataNode {
            kind: "COLUMN".to_string(),
            name: r.get(0),
            database: Some(db_name.to_string()),
            schema: Some(schema_name.to_string()),
            data_type: Some(r.get(1)),
            nullable: Some(r.get::<_, String>(2).eq_ignore_ascii_case("YES")),
            default_value: r.get(3),
            is_primary_key: Some(r.get(4)),
            extra: None,
            comment: r.get(5),
            ddl: None,
        })
        .collect())
}

async fn query_pg_indexes(
    client: &Client,
    db_name: &str,
    schema_name: &str,
    table: &str,
) -> AppResult<Vec<DbMetadataNode>> {
    let rows = client
        .query(
            "SELECT indexname, indexdef
             FROM pg_indexes
             WHERE schemaname = $1 AND tablename = $2
             ORDER BY indexname",
            &[&schema_name, &table],
        )
        .await
        .map_err(map_pg_query_error)?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let name: String = r.get(0);
            let def: String = r.get(1);
            DbMetadataNode {
                kind: "INDEX".to_string(),
                is_primary_key: Some(name.ends_with("_pkey")),
                name,
                database: Some(db_name.to_string()),
                schema: Some(schema_name.to_string()),
                data_type: Some(if def.to_ascii_uppercase().contains("UNIQUE") {
                    "UNIQUE".to_string()
                } else {
                    "INDEX".to_string()
                }),
                nullable: None,
                default_value: None,
                extra: Some(def),
                comment: None,
                ddl: None,
            }
        })
        .collect())
}

fn shorten_pg_version(raw: &str) -> String {
    raw.split(" on ").next().unwrap_or(raw).trim().to_string()
}

fn synthesize_postgres_ddl(
    schema: &str,
    table: &str,
    cols: &[DbMetadataNode],
    idxs: &[DbMetadataNode],
) -> String {
    let mut lines = Vec::new();
    let mut pk_cols = Vec::new();

    for col in cols {
        let dtype = col.data_type.as_deref().unwrap_or("text");
        let not_null = if col.nullable == Some(false) {
            " NOT NULL"
        } else {
            ""
        };
        let default_part = col
            .default_value
            .as_deref()
            .map(|d| format!(" DEFAULT {d}"))
            .unwrap_or_default();
        lines.push(format!(
            "    \"{}\" {dtype}{default_part}{not_null}",
            col.name.replace('"', "\"\"")
        ));
        if col.is_primary_key == Some(true) {
            pk_cols.push(format!("\"{}\"", col.name.replace('"', "\"\"")));
        }
    }

    if !pk_cols.is_empty() {
        lines.push(format!("    PRIMARY KEY ({})", pk_cols.join(", ")));
    }

    let mut ddl = format!(
        "CREATE TABLE \"{}\".\"{}\" (\n{}\n);",
        schema.replace('"', "\"\""),
        table.replace('"', "\"\""),
        lines.join(",\n")
    );

    for idx in idxs {
        if idx.is_primary_key == Some(true) {
            continue;
        }
        if let Some(def) = &idx.extra {
            ddl.push_str("\n\n");
            ddl.push_str(def);
            if !def.ends_with(';') {
                ddl.push(';');
            }
        }
    }

    ddl
}

fn map_pg_connect_error(err: tokio_postgres::Error) -> AppError {
    let safe = redact_sensitive_text(&err.to_string());
    let lower = safe.to_ascii_lowercase();
    if lower.contains("password authentication failed")
        || lower.contains("role")
        || lower.contains("auth")
    {
        AppError::new(
            ErrorCode::WaDbAuthFailed,
            format!("PostgreSQL 认证失败：{safe}"),
        )
    } else if lower.contains("tls") || lower.contains("ssl") || lower.contains("certificate") {
        AppError::new(
            ErrorCode::WaNetTlsHandshakeFailed,
            format!("PostgreSQL TLS 握手失败：{safe}"),
        )
    } else {
        AppError::new(
            ErrorCode::WaNetConnectFailed,
            format!("连接 PostgreSQL 失败：{safe}"),
        )
    }
}

fn map_pg_query_error(err: tokio_postgres::Error) -> AppError {
    let detail = err
        .as_db_error()
        .map(|db| {
            let mut s = format!("[{}] {}", db.code().code(), db.message());
            if let Some(d) = db.detail() {
                s.push_str(&format!(" — {d}"));
            }
            if let Some(h) = db.hint() {
                s.push_str(&format!("（提示：{h}）"));
            }
            s
        })
        .unwrap_or_else(|| err.to_string());
    AppError::new(
        ErrorCode::WaDbQueryFailed,
        format!("PostgreSQL 执行报错：{}", redact_sensitive_text(&detail)),
    )
}
