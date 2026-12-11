//! Learner-facing leaderboards (global top 20 & own-division top 15).

use askama::Template;
use axum::extract::State;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;

use cerc_domain::enums::{Division, Role};
use cerc_domain::models::{LeaderboardEntry, LeaderboardResult};
use cerc_domain::rbac::check_role;

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::VerifiedUser;
use crate::state::AppState;
use crate::view::ShellContext;

const GLOBAL_LIMIT: i64 = 20;
const DIVISION_LIMIT: i64 = 15;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/dashboard/leaderboard", get(global_page))
        .route("/dashboard/leaderboard/division", get(division_page))
}

#[derive(Template)]
#[template(path = "dashboard/leaderboard.html")]
struct LeaderboardPageTemplate {
    shell: ShellContext,
    heading: String,
    description: String,
    division_label: Option<String>,
    entries: Vec<LeaderboardEntry>,
    current_user_rank: Option<LeaderboardEntry>,
}

async fn global_page(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
) -> Result<HtmlTemplate<LeaderboardPageTemplate>, AppError> {
    let result = load_global(&state, &user.id).await?;

    Ok(HtmlTemplate(LeaderboardPageTemplate {
        shell: ShellContext::for_dashboard(&user, "/dashboard/leaderboard"),
        heading: "Leaderboard Global".to_string(),
        description: "Top 20 user with the highest points.".to_string(),
        division_label: None,
        entries: result.entries,
        current_user_rank: result.current_user_rank,
    }))
}

async fn division_page(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
) -> Result<Response, AppError> {
    if !check_role(&user, Role::Member) {
        return Ok(Redirect::to("/dashboard/leaderboard").into_response());
    }

    let Some(division) = user.division else {
        return Ok(Redirect::to("/dashboard/leaderboard").into_response());
    };

    let result = load_division(&state, &user.id, division).await?;

    Ok(HtmlTemplate(LeaderboardPageTemplate {
        shell: ShellContext::for_dashboard(&user, "/dashboard/leaderboard/division"),
        heading: format!("Division Leaderboard {}", division.label()),
        description: "Top 15 members with the highest points in your division.".to_string(),
        division_label: Some(division.label().to_string()),
        entries: result.entries,
        current_user_rank: result.current_user_rank,
    })
    .into_response())
}

/// Cached global leaderboard (`global:{user_id}:20`, 30s TTL in `AppState`).
async fn load_global(state: &AppState, user_id: &str) -> Result<LeaderboardResult, AppError> {
    let key = format!("global:{user_id}:{GLOBAL_LIMIT}");
    let pool = state.db.clone();
    let current = user_id.to_string();

    state
        .leaderboard_cache
        .try_get_with(key, async move {
            cerc_db::leaderboard_repo::get_global_leaderboard(
                &pool,
                Some(current.as_str()),
                GLOBAL_LIMIT,
            )
            .await
        })
        .await
        .map_err(|err| AppError::Internal(format!("leaderboard query failed: {err}")))
}

/// Cached division leaderboard (`division:{user_id}:{DIVISION}`, 30s TTL).
async fn load_division(
    state: &AppState,
    user_id: &str,
    division: Division,
) -> Result<LeaderboardResult, AppError> {
    let key = format!("division:{user_id}:{}", division.as_str());
    let pool = state.db.clone();
    let current = user_id.to_string();

    state
        .leaderboard_cache
        .try_get_with(key, async move {
            cerc_db::leaderboard_repo::get_division_leaderboard(
                &pool,
                Some(current.as_str()),
                division,
                DIVISION_LIMIT,
            )
            .await
        })
        .await
        .map_err(|err| AppError::Internal(format!("leaderboard query failed: {err}")))
}
