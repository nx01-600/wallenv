//! Symmetric encryption helpers: AES-256-GCM for data, Argon2id for password-derived keys.

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

use crate::Error;

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 12;
pub const SALT_LEN: usize = 16;

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).expect("OS random number generator failed");
    buf
}

pub fn new_key() -> Zeroizing<[u8; KEY_LEN]> {
    Zeroizing::new(random_bytes::<KEY_LEN>())
}

/// Encrypts `plaintext` and returns `nonce || ciphertext`.
pub fn seal(key: &[u8], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, Error> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| Error::Crypto)?;
    let nonce_bytes = random_bytes::<NONCE_LEN>();
    let nonce = Nonce::<Aes256Gcm>::try_from(&nonce_bytes[..]).map_err(|_| Error::Crypto)?;
    let ciphertext = cipher
        .encrypt(&nonce, Payload { msg: plaintext, aad })
        .map_err(|_| Error::Crypto)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Reverses [`seal`]. Fails if the data was tampered with or the key is wrong.
pub fn open(key: &[u8], sealed: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    if sealed.len() < NONCE_LEN {
        return Err(Error::Corrupt);
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| Error::Crypto)?;
    let (nonce_bytes, ciphertext) = sealed.split_at(NONCE_LEN);
    let nonce = Nonce::<Aes256Gcm>::try_from(nonce_bytes).map_err(|_| Error::Corrupt)?;
    cipher
        .decrypt(&nonce, Payload { msg: ciphertext, aad })
        .map(Zeroizing::new)
        .map_err(|_| Error::Decrypt)
}

/// Derives a key from a password with Argon2id (64 MiB, 3 passes).
pub fn derive_key(password: &str, salt: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, Error> {
    let params = Params::new(64 * 1024, 3, 1, Some(KEY_LEN)).map_err(|_| Error::Crypto)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|_| Error::Crypto)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_round_trip() {
        let key = new_key();
        let sealed = seal(key.as_ref(), b"hello", b"aad").unwrap();
        assert_eq!(open(key.as_ref(), &sealed, b"aad").unwrap().as_slice(), b"hello");
    }

    #[test]
    fn tampering_is_detected() {
        let key = new_key();
        let mut sealed = seal(key.as_ref(), b"hello", b"aad").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(matches!(open(key.as_ref(), &sealed, b"aad"), Err(Error::Decrypt)));
    }

    #[test]
    fn wrong_aad_or_key_fails() {
        let key = new_key();
        let sealed = seal(key.as_ref(), b"hello", b"aad").unwrap();
        assert!(open(key.as_ref(), &sealed, b"other").is_err());
        assert!(open(new_key().as_ref(), &sealed, b"aad").is_err());
    }

    #[test]
    fn derived_keys_depend_on_password_and_salt() {
        let a = derive_key("pw", &[1; SALT_LEN]).unwrap();
        assert_eq!(a, derive_key("pw", &[1; SALT_LEN]).unwrap());
        assert_ne!(a, derive_key("pw2", &[1; SALT_LEN]).unwrap());
        assert_ne!(a, derive_key("pw", &[2; SALT_LEN]).unwrap());
    }
}
