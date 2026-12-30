//! SSH `known_hosts` 主机指纹持久化与只读连接查询 Trait 适配实现。

use async_trait::async_trait;
use rusqlite::{params, OptionalExtension};
use wa_core::{
    new_id, now_ms, AppError, AppResult, ConnectionLookup, ConnectionProfile, KnownHostRecord,
    KnownHostStore,
};

use crate::StorageService;

#[async_trait]
impl KnownHostStore for StorageService {
    async fn find_known_host(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
    ) -> AppResult<Option<KnownHostRecord>> {
        let host_owned = host.to_ascii_lowercase();
        let alg_owned = algorithm.to_string();
        let port_i64 = i64::from(port);

        self.db
            .exec(move |conn| {
                conn.query_row(
                    "SELECT id, host, port, algorithm, fingerprint_sha256, first_seen_at_ms, last_verified_at_ms
                     FROM known_hosts
                     WHERE host = ?1 AND port = ?2 AND algorithm = ?3",
                    params![host_owned, port_i64, alg_owned],
                    decode_known_host_row,
                )
                .optional()
                .map_err(|err| AppError::storage(format!("查询 known_hosts 失败：{err}")))
            })
            .await
    }

    async fn upsert_known_host(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
        fingerprint_sha256: &str,
    ) -> AppResult<KnownHostRecord> {
        let host_owned = host.to_ascii_lowercase();
        let alg_owned = algorithm.to_string();
        let fp_owned = fingerprint_sha256.to_string();
        let port_i64 = i64::from(port);
        let now = now_ms();
        let new_record_id = new_id();

        self.db
            .exec(move |conn| {
                conn.execute(
                    "INSERT INTO known_hosts (
                        id, host, port, algorithm, fingerprint_sha256, first_seen_at_ms, last_verified_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(host, port, algorithm) DO UPDATE SET
                        fingerprint_sha256 = excluded.fingerprint_sha256,
                        last_verified_at_ms = excluded.last_verified_at_ms",
                    params![
                        new_record_id,
                        host_owned,
                        port_i64,
                        alg_owned,
                        fp_owned,
                        now,
                        now
                    ],
                )
                .map_err(|err| AppError::storage(format!("写入 known_hosts 指纹失败：{err}")))?;

                conn.query_row(
                    "SELECT id, host, port, algorithm, fingerprint_sha256, first_seen_at_ms, last_verified_at_ms
                     FROM known_hosts
                     WHERE host = ?1 AND port = ?2 AND algorithm = ?3",
                    params![host_owned, port_i64, alg_owned],
                    decode_known_host_row,
                )
                .map_err(|err| AppError::storage(format!("回读 known_hosts 记录失败：{err}")))
            })
            .await
    }

    async fn list_known_hosts(&self) -> AppResult<Vec<KnownHostRecord>> {
        self.db
            .exec(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, host, port, algorithm, fingerprint_sha256, first_seen_at_ms, last_verified_at_ms
                         FROM known_hosts
                         ORDER BY last_verified_at_ms DESC",
                    )
                    .map_err(|err| AppError::storage(format!("列出 known_hosts 失败：{err}")))?;

                let rows = stmt
                    .query_map([], decode_known_host_row)
                    .map_err(|err| AppError::storage(format!("读取 known_hosts 失败：{err}")))?;

                let mut out = Vec::new();
                for row in rows {
                    out.push(
                        row.map_err(|err| AppError::storage(format!("解析 known_hosts 行失败：{err}")))?,
                    );
                }
                Ok(out)
            })
            .await
    }

    async fn delete_known_host(&self, id: &str) -> AppResult<()> {
        let id_owned = id.to_string();
        self.db
            .exec(move |conn| {
                conn.execute("DELETE FROM known_hosts WHERE id = ?1", params![id_owned])
                    .map_err(|err| {
                        AppError::storage(format!("删除 known_hosts 记录失败：{err}"))
                    })?;
                Ok(())
            })
            .await
    }
}

#[async_trait]
impl ConnectionLookup for StorageService {
    async fn get_connection_profile(&self, connection_id: &str) -> AppResult<ConnectionProfile> {
        self.get_connection(connection_id.to_string()).await
    }
}

fn decode_known_host_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<KnownHostRecord> {
    let port_i64: i64 = row.get(2)?;
    Ok(KnownHostRecord {
        id: row.get(0)?,
        host: row.get(1)?,
        port: u16::try_from(port_i64).unwrap_or(22),
        algorithm: row.get(3)?,
        fingerprint_sha256: row.get(4)?,
        first_seen_at_ms: row.get(5)?,
        last_verified_at_ms: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{InMemorySecretStore, SqliteDatabase};

    #[tokio::test]
    async fn test_known_hosts_upsert_lookup_and_delete() -> Result<(), Box<dyn std::error::Error>> {
        let db = SqliteDatabase::open_in_memory()?;
        let service = StorageService::new(db, Arc::new(InMemorySecretStore::new()));

        assert!(service
            .find_known_host("10.0.0.1", 22, "ssh-ed25519")
            .await?
            .is_none());

        let rec = service
            .upsert_known_host("10.0.0.1", 22, "ssh-ed25519", "SHA256:abcdef123456")
            .await?;
        assert_eq!(rec.fingerprint_sha256, "SHA256:abcdef123456");

        let found = service
            .find_known_host("10.0.0.1", 22, "ssh-ed25519")
            .await?;
        assert!(found.is_some());

        let all = service.list_known_hosts().await?;
        assert_eq!(all.len(), 1);

        service.delete_known_host(&rec.id).await?;
        assert!(service.list_known_hosts().await?.is_empty());
        Ok(())
    }
}
