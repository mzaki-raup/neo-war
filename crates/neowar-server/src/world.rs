//! The world map on the server: where islands go, what a player is shown of
//! the map, marches, and the two background loops that keep it going.
//!
//! Locks are always taken in this order: a march's row, the player rows it
//! needs (its owner's, and for a raid the defender's, the lower user id
//! first), then a world object. Placing and restocking hold the map lock.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Duration, Utc};
use neowar_shared::config::{GameConfig, NodeKind, WorldConfig};
use neowar_shared::protocol::{Event, StateResponse};
use neowar_shared::rules::{self, RuleError};
use neowar_shared::state::{PlayerState, Resources};
use neowar_shared::world::{
    self, Cell, MarchState, MarchView, Mission, ObjectKind, OwnMarch, Point, Sight, Spawn,
    StartMarch, WorldObject, WorldView,
};
use sqlx::types::Json as Stored;
use sqlx::{Postgres, Transaction};
use tracing::Instrument;

use crate::AppState;
use crate::auth::Active;
use crate::error::{ApiError, ApiResult};
use crate::game::{lock_state, random_seed, save_state};

type Tx<'a> = Transaction<'a, Postgres>;

/// Held by anything that puts an object on the map, so two of them never
/// choose the same cell or two islands too close together.
const MAP_LOCK: i64 = 0x6e65_6f77_6172;

async fn lock_map(tx: &mut Tx<'_>) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(MAP_LOCK)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Puts the player's island on the map. Their player row must be locked.
pub async fn place(tx: &mut Tx<'_>, user_id: i64, config: &WorldConfig) -> ApiResult<Cell> {
    lock_map(tx).await?;
    let rows: Vec<(String, i32, i32)> = sqlx::query_as("SELECT kind, x, y FROM world_objects")
        .fetch_all(&mut **tx)
        .await?;
    let cell_of = |(_, x, y): &(String, i32, i32)| Cell { x: *x, y: *y };
    let taken: HashSet<Cell> = rows.iter().map(cell_of).collect();
    let islands = rows.iter().filter(|(kind, ..)| kind == "island");
    let islands: Vec<Cell> = islands.map(cell_of).collect();

    let cell = world::place_island(config, &islands, &taken, random_seed()).ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "world_full",
            "The world has no room for another island.",
        )
    })?;
    sqlx::query("INSERT INTO world_objects (kind, x, y, owner_id) VALUES ('island', $1, $2, $3)")
        .bind(cell.x)
        .bind(cell.y)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE players SET world_x = $1, world_y = $2 WHERE user_id = $3")
        .bind(cell.x)
        .bind(cell.y)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(cell)
}

/// Where the player's island is. [`lock_state`] has placed it.
async fn home(tx: &mut Tx<'_>, user_id: i64) -> ApiResult<Cell> {
    let (x, y): (i32, i32) =
        sqlx::query_as("SELECT world_x, world_y FROM players WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&mut **tx)
            .await?;
    Ok(Cell { x, y })
}

#[derive(sqlx::FromRow)]
struct MarchRow {
    id: i64,
    owner_id: i64,
    owner: String,
    mission: String,
    state: String,
    target_x: i32,
    target_y: i32,
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
    cargo: Stored<Resources>,
    departed_at: DateTime<Utc>,
    next_event_at: DateTime<Utc>,
}

/// A query for [`MarchRow`]s; `$tail` is the rest of it.
macro_rules! select_marches {
    ($tail:literal) => {
        concat!(
            "SELECT m.id, m.owner_id, u.username AS owner, m.mission, m.state,
                    m.target_x, m.target_y, m.from_x, m.from_y, m.to_x, m.to_y,
                    m.cargo, m.departed_at, m.next_event_at
             FROM marches m JOIN users u ON u.id = m.owner_id ",
            $tail
        )
    };
}

impl MarchRow {
    fn state(&self) -> MarchState {
        MarchState::parse(&self.state).expect("the table allows only known states")
    }

    fn mission(&self) -> Mission {
        Mission::parse(&self.mission).expect("the table allows only known missions")
    }

    fn target(&self) -> Cell {
        Cell {
            x: self.target_x,
            y: self.target_y,
        }
    }

    fn position(&self, now: DateTime<Utc>) -> Point {
        let (from, to) = ((self.from_x, self.from_y), (self.to_x, self.to_y));
        world::position(from, to, self.departed_at, self.next_event_at, now)
    }

    /// The march as its owner is shown it.
    fn own_view(&self) -> MarchView {
        MarchView {
            id: self.id,
            owner: self.owner.clone(),
            state: self.state(),
            from: (self.from_x, self.from_y),
            to: (self.to_x, self.to_y),
            started_at: self.departed_at,
            arrives_at: self.next_event_at,
            own: Some(OwnMarch {
                mission: self.mission(),
                target: self.target(),
                cargo: self.cargo.0,
            }),
        }
    }

    /// The march as another player is shown it: only where it is now. Where
    /// it came from and where it is going may lie in that player's fog.
    fn foreign_view(&self, now: DateTime<Utc>) -> MarchView {
        let here = self.position(now);
        MarchView {
            id: self.id,
            owner: self.owner.clone(),
            state: self.state(),
            from: here,
            to: here,
            started_at: now,
            arrives_at: now,
            own: None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ObjectRow {
    id: i64,
    kind: String,
    x: i32,
    y: i32,
    level: i16,
    owner_id: Option<i64>,
    node: Option<String>,
    amount: i64,
    occupied_by: Option<i64>,
    username: Option<String>,
    shield_until: Option<DateTime<Utc>>,
}

/// A query for [`ObjectRow`]s; `$tail` is the rest of it.
macro_rules! select_objects {
    ($tail:literal) => {
        concat!(
            "SELECT o.id, o.kind, o.x, o.y, o.level, o.owner_id, o.node, o.amount,
                    o.occupied_by, u.username,
                    (p.state->>'shield_until')::timestamptz AS shield_until
             FROM world_objects o LEFT JOIN users u ON u.id = o.owner_id
                                  LEFT JOIN players p ON p.user_id = o.owner_id ",
            $tail
        )
    };
}

impl ObjectRow {
    /// The object as `viewer` is shown it; nothing for a row this build
    /// does not understand.
    fn object(self, viewer: i64) -> Option<WorldObject> {
        let kind = match self.kind.as_str() {
            "island" => ObjectKind::Island {
                owner: self.username?,
                own: self.owner_id == Some(viewer),
                shield_until: self.shield_until,
            },
            "pirates" => ObjectKind::Pirates {
                level: u8::try_from(self.level).ok()?,
            },
            "node" => ObjectKind::Node {
                kind: NodeKind::parse(self.node.as_deref()?)?,
                amount: u64::try_from(self.amount).ok()?,
                occupied: self.occupied_by.is_some(),
            },
            _ => return None,
        };
        let cell = Cell {
            x: self.x,
            y: self.y,
        };
        Some(WorldObject {
            id: self.id,
            cell,
            kind,
        })
    }
}

/// What the player can see at `now`. `own` are their marches.
fn sight(
    home: Cell,
    player: &PlayerState,
    config: &GameConfig,
    own: &[MarchRow],
    now: DateTime<Utc>,
) -> Sight {
    Sight {
        home,
        radius: world::vision_radius(player, config),
        marches: own.iter().map(|march| march.position(now)).collect(),
        march_radius: f64::from(config.world.march_vision),
    }
}

/// The objects inside `sight`. This is the fog: nothing gets to a client
/// that did not pass `sight.sees` here.
async fn visible_objects(
    tx: &mut Tx<'_>,
    viewer: i64,
    sight: &Sight,
) -> ApiResult<Vec<WorldObject>> {
    let home = (sight.home.point(), sight.radius);
    let marches = sight.marches.iter().map(|at| (*at, sight.march_radius));
    let mut seen = BTreeMap::new();
    for ((x, y), radius) in std::iter::once(home).chain(marches) {
        let rows: Vec<ObjectRow> = sqlx::query_as(select_objects!(
            "WHERE o.x BETWEEN $1 AND $2 AND o.y BETWEEN $3 AND $4"
        ))
        .bind((x - radius).floor() as i32)
        .bind((x + radius).ceil() as i32)
        .bind((y - radius).floor() as i32)
        .bind((y + radius).ceil() as i32)
        .fetch_all(&mut **tx)
        .await?;
        for object in rows.into_iter().filter_map(|row| row.object(viewer)) {
            if sight.sees(object.cell.point()) {
                seen.insert(object.id, object);
            }
        }
    }
    Ok(seen.into_values().collect())
}

/// Everything the caller can see of the map, and nothing else.
pub async fn view(
    State(state): State<AppState>,
    Active(user): Active,
) -> ApiResult<Json<WorldView>> {
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    let (player, changed) = lock_state(&mut tx, user.id, &live.config, now).await?;
    if changed {
        save_state(&mut tx, user.id, &player, now).await?;
    }
    let home = home(&mut tx, user.id).await?;
    let marches: Vec<MarchRow> = sqlx::query_as(select_marches!("ORDER BY m.id"))
        .fetch_all(&mut *tx)
        .await?;
    let (own, others): (Vec<MarchRow>, Vec<MarchRow>) = marches
        .into_iter()
        .partition(|march| march.owner_id == user.id);
    let sight = sight(home, &player, &live.config, &own, now);
    let objects = visible_objects(&mut tx, user.id, &sight).await?;
    tx.commit().await?;

    let others = others
        .iter()
        .filter(|march| sight.sees(march.position(now)));
    let marches = own
        .iter()
        .map(MarchRow::own_view)
        .chain(others.map(|march| march.foreign_view(now)))
        .collect();
    Ok(Json(WorldView {
        server_time: now,
        home,
        radius: sight.radius,
        march_radius: sight.march_radius,
        objects,
        marches,
    }))
}

fn refused(error: RuleError) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        error.code(),
        error.to_string(),
    )
}

/// Sends units from the caller's island to something they can see.
pub async fn start_march(
    State(state): State<AppState>,
    Active(user): Active,
    Json(order): Json<StartMarch>,
) -> ApiResult<Json<StateResponse>> {
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    let (mut player, _) = lock_state(&mut tx, user.id, &live.config, now).await?;
    let home = home(&mut tx, user.id).await?;
    let own: Vec<MarchRow> = sqlx::query_as(select_marches!("WHERE m.owner_id = $1"))
        .bind(user.id)
        .fetch_all(&mut *tx)
        .await?;
    let sight = sight(home, &player, &live.config, &own, now);

    // A target in the fog is refused exactly like an empty cell, so a march
    // order cannot be used to find out what the fog hides.
    let target: Option<ObjectRow> = sqlx::query_as(select_objects!("WHERE o.x = $1 AND o.y = $2"))
        .bind(order.target.x)
        .bind(order.target.y)
        .fetch_optional(&mut *tx)
        .await?;
    let target = target.and_then(|row| row.object(user.id));
    let mut shielded = false;
    let mut fellow_guest = false;
    let is_guest = |name: &str| state.is_sandbox && name.starts_with(crate::sandbox::GUEST_PREFIX);
    let fits = target
        .filter(|object| sight.sees(object.cell.point()))
        .is_some_and(|object| match (order.mission, object.kind) {
            (Mission::AttackPirates, ObjectKind::Pirates { .. }) => true,
            (
                Mission::Gather,
                ObjectKind::Node {
                    occupied, amount, ..
                },
            ) => !occupied && amount > 0,
            (
                Mission::Raid,
                ObjectKind::Island {
                    own: false,
                    shield_until,
                    owner,
                },
            ) => {
                shielded = shield_until.is_some_and(|until| until > now);
                fellow_guest = is_guest(&user.username) && is_guest(&owner);
                true
            }
            _ => false,
        });
    if !fits {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no_target",
            "There is nothing there for this march.",
        ));
    }
    // In the sandbox a guest fights the computer players only.
    if fellow_guest {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "target_is_guest",
            "That island belongs to another guest. Guests cannot raid each other.",
        ));
    }
    if shielded {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "target_shielded",
            "That island is under a shield and cannot be raided.",
        ));
    }

    let id: i64 = sqlx::query_scalar("SELECT nextval('marches_id_seq')")
        .fetch_one(&mut *tx)
        .await?;
    let hero = order.hero.as_deref();
    let start = match order.mission {
        Mission::Raid => rules::start_raid,
        Mission::AttackPirates | Mission::Gather => rules::start_march,
    };
    start(&mut player, &live.config, id, &order.units, hero).map_err(refused)?;
    let speed = rules::march_speed(&player, &live.config, id).expect("a march starts with units");
    let cells = world::distance(home.point(), order.target.point());
    let arrives = now + Duration::seconds(world::travel_seconds(cells, speed));
    sqlx::query(
        "INSERT INTO marches (id, owner_id, mission, state, target_x, target_y,
                              from_x, from_y, to_x, to_y, cargo, departed_at, next_event_at)
         VALUES ($1, $2, $3, 'outbound', $4, $5, $6, $7, $4, $5, $8, $9, $10)",
    )
    .bind(id)
    .bind(user.id)
    .bind(order.mission.as_str())
    .bind(order.target.x)
    .bind(order.target.y)
    .bind(f64::from(home.x))
    .bind(f64::from(home.y))
    .bind(Stored(Resources::default()))
    .bind(now)
    .bind(arrives)
    .execute(&mut *tx)
    .await?;
    save_state(&mut tx, user.id, &player, now).await?;
    tx.commit().await?;
    notify_watchers(&state, &live.config, home.point(), user.id, now).await;
    Ok(Json(StateResponse {
        state: player,
        server_time: now,
        config_version: live.version,
        battle: None,
    }))
}

/// Calls one of the caller's marches home. One on its way out turns around
/// where it is; one that is gathering leaves with what it has.
pub async fn recall(
    State(state): State<AppState>,
    Active(user): Active,
    Path(id): Path<i64>,
) -> ApiResult<Json<MarchView>> {
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    let march: Option<MarchRow> = sqlx::query_as(select_marches!(
        "WHERE m.id = $1 AND m.owner_id = $2 FOR UPDATE OF m"
    ))
    .bind(id)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await?;
    let march = march.ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "march_not_found",
            "That march is not out any more.",
        )
    })?;
    let (player, changed) = lock_state(&mut tx, user.id, &live.config, now).await?;
    if changed {
        save_state(&mut tx, user.id, &player, now).await?;
    }
    if player.march_units(id).next().is_none() {
        // Nobody to call home; the march loop clears the row. The lock on
        // it is given up before the answer goes out: a transaction that is
        // only dropped lets go a moment later, and the loop skips a march
        // that is still held.
        tx.rollback().await?;
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "march_not_found",
            "That march is not out any more.",
        ));
    }
    let home = home(&mut tx, user.id).await?;
    match march.state() {
        MarchState::Outbound => {
            // The way back takes as long as the way out did so far.
            let back = (now - march.departed_at).max(Duration::seconds(1));
            let leg = (march.position(now), now, now + back);
            turn_home(&mut tx, id, home, leg, &march.cargo.0).await?;
        }
        MarchState::Gathering => {
            stop_gathering(&mut tx, &march, &player, &live.config, home, now).await?;
        }
        MarchState::Returning => {
            // As above: the lock is given up before the answer goes out.
            tx.rollback().await?;
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "march_returning",
                "That march is already on its way home.",
            ));
        }
    }
    let march: MarchRow = sqlx::query_as(select_marches!("WHERE m.id = $1"))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    notify_watchers(&state, &live.config, march.position(now), user.id, now).await;
    Ok(Json(march.own_view()))
}

/// Sends a march home: from `leg.0`, leaving at `leg.1`, home at `leg.2`.
async fn turn_home(
    tx: &mut Tx<'_>,
    march: i64,
    home: Cell,
    leg: (Point, DateTime<Utc>, DateTime<Utc>),
    cargo: &Resources,
) -> ApiResult<()> {
    let ((x, y), leaves, arrives) = leg;
    sqlx::query(
        "UPDATE marches SET state = 'returning', from_x = $1, from_y = $2, to_x = $3, to_y = $4,
                            cargo = $5, departed_at = $6, next_event_at = $7
         WHERE id = $8",
    )
    .bind(x)
    .bind(y)
    .bind(f64::from(home.x))
    .bind(f64::from(home.y))
    .bind(Stored(cargo))
    .bind(leaves)
    .bind(arrives)
    .bind(march)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Sends a march home from its target at `at`, at its own speed. The march
/// must still have units.
async fn return_from_target(
    tx: &mut Tx<'_>,
    march: &MarchRow,
    player: &PlayerState,
    config: &GameConfig,
    home: Cell,
    cargo: &Resources,
    at: DateTime<Utc>,
) -> ApiResult<()> {
    let speed = rules::march_speed(player, config, march.id).expect("the march has units");
    let from = march.target().point();
    let seconds = world::travel_seconds(world::distance(from, home.point()), speed);
    let leg = (from, at, at + Duration::seconds(seconds));
    turn_home(tx, march.id, home, leg, cargo).await
}

/// A gathering march takes what it has gathered by `at` and leaves its node.
async fn stop_gathering(
    tx: &mut Tx<'_>,
    march: &MarchRow,
    player: &PlayerState,
    config: &GameConfig,
    home: Cell,
    at: DateTime<Utc>,
) -> ApiResult<()> {
    let node: Option<(i64, Option<String>, i64)> = sqlx::query_as(
        "SELECT id, node, amount FROM world_objects WHERE occupied_by = $1 FOR UPDATE",
    )
    .bind(march.id)
    .fetch_optional(&mut **tx)
    .await?;
    let mut cargo = march.cargo.0;
    if let Some((node, kind, left)) = node {
        let left = u64::try_from(left).unwrap_or(0);
        let kind = kind.as_deref().and_then(NodeKind::parse);
        let mut taken = 0;
        if let Some(spec) = kind.and_then(|kind| config.world.node(kind)) {
            let limit = left.min(rules::march_carry(player, config, march.id));
            let seconds = (at - march.departed_at).num_seconds();
            taken = world::gathered(spec.per_hour, seconds, limit);
            cargo.add(&world::cargo_of(spec.kind, taken));
        }
        // An emptied node that fills up again stays where it is, so the
        // fields around an island do not die out.
        if taken >= left && !kind.is_some_and(|kind| config.world.refills(kind)) {
            sqlx::query("DELETE FROM world_objects WHERE id = $1")
                .bind(node)
                .execute(&mut **tx)
                .await?;
        } else {
            sqlx::query("UPDATE world_objects SET amount = $1, occupied_by = NULL WHERE id = $2")
                .bind((left - taken) as i64)
                .bind(node)
                .execute(&mut **tx)
                .await?;
        }
    }
    return_from_target(tx, march, player, config, home, &cargo, at).await
}

/// Resolves every march whose next event is due, in time order, each in its
/// own transaction. Returns how many events were resolved. Safe to run from
/// several tasks or servers at once: a march one of them holds is skipped by
/// the others.
pub async fn run_due(state: &AppState) -> ApiResult<usize> {
    let (live, now) = (state.config(), state.clock.now());
    let mut resolved = 0;
    loop {
        let mut tx = state.db.begin().await?;
        let march: Option<MarchRow> = sqlx::query_as(select_marches!(
            "WHERE m.next_event_at <= $1 ORDER BY m.next_event_at, m.id LIMIT 1
             FOR UPDATE OF m SKIP LOCKED"
        ))
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(march) = march else {
            return Ok(resolved);
        };
        // Whatever is logged while this step is resolved carries the march.
        let span = tracing::info_span!("march", id = march.id, owner = march.owner_id);
        let fight = resolve(&mut tx, &march, &live.config, now)
            .instrument(span.clone())
            .await?;
        tx.commit().await?;
        resolved += 1;
        state.metrics.march_steps.fetch_add(1, Ordering::Relaxed);
        tracing::info!(parent: &span, fought = fight.is_some(), "resolved");

        let owner = march.owner_id;
        state.hub.send(owner, Event::StateChanged);
        state.hub.send(owner, Event::WorldChanged);
        if let Some(fight) = fight {
            state.hub.send(owner, Event::BattleReport);
            // A raided player learns of it at once when connected.
            if let Some(defender) = fight.defender {
                state.hub.send(defender, Event::StateChanged);
                state.hub.send(defender, Event::BattleReport);
            }
        }
        // The event happened where this leg of the march ended.
        let place = (march.to_x, march.to_y);
        notify_watchers(state, &live.config, place, owner, now).await;
    }
}

/// Tells every connected player who can see `place`, except `actor`, that
/// their view of the map changed. A failure only costs the hint.
async fn notify_watchers(
    state: &AppState,
    config: &GameConfig,
    place: Point,
    actor: i64,
    now: DateTime<Utc>,
) {
    for user in state.hub.users() {
        if user != actor && sees(state, config, user, place, now).await.unwrap_or(false) {
            state.hub.send(user, Event::WorldChanged);
        }
    }
}

/// Whether `place` is inside what `user` can see right now.
async fn sees(
    state: &AppState,
    config: &GameConfig,
    user: i64,
    place: Point,
    now: DateTime<Utc>,
) -> ApiResult<bool> {
    let row: Option<(Stored<PlayerState>, i32, i32)> = sqlx::query_as(
        "SELECT state, world_x, world_y FROM players
         WHERE user_id = $1 AND world_x IS NOT NULL",
    )
    .bind(user)
    .fetch_optional(&state.db)
    .await?;
    let Some((Stored(player), x, y)) = row else {
        return Ok(false);
    };
    let own: Vec<MarchRow> = sqlx::query_as(select_marches!("WHERE m.owner_id = $1"))
        .bind(user)
        .fetch_all(&state.db)
        .await?;
    Ok(sight(Cell { x, y }, &player, config, &own, now).sees(place))
}

/// A fight a march had, and the player it raided if it was a raid.
struct Fight {
    defender: Option<i64>,
}

/// One event of one march. Whatever happens is dated at the moment it was
/// due, not at `now`, so a server that was down delays nothing that follows.
/// Returns the fight, if the march fought.
async fn resolve(
    tx: &mut Tx<'_>,
    march: &MarchRow,
    config: &GameConfig,
    now: DateTime<Utc>,
) -> ApiResult<Option<Fight>> {
    let at = march.next_event_at;
    let owner = march.owner_id;
    // A raid that arrives needs the island's owner as well. Two players'
    // rows are always locked lower id first, so two raids crossing each
    // other cannot wait on each other for ever.
    let arriving = (march.state(), march.mission()) == (MarchState::Outbound, Mission::Raid);
    let island: Option<(i64, String)> = match arriving {
        true => {
            sqlx::query_as(
                "SELECT o.owner_id, u.username FROM world_objects o
                 JOIN users u ON u.id = o.owner_id
                 WHERE o.x = $1 AND o.y = $2 AND o.kind = 'island' AND o.owner_id <> $3",
            )
            .bind(march.target_x)
            .bind(march.target_y)
            .bind(owner)
            .fetch_optional(&mut **tx)
            .await?
        }
        false => None,
    };
    let mut defence = None;
    if let Some((defender, name)) = island.as_ref().filter(|(id, _)| *id < owner) {
        let (island, _) = lock_state(tx, *defender, config, now).await?;
        defence = Some((*defender, name.as_str(), island));
    }
    let (mut player, _) = lock_state(tx, owner, config, now).await?;
    if let Some((defender, name)) = island.as_ref().filter(|(id, _)| *id > owner) {
        let (island, _) = lock_state(tx, *defender, config, now).await?;
        defence = Some((*defender, name.as_str(), island));
    }
    let home = home(tx, owner).await?;
    let target = march.target();
    let nothing = Resources::default();
    // A march whose units are gone (the island was replaced by a newer
    // build's, say) has nobody to walk anywhere: it ends here.
    if player.march_units(march.id).next().is_none() {
        rules::finish_march(&mut player, march.id, &march.cargo.0);
        delete_march(tx, march.id).await?;
        save_state(tx, owner, &player, now).await?;
        return Ok(None);
    }
    let mut fought = None;

    match (march.state(), march.mission()) {
        (MarchState::Returning, _) => {
            rules::finish_march(&mut player, march.id, &march.cargo.0);
            delete_march(tx, march.id).await?;
        }
        (MarchState::Gathering, _) => {
            stop_gathering(tx, march, &player, config, home, at).await?;
        }
        (MarchState::Outbound, Mission::AttackPirates) => {
            // Another march may have beaten the camp first.
            let camp: Option<(i64, i16)> = sqlx::query_as(
                "SELECT id, level FROM world_objects
                 WHERE x = $1 AND y = $2 AND kind = 'pirates' FOR UPDATE",
            )
            .bind(target.x)
            .bind(target.y)
            .fetch_optional(&mut **tx)
            .await?;
            let battle = camp.and_then(|(camp, level)| {
                let level = u8::try_from(level).ok()?;
                let seed = random_seed();
                let battle = rules::fight_pirates(&mut player, config, march.id, level, seed)?;
                Some((camp, battle))
            });
            let mut cargo = nothing;
            if let Some((camp, battle)) = battle {
                fought = Some(Fight { defender: None });
                sqlx::query(
                    "INSERT INTO battle_reports (attacker_id, report, created_at)
                     VALUES ($1, $2, $3)",
                )
                .bind(owner)
                .bind(Stored(&battle))
                .bind(at)
                .execute(&mut **tx)
                .await?;
                if battle.report.attacker_won {
                    sqlx::query("DELETE FROM world_objects WHERE id = $1")
                        .bind(camp)
                        .execute(&mut **tx)
                        .await?;
                }
                cargo = battle.loot;
            }
            if player.march_units(march.id).next().is_some() {
                return_from_target(tx, march, &player, config, home, &cargo, at).await?;
            } else {
                // Nobody is left to come home.
                rules::finish_march(&mut player, march.id, &nothing);
                delete_march(tx, march.id).await?;
            }
        }
        (MarchState::Outbound, Mission::Raid) => {
            // The island may be gone, or under a shield since the order.
            let mut cargo = nothing;
            if let Some((defender, name, mut island)) = defence {
                let names = (march.owner.as_str(), name);
                let seed = random_seed();
                let battle =
                    rules::fight_raid(&mut player, &mut island, config, march.id, names, at, seed);
                if let Some(battle) = battle {
                    fought = Some(Fight {
                        defender: Some(defender),
                    });
                    sqlx::query(
                        "INSERT INTO battle_reports (attacker_id, defender_id, report, created_at)
                         VALUES ($1, $2, $3, $4)",
                    )
                    .bind(owner)
                    .bind(defender)
                    .bind(Stored(&battle))
                    .bind(at)
                    .execute(&mut **tx)
                    .await?;
                    save_state(tx, defender, &island, now).await?;
                    cargo = battle.loot;
                }
            }
            if player.march_units(march.id).next().is_some() {
                return_from_target(tx, march, &player, config, home, &cargo, at).await?;
            } else {
                rules::finish_march(&mut player, march.id, &nothing);
                delete_march(tx, march.id).await?;
            }
        }
        (MarchState::Outbound, Mission::Gather) => {
            // Another march may have got there first, or emptied the node.
            let node: Option<(i64, Option<String>, i64)> = sqlx::query_as(
                "SELECT id, node, amount FROM world_objects
                 WHERE x = $1 AND y = $2 AND kind = 'node' AND occupied_by IS NULL FOR UPDATE",
            )
            .bind(target.x)
            .bind(target.y)
            .fetch_optional(&mut **tx)
            .await?;
            let carry = rules::march_carry(&player, config, march.id);
            let plan = node.and_then(|(node, kind, left)| {
                let spec = config.world.node(NodeKind::parse(kind.as_deref()?)?)?;
                let amount = u64::try_from(left).ok()?.min(carry);
                (amount > 0).then(|| (node, world::gather_seconds(amount, spec.per_hour)))
            });
            match plan {
                Some((node, seconds)) => {
                    sqlx::query("UPDATE world_objects SET occupied_by = $1 WHERE id = $2")
                        .bind(march.id)
                        .bind(node)
                        .execute(&mut **tx)
                        .await?;
                    sqlx::query(
                        "UPDATE marches SET state = 'gathering', from_x = to_x, from_y = to_y,
                                            departed_at = $1, next_event_at = $2
                         WHERE id = $3",
                    )
                    .bind(at)
                    .bind(at + Duration::seconds(seconds))
                    .bind(march.id)
                    .execute(&mut **tx)
                    .await?;
                }
                None => {
                    return_from_target(tx, march, &player, config, home, &nothing, at).await?;
                }
            }
        }
    }
    save_state(tx, owner, &player, now).await?;
    Ok(fought)
}

async fn delete_march(tx: &mut Tx<'_>, id: i64) -> ApiResult<()> {
    sqlx::query("DELETE FROM marches WHERE id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Fills up every gold, food and oil node that nobody is gathering from,
/// when `world.node_refresh_minutes` have passed since the last time. A
/// node gets a new amount from its range, and never less than it holds.
async fn refresh_nodes(state: &AppState, tx: &mut Tx<'_>, world: &WorldConfig) -> ApiResult<()> {
    let now = state.clock.now().timestamp();
    let every = i64::from(world.node_refresh_minutes) * 60;
    if every == 0 || now - state.nodes_refreshed_at.load(Ordering::Relaxed) < every {
        return Ok(());
    }
    fill_nodes(tx, world).await?;
    state.nodes_refreshed_at.store(now, Ordering::Relaxed);
    Ok(())
}

/// Gives every node that refills and that nobody is gathering from a new
/// amount from its range, never less than it holds.
async fn fill_nodes(tx: &mut Tx<'_>, world: &WorldConfig) -> ApiResult<()> {
    for kind in NodeKind::ALL
        .into_iter()
        .filter(|kind| world.refills(*kind))
    {
        let Some(spec) = world.node(kind) else {
            continue;
        };
        let (min, max) = (spec.amount.min as i64, spec.amount.max as i64);
        sqlx::query(
            "UPDATE world_objects
             SET amount = GREATEST(amount, $1 + floor(random() * ($2 - $1 + 1))::bigint)
             WHERE kind = 'node' AND node = $3 AND occupied_by IS NULL",
        )
        .bind(min)
        .bind(max)
        .bind(kind.as_str())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// What a server does once when it starts, before the map is restocked:
/// every field that refills is full, and on every island the bandit camps
/// that were beaten are back.
pub async fn refresh_at_start(state: &AppState) -> ApiResult<()> {
    let (live, now) = (state.config(), state.clock.now());
    let mut tx = state.db.begin().await?;
    lock_map(&mut tx).await?;
    fill_nodes(&mut tx, &live.config.world).await?;
    tx.commit().await?;

    let players: Vec<i64> = sqlx::query_scalar("SELECT user_id FROM players ORDER BY user_id")
        .fetch_all(&state.db)
        .await?;
    for player in players {
        let mut tx = state.db.begin().await?;
        let (mut island, mut changed) = lock_state(&mut tx, player, &live.config, now).await?;
        for camp in &mut island.camps {
            if camp.respawn_at.is_some() {
                camp.respawn_at = Some(now);
                changed = true;
            }
        }
        if changed {
            rules::settle(&mut island, &live.config, now);
            save_state(&mut tx, player, &island, now).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Adds pirate camps and resource nodes until the map holds as many as the
/// config asks for, and fills the nodes up when their time has come.
/// Returns how many were added.
pub async fn populate(state: &AppState) -> ApiResult<usize> {
    let live = state.config();
    let mut tx = state.db.begin().await?;
    lock_map(&mut tx).await?;
    refresh_nodes(state, &mut tx, &live.config.world).await?;
    let rows: Vec<(String, Option<String>, i32, i32)> =
        sqlx::query_as("SELECT kind, node, x, y FROM world_objects")
            .fetch_all(&mut *tx)
            .await?;
    let taken: HashSet<Cell> = rows.iter().map(|&(.., x, y)| Cell { x, y }).collect();
    let pirates = rows.iter().filter(|(kind, ..)| kind == "pirates").count();
    let nodes: Vec<(NodeKind, u32)> = NodeKind::ALL
        .into_iter()
        .map(|kind| {
            let of_kind = |(_, node, ..): &&(String, Option<String>, i32, i32)| {
                node.as_deref() == Some(kind.as_str())
            };
            (kind, rows.iter().filter(of_kind).count() as u32)
        })
        .collect();

    let world = &live.config.world;
    let mut spawns = world::restock(world, pirates as u32, &nodes, &taken, random_seed());
    // Then the fields each island must have in sight, counting those
    // already there and those just placed.
    let cell_of = |&(.., x, y): &(String, Option<String>, i32, i32)| Cell { x, y };
    let islands: Vec<Cell> = rows
        .iter()
        .filter(|(kind, ..)| kind == "island")
        .map(cell_of)
        .collect();
    let mut fields: Vec<(NodeKind, Cell)> = rows
        .iter()
        .filter_map(|row| Some((NodeKind::parse(row.1.as_deref()?)?, cell_of(row))))
        .collect();
    let mut taken = taken;
    for (cell, spawn) in &spawns {
        taken.insert(*cell);
        if let Spawn::Node { kind, .. } = spawn {
            fields.push((*kind, *cell));
        }
    }
    spawns.extend(world::fields_near_islands(
        world,
        &islands,
        &fields,
        &taken,
        random_seed(),
    ));
    // And, when their time has come, the pirate camps each island must
    // have in sight.
    let now = state.clock.now().timestamp();
    let every = i64::from(world.pirate_refresh_minutes) * 60;
    let due = every > 0 && now - state.pirates_refreshed_at.load(Ordering::Relaxed) >= every;
    if due {
        // The camps beside an island are ones its owner can take on.
        let owners: Vec<(i32, i32, i64)> = sqlx::query_as(
            "SELECT world_x, world_y, COALESCE((state->>'xp')::bigint, 0) FROM players
             WHERE world_x IS NOT NULL AND world_y IS NOT NULL",
        )
        .fetch_all(&mut *tx)
        .await?;
        let owners: Vec<(Cell, u8)> = owners
            .into_iter()
            .map(|(x, y, xp)| {
                let level = live.config.progression.level(xp.max(0) as u64);
                (Cell { x, y }, world::pirates_for(world, level))
            })
            .collect();
        let old: Vec<(i32, i32, i16)> =
            sqlx::query_as("SELECT x, y, level FROM world_objects WHERE kind = 'pirates'")
                .fetch_all(&mut *tx)
                .await?;
        let mut camps: Vec<(Cell, u8)> = old
            .into_iter()
            .map(|(x, y, level)| (Cell { x, y }, level.clamp(0, 255) as u8))
            .collect();
        for (cell, spawn) in &spawns {
            if let Spawn::Pirates { level } = spawn {
                camps.push((*cell, *level));
            }
        }
        taken.extend(spawns.iter().map(|(cell, _)| *cell));
        let near = world::pirates_near_islands(world, &owners, &camps, &taken, random_seed());
        spawns.extend(near);
    }
    let (mut kinds, mut xs, mut ys) = (Vec::new(), Vec::new(), Vec::new());
    let (mut levels, mut node_kinds, mut amounts) = (Vec::new(), Vec::new(), Vec::new());
    for (cell, spawn) in &spawns {
        xs.push(cell.x);
        ys.push(cell.y);
        let (kind, level, node, amount) = match *spawn {
            Spawn::Pirates { level } => ("pirates", i16::from(level), None, 0),
            Spawn::Node { kind, amount } => ("node", 0, Some(kind.as_str()), amount as i64),
        };
        kinds.push(kind);
        levels.push(level);
        node_kinds.push(node);
        amounts.push(amount);
    }
    sqlx::query(
        "INSERT INTO world_objects (kind, x, y, level, node, amount)
         SELECT * FROM UNNEST($1::text[], $2::int[], $3::int[], $4::smallint[], $5::text[],
                              $6::bigint[])",
    )
    .bind(kinds)
    .bind(xs)
    .bind(ys)
    .bind(levels)
    .bind(node_kinds)
    .bind(amounts)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if due {
        state.pirates_refreshed_at.store(now, Ordering::Relaxed);
    }
    Ok(spawns.len())
}

/// Starts the two background tasks: marches are resolved once a second, and
/// the map is restocked once a minute. A failed pass is logged and tried
/// again at the next one.
pub fn spawn_loops(state: AppState) {
    let marches = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            tick.tick().await;
            // In a task of its own, so that a panic costs one pass and not
            // the loop.
            let pass = marches.clone();
            let failed = match tokio::spawn(async move { run_due(&pass).await }).await {
                Ok(Ok(_)) => continue,
                Ok(Err(error)) => format!("{error:?}"),
                Err(panic) => panic.to_string(),
            };
            tracing::error!("march loop: {failed}");
            marches
                .metrics
                .march_failures
                .fetch_add(1, Ordering::Relaxed);
        }
    });
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            tick.tick().await;
            if let Err(error) = populate(&state).await {
                tracing::error!("populator: {error:?}");
            }
        }
    });
}
