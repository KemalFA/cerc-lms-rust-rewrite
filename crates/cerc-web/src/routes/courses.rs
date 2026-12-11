use askama::Template;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;

use cerc_db::enrollment_repo::{
    enroll_user_with_prereq, get_course_id_by_slug, get_course_sidebar_data,
    get_enrollment_status, get_lesson_with_lock_check, get_next_lesson_id,
    get_published_course_by_slug, mark_lesson_completed, EnrollOutcome, LessonAccess,
    MarkLessonOutcome, PublishedCourse,
};
use cerc_domain::enums::Role;
use cerc_richtext::{is_content_empty, render_prosemirror_html};

use crate::error::{AppError, HtmlTemplate};
use crate::middleware::auth::VerifiedUser;
use crate::state::AppState;
use crate::view::ShellContext;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/dashboard/courses/{slug}", get(course_detail))
        .route("/dashboard/courses/{slug}/enroll", post(enroll_course))
        .route(
            "/dashboard/courses/{slug}/learn/{lesson_id}",
            get(learn_lesson),
        )
        .route(
            "/dashboard/courses/{slug}/learn/{lesson_id}/complete",
            post(mark_lesson_complete),
        )
}

// ---------------------------------------------------------------------------
// View models
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "courses/detail.html")]
struct CourseDetailTemplate {
    pub shell: ShellContext,
    course_title: String,
    course_slug: String,
    description_html: String,
    small_description: String,
    thumbnail_url: Option<String>,
    division_label: String,
    division_classes: String,
    total_lessons: i64,
    chapters: Vec<CourseChapterView>,
    is_enrolled: bool,
    continue_lesson_id: Option<String>,
    completed: bool,
}

struct CourseChapterView {
    title: String,
    lessons: Vec<CourseLessonView>,
}

struct CourseLessonView {
    title: String,
}

#[derive(Template)]
#[template(path = "courses/learn.html")]
struct LearnTemplate {
    course_title: String,
    course_slug: String,
    lesson_title: String,
    lesson_html: String,
    content_empty: bool,
    current_lesson_id: String,
    total_lessons: i64,
    completed_lessons: i64,
    progress_percentage: i64,
    chapters: Vec<LearnChapterView>,
}

struct LearnChapterView {
    title: String,
    position: i32,
    is_current: bool,
    lessons: Vec<LearnLessonView>,
}

struct LearnLessonView {
    title: String,
    position: i32,
    completed: bool,
    locked: bool,
    active: bool,
    href: String,
}

#[derive(Debug, Deserialize)]
struct CourseQuery {
    completed: Option<String>,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn course_detail(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    Path(slug): Path<String>,
    Query(query): Query<CourseQuery>,
) -> Result<HtmlTemplate<CourseDetailTemplate>, AppError> {
    let Some(course) = get_published_course_by_slug(&state.db, &slug).await? else {
        return Err(AppError::NotFound("Course not found".to_string()));
    };

    let is_enrolled = get_enrollment_status(&state.db, &user.id, &course.id)
        .await?
        .is_some();

    let continue_lesson_id = if is_enrolled {
        get_next_lesson_id(&state.db, &course.id, &user.id).await?
    } else {
        first_lesson_id(&course)
    };

    let description_html = render_prosemirror_html(Some(course.description.as_str()));
    let division = course.division;
    let total_lessons = course.total_lessons;
    let chapters = course
        .chapters
        .iter()
        .map(|chapter| CourseChapterView {
            title: chapter.title.clone(),
            lessons: chapter
                .lessons
                .iter()
                .map(|lesson| CourseLessonView {
                    title: lesson.title.clone(),
                })
                .collect(),
        })
        .collect();

    let current_path = format!("/dashboard/courses/{slug}");
    Ok(HtmlTemplate(CourseDetailTemplate {
        shell: ShellContext::for_dashboard(&user, &current_path),
        course_title: course.title.clone(),
        course_slug: course.slug.clone(),
        description_html,
        small_description: course.small_description.clone(),
        thumbnail_url: course.thumbnail_url.clone(),
        division_label: division.label().to_string(),
        division_classes: division.badge_classes().to_string(),
        total_lessons,
        chapters,
        is_enrolled,
        continue_lesson_id,
        completed: query.completed.as_deref() == Some("1"),
    }))
}

async fn enroll_course(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    Path(slug): Path<String>,
) -> Result<Response, AppError> {
    let is_admin = user.role == Role::Admin;
    let outcome = enroll_user_with_prereq(
        &state.db,
        &user.id,
        &slug,
        user.division,
        is_admin,
        user.selected_curriculum_id.as_deref(),
    )
    .await?;

    match outcome {
        EnrollOutcome::Created | EnrollOutcome::AlreadyEnrolled => {
            Ok(Redirect::to(&format!("/dashboard/courses/{slug}")).into_response())
        }
        EnrollOutcome::CourseNotFound | EnrollOutcome::NotPublished => Err(AppError::NotFound(
            "This course is not available for enrollment.".to_string(),
        )),
        EnrollOutcome::DivisionMismatch => Err(AppError::Forbidden(
            "This course is not available for your division.".to_string(),
        )),
        EnrollOutcome::PrerequisiteNotMet => Err(AppError::Forbidden(
            "You must complete the previous course in your curriculum first.".to_string(),
        )),
    }
}

async fn learn_lesson(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    Path((slug, lesson_id)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let Some(course) = get_course_sidebar_data(&state.db, &slug, &user.id).await? else {
        return Ok(Redirect::to(&format!("/dashboard/courses/{slug}")).into_response());
    };

    let detail = match get_lesson_with_lock_check(&state.db, &slug, &lesson_id, &user.id).await? {
        LessonAccess::Ok(detail) => detail,
        LessonAccess::Locked | LessonAccess::NotEnrolled | LessonAccess::LessonNotInCourse => {
            return Ok(Redirect::to(&format!("/dashboard/courses/{slug}")).into_response());
        }
        LessonAccess::CourseNotFound | LessonAccess::LessonNotFound => {
            return Ok(Redirect::to("/dashboard").into_response());
        }
    };

    let total_lessons = course.total_lessons();
    let completed_lessons = course.completed_lessons();
    let progress_percentage = if total_lessons > 0 {
        ((completed_lessons as f64 / total_lessons as f64) * 100.0).round() as i64
    } else {
        0
    };

    let mut previous_completed = true;
    let mut chapters = Vec::with_capacity(course.chapters.len());
    for chapter in &course.chapters {
        let mut lessons = Vec::with_capacity(chapter.lessons.len());
        for lesson in &chapter.lessons {
            let locked = !previous_completed;
            let active = lesson.id == detail.id;
            lessons.push(LearnLessonView {
                title: lesson.title.clone(),
                position: lesson.position,
                completed: lesson.completed,
                locked,
                active,
                href: format!("/dashboard/courses/{slug}/learn/{}", lesson.id),
            });
            previous_completed = lesson.completed;
        }

        chapters.push(LearnChapterView {
            title: chapter.title.clone(),
            position: chapter.position,
            is_current: chapter.id == detail.chapter_id,
            lessons,
        });
    }

    let lesson_html = render_prosemirror_html(detail.description.as_deref());
    let content_empty = is_content_empty(detail.description.as_deref());

    Ok(HtmlTemplate(LearnTemplate {
        course_title: course.title.clone(),
        course_slug: course.slug.clone(),
        lesson_title: detail.title.clone(),
        lesson_html,
        content_empty,
        current_lesson_id: detail.id.clone(),
        total_lessons,
        completed_lessons,
        progress_percentage,
        chapters,
    })
    .into_response())
}

async fn mark_lesson_complete(
    State(state): State<AppState>,
    VerifiedUser(user): VerifiedUser,
    headers: HeaderMap,
    Path((slug, lesson_id)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let is_htmx = headers
        .get("HX-Request")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("true"));

    let Some(course_id) = get_course_id_by_slug(&state.db, &slug).await? else {
        return Ok(Redirect::to("/dashboard").into_response());
    };

    let outcome = mark_lesson_completed(&state.db, &user.id, &course_id, &lesson_id).await?;

    let (target, completed) = match outcome {
        MarkLessonOutcome::Completed {
            course_completed: true,
            ..
        } => (format!("/dashboard/courses/{slug}?completed=1"), true),
        MarkLessonOutcome::Completed {
            next_lesson_id: Some(next_id),
            ..
        } => (format!("/dashboard/courses/{slug}/learn/{next_id}"), false),
        MarkLessonOutcome::Completed {
            next_lesson_id: None,
            ..
        } => (format!("/dashboard/courses/{slug}"), false),
        MarkLessonOutcome::NotEnrolled | MarkLessonOutcome::LessonNotInCourse => {
            (format!("/dashboard/courses/{slug}"), false)
        }
        MarkLessonOutcome::LessonNotFound => {
            return Err(AppError::NotFound("Lesson not found".to_string()));
        }
    };

    if is_htmx {
        let mut response = StatusCode::NO_CONTENT.into_response();
        let header_value = HeaderValue::from_str(&target)
            .map_err(|_| AppError::Internal("invalid redirect target".to_string()))?;
        let response_headers = response.headers_mut();
        response_headers.insert("HX-Redirect", header_value);
        if completed {
            response_headers.insert("HX-Trigger", HeaderValue::from_static("confetti"));
        }
        Ok(response)
    } else {
        Ok(Redirect::to(&target).into_response())
    }
}

fn first_lesson_id(course: &PublishedCourse) -> Option<String> {
    course
        .chapters
        .first()
        .and_then(|chapter| chapter.lessons.first())
        .map(|lesson| lesson.id.clone())
}
