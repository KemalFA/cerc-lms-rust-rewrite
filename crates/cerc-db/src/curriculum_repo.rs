//! Learner curriculum roadmap queries (Slice 2A).

use chrono::NaiveDateTime;
use sqlx::{PgPool, Row};

use crate::types::DbCurriculumCourseType;

/// One ordered `CORE` course in a learner's selected curriculum.
#[derive(Debug, Clone)]
pub struct CurriculumTimelineItem {
    pub course_id: String,
    pub title: String,
    pub slug: String,
    pub order: i32,
    pub file_key: String,
    pub thumbnail_url: Option<String>,
    pub total_lessons: i64,
    pub completed_lessons: i64,
    pub completed_at: Option<NaiveDateTime>,
}

impl CurriculumTimelineItem {
    pub fn completed(&self) -> bool {
        self.completed_at.is_some()
    }
}

/// Fetches the ordered `CORE` course timeline for a curriculum, including the
/// learner's lesson progress and enrollment completion state.
pub async fn get_learner_timeline(
    pool: &PgPool,
    user_id: &str,
    curriculum_id: &str,
) -> Result<Vec<CurriculumTimelineItem>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            c.id AS course_id,
            c.title AS title,
            c.slug AS slug,
            cc."order" AS course_order,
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
                  AND lp."userId" = $2
                  AND lp.completed = TRUE
            ) AS completed_lessons
        FROM "CurriculumCourse" cc
        JOIN "Course" c ON c.id = cc."courseId"
        LEFT JOIN "Enrollment" e ON e."courseId" = c.id AND e."userId" = $2
        WHERE cc."curriculumId" = $1 AND cc.type = $3
        ORDER BY cc."order" ASC NULLS LAST, c.title ASC
        "#,
    )
    .bind(curriculum_id)
    .bind(user_id)
    .bind(DbCurriculumCourseType::Core)
    .fetch_all(pool)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        let file_key: String = row.try_get("file_key")?;
        let order = row
            .try_get::<Option<i32>, _>("course_order")?
            .unwrap_or(index as i32 + 1);

        items.push(CurriculumTimelineItem {
            course_id: row.try_get("course_id")?,
            title: row.try_get("title")?,
            slug: row.try_get("slug")?,
            order,
            thumbnail_url: s3_file_url(&file_key),
            file_key,
            total_lessons: row.try_get("total_lessons")?,
            completed_lessons: row.try_get("completed_lessons")?,
            completed_at: row.try_get("completed_at")?,
        });
    }

    Ok(items)
}

/// Builds the public `/api/s3/file/{key}` URL for a stored object key.
pub fn s3_file_url(file_key: &str) -> Option<String> {
    let trimmed = file_key.trim();
    if trimmed.is_empty() {
        return None;
    }
    let encoded = trimmed
        .split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/");
    Some(format!("/api/s3/file/{encoded}"))
}

fn encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.as_bytes() {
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
