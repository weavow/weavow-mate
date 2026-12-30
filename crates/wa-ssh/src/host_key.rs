//! SSH Host Key（`known_hosts`）SHA-256 指纹核验与信任管理。
//!
//! 实现 TOFU（首次连接确认）与指纹变更强阻断机制，防范中间人攻击（MITM）。

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::RwLock;
use russh::keys::{HashAlg, PublicKeyOrCertificate};
use wa_core::{AppError, AppResult, ErrorCode, KnownHostRecord, KnownHostStore};

/// 主机指纹校验管理器，结合持久化 `KnownHostStore` 与本次运行期内存临时信任表。
pub struct HostKeyVerifier {
    store: Arc<dyn KnownHostStore>,
    /// 仅当前应用运行期有效的临时信任映射：`(host_lower, port, alg) -> fingerprint_sha256`。
    session_trusts: RwLock<HashMap<(String, u16, String), String>>,
}

impl HostKeyVerifier {
    /// 注入持久化 `KnownHostStore` 创建校验器。
    pub fn new(store: Arc<dyn KnownHostStore>) -> Self {
        Self {
            store,
            session_trusts: RwLock::new(HashMap::new()),
        }
    }

    /// 核验远端主机在 SSH 握手阶段提供的公钥指纹。
    ///
    /// - 严格模式下：未知主机返回 `WA_SSH_HOST_KEY_UNTRUSTED`；指纹变更返回 `WA_SSH_HOST_KEY_CHANGED`；
    /// - 非严格模式下：仅记录并放行。
    pub async fn verify_server_key(
        &self,
        host: &str,
        port: u16,
        server_key: &PublicKeyOrCertificate,
        strict_mode: bool,
    ) -> AppResult<()> {
        let pub_key = server_key.public_key();
        let algorithm = pub_key.algorithm().as_str().to_string();
        let fingerprint = pub_key.fingerprint(HashAlg::Sha256).to_string();
        let normalized_host = host.to_ascii_lowercase();

        if !strict_mode {
            return Ok(());
        }

        // 先检查本次会话内用户手动允许的临时信任。
        let mem_key = (normalized_host.clone(), port, algorithm.clone());
        if let Some(expected_fp) = self.session_trusts.read().get(&mem_key).cloned() {
            if expected_fp == fingerprint {
                return Ok(());
            }
            return Err(host_key_changed_error(
                host,
                port,
                &algorithm,
                &expected_fp,
                &fingerprint,
            ));
        }

        // 再查询持久化 `known_hosts` 表。
        match self
            .store
            .find_known_host(&normalized_host, port, &algorithm)
            .await?
        {
            Some(record) => {
                if record.fingerprint_sha256 == fingerprint {
                    // 刷新最近核验时间（最佳努力）。
                    let _ = self
                        .store
                        .upsert_known_host(&normalized_host, port, &algorithm, &fingerprint)
                        .await;
                    Ok(())
                } else {
                    Err(host_key_changed_error(
                        host,
                        port,
                        &algorithm,
                        &record.fingerprint_sha256,
                        &fingerprint,
                    ))
                }
            }
            None => Err(AppError::new(
                ErrorCode::WaSshHostKeyUntrusted,
                format!(
                    "首次连接主机 {host}:{port}，请核对服务端公钥指纹（{algorithm}）后决定是否信任"
                ),
            )
            .with_details(serde_json::json!({
                "host": host,
                "port": port,
                "algorithm": algorithm,
                "fingerprintSha256": fingerprint,
            }))),
        }
    }

    /// 登记用户显式确认信任的主机指纹（`persist = true` 写入本地 SQLite，否则仅本次会话有效）。
    pub async fn trust_host_key(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
        fingerprint_sha256: &str,
        persist: bool,
    ) -> AppResult<()> {
        if host.trim().is_empty()
            || algorithm.trim().is_empty()
            || fingerprint_sha256.trim().is_empty()
        {
            return Err(AppError::validation("主机指纹参数不完整"));
        }

        let normalized_host = host.trim().to_ascii_lowercase();
        let clean_alg = algorithm.trim().to_string();
        let clean_fp = fingerprint_sha256.trim().to_string();

        self.session_trusts.write().insert(
            (normalized_host.clone(), port, clean_alg.clone()),
            clean_fp.clone(),
        );

        if persist {
            self.store
                .upsert_known_host(&normalized_host, port, &clean_alg, &clean_fp)
                .await?;
        }
        Ok(())
    }

    /// 列出全部持久化信任主机记录。
    pub async fn list_known_hosts(&self) -> AppResult<Vec<KnownHostRecord>> {
        self.store.list_known_hosts().await
    }

    /// 删除指定主机指纹记录。
    pub async fn delete_known_host(&self, id: &str) -> AppResult<()> {
        self.store.delete_known_host(id).await
    }
}

fn host_key_changed_error(
    host: &str,
    port: u16,
    algorithm: &str,
    expected_fp: &str,
    actual_fp: &str,
) -> AppError {
    AppError::new(
        ErrorCode::WaSshHostKeyChanged,
        format!(
            "警告：主机 {host}:{port} 的 SSH 公钥指纹已发生变化，存在中间人攻击或主机重装风险，已阻断连接"
        ),
    )
    .with_details(serde_json::json!({
        "host": host,
        "port": port,
        "algorithm": algorithm,
        "expectedFingerprint": expected_fp,
        "fingerprintSha256": actual_fp,
    }))
}
