//! The live game config, player state, and the command pipeline:
//! lock the player's row, apply the rule, save.

use anyhow::Context;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{ConfigResponse, StateResponse};
use neowar_shared::rules::{self, Command};
use neowar_shared::state::PlayerState;
use sqlx::types::Json as Stored;
use sqlx::{PgPool, Postgres, Transaction};

use crate::AppState;
use crate::auth::Active;
use crate::error::{ApiError, ApiResult};

/// The config version in force, loaded once at startup.
pub struct LiveConfig {
    pub version: i32,
    pub config: GameConfig,
}

impl LiveConfig {
    /// Loads the newest stored config. An empty table first gets
    /// `GameConfig::default()` as version 1.
    pub async fn load(db: &PgPool, now: DateTime<Utc>) -> anyhow::Result<Self> {
        sqlx::query(
            "INSERT INTO game_configs (version, config, updated_at)
             SELECT 1, $1, $2 WHERE NOT EXISTS (SELECT 1 FROM game_configs)
             ON CONFLICT DO NOTHING",
        )
        .bind(Stored(GameConfig::default()))
        .bind(now)
        .execute(db)
        .await?;

        let (version, Stored(config)): (i32, Stored<GameConfig>) = sqlx::query_as(
            "SELECT version, config FROM game_configs ORDER BY version DESC LIMIT 1",
        )
        .fetch_one(db)
        .await?;
        config
            .validate()
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("stored game config version {version} is not valid"))?;
        Ok(Self { version, config })
    }
}

/// Locks the player's row until the transaction ends and returns their state.
/// A user who has never played gets a new island first.
async fn lock_state(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    config: &GameConfig,
    now: DateTime<Utc>,
) -> ApiResult<PlayerState> {
    sqlx::query(
        "INSERT INTO players (user_id, state, updated_at) VALUES ($1, $2, $3)
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(Stored(PlayerState::new(config)))
    .bind(now)
    .execute(&mut **tx)
    .await?;
    let Stored(state): Stored<PlayerState> =
        sqlx::query_scalar("SELECT state FROM players WHERE user_id = $1 FOR UPDATE")
            .bind(user_id)
            .fetch_one(&mut **tx)
            .await?;
    Ok(state)
}

fn respond(state: &AppState, player: PlayerState) -> Json<StateResponse> {
    Json(StateResponse {
        state: player,
        server_time: state.clock.now(),
        config_version: state.config.version,
    })
}

pub async fn config(State(state): State<AppState>, _: Active) -> Json<ConfigResponse> {
    Json(ConfigResponse {
        version: state.config.version,
        config: state.config.config.clone(),
    })
}

pub async fn state(
    State(state): State<AppState>,
    Active(user): Active,
) -> ApiResult<Json<StateResponse>> {
    let mut tx = state.db.begin().await?;
    let player = lock_state(&mut tx, user.id, &state.config.config, state.clock.now()).await?;
    tx.commit().await?;
    Ok(respond(&state, player))
}

/// Applies one command. The row lock makes commands of one player run one
/// after another, so two requests can never both use the same unit.
pub async fn command(
    State(state): State<AppState>,
    Active(user): Active,
    Json(command): Json<Command>,
) -> ApiResult<Json<StateResponse>> {
    let now = state.clock.now();
    let mut tx = state.db.begin().await?;
    let mut player = lock_state(&mut tx, user.id, &state.config.config, now).await?;
    rules::apply(&mut player, &state.config.config, command).map_err(|error| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            error.code(),
            error.to_string(),
        )
    })?;
    sqlx::query("UPDATE players SET state = $1, updated_at = $2 WHERE user_id = $3")
        .bind(Stored(&player))
        .bind(now)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(respond(&state, player))
}
