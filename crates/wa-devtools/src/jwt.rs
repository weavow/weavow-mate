//! 本地 JWT 结构解析与 HS256 / HS384 / HS512 恒定时间验签工具。

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wa_core::{AppError, AppResult, ErrorCode};

use crate::hash_id::{constant_time_eq, hmac_bytes, HashAlgorithm};

/// JWT 有效期校验状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JwtTimeStatus {
    /// 当前处于有效时间窗内。
    Valid,
    /// 已过期（`now > exp`）。
    Expired,
    /// 尚未生效（`now < nbf`）。
    NotYetValid,
    /// Payload 未声明 `exp` / `nbf`。
    NoExpiry,
}

/// JWT 签名校验状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JwtSignatureStatus {
    /// 未提供验签密钥，仅做解码查看。
    NotChecked,
    /// HMAC 签名校验通过。
    Verified,
    /// HMAC 签名不匹配。
    Invalid,
    /// 非对称算法（如 RS256/ES256）或未支持算法，本地密钥验签跳过。
    UnsupportedAlgorithm,
}

/// JWT 本地解析与验签结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JwtInspectResult {
    /// Header 美化 JSON 字符串。
    pub header_json: String,
    /// Payload 美化 JSON 字符串。
    pub payload_json: String,
    /// 签名段原文（Base64URL）。
    pub signature: String,
    /// 头部声明算法（如 `HS256`、`RS256`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<String>,
    /// 签发时间 ISO 文本。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued_at: Option<String>,
    /// 生效时间 ISO 文本。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_before: Option<String>,
    /// 过期时间 ISO 文本。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// 时间有效性状态。
    pub time_status: JwtTimeStatus,
    /// 签名验证状态。
    pub signature_status: JwtSignatureStatus,
    /// 人类可读的状态说明。
    pub status_message: String,
}

/// 本地解析三段式 JWT，并在提供 `verify_secret` 时验证 `HS256`/`HS384`/`HS512` 签名。
pub fn inspect_jwt(raw_token: &str, verify_secret: Option<&str>) -> AppResult<JwtInspectResult> {
    let trimmed = raw_token.trim();
    let cleaned = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim();

    let parts: Vec<&str> = cleaned.split('.').collect();
    if parts.len() != 3 {
        return Err(AppError::new(
            ErrorCode::WaDevtoolsDecodeFailed,
            "JWT 必须为三段式结构（header.payload.signature）",
        ));
    }

    let header_val = decode_jwt_json_part(parts[0], "Header")?;
    let payload_val = decode_jwt_json_part(parts[1], "Payload")?;

    let algorithm = header_val
        .get("alg")
        .and_then(Value::as_str)
        .map(String::from);

    let now = Utc::now().timestamp();
    let iat = payload_val.get("iat").and_then(Value::as_i64);
    let nbf = payload_val.get("nbf").and_then(Value::as_i64);
    let exp = payload_val.get("exp").and_then(Value::as_i64);

    let (time_status, time_msg) = if let Some(n) = nbf {
        if now < n {
            (JwtTimeStatus::NotYetValid, "令牌尚未到达 nbf 生效时间")
        } else if let Some(e) = exp {
            if now > e {
                (JwtTimeStatus::Expired, "令牌已超过 exp 过期时间")
            } else {
                (JwtTimeStatus::Valid, "令牌处于有效时间窗口内")
            }
        } else {
            (JwtTimeStatus::Valid, "令牌已生效（未设置 exp）")
        }
    } else if let Some(e) = exp {
        if now > e {
            (JwtTimeStatus::Expired, "令牌已超过 exp 过期时间")
        } else {
            (JwtTimeStatus::Valid, "令牌处于有效时间窗口内")
        }
    } else {
        (JwtTimeStatus::NoExpiry, "令牌未声明过期时间（exp）")
    };

    let (signature_status, sig_msg) = match verify_secret.filter(|s| !s.is_empty()) {
        None => (JwtSignatureStatus::NotChecked, "未输入密钥（仅解析）"),
        Some(secret) => verify_hmac_signature(
            algorithm.as_deref(),
            parts[0],
            parts[1],
            parts[2],
            secret.as_bytes(),
        ),
    };

    let header_json = serde_json::to_string_pretty(&header_val)
        .map_err(|err| AppError::internal(format!("序列化 Header 失败：{err}")))?;
    let payload_json = serde_json::to_string_pretty(&payload_val)
        .map_err(|err| AppError::internal(format!("序列化 Payload 失败：{err}")))?;

    Ok(JwtInspectResult {
        header_json,
        payload_json,
        signature: parts[2].to_string(),
        algorithm,
        issued_at: iat.and_then(format_unix_iso),
        not_before: nbf.and_then(format_unix_iso),
        expires_at: exp.and_then(format_unix_iso),
        time_status,
        signature_status,
        status_message: format!("{time_msg}；{sig_msg}"),
    })
}

fn decode_jwt_json_part(segment: &str, label: &str) -> AppResult<Value> {
    let cleaned = segment.trim_end_matches('=');
    let bytes = URL_SAFE_NO_PAD.decode(cleaned.as_bytes()).map_err(|err| {
        AppError::new(
            ErrorCode::WaDevtoolsDecodeFailed,
            format!("JWT {label} Base64URL 解码失败：{err}"),
        )
    })?;
    serde_json::from_slice(&bytes).map_err(|err| {
        AppError::new(
            ErrorCode::WaDevtoolsDecodeFailed,
            format!("JWT {label} 不是合法 JSON：{err}"),
        )
    })
}

fn verify_hmac_signature(
    alg: Option<&str>,
    header_b64: &str,
    payload_b64: &str,
    sig_b64: &str,
    secret: &[u8],
) -> (JwtSignatureStatus, &'static str) {
    let hash_alg = match alg {
        Some("HS256") => HashAlgorithm::Sha256,
        Some("HS384") => HashAlgorithm::Sha384,
        Some("HS512") => HashAlgorithm::Sha512,
        _ => {
            return (
                JwtSignatureStatus::UnsupportedAlgorithm,
                "本地密钥验签仅支持 HS256 / HS384 / HS512",
            );
        }
    };

    let Ok(provided_sig) = URL_SAFE_NO_PAD.decode(sig_b64.trim_end_matches('=').as_bytes()) else {
        return (JwtSignatureStatus::Invalid, "签名段 Base64URL 编码非法");
    };

    let signing_input = format!("{header_b64}.{payload_b64}");
    let expected = hmac_bytes(hash_alg, secret, signing_input.as_bytes());
    if constant_time_eq(&expected, &provided_sig) {
        (JwtSignatureStatus::Verified, "HMAC 签名校验通过")
    } else {
        (JwtSignatureStatus::Invalid, "HMAC 签名不匹配")
    }
}

fn format_unix_iso(ts: i64) -> Option<String> {
    DateTime::from_timestamp(ts, 0).map(|dt| dt.to_rfc3339())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jwt_decode_and_hs256_verify() -> Result<(), Box<dyn std::error::Error>> {
        // 标准 RFC 7519 HS256 示例令牌（secret = "your-256-bit-secret"）
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let payload =
            URL_SAFE_NO_PAD.encode(br#"{"sub":"1234567890","name":"Weavow","exp":4102444800}"#);
        let signing_input = format!("{header}.{payload}");
        let sig = URL_SAFE_NO_PAD.encode(hmac_bytes(
            HashAlgorithm::Sha256,
            b"my-local-secret",
            signing_input.as_bytes(),
        ));
        let token = format!("Bearer {signing_input}.{sig}");

        let ok = inspect_jwt(&token, Some("my-local-secret"))?;
        assert_eq!(ok.signature_status, JwtSignatureStatus::Verified);
        assert_eq!(ok.time_status, JwtTimeStatus::Valid);

        let bad = inspect_jwt(&token, Some("wrong-secret"))?;
        assert_eq!(bad.signature_status, JwtSignatureStatus::Invalid);
        Ok(())
    }
}
