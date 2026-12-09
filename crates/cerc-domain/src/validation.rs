use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::enums::{CourseStatus, CurriculumCourseType, Division, Role, SubmissionType, UserStatus};

#[derive(Debug, Deserialize, Validate)]
pub struct LoginInput {
    #[validate(email(message = "Invalid email format"))]
    pub email: String,
    #[validate(length(min = 1, message = "Password is required"))]
    pub password: String,
    pub callback_url: Option<String>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct RegisterInput {
    #[validate(length(min = 3, message = "Name must be at least 3 characters"))]
    pub name: String,
    #[validate(email(message = "Invalid email"))]
    pub email: String,
    #[validate(length(min = 8, message = "Password must be at least 8 characters"))]
    pub password: String,
    #[validate(length(min = 5, message = "NIM is required"))]
    pub nim: String,
    #[validate(range(min = 1990, max = 2100, message = "Generation must be a valid year"))]
    pub generation: i32,
    pub division: Division,
}

#[derive(Debug, Deserialize, Validate)]
pub struct CourseInput {
    #[validate(length(
        min = 3,
        max = 100,
        message = "Title must be between 3 and 100 characters"
    ))]
    pub title: String,
    #[validate(length(min = 3, message = "Description must be at least 3 characters long"))]
    pub description: String,
    #[validate(length(min = 1, message = "File key cannot be empty"))]
    pub file_key: String,
    pub division: Option<Division>,
    #[validate(length(
        min = 1,
        max = 200,
        message = "Small description must be between 1 and 200 characters"
    ))]
    pub small_description: String,
    #[validate(length(min = 3, message = "Slug must be at least 3 characters long"))]
    pub slug: String,
    pub status: CourseStatus,
}

#[derive(Debug, Deserialize, Validate)]
pub struct ChapterInput {
    #[validate(length(min = 3, message = "Title must be at least 3 characters long"))]
    pub title: String,
    #[validate(length(min = 1, message = "Invalid course Id"))]
    pub course_id: String,
}

#[derive(Debug, Deserialize, Validate)]
pub struct LessonInput {
    #[validate(length(min = 3, message = "Title must be at least 3 characters long"))]
    pub title: String,
    #[validate(length(min = 1, message = "Invalid course Id"))]
    pub course_id: String,
    #[validate(length(min = 1, message = "Invalid chapter Id"))]
    pub chapter_id: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct CreateCurriculumInput {
    #[validate(length(min = 3, message = "Title must be at least 3 characters"))]
    pub title: String,
    #[validate(length(min = 1, message = "Slug is required"))]
    pub slug: String,
    pub division: Division,
    #[validate(length(min = 10, message = "Description is too short"))]
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub struct CurriculumStructureItemInput {
    pub course_id: String,
    #[serde(rename = "type")]
    pub course_type: CurriculumCourseType,
    pub order: i32,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCurriculumStructureInput {
    pub curriculum_id: String,
    pub items: Vec<CurriculumStructureItemInput>,
}

#[derive(Debug, Deserialize, Serialize, Validate)]
pub struct SubmissionLinkInput {
    #[validate(length(min = 1, max = 100, message = "Label must be 1-100 characters"))]
    pub label: String,
    #[validate(url(message = "Invalid URL format"))]
    pub url: String,
}

#[derive(Debug, Deserialize, Validate)]
pub struct CreateSubmissionInput {
    #[validate(length(min = 1, max = 200, message = "Title is required"))]
    pub title: String,
    #[validate(length(max = 1000, message = "Description cannot exceed 1000 characters"))]
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub submission_type: SubmissionType,
    pub course_id: Option<String>,
    #[validate(length(min = 1, max = 10, message = "Between 1 and 10 links are required"))]
    #[validate(nested)]
    pub links: Vec<SubmissionLinkInput>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct GradeSubmissionInput {
    pub submission_id: String,
    #[validate(range(min = 0, max = 100, message = "Score must be between 0 and 100"))]
    pub score: i32,
    #[validate(length(min = 1, max = 2000, message = "Feedback is required"))]
    pub feedback: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserStatusInput {
    pub status: UserStatus,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRoleInput {
    pub role: Role,
}

pub fn is_valid_dash_slug(slug: &str) -> bool {
    if slug.is_empty() {
        return false;
    }
    !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}
