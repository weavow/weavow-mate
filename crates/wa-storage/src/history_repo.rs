//! SQL 与 Redis 执行历史持久化仓储（实现 `wa_core::QueryHistoryStore`）。
//!
//! 写入前强制经过 `wa_core::redact_sensitive_text` 脱敏并截断超长正文，严禁记录明文凭据。

use async_trait::async_trait;
use rusqlite::params;
use wa_core::{
    new_id, now_ms, redact_sensitive_text, AppError, AppResult, ModuleId, QueryHistoryItem,
    QueryHistoryStore, RecordQueryHistoryInput,
};

use crate::repo::{enum_to_plain_str, StorageService};

/// 单条历史语句保留上限（字符数），防止大批量 INSERT 撑爆本地元数据库。
const MAX_HISTORY_STATEMENT_CHARS: usize = 4096;

#[async_trait]
impl QueryHistoryStore for StorageService {
    async fn record_query_history(
        &self,
        input: RecordQueryHistoryInput,
    ) -> AppResult<QueryHistoryItem> {
        let id = new_id();
        let executed_at_ms = now_ms();
        let mod_str = enum_to_plain_str(&input.module)?;
        let sanitized = truncate_chars(
            &redact_sensitive_text(input.statement.trim()),
            MAX_HISTORY_STATEMENT_CHARS,
        );

        let item = QueryHistoryItem {
            id: id.clone(),
            connection_id: input.connection_id.clone(),
            module: input.module,
            database_name: input.database_name.clone(),
            statement: sanitized.clone(),
            status: input.status.clone(),
            duration_ms: input.duration_ms,
            row_count: input.row_count,
            executed_at_ms,
        };

        let db_item = item.clone();
        self.db
            .exec(move |conn| {
                conn.execute(
                    "INSERT INTO query_history
                        (id, connection_id, module, database_name, statement, status, duration_ms, row_count, executed_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        db_item.id,
                        db_item.connection_id,
                        mod_str,
                        db_item.database_name,
                        db_item.statement,
                        db_item.status,
                        db_item.duration_ms as i64,
                        db_item.row_count as i64,
                        db_item.executed_at_ms
                    ],
                )
                .map_err(|err| AppError::storage(format!("写入查询历史失败：{err}")))?;
                Ok(())
            })
            .await?;

        Ok(item)
    }

    async fn list_query_history(
        &self,
        module: Option<ModuleId>,
        connection_id: Option<String>,
        keyword: Option<String>,
        limit: usize,
    ) -> AppResult<Vec<QueryHistoryItem>> {
        let capped_limit = limit.clamp(1, 500) as i64;
        let mod_filter = match module {
            Some(m) => Some(enum_to_plain_str(&m)?),
            None => None,
        };
        let kw = keyword
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty());

        self.db
            .exec(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, connection_id, module, database_name, statement, status,
                                duration_ms, row_count, executed_at_ms
                         FROM query_history
                         WHERE (?1 IS NULL OR module = ?1)
                           AND (?2 IS NULL OR connection_id = ?2)
                         ORDER BY executed_at_ms DESC
                         LIMIT ?3",
                    )
                    .map_err(|err| AppError::storage(format!("准备查询历史语句失败：{err}")))?;

                let rows = stmt
                    .query_map(params![mod_filter, connection_id, capped_limit], |row| {
                        let mod_raw: String = row.get(2)?;
                        let duration: i64 = row.get(6)?;
                        let row_count: i64 = row.get(7)?;
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            mod_raw,
                            row.get::<_, Option<String>>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            duration.max(0) as u64,
                            row_count.max(0) as u64,
                            row.get::<_, i64>(8)?,
                        ))
                    })
                    .map_err(|err| AppError::storage(format!("读取查询历史失败：{err}")))?;

                let mut out = Vec::new();
                for row_res in rows {
                    let (
                        id,
                        conn_id,
                        mod_raw,
                        database_name,
                        statement,
                        status,
                        duration_ms,
                        row_count,
                        executed_at_ms,
                    ) = row_res
                        .map_err(|err| AppError::storage(format!("解析查询历史行失败：{err}")))?;

                    if let Some(ref term) = kw {
                        let hay_stmt = statement.to_ascii_lowercase();
                        let hay_db = database_name
                            .as_deref()
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        if !hay_stmt.contains(term) && !hay_db.contains(term) {
                            continue;
                        }
                    }

                    let parsed_mod: ModuleId = serde_json::from_str(&format!("\"{mod_raw}\""))
                        .unwrap_or(ModuleId::Database);

                    out.push(QueryHistoryItem {
                        id,
                        connection_id: conn_id,
                        module: parsed_mod,
                        database_name,
                        statement,
                        status,
                        duration_ms,
                        row_count,
                        executed_at_ms,
                    });
                }

                Ok(out)
            })
            .await
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…[truncated]")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{InMemorySecretStore, SqliteDatabase};

    #[tokio::test]
    async fn test_query_history_redacts_and_filters() -> Result<(), Box<dyn std::error::Error>> {
        let db = SqliteDatabase::open_in_memory()?;
        let service = StorageService::new(db, Arc::new(InMemorySecretStore::new()));

        let recorded = service
            .record_query_history(RecordQueryHistoryInput {
                connection_id: Some("conn-1".to_string()),
                module: ModuleId::Database,
                database_name: Some("orders".to_string()),
                statement: "SELECT * FROM users WHERE password=SuperSecret123;".to_string(),
                status: "SUCCESS".to_string(),
                duration_ms: 18,
                row_count: 12,
            })
            .await?;
        assert!(!recorded.statement.contains("SuperSecret123"));
        assert!(recorded.statement.contains("password=***"));

        let list = service
            .list_query_history(
                Some(ModuleId::Database),
                Some("conn-1".to_string()),
                Some("users".to_string()),
                50,
            )
            .await?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].database_name.as_deref(), Some("orders"));
        assert_eq!(list[0].row_count, 12);
        Ok(())
    }
}
