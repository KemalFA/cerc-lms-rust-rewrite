//! Admin/Mentor leaderboards: global top 20 and per-division top 15 with
//! HTMX-powered division tabs for admins.

use askama::Template;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

use cerc_domain::enums::{Division, Role};
use cerc_domain::models::{LeaderboardEntry, LeaderboardResult};

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::MentorUser;
use crate::state::AppState;
use crate::view::ShellContext;

const GLOBAL_LIMIT: i64 = 20;
const DIVISION_LIMIT: i64 = 15;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/leaderboard", get(global_page))
        .route("/leaderboard/division", get(division_page))
}

#[derive(Debug, Clone)]
struct DivisionTab {
    value: &'static str,
    label: &'static str,
    active: bool,
}

#[derive(Template)]
#[template(path = "admin/leaderboard.html")]
struct AdminLeaderboardPageTemplate {
    shell: ShellContext,
    heading: String,
    description: String,
    is_division_mode: bool,
    entries: Vec<LeaderboardEntry>,
    current_user_rank: Option<LeaderboardEntry>,
    is_admin: bool,
    divisions: Vec<DivisionTab>,
}

/// HTMX fragment swapped into `#division-leaderboard` (with an OOB tab update).
#[derive(Template)]
#[template(path = "partials/leaderboard/division_content.html")]
struct DivisionContentTemplate {
    entries: Vec<LeaderboardEntry>,
    current_user_rank: Option<LeaderboardEntry>,
    is_admin: bool,
    divisions: Vec<DivisionTab>,
}

#[derive(Debug, Deserialize)]
struct DivisionQuery {
    division: Option<String>,
}

async fn global_page(
    State(state): State<AppState>,
    MentorUser(user): MentorUser,
) -> Result<HtmlTemplate<AdminLeaderboardPageTemplate>, AppError> {
    let result = load_global(&state, &user.id).await?;

    Ok(HtmlTemplate(AdminLeaderboardPageTemplate {
        shell: ShellContext::for_admin(&user, "/admin/leaderboard"),
        heading: "Leaderboard Global".to_string(),
        description: "Top 20 user dengan poin tertinggi.".to_string(),
        is_division_mode: false,
        entries: result.entries,
        current_user_rank: result.current_user_rank,
        is_admin: user.role == Role::Admin,
        divisions: division_tabs(Division::Software),
    }))
}

async fn division_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DivisionQuery>,
    MentorUser(user): MentorUser,
) -> Result<Response, AppError> {
    let is_admin = user.role == Role::Admin;
    let division = if is_admin {
        parse_division(query.division.as_deref())
    } else {
        // Mentors are locked to their own division; fall back to SOFTWARE for
        // display only when the account has no division assigned.
        user.division.unwrap_or(Division::Software)
    };

    let result = load_division(&state, &user.id, division).await?;
    let divisions = division_tabs(division);

    if is_htmx(&headers) {
        return Ok(HtmlTemplate(DivisionContentTemplate {
            entries: result.entries,
            current_user_rank: result.current_user_rank,
            is_admin,
            divisions,
        })
        .into_response());
    }

    Ok(HtmlTemplate(AdminLeaderboardPageTemplate {
        shell: ShellContext::for_admin(&user, "/admin/leaderboard/division"),
        heading: "Division Leaderboard".to_string(),
        description: format!("Top 15 members in {}.", division.label()),
        is_division_mode: true,
        entries: result.entries,
        current_user_rank: result.current_user_rank,
        is_admin,
        divisions,
    })
    .into_response())
}

fn parse_division(raw: Option<&str>) -> Division {
    raw.map(|value| value.trim().to_ascii_uppercase())
        .and_then(|value| value.parse::<Division>().ok())
        .unwrap_or(Division::Software)
}

fn division_tabs(current: Division) -> Vec<DivisionTab> {
    Division::ALL
        .iter()
        .map(|division| DivisionTab {
            value: division.as_str(),
            label: short_label(*division),
            active: *division == current,
        })
        .collect()
}

fn short_label(division: Division) -> &'static str {
    match division {
        Division::Software => "Software",
        Division::Embedded => "Embedded",
        Division::Multimedia => "Multimedia",
        Division::Networking => "Networking",
    }
}

fn is_htmx(headers: &HeaderMap) -> bool {
    headers
        .get("HX-Request")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("true"))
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
