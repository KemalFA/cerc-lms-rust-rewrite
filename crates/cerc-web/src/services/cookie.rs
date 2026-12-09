use axum::http::header::COOKIE;
use axum::http::HeaderMap;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "cerc_session";
pub const LEGACY_SESSION_COOKIE_NAME: &str = "better-auth.session_token";
pub const LEGACY_SECURE_SESSION_COOKIE_NAME: &str = "__Secure-better-auth.session_token";
pub const SESSION_MAX_AGE_SECS: i64 = 60 * 60 * 24 * 7; // 7 days

/// Generates a cryptographically random 32-byte URL-safe session token.
pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Signs a raw session token as `<token>.<base64_hmac_sha256>`.
pub fn sign_session_token(token: &str, secret: &str) -> Result<String, AppError> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|e| AppError::Internal(format!("hmac init failed: {e}")))?;
    mac.update(token.as_bytes());
    let signature = mac.finalize().into_bytes();
    let encoded_sig = STANDARD.encode(signature);
    Ok(format!("{token}.{encoded_sig}"))
}

/// Verifies a signed `<token>.<signature>` cookie value using constant-time comparison.
pub fn verify_session_token(signed_value: &str, secret: &str) -> Option<String> {
    let decoded_value = percent_decode(signed_value.trim());
    let (token, sig_part) = decoded_value.rsplit_once('.')?;
    if token.is_empty() || sig_part.is_empty() {
        return None;
    }

    let provided_sig = decode_signature_b64(sig_part)?;

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(token.as_bytes());
    let expected_sig = mac.finalize().into_bytes();

    if bool::from(expected_sig.as_slice().ct_eq(&provided_sig)) {
        Some(token.to_string())
    } else {
        None
    }
}

/// Extracts and verifies the session token from `Cookie` headers, supporting both
/// `cerc_session` and legacy `better-auth.session_token` cookies.
pub fn extract_session_token(headers: &HeaderMap, secret: &str) -> Option<String> {
    let mut legacy_candidate: Option<&str> = None;

    for header_val in headers.get_all(COOKIE) {
        let Ok(cookie_str) = header_val.to_str() else {
            continue;
        };
        for pair in cookie_str.split(';') {
            let Some((name, value)) = pair.trim().split_once('=') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if name == SESSION_COOKIE_NAME {
                if let Some(token) = verify_session_token(value, secret) {
                    return Some(token);
                }
            } else if (name == LEGACY_SESSION_COOKIE_NAME
                || name == LEGACY_SECURE_SESSION_COOKIE_NAME)
                && legacy_candidate.is_none()
            {
                legacy_candidate = Some(value);
            }
        }
    }

    legacy_candidate.and_then(|val| verify_session_token(val, secret))
}

/// Builds a `Set-Cookie` header value for `cerc_session`.
pub fn build_session_cookie(
    token: &str,
    secret: &str,
    is_secure: bool,
    max_age_secs: i64,
) -> Result<String, AppError> {
    let signed = sign_session_token(token, secret)?;
    let secure_attr = if is_secure { "; Secure" } else { "" };
    Ok(format!(
        "{SESSION_COOKIE_NAME}={signed}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure_attr}"
    ))
}

/// Builds `Set-Cookie` headers to expire both `cerc_session` and legacy `better-auth.session_token`.
pub fn build_clear_session_cookies(is_secure: bool) -> [String; 2] {
    let secure_attr = if is_secure { "; Secure" } else { "" };
    [
        format!(
            "{SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT{secure_attr}"
        ),
        format!(
            "{LEGACY_SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT{secure_attr}"
        ),
    ]
}

pub fn is_secure_url(app_url: &str) -> bool {
    app_url.trim().starts_with("https://")
}

fn decode_signature_b64(input: &str) -> Option<Vec<u8>> {
    STANDARD
        .decode(input)
        .or_else(|_| STANDARD_NO_PAD.decode(input))
        .or_else(|_| URL_SAFE.decode(input))
        .or_else(|_| URL_SAFE_NO_PAD.decode(input))
        .ok()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_verify_roundtrip() {
        let secret = "super-secret-auth-key-for-testing";
        let token = generate_session_token();
        let signed = sign_session_token(&token, secret).expect("sign");

        assert_eq!(verify_session_token(&signed, secret), Some(token.clone()));
        assert_eq!(verify_session_token(&signed, "wrong-secret"), None);
    }

    #[test]
    fn extracts_legacy_url_encoded_better_auth_cookie() {
        let secret = "better-auth-secret";
        let token = "rawSessionToken123";
        let signed = sign_session_token(token, secret).expect("sign");
        let encoded = signed.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D");

        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            format!("{LEGACY_SESSION_COOKIE_NAME}={encoded}")
                .parse()
                .expect("header"),
        );

        assert_eq!(
            extract_session_token(&headers, secret),
            Some(token.to_string())
        );
    }
}
