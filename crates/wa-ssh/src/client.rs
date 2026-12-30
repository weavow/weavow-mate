//! `russh` 异步客户端建连、认证（密码 / 私钥 / ssh-agent）、多跳 ProxyJump 与本地端口转发实现。

use std::collections::HashSet;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use russh::client::{self, Handle};
use russh::keys::{load_secret_key, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use secrecy::{ExposeSecret, SecretString};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use wa_core::{
    AppError, AppResult, ConnectionKind, ConnectionLookup, ConnectionOptions, ConnectionProfile,
    ErrorCode, SecretRef, SecretStore, SshAuthMethod, SshOptions, TunnelLease,
};

use crate::host_key::HostKeyVerifier;

/// 多跳 ProxyJump 最大允许跳数，防配置环路或失控递归。
const MAX_JUMP_HOPS: usize = 5;

/// `russh` 客户端事件处理器，承载严格 Host Key 指纹核验与拒绝原因透传。
pub struct SshClientHandler {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) strict_host_key: bool,
    pub(crate) verifier: Arc<HostKeyVerifier>,
    pub(crate) reject_error: Arc<Mutex<Option<AppError>>>,
}

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        match self
            .verifier
            .verify_server_key(
                &self.host,
                self.port,
                server_public_key,
                self.strict_host_key,
            )
            .await
        {
            Ok(()) => Ok(true),
            Err(app_err) => {
                *self.reject_error.lock() = Some(app_err);
                Ok(false)
            }
        }
    }
}

/// 建连上下文与可选一次性输入凭据（不入盘）。
pub struct ConnectContext {
    /// 只读连接元数据查询器（用于解析 ProxyJump 上游跳板机）。
    pub lookup: Arc<dyn ConnectionLookup>,
    /// 敏感凭据库（macOS Keychain / 内存测试替身）。
    pub secrets: Arc<dyn SecretStore>,
    /// 主机指纹校验器。
    pub verifier: Arc<HostKeyVerifier>,
    /// 是否强制校验 `known_hosts`。
    pub strict_host_key: bool,
    /// 连接超时时间。
    pub connect_timeout: Duration,
    /// 可选一次性密码/私钥口令（覆盖 Keychain，适用于未保存密码临时登录）。
    pub one_time_secret: Option<SecretString>,
}

/// 建立并认证到达目标 SSH 配置的底层 `Handle`（透明支持多跳 ProxyJump）。
pub async fn connect_ssh_profile(
    profile: &ConnectionProfile,
    ctx: &ConnectContext,
) -> AppResult<Arc<Handle<SshClientHandler>>> {
    let mut visited = HashSet::new();
    connect_ssh_recursive(profile, ctx, &mut visited, 0).await
}

type BoxConnectFuture<'a> =
    Pin<Box<dyn Future<Output = AppResult<Arc<Handle<SshClientHandler>>>> + Send + 'a>>;

fn connect_ssh_recursive<'a>(
    profile: &'a ConnectionProfile,
    ctx: &'a ConnectContext,
    visited: &'a mut HashSet<String>,
    depth: usize,
) -> BoxConnectFuture<'a> {
    Box::pin(async move {
        if profile.kind != ConnectionKind::Ssh {
            return Err(AppError::validation("目标连接配置不是 SSH 类型"));
        }
        if depth > MAX_JUMP_HOPS {
            return Err(AppError::new(
                ErrorCode::WaSshTunnelFailed,
                "ProxyJump 跳板机层级超过上限（最多 5 跳）",
            ));
        }
        if !visited.insert(profile.id.clone()) {
            return Err(AppError::new(
                ErrorCode::WaSshTunnelFailed,
                "检测到 ProxyJump 跳板机配置存在循环引用",
            ));
        }

        let ssh_opts = match &profile.options {
            ConnectionOptions::Ssh(opts) => opts.clone(),
            _ => SshOptions::default(),
        };

        let keepalive_secs = u64::from(ssh_opts.keepalive_interval_sec.unwrap_or(30).max(5));
        let mut cfg = client::Config {
            keepalive_interval: Some(Duration::from_secs(keepalive_secs)),
            keepalive_max: 3,
            ..Default::default()
        };
        cfg.inactivity_timeout = None;
        let config = Arc::new(cfg);

        let reject_error = Arc::new(Mutex::new(None));
        let handler = SshClientHandler {
            host: profile.host.clone(),
            port: profile.port,
            strict_host_key: ctx.strict_host_key,
            verifier: Arc::clone(&ctx.verifier),
            reject_error: Arc::clone(&reject_error),
        };

        let mut handle = if let Some(jump_id) = &ssh_opts.jump_host_connection_id {
            let jump_profile = ctx.lookup.get_connection_profile(jump_id).await?;
            let jump_handle = connect_ssh_recursive(&jump_profile, ctx, visited, depth + 1).await?;

            let channel = tokio::time::timeout(
                ctx.connect_timeout,
                jump_handle.channel_open_direct_tcpip(
                    profile.host.clone(),
                    u32::from(profile.port),
                    "127.0.0.1",
                    0,
                ),
            )
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    format!("经跳板机转发连接 {}:{} 超时", profile.host, profile.port),
                )
            })?
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaSshTunnelFailed,
                    format!("跳板机拒绝转发到 {}:{}：{err}", profile.host, profile.port),
                )
            })?;

            connect_over_stream(
                config,
                channel.into_stream(),
                handler,
                ctx.connect_timeout,
                &reject_error,
                &profile.host,
                profile.port,
            )
            .await?
        } else {
            let addr = format!("{}:{}", profile.host, profile.port);
            let stream = tokio::time::timeout(ctx.connect_timeout, TcpStream::connect(&addr))
                .await
                .map_err(|_| {
                    AppError::new(
                        ErrorCode::WaOperationTimeout,
                        format!("连接 SSH 主机 {addr} 超时"),
                    )
                })?
                .map_err(|err| {
                    AppError::new(
                        ErrorCode::WaNetConnectFailed,
                        format!("无法连接到 SSH 主机 {addr}：{err}"),
                    )
                })?;

            connect_over_stream(
                config,
                stream,
                handler,
                ctx.connect_timeout,
                &reject_error,
                &profile.host,
                profile.port,
            )
            .await?
        };

        let username = profile
            .username
            .as_deref()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or("root");

        // 仅目标终端节点（depth == 0）采用外部传入的临时一次性口令，跳板机从 Keychain 读取各自凭据。
        let one_time = if depth == 0 {
            ctx.one_time_secret.as_ref()
        } else {
            None
        };

        authenticate_handle(
            &mut handle,
            profile,
            &ssh_opts,
            username,
            &ctx.secrets,
            one_time,
        )
        .await?;

        info!(
            module = "ssh",
            connection_id = %profile.id,
            host = %profile.host,
            port = profile.port,
            hops = depth,
            "SSH 连接与认证成功"
        );
        Ok(Arc::new(handle))
    })
}

pub(crate) async fn connect_over_stream<S>(
    config: Arc<client::Config>,
    stream: S,
    handler: SshClientHandler,
    timeout: Duration,
    reject_error: &Arc<Mutex<Option<AppError>>>,
    host: &str,
    port: u16,
) -> AppResult<Handle<SshClientHandler>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let res = tokio::time::timeout(timeout, client::connect_stream(config, stream, handler)).await;
    match res {
        Ok(Ok(handle)) => Ok(handle),
        Ok(Err(err)) => {
            if let Some(host_key_err) = reject_error.lock().take() {
                return Err(host_key_err);
            }
            Err(AppError::new(
                ErrorCode::WaNetConnectFailed,
                format!("SSH 握手失败（{host}:{port}）：{err}"),
            ))
        }
        Err(_) => Err(AppError::new(
            ErrorCode::WaOperationTimeout,
            format!("SSH 握手超时（{host}:{port}）"),
        )),
    }
}

async fn authenticate_handle(
    handle: &mut Handle<SshClientHandler>,
    profile: &ConnectionProfile,
    opts: &SshOptions,
    username: &str,
    secrets: &Arc<dyn SecretStore>,
    one_time_secret: Option<&SecretString>,
) -> AppResult<()> {
    match opts.auth_method {
        SshAuthMethod::Password => {
            let password = resolve_secret(profile, "ssh_password", secrets, one_time_secret)
                .await?
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::WaSshAuthFailed,
                        "未配置 SSH 登录密码，请在连接配置中填写密码或临时输入密码",
                    )
                })?;

            let auth = handle
                .authenticate_password(username, password.expose_secret())
                .await
                .map_err(|err| {
                    AppError::new(
                        ErrorCode::WaSshAuthFailed,
                        format!("SSH 密码认证通信异常：{err}"),
                    )
                })?;

            if !auth.success() {
                return Err(AppError::new(
                    ErrorCode::WaSshAuthFailed,
                    "SSH 用户名或密码不正确，服务端拒绝认证",
                ));
            }
            Ok(())
        }
        SshAuthMethod::PrivateKey => {
            let raw_path = opts
                .private_key_path
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or("~/.ssh/id_ed25519");
            let expanded = expand_tilde_path(raw_path);

            let passphrase =
                resolve_secret(profile, "ssh_passphrase", secrets, one_time_secret).await?;

            let key_path_owned = expanded.clone();
            let private_key = tokio::task::spawn_blocking(move || {
                load_secret_key(
                    &key_path_owned,
                    passphrase.as_ref().map(|s| s.expose_secret()),
                )
            })
            .await
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaInternalTaskPanicked,
                    format!("加载私钥线程异常：{err}"),
                )
            })?
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaSshAuthFailed,
                    format!(
                        "加载本地私钥失败（{}）：{err}（若私钥已加密，请检查私钥口令）",
                        expanded.display()
                    ),
                )
            })?;

            let best_hash = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let key_with_hash = PrivateKeyWithHashAlg::new(Arc::new(private_key), best_hash);
            let auth = handle
                .authenticate_publickey(username, key_with_hash)
                .await
                .map_err(|err| {
                    AppError::new(
                        ErrorCode::WaSshAuthFailed,
                        format!("SSH 公钥认证失败：{err}"),
                    )
                })?;

            if !auth.success() {
                return Err(AppError::new(
                    ErrorCode::WaSshAuthFailed,
                    "SSH 私钥未被服务端接受，请核对用户名及服务端 authorized_keys",
                ));
            }
            Ok(())
        }
        SshAuthMethod::Agent => authenticate_via_agent(handle, username).await,
    }
}

#[cfg(unix)]
async fn authenticate_via_agent(
    handle: &mut Handle<SshClientHandler>,
    username: &str,
) -> AppResult<()> {
    use russh::keys::agent::client::AgentClient;

    let mut agent = AgentClient::connect_env().await.map_err(|err| {
        AppError::new(
            ErrorCode::WaSshAuthFailed,
            format!("无法连接 macOS ssh-agent（SSH_AUTH_SOCK）：{err}"),
        )
    })?;

    let identities = agent.request_identities().await.map_err(|err| {
        AppError::new(
            ErrorCode::WaSshAuthFailed,
            format!("从 ssh-agent 读取密钥列表失败：{err}"),
        )
    })?;

    if identities.is_empty() {
        return Err(AppError::new(
            ErrorCode::WaSshAuthFailed,
            "当前 ssh-agent 中没有已加载的私钥，请先执行 ssh-add",
        ));
    }

    let best_hash = handle
        .best_supported_rsa_hash()
        .await
        .ok()
        .flatten()
        .flatten();

    for identity in identities {
        match identity {
            russh::keys::agent::AgentIdentity::PublicKey { key: pubkey, .. } => {
                let hash_alg = if pubkey.algorithm().is_rsa() {
                    best_hash
                } else {
                    None
                };
                match handle
                    .authenticate_publickey_with(username, pubkey, hash_alg, &mut agent)
                    .await
                {
                    Ok(res) if res.success() => return Ok(()),
                    _ => continue,
                }
            }
            russh::keys::agent::AgentIdentity::Certificate { certificate, .. } => {
                let hash_alg = if certificate.algorithm().is_rsa() {
                    best_hash
                } else {
                    None
                };
                match handle
                    .authenticate_certificate_with(username, certificate, hash_alg, &mut agent)
                    .await
                {
                    Ok(res) if res.success() => return Ok(()),
                    _ => continue,
                }
            }
        }
    }

    Err(AppError::new(
        ErrorCode::WaSshAuthFailed,
        "ssh-agent 中所有已加载私钥均未被服务端接受",
    ))
}

#[cfg(not(unix))]
async fn authenticate_via_agent(
    _handle: &mut Handle<SshClientHandler>,
    _username: &str,
) -> AppResult<()> {
    Err(AppError::new(
        ErrorCode::WaSshAuthFailed,
        "当前平台暂不支持 Unix SSH_AUTH_SOCK Agent 认证",
    ))
}

async fn resolve_secret(
    profile: &ConnectionProfile,
    field: &str,
    secrets: &Arc<dyn SecretStore>,
    one_time: Option<&SecretString>,
) -> AppResult<Option<SecretString>> {
    if let Some(secret) = one_time {
        return Ok(Some(secret.clone()));
    }
    let secret_ref = profile
        .secret_refs
        .get(field)
        .cloned()
        .unwrap_or_else(|| SecretRef::for_connection(&profile.id, field));

    let store = Arc::clone(secrets);
    tokio::task::spawn_blocking(move || store.get_secret(&secret_ref))
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaInternalTaskPanicked,
                format!("读取钥匙串凭据线程异常：{err}"),
            )
        })?
}

/// 展开 `~/` 开头的 macOS 本地私钥路径。
pub fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// 在已认证 SSH 句柄上启动本地回环端口转发（强制绑定 `127.0.0.1`，严禁暴露 `0.0.0.0`）。
pub async fn spawn_local_port_forward(
    handle: Arc<Handle<SshClientHandler>>,
    local_port: u16,
    remote_host: String,
    remote_port: u16,
    cancel: CancellationToken,
) -> AppResult<TunnelLease> {
    if remote_host.trim().is_empty() || remote_port == 0 {
        return Err(AppError::validation("端口转发目标主机与端口不能为空"));
    }

    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), local_port);
    let listener = TcpListener::bind(bind_addr).await.map_err(|err| {
        AppError::new(
            ErrorCode::WaSshTunnelFailed,
            format!("绑定本地转发端口 127.0.0.1:{local_port} 失败：{err}"),
        )
    })?;
    let actual_addr = listener.local_addr().map_err(|err| {
        AppError::new(
            ErrorCode::WaSshTunnelFailed,
            format!("获取本地转发监听地址失败：{err}"),
        )
    })?;

    let task_cancel = cancel.child_token();
    let loop_cancel = task_cancel.clone();
    tokio::spawn(async move {
        debug!(
            module = "ssh",
            local_addr = %actual_addr,
            remote = %format!("{remote_host}:{remote_port}"),
            "本地回环端口转发监听已启动"
        );
        loop {
            tokio::select! {
                _ = loop_cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((mut inbound, peer)) = accepted else {
                        break;
                    };
                    let h = Arc::clone(&handle);
                    let r_host = remote_host.clone();
                    let conn_cancel = loop_cancel.child_token();
                    tokio::spawn(async move {
                        let open_res = h.channel_open_direct_tcpip(
                            r_host,
                            u32::from(remote_port),
                            peer.ip().to_string(),
                            u32::from(peer.port()),
                        ).await;
                        let Ok(channel) = open_res else {
                            warn!(module = "ssh", "打开 direct-tcpip 转发通道失败");
                            return;
                        };
                        let mut ssh_stream = channel.into_stream();
                        tokio::select! {
                            _ = conn_cancel.cancelled() => {}
                            _ = tokio::io::copy_bidirectional(&mut inbound, &mut ssh_stream) => {}
                        }
                    });
                }
            }
        }
        debug!(module = "ssh", local_addr = %actual_addr, "本地端口转发监听已关闭");
    });

    Ok(TunnelLease::new(actual_addr, task_cancel))
}
