mod common;

use chrono::{DateTime, Duration, Utc};
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_shared::config::{Branch, BuildingKind, GameConfig};
use neowar_shared::protocol::Role;
use neowar_shared::rules::{self, Command};
use neowar_shared::state::{PlayerState, Resources, UnitId};

/// A player who has beaten two camps (enough XP for the HQ) and was
/// granted plenty of resources.
async fn ready_player(app: &TestApp) -> (Client, PlayerState) {
    let admin = app.admin().await;
    let (info, player) = app.user(&admin, "alice", Role::Player).await;
    let mut state = player.get_state().await.unwrap().state;
    for level in [1, 2] {
        let camp = state.camps.iter().position(|camp| camp.level == level);
        let units: Vec<UnitId> = state.units.iter().take(8).map(|unit| unit.id).collect();
        let attack = Command::AttackBandits {
            camp: camp.unwrap(),
            units,
        };
        state = player.send_command(&attack).await.unwrap().state;
    }
    assert_eq!(state.level(&GameConfig::default()), 2);
    let grant = Resources {
        gold: 10_000,
        food: 10_000,
        oil: 10_000,
        build_tools: 20,
        ..Resources::default()
    };
    admin.grant(info.id, &grant).await.unwrap();
    (player, state)
}

fn build(kind: BuildingKind, x: u8, y: u8) -> Command {
    Command::Build { kind, x, y }
}

/// Sends a build command and waits until the building stands.
async fn built(app: &TestApp, player: &Client, command: Command) -> PlayerState {
    let state = player.send_command(&command).await.unwrap().state;
    let done = state.construction().unwrap().busy_until.unwrap();
    app.clock.advance(done - app.clock.now());
    player.get_state().await.unwrap().state
}

async fn stored(app: &TestApp) -> (PlayerState, DateTime<Utc>) {
    let (state, updated_at): (serde_json::Value, DateTime<Utc>) =
        sqlx::query_as("SELECT state, updated_at FROM players")
            .fetch_one(&app.db)
            .await
            .unwrap();
    (serde_json::from_value(state).unwrap(), updated_at)
}

#[tokio::test]
async fn the_hq_is_built_over_time_and_grows_the_island() {
    let app = TestApp::spawn().await;
    let (player, before) = ready_player(&app).await;

    let state = player
        .send_command(&build(BuildingKind::Hq, 0, 3))
        .await
        .unwrap()
        .state;
    assert_eq!((state.hq_level(), state.grid_size), (0, 12));
    assert_eq!(state.resources.gold, before.resources.gold + 10_000 - 150);
    assert_api_error(
        player.send_command(&build(BuildingKind::Camp, 0, 6)).await,
        422,
        "hq_required",
    );

    app.clock.advance(Duration::seconds(59));
    assert_eq!(player.get_state().await.unwrap().state.hq_level(), 0);
    app.clock.advance(Duration::seconds(1));
    let state = player.get_state().await.unwrap().state;
    assert_eq!((state.hq_level(), state.grid_size), (1, 14));
    assert_eq!(state.force_size(&GameConfig::default()), 10);
    // The island grew around what was there.
    assert_eq!(state.units[0].x, before.units[0].x + 1);
    assert_eq!((state.buildings[0].x, state.buildings[0].y), (1, 4));

    assert_api_error(
        player.send_command(&Command::Upgrade { building: 0 }).await,
        422,
        "player_level_too_low",
    );
}

/// The exit check of M4: a training job started before logging out is
/// complete at the next login, with the server having done nothing in between.
#[tokio::test]
async fn training_started_before_logging_out_is_done_at_the_next_login() {
    let app = TestApp::spawn().await;
    let (player, _) = ready_player(&app).await;
    built(&app, &player, build(BuildingKind::Hq, 0, 3)).await;
    built(&app, &player, build(BuildingKind::Camp, 1, 8)).await;
    built(&app, &player, build(BuildingKind::Barracks, 1, 12)).await;

    let train = |level| Command::Train {
        branch: Branch::Army,
        level,
    };
    let state = player.send_command(&train(3)).await.unwrap().state;
    assert_eq!(state.training.len(), 1);
    assert_eq!(
        state.training[0].done_at,
        app.clock.now() + Duration::seconds(240)
    );
    assert_api_error(player.send_command(&train(1)).await, 422, "training_full");
    assert_api_error(
        player.send_command(&train(4)).await,
        422,
        "level_not_trainable",
    );
    let started_at = app.clock.now();
    player.logout().await.unwrap();

    // A week passes. Nothing touches the stored island.
    app.clock.advance(Duration::days(7));
    let (untouched, updated_at) = stored(&app).await;
    assert_eq!(untouched.training.len(), 1);
    assert!(untouched.reserve.is_empty());
    assert_eq!(updated_at, started_at);

    let player = app.login("alice", PASSWORD).await;
    let state = player.get_state().await.unwrap().state;
    assert!(state.training.is_empty());
    let troop = state.reserve[0];
    assert_eq!((troop.branch, troop.level), (Branch::Army, 3));
    // Settling was saved, and the unit can be put on the island.
    assert_eq!(stored(&app).await.0, state);
    let place = Command::PlaceFromReserve {
        unit: troop.id,
        x: 0,
        y: 0,
    };
    let state = player.send_command(&place).await.unwrap().state;
    assert_eq!(state.unit(troop.id).unwrap().level, 3);
}

#[tokio::test]
async fn buildings_wait_for_the_hq_level_and_can_be_moved() {
    let app = TestApp::spawn().await;
    let (player, _) = ready_player(&app).await;
    let state = built(&app, &player, build(BuildingKind::Hq, 0, 3)).await;
    let barracks = built(&app, &player, build(BuildingKind::Barracks, 1, 12)).await;
    let barracks = barracks.buildings[1].id;
    assert_api_error(
        player
            .send_command(&Command::Upgrade { building: barracks })
            .await,
        422,
        "hq_level_too_low",
    );

    // Buildings can be moved at any time, to free tiles only.
    let moved = Command::MoveBuilding {
        building: state.buildings[0].id,
        x: 11,
        y: 12,
    };
    let state = player.send_command(&moved).await.unwrap().state;
    assert_eq!((state.buildings[0].x, state.buildings[0].y), (11, 12));
    let onto_units = Command::MoveBuilding {
        building: state.buildings[0].id,
        x: state.units[0].x,
        y: state.units[0].y,
    };
    assert_api_error(player.send_command(&onto_units).await, 422, "tile_occupied");
}

// --- A bot that builds -------------------------------------------------------------

fn free_area(state: &PlayerState, size: u8) -> Option<(u8, u8)> {
    (0..state.grid_size)
        .flat_map(|y| (0..state.grid_size).map(move |x| (x, y)))
        .find(|(x, y)| state.area_free(*x, *y, size, None))
}

/// Sends `command` if the rules would accept it.
async fn attempt(
    app: &TestApp,
    bot: &Client,
    config: &GameConfig,
    state: &mut PlayerState,
    command: Command,
) -> bool {
    if rules::check(state, config, &command, app.clock.now()).is_err() {
        return false;
    }
    *state = bot.send_command(&command).await.unwrap().state;
    true
}

/// Plays like a careful player for eight simulated hours, in steps of five
/// minutes: place, merge, fight what can be beaten, heal, build and upgrade
/// whatever is allowed, and train the best unit there is a place for.
/// Run with `--nocapture` to see how the island grows.
#[tokio::test]
async fn a_bot_builds_and_trains_for_eight_simulated_hours() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, bot) = app.user(&admin, "bot", Role::Player).await;
    let config = bot.get_config().await.unwrap().config;
    let mut state = bot.get_state().await.unwrap().state;
    let (mut fights, mut wins, mut trained) = (0, 0, 0);

    println!("hour level   gold   food    oil tools  hq camp barracks units best");
    for step in 0..=96 {
        for troop in state.reserve.clone() {
            if let Some((x, y)) = free_area(&state, 1) {
                let unit = troop.id;
                let place = Command::PlaceFromReserve { unit, x, y };
                attempt(&app, &bot, &config, &mut state, place).await;
            }
        }
        loop {
            let pair = state.units.iter().find_map(|a| {
                let twin = state.units.iter().find(|b| {
                    let merge = Command::Merge {
                        from: a.id,
                        to: b.id,
                    };
                    rules::check(&state, &config, &merge, app.clock.now()).is_ok()
                })?;
                Some((a.id, twin.id))
            });
            let Some((from, to)) = pair else { break };
            let merge = Command::Merge { from, to };
            attempt(&app, &bot, &config, &mut state, merge).await;
        }

        for index in 0..state.camps.len() {
            let mut strongest = state.units.clone();
            strongest.sort_by_key(|unit| std::cmp::Reverse(unit.level));
            let size = state.force_size(&config);
            let units: Vec<UnitId> = strongest.iter().take(size).map(|unit| unit.id).collect();
            let command = Command::AttackBandits { camp: index, units };
            let mut preview = state.clone();
            let expected = rules::apply(&mut preview, &config, &command, app.clock.now(), 0);
            // Only fights that should be won without losing anyone.
            let safe = |battle: &rules::Battle| {
                battle.report.attacker_won && battle.wounded + battle.dead == 0
            };
            if !expected.is_ok_and(|battle| battle.as_ref().is_some_and(safe)) {
                continue;
            }
            let response = bot.send_command(&command).await.unwrap();
            fights += 1;
            wins += u32::from(response.battle.unwrap().report.attacker_won);
            state = response.state;
        }
        for wounded in state.wounded.clone() {
            let unit = wounded.troop.id;
            attempt(&app, &bot, &config, &mut state, Command::Heal { unit }).await;
        }

        // Build what is missing, then upgrade: HQ first, so it never holds
        // the others back.
        for kind in BuildingKind::ALL {
            let size = config.buildings.spec(kind).size;
            if let Some((x, y)) = free_area(&state, size) {
                attempt(
                    &app,
                    &bot,
                    &config,
                    &mut state,
                    Command::Build { kind, x, y },
                )
                .await;
            }
        }
        for building in state.buildings.clone() {
            let upgrade = Command::Upgrade {
                building: building.id,
            };
            attempt(&app, &bot, &config, &mut state, upgrade).await;
        }
        for level in (1..=state.trainable_level(&config, Branch::Army)).rev() {
            let branch = Branch::Army;
            while attempt(
                &app,
                &bot,
                &config,
                &mut state,
                Command::Train { branch, level },
            )
            .await
            {
                trained += 1;
            }
        }

        if step % 6 == 0 {
            let r = state.resources;
            println!(
                "{:>4.1} {:>5} {:>6} {:>6} {:>6} {:>5} {:>3} {:>4} {:>8} {:>5} {:>4}",
                f64::from(step) / 12.0,
                state.level(&config),
                r.gold,
                r.food,
                r.oil,
                r.build_tools,
                state.hq_level(),
                state.built_levels(BuildingKind::Camp),
                state.built_levels(BuildingKind::Barracks),
                state.units.len(),
                state.units.iter().map(|unit| unit.level).max().unwrap_or(0),
            );
        }
        app.clock.advance(Duration::minutes(5));
        state = bot.get_state().await.unwrap().state;
    }
    println!("{wins} of {fights} fights won, {trained} units trained");

    assert_eq!(wins, fights);
    assert!(state.hq_level() >= 2, "HQ level {}", state.hq_level());
    assert!(state.built_levels(BuildingKind::Camp) >= 1);
    assert!(trained >= 10, "only {trained} units trained");
    let best = state.units.iter().map(|unit| unit.level).max().unwrap();
    assert!(best >= 5, "best unit is only level {best}");
}
