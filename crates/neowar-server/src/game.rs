//! The live game config, player state, and the command pipeline:
//! lock the player's row, settle its timers, apply the rule, save.

use anyhow::Context;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{ConfigResponse, ReportEntry, StateResponse};
use neowar_shared::rules::{self, Battle, Command};
use neowar_shared::state::PlayerState;
use sqlx::types::Json as Stored;
use sqlx::{PgPool, Postgres, Transaction};

use crate::AppState;
use crate::auth::Active;
use crate::error::{ApiError, ApiResult};

/// How many of a player's newest battle reports `GET /api/reports` returns.
const REPORTS_LISTED: i64 = 50;

/// One stored version of the game config.
pub struct LiveConfig {
    pub version: i32,
    pub config: GameConfig,
}

impl LiveConfig {
    /// Loads the newest stored config. An empty table first gets
    /// `GameConfig::default()` as version 1. A stored config that started
    /// from an older balance than this build's is followed by the build's
    /// defaults as a new version; the older versions stay in the table.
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

        let (version, config): (i32, serde_json::Value) = sqlx::query_as(
            "SELECT version, config FROM game_configs ORDER BY version DESC LIMIT 1",
        )
        .fetch_one(db)
        .await?;
        let config: GameConfig = serde_json::from_value(config).with_context(|| {
            format!(
                "stored game config version {version} does not fit this build; \
                 delete the rows of game_configs to start again from the defaults"
            )
        })?;
        config
            .validate()
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("stored game config version {version} is not valid"))?;
        if config.balance >= neowar_shared::config::BALANCE {
            return Ok(Self { version, config });
        }
        let (version, config) = (version + 1, GameConfig::default());
        sqlx::query(
            "INSERT INTO game_configs (version, config, updated_at) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(version)
        .bind(Stored(config.clone()))
        .bind(now)
        .execute(db)
        .await?;
        tracing::info!(
            version,
            "the stored game config was behind this build's balance; the defaults are now the newest version"
        );
        Ok(Self { version, config })
    }
}

/// Locks the player's row until the transaction ends and returns their
/// state, settled at `now`, and whether it differs from what is stored.
/// A user who has never played gets a new island first.
pub async fn lock_state(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    config: &GameConfig,
    now: DateTime<Utc>,
) -> ApiResult<(PlayerState, bool)> {
    sqlx::query(
        "INSERT INTO players (user_id, state, updated_at) VALUES ($1, $2, $3)
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(Stored(
        PlayerState::new(config).with_peace_shield(config, now),
    ))
    .bind(now)
    .execute(&mut **tx)
    .await?;
    let (stored, world_x): (serde_json::Value, Option<i32>) =
        sqlx::query_as("SELECT state, world_x FROM players WHERE user_id = $1 FOR UPDATE")
            .bind(user_id)
            .fetch_one(&mut **tx)
            .await?;
    // A new player, or one from before the world map existed.
    if world_x.is_none() {
        crate::world::place(tx, user_id, &config.world).await?;
    }

    // An island saved by an older build is brought forward, never replaced.
    let (mut state, migrated) = PlayerState::from_stored(stored, config).map_err(|error| {
        tracing::error!("user {user_id}: stored state is unreadable: {error}");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on the server.",
        )
    })?;
    if migrated {
        tracing::info!("user {user_id}: island from an older build brought forward");
    }
    let settled = rules::settle(&mut state, config, now);
    Ok((state, migrated || settled))
}

pub async fn save_state(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    state: &PlayerState,
    now: DateTime<Utc>,
) -> ApiResult<()> {
    sqlx::query("UPDATE players SET state = $1, updated_at = $2 WHERE user_id = $3")
        .bind(Stored(state))
        .bind(now)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn config(State(state): State<AppState>, _: Active) -> Json<ConfigResponse> {
    let live = state.config();
    Json(ConfigResponse {
        version: live.version,
        config: live.config.clone(),
    })
}

pub async fn state(
    State(state): State<AppState>,
    Active(user): Active,
) -> ApiResult<Json<StateResponse>> {
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    let (player, changed) = lock_state(&mut tx, user.id, &live.config, now).await?;
    if changed {
        save_state(&mut tx, user.id, &player, now).await?;
    }
    tx.commit().await?;
    Ok(Json(StateResponse {
        state: player,
        server_time: now,
        config_version: live.version,
        battle: None,
    }))
}

pub(crate) fn random_seed() -> u64 {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    u64::from_le_bytes(bytes)
}

/// Applies one command. The row lock makes commands of one player run one
/// after another, so two requests can never both use the same unit.
pub async fn command(
    State(state): State<AppState>,
    Active(user): Active,
    Json(command): Json<Command>,
) -> ApiResult<Json<StateResponse>> {
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    let (mut player, _) = lock_state(&mut tx, user.id, &live.config, now).await?;
    let battle =
        rules::apply(&mut player, &live.config, &command, now, random_seed()).map_err(|error| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                error.code(),
                error.to_string(),
            )
        })?;
    if let Some(battle) = &battle {
        sqlx::query(
            "INSERT INTO battle_reports (attacker_id, report, created_at) VALUES ($1, $2, $3)",
        )
        .bind(user.id)
        .bind(Stored(battle))
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    save_state(&mut tx, user.id, &player, now).await?;
    tx.commit().await?;
    Ok(Json(StateResponse {
        state: player,
        server_time: now,
        config_version: live.version,
        battle,
    }))
}

/// The caller's battle reports, newest first: the fights they started and
/// the raids on their island.
pub async fn reports(
    State(state): State<AppState>,
    Active(user): Active,
) -> ApiResult<Json<Vec<ReportEntry>>> {
    let rows: Vec<(i64, DateTime<Utc>, Stored<Battle>, bool)> = sqlx::query_as(
        "SELECT id, created_at, report, attacker_id <> $1 FROM battle_reports
         WHERE attacker_id = $1 OR defender_id = $1 ORDER BY id DESC LIMIT $2",
    )
    .bind(user.id)
    .bind(REPORTS_LISTED)
    .fetch_all(&state.db)
    .await?;
    let entries = rows
        .into_iter()
        .map(|(id, created_at, Stored(battle), defended)| ReportEntry {
            id,
            created_at,
            battle,
            defended,
        });
    Ok(Json(entries.collect()))
}
