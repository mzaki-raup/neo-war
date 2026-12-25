//! `/api/admin` handlers. Every one takes the [`Admin`] extractor.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{
    ConfigResponse, ConfigVersionInfo, CreateUserRequest, MetricsResponse, SaveConfigRequest,
    SetXpRequest, StateResponse, UpdateUserRequest, UserInfo,
};
use neowar_shared::state::Resources;
use sqlx::types::Json as Stored;

use crate::AppState;
use crate::auth::{Admin, User, check_password_strength, hash_password, normalize_username};
use crate::error::{ApiError, ApiResult};
use crate::game::{self, LiveConfig};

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
    if new_hash.is_some() || user.disabled {
        state.hub.close(id);
    }
    Ok(Json(user.info()))
}

// --- Game config -----------------------------------------------------------

/// Every stored config version, newest first.
pub async fn config_history(
    State(state): State<AppState>,
    _: Admin,
) -> ApiResult<Json<Vec<ConfigVersionInfo>>> {
    let rows: Vec<(i32, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT c.version, u.username, c.updated_at
         FROM game_configs c LEFT JOIN users u ON u.id = c.updated_by
         ORDER BY c.version DESC",
    )
    .fetch_all(&state.db)
    .await?;
    let history = rows
        .into_iter()
        .map(|(version, updated_by, updated_at)| ConfigVersionInfo {
            version,
            updated_by,
            updated_at,
        });
    Ok(Json(history.collect()))
}

/// The content of one stored version, for looking at it or rolling back to it.
pub async fn config_version(
    State(state): State<AppState>,
    _: Admin,
    Path(version): Path<i32>,
) -> ApiResult<Json<ConfigResponse>> {
    let config: Option<Stored<GameConfig>> =
        sqlx::query_scalar("SELECT config FROM game_configs WHERE version = $1")
            .bind(version)
            .fetch_optional(&state.db)
            .await?;
    let Stored(config) = config.ok_or_else(not_found)?;
    Ok(Json(ConfigResponse { version, config }))
}

/// Saves a new config version and puts it in force at once.
pub async fn save_config(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Json(request): Json<SaveConfigRequest>,
) -> ApiResult<Json<ConfigResponse>> {
    request
        .config
        .validate()
        .map_err(|problem| ApiError::invalid("invalid_config", problem))?;

    // The insert only happens while `base_version` is still the newest; the
    // primary key settles two saves racing from the same base.
    let version = request.base_version + 1;
    let inserted = sqlx::query(
        "INSERT INTO game_configs (version, config, updated_by, updated_at)
         SELECT $1, $2, $3, $4
         WHERE (SELECT max(version) FROM game_configs) = $5
         ON CONFLICT DO NOTHING",
    )
    .bind(version)
    .bind(Stored(&request.config))
    .bind(admin.id)
    .bind(state.clock.now())
    .bind(request.base_version)
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "config_conflict",
            "Someone saved a newer config. Reload it and apply your change again.",
        ));
    }
    state.set_config(LiveConfig {
        version,
        config: request.config.clone(),
    });
    state
        .hub
        .send_all(neowar_shared::protocol::Event::ConfigChanged);
    Ok(Json(ConfigResponse {
        version,
        config: request.config,
    }))
}

// --- Players ---------------------------------------------------------------

fn not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "There is no such entry.",
    )
}

/// What an admin does to a player's island.
enum Change {
    Add(Resources),
    Set(Resources),
    Xp(u64),
    Tech(BTreeMap<String, u8>),
}

/// Loads a player's island for an admin, making `change` to it if given.
async fn inspect(
    state: &AppState,
    user_id: i64,
    change: Option<Change>,
) -> ApiResult<Json<StateResponse>> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
        .bind(user_id)
        .fetch_one(&state.db)
        .await?;
    if !exists {
        return Err(not_found());
    }
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    let (mut player, changed) = game::lock_state(&mut tx, user_id, &live.config, now).await?;
    match &change {
        Some(Change::Add(grant)) => player.resources.add(grant),
        Some(Change::Set(resources)) => player.resources = *resources,
        Some(Change::Xp(xp)) => player.xp = *xp,
        Some(Change::Tech(levels)) => {
            for (id, level) in levels {
                let known = live.config.tech.node(id);
                if known.is_none_or(|node| *level > node.max_level()) {
                    return Err(ApiError::invalid(
                        "invalid_research",
                        format!("There is no research \"{id}\" with a level {level}."),
                    ));
                }
            }
            player.tech = levels.clone();
            player.tech.retain(|_, level| *level > 0);
            // A research under way would add a level to what was just set.
            player.research = None;
        }
        None => {}
    }
    if changed || change.is_some() {
        game::save_state(&mut tx, user_id, &player, now).await?;
    }
    tx.commit().await?;
    Ok(Json(StateResponse {
        state: player,
        server_time: now,
        config_version: live.version,
        battle: None,
    }))
}

pub async fn player_state(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<StateResponse>> {
    inspect(&state, id, None).await
}

/// Adds resources and items to a player, for testing and support.
pub async fn grant(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Json(grant): Json<Resources>,
) -> ApiResult<Json<StateResponse>> {
    inspect(&state, id, Some(Change::Add(grant))).await
}

/// Sets what a player owns to exactly these amounts.
pub async fn set_resources(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Json(resources): Json<Resources>,
) -> ApiResult<Json<StateResponse>> {
    inspect(&state, id, Some(Change::Set(resources))).await
}

/// Sets a player's XP, and with it their level. What they already built
/// stays, even where it now stands above what their level allows.
pub async fn set_xp(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Json(request): Json<SetXpRequest>,
) -> ApiResult<Json<StateResponse>> {
    inspect(&state, id, Some(Change::Xp(request.xp))).await
}

/// Sets the level of every research a player has: a node left out is not
/// researched. Each level is checked against the live config; what the
/// node requires, the HQ and the Tech Center are not, for this is an admin
/// deciding, not a player researching.
pub async fn set_tech(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Json(levels): Json<BTreeMap<String, u8>>,
) -> ApiResult<Json<StateResponse>> {
    inspect(&state, id, Some(Change::Tech(levels))).await
}

/// What the server is doing: counts read from the database now, and the
/// counts kept in memory since the start.
pub async fn metrics(State(state): State<AppState>, _: Admin) -> ApiResult<Json<MetricsResponse>> {
    let (accounts, disabled_accounts): (i64, i64) =
        sqlx::query_as("SELECT count(*), count(*) FILTER (WHERE disabled) FROM users")
            .fetch_one(&state.db)
            .await?;
    let marches: i64 = sqlx::query_scalar("SELECT count(*) FROM marches")
        .fetch_one(&state.db)
        .await?;
    let metrics = &state.metrics;
    let count = |counter: &std::sync::atomic::AtomicU64| counter.load(Ordering::Relaxed);
    Ok(Json(MetricsResponse {
        server_time: state.clock.now(),
        started_at: metrics.started_at,
        accounts: accounts as u64,
        disabled_accounts: disabled_accounts as u64,
        connected: state.hub.users().len() as u64,
        marches: marches as u64,
        requests: count(&metrics.requests),
        client_errors: count(&metrics.client_errors),
        server_errors: count(&metrics.server_errors),
        request_ms: count(&metrics.request_ms),
        march_steps: count(&metrics.march_steps),
        march_failures: count(&metrics.march_failures),
    }))
}
