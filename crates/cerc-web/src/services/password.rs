use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use scrypt::{scrypt, Params as ScryptParams};
use subtle::ConstantTimeEq;

use crate::error::AppError;

const LEGACY_SCRYPT_LOG_N: u8 = 14; // N = 16384
const LEGACY_SCRYPT_R: u32 = 16;
const LEGACY_SCRYPT_P: u32 = 1;
const LEGACY_SCRYPT_DK_LEN: usize = 64;

/// Hashes a password with Argon2id.
pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))?;
    Ok(hash.to_string())
}

/// Async wrapper around [`hash_password`] using `tokio::task::spawn_blocking`.
pub async fn hash_password_async(password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| AppError::Internal(format!("password task failed: {e}")))?
}

/// Verifies a password against either an Argon2id PHC string or a legacy better-auth `salt:hex_hash` scrypt string.
pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    if stored_hash.starts_with("$argon2") {
        let Ok(parsed) = PasswordHash::new(stored_hash) else {
            return false;
        };
        return Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();
    }

    if let Some((salt, expected_hex)) = stored_hash.split_once(':') {
        return verify_legacy_scrypt(password, salt, expected_hex);
    }

    false
}

/// Async wrapper around [`verify_password`] using `tokio::task::spawn_blocking`.
pub async fn verify_password_async(password: String, stored_hash: String) -> bool {
    tokio::task::spawn_blocking(move || verify_password(&password, &stored_hash))
        .await
        .unwrap_or(false)
}

/// Returns `true` if `stored_hash` is not using Argon2id and should be lazily upgraded on login.
pub fn needs_rehash(stored_hash: &str) -> bool {
    !stored_hash.starts_with("$argon2")
}

fn verify_legacy_scrypt(password: &str, salt: &str, expected_hex: &str) -> bool {
    let Ok(expected_bytes) = hex::decode(expected_hex.trim()) else {
        return false;
    };
    if expected_bytes.is_empty() {
        return false;
    }

    let Ok(params) = ScryptParams::new(
        LEGACY_SCRYPT_LOG_N,
        LEGACY_SCRYPT_R,
        LEGACY_SCRYPT_P,
        LEGACY_SCRYPT_DK_LEN,
    ) else {
        return false;
    };

    let mut derived = vec![0u8; expected_bytes.len()];
    if scrypt(password.as_bytes(), salt.as_bytes(), &params, &mut derived).is_err() {
        return false;
    }

    bool::from(derived.ct_eq(&expected_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2_roundtrip_and_rehash_check() {
        let hash = hash_password("super-secret-123").expect("hash");
        assert!(!needs_rehash(&hash));
        assert!(verify_password("super-secret-123", &hash));
        assert!(!verify_password("wrong-password", &hash));
    }

    #[test]
    fn legacy_scrypt_verification_works_and_needs_rehash() {
        let salt = "0123456789abcdef0123456789abcdef";
        let params = ScryptParams::new(
            LEGACY_SCRYPT_LOG_N,
            LEGACY_SCRYPT_R,
            LEGACY_SCRYPT_P,
            LEGACY_SCRYPT_DK_LEN,
        )
        .expect("params");
        let mut out = [0u8; LEGACY_SCRYPT_DK_LEN];
        scrypt(b"legacy-pass", salt.as_bytes(), &params, &mut out).expect("scrypt");
        let stored = format!("{salt}:{}", hex::encode(out));

        assert!(needs_rehash(&stored));
        assert!(verify_password("legacy-pass", &stored));
        assert!(!verify_password("bad-pass", &stored));
    }
}
