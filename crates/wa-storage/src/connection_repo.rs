//! 连接配置与 macOS Keychain 凭据协同仓储实现。
//!
//! 实现 SPEC-001 §2.3 约定：先写 Keychain，再写 SQLite 元数据；删除连接时同步清理钥匙串条目；
//! 导出连接配置文件默认严格脱敏，不含任何密码或凭据引用。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use rusqlite::{params, OptionalExtension};
use secrecy::SecretString;
use tracing::{info, warn};
use wa_core::{
    new_id, now_ms, validate_connection_input, AppError, AppResult, ConnectionKind,
    ConnectionOptions, ConnectionProfile, ConnectionSummary, EnvironmentTag, ErrorCode,
    ExportFileResult, SaveConnectionInput, SecretRef,
};

use crate::repo::{enum_to_plain_str, StorageService};

impl StorageService {
    /// 列出脱敏连接摘要（支持按协议、分组与关键词过滤）。
    pub async fn list_connections(
        &self,
        kind: Option<ConnectionKind>,
        group_id: Option<String>,
        keyword: Option<String>,
    ) -> AppResult<Vec<ConnectionSummary>> {
        let profiles = self.list_connection_profiles().await?;
        let kw = keyword.map(|k| k.trim().to_ascii_lowercase());

        let filtered = profiles
            .iter()
            .filter(|profile| {
                if let Some(k) = kind {
                    if profile.kind != k {
                        return false;
                    }
                }
                if let Some(gid) = &group_id {
                    if profile.group_id.as_deref() != Some(gid.as_str()) {
                        return false;
                    }
                }
                if let Some(term) = &kw {
                    if !term.is_empty() {
                        let hay_name = profile.name.to_ascii_lowercase();
                        let hay_host = profile.host.to_ascii_lowercase();
                        if !hay_name.contains(term) && !hay_host.contains(term) {
                            return false;
                        }
                    }
                }
                true
            })
            .map(ConnectionSummary::from)
            .collect();

        Ok(filtered)
    }

    /// 读取单个脱敏连接配置详情（不含明文密码）。
    pub async fn get_connection(&self, connection_id: String) -> AppResult<ConnectionProfile> {
        self.db
            .exec(move |conn| {
                let record = conn
                    .query_row(
                        "SELECT id, group_id, kind, name, environment_tag, read_only, host, port,
                                username, ssh_tunnel_connection_id, options_json, secret_refs_json,
                                last_connected_at_ms, created_at_ms, updated_at_ms
                         FROM connections WHERE id = ?1",
                        params![connection_id],
                        decode_connection_row,
                    )
                    .optional()
                    .map_err(|err| AppError::storage(format!("查询连接详情失败：{err}")))?;

                match record {
                    Some(decoded) => decoded,
                    None => Err(AppError::not_found("未找到指定的连接配置")),
                }
            })
            .await
    }

    /// 原子保存连接元数据（SQLite）与敏感凭据（macOS Keychain）。
    pub async fn save_connection(
        &self,
        input: SaveConnectionInput,
        secrets_update: BTreeMap<String, SecretString>,
    ) -> AppResult<ConnectionProfile> {
        validate_connection_input(&input)?;

        let id = input
            .id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(new_id);

        let existing = match self.get_connection(id.clone()).await {
            Ok(profile) => Some(profile),
            Err(err) if err.code == ErrorCode::WaStorageNotFound => None,
            Err(err) => return Err(err),
        };

        let existing_refs = existing
            .as_ref()
            .map(|p| p.secret_refs.clone())
            .unwrap_or_default();

        // 先将非空凭据写入 Keychain；任一失败立即中止，不产生脏元数据。
        let (final_secret_refs, rollback_refs) = self
            .persist_secret_updates(&id, existing_refs, secrets_update)
            .await?;

        let now = now_ms();
        let profile = ConnectionProfile {
            id: id.clone(),
            group_id: input.group_id.filter(|s| !s.trim().is_empty()),
            kind: input.kind,
            name: input.name.trim().to_string(),
            environment_tag: input.environment_tag,
            read_only: input.read_only,
            host: input.host.trim().to_string(),
            port: input.port,
            username: input
                .username
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty()),
            ssh_tunnel_connection_id: input
                .ssh_tunnel_connection_id
                .filter(|s| !s.trim().is_empty()),
            options: input.options,
            has_secret: !final_secret_refs.is_empty(),
            secret_refs: final_secret_refs,
            last_connected_at_ms: existing.as_ref().and_then(|p| p.last_connected_at_ms),
            created_at_ms: existing.as_ref().map_or(now, |p| p.created_at_ms),
            updated_at_ms: now,
        };

        if let Err(err) = self.upsert_connection_row(profile.clone()).await {
            self.rollback_secrets(rollback_refs).await;
            return Err(err);
        }

        info!(
            module = "storage",
            connection_id = %profile.id,
            kind = ?profile.kind,
            env = ?profile.environment_tag,
            "已保存脱敏连接配置与凭据引用"
        );
        Ok(profile)
    }

    /// 删除指定连接，并同步清理关联的 macOS Keychain 凭据项。
    pub async fn delete_connection(&self, connection_id: String) -> AppResult<()> {
        let profile = self.get_connection(connection_id.clone()).await?;
        let refs_to_delete: Vec<SecretRef> = profile.secret_refs.values().cloned().collect();

        self.db
            .exec(move |conn| {
                conn.execute(
                    "DELETE FROM connections WHERE id = ?1",
                    params![connection_id],
                )
                .map_err(|err| AppError::storage(format!("删除连接元数据失败：{err}")))?;
                Ok(())
            })
            .await?;

        self.rollback_secrets(refs_to_delete).await;
        Ok(())
    }

    /// 显式删除单个 Keychain 凭据项并同步更新对应连接的 `secret_refs_json`。
    pub async fn delete_secret_ref(&self, secret_ref_raw: String) -> AppResult<()> {
        let secret_ref = SecretRef::from_raw(secret_ref_raw.clone());
        let store = Arc::clone(&self.secrets);
        tokio::task::spawn_blocking(move || store.delete_secret(&secret_ref))
            .await
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaInternalTaskPanicked,
                    format!("删除钥匙串凭据线程异常：{err}"),
                )
            })??;

        let parts: Vec<&str> = secret_ref_raw.split(':').collect();
        if parts.len() == 3 && parts[0] == "connection" {
            let conn_id = parts[1].to_string();
            let field = parts[2].to_string();
            if let Ok(mut profile) = self.get_connection(conn_id.clone()).await {
                if profile.secret_refs.remove(&field).is_some() {
                    let updated_refs = serde_json::to_string(&profile.secret_refs)
                        .map_err(|err| AppError::internal(format!("序列化凭据索引失败：{err}")))?;
                    self.db
                        .exec(move |conn| {
                            conn.execute(
                                "UPDATE connections SET secret_refs_json = ?1, updated_at_ms = ?2 WHERE id = ?3",
                                params![updated_refs, now_ms(), conn_id],
                            )
                            .map_err(|err| AppError::storage(format!("更新凭据索引失败：{err}")))?;
                            Ok(())
                        })
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// 导出不含任何密码、私钥或 Keychain 密文的脱敏连接配置 JSON 文件。
    pub async fn export_sanitized_connections(
        &self,
        target_path: &Path,
        connection_ids: Option<Vec<String>>,
    ) -> AppResult<ExportFileResult> {
        let groups = self.list_groups(None).await?;
        let mut profiles = self.list_connection_profiles().await?;
        if let Some(ids) = connection_ids {
            let allow: HashSet<String> = ids.into_iter().collect();
            profiles.retain(|p| allow.contains(&p.id));
        }

        for p in &mut profiles {
            p.secret_refs.clear();
            p.has_secret = false;
        }

        let count = profiles.len();
        let payload = serde_json::json!({
            "schemaVersion": 1,
            "exportedAtMs": now_ms(),
            "sanitized": true,
            "groups": groups,
            "connections": profiles,
        });
        let content = serde_json::to_string_pretty(&payload)
            .map_err(|err| AppError::internal(format!("序列化导出 JSON 失败：{err}")))?;

        let path_buf = target_path.to_path_buf();
        let size_bytes = tokio::task::spawn_blocking(move || -> AppResult<u64> {
            if let Some(parent) = path_buf.parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    AppError::new(ErrorCode::WaFsIoError, format!("创建导出目录失败：{err}"))
                })?;
            }
            fs::write(&path_buf, content.as_bytes()).map_err(|err| {
                AppError::new(ErrorCode::WaFsIoError, format!("写入导出文件失败：{err}"))
            })?;
            Ok(content.len() as u64)
        })
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaInternalTaskPanicked,
                format!("导出文件线程异常：{err}"),
            )
        })??;

        Ok(ExportFileResult {
            file_path: target_path.display().to_string(),
            count,
            size_bytes,
        })
    }

    async fn persist_secret_updates(
        &self,
        conn_id: &str,
        mut existing_refs: BTreeMap<String, SecretRef>,
        secrets_update: BTreeMap<String, SecretString>,
    ) -> AppResult<(BTreeMap<String, SecretRef>, Vec<SecretRef>)> {
        let store = Arc::clone(&self.secrets);
        let id_owned = conn_id.to_string();
        tokio::task::spawn_blocking(move || {
            let mut newly_written = Vec::new();
            for (field, secret_val) in secrets_update {
                let clean_field = field.trim().to_string();
                if clean_field.is_empty() {
                    continue;
                }
                let secret_ref = SecretRef::for_connection(&id_owned, &clean_field);
                store.set_secret(&secret_ref, &secret_val)?;
                if !existing_refs.contains_key(&clean_field) {
                    newly_written.push(secret_ref.clone());
                }
                existing_refs.insert(clean_field, secret_ref);
            }
            Ok((existing_refs, newly_written))
        })
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaInternalTaskPanicked,
                format!("写入凭据线程异常中止：{err}"),
            )
        })?
    }

    async fn rollback_secrets(&self, refs: Vec<SecretRef>) {
        if refs.is_empty() {
            return;
        }
        let store = Arc::clone(&self.secrets);
        let _ = tokio::task::spawn_blocking(move || {
            for secret_ref in refs {
                if let Err(err) = store.delete_secret(&secret_ref) {
                    warn!(
                        module = "storage",
                        secret_ref = %secret_ref.as_str(),
                        error = %err,
                        "清理钥匙串凭据条目失败"
                    );
                }
            }
        })
        .await;
    }

    async fn upsert_connection_row(&self, profile: ConnectionProfile) -> AppResult<()> {
        self.db
            .exec(move |conn| {
                let kind_str = profile.kind.as_str();
                let env_str = enum_to_plain_str(&profile.environment_tag)?;
                let options_json = serde_json::to_string(&profile.options)
                    .map_err(|err| AppError::internal(format!("序列化连接选项失败：{err}")))?;
                let secret_refs_json = serde_json::to_string(&profile.secret_refs)
                    .map_err(|err| AppError::internal(format!("序列化凭据索引失败：{err}")))?;

                conn.execute(
                    "INSERT INTO connections (
                        id, group_id, kind, name, environment_tag, read_only, host, port,
                        username, ssh_tunnel_connection_id, options_json, secret_refs_json,
                        last_connected_at_ms, created_at_ms, updated_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT(id) DO UPDATE SET
                        group_id = excluded.group_id,
                        kind = excluded.kind,
                        name = excluded.name,
                        environment_tag = excluded.environment_tag,
                        read_only = excluded.read_only,
                        host = excluded.host,
                        port = excluded.port,
                        username = excluded.username,
                        ssh_tunnel_connection_id = excluded.ssh_tunnel_connection_id,
                        options_json = excluded.options_json,
                        secret_refs_json = excluded.secret_refs_json,
                        updated_at_ms = excluded.updated_at_ms",
                    params![
                        profile.id,
                        profile.group_id,
                        kind_str,
                        profile.name,
                        env_str,
                        i32::from(profile.read_only),
                        profile.host,
                        i64::from(profile.port),
                        profile.username,
                        profile.ssh_tunnel_connection_id,
                        options_json,
                        secret_refs_json,
                        profile.last_connected_at_ms,
                        profile.created_at_ms,
                        profile.updated_at_ms,
                    ],
                )
                .map_err(|err| AppError::storage(format!("保存连接元数据失败：{err}")))?;
                Ok(())
            })
            .await
    }

    async fn list_connection_profiles(&self) -> AppResult<Vec<ConnectionProfile>> {
        self.db
            .exec(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, group_id, kind, name, environment_tag, read_only, host, port,
                                username, ssh_tunnel_connection_id, options_json, secret_refs_json,
                                last_connected_at_ms, created_at_ms, updated_at_ms
                         FROM connections
                         ORDER BY name ASC",
                    )
                    .map_err(|err| AppError::storage(format!("查询连接列表失败：{err}")))?;

                let rows = stmt
                    .query_map([], decode_connection_row)
                    .map_err(|err| AppError::storage(format!("读取连接列表失败：{err}")))?;

                let mut profiles = Vec::new();
                for item in rows {
                    let decoded =
                        item.map_err(|err| AppError::storage(format!("读取连接行失败：{err}")))??;
                    profiles.push(decoded);
                }
                Ok(profiles)
            })
            .await
    }
}

/// 将 SQLite 查询行解码为强类型 `ConnectionProfile`。
fn decode_connection_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<AppResult<ConnectionProfile>> {
    let id: String = row.get(0)?;
    let group_id: Option<String> = row.get(1)?;
    let kind_raw: String = row.get(2)?;
    let name: String = row.get(3)?;
    let env_raw: String = row.get(4)?;
    let read_only_int: i32 = row.get(5)?;
    let host: String = row.get(6)?;
    let port_i64: i64 = row.get(7)?;
    let username: Option<String> = row.get(8)?;
    let ssh_tunnel_connection_id: Option<String> = row.get(9)?;
    let options_json: String = row.get(10)?;
    let secret_refs_json: String = row.get(11)?;
    let last_connected_at_ms: Option<i64> = row.get(12)?;
    let created_at_ms: i64 = row.get(13)?;
    let updated_at_ms: i64 = row.get(14)?;

    let parsed = (|| -> AppResult<ConnectionProfile> {
        let kind: ConnectionKind = serde_json::from_str(&format!("\"{kind_raw}\""))
            .map_err(|err| AppError::storage(format!("解析连接协议类型失败：{err}")))?;
        let environment_tag: EnvironmentTag =
            serde_json::from_str(&format!("\"{env_raw}\"")).unwrap_or(EnvironmentTag::Dev);
        let options: ConnectionOptions = serde_json::from_str(&options_json)
            .map_err(|err| AppError::storage(format!("解析连接选项失败：{err}")))?;
        let secret_refs: BTreeMap<String, SecretRef> = serde_json::from_str(&secret_refs_json)
            .map_err(|err| AppError::storage(format!("解析凭据索引失败：{err}")))?;
        let port =
            u16::try_from(port_i64).map_err(|_| AppError::storage("连接端口数据超出 u16 范围"))?;

        Ok(ConnectionProfile {
            id,
            group_id,
            kind,
            name,
            environment_tag,
            read_only: read_only_int != 0,
            host,
            port,
            username,
            ssh_tunnel_connection_id,
            options,
            has_secret: !secret_refs.is_empty(),
            secret_refs,
            last_connected_at_ms,
            created_at_ms,
            updated_at_ms,
        })
    })();

    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InMemorySecretStore, SqliteDatabase};
    use tempfile::tempdir;
    use wa_core::MysqlOptions;

    #[tokio::test]
    async fn test_connection_zero_plaintext_and_keychain_cleanup(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempdir()?;
        let db_path = dir.path().join("weavow.db");
        let db = SqliteDatabase::open(&db_path)?;
        let secret_store = Arc::new(InMemorySecretStore::new());
        let service = StorageService::new(db, secret_store.clone());

        let mut secrets = BTreeMap::new();
        secrets.insert(
            "db_password".to_string(),
            SecretString::from("TopSecretProdPass#999".to_string()),
        );

        let saved = service
            .save_connection(
                SaveConnectionInput {
                    id: None,
                    group_id: None,
                    kind: ConnectionKind::Mysql,
                    name: "生产订单库".to_string(),
                    environment_tag: EnvironmentTag::Prod,
                    read_only: true,
                    host: "10.10.0.12".to_string(),
                    port: 3306,
                    username: Some("readonly".to_string()),
                    ssh_tunnel_connection_id: None,
                    options: ConnectionOptions::Mysql(MysqlOptions::default()),
                },
                secrets,
            )
            .await?;

        assert!(saved.has_secret);
        assert_eq!(secret_store.len(), 1);

        service.database().checkpoint_wal()?;
        let raw_bytes = fs::read(&db_path)?;
        let raw_lossy = String::from_utf8_lossy(&raw_bytes);
        assert!(!raw_lossy.contains("TopSecretProdPass#999"));

        let export_path = dir.path().join("export.json");
        let export_res = service
            .export_sanitized_connections(&export_path, None)
            .await?;
        assert_eq!(export_res.count, 1);
        let export_text = fs::read_to_string(&export_path)?;
        assert!(!export_text.contains("TopSecretProdPass#999"));
        assert!(!export_text.contains("db_password"));

        service.delete_connection(saved.id).await?;
        assert!(secret_store.is_empty());
        Ok(())
    }
}
