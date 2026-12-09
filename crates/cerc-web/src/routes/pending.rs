use askama::Template;
use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use cerc_db::auth_repo::{
    assign_user_curriculum, get_active_curricula_by_division, AssignCurriculumOutcome,
    DivisionCurriculumOption,
};
use cerc_domain::enums::{Role, UserStatus};
use cerc_domain::rbac::{
    is_pending_verification, is_rejected_or_archived, needs_curriculum_selection,
};
use chrono::Utc;
use serde::Deserialize;

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::{PendingGateUser, VerifiedUser};
use crate::middleware::rate_limit::check_curriculum_rate_limit;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/waiting-approval", get(waiting_approval_page))
        .route("/rejected", get(rejected_page))
        .route(
            "/select-curriculum",
            get(select_curriculum_page).post(select_curriculum_submit),
        )
}

#[derive(Template)]
#[template(path = "pending/waiting_approval.html")]
struct WaitingApprovalTemplate {
    user_name: String,
    user_email: String,
    user_division: String,
}

#[derive(Template)]
#[template(path = "pending/rejected.html")]
struct RejectedTemplate;

#[derive(Template)]
#[template(path = "pending/select_curriculum.html")]
struct SelectCurriculumTemplate {
    no_division: bool,
    division_label: String,
    curricula: Vec<DivisionCurriculumOption>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SelectCurriculumForm {
    curriculum_id: String,
}

async fn waiting_approval_page(PendingGateUser(user): PendingGateUser) -> Response {
    let now = Utc::now().naive_utc();
    if is_rejected_or_archived(&user, now) {
        return Redirect::to("/rejected").into_response();
    }
    if !is_pending_verification(&user) {
        return Redirect::to("/dashboard").into_response();
    }

    let user_name = if user.name.trim().is_empty() {
        "Pengguna Baru".to_string()
    } else {
        user.name
    };
    let user_email = if user.email.trim().is_empty() {
        "-".to_string()
    } else {
        user.email
    };
    let user_division = user
        .division
        .map(|d| d.as_str().to_string())
        .unwrap_or_else(|| "Belum ditentukan".to_string());

    HtmlTemplate(WaitingApprovalTemplate {
        user_name,
        user_email,
        user_division,
    })
    .into_response()
}

async fn rejected_page(PendingGateUser(user): PendingGateUser) -> Response {
    let now = Utc::now().naive_utc();
    if !is_rejected_or_archived(&user, now) {
        if is_pending_verification(&user) {
            return Redirect::to("/waiting-approval").into_response();
        }
        return Redirect::to("/dashboard").into_response();
    }

    HtmlTemplate(RejectedTemplate).into_response()
}

async fn select_curriculum_page(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
) -> Result<Response, AppError> {
    if matches!(user.role, Role::Admin | Role::Mentor) {
        return Ok(Redirect::to("/admin").into_response());
    }

    if !needs_curriculum_selection(&user) {
        return Ok(Redirect::to("/dashboard").into_response());
    }

    let Some(division) = user.division else {
        return Ok(HtmlTemplate(SelectCurriculumTemplate {
            no_division: true,
            division_label: String::new(),
            curricula: Vec::new(),
            error: None,
        })
        .into_response());
    };

    let curricula = get_active_curricula_by_division(&state.db, division).await?;

    if curricula.len() == 1 && user.status == UserStatus::Verified {
        let target = &curricula[0];
        if let AssignCurriculumOutcome::Assigned =
            assign_user_curriculum(&state.db, &user.id, &target.id, division).await?
        {
            return Ok(Redirect::to("/dashboard").into_response());
        }
    }

    Ok(HtmlTemplate(SelectCurriculumTemplate {
        no_division: false,
        division_label: division.as_str().to_string(),
        curricula,
        error: None,
    })
    .into_response())
}

async fn select_curriculum_submit(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    Form(form): Form<SelectCurriculumForm>,
) -> Result<Response, AppError> {
    if matches!(user.role, Role::Admin | Role::Mentor) {
        return Ok(Redirect::to("/admin").into_response());
    }

    if !needs_curriculum_selection(&user) {
        return Ok(Redirect::to("/dashboard").into_response());
    }

    let Some(division) = user.division else {
        return Ok((
            StatusCode::FORBIDDEN,
            HtmlTemplate(SelectCurriculumTemplate {
                no_division: true,
                division_label: String::new(),
                curricula: Vec::new(),
                error: Some("Your account does not belong to any division.".to_string()),
            }),
        )
            .into_response());
    };

    if let Err(AppError::RateLimited(msg)) = check_curriculum_rate_limit(&user.id) {
        let curricula = get_active_curricula_by_division(&state.db, division).await?;
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            HtmlTemplate(SelectCurriculumTemplate {
                no_division: false,
                division_label: division.as_str().to_string(),
                curricula,
                error: Some(msg),
            }),
        )
            .into_response());
    }

    let curriculum_id = form.curriculum_id.trim();
    if curriculum_id.is_empty() {
        let curricula = get_active_curricula_by_division(&state.db, division).await?;
        return Ok((
            StatusCode::BAD_REQUEST,
            HtmlTemplate(SelectCurriculumTemplate {
                no_division: false,
                division_label: division.as_str().to_string(),
                curricula,
                error: Some("Invalid curriculum ID.".to_string()),
            }),
        )
            .into_response());
    }

    let outcome = assign_user_curriculum(&state.db, &user.id, curriculum_id, division).await?;
    match outcome {
        AssignCurriculumOutcome::Assigned => Ok(Redirect::to("/dashboard").into_response()),
        AssignCurriculumOutcome::CurriculumNotFound => {
            render_select_error(&state, division, StatusCode::NOT_FOUND, "Curriculum not found.".to_string()).await
        }
        AssignCurriculumOutcome::CurriculumInactive => {
            render_select_error(
                &state,
                division,
                StatusCode::BAD_REQUEST,
                "This curriculum is no longer available.".to_string(),
            )
            .await
        }
        AssignCurriculumOutcome::DivisionMismatch {
            curriculum_division,
        } => {
            render_select_error(
                &state,
                division,
                StatusCode::FORBIDDEN,
                format!(
                    "Invalid curriculum. You are in '{}' division but requested a '{}' curriculum.",
                    division.as_str(),
                    curriculum_division.as_str()
                ),
            )
            .await
        }
        AssignCurriculumOutcome::UserNotVerified => {
            render_select_error(
                &state,
                division,
                StatusCode::FORBIDDEN,
                "Your account is not verified yet.".to_string(),
            )
            .await
        }
    }
}

async fn render_select_error(
    state: &AppState,
    division: cerc_domain::enums::Division,
    status: StatusCode,
    message: String,
) -> Result<Response, AppError> {
    let curricula = get_active_curricula_by_division(&state.db, division).await?;
    Ok((
        status,
        HtmlTemplate(SelectCurriculumTemplate {
            no_division: false,
            division_label: division.as_str().to_string(),
            curricula,
            error: Some(message),
        }),
    )
        .into_response())
}
