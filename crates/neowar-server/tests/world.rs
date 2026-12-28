mod common;

use std::collections::BTreeSet;

use chrono::Duration;
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_server::world::{populate, refresh_at_start, run_due};
use neowar_shared::config::{Branch, BuildingKind, GameConfig, NodeKind, Stack};
use neowar_shared::protocol::{Role, SaveConfigRequest};
use neowar_shared::state::{Building, PlayerState, Resources, UnitId};
use neowar_shared::world::{
    Cell, MarchState, Mission, ObjectKind, Point, StartMarch, WorldView, distance,
};

/// A new player. With `hq`, an HQ of that level stands on their island, as
/// if they had built it: marches need one.
async fn player(app: &TestApp, admin: &Client, name: &str, hq: u8) -> (i64, Client) {
    let (info, client) = app.user(admin, name, Role::Player).await;
    let mut state = client.get_state().await.unwrap().state;
    if hq > 0 {
        state.buildings.push(Building {
            id: 0,
            kind: BuildingKind::Hq,
            level: hq,
            size: 2,
            x: 0,
            y: 3,
            busy_until: None,
            rising: 0,
        });
        state.next_building_id = 1;
        let stored = serde_json::to_value(&state).unwrap();
        sqlx::query("UPDATE players SET state = $1 WHERE user_id = $2")
            .bind(stored)
            .bind(info.id)
            .execute(&app.db)
            .await
            .unwrap();
    }
    (info.id, client)
}

/// Saves a config in which a level 1 pirate camp is a single army unit, so
/// that who wins does not depend on luck.
async fn weak_pirates(admin: &Client) -> GameConfig {
    let mut config = walking_config();
    config.world.pirates[0].force = vec![Stack {
        branch: Branch::Army,
        level: 1,
        special: false,
        count: 1,
    }];
    let request = SaveConfigRequest {
        base_version: 1,
        config: config.clone(),
    };
    admin.save_config(&request).await.unwrap();
    config
}

fn offset(from: Cell, x: i32, y: i32) -> Cell {
    Cell {
        x: from.x + x,
        y: from.y + y,
    }
}

/// Puts a pirate camp on a cell, replacing what was there.
async fn put_pirates(app: &TestApp, cell: Cell, level: i16) {
    clear(app, cell).await;
    sqlx::query("INSERT INTO world_objects (kind, x, y, level) VALUES ('pirates', $1, $2, $3)")
        .bind(cell.x)
        .bind(cell.y)
        .bind(level)
        .execute(&app.db)
        .await
        .unwrap();
}

/// Puts a gold node on a cell, replacing what was there.
async fn put_gold(app: &TestApp, cell: Cell, amount: i64) {
    clear(app, cell).await;
    sqlx::query(
        "INSERT INTO world_objects (kind, x, y, node, amount) VALUES ('node', $1, $2, 'gold', $3)",
    )
    .bind(cell.x)
    .bind(cell.y)
    .bind(amount)
    .execute(&app.db)
    .await
    .unwrap();
}

/// Empties a cell of anything but an island.
async fn clear(app: &TestApp, cell: Cell) {
    sqlx::query("DELETE FROM world_objects WHERE x = $1 AND y = $2 AND kind <> 'island'")
        .bind(cell.x)
        .bind(cell.y)
        .execute(&app.db)
        .await
        .unwrap();
}

/// Moves a player's island, replacing what was on the cell.
async fn move_island(app: &TestApp, user: i64, cell: Cell) {
    clear(app, cell).await;
    for table in [
        "world_objects SET x = $1, y = $2 WHERE owner_id",
        "players SET world_x = $1, world_y = $2 WHERE user_id",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} = $3")))
            .bind(cell.x)
            .bind(cell.y)
            .bind(user)
            .execute(&app.db)
            .await
            .unwrap();
    }
}

fn first_units(state: &PlayerState, count: usize) -> Vec<UnitId> {
    state.units.iter().take(count).map(|unit| unit.id).collect()
}

async fn march(player: &Client, mission: Mission, target: Cell, count: usize) -> PlayerState {
    let state = player.get_state().await.unwrap().state;
    let order = StartMarch {
        mission,
        target,
        units: first_units(&state, count),
        hero: None,
    };
    player.start_march(&order).await.unwrap().state
}

async fn count(app: &TestApp, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&app.db).await.unwrap()
}

/// Every object in the database within `radius` of one of the `discs`.
async fn objects_within(app: &TestApp, discs: &[(Point, f64)]) -> BTreeSet<i64> {
    let rows: Vec<(i64, i32, i32)> = sqlx::query_as("SELECT id, x, y FROM world_objects")
        .fetch_all(&app.db)
        .await
        .unwrap();
    let inside = |&(_, x, y): &(i64, i32, i32)| {
        let cell = (f64::from(x), f64::from(y));
        discs
            .iter()
            .any(|(centre, radius)| distance(*centre, cell) <= *radius)
    };
    rows.iter()
        .filter(|row| inside(row))
        .map(|row| row.0)
        .collect()
}

fn ids(view: &WorldView) -> BTreeSet<i64> {
    view.objects.iter().map(|object| object.id).collect()
}

// --- Placement ---------------------------------------------------------------

#[tokio::test]
async fn a_new_player_gets_an_island_on_the_map_and_keeps_it() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let mut homes = Vec::new();
    for name in ["alice", "bob", "carol"] {
        let (_, client) = player(&app, &admin, name, 0).await;
        let view = client.world_view().await.unwrap();
        assert!((0..256).contains(&view.home.x) && (0..256).contains(&view.home.y));
        assert_eq!(view.radius, 8.0);
        let own = view.objects.iter().find(|object| object.cell == view.home);
        // A new island is under the peace shield.
        let shield = Some(app.clock.now() + Duration::hours(48));
        let expected = ObjectKind::Island {
            owner: name.into(),
            own: true,
            shield_until: shield,
        };
        assert_eq!(own.unwrap().kind, expected);
        // Loading again does not move it.
        client.get_state().await.unwrap();
        assert_eq!(client.world_view().await.unwrap().home, view.home);
        homes.push(view.home);
    }
    for (index, home) in homes.iter().enumerate() {
        for other in &homes[..index] {
            assert!(distance(home.point(), other.point()) >= 6.0);
        }
    }
    assert_eq!(count(&app, "SELECT count(*) FROM world_objects").await, 3);
}

/// A small group finds each other: with the default config every new island
/// lies within 16 cells of another one.
#[tokio::test]
async fn new_players_land_near_each_other() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let mut homes = Vec::new();
    for name in ["alice", "bob", "carol", "dave", "erin"] {
        let (_, client) = player(&app, &admin, name, 0).await;
        homes.push(client.world_view().await.unwrap().home.point());
    }
    for (index, home) in homes.iter().enumerate() {
        let others = homes
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index);
        let nearest = others
            .map(|(_, other)| distance(*home, *other))
            .fold(f64::MAX, f64::min);
        assert!(
            (6.0..=16.0).contains(&nearest),
            "{nearest} cells: {homes:?}"
        );
    }
}

#[tokio::test]
async fn a_player_from_before_the_map_is_placed_at_the_next_load() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (id, client) = player(&app, &admin, "alice", 0).await;
    sqlx::query("DELETE FROM world_objects")
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query("UPDATE players SET world_x = NULL, world_y = NULL WHERE user_id = $1")
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();

    client.get_state().await.unwrap();
    let view = client.world_view().await.unwrap();
    assert_eq!(view.objects.len(), 1);
    assert_eq!(view.objects[0].cell, view.home);
}

#[tokio::test]
async fn a_full_world_refuses_a_new_island_cleanly() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    sqlx::query(
        "INSERT INTO world_objects (kind, x, y, level)
         SELECT 'pirates', x, y, 1 FROM generate_series(0, 255) x, generate_series(0, 255) y",
    )
    .execute(&app.db)
    .await
    .unwrap();

    let (_, client) = app.user(&admin, "alice", Role::Player).await;
    assert_api_error(client.get_state().await, 503, "world_full");
    assert_api_error(client.world_view().await, 503, "world_full");
    // Nothing half-made is left behind.
    assert_eq!(count(&app, "SELECT count(*) FROM players").await, 0);
}

// --- Populator ---------------------------------------------------------------

#[tokio::test]
async fn the_populator_restocks_to_the_configured_counts_and_no_further() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let mut config = walking_config();
    config.world.pirate_camps = 40;
    for node in &mut config.world.nodes {
        node.count = 6;
    }
    // Only the counts here: the fields and the pirate camps an island must
    // have in sight have their own tests.
    config.world.fields_near_island = 0;
    config.world.pirates_near_island = 0;
    let request = SaveConfigRequest {
        base_version: 1,
        config,
    };
    admin.save_config(&request).await.unwrap();
    // An island is in the way of nothing and is never counted.
    player(&app, &admin, "alice", 0).await;

    let pirates = "SELECT count(*) FROM world_objects WHERE kind = 'pirates'";
    let nodes = "SELECT count(*) FROM world_objects WHERE kind = 'node'";
    assert_eq!(populate(&app.state).await.unwrap(), 70);
    assert_eq!(
        (count(&app, pirates).await, count(&app, nodes).await),
        (40, 30)
    );
    assert_eq!(populate(&app.state).await.unwrap(), 0);

    sqlx::query(
        "DELETE FROM world_objects WHERE id IN
         (SELECT id FROM world_objects WHERE kind = 'pirates' LIMIT 3)",
    )
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "DELETE FROM world_objects WHERE id IN
         (SELECT id FROM world_objects WHERE node = 'gems' LIMIT 2)",
    )
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(populate(&app.state).await.unwrap(), 5);
    assert_eq!(
        (count(&app, pirates).await, count(&app, nodes).await),
        (40, 30)
    );
    let gems =
        "SELECT count(*) FROM world_objects WHERE node = 'gems' AND amount BETWEEN 10 AND 30";
    assert_eq!(count(&app, gems).await, 6);
    assert_eq!(count(&app, "SELECT count(*) FROM world_objects").await, 71);
}

/// Every fifteen minutes the gold, food and oil fields nobody is gathering
/// from are full again; a field in use, and gems, are left as they are.
#[tokio::test]
async fn fields_are_filled_up_again_every_fifteen_minutes() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    let (drained, in_use, gems) = (offset(home, 3, 4), offset(home, -3, 4), offset(home, 0, 5));
    put_gold(&app, drained, 7).await;
    put_gold(&app, in_use, 9).await;
    put_gold(&app, gems, 3).await;
    let at = |cell: Cell| {
        let db = app.db.clone();
        async move {
            let sql = "SELECT amount FROM world_objects WHERE x = $1 AND y = $2";
            let amount: i64 = sqlx::query_scalar(sql)
                .bind(cell.x)
                .bind(cell.y)
                .fetch_one(&db)
                .await
                .unwrap();
            amount
        }
    };
    sqlx::query("UPDATE world_objects SET node = 'gems' WHERE x = $1 AND y = $2")
        .bind(gems.x)
        .bind(gems.y)
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query("UPDATE world_objects SET node = 'oil' WHERE x = $1 AND y = $2")
        .bind(drained.x)
        .bind(drained.y)
        .execute(&app.db)
        .await
        .unwrap();
    // One march, arrived and gathering, holds the second field.
    march(&alice, Mission::Gather, in_use, 3).await;
    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);

    // Not yet: fourteen minutes since the server started.
    app.clock.advance(Duration::seconds(540));
    populate(&app.state).await.unwrap();
    assert_eq!(at(drained).await, 7);

    app.clock.advance(Duration::seconds(60));
    populate(&app.state).await.unwrap();
    let oil = app
        .state
        .config()
        .config
        .world
        .node(NodeKind::Oil)
        .unwrap()
        .amount;
    let filled = at(drained).await;
    assert!(
        (oil.min as i64..=oil.max as i64).contains(&filled),
        "{filled}"
    );
    assert_eq!(at(in_use).await, 9);
    assert_eq!(at(gems).await, 3);

    // A full field is not made poorer, and the next refill is a full
    // interval away.
    sqlx::query("UPDATE world_objects SET amount = 5 WHERE x = $1 AND y = $2")
        .bind(drained.x)
        .bind(drained.y)
        .execute(&app.db)
        .await
        .unwrap();
    app.clock.advance(Duration::seconds(60));
    populate(&app.state).await.unwrap();
    assert_eq!(at(drained).await, 5);
}

/// Gems are not filled up again, so an emptied gems node is gone and the
/// populator puts a new one somewhere else.
#[tokio::test]
async fn a_gems_node_is_gone_once_emptied() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    let field = offset(home, 3, 4);
    put_gold(&app, field, 1).await;
    sqlx::query("UPDATE world_objects SET node = 'gems' WHERE kind = 'node'")
        .execute(&app.db)
        .await
        .unwrap();
    march(&alice, Mission::Gather, field, 3).await;
    app.clock.advance(Duration::seconds(300));
    run_due(&app.state).await.unwrap();
    // One gem at 20 an hour is three minutes.
    app.clock.advance(Duration::seconds(180));
    run_due(&app.state).await.unwrap();
    let nodes = "SELECT count(*) FROM world_objects WHERE kind = 'node'";
    assert_eq!(count(&app, nodes).await, 0);
}

/// Chance alone leaves many islands with no oil in sight. The populator
/// gives every island two fields of gold, of food and of oil within its
/// sight, once.
#[tokio::test]
async fn every_island_has_fields_of_each_kind_in_sight() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let mut config = admin.get_config().await.unwrap().config;
    // An empty map, so that nothing is in sight by chance, and no pirate
    // camps: those are the next test's.
    config.world.pirate_camps = 0;
    config.world.pirates_near_island = 0;
    for node in &mut config.world.nodes {
        node.count = 0;
    }
    let request = SaveConfigRequest {
        base_version: 1,
        config,
    };
    admin.save_config(&request).await.unwrap();
    let mut homes = Vec::new();
    for name in ["alice", "bob", "carol"] {
        let (_, client) = player(&app, &admin, name, 0).await;
        homes.push(client.world_view().await.unwrap());
    }
    // Fewer than eighteen when two islands share a field in sight.
    let added = populate(&app.state).await.unwrap();
    assert!((6..=18).contains(&added), "{added}");
    for (name, before) in ["alice", "bob", "carol"].into_iter().zip(&homes) {
        let client = app.login(name, PASSWORD).await;
        let view = client.world_view().await.unwrap();
        assert_eq!(view.home, before.home);
        for wanted in [NodeKind::Gold, NodeKind::Food, NodeKind::Oil] {
            let seen = view.objects.iter().filter(|object| {
                matches!(object.kind, ObjectKind::Node { kind, amount, .. }
                    if kind == wanted && amount >= 4000)
            });
            assert!(seen.count() >= 2, "{name} sees {wanted:?}");
        }
    }
    // They are there now: the next pass adds nothing.
    assert_eq!(populate(&app.state).await.unwrap(), 0);
}

/// A beaten pirate camp is replaced anywhere on the map, so a player's own
/// corner of it empties. Once an hour the populator gives every island a
/// camp in sight that its owner can take on: three of them in this test.
#[tokio::test]
async fn every_island_has_pirate_camps_in_sight_again_within_the_hour() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let mut config = admin.get_config().await.unwrap().config;
    // An empty map, so that nothing is in sight by chance.
    config.world.pirate_camps = 0;
    config.world.pirates_near_island = 3;
    config.world.fields_near_island = 0;
    for node in &mut config.world.nodes {
        node.count = 0;
    }
    let request = SaveConfigRequest {
        base_version: 1,
        config: config.clone(),
    };
    admin.save_config(&request).await.unwrap();
    let (id, alice) = player(&app, &admin, "alice", 0).await;
    let levels = || async {
        let view = alice.world_view().await.unwrap();
        let level = |object: &neowar_shared::world::WorldObject| match object.kind {
            ObjectKind::Pirates { level } => Some(level),
            _ => None,
        };
        let mut levels: Vec<u8> = view.objects.iter().filter_map(level).collect();
        levels.sort_unstable();
        levels
    };

    // A new server makes them up at its first pass; a new player's are of
    // level 1.
    assert_eq!(populate(&app.state).await.unwrap(), 3);
    assert_eq!(levels().await, [1, 1, 1]);
    assert_eq!(populate(&app.state).await.unwrap(), 0);

    // One is beaten: nothing comes back before the hour is up.
    let beaten = "DELETE FROM world_objects WHERE id IN
                  (SELECT id FROM world_objects WHERE kind = 'pirates' LIMIT 1)";
    sqlx::query(beaten).execute(&app.db).await.unwrap();
    app.clock.advance(Duration::minutes(59));
    assert_eq!(populate(&app.state).await.unwrap(), 0);
    app.clock.advance(Duration::minutes(1));
    assert_eq!(populate(&app.state).await.unwrap(), 1);
    assert_eq!(levels().await, [1, 1, 1]);

    // A stronger player's camps go up to a higher level, and the weak ones
    // still count: they are that player's to clear.
    let top = neowar_shared::world::pirates_for(&config.world, config.progression.level(9_000));
    assert!(top > 3, "{top}");
    sqlx::query("UPDATE players SET state = jsonb_set(state, '{xp}', '9000') WHERE user_id = $1")
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();
    app.clock.advance(Duration::minutes(60));
    assert_eq!(populate(&app.state).await.unwrap(), 0);
    sqlx::query("DELETE FROM world_objects WHERE kind = 'pirates'")
        .execute(&app.db)
        .await
        .unwrap();
    app.clock.advance(Duration::minutes(60));
    assert_eq!(populate(&app.state).await.unwrap(), 3);
    let strong = levels().await;
    assert!(
        strong.iter().all(|level| (1..=top).contains(level)),
        "{strong:?}"
    );
}

/// A server that starts fills every field and brings every beaten bandit
/// camp back, whatever the clock says.
#[tokio::test]
async fn a_restart_fills_the_fields_and_brings_the_bandits_back() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 0).await;
    populate(&app.state).await.unwrap();
    sqlx::query("UPDATE world_objects SET amount = 0 WHERE kind = 'node'")
        .execute(&app.db)
        .await
        .unwrap();
    let merge = neowar_shared::rules::Command::MergeAll { from: 1, to: 2 };
    let merged = alice.send_command(&merge).await.unwrap().state;
    let units = merged.units.iter().map(|unit| unit.id).collect();
    let attack = neowar_shared::rules::Command::AttackBandits { camp: 0, units };
    let fought = alice.send_command(&attack).await.unwrap();
    assert!(fought.state.camps[0].respawn_at.is_some());

    refresh_at_start(&app.state).await.unwrap();
    let camps = alice.get_state().await.unwrap().state.camps;
    assert!(camps.iter().all(|camp| camp.respawn_at.is_none()));
    let poorest = "SELECT min(amount)::bigint FROM world_objects
                   WHERE kind = 'node' AND node IN ('gold', 'food', 'oil')";
    assert!(count(&app, poorest).await >= 4000);
    // Gems and pearls do not refill, at a start either.
    let gems = "SELECT max(amount)::bigint FROM world_objects WHERE node IN ('gems', 'pearls')";
    assert_eq!(count(&app, gems).await, 0);
}

// --- Fog ---------------------------------------------------------------------

/// The exit check: whatever a player asks for, and wherever their march is,
/// they are sent exactly the objects inside their sight and none outside it.
#[tokio::test]
async fn a_player_is_never_sent_anything_outside_their_sight() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    assert_eq!(populate(&app.state).await.unwrap(), 2260);

    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let (bob_id, bob) = player(&app, &admin, "bob", 0).await;
    let (_, carol) = player(&app, &admin, "carol", 0).await;
    let (dave_id, dave) = player(&app, &admin, "dave", 0).await;
    let home = alice.world_view().await.unwrap().home;
    // Dave lives far from all of this.
    let away = |from: i32| if from < 128 { from + 100 } else { from - 100 };
    let far = Cell {
        x: away(home.x),
        y: away(home.y),
    };
    move_island(&app, dave_id, far).await;
    // Bob lives 14 cells east of Alice: neither sees the other's island.
    move_island(&app, bob_id, offset(home, 14, 0)).await;
    let camp = offset(home, 8, 0);
    put_pirates(&app, camp, 1).await;

    // Standing still: each player gets the disc around their island.
    let mut seen = 0;
    for client in [&alice, &bob, &carol, &dave] {
        let view = client.world_view().await.unwrap();
        let sight = view.sight(app.clock.now());
        assert!(
            view.objects
                .iter()
                .all(|object| sight.sees(object.cell.point()))
        );
        let expected = objects_within(&app, &[(view.home.point(), 8.0)]).await;
        assert_eq!(ids(&view), expected);
        assert!(view.marches.is_empty());
        seen += view.objects.len();
    }
    assert!(
        seen > 4,
        "the views held nothing but the islands themselves"
    );

    // A target in the fog is refused exactly like an empty cell.
    let order = |target| StartMarch {
        mission: Mission::AttackPirates,
        target,
        units: vec![1],
        hero: None,
    };
    assert_eq!(dave.world_view().await.unwrap().home, far);
    assert_api_error(dave.start_march(&order(camp)).await, 422, "no_target");
    let empty = offset(far, 1, 0);
    clear(&app, empty).await;
    assert_api_error(dave.start_march(&order(empty)).await, 422, "no_target");

    // Alice marches east for 480 seconds; her sight moves with the march.
    march(&alice, Mission::AttackPirates, camp, 10).await;
    for step in 0..=8 {
        let here = (f64::from(home.x) + f64::from(step), f64::from(home.y));
        let view = alice.world_view().await.unwrap();
        let expected = objects_within(&app, &[(home.point(), 8.0), (here, 2.0)]).await;
        assert_eq!(ids(&view), expected, "step {step}");
        let own = &view.marches[0];
        assert_eq!(own.position(app.clock.now()), here);

        // Bob sees the march only once it is within 8 cells of his island,
        // and then only where it is: not where it came from or is going.
        let view = bob.world_view().await.unwrap();
        let bob_home = view.home.point();
        assert_eq!(ids(&view), objects_within(&app, &[(bob_home, 8.0)]).await);
        if distance(bob_home, here) <= 8.0 {
            let foreign = &view.marches[0];
            assert_eq!((foreign.from, foreign.to), (here, here));
            assert_eq!((foreign.owner.as_str(), foreign.own), ("alice", None));
            let json = serde_json::to_string(&view).unwrap();
            assert!(!json.contains(&format!("\"x\":{},\"y\":{}", home.x, home.y)));
        } else {
            assert!(view.marches.is_empty(), "step {step}");
        }
        app.clock.advance(Duration::seconds(60));
    }
}

// --- Marches -----------------------------------------------------------------

/// The exit check: a march sent before a server restart still arrives on
/// time after it.
#[tokio::test]
async fn a_march_sent_before_a_restart_arrives_on_time_after_it() {
    let mut app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let config = weak_pirates(&admin).await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    // Five cells away: 300 seconds for an army.
    let camp = offset(home, 3, 4);
    put_pirates(&app, camp, 1).await;

    let sent = app.clock.now();
    let state = march(&alice, Mission::AttackPirates, camp, 10).await;
    assert_eq!(
        state
            .units
            .iter()
            .filter(|unit| unit.march.is_some())
            .count(),
        10
    );
    let view = alice.world_view().await.unwrap();
    assert_eq!(view.marches[0].arrives_at, sent + Duration::seconds(300));
    assert_eq!(view.marches[0].state, MarchState::Outbound);

    app.restart().await;
    app.clock.advance(Duration::seconds(299));
    assert_eq!(run_due(&app.state).await.unwrap(), 0);

    // It arrives, wins, and turns for home with the loot.
    app.clock.advance(Duration::seconds(1));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let alice = app.login("alice", PASSWORD).await;
    let reports = alice.get_reports().await.unwrap();
    assert_eq!(reports.len(), 1);
    let battle = &reports[0].battle;
    assert!(battle.pirates && battle.report.attacker_won);
    assert_eq!(battle.report.replay(&config), battle.report);
    assert_eq!(reports[0].created_at, sent + Duration::seconds(300));
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM world_objects WHERE kind = 'pirates'"
        )
        .await,
        0
    );

    let view = alice.world_view().await.unwrap();
    let own = view.marches[0].own.unwrap();
    assert_eq!(view.marches[0].state, MarchState::Returning);
    assert_eq!(view.marches[0].arrives_at, sent + Duration::seconds(600));
    assert_eq!(own.cargo, battle.loot);
    // The loot is not the player's until the march is home.
    let state = alice.get_state().await.unwrap().state;
    assert_eq!(state.resources, Resources::default());
    assert_eq!(state.xp, battle.xp);

    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let state = alice.get_state().await.unwrap().state;
    assert_eq!(state.resources, battle.loot);
    assert!(state.marches.is_empty());
    assert!(state.units.iter().all(|unit| unit.march.is_none()));
    assert!(alice.world_view().await.unwrap().marches.is_empty());
}

#[tokio::test]
async fn a_server_that_was_down_resolves_what_it_missed_in_order_and_on_its_date() {
    let mut app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    weak_pirates(&admin).await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_pirates(&app, offset(home, 3, 4), 1).await;
    let sent = app.clock.now();
    march(&alice, Mission::AttackPirates, offset(home, 3, 4), 10).await;

    // Down for a day; the player signed out meanwhile.
    alice.logout().await.unwrap();
    app.clock.advance(Duration::days(1));
    app.restart().await;
    assert_eq!(run_due(&app.state).await.unwrap(), 2);

    let alice = app.login("alice", PASSWORD).await;
    let reports = alice.get_reports().await.unwrap();
    assert_eq!(reports[0].created_at, sent + Duration::seconds(300));
    let state = alice.get_state().await.unwrap().state;
    assert_eq!(state.resources, reports[0].battle.loot);
    assert!(state.marches.is_empty());
}

#[tokio::test]
async fn two_loops_running_at_once_resolve_each_march_once() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    weak_pirates(&admin).await;
    let mut players = Vec::new();
    for name in ["alice", "bob", "carol"] {
        let (_, client) = player(&app, &admin, name, 1).await;
        let home = client.world_view().await.unwrap().home;
        put_pirates(&app, offset(home, 3, 4), 1).await;
        march(&client, Mission::AttackPirates, offset(home, 3, 4), 10).await;
        players.push(client);
    }
    app.clock.advance(Duration::days(1));

    // Each march has two events due: the fight and the arrival home.
    let other = app.state.clone();
    let (first, second) = tokio::join!(run_due(&app.state), run_due(&other));
    let mut resolved = first.unwrap() + second.unwrap();
    // A march one loop held was skipped by the other; a later pass gets it.
    resolved += run_due(&app.state).await.unwrap();
    assert_eq!(resolved, 6);
    assert_eq!(count(&app, "SELECT count(*) FROM battle_reports").await, 3);
    assert_eq!(count(&app, "SELECT count(*) FROM marches").await, 0);
    for client in &players {
        let reports = client.get_reports().await.unwrap();
        assert_eq!(reports.len(), 1);
        let state = client.get_state().await.unwrap().state;
        assert_eq!(state.resources, reports[0].battle.loot);
    }
}

#[tokio::test]
async fn a_march_needs_a_slot_a_target_in_sight_and_the_right_mission() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let (_, bob) = player(&app, &admin, "bob", 0).await;
    let home = alice.world_view().await.unwrap().home;
    let (camp, gold) = (offset(home, 3, 4), offset(home, -3, 4));
    put_pirates(&app, camp, 1).await;
    put_gold(&app, gold, 5_000).await;
    let order = |mission, target, units: &[UnitId]| StartMarch {
        mission,
        target,
        units: units.to_vec(),
        hero: None,
    };
    let attack = Mission::AttackPirates;

    // No HQ, no marches: Bob sits next to the camp but may not go.
    let bob_home = bob.world_view().await.unwrap().home;
    put_pirates(&app, offset(bob_home, 1, 0), 1).await;
    let refused = bob
        .start_march(&order(attack, offset(bob_home, 1, 0), &[1]))
        .await;
    assert_api_error(refused, 422, "no_march_slot");

    let wrong = [
        order(Mission::Gather, camp, &[1]),
        order(attack, gold, &[1]),
        order(attack, home, &[1]),
        order(attack, offset(home, 1, 1), &[1]),
    ];
    for order in wrong {
        assert_api_error(alice.start_march(&order).await, 422, "no_target");
    }
    assert_api_error(
        alice.start_march(&order(attack, camp, &[])).await,
        422,
        "no_units_picked",
    );
    assert_api_error(
        alice.start_march(&order(attack, camp, &[999])).await,
        422,
        "unit_not_found",
    );
    assert_eq!(count(&app, "SELECT count(*) FROM marches").await, 0);

    alice
        .start_march(&order(attack, camp, &[1, 2]))
        .await
        .unwrap();
    // HQ level 1 has one slot, and the units away cannot do anything else.
    assert_api_error(
        alice.start_march(&order(Mission::Gather, gold, &[3])).await,
        422,
        "no_march_slot",
    );
    let merge = neowar_shared::rules::Command::Merge { from: 1, to: 3 };
    assert_api_error(alice.send_command(&merge).await, 422, "unit_away");
}

#[tokio::test]
async fn a_march_that_loses_everyone_ends_where_it_fought() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_pirates(&app, offset(home, 3, 4), 10).await;
    march(&alice, Mission::AttackPirates, offset(home, 3, 4), 10).await;

    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let reports = alice.get_reports().await.unwrap();
    let battle = &reports[0].battle;
    assert!(!battle.report.attacker_won);
    assert_eq!((battle.wounded, battle.dead), (7, 3));
    // The camp stands, the wounded are in the hospital, and no march is left.
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM world_objects WHERE kind = 'pirates'"
        )
        .await,
        1
    );
    let state = alice.get_state().await.unwrap().state;
    assert_eq!((state.units.len(), state.wounded.len()), (6, 7));
    assert!(state.marches.is_empty());
    assert!(alice.world_view().await.unwrap().marches.is_empty());
}

#[tokio::test]
async fn a_recalled_march_turns_around_where_it_is() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let (_, bob) = player(&app, &admin, "bob", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_pirates(&app, offset(home, 3, 4), 1).await;
    march(&alice, Mission::AttackPirates, offset(home, 3, 4), 10).await;
    let id = alice.world_view().await.unwrap().marches[0].id;

    // Nobody else can recall it, and a march that does not exist is the same.
    assert_api_error(bob.recall_march(id).await, 404, "march_not_found");
    assert_api_error(alice.recall_march(id + 100).await, 404, "march_not_found");

    app.clock.advance(Duration::seconds(120));
    let now = app.clock.now();
    let recalled = alice.recall_march(id).await.unwrap();
    assert_eq!(recalled.state, MarchState::Returning);
    let turned = (f64::from(home.x) + 1.2, f64::from(home.y) + 1.6);
    assert!(distance(recalled.from, turned) < 1e-9);
    assert_eq!(
        (recalled.to, recalled.arrives_at),
        (home.point(), now + Duration::seconds(120))
    );
    assert_api_error(alice.recall_march(id).await, 422, "march_returning");

    app.clock.advance(Duration::seconds(120));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let state = alice.get_state().await.unwrap().state;
    assert!(state.marches.is_empty() && state.units.iter().all(|unit| unit.march.is_none()));
    // It never fought.
    assert_eq!(count(&app, "SELECT count(*) FROM battle_reports").await, 0);
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM world_objects WHERE kind = 'pirates'"
        )
        .await,
        1
    );
    assert_api_error(alice.recall_march(id).await, 404, "march_not_found");
}

// --- Gathering ---------------------------------------------------------------

#[tokio::test]
async fn a_march_gathers_until_it_is_full_and_brings_it_home() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    let field = offset(home, 3, 4);
    put_gold(&app, field, 5_000).await;
    // Three level 1 units carry 600; a gold node gives 3600 an hour.
    march(&alice, Mission::Gather, field, 3).await;
    let node = |view: &WorldView| {
        let object = view.objects.iter().find(|object| object.cell == field);
        object.map(|object| object.kind.clone())
    };
    let gold = |amount, occupied| {
        Some(ObjectKind::Node {
            kind: neowar_shared::config::NodeKind::Gold,
            amount,
            occupied,
        })
    };

    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let view = alice.world_view().await.unwrap();
    assert_eq!(view.marches[0].state, MarchState::Gathering);
    assert_eq!(
        view.marches[0].arrives_at,
        app.clock.now() + Duration::seconds(600)
    );
    assert_eq!(view.marches[0].position(app.clock.now()), field.point());
    assert_eq!(node(&view), gold(5_000, true));

    app.clock.advance(Duration::seconds(600));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let view = alice.world_view().await.unwrap();
    assert_eq!(view.marches[0].state, MarchState::Returning);
    assert_eq!(view.marches[0].own.unwrap().cargo.gold, 600);
    assert_eq!(node(&view), gold(4_400, false));
    assert_eq!(alice.get_state().await.unwrap().state.resources.gold, 0);

    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let state = alice.get_state().await.unwrap().state;
    assert_eq!(state.resources.gold, 600);
    assert!(state.marches.is_empty());
}

#[tokio::test]
async fn each_march_step_is_logged_under_the_march_id() {
    let (log, _guard) = capture_log();
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_gold(&app, offset(home, 3, 4), 5_000).await;
    march(&alice, Mission::Gather, offset(home, 3, 4), 3).await;
    let id = alice.world_view().await.unwrap().marches[0].id;
    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);

    let text = log.text();
    let step = format!("march{{id={id} ");
    let logged = |line: &&str| line.contains(&step) && line.contains("resolved");
    assert_eq!(text.lines().filter(logged).count(), 1, "{text}");
}

#[tokio::test]
async fn an_admin_sees_the_marches_on_the_map_and_the_steps_resolved() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_gold(&app, offset(home, 3, 4), 5_000).await;
    march(&alice, Mission::Gather, offset(home, 3, 4), 3).await;
    let seen = admin.metrics().await.unwrap();
    assert_eq!((seen.marches, seen.march_steps), (1, 0));

    app.clock.advance(Duration::seconds(300));
    run_due(&app.state).await.unwrap();
    let seen = admin.metrics().await.unwrap();
    assert_eq!((seen.marches, seen.march_steps), (1, 1));
}

#[tokio::test]
async fn a_recalled_gatherer_brings_what_it_had() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_gold(&app, offset(home, 3, 4), 5_000).await;
    march(&alice, Mission::Gather, offset(home, 3, 4), 3).await;
    let id = alice.world_view().await.unwrap().marches[0].id;
    app.clock.advance(Duration::seconds(300));
    run_due(&app.state).await.unwrap();

    app.clock.advance(Duration::seconds(200));
    let recalled = alice.recall_march(id).await.unwrap();
    assert_eq!(recalled.state, MarchState::Returning);
    assert_eq!(recalled.own.unwrap().cargo.gold, 200);
    assert_eq!(
        recalled.arrives_at,
        app.clock.now() + Duration::seconds(300)
    );
    let left = "SELECT amount FROM world_objects WHERE kind = 'node' AND occupied_by IS NULL";
    assert_eq!(count(&app, left).await, 4_800);

    app.clock.advance(Duration::seconds(300));
    run_due(&app.state).await.unwrap();
    assert_eq!(alice.get_state().await.unwrap().state.resources.gold, 200);
}

#[tokio::test]
async fn an_emptied_field_stays_until_it_fills_up_and_holds_one_march_at_a_time() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let (bob_id, bob) = player(&app, &admin, "bob", 1).await;
    let home = alice.world_view().await.unwrap().home;
    let field = offset(home, 3, 4);
    // Bob lives the same distance from the field, on the other side.
    move_island(&app, bob_id, offset(home, 6, 8)).await;
    put_gold(&app, field, 100).await;

    march(&alice, Mission::Gather, field, 3).await;
    app.clock.advance(Duration::seconds(1));
    march(&bob, Mission::Gather, field, 3).await;
    app.clock.advance(Duration::seconds(300));
    // Alice arrives first and starts gathering; Bob finds the node taken
    // and turns for home with nothing.
    assert_eq!(run_due(&app.state).await.unwrap(), 2);
    let view = bob.world_view().await.unwrap();
    assert_eq!(
        view.marches.iter().find(|m| m.own.is_some()).unwrap().state,
        MarchState::Returning
    );
    // A node in sight that is taken cannot be marched on.
    let (_, carol) = player(&app, &admin, "carol", 1).await;
    let carol_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'carol'")
        .fetch_one(&app.db)
        .await
        .unwrap();
    move_island(&app, carol_id, offset(home, 3, 8)).await;
    let order = StartMarch {
        mission: Mission::Gather,
        target: field,
        units: vec![1],
        hero: None,
    };
    assert_api_error(carol.start_march(&order).await, 422, "no_target");

    // 100 gold at 3600 an hour is 100 seconds. The emptied field stays
    // where it is, holding nothing, and no march can be sent to it.
    app.clock.advance(Duration::seconds(100));
    run_due(&app.state).await.unwrap();
    let left = "SELECT COALESCE(sum(amount), -1)::bigint FROM world_objects WHERE kind = 'node'";
    assert_eq!(count(&app, left).await, 0);
    assert_api_error(carol.start_march(&order).await, 422, "no_target");
    // The next refill makes it a field again, in the same place.
    app.clock.advance(Duration::seconds(600));
    populate(&app.state).await.unwrap();
    let refilled: i64 =
        sqlx::query_scalar("SELECT amount FROM world_objects WHERE x = $1 AND y = $2")
            .bind(field.x)
            .bind(field.y)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(refilled >= 4000, "{refilled}");
    app.clock.advance(Duration::seconds(300));
    run_due(&app.state).await.unwrap();
    assert_eq!(alice.get_state().await.unwrap().state.resources.gold, 100);
    assert_eq!(bob.get_state().await.unwrap().state.resources.gold, 0);
    assert_eq!(count(&app, "SELECT count(*) FROM marches").await, 0);
}

#[tokio::test]
async fn a_march_whose_units_are_gone_ends_instead_of_stopping_the_loop() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (id, alice) = player(&app, &admin, "alice", 1).await;
    let home = alice.world_view().await.unwrap().home;
    put_gold(&app, offset(home, 3, 4), 5_000).await;
    march(&alice, Mission::Gather, offset(home, 3, 4), 3).await;
    app.clock.advance(Duration::seconds(300));
    run_due(&app.state).await.unwrap();
    let march_id = alice.world_view().await.unwrap().marches[0].id;

    // The island is replaced, as an older build's would be: no unit is away.
    let fresh = serde_json::to_value(PlayerState::new(&walking_config())).unwrap();
    sqlx::query("UPDATE players SET state = $1 WHERE user_id = $2")
        .bind(fresh)
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();
    assert_api_error(alice.recall_march(march_id).await, 404, "march_not_found");

    app.clock.advance(Duration::seconds(600));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    assert_eq!(count(&app, "SELECT count(*) FROM marches").await, 0);
    let free = "SELECT count(*) FROM world_objects WHERE kind = 'node' AND occupied_by IS NULL";
    assert_eq!(count(&app, free).await, 1);
}

// --- Push --------------------------------------------------------------------

/// Everything the server pushed within the next moments.
async fn pushed(events: &mut neowar_net::Events) -> Vec<neowar_net::Push> {
    let mut seen = Vec::new();
    for _ in 0..30 {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        while let Some(push) = events.poll() {
            seen.push(push);
        }
    }
    seen
}

/// What the server pushed, when `count` events are expected: waits for
/// them however busy the machine is, then a moment more, so that one too
/// many is still seen.
async fn told(events: &mut neowar_net::Events, count: usize) -> Vec<neowar_net::Push> {
    let mut seen = Vec::new();
    for _ in 0..1000 {
        if seen.len() >= count {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        while let Some(push) = events.poll() {
            seen.push(push);
        }
    }
    seen.extend(pushed(events).await);
    seen
}

/// Waits until the server has closed the connection; nothing else may come
/// from it first.
async fn ended(events: &mut neowar_net::Events) {
    for _ in 0..500 {
        match events.poll() {
            Some(neowar_net::Push::Closed) => return,
            Some(other) => panic!("expected the connection to end, got {other:?}"),
            None => tokio::time::sleep(std::time::Duration::from_millis(10)).await,
        }
    }
    panic!("the push connection stayed open");
}

/// Opens push connections and waits until the server has registered them.
async fn connected(app: &TestApp, clients: &[&Client]) -> Vec<neowar_net::Events> {
    let before = app.state.hub.users().len();
    let mut all: Vec<_> = clients.iter().map(|c| c.events().unwrap()).collect();
    for _ in 0..500 {
        for events in &mut all {
            assert_eq!(events.poll(), None);
        }
        if app.state.hub.users().len() == before + clients.len() {
            return all;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the push connections did not open");
}

/// The exit check, for push: an event reaches the players who can see what
/// happened and nobody else.
#[tokio::test]
async fn an_event_reaches_the_players_who_can_see_it_and_nobody_else() {
    use neowar_net::Push;
    use neowar_shared::protocol::Event;

    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    weak_pirates(&admin).await;
    let (_, alice) = player(&app, &admin, "alice", 1).await;
    let (bob_id, bob) = player(&app, &admin, "bob", 0).await;
    let (dave_id, dave) = player(&app, &admin, "dave", 0).await;
    let home = alice.world_view().await.unwrap().home;
    // Bob sees the camp but not Alice's island; Dave sees neither.
    let camp = offset(home, 8, 0);
    move_island(&app, bob_id, offset(home, 14, 0)).await;
    move_island(&app, dave_id, offset(home, 60, 60)).await;
    put_pirates(&app, camp, 1).await;
    let mut sockets = connected(&app, &[&alice, &bob, &dave]).await;

    // The march leaves from a place only Alice sees, and she has the answer
    // to her own request.
    march(&alice, Mission::AttackPirates, camp, 10).await;
    for events in &mut sockets {
        assert_eq!(pushed(events).await, []);
    }

    // It fights at the camp: Alice is told everything, Bob that his view
    // changed, Dave nothing.
    app.clock.advance(Duration::seconds(480));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let expected = [
        Event::StateChanged,
        Event::WorldChanged,
        Event::BattleReport,
    ];
    assert_eq!(told(&mut sockets[0], 3).await, expected.map(Push::Event));
    assert_eq!(
        told(&mut sockets[1], 1).await,
        [Push::Event(Event::WorldChanged)]
    );
    assert_eq!(pushed(&mut sockets[2]).await, []);

    // Home again: only Alice sees her island.
    app.clock.advance(Duration::seconds(480));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let expected = [Event::StateChanged, Event::WorldChanged];
    assert_eq!(told(&mut sockets[0], 2).await, expected.map(Push::Event));
    assert_eq!(pushed(&mut sockets[1]).await, []);
    assert_eq!(pushed(&mut sockets[2]).await, []);

    // A new config is everybody's business.
    let request = SaveConfigRequest {
        base_version: 2,
        config: walking_config(),
    };
    admin.save_config(&request).await.unwrap();
    for events in &mut sockets {
        assert_eq!(told(events, 1).await, [Push::Event(Event::ConfigChanged)]);
    }
}

#[tokio::test]
async fn a_push_connection_ends_with_its_session_and_needs_one_to_start() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (alice_id, alice) = player(&app, &admin, "alice", 0).await;
    let (_, bob) = player(&app, &admin, "bob", 0).await;

    // Without a session there is nothing to connect to.
    let mut stranger = app.client.with_token("not-a-token").events().unwrap();
    ended(&mut stranger).await;
    assert!(app.state.hub.users().is_empty());
    // Nor before the first password change.
    app.create_user(&admin, "carol", Role::Player).await;
    let mut carol = app.login("carol", TEMP_PASSWORD).await.events().unwrap();
    ended(&mut carol).await;

    // Signing in somewhere else replaces the session and closes its socket.
    let mut sockets = connected(&app, &[&alice, &bob]).await;
    let again = app.login("alice", PASSWORD).await;
    ended(&mut sockets[0]).await;
    assert_eq!(pushed(&mut sockets[1]).await, []);

    // A second connection of one player closes the first.
    let mut first = connected(&app, &[&again]).await.remove(0);
    let before = app.state.hub.users().len();
    let mut second = again.events().unwrap();
    // (A connection sends its token when it is polled.)
    assert_eq!(pushed(&mut second).await, []);
    ended(&mut first).await;
    assert_eq!(app.state.hub.users().len(), before);

    // Signing out and being disabled end it too.
    again.logout().await.unwrap();
    ended(&mut second).await;
    let disable = neowar_shared::protocol::UpdateUserRequest {
        disabled: Some(true),
        ..Default::default()
    };
    let bob_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'bob'")
        .fetch_one(&app.db)
        .await
        .unwrap();
    admin.update_user(bob_id, &disable).await.unwrap();
    ended(&mut sockets[1]).await;
    assert!(app.state.hub.users().is_empty());
    let _ = alice_id;
}

#[tokio::test]
async fn a_client_that_reconnects_after_a_restart_gets_the_events_from_then_on() {
    use neowar_net::Push;
    use neowar_shared::protocol::Event;

    let mut app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", 0).await;
    let mut first = connected(&app, &[&alice]).await.remove(0);
    // The client is told once that the connection opened.
    assert!(first.take_opened());
    assert!(!first.take_opened());

    app.restart().await;
    drop(first);
    let admin = app.login(ADMIN, ADMIN_PASSWORD).await;
    let alice = app.login("alice", PASSWORD).await;
    // What happens while she is not connected is not kept for her...
    let mut request = SaveConfigRequest {
        base_version: 1,
        config: walking_config(),
    };
    admin.save_config(&request).await.unwrap();
    let mut again = connected(&app, &[&alice]).await.remove(0);
    assert!(again.take_opened());
    assert_eq!(pushed(&mut again).await, []);
    // ...so a client fetches again when it reconnects, and from then on
    // it is told.
    assert_eq!(alice.get_config().await.unwrap().version, 2);
    request.base_version = 2;
    admin.save_config(&request).await.unwrap();
    assert_eq!(
        told(&mut again, 1).await,
        [Push::Event(Event::ConfigChanged)]
    );
}
