//! 纯 Rust Kafka 二进制线协议传输层：TCP/TLS 帧收发、`ApiVersions` 版本协商与 SASL（PLAIN / SCRAM-SHA-256 / SCRAM-SHA-512）认证。

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Once};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STD;
use base64::Engine;
use bytes::{BufMut, Bytes, BytesMut};
use hmac::{Hmac, KeyInit, Mac};
use kafka_protocol::error::ResponseError;
use kafka_protocol::messages::{
    ApiKey, ApiVersionsRequest, RequestHeader, ResponseHeader, SaslAuthenticateRequest,
    SaslHandshakeRequest,
};
use kafka_protocol::protocol::{Decodable, Encodable, HeaderVersion, Request, StrBytes};
use pbkdf2::pbkdf2_hmac;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as RustlsError, RootCertStore, SignatureScheme,
};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256, Sha512};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;
use tracing::warn;
use uuid::Uuid;
use wa_core::{redact_sensitive_text, AppError, AppResult, ErrorCode, KafkaSaslMechanism, TlsMode};

/// 单帧 Kafka 响应体最大安全字节上限（64 MiB，防止畸形报文 OOM）。
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

static CRYPTO_PROVIDER_INIT: Once = Once::new();

#[allow(deprecated)]
fn ensure_rustls_provider() {
    CRYPTO_PROVIDER_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// 单条 Broker 建连配置。
#[derive(Clone)]
pub struct BrokerDialConfig {
    /// 实际 TCP 连接主机（直连主机或 SSH 隧道 `127.0.0.1`）。
    pub connect_host: String,
    /// 实际 TCP 端口。
    pub connect_port: u16,
    /// TLS SNI 服务器名称（通常为真实目标主机名）。
    pub sni_host: String,
    /// TLS 模式。
    pub tls_mode: TlsMode,
    /// 可选自定义 CA PEM 路径。
    pub ca_cert_path: Option<String>,
    /// SASL 认证机制。
    pub sasl_mechanism: KafkaSaslMechanism,
    /// SASL 用户名。
    pub username: Option<String>,
    /// SASL 密码（仅内存持有）。
    pub password: Option<SecretString>,
    /// Kafka Client ID。
    pub client_id: String,
    /// 单次请求超时。
    pub timeout: Duration,
}

enum KafkaStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
    #[cfg(test)]
    Duplex(tokio::io::DuplexStream),
}

impl KafkaStream {
    async fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        match self {
            Self::Plain(s) => s.write_all(buf).await,
            Self::Tls(s) => s.write_all(buf).await,
            #[cfg(test)]
            Self::Duplex(s) => s.write_all(buf).await,
        }
    }

    async fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(s) => s.flush().await,
            Self::Tls(s) => s.flush().await,
            #[cfg(test)]
            Self::Duplex(s) => s.flush().await,
        }
    }

    async fn read_exact(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.read_exact(buf).await,
            Self::Tls(s) => s.read_exact(buf).await,
            #[cfg(test)]
            Self::Duplex(s) => s.read_exact(buf).await,
        }
    }
}

/// 与单个 Kafka Broker 维持的有状态异步二进制连接。
pub struct KafkaBrokerConn {
    stream: KafkaStream,
    client_id: StrBytes,
    next_correlation_id: i32,
    api_versions: HashMap<i16, (i16, i16)>,
    request_timeout: Duration,
}

impl KafkaBrokerConn {
    /// 建立 TCP/TLS 连接，完成 `ApiVersions` 协商与可选 SASL 认证。
    pub async fn connect(cfg: &BrokerDialConfig) -> AppResult<Self> {
        let addr = format!("{}:{}", cfg.connect_host, cfg.connect_port);
        let tcp = timeout(cfg.timeout, TcpStream::connect(&addr))
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    format!("连接 Kafka Broker（{addr}）超时"),
                )
            })?
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaNetConnectFailed,
                    format!("无法连接到 Kafka Broker（{addr}）：{err}"),
                )
            })?;
        let _ = tcp.set_nodelay(true);

        let stream = if cfg.tls_mode == TlsMode::Disabled {
            KafkaStream::Plain(tcp)
        } else {
            let tls_cfg = build_rustls_client_config(cfg.tls_mode, cfg.ca_cert_path.as_deref())?;
            let connector = TlsConnector::from(Arc::new(tls_cfg));
            let sni = ServerName::try_from(cfg.sni_host.clone())
                .or_else(|_| ServerName::try_from("localhost".to_string()))
                .map_err(|err| {
                    AppError::new(
                        ErrorCode::WaNetTlsHandshakeFailed,
                        format!("无效的 Kafka TLS 服务器名称：{err}"),
                    )
                })?;
            let tls = timeout(cfg.timeout, connector.connect(sni, tcp))
                .await
                .map_err(|_| {
                    AppError::new(
                        ErrorCode::WaOperationTimeout,
                        format!("Kafka TLS 握手超时（{addr}）"),
                    )
                })?
                .map_err(|err| {
                    AppError::new(
                        ErrorCode::WaNetTlsHandshakeFailed,
                        format!("Kafka TLS 握手失败（{addr}）：{err}"),
                    )
                })?;
            KafkaStream::Tls(Box::new(tls))
        };

        let mut conn = Self {
            stream,
            client_id: StrBytes::from_string(cfg.client_id.clone()),
            next_correlation_id: 1,
            api_versions: HashMap::new(),
            request_timeout: cfg.timeout,
        };

        conn.negotiate_api_versions().await?;
        if cfg.sasl_mechanism != KafkaSaslMechanism::None {
            conn.authenticate_sasl(cfg).await?;
        }
        Ok(conn)
    }

    /// 供单元测试通过内存双向流进行无套接字线协议端到端验证。
    #[cfg(test)]
    pub(crate) async fn connect_duplex(
        stream: tokio::io::DuplexStream,
        cfg: &BrokerDialConfig,
    ) -> AppResult<Self> {
        let mut conn = Self {
            stream: KafkaStream::Duplex(stream),
            client_id: StrBytes::from_string(cfg.client_id.clone()),
            next_correlation_id: 1,
            api_versions: HashMap::new(),
            request_timeout: cfg.timeout,
        };
        conn.negotiate_api_versions().await?;
        if cfg.sasl_mechanism != KafkaSaslMechanism::None {
            conn.authenticate_sasl(cfg).await?;
        }
        Ok(conn)
    }

    /// 返回当前 Broker 支持的 API 数量。
    pub fn api_version_count(&self) -> usize {
        self.api_versions.len()
    }

    /// 依据 Broker 协商结果与客户端支持区间选择最高公共版本。
    pub fn negotiate_version(&self, api_key: i16, client_min: i16, client_max: i16) -> Option<i16> {
        if let Some(&(broker_min, broker_max)) = self.api_versions.get(&api_key) {
            let low = client_min.max(broker_min);
            let high = client_max.min(broker_max);
            if low <= high {
                Some(high)
            } else {
                None
            }
        } else {
            // 若 Broker 未返回该 API 版本（极老集群），退回客户端最低安全版本。
            Some(client_min)
        }
    }

    /// 发送一个 Kafka RPC 请求并解码对应响应。
    pub async fn send<R: Request>(
        &mut self,
        request: R,
        client_min: i16,
        client_max: i16,
    ) -> AppResult<(i16, R::Response)> {
        let version = self
            .negotiate_version(R::KEY, client_min, client_max)
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!(
                        "Kafka Broker 与客户端缺少公共协议版本（API Key={}，支持范围 {}..={}）",
                        R::KEY,
                        client_min,
                        client_max
                    ),
                )
            })?;
        let resp = self.send_with_version(request, version).await?;
        Ok((version, resp))
    }

    /// 按显式协议版本发送单个 Kafka RPC 并读取响应。
    pub async fn send_with_version<R: Request>(
        &mut self,
        request: R,
        version: i16,
    ) -> AppResult<R::Response> {
        let corr_id = self.next_correlation_id;
        self.next_correlation_id = self.next_correlation_id.wrapping_add(1).max(1);

        let mut header = RequestHeader::default();
        header.request_api_key = R::KEY;
        header.request_api_version = version;
        header.correlation_id = corr_id;
        header.client_id = Some(self.client_id.clone());

        let header_version = R::header_version(version);
        let mut payload = BytesMut::with_capacity(256);
        header.encode(&mut payload, header_version).map_err(|err| {
            AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!("编码 Kafka 请求头失败：{err}"),
            )
        })?;
        request.encode(&mut payload, version).map_err(|err| {
            AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "编码 Kafka 请求体失败（API Key={} v{version}）：{err}",
                    R::KEY
                ),
            )
        })?;

        let frame_len = i32::try_from(payload.len())
            .map_err(|_| AppError::validation("单次 Kafka 请求报文体积超过协议限制"))?;
        let mut wire = BytesMut::with_capacity(4 + payload.len());
        wire.put_i32(frame_len);
        wire.extend_from_slice(&payload);

        let req_timeout = self.request_timeout;
        timeout(req_timeout, async {
            self.stream.write_all(&wire).await?;
            self.stream.flush().await
        })
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::WaOperationTimeout,
                format!("发送 Kafka 请求超时（API Key={}）", R::KEY),
            )
        })?
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaSessionDisconnected,
                format!("写入 Kafka 网络流失败：{err}"),
            )
        })?;

        let mut len_buf = [0u8; 4];
        timeout(req_timeout, self.stream.read_exact(&mut len_buf))
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    format!("等待 Kafka Broker 响应超时（API Key={}）", R::KEY),
                )
            })?
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaSessionDisconnected,
                    format!("读取 Kafka 响应长度失败（连接可能已关闭）：{err}"),
                )
            })?;

        let resp_len_i32 = i32::from_be_bytes(len_buf);
        if resp_len_i32 <= 0 || (resp_len_i32 as usize) > MAX_FRAME_BYTES {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!("收到非法的 Kafka 响应帧长度：{resp_len_i32} 字节"),
            ));
        }

        let mut resp_vec = vec![0u8; resp_len_i32 as usize];
        timeout(req_timeout, self.stream.read_exact(&mut resp_vec))
            .await
            .map_err(|_| {
                AppError::new(
                    ErrorCode::WaOperationTimeout,
                    format!("读取 Kafka 响应体超时（API Key={}）", R::KEY),
                )
            })?
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaSessionDisconnected,
                    format!("读取 Kafka 响应体失败：{err}"),
                )
            })?;

        let mut resp_bytes = Bytes::from(resp_vec);
        let resp_header_version = R::Response::header_version(version);
        let resp_header =
            ResponseHeader::decode(&mut resp_bytes, resp_header_version).map_err(|err| {
                AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!(
                        "解码 Kafka 响应头失败（API Key={} v{version}）：{err}",
                        R::KEY
                    ),
                )
            })?;

        if resp_header.correlation_id != corr_id {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "Kafka 响应关联号不匹配（期望 {corr_id}，实际 {}）",
                    resp_header.correlation_id
                ),
            ));
        }

        R::Response::decode(&mut resp_bytes, version).map_err(|err| {
            AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "解码 Kafka 响应体失败（API Key={} v{version}）：{err}",
                    R::KEY
                ),
            )
        })
    }

    async fn negotiate_api_versions(&mut self) -> AppResult<()> {
        let mut req = ApiVersionsRequest::default();
        req.client_software_name = StrBytes::from_static_str("weavow-mate");
        req.client_software_version = StrBytes::from_static_str("0.1.0");

        let resp = match self.send_with_version(req.clone(), 3).await {
            Ok(r) if r.error_code == 0 => r,
            Ok(r) if r.error_code == 35 => {
                // UNSUPPORTED_VERSION：老版本 Broker 退回 ApiVersions v0。
                self.send_with_version(ApiVersionsRequest::default(), 0)
                    .await?
            }
            Ok(r) => {
                return Err(AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!(
                        "Kafka ApiVersions 协商失败：{}",
                        kafka_error_description(r.error_code)
                    ),
                ));
            }
            Err(_) => {
                // 极老 Broker 在 v3 解析异常时直接尝试 v0。
                self.send_with_version(ApiVersionsRequest::default(), 0)
                    .await?
            }
        };

        if resp.error_code != 0 {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "Kafka ApiVersions 握手返回错误：{}",
                    kafka_error_description(resp.error_code)
                ),
            ));
        }

        self.api_versions.clear();
        for item in resp.api_keys {
            self.api_versions
                .insert(item.api_key, (item.min_version, item.max_version));
        }
        Ok(())
    }

    async fn authenticate_sasl(&mut self, cfg: &BrokerDialConfig) -> AppResult<()> {
        let mechanism_str = match cfg.sasl_mechanism {
            KafkaSaslMechanism::None => return Ok(()),
            KafkaSaslMechanism::Plain => "PLAIN",
            KafkaSaslMechanism::ScramSha256 => "SCRAM-SHA-256",
            KafkaSaslMechanism::ScramSha512 => "SCRAM-SHA-512",
        };

        let username = cfg
            .username
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaKafkaAuthFailed,
                    format!("已启用 SASL/{mechanism_str}，但未填写用户名"),
                )
            })?;
        let password = cfg
            .password
            .as_ref()
            .map(|s| s.expose_secret())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaKafkaAuthFailed,
                    format!("已启用 SASL/{mechanism_str}，但缺少密码（请检查钥匙串或临时输入）"),
                )
            })?;

        let mut handshake = SaslHandshakeRequest::default();
        handshake.mechanism = StrBytes::from_static_str(mechanism_str);
        let (_, hs_resp) = self.send(handshake, 1, 1).await?;
        if hs_resp.error_code != 0 {
            let supported: Vec<&str> = hs_resp.mechanisms.iter().map(StrBytes::as_str).collect();
            return Err(AppError::new(
                ErrorCode::WaKafkaAuthFailed,
                format!(
                    "Kafka SASL 握手拒绝机制 {mechanism_str}（{}，服务端支持：{}）",
                    kafka_error_description(hs_resp.error_code),
                    supported.join(", ")
                ),
            ));
        }

        match cfg.sasl_mechanism {
            KafkaSaslMechanism::None => Ok(()),
            KafkaSaslMechanism::Plain => {
                let mut token = Vec::with_capacity(username.len() + password.len() + 2);
                token.push(0);
                token.extend_from_slice(username.as_bytes());
                token.push(0);
                token.extend_from_slice(password.as_bytes());

                let mut auth_req = SaslAuthenticateRequest::default();
                auth_req.auth_bytes = Bytes::from(token);
                let (_, auth_resp) = self.send(auth_req, 0, 2).await?;
                if auth_resp.error_code != 0 {
                    let detail = auth_resp
                        .error_message
                        .as_deref()
                        .map(redact_sensitive_text)
                        .unwrap_or_else(|| kafka_error_description(auth_resp.error_code));
                    return Err(AppError::new(
                        ErrorCode::WaKafkaAuthFailed,
                        format!("Kafka SASL/PLAIN 认证失败：{detail}"),
                    ));
                }
                Ok(())
            }
            KafkaSaslMechanism::ScramSha256 => {
                self.authenticate_scram(username, password, ScramAlg::Sha256)
                    .await
            }
            KafkaSaslMechanism::ScramSha512 => {
                self.authenticate_scram(username, password, ScramAlg::Sha512)
                    .await
            }
        }
    }

    async fn authenticate_scram(
        &mut self,
        username: &str,
        password: &str,
        alg: ScramAlg,
    ) -> AppResult<()> {
        let client_nonce = Uuid::new_v4().simple().to_string();
        let escaped_user = scram_escape_username(username);
        let client_first_bare = format!("n={escaped_user},r={client_nonce}");
        let client_first = format!("n,,{client_first_bare}");

        let mut req1 = SaslAuthenticateRequest::default();
        req1.auth_bytes = Bytes::from(client_first.into_bytes());
        let (_, resp1) = self.send(req1, 0, 2).await?;
        if resp1.error_code != 0 {
            let detail = resp1
                .error_message
                .as_deref()
                .map(redact_sensitive_text)
                .unwrap_or_else(|| kafka_error_description(resp1.error_code));
            return Err(AppError::new(
                ErrorCode::WaKafkaAuthFailed,
                format!("Kafka SCRAM 首步认证被拒：{detail}"),
            ));
        }

        let server_first = std::str::from_utf8(&resp1.auth_bytes).map_err(|_| {
            AppError::new(
                ErrorCode::WaKafkaAuthFailed,
                "Kafka SCRAM 服务端挑战报文非合法 UTF-8",
            )
        })?;

        let (client_final, expected_server_sig) = build_scram_client_final(
            &client_first_bare,
            &client_nonce,
            server_first,
            password,
            alg,
        )?;

        let mut req2 = SaslAuthenticateRequest::default();
        req2.auth_bytes = Bytes::from(client_final.into_bytes());
        let (_, resp2) = self.send(req2, 0, 2).await?;
        if resp2.error_code != 0 {
            let detail = resp2
                .error_message
                .as_deref()
                .map(redact_sensitive_text)
                .unwrap_or_else(|| kafka_error_description(resp2.error_code));
            return Err(AppError::new(
                ErrorCode::WaKafkaAuthFailed,
                format!("Kafka SCRAM 认证失败：{detail}"),
            ));
        }

        let server_final = std::str::from_utf8(&resp2.auth_bytes).unwrap_or("");
        verify_scram_server_final(server_final, &expected_server_sig)?;
        Ok(())
    }
}

/// 将 Kafka 协议 `error_code` 映射为人类可读描述。
pub fn kafka_error_description(code: i16) -> String {
    if code == 0 {
        return "NONE".to_string();
    }
    match ResponseError::try_from_code(code) {
        Some(err) => format!("{err:?} (code={code})"),
        None => format!("KafkaError(code={code})"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScramAlg {
    Sha256,
    Sha512,
}

fn scram_escape_username(username: &str) -> String {
    username.replace('=', "=3D").replace(',', "=2C")
}

pub(crate) fn build_scram_client_final(
    client_first_bare: &str,
    client_nonce: &str,
    server_first: &str,
    password: &str,
    alg: ScramAlg,
) -> AppResult<(String, Vec<u8>)> {
    let mut server_nonce = None;
    let mut salt_b64 = None;
    let mut iterations = None;

    for part in server_first.split(',') {
        if let Some(val) = part.strip_prefix("r=") {
            server_nonce = Some(val);
        } else if let Some(val) = part.strip_prefix("s=") {
            salt_b64 = Some(val);
        } else if let Some(val) = part.strip_prefix("i=") {
            iterations = val.parse::<u32>().ok();
        }
    }

    let full_nonce = server_nonce.ok_or_else(|| {
        AppError::new(
            ErrorCode::WaKafkaAuthFailed,
            "SCRAM 服务端响应缺少 nonce（r=）",
        )
    })?;
    if !full_nonce.starts_with(client_nonce) {
        return Err(AppError::new(
            ErrorCode::WaKafkaAuthFailed,
            "SCRAM 服务端返回的 nonce 前缀与客户端不匹配",
        ));
    }
    let salt = BASE64_STD
        .decode(salt_b64.ok_or_else(|| {
            AppError::new(
                ErrorCode::WaKafkaAuthFailed,
                "SCRAM 服务端响应缺少 salt（s=）",
            )
        })?)
        .map_err(|_| {
            AppError::new(
                ErrorCode::WaKafkaAuthFailed,
                "SCRAM 服务端 salt Base64 解码失败",
            )
        })?;
    let iter_count = iterations
        .filter(|&i| (1..=1_000_000).contains(&i))
        .ok_or_else(|| AppError::new(ErrorCode::WaKafkaAuthFailed, "SCRAM 迭代次数非法"))?;

    let client_final_without_proof = format!("c=biws,r={full_nonce}");
    let auth_message = format!("{client_first_bare},{server_first},{client_final_without_proof}");

    let (proof, server_signature) = match alg {
        ScramAlg::Sha256 => {
            let mut salted = [0u8; 32];
            pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, iter_count, &mut salted);
            let client_key = hmac_sha256(&salted, b"Client Key")?;
            let stored_key: [u8; 32] = Sha256::digest(&client_key).into();
            let client_sig = hmac_sha256(&stored_key, auth_message.as_bytes())?;
            let proof: Vec<u8> = client_key
                .iter()
                .zip(client_sig.iter())
                .map(|(a, b)| a ^ b)
                .collect();
            let server_key = hmac_sha256(&salted, b"Server Key")?;
            let server_sig = hmac_sha256(&server_key, auth_message.as_bytes())?;
            (proof, server_sig)
        }
        ScramAlg::Sha512 => {
            let mut salted = [0u8; 64];
            pbkdf2_hmac::<Sha512>(password.as_bytes(), &salt, iter_count, &mut salted);
            let client_key = hmac_sha512(&salted, b"Client Key")?;
            let stored_key: [u8; 64] = Sha512::digest(&client_key).into();
            let client_sig = hmac_sha512(&stored_key, auth_message.as_bytes())?;
            let proof: Vec<u8> = client_key
                .iter()
                .zip(client_sig.iter())
                .map(|(a, b)| a ^ b)
                .collect();
            let server_key = hmac_sha512(&salted, b"Server Key")?;
            let server_sig = hmac_sha512(&server_key, auth_message.as_bytes())?;
            (proof, server_sig)
        }
    };

    let client_final = format!(
        "{client_final_without_proof},p={}",
        BASE64_STD.encode(proof)
    );
    Ok((client_final, server_signature))
}

fn verify_scram_server_final(server_final: &str, expected_sig: &[u8]) -> AppResult<()> {
    if let Some(err_val) = server_final.split(',').find_map(|p| p.strip_prefix("e=")) {
        return Err(AppError::new(
            ErrorCode::WaKafkaAuthFailed,
            format!("Kafka SCRAM 服务端返回认证错误：{err_val}"),
        ));
    }
    let Some(v_b64) = server_final.split(',').find_map(|p| p.strip_prefix("v=")) else {
        return Err(AppError::new(
            ErrorCode::WaKafkaAuthFailed,
            "Kafka SCRAM 服务端最终响应缺少签名字段（v=）",
        ));
    };
    let actual_sig = BASE64_STD.decode(v_b64).map_err(|_| {
        AppError::new(
            ErrorCode::WaKafkaAuthFailed,
            "Kafka SCRAM 服务端签名解码失败",
        )
    })?;
    if actual_sig.len() != expected_sig.len()
        || actual_sig
            .iter()
            .zip(expected_sig.iter())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            != 0
    {
        return Err(AppError::new(
            ErrorCode::WaKafkaAuthFailed,
            "Kafka SCRAM 服务端签名校验不通过",
        ));
    }
    Ok(())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> AppResult<Vec<u8>> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key)
        .map_err(|err| AppError::internal(format!("初始化 HMAC-SHA256 失败：{err}")))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

fn hmac_sha512(key: &[u8], data: &[u8]) -> AppResult<Vec<u8>> {
    let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(key)
        .map_err(|err| AppError::internal(format!("初始化 HMAC-SHA512 失败：{err}")))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

/// 依据 `TlsMode` 与自定义 CA 路径构造 `rustls::ClientConfig`。
#[allow(deprecated)]
fn build_rustls_client_config(
    mode: TlsMode,
    ca_cert_path: Option<&str>,
) -> AppResult<ClientConfig> {
    ensure_rustls_provider();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaNetTlsHandshakeFailed,
                format!("初始化 Kafka TLS 协议版本失败：{err}"),
            )
        })?;

    if mode == TlsMode::InsecureSkipVerify {
        warn!(
            module = "kafka",
            "当前 Kafka 连接启用了 INSECURE_SKIP_VERIFY，跳过服务端证书校验（仅建议用于测试环境）"
        );
        return Ok(builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoCertificateVerification))
            .with_no_client_auth());
    }

    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(raw) = ca_cert_path.map(str::trim).filter(|s| !s.is_empty()) {
        let expanded = expand_tilde_path(raw);
        let certs = load_pem_certs(Path::new(&expanded))?;
        for cert in certs {
            root_store.add(cert).map_err(|err| {
                AppError::new(
                    ErrorCode::WaNetTlsHandshakeFailed,
                    format!("载入 Kafka 自定义 CA 证书失败：{err}"),
                )
            })?;
        }
    }

    Ok(builder
        .with_root_certificates(root_store)
        .with_no_client_auth())
}

fn expand_tilde_path(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/{rest}");
        }
    }
    raw.to_string()
}

fn load_pem_certs(path: &Path) -> AppResult<Vec<CertificateDer<'static>>> {
    let file = File::open(path).map_err(|err| {
        AppError::new(
            ErrorCode::WaFsIoError,
            format!("无法读取 CA 证书文件 {}：{err}", path.display()),
        )
    })?;
    let mut reader = BufReader::new(file);
    let mut certs = Vec::new();
    for item in rustls_pemfile::certs(&mut reader) {
        let cert = item.map_err(|err| {
            AppError::new(
                ErrorCode::WaNetTlsHandshakeFailed,
                format!("解析 CA PEM 证书失败：{err}"),
            )
        })?;
        certs.push(cert);
    }
    if certs.is_empty() {
        return Err(AppError::new(
            ErrorCode::WaNetTlsHandshakeFailed,
            format!("CA 证书文件 {} 中未找到有效的 PEM 证书块", path.display()),
        ));
    }
    Ok(certs)
}

#[derive(Debug)]
struct NoCertificateVerification;

impl ServerCertVerifier for NoCertificateVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ECDSA_NISTP521_SHA512,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ED25519,
        ]
    }
}

/// 供 `wa-kafka` 单元测试验证的辅助函数：确保使用标准常量。
#[allow(dead_code)]
pub(crate) const fn api_key_id(key: ApiKey) -> i16 {
    key as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scram_sha256_rfc7677_vector() -> AppResult<()> {
        // RFC 7677 Section 3 测试向量
        let client_first_bare = "n=user,r=rOprNGfwEbeRWgbNEkqO";
        let server_first = "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
        let (client_final, server_sig) = build_scram_client_final(
            client_first_bare,
            "rOprNGfwEbeRWgbNEkqO",
            server_first,
            "pencil",
            ScramAlg::Sha256,
        )?;
        assert_eq!(
            client_final,
            "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
        );
        let server_final = format!("v={}", BASE64_STD.encode(&server_sig));
        assert_eq!(
            server_final,
            "v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4="
        );
        verify_scram_server_final(&server_final, &server_sig)?;
        Ok(())
    }
}
