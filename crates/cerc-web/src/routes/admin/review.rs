//! Admin/mentor review queue: list submissions and grade them atomically (Slice 2B).

use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;

use cerc_db::submission_repo::{
    grade_submission_atomic, list_review_submissions, GradeOutcome, ReviewSubmissionRow,
    SubmissionLinkView,
};
use cerc_domain::enums::{Role, SubmissionStatus, SubmissionType};
use cerc_domain::models::PageMeta;

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::MentorUser;
use crate::state::AppState;
use crate::view::ShellContext;

const PAGE_LIMIT: i64 = 10;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/review", get(review_page))
        .route("/review/{id}/grade", post(grade_submission))
}

// ---------------------------------------------------------------------------
// View models
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "admin/review.html")]
struct ReviewPageTemplate {
    pub shell: ShellContext,
    submissions: Vec<ReviewRowView>,
    meta: PageMeta,
    status_filter: String,
    sort: String,
    graded: bool,
    error: Option<String>,
    has_prev: bool,
    has_next: bool,
    prev_page: i64,
    next_page: i64,
}

struct ReviewRowView {
    id: String,
    title: String,
    description: Option<String>,
    type_label: String,
    type_class: String,
    status_label: String,
    status_class: String,
    is_pending: bool,
    score: Option<i32>,
    feedback: Option<String>,
    date_label: String,
    division_label: String,
    division_classes: String,
    student_name: String,
    student_email: String,
    student_nim: Option<String>,
    student_generation: Option<i32>,
    course_title: Option<String>,
    reviewer_name: Option<String>,
    links: Vec<SubmissionLinkView>,
}

#[derive(Debug, Deserialize)]
struct ReviewQuery {
    page: Option<i64>,
    status: Option<String>,
    sort: Option<String>,
    graded: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GradeForm {
    score: Option<i32>,
    feedback: Option<String>,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn review_page(
    State(state): State<AppState>,
    MentorUser(user): MentorUser,
    Query(query): Query<ReviewQuery>,
) -> Result<Response, AppError> {
    let page = query.page.unwrap_or(1).max(1);

    let status_raw = query.status.unwrap_or_default().trim().to_ascii_uppercase();
    let (status_filter, status_enum) = match status_raw.as_str() {
        "PENDING" => ("PENDING".to_string(), Some(SubmissionStatus::Pending)),
        "REVIEWED" => ("REVIEWED".to_string(), Some(SubmissionStatus::Reviewed)),
        _ => ("ALL".to_string(), None),
    };

    let sort_raw = query.sort.unwrap_or_default().trim().to_ascii_lowercase();
    let sort = if sort_raw == "asc" { "asc" } else { "desc" }.to_string();
    let sort_desc = sort == "desc";

    let is_admin = user.role == Role::Admin;
    let (rows, meta) = list_review_submissions(
        &state.db,
        &user.id,
        is_admin,
        user.division,
        page,
        PAGE_LIMIT,
        status_enum,
        sort_desc,
    )
    .await?;

    let submissions: Vec<ReviewRowView> = rows.into_iter().map(map_review_row).collect();

    Ok(HtmlTemplate(ReviewPageTemplate {
        shell: ShellContext::for_admin(&user, "/admin/review"),
        submissions,
        meta,
        status_filter,
        sort,
        graded: query.graded.as_deref() == Some("1"),
        error: query.error.filter(|message| !message.trim().is_empty()),
        has_prev: meta.page > 1,
        has_next: meta.page < meta.total_pages,
        prev_page: (meta.page - 1).max(1),
        next_page: meta.page + 1,
    })
    .into_response())
}

async fn grade_submission(
    State(state): State<AppState>,
    MentorUser(user): MentorUser,
    Path(submission_id): Path<String>,
    headers: HeaderMap,
    Form(form): Form<GradeForm>,
) -> Result<Response, AppError> {
    let Some(score) = form.score else {
        return Ok(redirect_error(
            "/admin/review",
            "Skor wajib diisi dengan angka 0 sampai 100.",
        ));
    };
    if !(0..=100).contains(&score) {
        return Ok(redirect_error(
            "/admin/review",
            "Skor harus berada di antara 0 dan 100.",
        ));
    }

    let feedback = form.feedback.unwrap_or_default().trim().to_string();
    if feedback.is_empty() {
        return Ok(redirect_error("/admin/review", "Feedback wajib diisi."));
    }
    if feedback.chars().count() > 2000 {
        return Ok(redirect_error(
            "/admin/review",
            "Feedback maksimal 2000 karakter.",
        ));
    }

    let outcome = grade_submission_atomic(
        &state.db,
        &submission_id,
        &user.id,
        user.role == Role::Admin,
        user.division,
        score,
        &feedback,
    )
    .await?;

    match outcome {
        GradeOutcome::Graded { .. } => {
            state.invalidate_leaderboard();

            if is_htmx(&headers) {
                let mut response = StatusCode::NO_CONTENT.into_response();
                response.headers_mut().insert(
                    "HX-Redirect",
                    HeaderValue::from_static("/admin/review?graded=1"),
                );
                Ok(response)
            } else {
                Ok(Redirect::to("/admin/review?graded=1").into_response())
            }
        }
        GradeOutcome::NotFound => Err(AppError::NotFound(
            "Submission tidak ditemukan.".to_string(),
        )),
        GradeOutcome::AlreadyReviewed => Err(AppError::Conflict(
            "Submission ini sudah direview.".to_string(),
        )),
        GradeOutcome::Forbidden => Err(AppError::Conflict(
            "Anda tidak memiliki akses untuk mereview submission ini.".to_string(),
        )),
    }
}

// ---------------------------------------------------------------------------
// Mapping / helpers
// ---------------------------------------------------------------------------

fn map_review_row(row: ReviewSubmissionRow) -> ReviewRowView {
    let (status_label, status_class, is_pending) = match row.status {
        SubmissionStatus::Pending => (
            "Pending".to_string(),
            "bg-amber-100 text-amber-700 border-amber-200".to_string(),
            true,
        ),
        SubmissionStatus::Reviewed => (
            "Reviewed".to_string(),
            "bg-emerald-100 text-emerald-700 border-emerald-200".to_string(),
            false,
        ),
    };

    let (type_label, type_class) = match row.submission_type {
        SubmissionType::Task => (
            "TASK".to_string(),
            "bg-primary/10 text-primary border-primary/20".to_string(),
        ),
        SubmissionType::Project => (
            "PROJECT".to_string(),
            "bg-secondary text-secondary-foreground border-border".to_string(),
        ),
    };

    ReviewRowView {
        id: row.id,
        title: row.title,
        description: row.description,
        type_label,
        type_class,
        status_label,
        status_class,
        is_pending,
        score: row.score,
        feedback: row.feedback,
        date_label: row.created_at.format("%d %b %Y").to_string(),
        division_label: row.division.label().to_string(),
        division_classes: row.division.badge_classes().to_string(),
        student_name: row.student_name,
        student_email: row.student_email,
        student_nim: row.student_nim,
        student_generation: row.student_generation,
        course_title: row.course_title,
        reviewer_name: row.reviewer_name,
        links: row.links,
    }
}

fn redirect_error(path: &str, message: &str) -> Response {
    Redirect::to(&format!("{path}?error={}", encode_query_component(message))).into_response()
}

fn is_htmx(headers: &HeaderMap) -> bool {
    headers
        .get("HX-Request")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

/// Minimal percent-encoding for query values (no new dependencies).
fn encode_query_component(input: &str) -> String {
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
