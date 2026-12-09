use chrono::NaiveDateTime;
use cerc_domain::enums::{CurriculumStatus, Division, Role, UserCurriculumStatus, UserStatus};
use cerc_domain::models::AuthUser;
use sqlx::{PgPool, Postgres, Row};
use uuid::Uuid;

use crate::types::{
    DbCurriculumStatus, DbDivision, DbRole, DbUserCurriculumStatus, DbUserStatus,
};

#[derive(Debug, Clone)]
pub struct LoginAccountRow {
    pub user_id: String,
    pub account_id: String,
    pub password_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewSession<'a> {
    pub token: &'a str,
    pub expires_at: NaiveDateTime,
    pub ip_address: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub user_id: &'a str,
}

#[derive(Debug, Clone)]
pub struct RegisterUserParams<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub nim: &'a str,
    pub generation: i32,
    pub division: Division,
    pub password_hash: &'a str,
    pub session_token: &'a str,
    pub session_expires_at: NaiveDateTime,
    pub ip_address: Option<&'a str>,
    pub user_agent: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome {
    Created { user_id: String },
    NimTaken,
    EmailTaken,
}

#[derive(Debug, Clone)]
pub struct DivisionCurriculumCourseItem {
    pub order: Option<i32>,
    pub course_id: String,
    pub course_title: String,
}

#[derive(Debug, Clone)]
pub struct DivisionCurriculumOption {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub description: String,
    pub course_count: usize,
    pub courses: Vec<DivisionCurriculumCourseItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignCurriculumOutcome {
    Assigned,
    CurriculumNotFound,
    CurriculumInactive,
    DivisionMismatch {
        curriculum_division: Division,
    },
    UserNotVerified,
}

/// Single-query session + user + selected curriculum lookup for `auth_context_layer`.
pub async fn find_auth_user_by_token(
    pool: &PgPool,
    token: &str,
) -> Result<Option<AuthUser>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT u.id, u.name, u.email, u."emailVerified", u.image, u.role, u.division,
               u.status, u.nim, u.generation, COALESCE(u.banned, false) AS banned,
               u."banReason", u."banExpires",
               u."selectedCurriculumId", u."curriculumStatus", u."totalPoints",
               c.status AS "selectedCurriculumStatus"
        FROM "session" s
        JOIN "user" u ON s."userId" = u.id
        LEFT JOIN "Curriculum" c ON u."selectedCurriculumId" = c.id
        WHERE s.token = $1 AND s."expiresAt" > NOW()
        LIMIT 1
        "#,
    )
    .bind(token)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let role: DbRole = row.try_get("role")?;
    let division: Option<DbDivision> = row.try_get("division")?;
    let status: DbUserStatus = row.try_get("status")?;
    let curriculum_status: DbUserCurriculumStatus = row.try_get("curriculumStatus")?;
    let selected_curriculum_status: Option<DbCurriculumStatus> =
        row.try_get("selectedCurriculumStatus")?;

    Ok(Some(AuthUser {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        email: row.try_get("email")?,
        email_verified: row.try_get("emailVerified")?,
        image: row.try_get("image")?,
        role: Role::from(role),
        division: division.map(Division::from),
        status: UserStatus::from(status),
        nim: row.try_get("nim")?,
        generation: row.try_get("generation")?,
        banned: row.try_get("banned")?,
        ban_reason: row.try_get("banReason")?,
        ban_expires: row.try_get("banExpires")?,
        selected_curriculum_id: row.try_get("selectedCurriculumId")?,
        selected_curriculum_status: selected_curriculum_status.map(CurriculumStatus::from),
        curriculum_status: UserCurriculumStatus::from(curriculum_status),
        total_points: row.try_get("totalPoints")?,
    }))
}

/// Fetches credential account row for email/password sign-in.
pub async fn find_login_credentials_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<LoginAccountRow>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT u.id AS user_id, a.id AS account_id, a.password AS password_hash
        FROM "user" u
        JOIN "account" a ON a."userId" = u.id
        WHERE LOWER(u.email) = LOWER($1) AND a."providerId" = 'credential'
        LIMIT 1
        "#,
    )
    .bind(email.trim())
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    Ok(Some(LoginAccountRow {
        user_id: row.try_get("user_id")?,
        account_id: row.try_get("account_id")?,
        password_hash: row.try_get("password_hash")?,
    }))
}

/// Updates an account's stored password hash (used for lazy scrypt -> argon2id upgrade).
pub async fn update_account_password(
    pool: &PgPool,
    account_id: &str,
    new_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE "account"
        SET password = $1, "updatedAt" = NOW()
        WHERE id = $2
        "#,
    )
    .bind(new_hash)
    .bind(account_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Inserts a new session record.
pub async fn create_session(pool: &PgPool, session: &NewSession<'_>) -> Result<(), sqlx::Error> {
    let session_id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO "session" (
            id, "expiresAt", token, "createdAt", "updatedAt", "ipAddress", "userAgent", "userId"
        )
        VALUES ($1, $2, $3, NOW(), NOW(), $4, $5, $6)
        "#,
    )
    .bind(session_id)
    .bind(session.expires_at)
    .bind(session.token)
    .bind(session.ip_address)
    .bind(session.user_agent)
    .bind(session.user_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Deletes a session record by token on sign-out.
pub async fn delete_session_by_token(pool: &PgPool, token: &str) -> Result<(), sqlx::Error> {
    sqlx::query(r#"DELETE FROM "session" WHERE token = $1"#)
        .bind(token)
        .execute(pool)
        .await?;
    Ok(())
}

/// Atomically registers a new user (GUEST / PENDING), credential account, and initial session.
pub async fn register_user_with_session(
    pool: &PgPool,
    params: &RegisterUserParams<'_>,
) -> Result<RegisterOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let nim_exists: Option<String> =
        sqlx::query_scalar(r#"SELECT id FROM "user" WHERE nim = $1 LIMIT 1"#)
            .bind(params.nim)
            .fetch_optional(&mut *tx)
            .await?;

    if nim_exists.is_some() {
        return Ok(RegisterOutcome::NimTaken);
    }

    let email_exists: Option<String> =
        sqlx::query_scalar(r#"SELECT id FROM "user" WHERE LOWER(email) = LOWER($1) LIMIT 1"#)
            .bind(params.email)
            .fetch_optional(&mut *tx)
            .await?;

    if email_exists.is_some() {
        return Ok(RegisterOutcome::EmailTaken);
    }

    let user_id = Uuid::new_v4().to_string();
    let account_id = Uuid::new_v4().to_string();
    let session_id = Uuid::new_v4().to_string();

    let insert_user = sqlx::query(
        r#"
        INSERT INTO "user" (
            id, name, email, "emailVerified", role, division, status,
            nim, generation, "curriculumStatus", "totalPoints", "createdAt", "updatedAt"
        )
        VALUES ($1, $2, $3, false, $4, $5, $6, $7, $8, $9, 0, NOW(), NOW())
        "#,
    )
    .bind(&user_id)
    .bind(params.name)
    .bind(params.email)
    .bind(DbRole::Guest)
    .bind(DbDivision::from(params.division))
    .bind(DbUserStatus::Pending)
    .bind(params.nim)
    .bind(params.generation)
    .bind(DbUserCurriculumStatus::InProgress)
    .execute(&mut *tx)
    .await;

    if let Err(err) = insert_user {
        if let Some(outcome) = map_unique_violation(&err) {
            return Ok(outcome);
        }
        return Err(err);
    }

    sqlx::query(
        r#"
        INSERT INTO "account" (
            id, "accountId", "providerId", "userId", password, "createdAt", "updatedAt"
        )
        VALUES ($1, $2, 'credential', $3, $4, NOW(), NOW())
        "#,
    )
    .bind(account_id)
    .bind(&user_id)
    .bind(&user_id)
    .bind(params.password_hash)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO "session" (
            id, "expiresAt", token, "createdAt", "updatedAt", "ipAddress", "userAgent", "userId"
        )
        VALUES ($1, $2, $3, NOW(), NOW(), $4, $5, $6)
        "#,
    )
    .bind(session_id)
    .bind(params.session_expires_at)
    .bind(params.session_token)
    .bind(params.ip_address)
    .bind(params.user_agent)
    .bind(&user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(RegisterOutcome::Created { user_id })
}

fn map_unique_violation(err: &sqlx::Error) -> Option<RegisterOutcome> {
    let db_err = err.as_database_error()?;
    if db_err.code().as_deref() != Some("23505") {
        return None;
    }
    let constraint = db_err.constraint().unwrap_or_default();
    if constraint.contains("nim") {
        Some(RegisterOutcome::NimTaken)
    } else if constraint.contains("email") {
        Some(RegisterOutcome::EmailTaken)
    } else {
        None
    }
}

/// Fetches all ACTIVE curricula for a division along with their ordered course list.
pub async fn get_active_curricula_by_division(
    pool: &PgPool,
    division: Division,
) -> Result<Vec<DivisionCurriculumOption>, sqlx::Error> {
    let curriculum_rows = sqlx::query(
        r#"
        SELECT id, title, slug, description
        FROM "Curriculum"
        WHERE division = $1 AND status = $2
        ORDER BY "createdAt" DESC
        "#,
    )
    .bind(DbDivision::from(division))
    .bind(DbCurriculumStatus::Active)
    .fetch_all(pool)
    .await?;

    if curriculum_rows.is_empty() {
        return Ok(Vec::new());
    }

    let mut curricula = Vec::with_capacity(curriculum_rows.len());
    let mut ids = Vec::with_capacity(curriculum_rows.len());
    for row in curriculum_rows {
        let id: String = row.try_get("id")?;
        ids.push(id.clone());
        curricula.push(DivisionCurriculumOption {
            id,
            title: row.try_get("title")?,
            slug: row.try_get("slug")?,
            description: row.try_get("description")?,
            course_count: 0,
            courses: Vec::new(),
        });
    }

    let course_rows = sqlx::query(
        r#"
        SELECT cc."curriculumId", cc."order", c.id AS course_id, c.title AS course_title
        FROM "CurriculumCourse" cc
        JOIN "Course" c ON c.id = cc."courseId"
        WHERE cc."curriculumId" = ANY($1)
        ORDER BY cc."order" ASC NULLS LAST, c.title ASC
        "#,
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;

    for row in course_rows {
        let curriculum_id: String = row.try_get("curriculumId")?;
        let item = DivisionCurriculumCourseItem {
            order: row.try_get("order")?,
            course_id: row.try_get("course_id")?,
            course_title: row.try_get("course_title")?,
        };
        if let Some(curr) = curricula.iter_mut().find(|c| c.id == curriculum_id) {
            curr.courses.push(item);
        }
    }

    for curr in &mut curricula {
        curr.course_count = curr.courses.len();
    }

    Ok(curricula)
}

/// Validates curriculum eligibility and assigns it to a verified user.
pub async fn assign_user_curriculum(
    pool: &PgPool,
    user_id: &str,
    curriculum_id: &str,
    user_division: Division,
) -> Result<AssignCurriculumOutcome, sqlx::Error> {
    let mut tx: sqlx::Transaction<'_, Postgres> = pool.begin().await?;

    let curr_row = sqlx::query(
        r#"
        SELECT division, status
        FROM "Curriculum"
        WHERE id = $1
        LIMIT 1
        "#,
    )
    .bind(curriculum_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(curr_row) = curr_row else {
        return Ok(AssignCurriculumOutcome::CurriculumNotFound);
    };

    let curr_status: DbCurriculumStatus = curr_row.try_get("status")?;
    if CurriculumStatus::from(curr_status) != CurriculumStatus::Active {
        return Ok(AssignCurriculumOutcome::CurriculumInactive);
    }

    let curr_division: DbDivision = curr_row.try_get("division")?;
    let curr_division = Division::from(curr_division);
    if curr_division != user_division {
        return Ok(AssignCurriculumOutcome::DivisionMismatch {
            curriculum_division: curr_division,
        });
    }

    let updated = sqlx::query(
        r#"
        UPDATE "user"
        SET "selectedCurriculumId" = $1,
            "curriculumStatus" = $2,
            "updatedAt" = NOW()
        WHERE id = $3 AND status = $4
        "#,
    )
    .bind(curriculum_id)
    .bind(DbUserCurriculumStatus::InProgress)
    .bind(user_id)
    .bind(DbUserStatus::Verified)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Ok(AssignCurriculumOutcome::UserNotVerified);
    }

    tx.commit().await?;
    Ok(AssignCurriculumOutcome::Assigned)
}
