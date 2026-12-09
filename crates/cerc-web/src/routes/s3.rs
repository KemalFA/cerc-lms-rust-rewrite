use std::num::NonZeroU32;
use std::sync::OnceLock;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures::stream::unfold;
use governor::clock::DefaultClock;
use governor::state::keyed::DashMapStateStore;
use governor::{Quota, RateLimiter};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{ApiError, AppError};
use crate::middleware::auth::MentorUser;
use crate::state::AppState;

const MAX_FILE_SIZE: i64 = 5 * 1024 * 1024; // 5MB
const ALLOWED_CONTENT_TYPES: &[&str] = &[
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/gif",
];

type KeyedLimiter = RateLimiter<String, DashMapStateStore<String>, DefaultClock>;

const FIVE_PER_MIN: NonZeroU32 = NonZeroU32::MIN.saturating_add(4);

static S3_UPLOAD_LIMITER: OnceLock<KeyedLimiter> = OnceLock::new();
static S3_DELETE_LIMITER: OnceLock<KeyedLimiter> = OnceLock::new();

fn upload_limiter() -> &'static KeyedLimiter {
    S3_UPLOAD_LIMITER.get_or_init(|| RateLimiter::keyed(Quota::per_minute(FIVE_PER_MIN)))
}

fn delete_limiter() -> &'static KeyedLimiter {
    S3_DELETE_LIMITER.get_or_init(|| RateLimiter::keyed(Quota::per_minute(FIVE_PER_MIN)))
}

fn check_s3_rate_limit(limiter: &KeyedLimiter, user_id: &str) -> Result<(), ApiError> {
    if limiter.check_key(&user_id.to_string()).is_err() {
        return Err(ApiError(AppError::RateLimited(
            "Too many requests. Please try again in a minute.".to_string(),
        )));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadPresignRequest {
    pub file_name: String,
    pub content_type: String,
    pub size: i64,
    #[serde(default)]
    #[allow(dead_code)]
    pub is_image: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadPresignResponse {
    pub presigned_url: String,
    pub key: String,
}

#[derive(Debug, Deserialize)]
pub struct DeleteObjectRequest {
    pub key: String,
}

#[derive(Debug, Serialize)]
pub struct DeleteObjectResponse {
    pub message: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/s3/upload", post(presign_upload))
        .route("/api/s3/delete", delete(delete_object))
        .route("/api/s3/file/{*key}", get(serve_file))
}

async fn presign_upload(
    MentorUser(user): MentorUser,
    State(state): State<AppState>,
    Json(payload): Json<UploadPresignRequest>,
) -> Result<Json<UploadPresignResponse>, ApiError> {
    check_s3_rate_limit(upload_limiter(), &user.id)?;

    let file_name = payload.file_name.trim();
    if file_name.is_empty() {
        return Err(ApiError(AppError::Validation(
            "File name is required".to_string(),
        )));
    }

    if !ALLOWED_CONTENT_TYPES.contains(&payload.content_type.as_str()) {
        return Err(ApiError(AppError::Validation(
            "Invalid file type. Only JPG, PNG, WEBP, and GIF are allowed.".to_string(),
        )));
    }

    if payload.size < 1 {
        return Err(ApiError(AppError::Validation(
            "Size is required".to_string(),
        )));
    }

    if payload.size > MAX_FILE_SIZE {
        return Err(ApiError(AppError::Validation(
            "File size must be less than 5MB".to_string(),
        )));
    }

    let unique_key = format!("{}-{}", Uuid::new_v4(), file_name);
    let presigned = state
        .s3
        .presign_put(&unique_key, &payload.content_type, payload.size)
        .await?;

    Ok(Json(UploadPresignResponse {
        presigned_url: presigned.presigned_url,
        key: presigned.key,
    }))
}

async fn delete_object(
    MentorUser(user): MentorUser,
    State(state): State<AppState>,
    Json(payload): Json<DeleteObjectRequest>,
) -> Result<Json<DeleteObjectResponse>, ApiError> {
    check_s3_rate_limit(delete_limiter(), &user.id)?;

    let key = payload.key.trim();
    if key.is_empty() {
        return Err(ApiError(AppError::Validation(
            "Missing or invalid object key".to_string(),
        )));
    }

    state.s3.delete_object(key).await?;

    Ok(Json(DeleteObjectResponse {
        message: "File Deleted Successfully".to_string(),
    }))
}

async fn serve_file(
    State(state): State<AppState>,
    Path(raw_key): Path<String>,
) -> Result<Response, ApiError> {
    let key = raw_key.trim_start_matches('/');
    if key.is_empty() || key.split('/').any(|segment| segment.is_empty() || segment == "..") {
        return Err(ApiError(AppError::Validation(
            "Invalid file key".to_string(),
        )));
    }

    let stream = state.s3.get_object_stream(key).await?;
    let content_type = HeaderValue::from_str(&stream.content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));

    let body_stream = unfold(stream.body, |mut body| async move {
        body.next().await.map(|chunk| (chunk, body))
    });

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
        ],
        Body::from_stream(body_stream),
    )
        .into_response())
}
