//! Learner submissions: list own submissions and create new ones (Slice 2B).

use askama::Template;
use axum::extract::{Form, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

use cerc_db::submission_repo::{
    create_submission, list_enrolled_course_options, list_user_submissions, CourseOption,
    CreateSubmissionOutcome, NewSubmission, NewSubmissionLink, SubmissionLinkView,
    UserSubmissionRow,
};
use cerc_domain::enums::SubmissionStatus;
use cerc_domain::models::PageMeta;

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::VerifiedUser;
use crate::state::AppState;
use crate::view::ShellContext;

const PAGE_LIMIT: i64 = 10;

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/dashboard/submission",
        get(submission_page).post(create_submission_form),
    )
}

// ---------------------------------------------------------------------------
// View models
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "dashboard/submission.html")]
struct SubmissionPageTemplate {
    pub shell: ShellContext,
    submissions: Vec<SubmissionRowView>,
    meta: PageMeta,
    enrolled_courses: Vec<CourseOption>,
    created: bool,
    error: Option<String>,
    has_prev: bool,
    has_next: bool,
    prev_page: i64,
    next_page: i64,
}

struct SubmissionRowView {
    id: String,
    title: String,
    description: Option<String>,
    type_label: String,
    type_class: String,
    status_label: String,
    status_class: String,
    score: Option<i32>,
    feedback: Option<String>,
    date_label: String,
    course_title: Option<String>,
    reviewer_name: Option<String>,
    links: Vec<SubmissionLinkView>,
}

#[derive(Debug, Deserialize)]
struct SubmissionPageQuery {
    page: Option<i64>,
    created: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateSubmissionForm {
    title: String,
    description: Option<String>,
    #[serde(rename = "type")]
    submission_type: String,
    course_id: Option<String>,
    links: String,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn submission_page(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    Query(query): Query<SubmissionPageQuery>,
) -> Result<Response, AppError> {
    let page = query.page.unwrap_or(1).max(1);
    let (rows, meta) = list_user_submissions(&state.db, &user.id, page, PAGE_LIMIT).await?;
    let enrolled_courses = list_enrolled_course_options(&state.db, &user.id).await?;

    let submissions: Vec<SubmissionRowView> = rows.into_iter().map(map_submission_row).collect();

    Ok(HtmlTemplate(SubmissionPageTemplate {
        shell: ShellContext::for_dashboard(&user, "/dashboard/submission"),
        submissions,
        meta,
        enrolled_courses,
        created: query.created.as_deref() == Some("1"),
        error: query.error.filter(|message| !message.trim().is_empty()),
        has_prev: meta.page > 1,
        has_next: meta.page < meta.total_pages,
        prev_page: (meta.page - 1).max(1),
        next_page: meta.page + 1,
    })
    .into_response())
}

async fn create_submission_form(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    Form(form): Form<CreateSubmissionForm>,
) -> Result<Response, AppError> {
    let Some(division) = user.division else {
        return Ok(redirect_error(
            "/dashboard/submission",
            "Akun Anda tidak terdaftar pada divisi manapun.",
        ));
    };

    let title = form.title.trim().to_string();
    if title.is_empty() || title.chars().count() > 200 {
        return Ok(redirect_error(
            "/dashboard/submission",
            "Judul wajib diisi dan maksimal 200 karakter.",
        ));
    }

    let description = form
        .description
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let Some(description) = description.as_deref() {
        if description.chars().count() > 1000 {
            return Ok(redirect_error(
                "/dashboard/submission",
                "Deskripsi maksimal 1000 karakter.",
            ));
        }
    }

    let submission_type = match form.submission_type.trim().to_ascii_uppercase().as_str() {
        "TASK" => cerc_domain::enums::SubmissionType::Task,
        "PROJECT" => cerc_domain::enums::SubmissionType::Project,
        _ => {
            return Ok(redirect_error(
                "/dashboard/submission",
                "Tipe submission harus TASK atau PROJECT.",
            ))
        }
    };

    let links = match parse_links(&form.links) {
        Ok(links) => links,
        Err(message) => return Ok(redirect_error("/dashboard/submission", &message)),
    };

    let course_id = form
        .course_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    let outcome = create_submission(
        &state.db,
        NewSubmission {
            user_id: user.id.clone(),
            division,
            title,
            description,
            submission_type,
            course_id,
            links,
        },
    )
    .await?;

    match outcome {
        CreateSubmissionOutcome::Created(_) => {
            Ok(Redirect::to("/dashboard/submission?created=1").into_response())
        }
        CreateSubmissionOutcome::TaskRequiresCourse => Ok(redirect_error(
            "/dashboard/submission",
            "Course wajib dipilih untuk submission bertipe Task.",
        )),
        CreateSubmissionOutcome::NotActivelyEnrolled => Ok(redirect_error(
            "/dashboard/submission",
            "Anda harus terdaftar aktif pada course ini untuk membuat submission.",
        )),
        CreateSubmissionOutcome::InvalidLinks => Ok(redirect_error(
            "/dashboard/submission",
            "Link tidak valid. Gunakan 1 sampai 10 link dengan format Label | URL.",
        )),
    }
}

// ---------------------------------------------------------------------------
// Mapping / helpers
// ---------------------------------------------------------------------------

fn map_submission_row(row: UserSubmissionRow) -> SubmissionRowView {
    let (status_label, status_class) = match row.status {
        SubmissionStatus::Pending => (
            "Pending".to_string(),
            "bg-amber-100 text-amber-700 border-amber-200",
        ),
        SubmissionStatus::Reviewed => (
            "Reviewed".to_string(),
            "bg-emerald-100 text-emerald-700 border-emerald-200",
        ),
    };

    let (type_label, type_class) = match row.submission_type {
        cerc_domain::enums::SubmissionType::Task => (
            "TASK".to_string(),
            "bg-primary/10 text-primary border-primary/20",
        ),
        cerc_domain::enums::SubmissionType::Project => (
            "PROJECT".to_string(),
            "bg-secondary text-secondary-foreground border-border",
        ),
    };

    SubmissionRowView {
        id: row.id,
        title: row.title,
        description: row.description,
        type_label,
        type_class: type_class.to_string(),
        status_label,
        status_class: status_class.to_string(),
        score: row.score,
        feedback: row.feedback,
        date_label: row.created_at.format("%d %b %Y").to_string(),
        course_title: row.course_title,
        reviewer_name: row.reviewer_name,
        links: row.links,
    }
}

/// Parses the single `links` textarea: one `Label | URL` pair per non-empty line.
fn parse_links(raw: &str) -> Result<Vec<NewSubmissionLink>, String> {
    let mut links = Vec::new();

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let Some((label, url)) = line.split_once('|') else {
            return Err("Format link tidak valid. Gunakan satu baris: Label | URL.".to_string());
        };

        let label = label.trim();
        let url = url.trim();

        if label.is_empty() || label.chars().count() > 100 {
            return Err("Label link wajib diisi dan maksimal 100 karakter.".to_string());
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("URL link harus diawali http:// atau https://.".to_string());
        }

        links.push(NewSubmissionLink {
            label: label.to_string(),
            url: url.to_string(),
        });

        if links.len() > 10 {
            return Err("Maksimal 10 link per submission.".to_string());
        }
    }

    if links.is_empty() {
        return Err("Minimal satu link wajib diisi.".to_string());
    }

    Ok(links)
}

fn redirect_error(path: &str, message: &str) -> Response {
    Redirect::to(&format!("{path}?error={}", encode_query_component(message))).into_response()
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
