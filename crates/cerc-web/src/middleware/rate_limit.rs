use std::num::NonZeroU32;
use std::sync::OnceLock;
use std::time::Duration;

use axum::http::HeaderMap;
use governor::clock::DefaultClock;
use governor::state::keyed::DashMapStateStore;
use governor::{Quota, RateLimiter};

use crate::error::AppError;

type KeyedLimiter = RateLimiter<String, DashMapStateStore<String>, DefaultClock>;

const FIVE: NonZeroU32 = NonZeroU32::MIN.saturating_add(4);
const THREE: NonZeroU32 = NonZeroU32::MIN.saturating_add(2);

static SIGNUP_LIMITER: OnceLock<KeyedLimiter> = OnceLock::new();
static CURRICULUM_LIMITER: OnceLock<KeyedLimiter> = OnceLock::new();

fn signup_limiter() -> &'static KeyedLimiter {
    SIGNUP_LIMITER.get_or_init(|| {
        // 5 requests per 2 minutes (120s / 5 = 24s replenish period, burst 5)
        let quota = match Quota::with_period(Duration::from_secs(24)) {
            Some(q) => q.allow_burst(FIVE),
            None => Quota::per_minute(FIVE),
        };
        RateLimiter::keyed(quota)
    })
}

fn curriculum_limiter() -> &'static KeyedLimiter {
    CURRICULUM_LIMITER.get_or_init(|| {
        // 3 requests per 1 minute
        RateLimiter::keyed(Quota::per_minute(THREE))
    })
}

/// Checks signup rate limit (5 requests / 2 minutes per key/IP).
pub fn check_signup_rate_limit(key: &str) -> Result<(), AppError> {
    if signup_limiter().check_key(&key.to_string()).is_err() {
        return Err(AppError::RateLimited(
            "Too many requests. Please try again later.".to_string(),
        ));
    }
    Ok(())
}

/// Checks curriculum selection rate limit (3 requests / 1 minute per user ID).
pub fn check_curriculum_rate_limit(user_id: &str) -> Result<(), AppError> {
    if curriculum_limiter()
        .check_key(&user_id.to_string())
        .is_err()
    {
        return Err(AppError::RateLimited(
            "Too many requests. Please try again later.".to_string(),
        ));
    }
    Ok(())
}

/// Extracts client IP from proxy headers (`x-forwarded-for`, `x-real-ip`), falling back to `127.0.0.1`.
pub fn extract_client_ip(headers: &HeaderMap) -> String {
    if let Some(forwarded) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = forwarded.split(',').next().map(str::trim) {
            if !first.is_empty() {
                return first.to_string();
            }
        }
    }

    if let Some(real_ip) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
        let trimmed = real_ip.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    "127.0.0.1".to_string()
}

const DISPOSABLE_DOMAINS: &[&str] = &[
    "10minutemail.com",
    "10minutemail.net",
    "burnermail.io",
    "dispostable.com",
    "dropmail.me",
    "emailondeck.com",
    "fakeinbox.com",
    "getairmail.com",
    "getnada.com",
    "guerrillamail.biz",
    "guerrillamail.com",
    "guerrillamail.de",
    "guerrillamail.net",
    "guerrillamail.org",
    "harakirimail.com",
    "inboxbear.com",
    "mailcatch.com",
    "maildrop.cc",
    "mailinator.com",
    "mailnesia.com",
    "mintemail.com",
    "mohmal.com",
    "mytemp.email",
    "sharklasers.com",
    "spam4.me",
    "temp-mail.io",
    "temp-mail.org",
    "tempmail.com",
    "tempmail.net",
    "tempmailo.com",
    "throwawaymail.com",
    "trashmail.com",
    "trashmail.net",
    "yopmail.com",
    "yopmail.fr",
    "yopmail.net",
];

/// Validates email syntax and rejects known disposable email domains (replacing Arcjet email guard).
pub fn validate_signup_email(email: &str) -> Result<(), AppError> {
    let trimmed = email.trim();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err(AppError::Validation(
            "Email address format is invalid. Is there a typo?".to_string(),
        ));
    };

    if local.is_empty()
        || domain.is_empty()
        || trimmed.contains(char::is_whitespace)
        || domain.contains('@')
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err(AppError::Validation(
            "Email address format is invalid. Is there a typo?".to_string(),
        ));
    }

    let domain_lower = domain.to_ascii_lowercase();
    if DISPOSABLE_DOMAINS
        .iter()
        .any(|d| domain_lower == *d || domain_lower.ends_with(&format!(".{d}")))
    {
        return Err(AppError::Validation(
            "We do not allow disposable email addresses.".to_string(),
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disposable_email_is_rejected() {
        assert!(validate_signup_email("student@mailinator.com").is_err());
        assert!(validate_signup_email("bad-email").is_err());
        assert!(validate_signup_email("ada@student.undip.ac.id").is_ok());
    }
}
