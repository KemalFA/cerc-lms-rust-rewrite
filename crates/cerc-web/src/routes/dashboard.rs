use askama::Template;
use axum::extract::State;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;

use cerc_db::curriculum_repo::get_learner_timeline;
use cerc_db::enrollment_repo::{
    get_dashboard_stats, get_enrolled_courses, get_recent_submissions,
};
use cerc_domain::enums::{Role, SubmissionStatus};

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::VerifiedUser;
use crate::state::AppState;
use crate::view::ShellContext;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(root_redirect))
        .route("/dashboard", get(dashboard_home))
        .route("/dashboard/curriculum", get(curriculum_roadmap))
}

// ---------------------------------------------------------------------------
// View models
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "dashboard/index.html")]
struct DashboardTemplate {
    pub shell: ShellContext,
    first_name: String,
    total_points: i32,
    completed_courses: i64,
    active_courses: i64,
    total_submissions: i64,
    enrolled_courses: Vec<DashboardCourseView>,
    recent_submissions: Vec<DashboardSubmissionView>,
}

struct DashboardCourseView {
    title: String,
    slug: String,
    small_description: String,
    thumbnail_url: Option<String>,
    progress_percentage: i64,
    completed_lessons: i64,
    total_lessons: i64,
}

struct DashboardSubmissionView {
    title: String,
    course_title: Option<String>,
    date_label: String,
    status_label: String,
    status_class: String,
}

#[derive(Template)]
#[template(path = "dashboard/curriculum.html")]
struct CurriculumTemplate {
    pub shell: ShellContext,
    has_items: bool,
    items: Vec<CurriculumItemView>,
}

struct CurriculumItemView {
    order: i32,
    title: String,
    thumbnail_url: Option<String>,
    total_lessons: i64,
    completed_lessons: i64,
    completed: bool,
    locked: bool,
    status_label: String,
    href: String,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn root_redirect() -> Redirect {
    Redirect::to("/dashboard")
}

async fn dashboard_home(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
) -> Result<HtmlTemplate<DashboardTemplate>, AppError> {
    let is_admin = user.role == Role::Admin;

    let (stats, courses, submissions) = tokio::try_join!(
        get_dashboard_stats(&state.db, &user.id),
        get_enrolled_courses(&state.db, &user.id, user.division, is_admin),
        get_recent_submissions(&state.db, &user.id, 5),
    )?;

    let enrolled_courses = courses
        .into_iter()
        .map(|course| DashboardCourseView {
            title: course.title,
            slug: course.slug,
            small_description: course.small_description,
            thumbnail_url: course.thumbnail_url,
            progress_percentage: course.progress_percentage,
            completed_lessons: course.completed_lessons,
            total_lessons: course.total_lessons,
        })
        .collect();

    let recent_submissions = submissions
        .into_iter()
        .map(|submission| {
            let (status_label, status_class) = match submission.status {
                SubmissionStatus::Pending => (
                    "Menunggu Review".to_string(),
                    "bg-secondary text-secondary-foreground",
                ),
                SubmissionStatus::Reviewed => match submission.score {
                    Some(score) if score >= 70 => (
                        format!("Nilai: {score}"),
                        "bg-emerald-100 text-emerald-700",
                    ),
                    Some(score) => (format!("Nilai: {score}"), "bg-red-100 text-red-700"),
                    None => ("Reviewed".to_string(), "bg-emerald-100 text-emerald-700"),
                },
            };

            DashboardSubmissionView {
                title: submission.title,
                course_title: submission.course_title,
                date_label: submission.created_at.format("%d %b %Y").to_string(),
                status_label,
                status_class: status_class.to_string(),
            }
        })
        .collect();

    Ok(HtmlTemplate(DashboardTemplate {
        shell: ShellContext::for_dashboard(&user, "/dashboard"),
        first_name: user.first_name().to_string(),
        total_points: stats.total_points,
        completed_courses: stats.completed_courses,
        active_courses: stats.active_courses,
        total_submissions: stats.total_submissions,
        enrolled_courses,
        recent_submissions,
    }))
}

async fn curriculum_roadmap(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
) -> Result<Response, AppError> {
    let Some(curriculum_id) = user.selected_curriculum_id.as_deref() else {
        return Ok(Redirect::to("/select-curriculum").into_response());
    };

    let timeline = get_learner_timeline(&state.db, &user.id, curriculum_id).await?;

    let mut items = Vec::with_capacity(timeline.len());
    let mut previous_completed = true;
    for item in timeline {
        let completed = item.completed();
        // The first course is always unlocked; course N needs N-1 completed.
        let locked = !previous_completed;
        let status_label = if completed {
            "Completed".to_string()
        } else {
            format!("{}/{} Lessons", item.completed_lessons, item.total_lessons)
        };

        items.push(CurriculumItemView {
            order: item.order,
            title: item.title,
            thumbnail_url: item.thumbnail_url,
            total_lessons: item.total_lessons,
            completed_lessons: item.completed_lessons,
            completed,
            locked,
            status_label,
            href: format!("/dashboard/courses/{}", item.slug),
        });
        previous_completed = completed;
    }

    let has_items = !items.is_empty();

    Ok(HtmlTemplate(CurriculumTemplate {
        shell: ShellContext::for_dashboard(&user, "/dashboard/curriculum"),
        has_items,
        items,
    })
    .into_response())
}
