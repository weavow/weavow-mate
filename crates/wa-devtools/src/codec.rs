//! 常用开发编解码转换工具（Base64 / Base64URL / URL / Unicode / Hex）。

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use serde::{Deserialize, Serialize};
use wa_core::{AppError, AppResult, ErrorCode};

/// 编解码算法类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CodecKind {
    /// 标准 Base64。
    Base64,
    /// URL 安全无填充 Base64（常用于 JWT）。
    Base64Url,
    /// URL 百分号编码。
    Url,
    /// Unicode `\uXXXX` 转义。
    Unicode,
    /// 十六进制字节编码。
    Hex,
}

/// 编码或解码方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CodecMode {
    /// 编码。
    Encode,
    /// 解码。
    Decode,
}

/// 编解码返回结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecResult {
    /// 转换后文本。
    pub output: String,
    /// 输入字节长度。
    pub input_bytes: usize,
    /// 输出字节长度。
    pub output_bytes: usize,
}

/// 执行本地编解码转换。
pub fn transform_codec(kind: CodecKind, mode: CodecMode, input: &str) -> AppResult<CodecResult> {
    let output = match (kind, mode) {
        (CodecKind::Base64, CodecMode::Encode) => STANDARD.encode(input.as_bytes()),
        (CodecKind::Base64, CodecMode::Decode) => {
            let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = STANDARD
                .decode(cleaned.as_bytes())
                .map_err(|err| decode_err(&format!("Base64 解码失败：{err}")))?;
            String::from_utf8(bytes)
                .map_err(|err| decode_err(&format!("Base64 解码结果不是有效 UTF-8：{err}")))?
        }
        (CodecKind::Base64Url, CodecMode::Encode) => URL_SAFE_NO_PAD.encode(input.as_bytes()),
        (CodecKind::Base64Url, CodecMode::Decode) => {
            let cleaned: String = input
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '=')
                .collect();
            let bytes = URL_SAFE_NO_PAD
                .decode(cleaned.as_bytes())
                .map_err(|err| decode_err(&format!("Base64URL 解码失败：{err}")))?;
            String::from_utf8(bytes)
                .map_err(|err| decode_err(&format!("Base64URL 解码结果不是有效 UTF-8：{err}")))?
        }
        (CodecKind::Url, CodecMode::Encode) => url_percent_encode(input),
        (CodecKind::Url, CodecMode::Decode) => url_percent_decode(input)?,
        (CodecKind::Unicode, CodecMode::Encode) => unicode_escape_encode(input),
        (CodecKind::Unicode, CodecMode::Decode) => unicode_escape_decode(input)?,
        (CodecKind::Hex, CodecMode::Encode) => bytes_to_hex(input.as_bytes()),
        (CodecKind::Hex, CodecMode::Decode) => {
            let bytes = hex_to_bytes(input)?;
            String::from_utf8(bytes)
                .map_err(|err| decode_err(&format!("Hex 解码结果不是有效 UTF-8：{err}")))?
        }
    };

    Ok(CodecResult {
        input_bytes: input.len(),
        output_bytes: output.len(),
        output,
    })
}

/// 将字节数组编码为小写十六进制字符串。
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX_CHARS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX_CHARS[(b >> 4) as usize] as char);
        out.push(HEX_CHARS[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_to_bytes(raw: &str) -> AppResult<Vec<u8>> {
    let cleaned: Vec<u8> = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b':' && *b != b'-')
        .collect();
    if cleaned.len() % 2 != 0 {
        return Err(decode_err("十六进制字符串长度必须为偶数"));
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for pair in cleaned.chunks_exact(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> AppResult<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(decode_err("包含非法十六进制字符")),
    }
}

fn url_percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn url_percent_decode(input: &str) -> AppResult<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(decode_err("URL 百分号编码不完整"));
            }
            let hi = hex_nibble(bytes[i + 1])?;
            let lo = hex_nibble(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|err| decode_err(&format!("URL 解码结果不是有效 UTF-8：{err}")))
}

fn unicode_escape_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else {
            let mut buf = [0u16; 2];
            for unit in ch.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

fn unicode_escape_decode(input: &str) -> AppResult<String> {
    let wrapped = format!("\"{}\"", input.replace('"', "\\\""));
    serde_json::from_str::<String>(&wrapped)
        .map_err(|err| decode_err(&format!("Unicode 转义序列解码失败：{err}")))
}

fn decode_err(msg: &str) -> AppError {
    AppError::new(ErrorCode::WaDevtoolsDecodeFailed, msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_codec_roundtrips() -> Result<(), Box<dyn std::error::Error>> {
        let sample = "你好 Weavow?a=1&b=2 🚀";
        for kind in [
            CodecKind::Base64,
            CodecKind::Base64Url,
            CodecKind::Url,
            CodecKind::Unicode,
            CodecKind::Hex,
        ] {
            let enc = transform_codec(kind, CodecMode::Encode, sample)?;
            let dec = transform_codec(kind, CodecMode::Decode, &enc.output)?;
            assert_eq!(dec.output, sample);
        }
        Ok(())
    }
}
