use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::time::Duration;

pub mod admin_repo;
pub mod audit;
pub mod auth_repo;
pub mod course_repo;
pub mod curriculum_admin_repo;
pub mod curriculum_repo;
pub mod enrollment_repo;
pub mod leaderboard_repo;
pub mod submission_repo;
pub mod types;

/// Initialize the PostgreSQL connection pool against the existing CERC LMS schema.
pub async fn init_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
}

/// Lightweight DB liveness/readiness query used by `GET /health`.
pub async fn check_health(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(pool)
        .await?;
    Ok(())
}
