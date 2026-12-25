//! The guest sandbox: a second world in its own database schema, served
//! under `/sandbox`. A visitor gets a guest account there without an admin,
//! plays for `sandbox.guest_minutes`, and is then removed with everything
//! they had. The only other players are computer players, which play by
//! sending the same commands a client would.
//!
//! The sandbox has its own connection pool whose search path names only its
//! schema, so nothing done there can read or change the real world.

use std::net::SocketAddr;

use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Duration, Utc};
use neowar_shared::config::{Branch, BuildingKind, GameConfig};
use neowar_shared::protocol::LoginResponse;
use neowar_shared::rules::{self, Command};
use neowar_shared::state::{PlayerState, UnitId};
use neowar_shared::world::{self, Mission, ObjectKind, StartMarch};
use sqlx::types::Json as Stored;
use sqlx::{Postgres, Transaction};

use crate::AppState;
use crate::auth::{self, Active, User};
use crate::error::{ApiError, ApiResult};
use crate::game::{lock_state, save_state};
use crate::rate_limit::client_address;

/// The schema the sandbox lives in.
pub const SCHEMA: &str = "sandbox";
/// Every account in the sandbox is made by the server and named with one of
/// these, so the name says what it is.
pub const GUEST_PREFIX: &str = "guest_";
pub const NPC_PREFIX: &str = "npc_";

/// One address starts at most one guest game in this many seconds.
const GUEST_START_SECONDS: i64 = 60;
/// Held while guests are counted, added and removed.
const GUEST_LOCK: i64 = 0x6e77_6775_6573;
/// How often guests whose time is up are removed and the computer players
/// make their moves.
const TICK_SECONDS: u64 = 15;

const SELECT_USER: &str = "SELECT id, username, password_hash, role, must_change_password, disabled, created_at FROM users ";

type Tx<'a> = Transaction<'a, Postgres>;

/// An account nobody can sign in to, with a new island that has no peace
/// shield: computer players raid guests, and guests raid them.
async fn create_account(
    tx: &mut Tx<'_>,
    username: &str,
    config: &GameConfig,
    created_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> ApiResult<User> {
    // An empty hash matches no password.
    let user: User = sqlx::query_as(
        "INSERT INTO users (username, password_hash, role, must_change_password, created_at)
         VALUES ($1, '', 'player', FALSE, $2)
         RETURNING id, username, password_hash, role, must_change_password, disabled, created_at",
    )
    .bind(username)
    .bind(created_at)
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query("INSERT INTO players (user_id, state, updated_at) VALUES ($1, $2, $3)")
        .bind(user.id)
        .bind(Stored(PlayerState::new(config)))
        .bind(now)
        .execute(&mut **tx)
        .await?;
    Ok(user)
}

async fn lock_guests(tx: &mut Tx<'_>) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(GUEST_LOCK)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Removes every guest whose session has ended, with their island, marches
/// and reports. Returns who they were.
async fn remove_finished_guests(tx: &mut Tx<'_>, now: DateTime<Utc>) -> ApiResult<Vec<i64>> {
    let gone = sqlx::query_scalar(
        "DELETE FROM users u WHERE u.username LIKE 'guest\\_%' AND NOT EXISTS
            (SELECT 1 FROM sessions s WHERE s.user_id = u.id AND s.expires_at > $1)
         RETURNING u.id",
    )
    .bind(now)
    .fetch_all(&mut **tx)
    .await?;
    Ok(gone)
}

/// `POST /sandbox/api/auth/guest`: a new guest account and its session.
pub async fn start_guest(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> ApiResult<Json<LoginResponse>> {
    let (live, now) = (state.config(), state.clock.now());
    let rules = &live.config.sandbox;
    let forwarded = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok());
    let address = client_address(peer.ip(), forwarded, state.trusted_proxy);
    {
        let mut starts = state.guest_starts.lock().unwrap();
        starts.retain(|_, at| now - *at < Duration::seconds(GUEST_START_SECONDS));
        if starts.contains_key(&address) {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "A guest game was just started from here. Try again in a minute.",
            ));
        }
    }

    let mut tx = state.db.begin().await?;
    lock_guests(&mut tx).await?;
    let gone = remove_finished_guests(&mut tx, now).await?;
    let playing: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE username LIKE 'guest\\_%'")
            .fetch_one(&mut *tx)
            .await?;
    if playing >= i64::from(rules.max_guests) {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "sandbox_full",
            "The sandbox is full. Try again in a few minutes.",
        ));
    }
    let token = auth::new_token();
    let username = format!("{GUEST_PREFIX}{}", &auth::new_token()[..10]);
    let user = create_account(&mut tx, &username, &live.config, now, now).await?;
    let seconds = i64::from(rules.guest_minutes) * 60;
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(auth::hash_token(&token))
    .bind(user.id)
    .bind(now)
    .bind(now + Duration::seconds(seconds))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    for id in gone {
        state.hub.close(id);
    }
    state.guest_starts.lock().unwrap().insert(address, now);
    Ok(Json(LoginResponse {
        token,
        user: user.info(),
        guest_seconds: Some(seconds as u64),
    }))
}

/// One pass of the sandbox: guests whose time is up are removed, the
/// computer players are brought to the number the config asks for, each one
/// too old starts again, and each makes its moves.
pub async fn tick(state: &AppState) -> ApiResult<()> {
    let (live, now) = (state.config(), state.clock.now());
    let rules = &live.config.sandbox;
    let mut tx = state.db.begin().await?;
    lock_guests(&mut tx).await?;
    let gone = remove_finished_guests(&mut tx, now).await?;

    let names: Vec<String> = (0..rules.npc_players)
        .map(|index| format!("{NPC_PREFIX}{:02}", index + 1))
        .collect();
    let reset = Duration::minutes(i64::from(rules.npc_reset_minutes));
    sqlx::query(
        "DELETE FROM users WHERE username LIKE 'npc\\_%'
         AND (username <> ALL($1) OR created_at <= $2)",
    )
    .bind(&names)
    .bind(now - reset)
    .execute(&mut *tx)
    .await?;
    let known: Vec<User> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_USER} WHERE username LIKE 'npc\\_%'"
    )))
    .fetch_all(&mut *tx)
    .await?;
    let nobody = known.is_empty();
    let mut players = Vec::new();
    for (index, name) in names.iter().enumerate() {
        if let Some(user) = known.iter().find(|user| &user.username == name) {
            players.push(user.clone());
            continue;
        }
        // The first time, their ages are spread over the reset interval,
        // so that guests find islands at every stage and the computer
        // players do not all start again in the same minute.
        let age = match nobody {
            true => reset * index as i32 / names.len() as i32,
            false => Duration::zero(),
        };
        players.push(create_account(&mut tx, name, &live.config, now - age, now).await?);
    }
    tx.commit().await?;
    for id in gone {
        state.hub.close(id);
    }

    for player in players {
        if let Err(error) = play(state, &live.config, &player).await {
            tracing::warn!("sandbox: {} could not move: {error:?}", player.username);
        }
    }
    Ok(())
}

/// Sends `command` as `user` if the rules would accept it.
async fn attempt(
    state: &AppState,
    config: &GameConfig,
    user: &User,
    island: &mut PlayerState,
    command: Command,
) -> ApiResult<bool> {
    if rules::check(island, config, &command, state.clock.now()).is_err() {
        return Ok(false);
    }
    let sent = crate::game::command(State(state.clone()), Active(user.clone()), Json(command));
    *island = sent.await?.0.state;
    Ok(true)
}

fn free_area(island: &PlayerState, size: u8) -> Option<(u8, u8)> {
    (0..island.grid_size)
        .flat_map(|y| (0..island.grid_size).map(move |x| (x, y)))
        .find(|(x, y)| island.area_free(*x, *y, size, None))
}

/// One computer player's turn. It plays like a careful player and only
/// through game commands: place, merge, fight the bandits it beats without
/// losses, heal, research, build, upgrade and train; then, with no march
/// out, raid a guest it can see or gather from the nearest field.
async fn play(state: &AppState, config: &GameConfig, user: &User) -> ApiResult<()> {
    let now = state.clock.now();
    // A computer player keeps no shield: a guest has only minutes to raid it.
    let mut tx = state.db.begin().await?;
    let (mut island, mut changed) = lock_state(&mut tx, user.id, config, now).await?;
    if island.shield_until.take().is_some() {
        changed = true;
    }
    if changed {
        save_state(&mut tx, user.id, &island, now).await?;
    }
    tx.commit().await?;

    for troop in island.reserve.clone() {
        if let Some((x, y)) = free_area(&island, 1) {
            let unit = troop.id;
            let place = Command::PlaceFromReserve { unit, x, y };
            attempt(state, config, user, &mut island, place).await?;
        }
    }
    loop {
        let pair = island.units.iter().find_map(|a| {
            let twin = island.units.iter().find(|b| {
                let merge = Command::MergeAll {
                    from: a.id,
                    to: b.id,
                };
                rules::check(&island, config, &merge, now).is_ok()
            })?;
            Some((a.id, twin.id))
        });
        let Some((from, to)) = pair else { break };
        let merge = Command::MergeAll { from, to };
        attempt(state, config, user, &mut island, merge).await?;
    }

    for camp in 0..island.camps.len() {
        let units = strongest(&island, island.force_size(config));
        let command = Command::AttackBandits { camp, units };
        let mut preview = island.clone();
        let expected = rules::apply(&mut preview, config, &command, now, 0);
        // Only fights that should be won without losing anyone.
        let safe = |battle: &rules::Battle| {
            battle.report.attacker_won && battle.wounded + battle.dead == 0
        };
        if expected.is_ok_and(|battle| battle.as_ref().is_some_and(safe)) {
            attempt(state, config, user, &mut island, command).await?;
        }
    }
    for wounded in island.wounded.clone() {
        let unit = wounded.troop.id;
        attempt(state, config, user, &mut island, Command::Heal { unit }).await?;
    }
    for node in &config.tech.nodes {
        let node = node.id.clone();
        attempt(state, config, user, &mut island, Command::Research { node }).await?;
    }
    for kind in BuildingKind::ALL {
        let size = config.buildings.spec(kind).size;
        if let Some((x, y)) = free_area(&island, size) {
            let build = Command::Build { kind, x, y };
            attempt(state, config, user, &mut island, build).await?;
        }
    }
    for building in island.buildings.clone() {
        let building = building.id;
        let upgrade = Command::Upgrade { building };
        attempt(state, config, user, &mut island, upgrade).await?;
    }
    for branch in Branch::ALL {
        for level in (1..=island.trainable_level(config, branch)).rev() {
            let train = Command::Train {
                branch,
                level,
                building: None,
            };
            while attempt(state, config, user, &mut island, train.clone()).await? {}
        }
    }

    send_a_march(state, config, user, &island).await
}

/// The ids of the `count` strongest units that are at home.
fn strongest(island: &PlayerState, count: usize) -> Vec<UnitId> {
    let mut home: Vec<_> = island
        .units
        .iter()
        .filter(|unit| unit.march.is_none())
        .collect();
    home.sort_by_key(|unit| std::cmp::Reverse(unit.level));
    home.iter().take(count).map(|unit| unit.id).collect()
}

/// With no march out: raids the nearest guest in sight who has played long
/// enough and has no shield, or else gathers from the nearest free field.
async fn send_a_march(
    state: &AppState,
    config: &GameConfig,
    user: &User,
    island: &PlayerState,
) -> ApiResult<()> {
    let units = strongest(island, island.force_size(config));
    if !island.marches.is_empty()
        || units.is_empty()
        || config.world.march_slots(island.hq_level()) == 0
    {
        return Ok(());
    }
    let now = state.clock.now();
    let view = crate::world::view(State(state.clone()), Active(user.clone()))
        .await?
        .0;
    let grace = Duration::minutes(i64::from(config.sandbox.npc_raid_after_minutes));
    let old_enough: Vec<String> = sqlx::query_scalar(
        "SELECT username FROM users WHERE username LIKE 'guest\\_%' AND created_at <= $1",
    )
    .bind(now - grace)
    .fetch_all(&state.db)
    .await?;

    let near = |object: &&world::WorldObject| {
        (world::distance(view.home.point(), object.cell.point()) * 1000.0) as i64
    };
    let guest = view
        .objects
        .iter()
        .filter(|object| match &object.kind {
            ObjectKind::Island {
                owner,
                own: false,
                shield_until,
            } => old_enough.contains(owner) && !shield_until.is_some_and(|until| until > now),
            _ => false,
        })
        .min_by_key(near);
    let field = view
        .objects
        .iter()
        .filter(|object| {
            matches!(
                object.kind,
                ObjectKind::Node {
                    occupied: false,
                    amount: 1..,
                    ..
                }
            )
        })
        .min_by_key(near);
    let (mission, target) = match (guest, field) {
        (Some(guest), _) => (Mission::Raid, guest.cell),
        (None, Some(field)) => (Mission::Gather, field.cell),
        (None, None) => return Ok(()),
    };
    let order = StartMarch {
        mission,
        target,
        units,
        hero: None,
    };
    // Refused when something changed meanwhile: the next turn tries again.
    let sent = crate::world::start_march(State(state.clone()), Active(user.clone()), Json(order));
    if let Err(error) = sent.await {
        tracing::debug!("sandbox: {} sent no march: {error:?}", user.username);
    }
    Ok(())
}

/// Starts the sandbox's background task. A failed pass is logged and tried
/// again at the next one.
pub fn spawn_loop(state: AppState) {
    tokio::spawn(async move {
        let mut tick_every = tokio::time::interval(std::time::Duration::from_secs(TICK_SECONDS));
        loop {
            tick_every.tick().await;
            if let Err(error) = tick(&state).await {
                tracing::error!("sandbox: {error:?}");
            }
        }
    });
}
