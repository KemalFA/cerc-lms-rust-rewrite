//! Global & division leaderboard queries (Slice 2C).
//!
//! All queries use dynamic `sqlx::query` (no build-time database access) and
//! compute ranks deterministically in PostgreSQL with `ROW_NUMBER()` over
//! `("totalPoints" DESC, "updatedAt" ASC, id ASC)`, which fixes the tie-breaker
//! bug in the Next.js implementation.

use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};

use cerc_domain::enums::Division;
use cerc_domain::models::{LeaderboardEntry, LeaderboardResult};

use crate::types::{DbDivision, DbRole};

/// Return at most `limit` rows, ordered by points then oldest `updatedAt`.
///
/// Only `MEMBER` and `USER` roles are eligible. When `current_user_id` is set
/// and belongs to those roles but falls outside the returned page, its exact
/// row (with its real rank) is returned in `current_user_rank`.
pub async fn get_global_leaderboard(
    pool: &PgPool,
    current_user_id: Option<&str>,
    limit: i64,
) -> Result<LeaderboardResult, sqlx::Error> {
    let limit = limit.max(1);

    let rows = sqlx::query(
        r#"
        WITH ranked AS (
            SELECT
                u.id,
                u.name,
                u.division,
                u."totalPoints" AS total_points,
                ROW_NUMBER() OVER (
                    ORDER BY u."totalPoints" DESC, u."updatedAt" ASC, u.id ASC
                ) AS rank
            FROM "user" u
            WHERE u."role" IN ($1, $2)
        )
        SELECT id, name, division, total_points, rank
        FROM ranked
        ORDER BY rank
        LIMIT $3
        "#,
    )
    .bind(DbRole::Member)
    .bind(DbRole::User)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let mut entries = Vec::with_capacity(rows.len());
    for row in &rows {
        entries.push(to_entry(row, current_user_id)?);
    }

    let current_user_rank = if entries.iter().any(|entry| entry.is_current_user) {
        None
    } else {
        match current_user_id {
            Some(user_id) => find_global_position(pool, user_id).await?,
            None => None,
        }
    };

    Ok(LeaderboardResult {
        entries,
        current_user_rank,
    })
}

/// Return at most `limit` rows for a single division.
///
/// Only `MEMBER` roles in `division` are eligible. When the current user is a
/// member of that division but outside the returned page, their exact row is
/// returned in `current_user_rank`.
pub async fn get_division_leaderboard(
    pool: &PgPool,
    current_user_id: Option<&str>,
    division: Division,
    limit: i64,
) -> Result<LeaderboardResult, sqlx::Error> {
    let limit = limit.max(1);
    let db_division = DbDivision::from(division);

    let rows = sqlx::query(
        r#"
        WITH ranked AS (
            SELECT
                u.id,
                u.name,
                u.division,
                u."totalPoints" AS total_points,
                ROW_NUMBER() OVER (
                    ORDER BY u."totalPoints" DESC, u."updatedAt" ASC, u.id ASC
                ) AS rank
            FROM "user" u
            WHERE u."role" = $1 AND u."division" = $2
        )
        SELECT id, name, division, total_points, rank
        FROM ranked
        ORDER BY rank
        LIMIT $3
        "#,
    )
    .bind(DbRole::Member)
    .bind(db_division)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let mut entries = Vec::with_capacity(rows.len());
    for row in &rows {
        entries.push(to_entry(row, current_user_id)?);
    }

    let current_user_rank = if entries.iter().any(|entry| entry.is_current_user) {
        None
    } else {
        match current_user_id {
            Some(user_id) => find_division_position(pool, user_id, db_division).await?,
            None => None,
        }
    };

    Ok(LeaderboardResult {
        entries,
        current_user_rank,
    })
}

async fn find_global_position(
    pool: &PgPool,
    user_id: &str,
) -> Result<Option<LeaderboardEntry>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        WITH ranked AS (
            SELECT
                u.id,
                u.name,
                u.division,
                u."totalPoints" AS total_points,
                ROW_NUMBER() OVER (
                    ORDER BY u."totalPoints" DESC, u."updatedAt" ASC, u.id ASC
                ) AS rank
            FROM "user" u
            WHERE u."role" IN ($1, $2)
        )
        SELECT id, name, division, total_points, rank
        FROM ranked
        WHERE id = $3
        "#,
    )
    .bind(DbRole::Member)
    .bind(DbRole::User)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    row.as_ref().map(|r| to_entry(r, Some(user_id))).transpose()
}

async fn find_division_position(
    pool: &PgPool,
    user_id: &str,
    division: DbDivision,
) -> Result<Option<LeaderboardEntry>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        WITH ranked AS (
            SELECT
                u.id,
                u.name,
                u.division,
                u."totalPoints" AS total_points,
                ROW_NUMBER() OVER (
                    ORDER BY u."totalPoints" DESC, u."updatedAt" ASC, u.id ASC
                ) AS rank
            FROM "user" u
            WHERE u."role" = $1 AND u."division" = $2
        )
        SELECT id, name, division, total_points, rank
        FROM ranked
        WHERE id = $3
        "#,
    )
    .bind(DbRole::Member)
    .bind(division)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    row.as_ref().map(|r| to_entry(r, Some(user_id))).transpose()
}

fn to_entry(row: &PgRow, current_user_id: Option<&str>) -> Result<LeaderboardEntry, sqlx::Error> {
    let user_id: String = row.try_get("id")?;
    let name: String = row.try_get("name")?;
    let division: Option<DbDivision> = row.try_get("division")?;
    let total_points: i32 = row.try_get("total_points")?;
    let rank: i64 = row.try_get("rank")?;

    Ok(LeaderboardEntry {
        rank,
        user_id: user_id.clone(),
        name,
        division: division.map(Division::from),
        total_points,
        is_current_user: current_user_id.is_some_and(|id| id == user_id.as_str()),
    })
}
