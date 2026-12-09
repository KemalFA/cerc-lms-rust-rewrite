use sqlx::{Executor, Postgres};
use uuid::Uuid;

/// Append an entry to `"admin_log"`. Accepts `&PgPool` or `&mut *tx` cleanly.
pub async fn insert_admin_log<'e, E>(
    executor: E,
    user_id: &str,
    action: &str,
    entity: &str,
    details: Option<&str>,
) -> Result<(), sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO "admin_log" ("id", "action", "entity", "details", "userId")
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(id)
    .bind(action)
    .bind(entity)
    .bind(details)
    .bind(user_id)
    .execute(executor)
    .await?;

    Ok(())
}
