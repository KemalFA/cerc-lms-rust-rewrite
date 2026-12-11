//! Learner dashboard, enrollment, course detail and sequential lesson queries (Slice 2A).

use chrono::NaiveDateTime;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use cerc_domain::enums::{Division, SubmissionStatus};

use crate::curriculum_repo::s3_file_url;
use crate::types::{
    DbCourseStatus, DbCurriculumCourseType, DbCurriculumStatus, DbDivision, DbEnrollmentStatus,
    DbSubmissionStatus,
};

// ---------------------------------------------------------------------------
// Dashboard
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct DashboardStats {
    pub total_points: i32,
    pub completed_courses: i64,
    pub active_courses: i64,
    pub total_submissions: i64,
}

/// Aggregates the four learner dashboard stat cards in a single round trip.
pub async fn get_dashboard_stats(
    pool: &PgPool,
    user_id: &str,
) -> Result<DashboardStats, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT
            (SELECT COALESCE("totalPoints", 0) FROM "user" WHERE id = $1) AS total_points,
            (SELECT COUNT(*) FROM "Enrollment"
                WHERE "userId" = $1 AND "completedAt" IS NOT NULL) AS completed_courses,
            (SELECT COUNT(*) FROM "Enrollment"
                WHERE "userId" = $1 AND status = $2 AND "completedAt" IS NULL) AS active_courses,
            (SELECT COUNT(*) FROM "Submission" WHERE "userId" = $1) AS total_submissions
        "#,
    )
    .bind(user_id)
    .bind(DbEnrollmentStatus::Active)
    .fetch_one(pool)
    .await?;

    Ok(DashboardStats {
        total_points: row
            .try_get::<Option<i32>, _>("total_points")?
            .unwrap_or(0),
        completed_courses: row.try_get("completed_courses")?,
        active_courses: row.try_get("active_courses")?,
        total_submissions: row.try_get("total_submissions")?,
    })
}

#[derive(Debug, Clone)]
pub struct EnrolledCourse {
    pub course_id: String,
    pub title: String,
    pub slug: String,
    pub small_description: String,
    pub file_key: String,
    pub thumbnail_url: Option<String>,
    pub total_lessons: i64,
    pub completed_lessons: i64,
    pub progress_percentage: i64,
    pub completed_at: Option<NaiveDateTime>,
}

/// Active enrollments for the learner, scoped to their division unless admin.
pub async fn get_enrolled_courses(
    pool: &PgPool,
    user_id: &str,
    division: Option<Division>,
    is_admin: bool,
) -> Result<Vec<EnrolledCourse>, sqlx::Error> {
    if !is_admin && division.is_none() {
        return Ok(Vec::new());
    }

    const SELECT_BASE: &str = r#"
        SELECT
            c.id AS course_id,
            c.title AS title,
            c.slug AS slug,
            c."smallDescription" AS small_description,
            c."fileKey" AS file_key,
            e."completedAt" AS completed_at,
            (
                SELECT COUNT(*)
                FROM "Lesson" l
                JOIN "Chapter" ch ON l."chapterId" = ch.id
                WHERE ch."courseId" = c.id
            ) AS total_lessons,
            (
                SELECT COUNT(*)
                FROM "LessonProgress" lp
                JOIN "Lesson" l ON lp."lessonId" = l.id
                JOIN "Chapter" ch ON l."chapterId" = ch.id
                WHERE ch."courseId" = c.id
                  AND lp."userId" = $1
                  AND lp.completed = TRUE
            ) AS completed_lessons
        FROM "Enrollment" e
        JOIN "Course" c ON c.id = e."courseId"
        WHERE e."userId" = $1 AND e.status = $2
    "#;

    let rows = if is_admin {
        let sql = format!("{SELECT_BASE} ORDER BY e.\"createdAt\" DESC");
        sqlx::query(&sql)
            .bind(user_id)
            .bind(DbEnrollmentStatus::Active)
            .fetch_all(pool)
            .await?
    } else {
        let sql = format!("{SELECT_BASE} AND c.division = $3 ORDER BY e.\"createdAt\" DESC");
        sqlx::query(&sql)
            .bind(user_id)
            .bind(DbEnrollmentStatus::Active)
            .bind(DbDivision::from(division.unwrap_or(Division::Software)))
            .fetch_all(pool)
            .await?
    };

    Ok(rows.iter().map(map_enrolled_course_row).collect::<Result<Vec<_>, _>>()?)
}

fn map_enrolled_course_row(row: &PgRow) -> Result<EnrolledCourse, sqlx::Error> {
    let file_key: String = row.try_get("file_key")?;
    let total_lessons: i64 = row.try_get("total_lessons")?;
    let completed_lessons: i64 = row.try_get("completed_lessons")?;

    Ok(EnrolledCourse {
        course_id: row.try_get("course_id")?,
        title: row.try_get("title")?,
        slug: row.try_get("slug")?,
        small_description: row.try_get("small_description")?,
        thumbnail_url: s3_file_url(&file_key),
        file_key,
        total_lessons,
        completed_lessons,
        progress_percentage: progress_percentage(completed_lessons, total_lessons),
        completed_at: row.try_get("completed_at")?,
    })
}

#[derive(Debug, Clone)]
pub struct RecentSubmission {
    pub id: String,
    pub title: String,
    pub status: SubmissionStatus,
    pub score: Option<i32>,
    pub created_at: NaiveDateTime,
    pub course_title: Option<String>,
    pub course_slug: Option<String>,
}

/// Latest submissions for the dashboard activity feed.
pub async fn get_recent_submissions(
    pool: &PgPool,
    user_id: &str,
    limit: i64,
) -> Result<Vec<RecentSubmission>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            s.id AS id,
            s.title AS title,
            s.status AS status,
            s.score AS score,
            s."createdAt" AS created_at,
            c.title AS course_title,
            c.slug AS course_slug
        FROM "Submission" s
        LEFT JOIN "Course" c ON c.id = s."courseId"
        WHERE s."userId" = $1
        ORDER BY s."createdAt" DESC
        LIMIT $2
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let status: DbSubmissionStatus = row.try_get("status")?;
        out.push(RecentSubmission {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            status: SubmissionStatus::from(status),
            score: row.try_get("score")?,
            created_at: row.try_get("created_at")?,
            course_title: row.try_get("course_title")?,
            course_slug: row.try_get("course_slug")?,
        });
    }

    Ok(out)
}

// ---------------------------------------------------------------------------
// Course detail
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct CourseLessonSummary {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct CourseChapter {
    pub id: String,
    pub title: String,
    pub lessons: Vec<CourseLessonSummary>,
}

#[derive(Debug, Clone)]
pub struct PublishedCourse {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub description: String,
    pub small_description: String,
    pub file_key: String,
    pub thumbnail_url: Option<String>,
    pub division: Division,
    pub chapters: Vec<CourseChapter>,
    pub total_lessons: i64,
}

/// Loads a published course with ordered chapters and lessons.
pub async fn get_published_course_by_slug(
    pool: &PgPool,
    slug: &str,
) -> Result<Option<PublishedCourse>, sqlx::Error> {
    let course_row = sqlx::query(
        r#"
        SELECT id, title, slug, description, "smallDescription" AS small_description,
               "fileKey" AS file_key, division
        FROM "Course"
        WHERE slug = $1 AND status = $2
        LIMIT 1
        "#,
    )
    .bind(slug)
    .bind(DbCourseStatus::Published)
    .fetch_optional(pool)
    .await?;

    let Some(course_row) = course_row else {
        return Ok(None);
    };

    let course_id: String = course_row.try_get("id")?;
    let file_key: String = course_row.try_get("file_key")?;
    let division: DbDivision = course_row.try_get("division")?;

    let lesson_rows = sqlx::query(
        r#"
        SELECT
            ch.id AS chapter_id,
            ch.title AS chapter_title,
            ch.position AS chapter_position,
            l.id AS lesson_id,
            l.title AS lesson_title,
            l.position AS lesson_position
        FROM "Chapter" ch
        LEFT JOIN "Lesson" l ON l."chapterId" = ch.id
        WHERE ch."courseId" = $1
        ORDER BY ch.position ASC, l.position ASC
        "#,
    )
    .bind(&course_id)
    .fetch_all(pool)
    .await?;

    let mut chapters: Vec<CourseChapter> = Vec::new();
    for row in lesson_rows {
        let chapter_id: String = row.try_get("chapter_id")?;
        let index = match chapters.iter().position(|c| c.id == chapter_id) {
            Some(idx) => idx,
            None => {
                chapters.push(CourseChapter {
                    id: chapter_id.clone(),
                    title: row.try_get("chapter_title")?,
                    lessons: Vec::new(),
                });
                chapters.len() - 1
            }
        };

        if let Some(lesson_id) = row.try_get::<Option<String>, _>("lesson_id")? {
            chapters[index].lessons.push(CourseLessonSummary {
                id: lesson_id,
                title: row.try_get("lesson_title")?,
            });
        }
    }

    // Mirror the Next.js detail query, which hides chapters without lessons.
    chapters.retain(|chapter| !chapter.lessons.is_empty());
    let total_lessons: i64 = chapters.iter().map(|c| c.lessons.len() as i64).sum();

    Ok(Some(PublishedCourse {
        id: course_id,
        title: course_row.try_get("title")?,
        slug: course_row.try_get("slug")?,
        description: course_row.try_get("description")?,
        small_description: course_row.try_get("small_description")?,
        thumbnail_url: s3_file_url(&file_key),
        file_key,
        division: Division::from(division),
        chapters,
        total_lessons,
    }))
}

/// Returns the learner's enrollment status for a course, if any.
pub async fn get_enrollment_status(
    pool: &PgPool,
    user_id: &str,
    course_id: &str,
) -> Result<Option<cerc_domain::enums::EnrollmentStatus>, sqlx::Error> {
    let row = sqlx::query_scalar::<_, DbEnrollmentStatus>(
        r#"SELECT status FROM "Enrollment" WHERE "userId" = $1 AND "courseId" = $2 LIMIT 1"#,
    )
    .bind(user_id)
    .bind(course_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(cerc_domain::enums::EnrollmentStatus::from))
}

/// Resolves a course id from its slug.
pub async fn get_course_id_by_slug(
    pool: &PgPool,
    slug: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(r#"SELECT id FROM "Course" WHERE slug = $1 LIMIT 1"#)
        .bind(slug)
        .fetch_optional(pool)
        .await
}

/// First incomplete lesson in position order, or the first lesson when all are done.
pub async fn get_next_lesson_id(
    pool: &PgPool,
    course_id: &str,
    user_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT l.id AS lesson_id, COALESCE(lp.completed, FALSE) AS completed
        FROM "Lesson" l
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        LEFT JOIN "LessonProgress" lp ON lp."lessonId" = l.id AND lp."userId" = $2
        WHERE ch."courseId" = $1
        ORDER BY ch.position ASC, l.position ASC
        "#,
    )
    .bind(course_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut first: Option<String> = None;
    for row in rows {
        let lesson_id: String = row.try_get("lesson_id")?;
        let completed: bool = row.try_get("completed")?;
        if first.is_none() {
            first = Some(lesson_id.clone());
        }
        if !completed {
            return Ok(Some(lesson_id));
        }
    }

    Ok(first)
}

// ---------------------------------------------------------------------------
// Enrollment with curriculum prerequisite
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnrollOutcome {
    Created,
    AlreadyEnrolled,
    CourseNotFound,
    NotPublished,
    DivisionMismatch,
    PrerequisiteNotMet,
}

/// Enrolls a user in a published course, enforcing division access and the
/// sequential `CORE` curriculum prerequisite (fixing the Next.js arbitrary
/// curriculum lookup).
pub async fn enroll_user_with_prereq(
    pool: &PgPool,
    user_id: &str,
    course_slug: &str,
    user_division: Option<Division>,
    is_admin: bool,
    selected_curriculum_id: Option<&str>,
) -> Result<EnrollOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let course_row = sqlx::query(
        r#"SELECT id, status, division FROM "Course" WHERE slug = $1 LIMIT 1"#,
    )
    .bind(course_slug)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(course_row) = course_row else {
        return Ok(EnrollOutcome::CourseNotFound);
    };

    let course_id: String = course_row.try_get("id")?;
    let status: DbCourseStatus = course_row.try_get("status")?;
    if status != DbCourseStatus::Published {
        return Ok(EnrollOutcome::NotPublished);
    }

    let course_division = Division::from(course_row.try_get::<DbDivision, _>("division")?);
    if !is_admin {
        match user_division {
            None => return Ok(EnrollOutcome::DivisionMismatch),
            Some(division) if division != course_division => {
                return Ok(EnrollOutcome::DivisionMismatch)
            }
            Some(_) => {}
        }
    }

    let existing: Option<String> = sqlx::query_scalar(
        r#"SELECT id FROM "Enrollment" WHERE "userId" = $1 AND "courseId" = $2 LIMIT 1"#,
    )
    .bind(user_id)
    .bind(&course_id)
    .fetch_optional(&mut *tx)
    .await?;

    if existing.is_some() {
        return Ok(EnrollOutcome::AlreadyEnrolled);
    }

    if let Some(curriculum_id) = selected_curriculum_id {
        let target_order: Option<Option<i32>> = sqlx::query_scalar(
            r#"
            SELECT cc."order"
            FROM "CurriculumCourse" cc
            JOIN "Curriculum" cur ON cur.id = cc."curriculumId"
            WHERE cc."curriculumId" = $1
              AND cc."courseId" = $2
              AND cc.type = $3
              AND cur.status = $4
            LIMIT 1
            "#,
        )
        .bind(curriculum_id)
        .bind(&course_id)
        .bind(DbCurriculumCourseType::Core)
        .bind(DbCurriculumStatus::Active)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(Some(order)) = target_order {
            if order > 1 {
                let previous_course: Option<String> = sqlx::query_scalar(
                    r#"
                    SELECT cc."courseId"
                    FROM "CurriculumCourse" cc
                    WHERE cc."curriculumId" = $1
                      AND cc.type = $2
                      AND cc."order" = $3
                    LIMIT 1
                    "#,
                )
                .bind(curriculum_id)
                .bind(DbCurriculumCourseType::Core)
                .bind(order - 1)
                .fetch_optional(&mut *tx)
                .await?;

                if let Some(previous_course_id) = previous_course {
                    let previous_completed: Option<String> = sqlx::query_scalar(
                        r#"
                        SELECT id FROM "Enrollment"
                        WHERE "userId" = $1 AND "courseId" = $2 AND "completedAt" IS NOT NULL
                        LIMIT 1
                        "#,
                    )
                    .bind(user_id)
                    .bind(&previous_course_id)
                    .fetch_optional(&mut *tx)
                    .await?;

                    if previous_completed.is_none() {
                        return Ok(EnrollOutcome::PrerequisiteNotMet);
                    }
                }
            }
        }
    }

    let enrollment_id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO "Enrollment" ("id", "status", "createdAt", "updatedAt", "courseId", "userId")
        VALUES ($1, $2, NOW(), NOW(), $3, $4)
        "#,
    )
    .bind(enrollment_id)
    .bind(DbEnrollmentStatus::Active)
    .bind(&course_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(EnrollOutcome::Created)
}

// ---------------------------------------------------------------------------
// Learn viewer (sidebar + locking)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LearnLesson {
    pub id: String,
    pub title: String,
    pub position: i32,
    pub description: Option<String>,
    pub completed: bool,
}

#[derive(Debug, Clone)]
pub struct LearnChapter {
    pub id: String,
    pub title: String,
    pub position: i32,
    pub lessons: Vec<LearnLesson>,
}

#[derive(Debug, Clone)]
pub struct LearnCourse {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub division: Division,
    pub small_description: String,
    pub chapters: Vec<LearnChapter>,
}

impl LearnCourse {
    pub fn total_lessons(&self) -> i64 {
        self.chapters.iter().map(|c| c.lessons.len() as i64).sum()
    }

    pub fn completed_lessons(&self) -> i64 {
        self.chapters
            .iter()
            .flat_map(|c| c.lessons.iter())
            .filter(|l| l.completed)
            .count() as i64
    }
}

/// Loads the learner course sidebar, requiring an ACTIVE enrollment.
pub async fn get_course_sidebar_data(
    pool: &PgPool,
    slug: &str,
    user_id: &str,
) -> Result<Option<LearnCourse>, sqlx::Error> {
    let course_row = sqlx::query(
        r#"
        SELECT c.id, c.title, c.slug, c.division, c."smallDescription" AS small_description,
               e.status AS enrollment_status
        FROM "Course" c
        JOIN "Enrollment" e ON e."courseId" = c.id
        WHERE c.slug = $1 AND e."userId" = $2
        LIMIT 1
        "#,
    )
    .bind(slug)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(course_row) = course_row else {
        return Ok(None);
    };

    let enrollment_status: DbEnrollmentStatus = course_row.try_get("enrollment_status")?;
    if enrollment_status != DbEnrollmentStatus::Active {
        return Ok(None);
    }

    let course_id: String = course_row.try_get("id")?;
    let division: DbDivision = course_row.try_get("division")?;

    let lesson_rows = sqlx::query(
        r#"
        SELECT
            ch.id AS chapter_id,
            ch.title AS chapter_title,
            ch.position AS chapter_position,
            l.id AS lesson_id,
            l.title AS lesson_title,
            l.position AS lesson_position,
            l.description AS lesson_description,
            COALESCE(lp.completed, FALSE) AS completed
        FROM "Chapter" ch
        LEFT JOIN "Lesson" l ON l."chapterId" = ch.id
        LEFT JOIN "LessonProgress" lp ON lp."lessonId" = l.id AND lp."userId" = $2
        WHERE ch."courseId" = $1
        ORDER BY ch.position ASC, l.position ASC
        "#,
    )
    .bind(&course_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut chapters: Vec<LearnChapter> = Vec::new();
    for row in lesson_rows {
        let chapter_id: String = row.try_get("chapter_id")?;
        let index = match chapters.iter().position(|c| c.id == chapter_id) {
            Some(idx) => idx,
            None => {
                chapters.push(LearnChapter {
                    id: chapter_id.clone(),
                    title: row.try_get("chapter_title")?,
                    position: row.try_get("chapter_position")?,
                    lessons: Vec::new(),
                });
                chapters.len() - 1
            }
        };

        if let Some(lesson_id) = row.try_get::<Option<String>, _>("lesson_id")? {
            chapters[index].lessons.push(LearnLesson {
                id: lesson_id,
                title: row.try_get("lesson_title")?,
                position: row.try_get("lesson_position")?,
                description: row.try_get("lesson_description")?,
                completed: row.try_get("completed")?,
            });
        }
    }

    Ok(Some(LearnCourse {
        id: course_id,
        title: course_row.try_get("title")?,
        slug: course_row.try_get("slug")?,
        division: Division::from(division),
        small_description: course_row.try_get("small_description")?,
        chapters,
    }))
}

#[derive(Debug, Clone)]
pub struct LessonDetail {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub chapter_id: String,
    pub chapter_position: i32,
    pub position: i32,
    pub course_id: String,
    pub course_title: String,
    pub course_slug: String,
}

#[derive(Debug, Clone)]
pub enum LessonAccess {
    Ok(LessonDetail),
    CourseNotFound,
    NotEnrolled,
    LessonNotFound,
    LessonNotInCourse,
    Locked,
}

/// Loads a lesson and enforces the sequential lock: a lesson is unlocked only
/// when the immediately previous lesson (chapter/position order) is completed.
pub async fn get_lesson_with_lock_check(
    pool: &PgPool,
    course_slug: &str,
    lesson_id: &str,
    user_id: &str,
) -> Result<LessonAccess, sqlx::Error> {
    let course_row = sqlx::query(
        r#"SELECT id, title, slug FROM "Course" WHERE slug = $1 LIMIT 1"#,
    )
    .bind(course_slug)
    .fetch_optional(pool)
    .await?;

    let Some(course_row) = course_row else {
        return Ok(LessonAccess::CourseNotFound);
    };
    let course_id: String = course_row.try_get("id")?;

    let enrollment_status: Option<DbEnrollmentStatus> = sqlx::query_scalar(
        r#"SELECT status FROM "Enrollment" WHERE "userId" = $1 AND "courseId" = $2 LIMIT 1"#,
    )
    .bind(user_id)
    .bind(&course_id)
    .fetch_optional(pool)
    .await?;

    match enrollment_status {
        Some(status) if status == DbEnrollmentStatus::Active => {}
        _ => return Ok(LessonAccess::NotEnrolled),
    }

    let lesson_row = sqlx::query(
        r#"
        SELECT
            l.id AS id,
            l.title AS title,
            l.description AS description,
            l.position AS lesson_position,
            l."chapterId" AS chapter_id,
            ch.position AS chapter_position,
            ch."courseId" AS course_id
        FROM "Lesson" l
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        WHERE l.id = $1
        LIMIT 1
        "#,
    )
    .bind(lesson_id)
    .fetch_optional(pool)
    .await?;

    let Some(lesson_row) = lesson_row else {
        return Ok(LessonAccess::LessonNotFound);
    };

    let lesson_course_id: String = lesson_row.try_get("course_id")?;
    if lesson_course_id != course_id {
        return Ok(LessonAccess::LessonNotInCourse);
    }

    let ordered = sqlx::query(
        r#"
        SELECT l.id AS lesson_id, COALESCE(lp.completed, FALSE) AS completed
        FROM "Lesson" l
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        LEFT JOIN "LessonProgress" lp ON lp."lessonId" = l.id AND lp."userId" = $2
        WHERE ch."courseId" = $1
        ORDER BY ch.position ASC, l.position ASC
        "#,
    )
    .bind(&course_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let current_index = ordered
        .iter()
        .position(|row| row.try_get::<String, _>("lesson_id").map(|id| id == lesson_id).unwrap_or(false));

    let Some(current_index) = current_index else {
        return Ok(LessonAccess::LessonNotFound);
    };

    if current_index > 0 {
        let previous_completed: bool = ordered[current_index - 1].try_get("completed")?;
        if !previous_completed {
            return Ok(LessonAccess::Locked);
        }
    }

    Ok(LessonAccess::Ok(LessonDetail {
        id: lesson_row.try_get("id")?,
        title: lesson_row.try_get("title")?,
        description: lesson_row.try_get("description")?,
        chapter_id: lesson_row.try_get("chapter_id")?,
        chapter_position: lesson_row.try_get("chapter_position")?,
        position: lesson_row.try_get("lesson_position")?,
        course_id,
        course_title: course_row.try_get("title")?,
        course_slug: course_row.try_get("slug")?,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkLessonOutcome {
    NotEnrolled,
    LessonNotFound,
    LessonNotInCourse,
    Completed {
        next_lesson_id: Option<String>,
        course_completed: bool,
    },
}

/// Atomically records lesson completion, resolves the next lesson and marks the
/// enrollment completed exactly once (`completedAt IS NULL` guard).
pub async fn mark_lesson_completed(
    pool: &PgPool,
    user_id: &str,
    course_id: &str,
    lesson_id: &str,
) -> Result<MarkLessonOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let enrollment_status: Option<DbEnrollmentStatus> = sqlx::query_scalar(
        r#"SELECT status FROM "Enrollment" WHERE "userId" = $1 AND "courseId" = $2 LIMIT 1"#,
    )
    .bind(user_id)
    .bind(course_id)
    .fetch_optional(&mut *tx)
    .await?;

    match enrollment_status {
        Some(status) if status == DbEnrollmentStatus::Active => {}
        _ => return Ok(MarkLessonOutcome::NotEnrolled),
    }

    let lesson_row = sqlx::query(
        r#"
        SELECT l.position AS lesson_position,
               l."chapterId" AS chapter_id,
               ch.position AS chapter_position,
               ch."courseId" AS course_id
        FROM "Lesson" l
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        WHERE l.id = $1
        LIMIT 1
        "#,
    )
    .bind(lesson_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(lesson_row) = lesson_row else {
        return Ok(MarkLessonOutcome::LessonNotFound);
    };

    let lesson_course_id: String = lesson_row.try_get("course_id")?;
    if lesson_course_id != course_id {
        return Ok(MarkLessonOutcome::LessonNotInCourse);
    }
    let chapter_position: i32 = lesson_row.try_get("chapter_position")?;
    let lesson_position: i32 = lesson_row.try_get("lesson_position")?;

    let progress_id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO "LessonProgress" ("id", "completed", "createdAt", "updatedAt", "userId", "lessonId")
        VALUES ($1, TRUE, NOW(), NOW(), $2, $3)
        ON CONFLICT ("userId", "lessonId") DO UPDATE
        SET "completed" = TRUE, "updatedAt" = NOW()
        "#,
    )
    .bind(progress_id)
    .bind(user_id)
    .bind(lesson_id)
    .execute(&mut *tx)
    .await?;

    let next_lesson_id: Option<String> = sqlx::query_scalar(
        r#"
        SELECT l.id
        FROM "Lesson" l
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        WHERE ch."courseId" = $1
          AND (ch.position > $2 OR (ch.position = $2 AND l.position > $3))
        ORDER BY ch.position ASC, l.position ASC
        LIMIT 1
        "#,
    )
    .bind(course_id)
    .bind(chapter_position)
    .bind(lesson_position)
    .fetch_optional(&mut *tx)
    .await?;

    let total_lessons: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM "Lesson" l
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        WHERE ch."courseId" = $1
        "#,
    )
    .bind(course_id)
    .fetch_one(&mut *tx)
    .await?;

    let completed_lessons: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM "LessonProgress" lp
        JOIN "Lesson" l ON l.id = lp."lessonId"
        JOIN "Chapter" ch ON ch.id = l."chapterId"
        WHERE lp."userId" = $1 AND lp.completed = TRUE AND ch."courseId" = $2
        "#,
    )
    .bind(user_id)
    .bind(course_id)
    .fetch_one(&mut *tx)
    .await?;

    let course_completed = total_lessons > 0 && completed_lessons >= total_lessons;

    if course_completed {
        sqlx::query(
            r#"
            UPDATE "Enrollment"
            SET "completedAt" = NOW(), "updatedAt" = NOW()
            WHERE "userId" = $1 AND "courseId" = $2 AND "completedAt" IS NULL
            "#,
        )
        .bind(user_id)
        .bind(course_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(MarkLessonOutcome::Completed {
        next_lesson_id,
        course_completed,
    })
}

fn progress_percentage(completed: i64, total: i64) -> i64 {
    if total <= 0 {
        0
    } else {
        ((completed as f64 / total as f64) * 100.0).round() as i64
    }
}
