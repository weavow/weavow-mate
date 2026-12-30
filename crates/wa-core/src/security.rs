//! 安全校验、日志脱敏、路径防穿越与生产环境执行护栏纯规则。
//!
//! 本模块不依赖任何外部 I/O，便于在全仓复用并执行高覆盖率单元测试。

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    new_id, AppError, AppResult, ConnectionKind, EnvironmentTag, ErrorCode, SaveConnectionInput,
};

/// 危险语句安全评估结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SafetyDecision {
    /// 允许直接执行。
    Allow,
    /// 连接处于只读模式，禁止执行写语句。
    BlockReadonly,
    /// 命中生产环境高危操作护栏，必须经用户二次确认后放行。
    RequireConfirm,
}

/// 风险等级枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskLevel {
    /// 低风险只读操作。
    Low,
    /// 中风险受限写操作。
    Medium,
    /// 高风险破坏性操作（如无 WHERE 删改、DROP、FLUSHALL）。
    High,
}

/// SQL / Redis 前置安全评估结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyCheckResult {
    /// 决策结论。
    pub decision: SafetyDecision,
    /// 风险等级。
    pub risk_level: RiskLevel,
    /// 命中的语句或命令类型（如 `DELETE`、`DROP`、`FLUSHALL`）。
    pub statement_type: String,
    /// 面向用户的脱敏中文风险说明。
    pub reason: String,
    /// 当 `decision == RequireConfirm` 时签发的一次性确认令牌。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_token: Option<String>,
}

/// 敏感文本脱敏器，用于日志、错误消息与诊断导出包。
pub struct Redactor;

impl Redactor {
    /// 对可能包含 DSN 密码或常见凭据键值对的字符串执行脱敏替换。
    pub fn redact_text(input: &str) -> String {
        let masked_uri = mask_uri_credentials(input);
        mask_key_value_secrets(&masked_uri)
    }
}

/// 便捷函数：对文本执行敏感信息脱敏。
pub fn redact_sensitive_text(input: &str) -> String {
    Redactor::redact_text(input)
}

/// 脱敏 URI 中 `scheme://user:password@host` 形式的密码段。
fn mask_uri_credentials(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;

    while let Some(scheme_pos) = input[cursor..].find("://") {
        let authority_start = cursor + scheme_pos + 3;
        output.push_str(&input[cursor..authority_start]);

        // 定位当前 URI 片段结束位置（空白或引号）。
        let rest = &input[authority_start..];
        let uri_end_rel = rest
            .find(|ch: char| ch.is_whitespace() || ch == '"' || ch == '\'' || ch == ')')
            .unwrap_or(rest.len());
        let uri_part = &rest[..uri_end_rel];

        // 在路径 `/` 之前寻找 `@`，判定是否存在 `user:pass@host`。
        let host_boundary = uri_part.find('/').unwrap_or(uri_part.len());
        let authority = &uri_part[..host_boundary];
        if let Some(at_pos) = authority.rfind('@') {
            let userinfo = &authority[..at_pos];
            if let Some(colon_pos) = userinfo.find(':') {
                output.push_str(&userinfo[..=colon_pos]);
                output.push_str("***");
                output.push_str(&uri_part[at_pos..]);
            } else {
                output.push_str(uri_part);
            }
        } else {
            output.push_str(uri_part);
        }

        cursor = authority_start + uri_end_rel;
    }

    output.push_str(&input[cursor..]);
    output
}

/// 脱敏 `password=...`、`passphrase=...`、`token=...`、`auth=...` 等常见键值对。
fn mask_key_value_secrets(input: &str) -> String {
    const SENSITIVE_KEYS: &[&str] = &[
        "password=",
        "passwd=",
        "passphrase=",
        "secret=",
        "token=",
        "authorization:",
        "private_key=",
    ];

    let lower = input.to_ascii_lowercase();
    let mut result = String::with_capacity(input.len());
    let mut i = 0;

    while i < input.len() {
        let matched = SENSITIVE_KEYS
            .iter()
            .find(|key| lower[i..].starts_with(**key));

        if let Some(key) = matched {
            let value_start = i + key.len();
            result.push_str(&input[i..value_start]);

            // 跳过可选前导空白（例如 `Authorization: Bearer ...`）。
            let mut val_cursor = value_start;
            while val_cursor < input.len()
                && input.as_bytes()[val_cursor].is_ascii_whitespace()
                && input.as_bytes()[val_cursor] != b'\n'
            {
                result.push(input.as_bytes()[val_cursor] as char);
                val_cursor += 1;
            }

            let val_end = input[val_cursor..]
                .find(|ch: char| ch.is_whitespace() || ch == '&' || ch == ';' || ch == ',')
                .map_or(input.len(), |rel| val_cursor + rel);
            result.push_str("***");
            i = val_end;
        } else if let Some(ch) = input[i..].chars().next() {
            result.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    result
}

/// 校验连接保存入参合法性（端口、必填字段、协议匹配与 SSH 隧道防自引用）。
pub fn validate_connection_input(input: &SaveConnectionInput) -> AppResult<()> {
    if input.name.trim().is_empty() {
        return Err(AppError::validation("连接名称不能为空"));
    }
    if input.name.chars().count() > 100 {
        return Err(AppError::validation("连接名称长度不能超过 100 个字符"));
    }
    if input.host.trim().is_empty() {
        return Err(AppError::validation("主机地址不能为空"));
    }
    if input.host.contains(char::is_whitespace) {
        return Err(AppError::validation("主机地址不能包含空白字符"));
    }
    if input.port == 0 {
        return Err(AppError::validation("端口号必须在 1 ~ 65535 之间"));
    }
    if input.options.kind() != input.kind {
        return Err(AppError::validation("连接扩展参数类型与主协议类型不一致"));
    }
    if input.kind == ConnectionKind::Ssh && input.ssh_tunnel_connection_id.is_some() {
        return Err(AppError::validation(
            "SSH 连接应通过 jumpHostConnectionId 配置跳板机，而非 sshTunnelConnectionId",
        ));
    }
    if let (Some(self_id), Some(tunnel_id)) = (&input.id, &input.ssh_tunnel_connection_id) {
        if self_id == tunnel_id {
            return Err(AppError::validation("SSH 隧道不能引用连接自身"));
        }
    }
    Ok(())
}

/// 校验 SFTP 目标子路径是否严格位于允许的本地根目录内，防御路径穿越攻击。
pub fn validate_safe_subpath(base_dir: &Path, untrusted_relative: &str) -> AppResult<PathBuf> {
    if untrusted_relative.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::WaSftpPathTraversal,
            "目标文件路径不能为空",
        ));
    }

    let rel_path = Path::new(untrusted_relative);
    if rel_path.is_absolute() {
        return Err(AppError::new(
            ErrorCode::WaSftpPathTraversal,
            "拦截非法绝对路径，禁止逃逸目标目录",
        ));
    }

    let mut clean_parts = PathBuf::new();
    for component in rel_path.components() {
        match component {
            Component::Normal(seg) => clean_parts.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::new(
                    ErrorCode::WaSftpPathTraversal,
                    "检测到路径穿越片段（..），已拦截该文件操作",
                ));
            }
        }
    }

    if clean_parts.as_os_str().is_empty() {
        return Err(AppError::new(
            ErrorCode::WaSftpPathTraversal,
            "目标相对路径不包含有效文件名",
        ));
    }

    Ok(base_dir.join(clean_parts))
}

/// 剥离 SQL 前导注释与空白，返回大写化后的首关键字及规范化正文用于安全预检。
fn normalize_sql_for_guard(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // 跳过单行 `--` 注释
        if i + 1 < chars.len() && chars[i] == '-' && chars[i + 1] == '-' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        // 跳过块注释 `/* ... */`
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            out.push(' ');
            continue;
        }
        out.push(chars[i].to_ascii_uppercase());
        i += 1;
    }

    out
}

/// SQL 执行前置安全护栏评估（覆盖只读模式与 `PROD` 生产高危拦截）。
pub fn evaluate_sql_safety(
    sql: &str,
    env: EnvironmentTag,
    read_only: bool,
    prod_guard_enabled: bool,
) -> SafetyCheckResult {
    let normalized = normalize_sql_for_guard(sql);
    let trimmed = normalized.trim();
    let first_keyword = trimmed
        .split(|ch: char| ch.is_whitespace() || ch == '(' || ch == ';')
        .find(|tok| !tok.is_empty())
        .unwrap_or("UNKNOWN");

    let is_readonly_stmt = matches!(
        first_keyword,
        "SELECT" | "SHOW" | "DESCRIBE" | "DESC" | "EXPLAIN" | "WITH" | "VALUES"
    );

    // 即使以 WITH 开头，也可能包含数据修改 CTE（DELETE/UPDATE/INSERT）。
    let contains_write_keyword = contains_sql_token(trimmed, "INSERT")
        || contains_sql_token(trimmed, "UPDATE")
        || contains_sql_token(trimmed, "DELETE")
        || contains_sql_token(trimmed, "DROP")
        || contains_sql_token(trimmed, "TRUNCATE")
        || contains_sql_token(trimmed, "ALTER")
        || contains_sql_token(trimmed, "CREATE")
        || contains_sql_token(trimmed, "GRANT")
        || contains_sql_token(trimmed, "REVOKE");

    if read_only && (!is_readonly_stmt || contains_write_keyword) {
        return SafetyCheckResult {
            decision: SafetyDecision::BlockReadonly,
            risk_level: RiskLevel::High,
            statement_type: first_keyword.to_string(),
            reason: "当前连接已启用只读模式（Read-Only），已阻止数据修改或结构变更语句".to_string(),
            confirm_token: None,
        };
    }

    let should_guard = prod_guard_enabled && env == EnvironmentTag::Prod;
    if should_guard {
        if matches!(first_keyword, "DROP" | "TRUNCATE" | "ALTER")
            || contains_sql_token(trimmed, "DROP")
            || contains_sql_token(trimmed, "TRUNCATE")
        {
            return SafetyCheckResult {
                decision: SafetyDecision::RequireConfirm,
                risk_level: RiskLevel::High,
                statement_type: first_keyword.to_string(),
                reason: format!(
                    "当前连接为生产环境（PROD），检测到高危 DDL/清表操作（{first_keyword}），请二次确认后执行"
                ),
                confirm_token: Some(new_id()),
            };
        }

        if (first_keyword == "DELETE" || first_keyword == "UPDATE")
            && !contains_sql_token(trimmed, "WHERE")
        {
            return SafetyCheckResult {
                decision: SafetyDecision::RequireConfirm,
                risk_level: RiskLevel::High,
                statement_type: first_keyword.to_string(),
                reason: format!(
                    "当前连接为生产环境（PROD），检测到缺少 WHERE 条件的 {first_keyword} 语句，可能影响全表数据"
                ),
                confirm_token: Some(new_id()),
            };
        }
    }

    SafetyCheckResult {
        decision: SafetyDecision::Allow,
        risk_level: if is_readonly_stmt && !contains_write_keyword {
            RiskLevel::Low
        } else {
            RiskLevel::Medium
        },
        statement_type: first_keyword.to_string(),
        reason: "安全预检通过".to_string(),
        confirm_token: None,
    }
}

/// 判断规范化后的 SQL 中是否包含独立词法边界的目标关键字。
fn contains_sql_token(normalized_sql: &str, keyword: &str) -> bool {
    normalized_sql
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|token| token == keyword)
}

/// Redis 命令执行前置安全护栏评估。
pub fn evaluate_redis_safety(
    command_line: &str,
    env: EnvironmentTag,
    read_only: bool,
    prod_guard_enabled: bool,
) -> SafetyCheckResult {
    let tokens: Vec<String> = command_line
        .split_whitespace()
        .map(|part| part.to_ascii_uppercase())
        .collect();
    let cmd = tokens.first().map_or("UNKNOWN", String::as_str);

    let is_read_cmd = matches!(
        cmd,
        "GET"
            | "MGET"
            | "TTL"
            | "PTTL"
            | "TYPE"
            | "EXISTS"
            | "SCAN"
            | "HGET"
            | "HGETALL"
            | "HSCAN"
            | "HLEN"
            | "LRANGE"
            | "LLEN"
            | "SMEMBERS"
            | "SSCAN"
            | "SCARD"
            | "ZRANGE"
            | "ZSCAN"
            | "ZCARD"
            | "INFO"
            | "PING"
            | "DBSIZE"
            | "STRLEN"
    );

    if read_only && !is_read_cmd {
        return SafetyCheckResult {
            decision: SafetyDecision::BlockReadonly,
            risk_level: RiskLevel::High,
            statement_type: cmd.to_string(),
            reason: format!("当前 Redis 连接为只读模式，已拦截命令 {cmd}"),
            confirm_token: None,
        };
    }

    let is_dangerous = matches!(
        cmd,
        "FLUSHALL" | "FLUSHDB" | "SHUTDOWN" | "CONFIG" | "DEBUG" | "EVAL" | "EVALSHA" | "KEYS"
    );

    if prod_guard_enabled && env == EnvironmentTag::Prod && is_dangerous {
        return SafetyCheckResult {
            decision: SafetyDecision::RequireConfirm,
            risk_level: RiskLevel::High,
            statement_type: cmd.to_string(),
            reason: format!(
                "当前 Redis 为生产环境（PROD），检测到高危或阻塞命令 {cmd}，请二次确认后执行"
            ),
            confirm_token: Some(new_id()),
        };
    }

    SafetyCheckResult {
        decision: SafetyDecision::Allow,
        risk_level: if is_read_cmd {
            RiskLevel::Low
        } else {
            RiskLevel::Medium
        },
        statement_type: cmd.to_string(),
        reason: "安全预检通过".to_string(),
        confirm_token: None,
    }
}

/// Elasticsearch REST / DSL 请求前置安全护栏评估（覆盖只读模式与 `PROD` 生产高危拦截）。
pub fn evaluate_es_safety(
    method: &str,
    path: &str,
    env: EnvironmentTag,
    read_only: bool,
    prod_guard_enabled: bool,
) -> SafetyCheckResult {
    let verb = method.trim().to_ascii_uppercase();
    let path_without_query = path.split('?').next().unwrap_or(path).trim();
    let lower_path = path_without_query.to_ascii_lowercase();
    let statement_type = format!("{verb} {path_without_query}");

    let is_readonly_post = verb == "POST"
        && (lower_path.ends_with("/_search")
            || lower_path == "_search"
            || lower_path.ends_with("/_msearch")
            || lower_path == "_msearch"
            || lower_path.ends_with("/_count")
            || lower_path == "_count"
            || lower_path.ends_with("/_analyze")
            || lower_path == "_analyze"
            || lower_path.ends_with("/_explain")
            || lower_path.contains("/_explain/")
            || lower_path.ends_with("/_validate/query")
            || lower_path.ends_with("/_mget")
            || lower_path == "_mget"
            || lower_path.ends_with("/_sql")
            || lower_path == "_sql"
            || lower_path.ends_with("/_field_caps"));

    let is_read_req = matches!(verb.as_str(), "GET" | "HEAD") || is_readonly_post;

    if read_only && !is_read_req {
        return SafetyCheckResult {
            decision: SafetyDecision::BlockReadonly,
            risk_level: RiskLevel::High,
            statement_type,
            reason: format!(
                "当前 Elasticsearch 连接为只读模式，已拦截写请求 {verb} {path_without_query}"
            ),
            confirm_token: None,
        };
    }

    let is_dangerous = verb == "DELETE"
        || lower_path.contains("_delete_by_query")
        || lower_path.ends_with("/_close")
        || lower_path.ends_with("/_forcemerge")
        || lower_path.ends_with("/_bulk")
        || lower_path == "_bulk"
        || ((verb == "PUT" || verb == "POST")
            && (lower_path.contains("/_settings")
                || lower_path.contains("_cluster/settings")
                || lower_path.contains("_update_by_query")
                || lower_path.contains("_reindex")));

    if prod_guard_enabled && env == EnvironmentTag::Prod && is_dangerous {
        return SafetyCheckResult {
            decision: SafetyDecision::RequireConfirm,
            risk_level: RiskLevel::High,
            statement_type,
            reason: format!(
                "当前 Elasticsearch 为生产环境（PROD），检测到高危变更请求 {verb} {path_without_query}，请二次确认后执行"
            ),
            confirm_token: Some(new_id()),
        };
    }

    SafetyCheckResult {
        decision: SafetyDecision::Allow,
        risk_level: if is_read_req {
            RiskLevel::Low
        } else {
            RiskLevel::Medium
        },
        statement_type,
        reason: "安全预检通过".to_string(),
        confirm_token: None,
    }
}

/// Kafka 写操作与管理动作前置安全护栏评估（覆盖只读模式与 `PROD` 生产高危拦截）。
pub fn evaluate_kafka_safety(
    action: &str,
    topic: &str,
    env: EnvironmentTag,
    read_only: bool,
    prod_guard_enabled: bool,
) -> SafetyCheckResult {
    let verb = action.trim().to_ascii_uppercase();
    let statement_type = if topic.trim().is_empty() {
        verb.clone()
    } else {
        format!("{verb} {topic}")
    };

    let is_read_action = matches!(
        verb.as_str(),
        "OVERVIEW" | "LIST_TOPICS" | "DESCRIBE_TOPIC" | "FETCH" | "LIST_GROUPS" | "DESCRIBE_GROUP"
    );

    if read_only && !is_read_action {
        return SafetyCheckResult {
            decision: SafetyDecision::BlockReadonly,
            risk_level: RiskLevel::High,
            statement_type,
            reason: format!("当前 Kafka 连接为只读模式，已拦截写/管理操作 {verb}"),
            confirm_token: None,
        };
    }

    let is_dangerous = matches!(
        verb.as_str(),
        "DELETE_TOPIC" | "CREATE_TOPIC" | "PRODUCE" | "DELETE_GROUP" | "RESET_OFFSET"
    );

    if prod_guard_enabled && env == EnvironmentTag::Prod && is_dangerous {
        return SafetyCheckResult {
            decision: SafetyDecision::RequireConfirm,
            risk_level: RiskLevel::High,
            statement_type: statement_type.clone(),
            reason: format!(
                "当前 Kafka 为生产环境（PROD），检测到高危变更操作 {statement_type}，请二次确认后执行"
            ),
            confirm_token: Some(new_id()),
        };
    }

    SafetyCheckResult {
        decision: SafetyDecision::Allow,
        risk_level: if is_read_action {
            RiskLevel::Low
        } else {
            RiskLevel::Medium
        },
        statement_type,
        reason: "安全预检通过".to_string(),
        confirm_token: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ConnectionOptions, MysqlOptions};

    #[test]
    fn test_redact_uri_and_kv_secrets() {
        let raw = "connect mysql://root:Sup3rSecret!@10.0.0.8:3306/app password=abc123&token=xyz";
        let redacted = redact_sensitive_text(raw);
        assert!(!redacted.contains("Sup3rSecret!"));
        assert!(!redacted.contains("abc123"));
        assert!(!redacted.contains("xyz"));
        assert!(redacted.contains("mysql://root:***@10.0.0.8:3306/app"));
    }

    #[test]
    fn test_sql_guard_blocks_prod_delete_without_where() {
        let res = evaluate_sql_safety(
            "/* comment */ DELETE FROM users;",
            EnvironmentTag::Prod,
            false,
            true,
        );
        assert_eq!(res.decision, SafetyDecision::RequireConfirm);
        assert_eq!(res.risk_level, RiskLevel::High);
        assert!(res.confirm_token.is_some());
    }

    #[test]
    fn test_sql_guard_allows_prod_delete_with_where() {
        let res = evaluate_sql_safety(
            "DELETE FROM users WHERE id = 42;",
            EnvironmentTag::Prod,
            false,
            true,
        );
        assert_eq!(res.decision, SafetyDecision::Allow);
    }

    #[test]
    fn test_sql_guard_blocks_write_in_readonly_mode() {
        let res = evaluate_sql_safety(
            "WITH d AS (DELETE FROM logs RETURNING id) SELECT * FROM d;",
            EnvironmentTag::Dev,
            true,
            true,
        );
        assert_eq!(res.decision, SafetyDecision::BlockReadonly);
    }

    #[test]
    fn test_redis_guard_blocks_prod_flushall() {
        let res = evaluate_redis_safety("flushall", EnvironmentTag::Prod, false, true);
        assert_eq!(res.decision, SafetyDecision::RequireConfirm);
        assert!(res.confirm_token.is_some());
    }

    #[test]
    fn test_es_guard_allows_search_and_blocks_prod_delete() {
        let search = evaluate_es_safety(
            "POST",
            "/orders-2026/_search",
            EnvironmentTag::Prod,
            true,
            true,
        );
        assert_eq!(search.decision, SafetyDecision::Allow);

        let readonly_put = evaluate_es_safety(
            "PUT",
            "/orders-2026/_doc/1",
            EnvironmentTag::Dev,
            true,
            true,
        );
        assert_eq!(readonly_put.decision, SafetyDecision::BlockReadonly);

        let prod_del =
            evaluate_es_safety("DELETE", "/orders-2026", EnvironmentTag::Prod, false, true);
        assert_eq!(prod_del.decision, SafetyDecision::RequireConfirm);
        assert!(prod_del.confirm_token.is_some());
    }

    #[test]
    fn test_kafka_guard_blocks_readonly_and_prod_mutations() {
        let fetch = evaluate_kafka_safety("FETCH", "orders", EnvironmentTag::Prod, true, true);
        assert_eq!(fetch.decision, SafetyDecision::Allow);

        let ro_produce =
            evaluate_kafka_safety("PRODUCE", "orders", EnvironmentTag::Dev, true, true);
        assert_eq!(ro_produce.decision, SafetyDecision::BlockReadonly);

        let prod_delete =
            evaluate_kafka_safety("DELETE_TOPIC", "orders", EnvironmentTag::Prod, false, true);
        assert_eq!(prod_delete.decision, SafetyDecision::RequireConfirm);
        assert!(prod_delete.confirm_token.is_some());
    }

    #[test]
    fn test_sftp_path_traversal_rejected() {
        let base = Path::new("/tmp/downloads");
        assert!(validate_safe_subpath(base, "../etc/passwd").is_err());
        assert!(validate_safe_subpath(base, "/etc/passwd").is_err());
        let ok = validate_safe_subpath(base, "logs/2026/app.log");
        assert!(ok.is_ok());
    }

    #[test]
    fn test_validate_connection_input_checks_kind_mismatch() {
        let input = SaveConnectionInput {
            id: None,
            group_id: None,
            kind: ConnectionKind::Postgresql,
            name: "测试库".to_string(),
            environment_tag: EnvironmentTag::Dev,
            read_only: false,
            host: "127.0.0.1".to_string(),
            port: 5432,
            username: Some("postgres".to_string()),
            ssh_tunnel_connection_id: None,
            options: ConnectionOptions::Mysql(MysqlOptions::default()),
        };
        assert!(validate_connection_input(&input).is_err());
    }
}
