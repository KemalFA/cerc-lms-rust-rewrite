use askama::Template;
use axum::extract::{Form, Query, State};
use axum::http::header::{SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{AppendHeaders, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use cerc_db::auth_repo::{
    create_session, delete_session_by_token, find_login_credentials_by_email,
    register_user_with_session, update_account_password, NewSession, RegisterOutcome,
    RegisterUserParams,
};
use cerc_domain::enums::Division;
use cerc_domain::validation::{LoginInput, RegisterInput};
use chrono::{Duration, Utc};
use serde::Deserialize;
use validator::Validate;

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::OptionalUser;
use crate::middleware::rate_limit::{
    check_signup_rate_limit, extract_client_ip, validate_signup_email,
};
use crate::services::cookie::{
    build_clear_session_cookies, build_session_cookie, extract_session_token,
    generate_session_token, is_secure_url, SESSION_MAX_AGE_SECS,
};
use crate::services::password::{
    hash_password_async, needs_rehash, verify_password_async,
};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", get(login_page).post(login_submit))
        .route("/register", get(register_page).post(register_submit))
        .route("/logout", post(logout_submit))
}

#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginTemplate {
    email: String,
    callback_url: Option<String>,
    error: Option<String>,
}

#[derive(Template)]
#[template(path = "auth/register.html")]
struct RegisterTemplate {
    name: String,
    email: String,
    nim: String,
    generation: String,
    selected_division: String,
    divisions: &'static [Division],
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LoginQuery {
    #[serde(alias = "callbackURL", alias = "callbackUrl")]
    callback_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LoginForm {
    email: String,
    password: String,
    #[serde(default)]
    callback_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RegisterForm {
    name: String,
    email: String,
    nim: String,
    generation: String,
    division: String,
    password: String,
}

async fn login_page(
    OptionalUser(user): OptionalUser,
    Query(query): Query<LoginQuery>,
) -> Response {
    let safe_cb = sanitize_callback_url(query.callback_url.as_deref());
    if user.is_some() {
        let target = safe_cb.as_deref().unwrap_or("/dashboard");
        return Redirect::to(target).into_response();
    }

    HtmlTemplate(LoginTemplate {
        email: String::new(),
        callback_url: safe_cb,
        error: None,
    })
    .into_response()
}

async fn login_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Result<Response, AppError> {
    let email = form.email.trim().to_ascii_lowercase();
    let safe_cb = sanitize_callback_url(form.callback_url.as_deref());

    let input = LoginInput {
        email: email.clone(),
        password: form.password.clone(),
        callback_url: safe_cb.clone(),
    };

    if let Err(errs) = input.validate() {
        return Ok(render_login_error(
            StatusCode::BAD_REQUEST,
            email,
            safe_cb,
            first_validation_error(&errs),
        ));
    }

    let account = find_login_credentials_by_email(&state.db, &email).await?;
    let Some(account) = account else {
        return Ok(render_login_error(
            StatusCode::UNAUTHORIZED,
            email,
            safe_cb,
            "Invalid email or password".to_string(),
        ));
    };

    let Some(stored_hash) = account.password_hash else {
        return Ok(render_login_error(
            StatusCode::UNAUTHORIZED,
            email,
            safe_cb,
            "Invalid email or password".to_string(),
        ));
    };

    let valid = verify_password_async(form.password.clone(), stored_hash.clone()).await;
    if !valid {
        return Ok(render_login_error(
            StatusCode::UNAUTHORIZED,
            email,
            safe_cb,
            "Invalid email or password".to_string(),
        ));
    }

    if needs_rehash(&stored_hash) {
        if let Ok(upgraded) = hash_password_async(form.password).await {
            if let Err(err) =
                update_account_password(&state.db, &account.account_id, &upgraded).await
            {
                tracing::warn!(error = %err, "failed to lazily upgrade scrypt password hash");
            }
        }
    }

    let token = generate_session_token();
    let expires_at = (Utc::now() + Duration::seconds(SESSION_MAX_AGE_SECS)).naive_utc();
    let ip_address = extract_client_ip(&headers);
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    create_session(
        &state.db,
        &NewSession {
            token: &token,
            expires_at,
            ip_address: Some(&ip_address),
            user_agent: user_agent.as_deref(),
            user_id: &account.user_id,
        },
    )
    .await?;

    let is_secure = is_secure_url(&state.config.app_url);
    let cookie_val = build_session_cookie(
        &token,
        &state.config.auth_secret,
        is_secure,
        SESSION_MAX_AGE_SECS,
    )?;
    let cookie_header = HeaderValue::from_str(&cookie_val)
        .map_err(|e| AppError::Internal(format!("invalid cookie header: {e}")))?;

    let target = safe_cb.as_deref().unwrap_or("/dashboard");
    Ok((
        AppendHeaders([(SET_COOKIE, cookie_header)]),
        Redirect::to(target),
    )
        .into_response())
}

async fn register_page(OptionalUser(user): OptionalUser) -> Response {
    if user.is_some() {
        return Redirect::to("/dashboard").into_response();
    }

    HtmlTemplate(RegisterTemplate {
        name: String::new(),
        email: String::new(),
        nim: String::new(),
        generation: String::new(),
        selected_division: String::new(),
        divisions: &Division::ALL,
        error: None,
    })
    .into_response()
}

async fn register_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<RegisterForm>,
) -> Result<Response, AppError> {
    let name = form.name.trim().to_string();
    let email = form.email.trim().to_ascii_lowercase();
    let nim = form.nim.trim().to_string();
    let generation_str = form.generation.trim().to_string();
    let division_str = form.division.trim().to_string();

    let ip_address = extract_client_ip(&headers);
    if let Err(AppError::RateLimited(msg)) = check_signup_rate_limit(&ip_address) {
        return Ok(render_register_error(
            StatusCode::TOO_MANY_REQUESTS,
            name,
            email,
            nim,
            generation_str,
            division_str,
            msg,
        ));
    }

    if let Err(err) = validate_signup_email(&email) {
        return Ok(render_register_error(
            StatusCode::BAD_REQUEST,
            name,
            email,
            nim,
            generation_str,
            division_str,
            err.public_message(),
        ));
    }

    let Ok(generation) = generation_str.parse::<i32>() else {
        return Ok(render_register_error(
            StatusCode::BAD_REQUEST,
            name,
            email,
            nim,
            generation_str,
            division_str,
            "Generation must be a year".to_string(),
        ));
    };

    let Ok(division) = division_str.parse::<Division>() else {
        return Ok(render_register_error(
            StatusCode::BAD_REQUEST,
            name,
            email,
            nim,
            generation_str,
            division_str,
            "Select a valid division".to_string(),
        ));
    };

    let input = RegisterInput {
        name: name.clone(),
        email: email.clone(),
        password: form.password.clone(),
        nim: nim.clone(),
        generation,
        division,
    };

    if let Err(errs) = input.validate() {
        return Ok(render_register_error(
            StatusCode::BAD_REQUEST,
            name,
            email,
            nim,
            generation_str,
            division_str,
            first_validation_error(&errs),
        ));
    }

    let password_hash = hash_password_async(form.password).await?;
    let session_token = generate_session_token();
    let session_expires_at =
        (Utc::now() + Duration::seconds(SESSION_MAX_AGE_SECS)).naive_utc();
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let outcome = register_user_with_session(
        &state.db,
        &RegisterUserParams {
            name: &name,
            email: &email,
            nim: &nim,
            generation,
            division,
            password_hash: &password_hash,
            session_token: &session_token,
            session_expires_at,
            ip_address: Some(&ip_address),
            user_agent: user_agent.as_deref(),
        },
    )
    .await?;

    match outcome {
        RegisterOutcome::NimTaken => Ok(render_register_error(
            StatusCode::CONFLICT,
            name,
            email,
            nim,
            generation_str,
            division_str,
            "NIM is already registered".to_string(),
        )),
        RegisterOutcome::EmailTaken => Ok(render_register_error(
            StatusCode::CONFLICT,
            name,
            email,
            nim,
            generation_str,
            division_str,
            "Email is already registered".to_string(),
        )),
        RegisterOutcome::Created { .. } => {
            let is_secure = is_secure_url(&state.config.app_url);
            let cookie_val = build_session_cookie(
                &session_token,
                &state.config.auth_secret,
                is_secure,
                SESSION_MAX_AGE_SECS,
            )?;
            let cookie_header = HeaderValue::from_str(&cookie_val)
                .map_err(|e| AppError::Internal(format!("invalid cookie header: {e}")))?;

            Ok((
                AppendHeaders([(SET_COOKIE, cookie_header)]),
                Redirect::to("/waiting-approval"),
            )
                .into_response())
        }
    }
}

async fn logout_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Some(token) = extract_session_token(&headers, &state.config.auth_secret) {
        if let Err(err) = delete_session_by_token(&state.db, &token).await {
            tracing::warn!(error = %err, "failed to delete session on logout");
        }
    }

    let is_secure = is_secure_url(&state.config.app_url);
    let [clear_primary, clear_legacy] = build_clear_session_cookies(is_secure);
    let h1 = HeaderValue::from_str(&clear_primary)
        .map_err(|e| AppError::Internal(format!("invalid cookie header: {e}")))?;
    let h2 = HeaderValue::from_str(&clear_legacy)
        .map_err(|e| AppError::Internal(format!("invalid cookie header: {e}")))?;

    Ok((
        AppendHeaders([(SET_COOKIE, h1), (SET_COOKIE, h2)]),
        Redirect::to("/login"),
    )
        .into_response())
}

fn render_login_error(
    status: StatusCode,
    email: String,
    callback_url: Option<String>,
    message: String,
) -> Response {
    (
        status,
        HtmlTemplate(LoginTemplate {
            email,
            callback_url,
            error: Some(message),
        }),
    )
        .into_response()
}

fn render_register_error(
    status: StatusCode,
    name: String,
    email: String,
    nim: String,
    generation: String,
    selected_division: String,
    message: String,
) -> Response {
    (
        status,
        HtmlTemplate(RegisterTemplate {
            name,
            email,
            nim,
            generation,
            selected_division,
            divisions: &Division::ALL,
            error: Some(message),
        }),
    )
        .into_response()
}

fn first_validation_error(errs: &validator::ValidationErrors) -> String {
    errs.field_errors()
        .into_values()
        .flatten()
        .filter_map(|e| e.message.as_ref().map(|m| m.to_string()))
        .next()
        .unwrap_or_else(|| "Invalid form data".to_string())
}

fn sanitize_callback_url(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        Some(trimmed.to_string())
    } else {
        None
    }
}
