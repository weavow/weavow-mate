//! 哈希摘要（MD5 / SHA-1 / SHA-256 / SHA-384 / SHA-512）、HMAC 与批量 UUID / ULID 生成器。
//!
//! 全部纯 Rust 本地实现，含 RFC 1321 / FIPS 180-4 / RFC 4231 标准测试向量校验。

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384, Sha512};
use ulid::Ulid;
use uuid::Uuid;
use wa_core::{AppError, AppResult};

use crate::codec::bytes_to_hex;

/// 摘要与 ID 生成模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HashOrIdMode {
    /// 哈希摘要计算。
    Hash,
    /// 带密钥 HMAC 计算。
    Hmac,
    /// 随机 UUID v4。
    UuidV4,
    /// 时间有序 UUID v7。
    UuidV7,
    /// 时间有序 ULID。
    Ulid,
}

/// 哈希与 HMAC 算法类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HashAlgorithm {
    /// MD5（仅限非安全校验与历史兼容）。
    Md5,
    /// SHA-1（仅限非安全校验与 Git/历史兼容）。
    Sha1,
    /// SHA-256。
    #[default]
    Sha256,
    /// SHA-384。
    Sha384,
    /// SHA-512。
    Sha512,
}

/// 摘要与 ID 生成统一返回结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HashOrIdResult {
    /// 批量生成的 ID 列表，或单条摘要小写 Hex。
    pub items: Vec<String>,
    /// 摘要大写 Hex（Hash/HMAC 模式提供）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hex_upper: Option<String>,
    /// 摘要标准 Base64（Hash/HMAC 模式提供）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base64: Option<String>,
}

/// 执行摘要哈希、HMAC 或批量 ID 生成。
pub fn generate_hash_or_id(
    mode: HashOrIdMode,
    algorithm: Option<HashAlgorithm>,
    input: Option<&str>,
    key: Option<&str>,
    count: Option<usize>,
) -> AppResult<HashOrIdResult> {
    match mode {
        HashOrIdMode::Hash => {
            let alg = algorithm.unwrap_or_default();
            let bytes = hash_bytes(alg, input.unwrap_or_default().as_bytes());
            let hex = bytes_to_hex(&bytes);
            Ok(HashOrIdResult {
                hex_upper: Some(hex.to_ascii_uppercase()),
                base64: Some(STANDARD.encode(&bytes)),
                items: vec![hex],
            })
        }
        HashOrIdMode::Hmac => {
            let secret = key.unwrap_or_default();
            if secret.is_empty() {
                return Err(AppError::validation("HMAC 模式必须提供非空密钥（Key）"));
            }
            let alg = algorithm.unwrap_or(HashAlgorithm::Sha256);
            let bytes = hmac_bytes(alg, secret.as_bytes(), input.unwrap_or_default().as_bytes());
            let hex = bytes_to_hex(&bytes);
            Ok(HashOrIdResult {
                hex_upper: Some(hex.to_ascii_uppercase()),
                base64: Some(STANDARD.encode(&bytes)),
                items: vec![hex],
            })
        }
        HashOrIdMode::UuidV4 => {
            let n = count.unwrap_or(1).clamp(1, 100);
            let items = (0..n).map(|_| Uuid::new_v4().to_string()).collect();
            Ok(HashOrIdResult {
                items,
                hex_upper: None,
                base64: None,
            })
        }
        HashOrIdMode::UuidV7 => {
            let n = count.unwrap_or(1).clamp(1, 100);
            let items = (0..n).map(|_| Uuid::now_v7().to_string()).collect();
            Ok(HashOrIdResult {
                items,
                hex_upper: None,
                base64: None,
            })
        }
        HashOrIdMode::Ulid => {
            let n = count.unwrap_or(1).clamp(1, 100);
            let items = (0..n).map(|_| Ulid::new().to_string()).collect();
            Ok(HashOrIdResult {
                items,
                hex_upper: None,
                base64: None,
            })
        }
    }
}

/// 恒定时间字节切片比对，用于 HMAC / JWT 签名验证防止时序侧信道泄漏。
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// 计算指定算法的原始摘要字节。
pub fn hash_bytes(alg: HashAlgorithm, data: &[u8]) -> Vec<u8> {
    match alg {
        HashAlgorithm::Md5 => md5_digest(data).to_vec(),
        HashAlgorithm::Sha1 => sha1_digest(data).to_vec(),
        HashAlgorithm::Sha256 => Sha256::digest(data).to_vec(),
        HashAlgorithm::Sha384 => Sha384::digest(data).to_vec(),
        HashAlgorithm::Sha512 => Sha512::digest(data).to_vec(),
    }
}

/// 按 RFC 2104 计算指定算法的 HMAC 原始字节。
pub fn hmac_bytes(alg: HashAlgorithm, key: &[u8], message: &[u8]) -> Vec<u8> {
    let block_size = match alg {
        HashAlgorithm::Md5 | HashAlgorithm::Sha1 | HashAlgorithm::Sha256 => 64,
        HashAlgorithm::Sha384 | HashAlgorithm::Sha512 => 128,
    };

    let mut key_block = vec![0u8; block_size];
    if key.len() > block_size {
        let hashed = hash_bytes(alg, key);
        key_block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Vec::with_capacity(block_size + message.len());
    for &b in &key_block {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(message);
    let inner_hash = hash_bytes(alg, &inner);

    let mut outer = Vec::with_capacity(block_size + inner_hash.len());
    for &b in &key_block {
        outer.push(b ^ 0x5c);
    }
    outer.extend_from_slice(&inner_hash);
    hash_bytes(alg, &outer)
}

/// 纯 Rust RFC 1321 MD5 摘要实现。
fn md5_digest(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            let off = i * 4;
            *w = u32::from_le_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// 纯 Rust FIPS 180-4 SHA-1 摘要实现。
fn sha1_digest(input: &[u8]) -> [u8; 20] {
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h = [
        0x67452301u32,
        0xefcdab89u32,
        0x98badcfeu32,
        0x10325476u32,
        0xc3d2e1f0u32,
    ];

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let off = i * 4;
            *slot =
                u32::from_be_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdcu32),
                _ => (b ^ c ^ d, 0xca62c1d6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (idx, word) in h.iter().enumerate() {
        out[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rfc_hash_and_hmac_vectors() -> Result<(), Box<dyn std::error::Error>> {
        // RFC 1321 MD5("abc")
        let md5 = generate_hash_or_id(
            HashOrIdMode::Hash,
            Some(HashAlgorithm::Md5),
            Some("abc"),
            None,
            None,
        )?;
        assert_eq!(md5.items[0], "900150983cd24fb0d6963f7d28e17f72");

        // FIPS 180-4 SHA1("abc")
        let sha1 = generate_hash_or_id(
            HashOrIdMode::Hash,
            Some(HashAlgorithm::Sha1),
            Some("abc"),
            None,
            None,
        )?;
        assert_eq!(sha1.items[0], "a9993e364706816aba3e25717850c26c9cd0d89d");

        // SHA256("abc")
        let sha256 = generate_hash_or_id(
            HashOrIdMode::Hash,
            Some(HashAlgorithm::Sha256),
            Some("abc"),
            None,
            None,
        )?;
        assert_eq!(
            sha256.items[0],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        // RFC 4231 Test Case 2: HMAC-SHA256(key="Jefe", data="what do ya want for nothing?")
        let hmac = generate_hash_or_id(
            HashOrIdMode::Hmac,
            Some(HashAlgorithm::Sha256),
            Some("what do ya want for nothing?"),
            Some("Jefe"),
            None,
        )?;
        assert_eq!(
            hmac.items[0],
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );

        // Batch UUID v4 / v7 / ULID
        let ids = generate_hash_or_id(HashOrIdMode::UuidV7, None, None, None, Some(5))?;
        assert_eq!(ids.items.len(), 5);
        let ulids = generate_hash_or_id(HashOrIdMode::Ulid, None, None, None, Some(3))?;
        assert_eq!(ulids.items.len(), 3);
        Ok(())
    }
}
