//! 纯 Rust 异步 MySQL / MariaDB 执行与元数据探查后端（基于 `mysql_async` + `rustls-ring`）。

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use mysql_async::prelude::*;
use mysql_async::{
    OptsBuilder, Pool, PoolConstraints, PoolOpts, Row, SslOpts, Value as MysqlValue,
};
use parking_lot::{Mutex, RwLock};
use secrecy::{ExposeSecret, SecretString};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use wa_core::{redact_sensitive_text, AppError, AppResult, ErrorCode, TlsMode};

use crate::model::{
    DbColumnMeta, DbMetadataNode, DbMetadataScope, DbMetadataTarget, DbQueryResult,
};
use crate::tls::{ensure_rustls_provider, expand_tilde_path};

/// 单个二进制单元格最大展示字节数（超出则附加截断提示，避免大 BLOB 撑爆 IPC）。
const MAX_BINARY_PREVIEW_BYTES: usize = 2048;

/// `information_schema.COLUMNS` 查询结果元组类型别名。
type MysqlColumnRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
);

/// MySQL 建连参数。
pub struct MysqlConnectParams {
    /// 实际 TCP 目标地址（直连主机或 SSH 本地回环 `127.0.0.1`）。
    pub connect_host: String,
    /// 实际 TCP 端口。
    pub connect_port: u16,
    /// 用户名。
    pub username: Option<String>,
    /// 密码（仅内存短暂持有）。
    pub password: Option<SecretString>,
    /// 默认数据库名。
    pub default_database: Option<String>,
    /// TLS 模式。
    pub tls_mode: TlsMode,
    /// 自定义 CA 证书路径。
    pub ca_cert_path: Option<String>,
}

/// 活跃 MySQL 连接池与运行中查询取消表。
pub struct MysqlBackend {
    pool: Pool,
    current_database: RwLock<Option<String>>,
    active_conn_ids: Mutex<HashMap<String, u32>>,
}

impl MysqlBackend {
    /// 建立 MySQL / MariaDB 连接池并返回服务端版本号。
    pub async fn connect(params: MysqlConnectParams) -> AppResult<(Self, String)> {
        ensure_rustls_provider();

        let mut pool_opts = PoolOpts::default();
        if let Some(constraints) = PoolConstraints::new(0, 4) {
            pool_opts = pool_opts.with_constraints(constraints);
        }

        let mut opts = OptsBuilder::default()
            .ip_or_hostname(params.connect_host)
            .tcp_port(params.connect_port)
            .user(params.username)
            .pass(
                params
                    .password
                    .as_ref()
                    .map(|s| s.expose_secret().to_string()),
            )
            .db_name(params.default_database.clone())
            .pool_opts(pool_opts);

        match params.tls_mode {
            TlsMode::Disabled => {}
            TlsMode::Required => {
                let mut ssl = SslOpts::default().with_danger_skip_domain_validation(true);
                if let Some(ca) = params
                    .ca_cert_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    ssl = ssl.with_root_certs(vec![PathBuf::from(expand_tilde_path(ca)).into()]);
                }
                opts = opts.ssl_opts(ssl);
            }
            TlsMode::VerifyFull => {
                let mut ssl = SslOpts::default();
                if let Some(ca) = params
                    .ca_cert_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    ssl = ssl.with_root_certs(vec![PathBuf::from(expand_tilde_path(ca)).into()]);
                }
                opts = opts.ssl_opts(ssl);
            }
            TlsMode::InsecureSkipVerify => {
                let ssl = SslOpts::default()
                    .with_danger_accept_invalid_certs(true)
                    .with_danger_skip_domain_validation(true);
                opts = opts.ssl_opts(ssl);
            }
        }

        let pool = Pool::new(opts);
        let mut conn = timeout(Duration::from_secs(12), pool.get_conn())
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    "连接 MySQL 超时（12 秒），请检查网络、防火墙或 SSH 隧道",
                )
            })?
            .map_err(map_mysql_connect_error)?;

        let version: Option<String> = conn
            .query_first("SELECT VERSION()")
            .await
            .map_err(map_mysql_query_error)?;
        let current_db: Option<String> = conn
            .query_first("SELECT DATABASE()")
            .await
            .ok()
            .flatten()
            .or(params.default_database);

        drop(conn);

        Ok((
            Self {
                pool,
                current_database: RwLock::new(current_db),
                active_conn_ids: Mutex::new(HashMap::new()),
            },
            version.unwrap_or_else(|| "MySQL".to_string()),
        ))
    }

    /// 返回当前激活数据库名。
    pub fn current_database(&self) -> Option<String> {
        self.current_database.read().clone()
    }

    /// 懒加载库 / 表 / 列 / 索引 / 建表 DDL 元数据。
    pub async fn list_metadata(
        &self,
        scope: DbMetadataScope,
        target: &DbMetadataTarget,
    ) -> AppResult<Vec<DbMetadataNode>> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(map_mysql_connect_error)?;

        match scope {
            DbMetadataScope::Databases => {
                let dbs: Vec<String> = conn
                    .query("SHOW DATABASES")
                    .await
                    .map_err(map_mysql_query_error)?;
                Ok(dbs
                    .into_iter()
                    .map(|name| DbMetadataNode {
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
                    })
                    .collect())
            }
            DbMetadataScope::Schemas => Ok(Vec::new()),
            DbMetadataScope::Tables => {
                let db = target
                    .database
                    .clone()
                    .or_else(|| self.current_database())
                    .ok_or_else(|| AppError::validation("查询表列表前请先选择目标数据库"))?;

                let rows: Vec<(String, String, Option<String>)> = conn
                    .exec(
                        "SELECT TABLE_NAME, TABLE_TYPE, TABLE_COMMENT
                         FROM information_schema.TABLES
                         WHERE TABLE_SCHEMA = ?
                         ORDER BY TABLE_TYPE, TABLE_NAME",
                        (&db,),
                    )
                    .await
                    .map_err(map_mysql_query_error)?;

                Ok(rows
                    .into_iter()
                    .map(|(name, ttype, comment)| DbMetadataNode {
                        kind: if ttype.to_ascii_uppercase().contains("VIEW") {
                            "VIEW".to_string()
                        } else {
                            "TABLE".to_string()
                        },
                        name,
                        database: Some(db.clone()),
                        schema: None,
                        data_type: Some(ttype),
                        nullable: None,
                        is_primary_key: None,
                        default_value: None,
                        extra: None,
                        comment: comment.filter(|c| !c.is_empty()),
                        ddl: None,
                    })
                    .collect())
            }
            DbMetadataScope::Columns => {
                let db = target
                    .database
                    .clone()
                    .or_else(|| self.current_database())
                    .ok_or_else(|| AppError::validation("查询列信息需要指定数据库"))?;
                let table = target
                    .table
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::validation("查询列信息需要指定表名"))?;

                let rows: Vec<MysqlColumnRow> = conn
                    .exec(
                        "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY,
                                COLUMN_DEFAULT, EXTRA, COLUMN_COMMENT
                         FROM information_schema.COLUMNS
                         WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
                         ORDER BY ORDINAL_POSITION",
                        (&db, table),
                    )
                    .await
                    .map_err(map_mysql_query_error)?;

                Ok(rows
                    .into_iter()
                    .map(
                        |(name, data_type, nullable, key, default_val, extra, comment)| {
                            DbMetadataNode {
                                kind: "COLUMN".to_string(),
                                name,
                                database: Some(db.clone()),
                                schema: None,
                                data_type: Some(data_type),
                                nullable: Some(nullable.eq_ignore_ascii_case("YES")),
                                is_primary_key: Some(key.eq_ignore_ascii_case("PRI")),
                                default_value: default_val,
                                extra: if extra.is_empty() { None } else { Some(extra) },
                                comment: if comment.is_empty() {
                                    None
                                } else {
                                    Some(comment)
                                },
                                ddl: None,
                            }
                        },
                    )
                    .collect())
            }
            DbMetadataScope::Indexes => {
                let db = target
                    .database
                    .clone()
                    .or_else(|| self.current_database())
                    .ok_or_else(|| AppError::validation("查询索引信息需要指定数据库"))?;
                let table = target
                    .table
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::validation("查询索引信息需要指定表名"))?;

                let rows: Vec<(String, i64, String, String)> = conn
                    .exec(
                        "SELECT INDEX_NAME, NON_UNIQUE, INDEX_TYPE,
                                GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX SEPARATOR ', ')
                         FROM information_schema.STATISTICS
                         WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
                         GROUP BY INDEX_NAME, NON_UNIQUE, INDEX_TYPE
                         ORDER BY INDEX_NAME",
                        (&db, table),
                    )
                    .await
                    .map_err(map_mysql_query_error)?;

                Ok(rows
                    .into_iter()
                    .map(|(name, non_unique, idx_type, cols)| DbMetadataNode {
                        kind: "INDEX".to_string(),
                        is_primary_key: Some(name.eq_ignore_ascii_case("PRIMARY")),
                        name,
                        database: Some(db.clone()),
                        schema: None,
                        data_type: Some(if non_unique == 0 {
                            format!("UNIQUE ({idx_type})")
                        } else {
                            idx_type
                        }),
                        nullable: None,
                        default_value: None,
                        extra: Some(cols),
                        comment: None,
                        ddl: None,
                    })
                    .collect())
            }
            DbMetadataScope::TableDdl => {
                let db = target
                    .database
                    .clone()
                    .or_else(|| self.current_database())
                    .ok_or_else(|| AppError::validation("查询建表 DDL 需要指定数据库"))?;
                let table = target
                    .table
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::validation("查询建表 DDL 需要指定表名"))?;

                let sql = format!(
                    "SHOW CREATE TABLE {}.{}",
                    quote_mysql_ident(&db),
                    quote_mysql_ident(table)
                );
                let row: Option<Row> =
                    conn.query_first(sql).await.map_err(map_mysql_query_error)?;
                let ddl_text = row
                    .and_then(|r| r.as_ref(1).and_then(format_mysql_value))
                    .unwrap_or_default();

                Ok(vec![DbMetadataNode {
                    kind: "DDL".to_string(),
                    name: table.to_string(),
                    database: Some(db),
                    schema: None,
                    data_type: None,
                    nullable: None,
                    is_primary_key: None,
                    default_value: None,
                    extra: None,
                    comment: None,
                    ddl: Some(ddl_text),
                }])
            }
        }
    }

    /// 执行 SQL 查询（支持超时、行数截断与 `KILL QUERY` 取消）。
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
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(map_mysql_connect_error)?;

        let effective_db = database
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| self.current_database());

        if let Some(ref db_name) = effective_db {
            let use_sql = format!("USE {}", quote_mysql_ident(db_name));
            conn.query_drop(use_sql)
                .await
                .map_err(map_mysql_query_error)?;
            *self.current_database.write() = Some(db_name.clone());
        }

        let mysql_conn_id = conn.id();
        self.active_conn_ids
            .lock()
            .insert(query_id.to_string(), mysql_conn_id);

        let exec_future = async {
            let mut result = conn.query_iter(sql).await.map_err(map_mysql_query_error)?;
            let columns: Vec<DbColumnMeta> = result
                .columns_ref()
                .iter()
                .map(|c| DbColumnMeta {
                    name: c.name_str().to_string(),
                    type_name: format_mysql_column_type(c.column_type()),
                })
                .collect();

            let mut rows = Vec::new();
            let mut truncated = false;

            if !columns.is_empty() {
                if let Some(mut stream) = result
                    .stream::<Row>()
                    .await
                    .map_err(map_mysql_query_error)?
                {
                    while let Some(item) = stream.next().await {
                        let row = item.map_err(map_mysql_query_error)?;
                        if rows.len() >= row_limit {
                            truncated = true;
                            continue;
                        }
                        let mut cells = Vec::with_capacity(columns.len());
                        for idx in 0..columns.len() {
                            let val = row.as_ref(idx).and_then(format_mysql_value);
                            cells.push(val);
                        }
                        rows.push(cells);
                    }
                }
            }

            let affected_rows = result.affected_rows();
            drop(result);

            Ok::<DbQueryResult, AppError>(DbQueryResult {
                query_id: query_id.to_string(),
                row_count: rows.len(),
                columns,
                rows,
                affected_rows,
                truncated,
                execution_ms: start.elapsed().as_millis() as u64,
                statement_type: statement_type.to_string(),
                database: effective_db.clone(),
                message: None,
            })
        };

        let outcome = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = self.kill_query_by_conn_id(mysql_conn_id).await;
                Err(AppError::new(ErrorCode::WaOperationCanceled, "SQL 查询已由用户主动取消"))
            }
            res = timeout(Duration::from_millis(timeout_ms.max(1000)), exec_future) => {
                match res {
                    Ok(inner) => inner,
                    Err(_) => {
                        let _ = self.kill_query_by_conn_id(mysql_conn_id).await;
                        Err(AppError::new(
                            ErrorCode::WaOperationTimeout,
                            format!("SQL 执行超过 {timeout_ms}ms 超时上限，已发送 KILL QUERY 中止"),
                        ))
                    }
                }
            }
        };

        self.active_conn_ids.lock().remove(query_id);
        outcome
    }

    /// 主动取消正在运行的 MySQL 查询（向服务端发送 `KILL QUERY <conn_id>`）。
    pub async fn cancel_query(&self, query_id: &str) -> AppResult<()> {
        let conn_id = self.active_conn_ids.lock().get(query_id).copied();
        if let Some(cid) = conn_id {
            self.kill_query_by_conn_id(cid).await?;
        }
        Ok(())
    }

    async fn kill_query_by_conn_id(&self, conn_id: u32) -> AppResult<()> {
        let mut control = self
            .pool
            .get_conn()
            .await
            .map_err(map_mysql_connect_error)?;
        let _ = control.query_drop(format!("KILL QUERY {conn_id}")).await;
        Ok(())
    }

    /// 优雅关闭 MySQL 连接池。
    pub async fn close(&self) {
        let _ = self.pool.clone().disconnect().await;
    }
}

/// 将 `mysql_async::Value` 转为无损字符串表示（`BIGINT`/`DECIMAL` 严禁经浮点数中转）。
pub fn format_mysql_value(val: &MysqlValue) -> Option<String> {
    match val {
        MysqlValue::NULL => None,
        MysqlValue::Int(i) => Some(i.to_string()),
        MysqlValue::UInt(u) => Some(u.to_string()),
        MysqlValue::Float(f) => Some(f.to_string()),
        MysqlValue::Double(d) => Some(d.to_string()),
        MysqlValue::Bytes(bytes) => match std::str::from_utf8(bytes) {
            Ok(s) => Some(s.to_string()),
            Err(_) => Some(format_binary_hex(bytes)),
        },
        MysqlValue::Date(year, month, day, hour, minute, second, micros) => {
            if *hour == 0 && *minute == 0 && *second == 0 && *micros == 0 {
                Some(format!("{year:04}-{month:02}-{day:02}"))
            } else if *micros == 0 {
                Some(format!(
                    "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"
                ))
            } else {
                Some(format!(
                    "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{micros:06}"
                ))
            }
        }
        MysqlValue::Time(is_neg, days, hours, minutes, seconds, micros) => {
            let sign = if *is_neg { "-" } else { "" };
            let total_hours = u64::from(*days) * 24 + u64::from(*hours);
            if *micros == 0 {
                Some(format!("{sign}{total_hours:02}:{minutes:02}:{seconds:02}"))
            } else {
                Some(format!(
                    "{sign}{total_hours:02}:{minutes:02}:{seconds:02}.{micros:06}"
                ))
            }
        }
    }
}

fn format_binary_hex(bytes: &[u8]) -> String {
    let slice = if bytes.len() > MAX_BINARY_PREVIEW_BYTES {
        &bytes[..MAX_BINARY_PREVIEW_BYTES]
    } else {
        bytes
    };
    let mut out = String::with_capacity(2 + slice.len() * 2 + 24);
    out.push_str("0x");
    for b in slice {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    if bytes.len() > MAX_BINARY_PREVIEW_BYTES {
        out.push_str(&format!("… ({} bytes)", bytes.len()));
    }
    out
}

fn format_mysql_column_type(col_type: mysql_async::consts::ColumnType) -> String {
    let raw = format!("{col_type:?}");
    raw.strip_prefix("MYSQL_TYPE_").unwrap_or(&raw).to_string()
}

fn quote_mysql_ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn map_mysql_connect_error(err: mysql_async::Error) -> AppError {
    let safe = redact_sensitive_text(&err.to_string());
    let lower = safe.to_ascii_lowercase();
    if lower.contains("access denied") || lower.contains("authentication") {
        AppError::new(ErrorCode::WaDbAuthFailed, format!("MySQL 认证失败：{safe}"))
    } else if lower.contains("tls") || lower.contains("certificate") || lower.contains("ssl") {
        AppError::new(
            ErrorCode::WaNetTlsHandshakeFailed,
            format!("MySQL TLS 握手失败：{safe}"),
        )
    } else {
        AppError::new(
            ErrorCode::WaNetConnectFailed,
            format!("连接 MySQL 失败：{safe}"),
        )
    }
}

fn map_mysql_query_error(err: mysql_async::Error) -> AppError {
    let safe = redact_sensitive_text(&err.to_string());
    AppError::new(
        ErrorCode::WaDbQueryFailed,
        format!("MySQL 执行报错：{safe}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_mysql_values_preserves_bigint_decimal_and_null() {
        assert_eq!(format_mysql_value(&MysqlValue::NULL), None);
        assert_eq!(
            format_mysql_value(&MysqlValue::Int(i64::MAX)),
            Some("9223372036854775807".to_string())
        );
        assert_eq!(
            format_mysql_value(&MysqlValue::UInt(u64::MAX)),
            Some("18446744073709551615".to_string())
        );
        assert_eq!(
            format_mysql_value(&MysqlValue::Bytes(
                b"12345678901234567890.987654321".to_vec()
            )),
            Some("12345678901234567890.987654321".to_string())
        );
        assert_eq!(
            format_mysql_value(&MysqlValue::Date(2026, 12, 28, 9, 30, 5, 0)),
            Some("2026-12-28 09:30:05".to_string())
        );
        assert_eq!(
            format_mysql_value(&MysqlValue::Bytes(vec![0xff, 0x00, 0xab])),
            Some("0xff00ab".to_string())
        );
    }
}
