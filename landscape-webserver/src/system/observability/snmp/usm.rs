//! SNMPv3 USM：口令到密钥、报文认证、加密。
//!
//! 只实现 USM 本身需要的三件事：
//! 1. `password_to_key`（RFC 3414 A.2：先摊成 1 MiB 再摘要，再与 engineID 本地化）。
//! 2. HMAC 认证（RFC 3414 §6 / RFC 7860），摘要按协议截断。
//! 3. 加密：AES-128-CFB（RFC 3826）与 CBC-DES（RFC 3414 §8）。
//!
//! 正确性不靠自证：单测只保证「同参数可复现、长度正确、加解密可逆」，
//! 真正的互通由 net-snmp 的 `snmpget -v3 -l authPriv` 在 220 上对打验证。

use aes::Aes128;
use cbc::Encryptor as CbcEncryptor;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit as CbcKeyIvInit};
use cfb_mode::Decryptor as CfbDecryptor;
use cfb_mode::Encryptor as CfbEncryptor;
use cfb_mode::cipher::AsyncStreamCipher;
use hmac::{Hmac, KeyInit, Mac};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

use landscape_common::observability::{SnmpAuthProtocol, SnmpPrivProtocol};

/// RFC 3414 A.2.1：口令先扩展到 1 MiB（1 048 576 字节）再摘要。
const EXPANDED_LEN: usize = 1_048_576;

fn digest(protocol: SnmpAuthProtocol, data: &[u8]) -> Option<Vec<u8>> {
    let out = match protocol {
        SnmpAuthProtocol::None => return None,
        SnmpAuthProtocol::Md5 => Md5::digest(data).to_vec(),
        SnmpAuthProtocol::Sha1 => Sha1::digest(data).to_vec(),
        SnmpAuthProtocol::Sha224 => Sha224::digest(data).to_vec(),
        SnmpAuthProtocol::Sha256 => Sha256::digest(data).to_vec(),
        SnmpAuthProtocol::Sha384 => Sha384::digest(data).to_vec(),
        SnmpAuthProtocol::Sha512 => Sha512::digest(data).to_vec(),
    };
    Some(out)
}

/// Ku：把口令循环铺满 1 MiB 后取摘要。
pub fn password_to_key(protocol: SnmpAuthProtocol, password: &str) -> Option<Vec<u8>> {
    if protocol == SnmpAuthProtocol::None || password.is_empty() {
        return None;
    }
    let pass = password.as_bytes();
    let mut expanded = Vec::with_capacity(EXPANDED_LEN + pass.len());
    while expanded.len() < EXPANDED_LEN {
        expanded.extend_from_slice(pass);
    }
    expanded.truncate(EXPANDED_LEN);
    digest(protocol, &expanded)
}

/// Kul = H(Ku || engineID || Ku)，USM 的本地化密钥。
pub fn localize_key(
    protocol: SnmpAuthProtocol,
    password: &str,
    engine_id: &[u8],
) -> Option<Vec<u8>> {
    let ku = password_to_key(protocol, password)?;
    let mut buffer = Vec::with_capacity(ku.len() * 2 + engine_id.len());
    buffer.extend_from_slice(&ku);
    buffer.extend_from_slice(engine_id);
    buffer.extend_from_slice(&ku);
    digest(protocol, &buffer)
}

/// 报文认证码；长度按协议截断（MD5/SHA1 12 字节，SHA224 16，SHA256 24，
/// SHA384 32，SHA512 48）。
pub fn auth_mac(
    protocol: SnmpAuthProtocol,
    localized_key: &[u8],
    message: &[u8],
) -> Option<Vec<u8>> {
    let full = match protocol {
        SnmpAuthProtocol::None => return None,
        SnmpAuthProtocol::Md5 => hmac_md5(localized_key, message),
        SnmpAuthProtocol::Sha1 => hmac_sha1(localized_key, message),
        SnmpAuthProtocol::Sha224 => hmac_sha224(localized_key, message),
        SnmpAuthProtocol::Sha256 => hmac_sha256(localized_key, message),
        SnmpAuthProtocol::Sha384 => hmac_sha384(localized_key, message),
        SnmpAuthProtocol::Sha512 => hmac_sha512(localized_key, message),
    };
    let mac_len = protocol.mac_len();
    let mut mac = full;
    mac.truncate(mac_len.min(mac.len()));
    Some(mac)
}

fn hmac_md5(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Md5> as KeyInit>::new_from_slice(key).expect("hmac key");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn hmac_sha1(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(key).expect("hmac key");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// SHA-2 家族的 HMAC：digest 0.11 的 trait 约束在泛型函数里不容易写稳，
/// 这里用宏给每个摘要各生成一个具体函数，签名简单、不依赖 `digest` 的内部模块路径。
macro_rules! hmac_sha2_fn {
    ($name:ident, $ty:ty) => {
        fn $name(key: &[u8], data: &[u8]) -> Vec<u8> {
            let mut mac = <Hmac<$ty> as KeyInit>::new_from_slice(key).expect("hmac key");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
    };
}
hmac_sha2_fn!(hmac_sha224, Sha224);
hmac_sha2_fn!(hmac_sha256, Sha256);
hmac_sha2_fn!(hmac_sha384, Sha384);
hmac_sha2_fn!(hmac_sha512, Sha512);

/// 加密参数：引擎启动次数、引擎时间（秒）、本地盐。
#[derive(Debug, Clone, Copy)]
pub struct PrivContext {
    pub engine_boots: u32,
    pub engine_time: u32,
    pub salt: u64,
}

/// 按协议加密 scopedPDU，返回 `(privParameters, ciphertext)`。
pub fn encrypt(
    protocol: SnmpPrivProtocol,
    localized_key: &[u8],
    ctx: PrivContext,
    plain: &[u8],
) -> Option<(Vec<u8>, Vec<u8>)> {
    match protocol {
        SnmpPrivProtocol::None => None,
        SnmpPrivProtocol::Aes128 => encrypt_aes128(localized_key, ctx, plain),
        SnmpPrivProtocol::Des => encrypt_des(localized_key, ctx, plain),
    }
}

/// RFC 3826：key = 本地化密钥前 16 字节；IV = boots(4) || time(4) || salt(8)；
/// privParameters 就是那 8 字节盐。
fn encrypt_aes128(
    localized_key: &[u8],
    ctx: PrivContext,
    plain: &[u8],
) -> Option<(Vec<u8>, Vec<u8>)> {
    if localized_key.len() < 16 {
        return None;
    }
    let key = &localized_key[..16];
    let mut iv = [0u8; 16];
    iv[..4].copy_from_slice(&ctx.engine_boots.to_be_bytes());
    iv[4..8].copy_from_slice(&ctx.engine_time.to_be_bytes());
    iv[8..].copy_from_slice(&ctx.salt.to_be_bytes());
    let mut buffer = plain.to_vec();
    let cipher = CfbEncryptor::<Aes128>::new(key.into(), (&iv).into());
    cipher.encrypt(&mut buffer);
    Some((ctx.salt.to_be_bytes().to_vec(), buffer))
}

/// RFC 3414 §8.1.1.1：DES 密钥取本地化密钥前 8 字节；pre-IV 取第 8..16 字节；
/// 盐 = snmpEngineBoots(4) || 本地自增 32 位整数(4)，IV = 盐 XOR pre-IV，
/// privParameters 就是这 8 字节盐。CBC 模式按 8 字节补零对齐。
fn des_key_and_iv(localized_key: &[u8], salt: &[u8]) -> Option<([u8; 8], [u8; 8])> {
    if localized_key.len() < 16 || salt.len() != 8 {
        return None;
    }
    let mut key = [0u8; 8];
    key.copy_from_slice(&localized_key[..8]);
    let mut iv = [0u8; 8];
    for index in 0..8 {
        iv[index] = salt[index] ^ localized_key[8 + index];
    }
    Some((key, iv))
}

fn encrypt_des(localized_key: &[u8], ctx: PrivContext, plain: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut salt = [0u8; 8];
    salt[..4].copy_from_slice(&ctx.engine_boots.to_be_bytes());
    salt[4..].copy_from_slice(&(ctx.salt as u32).to_be_bytes());
    let (key, iv) = des_key_and_iv(localized_key, &salt)?;
    let mut buffer = plain.to_vec();
    let padding = (8 - (buffer.len() % 8)) % 8;
    buffer.resize(buffer.len() + padding, 0);
    let len = buffer.len();
    let cipher = CbcEncryptor::<des::Des>::new((&key).into(), (&iv).into());
    cipher.encrypt_padded_mut::<NoPadding>(&mut buffer, len).ok()?;
    Some((salt.to_vec(), buffer))
}

/// 按协议解密收到的 scopedPDU。`priv_params` 是报文体里的 8 字节加密参数。
pub fn decrypt(
    protocol: SnmpPrivProtocol,
    localized_key: &[u8],
    ctx: PrivContext,
    priv_params: &[u8],
    cipher: &[u8],
) -> Option<Vec<u8>> {
    match protocol {
        SnmpPrivProtocol::None => None,
        SnmpPrivProtocol::Aes128 => {
            if localized_key.len() < 16 || priv_params.len() != 8 {
                return None;
            }
            let key = &localized_key[..16];
            let mut iv = [0u8; 16];
            iv[..4].copy_from_slice(&ctx.engine_boots.to_be_bytes());
            iv[4..8].copy_from_slice(&ctx.engine_time.to_be_bytes());
            iv[8..].copy_from_slice(&priv_params[..8]);
            let mut buffer = cipher.to_vec();
            let cipher_impl = CfbDecryptor::<Aes128>::new(key.into(), (&iv).into());
            cipher_impl.decrypt(&mut buffer);
            Some(buffer)
        }
        SnmpPrivProtocol::Des => {
            if priv_params.len() != 8 {
                return None;
            }
            let (key, iv) = des_key_and_iv(localized_key, priv_params)?;
            let mut buffer = cipher.to_vec();
            if buffer.is_empty() || !buffer.len().is_multiple_of(8) {
                return None;
            }
            let len = buffer.len();
            let decryptor = cbc::Decryptor::<des::Des>::new((&key).into(), (&iv).into());
            let plain = decryptor.decrypt_padded_mut::<NoPadding>(&mut buffer).ok()?;
            let _ = len;
            Some(plain.to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_to_key_is_stable_and_sized() {
        let md5 = password_to_key(SnmpAuthProtocol::Md5, "maplesyrup").unwrap();
        assert_eq!(md5.len(), 16);
        assert_eq!(md5, password_to_key(SnmpAuthProtocol::Md5, "maplesyrup").unwrap());
        let sha256 = password_to_key(SnmpAuthProtocol::Sha256, "maplesyrup").unwrap();
        assert_eq!(sha256.len(), 32);
        assert_ne!(md5, sha256[..16]);
        assert!(password_to_key(SnmpAuthProtocol::None, "x").is_none());
        assert!(password_to_key(SnmpAuthProtocol::Md5, "").is_none());
    }

    #[test]
    fn localization_depends_on_engine_id() {
        let engine_a = [0x80, 0, 0, 0, 5, 1, 2, 3, 4, 5];
        let engine_b = [0x80, 0, 0, 0, 5, 1, 2, 3, 4, 6];
        let a = localize_key(SnmpAuthProtocol::Sha256, "maplesyrup", &engine_a).unwrap();
        let b = localize_key(SnmpAuthProtocol::Sha256, "maplesyrup", &engine_b).unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn mac_lengths_follow_protocol() {
        let cases = [
            (SnmpAuthProtocol::Md5, 12),
            (SnmpAuthProtocol::Sha1, 12),
            (SnmpAuthProtocol::Sha224, 16),
            (SnmpAuthProtocol::Sha256, 24),
            (SnmpAuthProtocol::Sha384, 32),
            (SnmpAuthProtocol::Sha512, 48),
        ];
        for (protocol, expected) in cases {
            let mac = auth_mac(protocol, b"0123456789abcdef0123456789abcdef", b"payload").unwrap();
            assert_eq!(mac.len(), expected, "{protocol:?}");
        }
    }

    #[test]
    fn auth_mac_changes_with_payload() {
        let key = b"0123456789abcdef";
        let a = auth_mac(SnmpAuthProtocol::Sha256, key, b"one").unwrap();
        let b = auth_mac(SnmpAuthProtocol::Sha256, key, b"two").unwrap();
        assert_ne!(a, b);
    }

    /// AES-128-CFB 可复现：同 key/IV 必然得到同一密文，且长度不变。
    #[test]
    fn aes_output_is_deterministic_and_length_preserving() {
        let key = vec![0x11u8; 20];
        let ctx = PrivContext {
            engine_boots: 7,
            engine_time: 42,
            salt: 0x0102_0304_0506_0708,
        };
        let plain = b"scoped pdu bytes";
        let (params_a, cipher_a) = encrypt(SnmpPrivProtocol::Aes128, &key, ctx, plain).unwrap();
        let (params_b, cipher_b) = encrypt(SnmpPrivProtocol::Aes128, &key, ctx, plain).unwrap();
        assert_eq!(params_a, params_b);
        assert_eq!(cipher_a, cipher_b);
        assert_eq!(cipher_a.len(), plain.len());
        assert_eq!(params_a, 0x0102_0304_0506_0708u64.to_be_bytes().to_vec());
        assert_ne!(cipher_a, plain);
        let other = PrivContext { salt: 9, ..ctx };
        let (_, cipher_c) = encrypt(SnmpPrivProtocol::Aes128, &key, other, plain).unwrap();
        assert_ne!(cipher_a, cipher_c);
    }

    #[test]
    fn des_pads_to_block_boundary() {
        let key = vec![0x22u8; 16];
        let ctx = PrivContext { engine_boots: 1, engine_time: 2, salt: 3 };
        for len in 1..=24usize {
            let plain = vec![0x5au8; len];
            let (params, cipher) = encrypt(SnmpPrivProtocol::Des, &key, ctx, &plain).expect("des");
            assert_eq!(params.len(), 8);
            assert_eq!(cipher.len() % 8, 0, "len={len}");
            assert!(cipher.len() >= len);
        }
    }

    /// DES：盐必须是 boots||本地整数，IV = 盐 XOR 本地化密钥第 8..16 字节，
    /// 且加解密必须闭合（对端 net-snmp 用的是同一口径）。
    #[test]
    fn des_salt_and_iv_follow_rfc3414() {
        let key: Vec<u8> = (0..16u8).collect();
        let ctx = PrivContext { engine_boots: 7, engine_time: 9, salt: 0xdead_beef };
        let plain = b"scoped pdu payload".to_vec();
        let (params, cipher) = encrypt(SnmpPrivProtocol::Des, &key, ctx, &plain).expect("des");
        assert_eq!(params.len(), 8);
        assert_eq!(&params[..4], &7u32.to_be_bytes(), "盐前 4 字节是 snmpEngineBoots");
        assert_eq!(&params[4..], &0xdead_beefu32.to_be_bytes());
        let mut expect_iv = [0u8; 8];
        for index in 0..8 {
            expect_iv[index] = params[index] ^ key[8 + index];
        }
        let mut k8 = [0u8; 8];
        k8.copy_from_slice(&key[..8]);
        let mut expect = plain.clone();
        expect.resize(expect.len().div_ceil(8) * 8, 0);
        let len = expect.len();
        let mut out = expect.clone();
        let cipher_impl = CbcEncryptor::<des::Des>::new((&k8).into(), (&expect_iv).into());
        cipher_impl.encrypt_padded_mut::<NoPadding>(&mut out, len).unwrap();
        assert_eq!(cipher, out, "密文必须能按 RFC 3414 的 IV 复算出来");
        let back = decrypt(SnmpPrivProtocol::Des, &key, ctx, &params, &cipher).expect("decrypt");
        assert_eq!(&back[..plain.len()], &plain[..]);
    }

    #[test]
    fn short_key_rejected() {
        let ctx = PrivContext { engine_boots: 0, engine_time: 0, salt: 1 };
        assert!(encrypt(SnmpPrivProtocol::Aes128, &[0u8; 8], ctx, b"x").is_none());
        assert!(encrypt(SnmpPrivProtocol::Des, &[0u8; 4], ctx, b"x").is_none());
        assert!(encrypt(SnmpPrivProtocol::None, &[0u8; 16], ctx, b"x").is_none());
    }
}
