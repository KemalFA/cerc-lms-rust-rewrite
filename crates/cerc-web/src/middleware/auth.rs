use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Uri};
use axum::middleware::Next;
use axum::response::Response;
use cerc_domain::rbac::{
    check_role, is_pending_verification, is_rejected_or_archived, needs_curriculum_selection,
};
use cerc_domain::{AuthUser, Role};
use chrono::Utc;

use crate::error::AppError;
use crate::state::AppState;

/// Cached per-request auth resolution stored in request extensions by [`auth_context_layer`].
#[derive(Debug, Clone)]
pub struct AuthContext(pub Option<AuthUser>);

/// Resolves the current session once per request and stores it in request extensions.
/// Slice 1A wires signed cookie parsing + `cerc_db::auth_repo::find_auth_user_by_token` inside `resolve_session`.
pub async fn auth_context_layer(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    if req.extensions().get::<AuthContext>().is_none() {
        let user = resolve_session(&state, req.headers()).await;
        req.extensions_mut().insert(AuthContext(user));
    }
    next.run(req).await
}

async fn resolve_session(state: &AppState, headers: &HeaderMap) -> Option<AuthUser> {
    let token =
        crate::services::cookie::extract_session_token(headers, &state.config.auth_secret)?;
    match cerc_db::auth_repo::find_auth_user_by_token(&state.db, &token).await {
        Ok(user) => user,
        Err(err) => {
            tracing::warn!(error = %err, "failed to resolve session from database");
            None
        }
    }
}

/// Optional authenticated user (never redirects; suitable for `/login`, `/register`, `/api/s3/file/*`).
#[derive(Debug, Clone)]
pub struct OptionalUser(pub Option<AuthUser>);

impl FromRequestParts<AppState> for OptionalUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = parts
            .extensions
            .get::<AuthContext>()
            .and_then(|ctx| ctx.0.clone());
        Ok(Self(user))
    }
}

/// Requires an active session without enforcing verification/curriculum gates.
#[derive(Debug, Clone)]
pub struct AuthenticatedUser(pub AuthUser);

impl FromRequestParts<AppState> for AuthenticatedUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let OptionalUser(maybe_user) = OptionalUser::from_request_parts(parts, state).await?;
        match maybe_user {
            Some(user) => Ok(Self(user)),
            None => Err(unauthenticated_error(&parts.uri)),
        }
    }
}

/// Extractor for `/waiting-approval` and `/rejected` (prevents status redirect loops).
#[derive(Debug, Clone)]
pub struct PendingGateUser(pub AuthUser);

impl FromRequestParts<AppState> for PendingGateUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthenticatedUser(user) = AuthenticatedUser::from_request_parts(parts, state).await?;
        Ok(Self(user))
    }
}

/// Requires a verified, non-banned, non-rejected user with an active selected curriculum (for regular users).
#[derive(Debug, Clone)]
pub struct VerifiedUser(pub AuthUser);

impl FromRequestParts<AppState> for VerifiedUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthenticatedUser(user) = AuthenticatedUser::from_request_parts(parts, state).await?;
        let now = Utc::now().naive_utc();

        if is_rejected_or_archived(&user, now) {
            return Err(gate_error(&parts.uri, "/rejected"));
        }

        if is_pending_verification(&user) {
            return Err(gate_error(&parts.uri, "/waiting-approval"));
        }

        if parts.uri.path() != "/select-curriculum" && needs_curriculum_selection(&user) {
            return Err(gate_error(&parts.uri, "/select-curriculum"));
        }

        Ok(Self(user))
    }
}

/// Requires `VerifiedUser` with at least `Role::Mentor` (`MENTOR` or `ADMIN`).
#[derive(Debug, Clone)]
pub struct MentorUser(pub AuthUser);

impl FromRequestParts<AppState> for MentorUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let VerifiedUser(user) = VerifiedUser::from_request_parts(parts, state).await?;
        if !check_role(&user, Role::Mentor) {
            if is_api_path(&parts.uri) {
                return Err(AppError::Forbidden("Mentor or Admin role required".to_string()));
            }
            return Err(AppError::Redirect("/not-admin".to_string()));
        }
        Ok(Self(user))
    }
}

/// Requires `VerifiedUser` with `Role::Admin`.
#[derive(Debug, Clone)]
pub struct AdminUser(pub AuthUser);

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let VerifiedUser(user) = VerifiedUser::from_request_parts(parts, state).await?;
        if user.role != Role::Admin {
            if is_api_path(&parts.uri) {
                return Err(AppError::Forbidden("Admin role required".to_string()));
            }
            return Err(AppError::Redirect("/not-admin".to_string()));
        }
        Ok(Self(user))
    }
}

fn is_api_path(uri: &Uri) -> bool {
    uri.path().starts_with("/api/")
}

fn unauthenticated_error(uri: &Uri) -> AppError {
    if is_api_path(uri) {
        return AppError::Unauthorized;
    }
    let callback = uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/dashboard");
    let encoded = url_encode_component(callback);
    AppError::Redirect(format!("/login?callbackURL={encoded}"))
}

fn gate_error(uri: &Uri, redirect_to: &str) -> AppError {
    if is_api_path(uri) {
        return AppError::Forbidden("Account status does not permit this action".to_string());
    }
    AppError::Redirect(redirect_to.to_string())
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => {
                out.push('%');
                out.push(hex_upper(other >> 4));
                out.push(hex_upper(other & 0x0F));
            }
        }
    }
    out
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}
