mod common;

use chrono::Duration;
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_server::sandbox::tick;
use neowar_server::world::{populate, run_due};
use neowar_shared::protocol::{Role, SaveConfigRequest};
use neowar_shared::rules::Command;
use neowar_shared::world::{Mission, ObjectKind, StartMarch};

async fn count(db: &sqlx::PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

/// A new guest, signed in.
async fn guest(sandbox: &Client) -> Client {
    let started = sandbox.guest().await.unwrap();
    sandbox.with_token(started.token)
}

/// A guest needs no account from an admin, plays for exactly fifteen
/// minutes, and is then gone with everything they had; the next game starts
/// from nothing.
#[tokio::test]
async fn a_guest_plays_for_fifteen_minutes_and_then_starts_again() {
    let mut app = TestApp::spawn().await;
    let (sandbox, world) = app.open_sandbox().await;

    let started = sandbox.guest().await.unwrap();
    assert_eq!(started.guest_seconds, Some(900));
    assert!(started.user.username.starts_with("guest_"));
    let first = sandbox.with_token(started.token);
    let island = first.get_state().await.unwrap().state;
    // No peace shield: the computer players may come.
    assert_eq!((island.units.len(), island.shield_until), (16, None));
    let merged = first
        .send_command(&Command::Merge { from: 1, to: 2 })
        .await
        .unwrap();
    assert_eq!(merged.state.units.len(), 15);
    let home = first.world_view().await.unwrap().home;
    // Nobody can sign in as a guest with a password, not even an empty one.
    let name = &started.user.username;
    assert_api_error(sandbox.login(name, "").await, 401, "invalid_credentials");

    // One second before the end the game still answers; at the end it does not.
    app.clock.advance(Duration::seconds(899));
    assert_eq!(first.get_state().await.unwrap().state.units.len(), 15);
    app.clock.advance(Duration::seconds(1));
    assert_api_error(first.get_state().await, 401, "unauthorized");
    assert_api_error(
        first.send_command(&Command::Merge { from: 3, to: 4 }).await,
        401,
        "unauthorized",
    );

    // The next pass removes the account, its island and its place on the map.
    tick(&world).await.unwrap();
    let guests = "SELECT count(*) FROM users WHERE username LIKE 'guest\\_%'";
    assert_eq!(count(&world.db, guests).await, 0);
    let at_home: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM world_objects WHERE kind = 'island' AND x = $1 AND y = $2",
    )
    .bind(home.x)
    .bind(home.y)
    .fetch_one(&world.db)
    .await
    .unwrap();
    assert_eq!(at_home, 0);

    // Playing again is a new account and a new island.
    let again = sandbox.guest().await.unwrap();
    assert_ne!(again.user.username, started.user.username);
    let second = sandbox.with_token(again.token);
    assert_eq!(second.get_state().await.unwrap().state.units.len(), 16);
}

/// The sandbox and the real world know nothing of each other: a session of
/// one is nobody in the other, and nothing a guest or a computer player does
/// leaves a row in the real world's tables.
#[tokio::test]
async fn nothing_in_the_sandbox_reaches_the_real_world() {
    let mut app = TestApp::spawn().await;
    let (sandbox, world) = app.open_sandbox().await;
    let admin = app.admin().await;
    let (_, alice) = app.user(&admin, "alice", Role::Player).await;
    alice.get_state().await.unwrap();
    let real = |sql| count(&app.db, sql);
    let before = (
        real("SELECT count(*) FROM users").await,
        real("SELECT count(*) FROM players").await,
        real("SELECT count(*) FROM world_objects").await,
        real("SELECT count(*) FROM sessions").await,
    );

    // The sandbox has no guest route in the real world, and takes no
    // account of the real world: not alice, not the admin.
    assert!(app.client.guest().await.is_err());
    assert_api_error(
        sandbox.login("alice", PASSWORD).await,
        401,
        "invalid_credentials",
    );
    assert_api_error(
        sandbox.login(ADMIN, ADMIN_PASSWORD).await,
        401,
        "invalid_credentials",
    );

    let started = sandbox.guest().await.unwrap();
    let visitor = sandbox.with_token(&started.token);
    // A guest's token opens nothing in the real world, and alice's nothing
    // in the sandbox.
    let stray = app.client.with_token(&started.token);
    assert_api_error(stray.get_state().await, 401, "unauthorized");
    assert_api_error(stray.world_view().await, 401, "unauthorized");
    assert_api_error(
        stray.send_command(&Command::Merge { from: 1, to: 2 }).await,
        401,
        "unauthorized",
    );
    let admin_there = Client::new(sandbox.base_url())
        .with_token(app.client.login(ADMIN, ADMIN_PASSWORD).await.unwrap().token);
    assert_api_error(admin_there.list_users().await, 401, "unauthorized");
    assert_api_error(admin_there.get_state().await, 401, "unauthorized");

    // The guest plays, the computer players play, time passes.
    visitor
        .send_command(&Command::MergeAll { from: 1, to: 2 })
        .await
        .unwrap();
    for _ in 0..3 {
        tick(&world).await.unwrap();
        app.clock.advance(Duration::minutes(4));
        run_due(&world).await.unwrap();
    }
    let view = visitor.world_view().await.unwrap();
    let alice_there = view
        .objects
        .iter()
        .any(|object| matches!(&object.kind, ObjectKind::Island { owner, .. } if owner == "alice"));
    assert!(!alice_there);

    // The real world is as it was, but for the admin's second sign-in.
    let after = (
        real("SELECT count(*) FROM users").await,
        real("SELECT count(*) FROM players").await,
        real("SELECT count(*) FROM world_objects").await,
        real("SELECT count(*) FROM sessions").await,
    );
    assert_eq!(after, before);
    let strangers =
        "SELECT count(*) FROM users WHERE username LIKE 'guest\\_%' OR username LIKE 'npc\\_%'";
    assert_eq!(real(strangers).await, 0);
    assert_eq!(alice.get_state().await.unwrap().state.units.len(), 16);
    // And the sandbox holds its own: the guest and eight computer players.
    assert_eq!(count(&world.db, "SELECT count(*) FROM users").await, 9);
}

/// One address starts one guest game a minute, and the sandbox takes only
/// as many guests as the config allows.
#[tokio::test]
async fn the_sandbox_takes_a_limited_number_of_guests() {
    let mut app = TestApp::spawn().await;
    let (sandbox, _) = app.open_sandbox().await;
    let admin = app.admin().await;
    let mut config = admin.get_config().await.unwrap().config;
    config.sandbox.max_guests = 2;
    let request = SaveConfigRequest {
        base_version: 1,
        config,
    };
    admin.save_config(&request).await.unwrap();

    guest(&sandbox).await;
    assert_api_error(sandbox.guest().await, 429, "rate_limited");
    app.clock.advance(Duration::seconds(60));
    let second = guest(&sandbox).await;
    app.clock.advance(Duration::seconds(60));
    assert_api_error(sandbox.guest().await, 503, "sandbox_full");

    // A guest who leaves makes room at once.
    second.logout().await.unwrap();
    guest(&sandbox).await;
    // And so does one whose time is up: the first has been in for 15 minutes.
    app.clock.advance(Duration::seconds(780));
    guest(&sandbox).await;
}

/// Guests fight the computer players, never each other.
#[tokio::test]
async fn a_guest_cannot_raid_another_guest() {
    let mut app = TestApp::spawn().await;
    let (sandbox, world) = app.open_sandbox().await;
    let first = guest(&sandbox).await;
    app.clock.advance(Duration::seconds(60));
    let second = guest(&sandbox).await;
    let home = first.world_view().await.unwrap().home;
    // Put the second guest's island next door, where the first can see it.
    let there = second.world_view().await.unwrap().home;
    for sql in [
        "UPDATE world_objects SET x = $1, y = $2 WHERE x = $3 AND y = $4",
        "UPDATE players SET world_x = $1, world_y = $2 WHERE world_x = $3 AND world_y = $4",
    ] {
        sqlx::query(sql)
            .bind(home.x + 2)
            .bind(home.y)
            .bind(there.x)
            .bind(there.y)
            .execute(&world.db)
            .await
            .unwrap();
    }
    let mut target = home;
    target.x += 2;
    let order = StartMarch {
        mission: Mission::Raid,
        target,
        units: vec![1],
        hero: None,
    };
    assert_api_error(first.start_march(&order).await, 422, "target_is_guest");
}

/// The computer players are made by the first pass, play by themselves, and
/// start again from nothing when their time is up.
/// Run with `--nocapture` to see how they grow.
#[tokio::test]
async fn computer_players_play_by_themselves_and_start_again() {
    let mut app = TestApp::spawn().await;
    let (_, world) = app.open_sandbox().await;
    // The sandbox's map has its own fields and pirates.
    populate(&world).await.unwrap();
    tick(&world).await.unwrap();
    let npcs = "SELECT count(*) FROM users WHERE username LIKE 'npc\\_%'";
    assert_eq!(count(&world.db, npcs).await, 8);
    // Their ages are spread over the hour.
    let oldest: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT min(created_at) FROM users")
            .fetch_one(&world.db)
            .await
            .unwrap();
    assert_eq!(app.clock.now() - oldest, Duration::seconds(3150));

    let islands = "SELECT u.username, u.created_at, p.state FROM users u
                   JOIN players p ON p.user_id = u.id ORDER BY u.username";
    type Row = (String, chrono::DateTime<chrono::Utc>, serde_json::Value);
    let (mut best_hq, mut marched) = (0, false);
    for step in 0..=50 {
        app.clock.advance(Duration::minutes(1));
        run_due(&world).await.unwrap();
        tick(&world).await.unwrap();
        let rows: Vec<Row> = sqlx::query_as(islands).fetch_all(&world.db).await.unwrap();
        assert_eq!(rows.len(), 8);
        let config = world.config();
        for (name, created_at, stored) in &rows {
            let (state, _) =
                neowar_shared::state::PlayerState::from_stored(stored.clone(), &config.config)
                    .unwrap();
            // Nobody is older than the reset interval.
            assert!(
                app.clock.now() - *created_at < Duration::minutes(60),
                "{name}"
            );
            assert_eq!(state.shield_until, None);
            best_hq = best_hq.max(state.hq_level());
            marched |= !state.marches.is_empty();
            if step % 10 == 0 {
                println!(
                    "min {step:>2} {name} age {:>2} level {} hq {} buildings {} units {} best {} marches {}",
                    (app.clock.now() - *created_at).num_minutes(),
                    state.level(&config.config),
                    state.hq_level(),
                    state.buildings.len(),
                    state.units.len(),
                    state.units.iter().map(|unit| unit.level).max().unwrap_or(0),
                    state.marches.len(),
                );
            }
        }
    }
    assert!(best_hq >= 1, "no computer player built an HQ");
    assert!(marched, "no computer player sent a march");
}

/// A computer player raids a guest it can see, but not in the guest's first
/// five minutes.
#[tokio::test]
async fn a_computer_player_raids_a_guest_after_five_minutes() {
    let mut app = TestApp::spawn().await;
    let (sandbox, world) = app.open_sandbox().await;
    // Only one computer player is to have the guest in sight, so the
    // islands lie anywhere and not near each other.
    let admin = app.admin().await;
    let mut config = admin.get_config().await.unwrap().config;
    config.world.neighbour_within = 0;
    let request = SaveConfigRequest {
        base_version: 1,
        config,
    };
    admin.save_config(&request).await.unwrap();
    // No fields on this map, so a march can only be a raid.
    tick(&world).await.unwrap();
    let visitor = guest(&sandbox).await;
    let there = visitor.world_view().await.unwrap().home;
    let (npc, x, y): (i64, i32, i32) = sqlx::query_as(
        "SELECT p.user_id, p.world_x, p.world_y FROM players p JOIN users u ON u.id = p.user_id
         WHERE u.username = 'npc_01'",
    )
    .fetch_one(&world.db)
    .await
    .unwrap();
    // Put the guest's island next door to the computer player's.
    for sql in [
        "UPDATE world_objects SET x = $1, y = $2 WHERE x = $3 AND y = $4",
        "UPDATE players SET world_x = $1, world_y = $2 WHERE world_x = $3 AND world_y = $4",
    ] {
        sqlx::query(sql)
            .bind(x + 2)
            .bind(y)
            .bind(there.x)
            .bind(there.y)
            .execute(&world.db)
            .await
            .unwrap();
    }
    let raids = "SELECT count(*) FROM marches WHERE mission = 'raid'";

    app.clock.advance(Duration::seconds(299));
    tick(&world).await.unwrap();
    assert_eq!(count(&world.db, raids).await, 0);

    app.clock.advance(Duration::seconds(1));
    tick(&world).await.unwrap();
    let raiders: Vec<i64> =
        sqlx::query_scalar("SELECT owner_id FROM marches WHERE mission = 'raid'")
            .fetch_all(&world.db)
            .await
            .unwrap();
    assert_eq!(raiders, [npc]);

    // It arrives, and the guest reads about it.
    app.clock.advance(Duration::minutes(2));
    run_due(&world).await.unwrap();
    let reports = visitor.get_reports().await.unwrap();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].defended);
}
