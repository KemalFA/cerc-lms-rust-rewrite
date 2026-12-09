use askama::Template;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{middleware, Json, Router};
use serde::Serialize;
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::error::{AppError, HtmlTemplate, NotFoundTemplate};
use crate::middleware::auth::auth_context_layer;
use crate::state::AppState;

pub mod admin;
pub mod auth;
pub mod courses;
pub mod dashboard;
pub mod leaderboard;
pub mod pending;
pub mod s3;
pub mod submissions;

#[derive(Template)]
#[template(path = "errors/not_admin.html")]
struct NotAdminTemplate;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    database: &'static str,
}

pub fn build_router(state: AppState) -> Router {
    let app_routes = Router::new()
        .route("/not-admin", get(not_admin_page))
        .merge(auth::router())
        .merge(pending::router())
        .merge(dashboard::router())
        .merge(courses::router())
        .merge(submissions::router())
        .merge(leaderboard::router())
        .merge(s3::router())
        .nest("/admin", admin::router())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_context_layer,
        ));

    Router::new()
        .route("/health", get(health_check))
        .merge(app_routes)
        .nest_service("/static", ServeDir::new("static"))
        .route_service("/favicon.ico", ServeFile::new("static/favicon.ico"))
        .route_service("/apple-icon.png", ServeFile::new("static/apple-icon.png"))
        .route_service("/icon0.svg", ServeFile::new("static/icon0.svg"))
        .route_service("/icon1.png", ServeFile::new("static/icon1.png"))
        .route_service("/manifest.json", ServeFile::new("static/manifest.json"))
        .route_service(
            "/opengraph-image.png",
            ServeFile::new("static/opengraph-image.png"),
        )
        .route_service(
            "/Logo-CERC-presspadding.webp",
            ServeFile::new("static/Logo-CERC-presspadding.webp"),
        )
        .route_service(
            "/web-app-manifest-192x192.png",
            ServeFile::new("static/web-app-manifest-192x192.png"),
        )
        .route_service(
            "/web-app-manifest-512x512.png",
            ServeFile::new("static/web-app-manifest-512x512.png"),
        )
        .fallback(fallback_404)
        .layer(RequestBodyLimitLayer::new(10 * 1024 * 1024))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health_check(State(state): State<AppState>) -> impl IntoResponse {
    match cerc_db::check_health(&state.db).await {
        Ok(()) => (
            StatusCode::OK,
            Json(HealthResponse {
                status: "ok",
                database: "connected",
            }),
        ),
        Err(err) => {
            tracing::error!(error = %err, "database health check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(HealthResponse {
                    status: "degraded",
                    database: "disconnected",
                }),
            )
        }
    }
}

async fn not_admin_page() -> Result<HtmlTemplate<NotAdminTemplate>, AppError> {
    Ok(HtmlTemplate(NotAdminTemplate))
}

async fn fallback_404() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, HtmlTemplate(NotFoundTemplate))
}
