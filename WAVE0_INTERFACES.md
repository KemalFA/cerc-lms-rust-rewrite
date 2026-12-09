# Wave 0 Interface Cheat-Sheet (`cerc-lms-rust-rewrite`)

Use this reference directly when implementing **Waves 1–3**. All shared modules, crates, extractors, and route mounts are pre-wired in Wave 0 so feature slices do not need to edit `Cargo.toml`, `lib.rs`, `routes/mod.rs`, `state.rs`, or `error.rs`.

---

## 1. `cerc_web::state::AppState` (`crates/cerc-web/src/state.rs`)

```rust
#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::PgPool,
    pub config: crate::config::Config,
    pub s3: crate::services::s3::S3Service,
    pub leaderboard_cache: moka::future::Cache<String, cerc_domain::LeaderboardResult>, // TTL 30s
    pub admin_stats_cache: moka::future::Cache<(), cerc_domain::AdminDashboardStats>, // TTL 60s
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self;
    pub fn invalidate_leaderboard(&self);
    pub fn invalidate_admin_stats(&self);
}
```

### `Config` (`crates/cerc-web/src/config.rs`)

```rust
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,         // DATABASE_URL
    pub host: String,                 // HOST (default "0.0.0.0")
    pub port: u16,                    // PORT (default 3000)
    pub app_url: String,              // NEXT_PUBLIC_APP_URL (falls back to BETTER_AUTH_URL)
    pub auth_secret: String,          // BETTER_AUTH_SECRET
    pub auth_url: String,             // BETTER_AUTH_URL
    pub aws_access_key_id: String,    // AWS_ACCESS_KEY_ID
    pub aws_secret_access_key: String,// AWS_SECRET_ACCESS_KEY
    pub aws_endpoint_url_s3: String,  // AWS_ENDPOINT_URL_S3
    pub aws_region: String,           // AWS_REGION
    pub s3_bucket_images: String,     // NEXT_PUBLIC_S3_BUCKET_NAME_IMAGES
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError>;
    pub fn bind_addr(&self) -> Result<std::net::SocketAddr, ConfigError>;
}
```

### `S3Service` (`crates/cerc-web/src/services/s3.rs`)

```rust
#[derive(Debug, Clone)]
pub struct S3Service {
    pub client: aws_sdk_s3::Client,
    pub bucket: String,
    pub endpoint_url: String,
}

impl S3Service {
    pub fn from_config(config: &Config) -> Self;
    // Slice 1C adds presign_put, get_object_stream, delete_object
}
```

---

## 2. `cerc_web::error` (`crates/cerc-web/src/error.rs`)

```rust
/// Use for HTML / HTMX routes: `Ok(HtmlTemplate(MyTemplate { ... }))`
pub struct HtmlTemplate<T: askama::Template>(pub T);

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    Database(#[from] sqlx::Error),
    Template(#[from] askama::Error),
    Domain(#[from] cerc_domain::DomainError),
    Validation(String),
    Unauthorized,
    Redirect(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    RateLimited(String),
    Internal(String),
}
// Also implements From<validator::ValidationErrors> -> AppError::Validation(first_message)
// AppError implements IntoResponse (Redirect -> 303, NotFound -> errors/404.html, others -> errors/500.html)

/// Use as error return type on JSON `/api/*` handlers (`Result<Json<T>, ApiError>`).
pub struct ApiError(pub AppError);
// Implements From<E: Into<AppError>> for ApiError, and IntoResponse -> (StatusCode, Json<{"error": String}>)
```

---

## 3. Auth Middleware & Extractors (`crates/cerc-web/src/middleware/auth.rs`)

```rust
#[derive(Debug, Clone)]
pub struct AuthContext(pub Option<cerc_domain::AuthUser>);

/// Middleware registered once around app routes in `routes::build_router`.
/// Slice 1A wires cookie parsing + single SQL query inside `resolve_session`.
pub async fn auth_context_layer(
    State(state): State<AppState>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response;

// Axum FromRequestParts<AppState, Rejection = AppError> extractors:
pub struct OptionalUser(pub Option<cerc_domain::AuthUser>);
pub struct AuthenticatedUser(pub cerc_domain::AuthUser); // Redirects /login?callbackURL=... or 401 on /api/*
pub struct PendingGateUser(pub cerc_domain::AuthUser);   // For /waiting-approval, /rejected (no status loop)
pub struct VerifiedUser(pub cerc_domain::AuthUser);      // Enforces non-banned, VERIFIED, non-GUEST, active curriculum
pub struct MentorUser(pub cerc_domain::AuthUser);        // Enforces VerifiedUser + Role::Mentor | Role::Admin
pub struct AdminUser(pub cerc_domain::AuthUser);         // Enforces VerifiedUser + Role::Admin
```

---

## 4. `cerc_db` Helpers & Postgres Enum Bindings (`crates/cerc-db/src/`)

* **`crates/cerc-db/src/lib.rs`:**
  * `pub async fn init_pool(database_url: &str) -> Result<sqlx::PgPool, sqlx::Error>`
  * `pub async fn check_health(pool: &sqlx::PgPool) -> Result<(), sqlx::Error>`
  * Pre-declared modules: `admin_repo`, `audit`, `auth_repo`, `course_repo`, `curriculum_admin_repo`, `curriculum_repo`, `enrollment_repo`, `leaderboard_repo`, `submission_repo`, `types`.
* **`crates/cerc-db/src/audit.rs`:**
  * `pub async fn insert_admin_log<'e, E: sqlx::Executor<'e, Database = sqlx::Postgres>>(executor: E, user_id: &str, action: &str, entity: &str, details: Option<&str>) -> Result<(), sqlx::Error>`
* **`crates/cerc-db/src/types.rs`:**
  * Quoted PostgreSQL enum wrappers (`#[sqlx(type_name = "\"Role\"", rename_all = "SCREAMING_SNAKE_CASE")]` etc.) with bidirectional `From` conversions to `cerc_domain::enums::*`:
    `DbRole`, `DbDivision`, `DbUserStatus`, `DbCurriculumStatus`, `DbCurriculumCourseType`, `DbUserCurriculumStatus`, `DbCourseStatus`, `DbEnrollmentStatus`, `DbSubmissionType`, `DbSubmissionStatus`.

---

## 5. `cerc_domain` Shared Types, RBAC & Validation (`crates/cerc-domain/src/`)

* **`enums.rs`:** `Role` (`.level()`, `.as_str()`), `Division` (`ALL`, `.as_str()`, `.label()`, `.badge_classes()`), `UserStatus`, `CurriculumStatus`, `CurriculumCourseType`, `UserCurriculumStatus`, `CourseStatus` (`.as_str()`, `.label()`), `EnrollmentStatus`, `SubmissionType`, `SubmissionStatus`.
* **`models.rs`:** `AuthUser` (`.first_name()`, `.initials()`), `User`, `SessionRecord`, `AccountRecord`, `Curriculum`, `CurriculumCourse`, `Course`, `Chapter`, `Lesson`, `Enrollment`, `LessonProgress`, `Submission`, `SubmissionLink`, `AdminLog`, `AdminDashboardStats`, `EnrollmentDayStat`, `LeaderboardEntry`, `LeaderboardResult`, `PageMeta::new(total, page, limit)`, `ApiMessage`.
* **`rbac.rs`:** `check_role`, `check_division_access`, `can_manage_course`, `is_actively_banned`, `is_rejected_or_archived`, `is_pending_verification`, `needs_curriculum_selection`.
* **`validation.rs`:** `LoginInput`, `RegisterInput`, `CourseInput`, `ChapterInput`, `LessonInput`, `CreateCurriculumInput`, `CurriculumStructureItemInput`, `UpdateCurriculumStructureInput`, `SubmissionLinkInput`, `CreateSubmissionInput`, `GradeSubmissionInput`, `UpdateUserStatusInput`, `UpdateUserRoleInput`, `is_valid_dash_slug`, `slugify`.
* **`error.rs`:** `DomainError::{Validation(String), Unauthorized, Forbidden(String), NotFound(String), Conflict(String), RateLimited(String)}`.

---

## 6. Layout Shell View Helper & Pre-Mounted Routers (`crates/cerc-web/src/`)

* **`view.rs` (`ShellContext` for `templates/layouts/app_shell.html`):**
  * `ShellContext::for_dashboard(user: &AuthUser, current_path: &str) -> ShellContext`
  * `ShellContext::for_admin(user: &AuthUser, current_path: &str) -> ShellContext`
  * Template structs extending `layouts/app_shell.html` only need `pub shell: ShellContext`.
* **`cerc_richtext` (`crates/cerc-richtext/src/lib.rs`) Wave 0 interface (Slice 1B implements body):**
  * `CourseExportInput`, `ChapterExportInput`, `LessonExportInput`
  * `render_prosemirror_html(raw: Option<&str>) -> String`
  * `is_content_empty(raw: Option<&str>) -> bool`
  * `prosemirror_to_markdown(raw: Option<&str>) -> String`
  * `export_course_markdown(course: &CourseExportInput, exported_by: &str) -> (String, String)`
* **Pre-mounted route modules (`pub fn router() -> axum::Router<AppState>`):**
  * Root: `routes::{auth, pending, dashboard, courses, submissions, leaderboard, s3}`
  * Nested under `/admin`: `routes::admin::{overview, courses, curriculum, users, review, leaderboard, logs}`
  * Built-in routes in `routes/mod.rs`: `GET /health`, `GET /not-admin`, `/static/*`, root icons (`/favicon.ico`, `/manifest.json`, `/opengraph-image.png`, `/Logo-CERC-presspadding.webp`, etc.), and 404 fallback.
