//! Submissions and mentor review queue (Slice 2B).
//!
//! All queries use dynamic `sqlx::query` (no build-time database access). Enum
//! columns are bound through the `Db*` mirror enums and mapped back with
//! `.into()`. The grading path is fully transactional so concurrent reviewers
//! can never double-award points.

use std::collections::HashMap;

use chrono::NaiveDateTime;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use cerc_domain::enums::{Division, SubmissionStatus, SubmissionType};
use cerc_domain::models::PageMeta;

use crate::audit::insert_admin_log;
use crate::types::{DbDivision, DbEnrollmentStatus, DbSubmissionStatus, DbSubmissionType};

// ---------------------------------------------------------------------------
// View / input models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SubmissionLinkView {
    pub id: String,
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct UserSubmissionRow {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub submission_type: SubmissionType,
    pub status: SubmissionStatus,
    pub score: Option<i32>,
    pub feedback: Option<String>,
    pub created_at: NaiveDateTime,
    pub course_title: Option<String>,
    pub course_slug: Option<String>,
    pub reviewer_name: Option<String>,
    pub links: Vec<SubmissionLinkView>,
}

#[derive(Debug, Clone)]
pub struct CourseOption {
    pub id: String,
    pub title: String,
    pub slug: String,
}

#[derive(Debug, Clone)]
pub struct NewSubmissionLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct NewSubmission {
    pub user_id: String,
    pub division: Division,
    pub title: String,
    pub description: Option<String>,
    pub submission_type: SubmissionType,
    pub course_id: Option<String>,
    pub links: Vec<NewSubmissionLink>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateSubmissionOutcome {
    Created(String),
    TaskRequiresCourse,
    NotActivelyEnrolled,
    InvalidLinks,
}

#[derive(Debug, Clone)]
pub struct ReviewSubmissionRow {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub submission_type: SubmissionType,
    pub status: SubmissionStatus,
    pub score: Option<i32>,
    pub feedback: Option<String>,
    pub created_at: NaiveDateTime,
    pub division: Division,
    pub student_name: String,
    pub student_email: String,
    pub student_nim: Option<String>,
    pub student_generation: Option<i32>,
    pub course_title: Option<String>,
    pub course_slug: Option<String>,
    pub reviewer_name: Option<String>,
    pub links: Vec<SubmissionLinkView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GradeOutcome {
    Graded {
        student_user_id: String,
        submission_title: String,
        student_name: String,
    },
    NotFound,
    AlreadyReviewed,
    Forbidden,
}

// ---------------------------------------------------------------------------
// Learner: own submissions
// ---------------------------------------------------------------------------

/// Paginated submissions owned by `user_id`, newest first, with links batched.
pub async fn list_user_submissions(
    pool: &PgPool,
    user_id: &str,
    page: i64,
    limit: i64,
) -> Result<(Vec<UserSubmissionRow>, PageMeta), sqlx::Error> {
    let page = page.max(1);
    let limit = limit.max(1);

    let total: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Submission" WHERE "userId" = $1"#)
        .bind(user_id)
        .fetch_one(pool)
        .await?;

    let rows = sqlx::query(
        r#"
        SELECT
            s.id AS id,
            s.title AS title,
            s.description AS description,
            s.type AS submission_type,
            s.status AS status,
            s.score AS score,
            s.feedback AS feedback,
            s."createdAt" AS created_at,
            c.title AS course_title,
            c.slug AS course_slug,
            r.name AS reviewer_name
        FROM "Submission" s
        LEFT JOIN "Course" c ON c.id = s."courseId"
        LEFT JOIN "user" r ON r.id = s."reviewerId"
        WHERE s."userId" = $1
        ORDER BY s."createdAt" DESC
        LIMIT $2 OFFSET $3
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .bind((page - 1) * limit)
    .fetch_all(pool)
    .await?;

    let mut submissions = Vec::with_capacity(rows.len());
    for row in &rows {
        let db_type: DbSubmissionType = row.try_get("submission_type")?;
        let db_status: DbSubmissionStatus = row.try_get("status")?;

        submissions.push(UserSubmissionRow {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            submission_type: db_type.into(),
            status: db_status.into(),
            score: row.try_get("score")?,
            feedback: row.try_get("feedback")?,
            created_at: row.try_get("created_at")?,
            course_title: row.try_get("course_title")?,
            course_slug: row.try_get("course_slug")?,
            reviewer_name: row.try_get("reviewer_name")?,
            links: Vec::new(),
        });
    }

    let ids: Vec<String> = submissions.iter().map(|row| row.id.clone()).collect();
    let mut links_by_submission = load_links(pool, &ids).await?;
    for submission in &mut submissions {
        if let Some(links) = links_by_submission.remove(&submission.id) {
            submission.links = links;
        }
    }

    Ok((submissions, PageMeta::new(total, page, limit)))
}

/// Courses with an `ACTIVE` enrollment for the learner (submission form select).
pub async fn list_enrolled_course_options(
    pool: &PgPool,
    user_id: &str,
) -> Result<Vec<CourseOption>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT c.id AS id, c.title AS title, c.slug AS slug
        FROM "Enrollment" e
        JOIN "Course" c ON c.id = e."courseId"
        WHERE e."userId" = $1 AND e.status = $2
        ORDER BY c.title ASC
        "#,
    )
    .bind(user_id)
    .bind(DbEnrollmentStatus::Active)
    .fetch_all(pool)
    .await?;

    let mut options = Vec::with_capacity(rows.len());
    for row in &rows {
        options.push(CourseOption {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            slug: row.try_get("slug")?,
        });
    }

    Ok(options)
}

/// Creates a submission and all of its links in a single transaction.
///
/// `TASK` submissions require a course with an active enrollment; `PROJECT`
/// submissions always store `courseId = NULL`.
pub async fn create_submission(
    pool: &PgPool,
    input: NewSubmission,
) -> Result<CreateSubmissionOutcome, sqlx::Error> {
    if !links_are_valid(&input.links) {
        return Ok(CreateSubmissionOutcome::InvalidLinks);
    }

    let course_id = match input.submission_type {
        SubmissionType::Task => {
            let Some(course_id) = input
                .course_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
            else {
                return Ok(CreateSubmissionOutcome::TaskRequiresCourse);
            };

            let enrollment_id: Option<String> = sqlx::query_scalar(
                r#"
                SELECT id FROM "Enrollment"
                WHERE "userId" = $1 AND "courseId" = $2 AND status = $3
                LIMIT 1
                "#,
            )
            .bind(&input.user_id)
            .bind(&course_id)
            .bind(DbEnrollmentStatus::Active)
            .fetch_optional(pool)
            .await?;

            if enrollment_id.is_none() {
                return Ok(CreateSubmissionOutcome::NotActivelyEnrolled);
            }

            Some(course_id)
        }
        SubmissionType::Project => None,
    };

    let submission_id = Uuid::new_v4().to_string();
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO "Submission"
            ("id", "title", "description", "type", "status", "division",
             "createdAt", "updatedAt", "userId", "courseId")
        VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW(), $7, $8)
        "#,
    )
    .bind(&submission_id)
    .bind(&input.title)
    .bind(input.description.as_deref())
    .bind(DbSubmissionType::from(input.submission_type))
    .bind(DbSubmissionStatus::Pending)
    .bind(DbDivision::from(input.division))
    .bind(&input.user_id)
    .bind(course_id.as_deref())
    .execute(&mut *tx)
    .await?;

    for link in &input.links {
        sqlx::query(
            r#"
            INSERT INTO "SubmissionLink" ("id", "label", "url", "submissionId")
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&link.label)
        .bind(&link.url)
        .bind(&submission_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(CreateSubmissionOutcome::Created(submission_id))
}

// ---------------------------------------------------------------------------
// Mentor / admin: review queue
// ---------------------------------------------------------------------------

/// Review-queue page. Admins see every submission; mentors only their division.
pub async fn list_review_submissions(
    pool: &PgPool,
    reviewer_id: &str,
    is_admin: bool,
    reviewer_division: Option<Division>,
    page: i64,
    limit: i64,
    status_filter: Option<SubmissionStatus>,
    sort_desc: bool,
) -> Result<(Vec<ReviewSubmissionRow>, PageMeta), sqlx::Error> {
    let page = page.max(1);
    let limit = limit.max(1);

    if !is_admin && reviewer_division.is_none() {
        return Ok((Vec::new(), PageMeta::new(0, page, limit)));
    }

    let db_division = if is_admin {
        None
    } else {
        reviewer_division.map(DbDivision::from)
    };
    let db_status = status_filter.map(DbSubmissionStatus::from);
    let direction = if sort_desc { "DESC" } else { "ASC" };

    // --- total count -------------------------------------------------------
    let mut count_sql = String::from(r#"SELECT COUNT(*) FROM "Submission" s WHERE 1 = 1"#);
    if db_division.is_some() {
        count_sql.push_str(r#" AND s.division = $1"#);
    }
    if db_status.is_some() {
        let placeholder = if db_division.is_some() { "$2" } else { "$1" };
        count_sql.push_str(&format!(r#" AND s.status = {placeholder}"#));
    }

    let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);
    if let Some(division) = db_division {
        count_query = count_query.bind(division);
    }
    if let Some(status) = db_status {
        count_query = count_query.bind(status);
    }
    let total = count_query.fetch_one(pool).await?;

    // --- page rows ---------------------------------------------------------
    let mut sql = String::from(
        r#"
        SELECT
            s.id AS id,
            s.title AS title,
            s.description AS description,
            s.type AS submission_type,
            s.status AS status,
            s.score AS score,
            s.feedback AS feedback,
            s."createdAt" AS created_at,
            s.division AS division,
            u.name AS student_name,
            u.email AS student_email,
            u.nim AS student_nim,
            u.generation AS student_generation,
            c.title AS course_title,
            c.slug AS course_slug,
            r.name AS reviewer_name
        FROM "Submission" s
        JOIN "user" u ON u.id = s."userId"
        LEFT JOIN "Course" c ON c.id = s."courseId"
        LEFT JOIN "user" r ON r.id = s."reviewerId"
        WHERE 1 = 1
        "#,
    );

    let mut next_placeholder = 1usize;
    if db_division.is_some() {
        sql.push_str(&format!(r#" AND s.division = ${next_placeholder}"#));
        next_placeholder += 1;
    }
    if db_status.is_some() {
        let placeholder = next_placeholder;
        next_placeholder += 1;
        sql.push_str(&format!(r#" AND s.status = ${placeholder}"#));
    }
    let limit_placeholder = next_placeholder;
    let offset_placeholder = next_placeholder + 1;

    sql.push_str(&format!(
        r#" ORDER BY s."createdAt" {direction} LIMIT ${limit_placeholder} OFFSET ${offset_placeholder}"#
    ));

    let mut rows_query = sqlx::query(&sql);
    if let Some(division) = db_division {
        rows_query = rows_query.bind(division);
    }
    if let Some(status) = db_status {
        rows_query = rows_query.bind(status);
    }
    let rows = rows_query
        .bind(limit)
        .bind((page - 1) * limit)
        .fetch_all(pool)
        .await?;

    let mut submissions = Vec::with_capacity(rows.len());
    for row in &rows {
        let db_type: DbSubmissionType = row.try_get("submission_type")?;
        let db_row_status: DbSubmissionStatus = row.try_get("status")?;
        let row_division: DbDivision = row.try_get("division")?;

        submissions.push(ReviewSubmissionRow {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            submission_type: db_type.into(),
            status: db_row_status.into(),
            score: row.try_get("score")?,
            feedback: row.try_get("feedback")?,
            created_at: row.try_get("created_at")?,
            division: row_division.into(),
            student_name: row.try_get("student_name")?,
            student_email: row.try_get("student_email")?,
            student_nim: row.try_get("student_nim")?,
            student_generation: row.try_get("student_generation")?,
            course_title: row.try_get("course_title")?,
            course_slug: row.try_get("course_slug")?,
            reviewer_name: row.try_get("reviewer_name")?,
            links: Vec::new(),
        });
    }

    let ids: Vec<String> = submissions.iter().map(|row| row.id.clone()).collect();
    let mut links_by_submission = load_links(pool, &ids).await?;
    for submission in &mut submissions {
        if let Some(links) = links_by_submission.remove(&submission.id) {
            submission.links = links;
        }
    }

    let _ = reviewer_id;

    Ok((submissions, PageMeta::new(total, page, limit)))
}

/// Grades a `PENDING` submission and awards points in one transaction.
///
/// The guarded `UPDATE ... WHERE status = 'PENDING'` is the concurrency fence:
/// a losing request updates zero rows, so points are awarded at most once.
pub async fn grade_submission_atomic(
    pool: &PgPool,
    submission_id: &str,
    reviewer_id: &str,
    is_admin: bool,
    reviewer_division: Option<Division>,
    score: i32,
    feedback: &str,
) -> Result<GradeOutcome, sqlx::Error> {
    if !is_admin && reviewer_division.is_none() {
        return Ok(GradeOutcome::Forbidden);
    }

    let mut tx = pool.begin().await?;

    let updated = if is_admin {
        sqlx::query(
            r#"
            UPDATE "Submission"
            SET status = $1, score = $2, feedback = $3,
                "reviewerId" = $4, "updatedAt" = NOW()
            WHERE id = $5 AND status = $6
            RETURNING "userId", title
            "#,
        )
        .bind(DbSubmissionStatus::Reviewed)
        .bind(score)
        .bind(feedback)
        .bind(reviewer_id)
        .bind(submission_id)
        .bind(DbSubmissionStatus::Pending)
        .fetch_optional(&mut *tx)
        .await?
    } else {
        sqlx::query(
            r#"
            UPDATE "Submission"
            SET status = $1, score = $2, feedback = $3,
                "reviewerId" = $4, "updatedAt" = NOW()
            WHERE id = $5 AND status = $6 AND division = $7
            RETURNING "userId", title
            "#,
        )
        .bind(DbSubmissionStatus::Reviewed)
        .bind(score)
        .bind(feedback)
        .bind(reviewer_id)
        .bind(submission_id)
        .bind(DbSubmissionStatus::Pending)
        .bind(DbDivision::from(
            reviewer_division.unwrap_or(Division::Software),
        ))
        .fetch_optional(&mut *tx)
        .await?
    };

    let Some(row) = updated else {
        // Nothing was graded: distinguish a missing row from an already
        // reviewed one and from a division mismatch.
        let existing =
            sqlx::query(r#"SELECT status, division FROM "Submission" WHERE id = $1 LIMIT 1"#)
                .bind(submission_id)
                .fetch_optional(&mut *tx)
                .await?;

        let outcome = match existing {
            None => GradeOutcome::NotFound,
            Some(existing_row) => {
                let status: DbSubmissionStatus = existing_row.try_get("status")?;
                if status == DbSubmissionStatus::Reviewed {
                    GradeOutcome::AlreadyReviewed
                } else {
                    // Still PENDING but the UPDATE missed it: the only
                    // remaining predicate is the reviewer's division.
                    GradeOutcome::Forbidden
                }
            }
        };

        tx.rollback().await?;
        return Ok(outcome);
    };

    let student_user_id: String = row.try_get("userId")?;
    let submission_title: String = row.try_get("title")?;

    let student_name: String = sqlx::query_scalar(r#"SELECT name FROM "user" WHERE id = $1"#)
        .bind(&student_user_id)
        .fetch_one(&mut *tx)
        .await?;

    if score > 0 {
        sqlx::query(r#"UPDATE "user" SET "totalPoints" = "totalPoints" + $1 WHERE id = $2"#)
            .bind(score)
            .bind(&student_user_id)
            .execute(&mut *tx)
            .await?;
    }

    let details =
        format!("Graded submission \"{submission_title}\" by {student_name} with score {score}");
    insert_admin_log(
        &mut *tx,
        reviewer_id,
        "GRADE_SUBMISSION",
        "Submission",
        Some(details.as_str()),
    )
    .await?;

    tx.commit().await?;

    Ok(GradeOutcome::Graded {
        student_user_id,
        submission_title,
        student_name,
    })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn links_are_valid(links: &[NewSubmissionLink]) -> bool {
    if links.is_empty() || links.len() > 10 {
        return false;
    }

    links.iter().all(|link| {
        let label = link.label.trim();
        let url = link.url.trim();
        !label.is_empty()
            && label.chars().count() <= 100
            && (url.starts_with("http://") || url.starts_with("https://"))
    })
}

/// Batch-loads links for the given submission ids in one extra round trip.
async fn load_links(
    pool: &PgPool,
    submission_ids: &[String],
) -> Result<HashMap<String, Vec<SubmissionLinkView>>, sqlx::Error> {
    let mut grouped: HashMap<String, Vec<SubmissionLinkView>> = HashMap::new();
    if submission_ids.is_empty() {
        return Ok(grouped);
    }

    let rows = sqlx::query(
        r#"
        SELECT id, label, url, "submissionId" AS submission_id
        FROM "SubmissionLink"
        WHERE "submissionId" = ANY($1)
        ORDER BY "submissionId" ASC, label ASC
        "#,
    )
    .bind(submission_ids.to_vec())
    .fetch_all(pool)
    .await?;

    for row in &rows {
        let submission_id: String = row.try_get("submission_id")?;
        let view = SubmissionLinkView {
            id: row.try_get("id")?,
            label: row.try_get("label")?,
            url: row.try_get("url")?,
        };
        grouped.entry(submission_id).or_default().push(view);
    }

    Ok(grouped)
}
