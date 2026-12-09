use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::enums::{
    CourseStatus, CurriculumCourseType, CurriculumStatus, Division, EnrollmentStatus, Role,
    SubmissionStatus, SubmissionType, UserCurriculumStatus, UserStatus,
};

/// Request-scoped authenticated user resolved by the single-query session middleware.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthUser {
    pub id: String,
    pub name: String,
    pub email: String,
    pub email_verified: bool,
    pub image: Option<String>,
    pub role: Role,
    pub division: Option<Division>,
    pub status: UserStatus,
    pub nim: Option<String>,
    pub generation: Option<i32>,
    pub banned: bool,
    pub ban_reason: Option<String>,
    pub ban_expires: Option<NaiveDateTime>,
    pub selected_curriculum_id: Option<String>,
    pub selected_curriculum_status: Option<CurriculumStatus>,
    pub curriculum_status: UserCurriculumStatus,
    pub total_points: i32,
}

impl AuthUser {
    pub fn first_name(&self) -> &str {
        self.name.split_whitespace().next().unwrap_or("Learner")
    }

    pub fn initials(&self) -> String {
        let source = if self.name.is_empty() {
            &self.email
        } else {
            &self.name
        };
        source.chars().take(2).collect::<String>().to_uppercase()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: String,
    pub email_verified: bool,
    pub image: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub role: Role,
    pub division: Option<Division>,
    pub status: UserStatus,
    pub nim: Option<String>,
    pub generation: Option<i32>,
    pub banned: Option<bool>,
    pub ban_reason: Option<String>,
    pub ban_expires: Option<NaiveDateTime>,
    pub selected_curriculum_id: Option<String>,
    pub curriculum_status: UserCurriculumStatus,
    pub total_points: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub expires_at: NaiveDateTime,
    pub token: String,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub user_id: String,
    pub impersonated_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountRecord {
    pub id: String,
    pub account_id: String,
    pub provider_id: String,
    pub user_id: String,
    pub password: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Curriculum {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub description: String,
    pub division: Division,
    pub status: CurriculumStatus,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurriculumCourse {
    pub id: String,
    pub curriculum_id: String,
    pub course_id: String,
    pub course_type: CurriculumCourseType,
    pub order: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Course {
    pub id: String,
    pub title: String,
    pub description: String,
    pub file_key: String,
    pub division: Division,
    pub small_description: String,
    pub slug: String,
    pub status: CourseStatus,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    pub position: i32,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub course_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub position: i32,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub chapter_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Enrollment {
    pub id: String,
    pub status: EnrollmentStatus,
    pub completed_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub course_id: String,
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonProgress {
    pub id: String,
    pub completed: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub user_id: String,
    pub lesson_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Submission {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub submission_type: SubmissionType,
    pub status: SubmissionStatus,
    pub division: Division,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub user_id: String,
    pub course_id: Option<String>,
    pub reviewer_id: Option<String>,
    pub score: Option<i32>,
    pub feedback: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmissionLink {
    pub id: String,
    pub label: String,
    pub url: String,
    pub submission_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminLog {
    pub id: String,
    pub action: String,
    pub entity: String,
    pub details: Option<String>,
    pub created_at: NaiveDateTime,
    pub user_id: String,
}

/// Cached admin dashboard aggregate counts (`AppState::admin_stats_cache`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminDashboardStats {
    pub total_signups: i64,
    pub total_enrolled_users: i64,
    pub total_courses: i64,
    pub total_lessons: i64,
}

/// 30-day chart bucket (`ChartAreaInteractive`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollmentDayStat {
    pub date: String,
    pub enrollments: i64,
}

/// Cached leaderboard row projection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    pub rank: i64,
    pub user_id: String,
    pub name: String,
    pub division: Option<Division>,
    pub total_points: i32,
    pub is_current_user: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardResult {
    pub entries: Vec<LeaderboardEntry>,
    pub current_user_rank: Option<LeaderboardEntry>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PageMeta {
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    pub total_pages: i64,
}

impl PageMeta {
    pub fn new(total: i64, page: i64, limit: i64) -> Self {
        let safe_limit = limit.max(1);
        let total_pages = if total <= 0 {
            0
        } else {
            (total + safe_limit - 1) / safe_limit
        };
        Self {
            total,
            page: page.max(1),
            limit: safe_limit,
            total_pages,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMessage {
    pub status: &'static str,
    pub message: String,
}
