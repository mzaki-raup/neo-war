mod common;

use std::sync::Arc;

use common::*;
use neowar_net::Client;
use neowar_server::AppState;
use neowar_server::clock::Clock;
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::Role;
use neowar_shared::rules::Command;
use neowar_shared::state::PlayerState;

async fn player(app: &TestApp) -> Client {
    let admin = app.admin().await;
    app.user(&admin, "alice", Role::Player).await.1
}

// --- Config ------------------------------------------------------------------

#[tokio::test]
async fn first_start_stores_the_default_config_once() {
    let app = TestApp::spawn().await;
    // A second start must not add another version.
    AppState::load(app.db.clone(), app.clock.clone())
        .await
        .unwrap();

    let versions: Vec<i32> = sqlx::query_scalar("SELECT version FROM game_configs")
        .fetch_all(&app.db)
        .await
        .unwrap();
    assert_eq!(versions, [1]);

    let player = player(&app).await;
    let response = player.get_config().await.unwrap();
    assert_eq!(response.version, 1);
    assert_eq!(response.config, GameConfig::default());
}

/// A server that stored its config under an older balance takes the build's
/// defaults as a new version when it starts, once, and keeps the old one.
#[tokio::test]
async fn a_config_stored_under_an_older_balance_is_followed_by_the_new_defaults() {
    let mut app = TestApp::spawn().await;
    let mut old = serde_json::to_value(GameConfig::default()).unwrap();
    old.as_object_mut().unwrap().remove("balance");
    old["world"]["march_speed"]["army"] = 60.0.into();
    sqlx::query("UPDATE game_configs SET config = $1")
        .bind(&old)
        .execute(&app.db)
        .await
        .unwrap();

    app.restart().await;
    app.restart().await;
    let stored: Vec<(i32, serde_json::Value)> =
        sqlx::query_as("SELECT version, config FROM game_configs ORDER BY version")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0], (1, old));

    let response = player(&app).await.get_config().await.unwrap();
    assert_eq!(response.version, 2);
    assert_eq!(response.config, GameConfig::default());
    assert_eq!(response.config.world.march_speed.army, 600.0);
}

#[tokio::test]
async fn game_routes_need_a_signed_in_user_past_the_password_change() {
    let app = TestApp::spawn().await;
    assert_api_error(app.client.get_config().await, 401, "unauthorized");
    assert_api_error(app.client.get_state().await, 401, "unauthorized");

    let flagged = app.login(ADMIN, ADMIN_PRESET_PASSWORD).await;
    assert_api_error(flagged.get_state().await, 403, "password_change_required");
    assert_api_error(
        flagged
            .send_command(&Command::Merge { from: 1, to: 2 })
            .await,
        403,
        "password_change_required",
    );
}

// --- State -------------------------------------------------------------------

/// One merge order merges every pair of the same units, and it is stored.
#[tokio::test]
async fn merging_all_turns_sixteen_grunts_into_eight_riflemen() {
    let app = TestApp::spawn().await;
    let player = player(&app).await;
    let merged = player
        .send_command(&Command::MergeAll { from: 1, to: 2 })
        .await
        .unwrap()
        .state;
    assert_eq!(merged.units.len(), 8);
    assert!(merged.units.iter().all(|unit| unit.level == 2));
    assert_eq!(player.get_state().await.unwrap().state.units, merged.units);
}

#[tokio::test]
async fn a_new_user_gets_an_island_with_sixteen_soldiers() {
    let app = TestApp::spawn().await;
    let player = player(&app).await;

    let response = player.get_state().await.unwrap();
    // A new island, under the peace shield.
    let config = GameConfig::default();
    let new = PlayerState::new(&config).with_peace_shield(&config, app.clock.now());
    assert_eq!(response.state, new);
    assert!(response.state.shielded(app.clock.now()));
    assert_eq!(response.state.units.len(), 16);
    assert_eq!(response.config_version, 1);
    assert_eq!(response.server_time, app.clock.now());
}

#[tokio::test]
async fn each_player_has_their_own_island() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, alice) = app.user(&admin, "alice", Role::Player).await;
    let (_, bob) = app.user(&admin, "bob", Role::Player).await;

    alice
        .send_command(&Command::Merge { from: 1, to: 2 })
        .await
        .unwrap();

    assert_eq!(alice.get_state().await.unwrap().state.units.len(), 15);
    assert_eq!(bob.get_state().await.unwrap().state.units.len(), 16);
}

// --- Commands ----------------------------------------------------------------

#[tokio::test]
async fn a_merge_and_a_move_persist() {
    let app = TestApp::spawn().await;
    let player = player(&app).await;

    let merged = player
        .send_command(&Command::Merge { from: 1, to: 2 })
        .await
        .unwrap();
    assert_eq!(merged.state.unit(2).unwrap().level, 2);
    assert!(merged.state.unit(1).is_none());

    let moved = player
        .send_command(&Command::Move {
            unit: 2,
            x: 0,
            y: 0,
        })
        .await
        .unwrap();

    let fetched = player.get_state().await.unwrap();
    assert_eq!(fetched.state, moved.state);
    let unit = fetched.state.unit(2).unwrap();
    assert_eq!((unit.level, unit.x, unit.y), (2, 0, 0));
}

#[tokio::test]
async fn the_server_refuses_invalid_commands_and_changes_nothing() {
    let app = TestApp::spawn().await;
    let player = player(&app).await;
    player
        .send_command(&Command::Merge { from: 1, to: 2 })
        .await
        .unwrap();
    let before = player.get_state().await.unwrap().state;

    let merge = |from, to| Command::Merge { from, to };
    let refusals = [
        (merge(2, 3), "units_differ"),
        (merge(3, 3), "same_unit"),
        (merge(1, 3), "unit_not_found"),
        (
            Command::Move {
                unit: 3,
                x: 200,
                y: 0,
            },
            "out_of_bounds",
        ),
        (
            Command::Move {
                unit: 3,
                x: before.unit(4).unwrap().x,
                y: before.unit(4).unwrap().y,
            },
            "tile_occupied",
        ),
    ];
    for (command, code) in refusals {
        assert_api_error(player.send_command(&command).await, 422, code);
    }
    assert_eq!(player.get_state().await.unwrap().state, before);
}

#[tokio::test]
async fn fifty_concurrent_merges_of_one_pair_succeed_exactly_once() {
    let app = TestApp::spawn().await;
    let player = Arc::new(player(&app).await);

    let attempts = (0..50).map(|_| {
        let player = player.clone();
        tokio::spawn(async move {
            player
                .send_command(&Command::Merge { from: 1, to: 2 })
                .await
        })
    });
    let mut successes = 0;
    for attempt in attempts.collect::<Vec<_>>() {
        match attempt.await.unwrap() {
            Ok(_) => successes += 1,
            Err(error) => assert_eq!(error.code(), Some("unit_not_found")),
        }
    }
    assert_eq!(successes, 1);

    let state = player.get_state().await.unwrap().state;
    assert_eq!(state.units.len(), 15);
    assert_eq!(state.unit(2).unwrap().level, 2);
}

/// A bot that knows nothing but the API: merge any two equal units until the
/// server refuses every pair.
#[tokio::test]
async fn a_bot_merges_sixteen_soldiers_down_to_the_level_cap() {
    let app = TestApp::spawn().await;
    let bot = player(&app).await;

    let mut state = bot.get_state().await.unwrap().state;
    loop {
        let pair = state.units.iter().find_map(|a| {
            state
                .units
                .iter()
                .find(|b| b.id != a.id && (b.branch, b.level) == (a.branch, a.level))
                .map(|b| (a.id, b.id))
        });
        let Some((from, to)) = pair else { break };
        match bot.send_command(&Command::Merge { from, to }).await {
            Ok(response) => state = response.state,
            Err(error) => {
                assert_eq!(error.code(), Some("level_cap_reached"));
                break;
            }
        }
    }

    let levels: Vec<u8> = state.units.iter().map(|unit| unit.level).collect();
    assert_eq!(levels, [4, 4]);
    assert_eq!(bot.get_state().await.unwrap().state, state);
}
