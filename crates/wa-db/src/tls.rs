//! 基于纯 Rust `rustls`（`ring` 后端）的数据库 TLS 客户端配置构建器。
//!
//! 支持默认 WebPKI 根证书、自定义 PEM CA 证书文件以及显式测试用跳过证书校验模式。

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Once};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as RustlsError, RootCertStore, SignatureScheme,
};
use tracing::warn;
use wa_core::{AppError, AppResult, ErrorCode, TlsMode};

static CRYPTO_PROVIDER_INIT: Once = Once::new();

/// 确保进程内安装了 `ring` 密码学后端（幂等）。
#[allow(deprecated)]
pub fn ensure_rustls_provider() {
    CRYPTO_PROVIDER_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// 依据 `TlsMode` 与可选自定义 CA 路径构造 `rustls::ClientConfig`。
#[allow(deprecated)]
pub fn build_rustls_client_config(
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
                format!("初始化 TLS 协议版本失败：{err}"),
            )
        })?;

    if mode == TlsMode::InsecureSkipVerify {
        warn!(
            module = "database",
            "当前连接启用了 INSECURE_SKIP_VERIFY，跳过服务端 TLS 证书校验（仅建议用于测试环境）"
        );
        let cfg = builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoCertificateVerification))
            .with_no_client_auth();
        return Ok(cfg);
    }

    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(ca_path_raw) = ca_cert_path.map(str::trim).filter(|s| !s.is_empty()) {
        let expanded = expand_tilde_path(ca_path_raw);
        let certs = load_pem_certs(Path::new(&expanded))?;
        for cert in certs {
            root_store.add(cert).map_err(|err| {
                AppError::new(
                    ErrorCode::WaNetTlsHandshakeFailed,
                    format!("载入自定义 CA 证书失败：{err}"),
                )
            })?;
        }
    }

    let cfg = builder
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Ok(cfg)
}

/// 展开路径前导 `~/` 为当前用户家目录。
pub fn expand_tilde_path(raw: &str) -> String {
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
            format!("无法读取 CA 证书文件 {}: {err}", path.display()),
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

/// 显式跳过服务端证书校验的验证器（仅在 `TlsMode::InsecureSkipVerify` 下启用）。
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
