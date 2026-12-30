//! 基于纯 Rust `redis`（`tokio-rustls-comp`）的异步 Redis 客户端封装。

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use redis::aio::MultiplexedConnection;
use redis::{Client, ConnectionAddr, IntoConnectionInfo, RedisConnectionInfo, Value as RedisValue};
use secrecy::{ExposeSecret, SecretString};
use tokio::time::timeout;
use wa_core::{redact_sensitive_text, AppError, AppResult, ErrorCode, TlsMode};

use crate::model::{
    RedisCommandResult, RedisHashEntry, RedisKeyMutation, RedisKeySummary, RedisKeyType,
    RedisKeyValue, RedisScanPage, RedisStreamEntry, RedisZSetEntry,
};
use crate::parser::{build_namespace_tree, format_redis_value, tokenize_redis_command};

/// Redis 建连参数。
pub struct RedisConnectParams {
    /// 实际 TCP 目标地址（直连主机或 SSH 本地回环 `127.0.0.1`）。
    pub connect_host: String,
    /// 实际 TCP 端口。
    pub connect_port: u16,
    /// 可选 ACL 用户名。
    pub username: Option<String>,
    /// 可选密码。
    pub password: Option<SecretString>,
    /// 初始逻辑库索引（0~15）。
    pub db_index: u32,
    /// TLS 校验模式。
    pub tls_mode: TlsMode,
}

/// 活跃 Redis 异步多路复用客户端。
pub struct RedisBackend {
    conn: MultiplexedConnection,
    db_index: AtomicU32,
}

impl RedisBackend {
    /// 建立 Redis 异步连接并读取服务端版本与 `DBSIZE`。
    pub async fn connect(params: RedisConnectParams) -> AppResult<(Self, String, u64)> {
        let addr = match params.tls_mode {
            TlsMode::Disabled => ConnectionAddr::Tcp(params.connect_host, params.connect_port),
            TlsMode::Required | TlsMode::VerifyFull => ConnectionAddr::TcpTls {
                host: params.connect_host,
                port: params.connect_port,
                insecure: false,
                tls_params: None,
            },
            TlsMode::InsecureSkipVerify => ConnectionAddr::TcpTls {
                host: params.connect_host,
                port: params.connect_port,
                insecure: true,
                tls_params: None,
            },
        };

        let mut redis_cfg = RedisConnectionInfo::default().set_db(i64::from(params.db_index));
        if let Some(user) = params.username.filter(|u| !u.trim().is_empty()) {
            redis_cfg = redis_cfg.set_username(user);
        }
        if let Some(pass) = params.password {
            redis_cfg = redis_cfg.set_password(pass.expose_secret());
        }

        let conn_info = addr
            .into_connection_info()
            .map_err(map_redis_connect_error)?
            .set_redis_settings(redis_cfg);
        let client = Client::open(conn_info).map_err(map_redis_connect_error)?;
        let mut conn = timeout(
            Duration::from_secs(10),
            client.get_multiplexed_async_connection(),
        )
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::WaOperationTimeout,
                "连接 Redis 超时（10 秒），请检查网络、防火墙或 SSH 隧道",
            )
        })?
        .map_err(map_redis_connect_error)?;

        // 读取服务端版本与当前库 Key 数
        let info_text: String = redis::cmd("INFO")
            .arg("server")
            .query_async(&mut conn)
            .await
            .unwrap_or_default();
        let version = extract_redis_version(&info_text).unwrap_or_else(|| "Redis".to_string());
        let db_size: u64 = redis::cmd("DBSIZE")
            .query_async(&mut conn)
            .await
            .unwrap_or(0);

        Ok((
            Self {
                conn,
                db_index: AtomicU32::new(params.db_index),
            },
            version,
            db_size,
        ))
    }

    /// 切换当前会话绑定的逻辑库并返回新库 `DBSIZE`。
    pub async fn select_db(&self, db_index: u32) -> AppResult<u64> {
        let mut conn = self.conn.clone();
        let _: () = redis::cmd("SELECT")
            .arg(db_index)
            .query_async(&mut conn)
            .await
            .map_err(map_redis_cmd_error)?;
        self.db_index.store(db_index, Ordering::Relaxed);
        let db_size: u64 = redis::cmd("DBSIZE")
            .query_async(&mut conn)
            .await
            .unwrap_or(0);
        Ok(db_size)
    }

    /// 返回当前逻辑库编号。
    pub fn current_db(&self) -> u32 {
        self.db_index.load(Ordering::Relaxed)
    }

    /// 基于 `SCAN` 渐进扫描当前库 Key，并经 Pipeline 一次批量查询 `TYPE` 与 `TTL`。
    pub async fn scan_keys(
        &self,
        pattern: &str,
        cursor: &str,
        count: usize,
        delimiter: &str,
    ) -> AppResult<RedisScanPage> {
        let mut conn = self.conn.clone();
        let effective_pattern = if pattern.trim().is_empty() {
            "*"
        } else {
            pattern.trim()
        };
        let scan_count = count.clamp(10, 1000);
        let start_cursor = if cursor.trim().is_empty() {
            "0"
        } else {
            cursor.trim()
        };

        let (next_cursor, raw_keys): (String, Vec<String>) = redis::cmd("SCAN")
            .arg(start_cursor)
            .arg("MATCH")
            .arg(effective_pattern)
            .arg("COUNT")
            .arg(scan_count)
            .query_async(&mut conn)
            .await
            .map_err(map_redis_cmd_error)?;

        let mut summaries = Vec::with_capacity(raw_keys.len());
        if !raw_keys.is_empty() {
            let mut pipe = redis::pipe();
            for key in &raw_keys {
                pipe.cmd("TYPE").arg(key).cmd("TTL").arg(key);
            }
            let meta_values: Vec<RedisValue> = pipe
                .query_async(&mut conn)
                .await
                .map_err(map_redis_cmd_error)?;

            for (idx, key) in raw_keys.into_iter().enumerate() {
                let type_str = meta_values
                    .get(idx * 2)
                    .and_then(value_as_string)
                    .unwrap_or_else(|| "unknown".to_string());
                let ttl = meta_values
                    .get(idx * 2 + 1)
                    .and_then(value_as_i64)
                    .unwrap_or(-1);
                summaries.push(RedisKeySummary {
                    key,
                    key_type: RedisKeyType::from_redis_name(&type_str),
                    ttl_seconds: ttl,
                });
            }
        }

        let tree = build_namespace_tree(&summaries, delimiter);
        let finished = next_cursor == "0";
        Ok(RedisScanPage {
            cursor: next_cursor,
            finished,
            scanned_count: summaries.len(),
            keys: summaries,
            tree,
        })
    }

    /// 读取单个 Key 的元信息与分页值内容。
    pub async fn get_key_value(
        &self,
        key: &str,
        cursor: Option<&str>,
        count: usize,
    ) -> AppResult<RedisKeyValue> {
        let mut conn = self.conn.clone();
        let page_size = count.clamp(10, 500);
        let cur_str = cursor
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("0");

        let type_raw: String = redis::cmd("TYPE")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(map_redis_cmd_error)?;
        if type_raw.eq_ignore_ascii_case("none") {
            return Err(AppError::not_found(format!("Key「{key}」不存在或已过期")));
        }

        let key_type = RedisKeyType::from_redis_name(&type_raw);
        let ttl_seconds: i64 = redis::cmd("TTL")
            .arg(key)
            .query_async(&mut conn)
            .await
            .unwrap_or(-1);
        let encoding: Option<String> = redis::cmd("OBJECT")
            .arg("ENCODING")
            .arg(key)
            .query_async(&mut conn)
            .await
            .ok();

        let mut base = RedisKeyValue {
            key: key.to_string(),
            key_type,
            ttl_seconds,
            encoding,
            total_len: 0,
            cursor: "0".to_string(),
            finished: true,
            string_value: None,
            hash_entries: None,
            list_items: None,
            set_members: None,
            zset_members: None,
            stream_entries: None,
        };

        match key_type {
            RedisKeyType::String => {
                let raw: Vec<u8> = redis::cmd("GET")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
                base.total_len = raw.len() as u64;
                base.string_value = Some(bytes_to_display(&raw));
            }
            RedisKeyType::Hash => {
                let total: u64 = redis::cmd("HLEN")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .unwrap_or(0);
                let (next_cursor, flat): (String, Vec<Vec<u8>>) = redis::cmd("HSCAN")
                    .arg(key)
                    .arg(cur_str)
                    .arg("COUNT")
                    .arg(page_size)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;

                let mut entries = Vec::with_capacity(flat.len() / 2);
                let mut iter = flat.into_iter();
                while let (Some(f), Some(v)) = (iter.next(), iter.next()) {
                    entries.push(RedisHashEntry {
                        field: bytes_to_display(&f),
                        value: bytes_to_display(&v),
                    });
                }
                base.total_len = total;
                base.finished = next_cursor == "0";
                base.cursor = next_cursor;
                base.hash_entries = Some(entries);
            }
            RedisKeyType::List => {
                let total: u64 = redis::cmd("LLEN")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .unwrap_or(0);
                let offset = cur_str.parse::<isize>().unwrap_or(0).max(0);
                let stop = offset + page_size as isize - 1;
                let items: Vec<Vec<u8>> = redis::cmd("LRANGE")
                    .arg(key)
                    .arg(offset)
                    .arg(stop)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;

                let next_offset = offset as u64 + items.len() as u64;
                base.total_len = total;
                base.finished = next_offset >= total || items.is_empty();
                base.cursor = if base.finished {
                    "0".to_string()
                } else {
                    next_offset.to_string()
                };
                base.list_items = Some(items.iter().map(|b| bytes_to_display(b)).collect());
            }
            RedisKeyType::Set => {
                let total: u64 = redis::cmd("SCARD")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .unwrap_or(0);
                let (next_cursor, members): (String, Vec<Vec<u8>>) = redis::cmd("SSCAN")
                    .arg(key)
                    .arg(cur_str)
                    .arg("COUNT")
                    .arg(page_size)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;

                base.total_len = total;
                base.finished = next_cursor == "0";
                base.cursor = next_cursor;
                base.set_members = Some(members.iter().map(|b| bytes_to_display(b)).collect());
            }
            RedisKeyType::Zset => {
                let total: u64 = redis::cmd("ZCARD")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .unwrap_or(0);
                let (next_cursor, flat): (String, Vec<Vec<u8>>) = redis::cmd("ZSCAN")
                    .arg(key)
                    .arg(cur_str)
                    .arg("COUNT")
                    .arg(page_size)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;

                let mut entries = Vec::with_capacity(flat.len() / 2);
                let mut iter = flat.into_iter();
                while let (Some(m), Some(s)) = (iter.next(), iter.next()) {
                    let score = std::str::from_utf8(&s)
                        .ok()
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0);
                    entries.push(RedisZSetEntry {
                        member: bytes_to_display(&m),
                        score,
                    });
                }
                base.total_len = total;
                base.finished = next_cursor == "0";
                base.cursor = next_cursor;
                base.zset_members = Some(entries);
            }
            RedisKeyType::Stream => {
                let total: u64 = redis::cmd("XLEN")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .unwrap_or(0);
                let raw: RedisValue = redis::cmd("XRANGE")
                    .arg(key)
                    .arg("-")
                    .arg("+")
                    .arg("COUNT")
                    .arg(page_size)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
                base.total_len = total;
                base.stream_entries = Some(parse_stream_entries(&raw));
            }
            RedisKeyType::Unknown => {}
        }

        Ok(base)
    }

    /// 执行结构化 Key 写操作（新增/编辑/TTL/重命名/删除）。
    pub async fn mutate_key(&self, key: &str, mutation: &RedisKeyMutation) -> AppResult<()> {
        let mut conn = self.conn.clone();
        match mutation {
            RedisKeyMutation::SetString { value, ttl_seconds } => {
                let mut cmd = redis::cmd("SET");
                cmd.arg(key).arg(value);
                if let Some(ttl) = ttl_seconds {
                    if *ttl > 0 {
                        cmd.arg("EX").arg(*ttl);
                    }
                }
                let _: () = cmd
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Hset { field, value } => {
                let _: i64 = redis::cmd("HSET")
                    .arg(key)
                    .arg(field)
                    .arg(value)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Hdel { field } => {
                let _: i64 = redis::cmd("HDEL")
                    .arg(key)
                    .arg(field)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Lpush { value } => {
                let _: i64 = redis::cmd("LPUSH")
                    .arg(key)
                    .arg(value)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Rpush { value } => {
                let _: i64 = redis::cmd("RPUSH")
                    .arg(key)
                    .arg(value)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Lset { index, value } => {
                let _: () = redis::cmd("LSET")
                    .arg(key)
                    .arg(*index)
                    .arg(value)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Lrem { count, value } => {
                let _: i64 = redis::cmd("LREM")
                    .arg(key)
                    .arg(*count)
                    .arg(value)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Sadd { member } => {
                let _: i64 = redis::cmd("SADD")
                    .arg(key)
                    .arg(member)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Srem { member } => {
                let _: i64 = redis::cmd("SREM")
                    .arg(key)
                    .arg(member)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Zadd { member, score } => {
                let _: i64 = redis::cmd("ZADD")
                    .arg(key)
                    .arg(*score)
                    .arg(member)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Zrem { member } => {
                let _: i64 = redis::cmd("ZREM")
                    .arg(key)
                    .arg(member)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Expire { ttl_seconds } => {
                if *ttl_seconds <= 0 {
                    return Err(AppError::validation(
                        "TTL 秒数必须大于 0（若要永不过期请使用 PERSIST）",
                    ));
                }
                let _: i64 = redis::cmd("EXPIRE")
                    .arg(key)
                    .arg(*ttl_seconds)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Persist => {
                let _: i64 = redis::cmd("PERSIST")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Rename { new_key } => {
                if new_key.trim().is_empty() {
                    return Err(AppError::validation("新 Key 名称不能为空"));
                }
                let _: () = redis::cmd("RENAME")
                    .arg(key)
                    .arg(new_key.trim())
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
            RedisKeyMutation::Del => {
                let _: i64 = redis::cmd("DEL")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .map_err(map_redis_cmd_error)?;
            }
        }
        Ok(())
    }

    /// 在内置 CLI 中执行原始 Redis 命令行并返回可读结果。
    pub async fn execute_command(&self, command_line: &str) -> AppResult<RedisCommandResult> {
        let start = Instant::now();
        let tokens = tokenize_redis_command(command_line)?;
        let Some(cmd_name) = tokens.first() else {
            return Err(AppError::validation("Redis 命令不能为空"));
        };

        let mut cmd = redis::cmd(cmd_name);
        for arg in tokens.iter().skip(1) {
            cmd.arg(arg);
        }

        let mut conn = self.conn.clone();
        match cmd.query_async::<RedisValue>(&mut conn).await {
            Ok(val) => {
                if cmd_name.eq_ignore_ascii_case("SELECT") {
                    if let Some(db) = tokens.get(1).and_then(|s| s.parse::<u32>().ok()) {
                        self.db_index.store(db, Ordering::Relaxed);
                    }
                }
                let (output, value_type) = format_redis_value(&val);
                Ok(RedisCommandResult {
                    command_line: command_line.trim().to_string(),
                    output,
                    value_type,
                    execution_ms: start.elapsed().as_millis() as u64,
                    is_error: false,
                })
            }
            Err(err) => Ok(RedisCommandResult {
                command_line: command_line.trim().to_string(),
                output: format!("(error) {}", redact_sensitive_text(&err.to_string())),
                value_type: "ERROR".to_string(),
                execution_ms: start.elapsed().as_millis() as u64,
                is_error: true,
            }),
        }
    }
}

fn extract_redis_version(info_text: &str) -> Option<String> {
    info_text.lines().find_map(|line| {
        line.strip_prefix("redis_version:")
            .map(|v| format!("Redis {}", v.trim()))
    })
}

fn value_as_string(v: &RedisValue) -> Option<String> {
    match v {
        RedisValue::SimpleString(s) => Some(s.clone()),
        RedisValue::BulkString(b) => std::str::from_utf8(b).ok().map(ToString::to_string),
        _ => None,
    }
}

fn value_as_i64(v: &RedisValue) -> Option<i64> {
    match v {
        RedisValue::Int(i) => Some(*i),
        _ => None,
    }
}

fn bytes_to_display(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let mut hex = String::with_capacity(bytes.len().min(512) * 2 + 24);
            hex.push_str("0x");
            for b in bytes.iter().take(512) {
                use std::fmt::Write;
                let _ = write!(&mut hex, "{b:02x}");
            }
            if bytes.len() > 512 {
                hex.push_str(&format!("… ({} bytes)", bytes.len()));
            }
            hex
        }
    }
}

fn parse_stream_entries(raw: &RedisValue) -> Vec<RedisStreamEntry> {
    let RedisValue::Array(items) = raw else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let RedisValue::Array(pair) = item else {
            continue;
        };
        let id = pair.first().and_then(value_as_string).unwrap_or_default();
        let mut fields = Vec::new();
        if let Some(RedisValue::Array(kv)) = pair.get(1) {
            let mut it = kv.iter();
            while let (Some(k), Some(v)) = (it.next(), it.next()) {
                fields.push(RedisHashEntry {
                    field: value_as_string(k).unwrap_or_default(),
                    value: value_as_string(v).unwrap_or_default(),
                });
            }
        }
        out.push(RedisStreamEntry { id, fields });
    }
    out
}

fn map_redis_connect_error(err: redis::RedisError) -> AppError {
    let safe = redact_sensitive_text(&err.to_string());
    let lower = safe.to_ascii_lowercase();
    if lower.contains("wrongpass") || lower.contains("noauth") || lower.contains("authentication") {
        AppError::new(
            ErrorCode::WaRedisAuthFailed,
            format!("Redis 认证失败：{safe}"),
        )
    } else if lower.contains("tls") || lower.contains("certificate") || lower.contains("ssl") {
        AppError::new(
            ErrorCode::WaNetTlsHandshakeFailed,
            format!("Redis TLS 握手失败：{safe}"),
        )
    } else {
        AppError::new(
            ErrorCode::WaNetConnectFailed,
            format!("连接 Redis 失败：{safe}"),
        )
    }
}

fn map_redis_cmd_error(err: redis::RedisError) -> AppError {
    AppError::new(
        ErrorCode::WaRedisCommandFailed,
        format!(
            "Redis 命令执行失败：{}",
            redact_sensitive_text(&err.to_string())
        ),
    )
}
