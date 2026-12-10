//! Key derivation (Argon2id) and authenticated encryption (XChaCha20-Poly1305).
//! Only well-known RustCrypto crates are used; nothing here is home-made crypto.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub type Key = Zeroizing<[u8; 32]>;

/// Argon2id settings stored (unencrypted) in the vault header.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KdfParams {
    pub algorithm: String,
    /// Memory cost in KiB.
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    /// Base64 salt (16 random bytes).
    pub salt: String,
}

impl KdfParams {
    /// Recommended defaults: 64 MiB, 3 passes, 4 lanes. Takes well under a
    /// second on a modern PC and makes guessing the master password slow.
    pub fn new_random() -> Self {
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        KdfParams {
            algorithm: "argon2id".into(),
            memory_kib: 64 * 1024,
            iterations: 3,
            parallelism: 4,
            salt: b64_encode(&salt),
        }
    }

    /// Tiny settings so unit tests run fast. Never used for real vaults.
    #[cfg(test)]
    pub fn new_for_tests() -> Self {
        KdfParams { memory_kib: 256, iterations: 1, parallelism: 1, ..Self::new_random() }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("unsupported key derivation: {0}")]
    UnsupportedKdf(String),
    #[error("key derivation failed: {0}")]
    Kdf(String),
    #[error("wrong master password or damaged vault")]
    Decrypt,
    #[error("bad base64 data")]
    Base64,
}

pub fn derive_key(password: &str, params: &KdfParams) -> Result<Key, CryptoError> {
    if params.algorithm != "argon2id" {
        return Err(CryptoError::UnsupportedKdf(params.algorithm.clone()));
    }
    let salt = b64_decode(&params.salt)?;
    let p = Params::new(params.memory_kib, params.iterations, params.parallelism, Some(32))
        .map_err(|e| CryptoError::Kdf(e.to_string()))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, p);
    let mut key = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password.as_bytes(), &salt, key.as_mut())
        .map_err(|e| CryptoError::Kdf(e.to_string()))?;
    Ok(key)
}

/// Encrypts `plaintext`, returning (nonce, ciphertext) as base64.
/// A fresh random 24-byte nonce is used every time, which is safe with XChaCha20.
pub fn encrypt(key: &Key, plaintext: &[u8], aad: &[u8]) -> (String, String) {
    let cipher = XChaCha20Poly1305::new(key.as_ref().into());
    let mut nonce = [0u8; 24];
    OsRng.fill_bytes(&mut nonce);
    let ct = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plaintext, aad })
        .expect("encryption cannot fail for in-memory data");
    (b64_encode(&nonce), b64_encode(&ct))
}

pub fn decrypt(key: &Key, nonce_b64: &str, ct_b64: &str, aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let nonce = b64_decode(nonce_b64)?;
    if nonce.len() != 24 {
        return Err(CryptoError::Decrypt);
    }
    let ct = b64_decode(ct_b64)?;
    let cipher = XChaCha20Poly1305::new(key.as_ref().into());
    cipher
        .decrypt(XNonce::from_slice(&nonce), Payload { msg: &ct, aad })
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Decrypt)
}

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn b64_encode(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

pub fn b64_decode(s: &str) -> Result<Vec<u8>, CryptoError> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).map_err(|_| CryptoError::Base64)
}

/// Compares two byte strings in constant time (for the IPC token).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_wrong_key() {
        let params = KdfParams::new_for_tests();
        let key = derive_key("correct horse", &params).unwrap();
        let (n, ct) = encrypt(&key, b"secret", b"aad");
        assert_eq!(&*decrypt(&key, &n, &ct, b"aad").unwrap(), b"secret");
        let wrong = derive_key("wrong", &params).unwrap();
        assert!(decrypt(&wrong, &n, &ct, b"aad").is_err());
        assert!(decrypt(&key, &n, &ct, b"other aad").is_err());
    }
}
