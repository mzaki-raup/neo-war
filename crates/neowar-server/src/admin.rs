//! `/api/admin` handlers. Every one takes the [`Admin`] extractor.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use neowar_shared::protocol::{CreateUserRequest, UpdateUserRequest, UserInfo};

use crate::AppState;
use crate::auth::{Admin, User, check_password_strength, hash_password, normalize_username};
use crate::error::{ApiError, ApiResult};

pub async fn list_users(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Vec<UserInfo>>> {
    let users: Vec<User> = sqlx::query_as(
        "SELECT id, username, password_hash, role, must_change_password, disabled, created_at FROM users ORDER BY id",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(users.iter().map(User::info).collect()))
}

pub async fn create_user(
    State(state): State<AppState>,
    _: Admin,
    Json(request): Json<CreateUserRequest>,
) -> ApiResult<(StatusCode, Json<UserInfo>)> {
    let username = normalize_username(&request.username)?;
    check_password_strength(&request.password)?;
    let hash = hash_password(request.password).await?;

    let created: Result<User, sqlx::Error> = sqlx::query_as(
        "INSERT INTO users (username, password_hash, role, must_change_password, created_at)
         VALUES ($1, $2, $3, TRUE, $4)
         RETURNING id, username, password_hash, role, must_change_password, disabled, created_at",
    )
    .bind(&username)
    .bind(hash)
    .bind(request.role.as_str())
    .bind(state.clock.now())
    .fetch_one(&state.db)
    .await;
    match created {
        Ok(user) => Ok((StatusCode::CREATED, Json(user.info()))),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Err(ApiError::new(
            StatusCode::CONFLICT,
            "username_taken",
            format!("The username {username} is already in use."),
        )),
        Err(error) => Err(error.into()),
    }
}

pub async fn update_user(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
    Json(request): Json<UpdateUserRequest>,
) -> ApiResult<Json<UserInfo>> {
    // Keeps at least one working admin: nobody can lock themselves out.
    if id == admin.id && (request.disabled.is_some() || request.role.is_some()) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "cannot_modify_self",
            "You cannot disable your own account or change your own role.",
        ));
    }
    let new_hash = match request.password {
        Some(password) => {
            check_password_strength(&password)?;
            Some(hash_password(password).await?)
        }
        None => None,
    };

    let mut tx = state.db.begin().await?;
    let user: Option<User> = sqlx::query_as(
        "UPDATE users SET
             disabled = COALESCE($2, disabled),
             role = COALESCE($3, role),
             password_hash = COALESCE($4, password_hash),
             must_change_password = must_change_password OR $4 IS NOT NULL
         WHERE id = $1
         RETURNING id, username, password_hash, role, must_change_password, disabled, created_at",
    )
    .bind(id)
    .bind(request.disabled)
    .bind(request.role.map(|role| role.as_str()))
    .bind(&new_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let user =
        user.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "No such user."))?;
    if new_hash.is_some() {
        sqlx::query("DELETE FROM sessions WHERE user_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(user.info()))
}
