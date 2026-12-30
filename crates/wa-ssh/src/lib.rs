//! `wa-ssh` 是纯 Rust SSH 交互终端、ProxyJump、本地端口转发隧道与联动 SFTP 传输引擎（Level 1）。
//!
//! 严禁依赖 `tauri`。对外通过 `SshEngineManager` 统一管理 SSH 会话、SFTP 子系统、
//! 本地回环端口转发与分块传输队列，并实现 `wa-core::TunnelProvider` 与 `SessionLifecycle`。

#![forbid(unsafe_code)]

pub mod client;
pub mod host_key;
pub mod model;
pub mod sftp;
pub mod terminal;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use parking_lot::RwLock;
use russh::client::Handle;
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;
use tracing::info;
use wa_core::{
    new_id, AppError, AppResult, ConnectionLookup, ConnectionOptions, EnvironmentTag, ErrorCode,
    KnownHostRecord, KnownHostStore, SecretStore, SessionLifecycle, SessionState, TunnelLease,
    TunnelProvider,
};

use crate::client::{
    connect_ssh_profile, spawn_local_port_forward, ConnectContext, SshClientHandler,
};
use crate::host_key::HostKeyVerifier;
use crate::sftp::{ActiveSftpSession, TransferManager};
use crate::terminal::PtySession;

pub use model::*;

struct ActiveSshSession {
    info: SshSessionInfo,
    handle: Arc<Handle<SshClientHandler>>,
    pty: Arc<PtySession>,
    cancel: CancellationToken,
}

struct ActivePortForward {
    info: PortForwardInfo,
    lease: TunnelLease,
}

/// 统一 SSH / SFTP / 隧道与传输队列引擎管理器。
pub struct SshEngineManager {
    lookup: Arc<dyn ConnectionLookup>,
    secrets: Arc<dyn SecretStore>,
    verifier: Arc<HostKeyVerifier>,
    ssh_sessions: RwLock<HashMap<String, ActiveSshSession>>,
    sftp_sessions: RwLock<HashMap<String, Arc<ActiveSftpSession>>>,
    forwards: RwLock<HashMap<String, ActivePortForward>>,
    transfers: TransferManager,
    root_cancel: CancellationToken,
}

impl SshEngineManager {
    /// 注入只读连接查询器、凭据库与主机指纹存储创建 SSH/SFTP 引擎。
    pub fn new(
        lookup: Arc<dyn ConnectionLookup>,
        secrets: Arc<dyn SecretStore>,
        known_hosts: Arc<dyn KnownHostStore>,
        max_concurrent_transfers: usize,
        root_cancel: CancellationToken,
    ) -> Self {
        Self {
            lookup,
            secrets,
            verifier: Arc::new(HostKeyVerifier::new(known_hosts)),
            ssh_sessions: RwLock::new(HashMap::new()),
            sftp_sessions: RwLock::new(HashMap::new()),
            forwards: RwLock::new(HashMap::new()),
            transfers: TransferManager::new(max_concurrent_transfers),
            root_cancel,
        }
    }

    /// 打开 SSH 交互终端会话（支持 ProxyJump、严格 `known_hosts` 与微批输出流）。
    #[allow(clippy::too_many_arguments)]
    pub async fn open_ssh_session(
        &self,
        connection_id: &str,
        cols: u32,
        rows: u32,
        strict_host_key: bool,
        connect_timeout: Duration,
        one_time_secret: Option<SecretString>,
        sink: Arc<dyn TerminalOutputSink>,
    ) -> AppResult<SshSessionInfo> {
        let profile = self.lookup.get_connection_profile(connection_id).await?;
        let ctx = ConnectContext {
            lookup: Arc::clone(&self.lookup),
            secrets: Arc::clone(&self.secrets),
            verifier: Arc::clone(&self.verifier),
            strict_host_key,
            connect_timeout,
            one_time_secret,
        };

        let handle = connect_ssh_profile(&profile, &ctx).await?;
        let session_id = format!("ssh_{}", new_id());
        let term_type = match &profile.options {
            ConnectionOptions::Ssh(opts) => opts
                .term_type
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or("xterm-256color")
                .to_string(),
            _ => "xterm-256color".to_string(),
        };

        let session_cancel = self.root_cancel.child_token();
        let pty = PtySession::start(
            session_id.clone(),
            Arc::clone(&handle),
            &term_type,
            cols,
            rows,
            sink,
            session_cancel.clone(),
        )
        .await?;

        let info = SshSessionInfo {
            session_id: session_id.clone(),
            connection_id: profile.id.clone(),
            connection_name: profile.name.clone(),
            host: profile.host.clone(),
            port: profile.port,
            username: profile.username.unwrap_or_else(|| "root".to_string()),
            environment_tag: profile.environment_tag,
            state: SessionState::Connected,
        };

        self.ssh_sessions.write().insert(
            session_id,
            ActiveSshSession {
                info: info.clone(),
                handle,
                pty: Arc::new(pty),
                cancel: session_cancel,
            },
        );
        Ok(info)
    }

    /// 向指定 SSH 会话写入终端输入字节。
    pub async fn write_ssh(&self, session_id: &str, data: Vec<u8>) -> AppResult<()> {
        let pty = self
            .ssh_sessions
            .read()
            .get(session_id)
            .map(|s| Arc::clone(&s.pty))
            .ok_or_else(|| AppError::new(ErrorCode::WaSessionNotFound, "SSH 会话不存在或已关闭"))?;
        pty.write(data).await
    }

    /// 调整指定 SSH 会话的 PTY 窗口大小。
    pub async fn resize_ssh(&self, session_id: &str, cols: u32, rows: u32) -> AppResult<()> {
        let pty = self
            .ssh_sessions
            .read()
            .get(session_id)
            .map(|s| Arc::clone(&s.pty))
            .ok_or_else(|| AppError::new(ErrorCode::WaSessionNotFound, "SSH 会话不存在或已关闭"))?;
        pty.resize(cols, rows).await
    }

    /// 关闭指定 SSH 会话及其下挂载的所有显式本地端口转发。
    pub async fn close_ssh_session(&self, session_id: &str) {
        let removed_forwards: Vec<ActivePortForward> = {
            let mut guard = self.forwards.write();
            let keys: Vec<String> = guard
                .iter()
                .filter(|(_, f)| f.info.session_id == session_id)
                .map(|(k, _)| k.clone())
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        for fwd in removed_forwards {
            fwd.lease.close();
        }

        let removed = self.ssh_sessions.write().remove(session_id);
        if let Some(session) = removed {
            session.pty.close().await;
            session.cancel.cancel();
            // 若无其他联动 SFTP 持有该底层 Handle，优雅发送 SSH Disconnect。
            if Arc::strong_count(&session.handle) == 1 {
                let _ = session
                    .handle
                    .disconnect(russh::Disconnect::ByApplication, "closed by user", "en")
                    .await;
            }
            info!(module = "ssh", session_id = %session_id, "SSH 终端会话已关闭");
        }
    }

    /// 信任指定主机公钥指纹。
    pub async fn trust_host_key(
        &self,
        host: &str,
        port: u16,
        algorithm: &str,
        fingerprint_sha256: &str,
        persist: bool,
    ) -> AppResult<()> {
        self.verifier
            .trust_host_key(host, port, algorithm, fingerprint_sha256, persist)
            .await
    }

    /// 列出全部持久化信任的 SSH `known_hosts`。
    pub async fn list_known_hosts(&self) -> AppResult<Vec<KnownHostRecord>> {
        self.verifier.list_known_hosts().await
    }

    /// 删除指定 `known_hosts` 记录。
    pub async fn delete_known_host(&self, id: &str) -> AppResult<()> {
        self.verifier.delete_known_host(id).await
    }

    /// 在活跃 SSH 会话上启动一条本地回环端口转发规则。
    pub async fn start_port_forward(
        &self,
        session_id: &str,
        rule: PortForwardRule,
    ) -> AppResult<PortForwardInfo> {
        let (handle, cancel) = self
            .ssh_sessions
            .read()
            .get(session_id)
            .map(|s| (Arc::clone(&s.handle), s.cancel.clone()))
            .ok_or_else(|| AppError::new(ErrorCode::WaSessionNotFound, "SSH 会话不存在或已断开"))?;

        let lease = spawn_local_port_forward(
            handle,
            rule.local_port,
            rule.remote_host.clone(),
            rule.remote_port,
            cancel,
        )
        .await?;

        let forward_id = format!("fwd_{}", new_id());
        let info = PortForwardInfo {
            forward_id: forward_id.clone(),
            session_id: session_id.to_string(),
            local_addr: lease.local_addr.to_string(),
            local_port: lease.local_addr.port(),
            remote_host: rule.remote_host,
            remote_port: rule.remote_port,
            label: rule.label,
        };

        self.forwards.write().insert(
            forward_id,
            ActivePortForward {
                info: info.clone(),
                lease,
            },
        );
        Ok(info)
    }

    /// 停止指定端口转发规则。
    pub fn stop_port_forward(&self, forward_id: &str) -> AppResult<()> {
        let Some(fwd) = self.forwards.write().remove(forward_id) else {
            return Err(AppError::not_found("端口转发规则不存在或已停止"));
        };
        fwd.lease.close();
        Ok(())
    }

    /// 列出指定 SSH 会话下所有运行中的端口转发规则。
    pub fn list_port_forwards(&self, session_id: &str) -> Vec<PortForwardInfo> {
        self.forwards
            .read()
            .values()
            .filter(|f| f.info.session_id == session_id)
            .map(|f| f.info.clone())
            .collect()
    }

    /// 打开独立 SFTP 会话（新建 SSH 认证连接并启动 SFTP 子系统）。
    pub async fn open_sftp_standalone(
        &self,
        connection_id: &str,
        strict_host_key: bool,
        connect_timeout: Duration,
        one_time_secret: Option<SecretString>,
    ) -> AppResult<SftpSessionInfo> {
        let profile = self.lookup.get_connection_profile(connection_id).await?;
        let ctx = ConnectContext {
            lookup: Arc::clone(&self.lookup),
            secrets: Arc::clone(&self.secrets),
            verifier: Arc::clone(&self.verifier),
            strict_host_key,
            connect_timeout,
            one_time_secret,
        };
        let handle = connect_ssh_profile(&profile, &ctx).await?;
        self.register_sftp_on_handle(
            profile.id,
            profile.name,
            None,
            profile.environment_tag,
            handle,
        )
        .await
    }

    /// 从活跃 SSH 终端会话一键复用底层认证连接开启 SFTP 子系统（免二次登录）。
    pub async fn open_sftp_from_ssh(&self, ssh_session_id: &str) -> AppResult<SftpSessionInfo> {
        let (handle, conn_id, conn_name, env) = self
            .ssh_sessions
            .read()
            .get(ssh_session_id)
            .map(|s| {
                (
                    Arc::clone(&s.handle),
                    s.info.connection_id.clone(),
                    s.info.connection_name.clone(),
                    s.info.environment_tag,
                )
            })
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaSessionNotFound,
                    "来源 SSH 会话已断开，无法联动开启 SFTP",
                )
            })?;

        self.register_sftp_on_handle(
            conn_id,
            conn_name,
            Some(ssh_session_id.to_string()),
            env,
            handle,
        )
        .await
    }

    async fn register_sftp_on_handle(
        &self,
        connection_id: String,
        connection_name: String,
        linked_ssh_session_id: Option<String>,
        environment_tag: EnvironmentTag,
        handle: Arc<Handle<SshClientHandler>>,
    ) -> AppResult<SftpSessionInfo> {
        let (session, home_dir) = ActiveSftpSession::open_on_handle(
            connection_id.clone(),
            connection_name.clone(),
            linked_ssh_session_id.clone(),
            environment_tag,
            handle,
        )
        .await?;

        let info = SftpSessionInfo {
            sftp_session_id: session.id.clone(),
            connection_id,
            connection_name,
            linked_ssh_session_id,
            environment_tag,
            home_dir,
        };

        self.sftp_sessions
            .write()
            .insert(session.id.clone(), Arc::new(session));
        Ok(info)
    }

    /// 关闭指定 SFTP 会话。
    pub async fn close_sftp_session(&self, sftp_session_id: &str) {
        let removed = self.sftp_sessions.write().remove(sftp_session_id);
        if let Some(session) = removed {
            session.close().await;
            info!(module = "sftp", sftp_session_id = %sftp_session_id, "SFTP 会话已关闭");
        }
    }

    /// 列出远端目录内容。
    pub async fn sftp_list_dir(
        &self,
        sftp_session_id: &str,
        remote_path: &str,
    ) -> AppResult<SftpDirListing> {
        let session = self.get_sftp(sftp_session_id)?;
        session.list_dir(remote_path).await
    }

    /// 执行远端文件系统变更。
    pub async fn sftp_fs_mutate(
        &self,
        sftp_session_id: &str,
        mutation: SftpFsMutation,
    ) -> AppResult<()> {
        let session = self.get_sftp(sftp_session_id)?;
        session.mutate(mutation).await
    }

    /// 快捷读取远端小文本文件。
    pub async fn sftp_read_text(
        &self,
        sftp_session_id: &str,
        remote_path: &str,
    ) -> AppResult<SftpTextFile> {
        let session = self.get_sftp(sftp_session_id)?;
        session.read_text_file(remote_path).await
    }

    /// 保存远端小文本文件。
    pub async fn sftp_write_text(
        &self,
        sftp_session_id: &str,
        remote_path: &str,
        content: &str,
    ) -> AppResult<()> {
        let session = self.get_sftp(sftp_session_id)?;
        session.write_text_file(remote_path, content).await
    }

    /// 启动队列式分块上传或下载任务。
    pub fn sftp_start_transfer(
        &self,
        sftp_session_id: &str,
        direction: TransferDirection,
        local_path: PathBuf,
        remote_path: String,
        sink: Arc<dyn TransferProgressSink>,
    ) -> AppResult<String> {
        let session = self.get_sftp(sftp_session_id)?;
        self.transfers.start_transfer(
            Arc::clone(&session.sftp),
            direction,
            local_path,
            remote_path,
            sink,
            self.root_cancel.clone(),
        )
    }

    /// 暂停、继续或取消 SFTP 传输任务。
    pub fn sftp_control_transfer(
        &self,
        task_id: &str,
        action: TransferControlAction,
    ) -> AppResult<()> {
        self.transfers.control_task(task_id, action)
    }

    fn get_sftp(&self, sftp_session_id: &str) -> AppResult<Arc<ActiveSftpSession>> {
        self.sftp_sessions
            .read()
            .get(sftp_session_id)
            .cloned()
            .ok_or_else(|| AppError::new(ErrorCode::WaSessionNotFound, "SFTP 会话不存在或已关闭"))
    }
}

#[async_trait]
impl TunnelProvider for SshEngineManager {
    /// 供 `wa-db` / `wa-redis` 透明穿透 SSH 跳板机建立本地回环端口转发隧道。
    async fn open_tunnel(
        &self,
        ssh_connection_id: &str,
        target_host: &str,
        target_port: u16,
        cancel: CancellationToken,
    ) -> AppResult<TunnelLease> {
        // 若已有该 SSH 连接的活跃终端会话，直接复用其底层 Handle，避免重复握手！
        let existing_handle = self
            .ssh_sessions
            .read()
            .values()
            .find(|s| s.info.connection_id == ssh_connection_id)
            .map(|s| Arc::clone(&s.handle));

        let handle = match existing_handle {
            Some(h) => h,
            None => {
                let profile = self
                    .lookup
                    .get_connection_profile(ssh_connection_id)
                    .await?;
                let ctx = ConnectContext {
                    lookup: Arc::clone(&self.lookup),
                    secrets: Arc::clone(&self.secrets),
                    verifier: Arc::clone(&self.verifier),
                    strict_host_key: true,
                    connect_timeout: Duration::from_secs(15),
                    one_time_secret: None,
                };
                connect_ssh_profile(&profile, &ctx).await?
            }
        };

        spawn_local_port_forward(handle, 0, target_host.to_string(), target_port, cancel).await
    }
}

#[async_trait]
impl SessionLifecycle for SshEngineManager {
    fn module_name(&self) -> &'static str {
        "ssh-sftp"
    }

    fn active_count(&self) -> usize {
        self.ssh_sessions.read().len()
            + self.sftp_sessions.read().len()
            + self.forwards.read().len()
            + self.transfers.active_count()
    }

    async fn shutdown_all(&self) {
        self.transfers.cancel_all();

        let all_forwards: Vec<ActivePortForward> =
            self.forwards.write().drain().map(|(_, f)| f).collect();
        for fwd in all_forwards {
            fwd.lease.close();
        }

        let all_sftp: Vec<Arc<ActiveSftpSession>> =
            self.sftp_sessions.write().drain().map(|(_, s)| s).collect();
        for sftp in all_sftp {
            sftp.close().await;
        }

        let all_ssh: Vec<ActiveSshSession> =
            self.ssh_sessions.write().drain().map(|(_, s)| s).collect();
        for ssh in all_ssh {
            ssh.pty.close().await;
            ssh.cancel.cancel();
            let _ = ssh
                .handle
                .disconnect(russh::Disconnect::ByApplication, "app shutting down", "en")
                .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use parking_lot::Mutex;
    use russh::keys::ssh_key::private::Ed25519Keypair;
    use russh::keys::PrivateKey;
    use russh::server::{Auth, ChannelOpenHandle, Msg, Session};
    use russh::{Channel, ChannelId};
    use wa_core::KnownHostRecord;

    use crate::client::{connect_over_stream, SshClientHandler};
    use crate::sftp::join_posix_path;

    use super::*;

    #[derive(Default)]
    struct FakeKnownHosts(RwLock<HashMap<(String, u16, String), KnownHostRecord>>);
    #[async_trait]
    impl KnownHostStore for FakeKnownHosts {
        async fn find_known_host(
            &self,
            host: &str,
            port: u16,
            algorithm: &str,
        ) -> AppResult<Option<KnownHostRecord>> {
            Ok(self
                .0
                .read()
                .get(&(host.to_string(), port, algorithm.to_string()))
                .cloned())
        }
        async fn upsert_known_host(
            &self,
            host: &str,
            port: u16,
            algorithm: &str,
            fingerprint_sha256: &str,
        ) -> AppResult<KnownHostRecord> {
            let rec = KnownHostRecord {
                id: new_id(),
                host: host.to_string(),
                port,
                algorithm: algorithm.to_string(),
                fingerprint_sha256: fingerprint_sha256.to_string(),
                first_seen_at_ms: 0,
                last_verified_at_ms: 0,
            };
            self.0
                .write()
                .insert((host.to_string(), port, algorithm.to_string()), rec.clone());
            Ok(rec)
        }
        async fn list_known_hosts(&self) -> AppResult<Vec<KnownHostRecord>> {
            Ok(self.0.read().values().cloned().collect())
        }
        async fn delete_known_host(&self, id: &str) -> AppResult<()> {
            self.0.write().retain(|_, v| v.id != id);
            Ok(())
        }
    }

    #[derive(Default)]
    struct CollectingSink(Mutex<Vec<u8>>);
    impl TerminalOutputSink for CollectingSink {
        fn send(&self, chunk: SshOutputChunk) {
            if let Some(b64) = chunk.data_base64 {
                if let Ok(bytes) = STANDARD.decode(b64) {
                    self.0.lock().extend_from_slice(&bytes);
                }
            }
        }
    }

    struct MockSshHandler;
    impl russh::server::Handler for MockSshHandler {
        type Error = russh::Error;

        async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
            if user == "tester" && password == "pass123" {
                Ok(Auth::Accept)
            } else {
                Ok(Auth::Reject {
                    proceed_with_methods: None,
                    partial_success: false,
                })
            }
        }

        async fn channel_open_session(
            &mut self,
            _channel: Channel<Msg>,
            reply: ChannelOpenHandle,
            _session: &mut Session,
        ) -> Result<(), Self::Error> {
            let _ = reply.accept().await;
            Ok(())
        }

        async fn pty_request(
            &mut self,
            channel: ChannelId,
            _term: &str,
            _col_width: u32,
            _row_height: u32,
            _pix_width: u32,
            _pix_height: u32,
            _modes: &[(russh::Pty, u32)],
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            let _ = session.channel_success(channel);
            Ok(())
        }

        async fn shell_request(
            &mut self,
            channel: ChannelId,
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            let _ = session.channel_success(channel);
            let _ = session.data(channel, b"welcome-mock-ssh\n".to_vec());
            Ok(())
        }

        async fn data(
            &mut self,
            channel: ChannelId,
            data: &[u8],
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            let mut echoed = b"echo:".to_vec();
            echoed.extend_from_slice(data);
            let _ = session.data(channel, echoed);
            Ok(())
        }
    }

    /// 使用纯内存 `tokio::io::duplex` 跑通真实 `russh` 握手、Host Key TOFU、密码认证、PTY 微批回显与指纹变更阻断。
    #[tokio::test]
    async fn test_in_memory_ssh_tofu_auth_pty_and_changed_key_block(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let host_key_v1 = PrivateKey::from(Ed25519Keypair::from_seed(&[42u8; 32]));
        let host_key_v2 = PrivateKey::from(Ed25519Keypair::from_seed(&[99u8; 32]));
        let verifier = Arc::new(HostKeyVerifier::new(Arc::new(FakeKnownHosts::default())));
        let client_cfg = Arc::new(russh::client::Config::default());

        // 1. 首次连接未知主机 → 必须返回 WA_SSH_HOST_KEY_UNTRUSTED 及指纹详情
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let srv_cfg_1 = Arc::new(russh::server::Config {
            keys: vec![host_key_v1.clone()],
            ..Default::default()
        });
        tokio::spawn(async move {
            let _ = russh::server::run_stream(srv_cfg_1, server_io, MockSshHandler).await;
        });

        let reject_1 = Arc::new(Mutex::new(None));
        let handler_1 = SshClientHandler {
            host: "mock.internal".to_string(),
            port: 22,
            strict_host_key: true,
            verifier: Arc::clone(&verifier),
            reject_error: Arc::clone(&reject_1),
        };
        let first = connect_over_stream(
            Arc::clone(&client_cfg),
            client_io,
            handler_1,
            Duration::from_secs(5),
            &reject_1,
            "mock.internal",
            22,
        )
        .await;
        let Err(untrusted_err) = first else {
            return Err("预期首次连接应因未信任 Host Key 被阻断".into());
        };
        assert_eq!(untrusted_err.code, ErrorCode::WaSshHostKeyUntrusted);
        let details = untrusted_err.details.ok_or("缺少 Host Key details")?;
        let alg = details["algorithm"].as_str().ok_or("缺少 algorithm")?;
        let fp = details["fingerprintSha256"]
            .as_str()
            .ok_or("缺少 fingerprintSha256")?;

        // 2. 信任指纹后重连 → 密码认证通过 + PTY 微批回显正常
        verifier
            .trust_host_key("mock.internal", 22, alg, fp, true)
            .await?;

        let (client_io_2, server_io_2) = tokio::io::duplex(64 * 1024);
        let srv_cfg_2 = Arc::new(russh::server::Config {
            keys: vec![host_key_v1],
            ..Default::default()
        });
        tokio::spawn(async move {
            let _ = russh::server::run_stream(srv_cfg_2, server_io_2, MockSshHandler).await;
        });

        let reject_2 = Arc::new(Mutex::new(None));
        let handler_2 = SshClientHandler {
            host: "mock.internal".to_string(),
            port: 22,
            strict_host_key: true,
            verifier: Arc::clone(&verifier),
            reject_error: Arc::clone(&reject_2),
        };
        let mut handle = connect_over_stream(
            Arc::clone(&client_cfg),
            client_io_2,
            handler_2,
            Duration::from_secs(5),
            &reject_2,
            "mock.internal",
            22,
        )
        .await?;
        let auth = handle.authenticate_password("tester", "pass123").await?;
        assert!(auth.success());

        let sink = Arc::new(CollectingSink::default());
        let pty = PtySession::start(
            "ssh_test_1".to_string(),
            Arc::new(handle),
            "xterm-256color",
            80,
            24,
            sink.clone(),
            CancellationToken::new(),
        )
        .await?;
        pty.write(b"ping".to_vec()).await?;
        tokio::time::sleep(Duration::from_millis(80)).await;
        let captured = String::from_utf8_lossy(&sink.0.lock()).to_string();
        assert!(captured.contains("welcome-mock-ssh"));
        assert!(captured.contains("echo:ping"));
        pty.close().await;

        // 3. 远端主机更换公钥 → 必须触发 WA_SSH_HOST_KEY_CHANGED 阻断防 MITM
        let (client_io_3, server_io_3) = tokio::io::duplex(64 * 1024);
        let srv_cfg_3 = Arc::new(russh::server::Config {
            keys: vec![host_key_v2],
            ..Default::default()
        });
        tokio::spawn(async move {
            let _ = russh::server::run_stream(srv_cfg_3, server_io_3, MockSshHandler).await;
        });

        let reject_3 = Arc::new(Mutex::new(None));
        let handler_3 = SshClientHandler {
            host: "mock.internal".to_string(),
            port: 22,
            strict_host_key: true,
            verifier: Arc::clone(&verifier),
            reject_error: Arc::clone(&reject_3),
        };
        let changed = connect_over_stream(
            client_cfg,
            client_io_3,
            handler_3,
            Duration::from_secs(5),
            &reject_3,
            "mock.internal",
            22,
        )
        .await;
        let Err(changed_err) = changed else {
            return Err("预期主机指纹变更应被阻断".into());
        };
        assert_eq!(changed_err.code, ErrorCode::WaSshHostKeyChanged);

        // 4. 校验 POSIX 路径拼接工具
        assert_eq!(join_posix_path("/", "etc"), "/etc");
        assert_eq!(join_posix_path("/var/log/", "app.log"), "/var/log/app.log");
        Ok(())
    }
}
