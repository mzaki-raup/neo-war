mod common;

use chrono::{DateTime, Duration, Utc};
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_shared::config::{Branch, BuildingKind, GameConfig};
use neowar_shared::protocol::Role;
use neowar_shared::rules::{self, Command, RuleError};
use neowar_shared::state::{PlayerState, Resources, Troop, UnitId};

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

/// Sends a build command: the building stands at once.
async fn built(_app: &TestApp, player: &Client, command: Command) -> PlayerState {
    let state = player.send_command(&command).await.unwrap().state;
    assert!(state.construction().is_none());
    state
}

/// Researches one level of a tech node and waits until it is done.
async fn researched(app: &TestApp, player: &Client, node: &str) -> PlayerState {
    let research = Command::Research { node: node.into() };
    let state = player.send_command(&research).await.unwrap().state;
    let done = state.research.unwrap().done_at;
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
async fn the_hq_is_built_at_once_and_grows_the_island() {
    let app = TestApp::spawn().await;
    let (player, before) = ready_player(&app).await;

    let state = player
        .send_command(&build(BuildingKind::Hq, 0, 3))
        .await
        .unwrap()
        .state;
    assert_eq!(state.resources.gold, before.resources.gold + 10_000 - 150);
    assert_eq!((state.hq_level(), state.grid_size), (1, 14));
    // And it is what the server stored, not only what it answered.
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
    researched(&app, &player, "army").await;
    built(&app, &player, build(BuildingKind::Camp, 1, 8)).await;
    built(&app, &player, build(BuildingKind::Barracks, 1, 12)).await;

    let train = |level| Command::Train {
        branch: Branch::Army,
        level,
        building: None,
    };
    let state = player.send_command(&train(3)).await.unwrap().state;
    assert_eq!(state.training.len(), 1);
    let first = state.training[0].troop.id;
    assert_eq!(
        state.training[0].done_at,
        app.clock.now() + Duration::seconds(240)
    );
    assert_api_error(
        player.send_command(&train(4)).await,
        422,
        "level_not_trainable",
    );
    // The one place is taken: four more wait their turn, a sixth is refused.
    for _ in 0..4 {
        player.send_command(&train(1)).await.unwrap();
    }
    assert_api_error(player.send_command(&train(1)).await, 422, "training_full");
    let started_at = app.clock.now();
    player.logout().await.unwrap();

    // A week passes. Nothing touches the stored island.
    app.clock.advance(Duration::days(7));
    let (untouched, updated_at) = stored(&app).await;
    assert_eq!(untouched.training.len(), 5);
    assert!(untouched.reserve.is_empty());
    assert_eq!(updated_at, started_at);

    let player = app.login("alice", PASSWORD).await;
    let state = player.get_state().await.unwrap().state;
    assert!(state.training.is_empty() && state.reserve.is_empty());
    // All five stand on the island, and settling was saved.
    assert_eq!(state.units.len(), untouched.units.len() + 5);
    let troop = state.unit(first).unwrap();
    assert_eq!((troop.branch, troop.level), (Branch::Army, 3));
    assert_eq!(stored(&app).await.0, state);
}

#[tokio::test]
async fn buildings_wait_for_the_hq_level_and_can_be_moved() {
    let app = TestApp::spawn().await;
    let (player, _) = ready_player(&app).await;
    let state = built(&app, &player, build(BuildingKind::Hq, 0, 3)).await;
    assert_api_error(
        player
            .send_command(&build(BuildingKind::Barracks, 1, 12))
            .await,
        422,
        "research_required",
    );
    researched(&app, &player, "army").await;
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

#[tokio::test]
async fn research_started_before_logging_out_is_done_at_the_next_login() {
    let app = TestApp::spawn().await;
    let (player, _) = ready_player(&app).await;
    built(&app, &player, build(BuildingKind::Hq, 0, 3)).await;
    assert_api_error(
        player
            .send_command(&Command::Research {
                node: "medicine".into(),
            })
            .await,
        422,
        "research_required",
    );
    let research = Command::Research {
        node: "army".into(),
    };
    let state = player.send_command(&research).await.unwrap().state;
    assert_eq!(state.research.as_ref().unwrap().node, "army");
    assert_api_error(player.send_command(&research).await, 422, "research_busy");
    player.logout().await.unwrap();

    app.clock.advance(Duration::days(2));
    assert!(stored(&app).await.0.research.is_some());
    let player = app.login("alice", PASSWORD).await;
    let state = player.get_state().await.unwrap().state;
    assert_eq!((state.tech_level("army"), &state.research), (1, &None));
    assert_eq!(stored(&app).await.0, state);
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

/// The exit check of M5. Plays like a careful player in steps of five
/// minutes, using only game actions: place, merge, fight what can be beaten
/// without losses, heal, research, build and upgrade whatever is allowed, and
/// train the best unit of every branch there is a place for, but save its
/// gold while a tech node it could start is only too dear. It must own
/// every building, have researched every tech node and have a unit of every
/// branch on the island within a simulated day.
/// Run with `--nocapture` to see how the island grows.
#[tokio::test]
async fn a_bot_reaches_every_building_and_researches_every_node() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, bot) = app.user(&admin, "bot", Role::Player).await;
    let config = bot.get_config().await.unwrap().config;
    // What fights are previewed with: twice the luck the server's have.
    let mut careful = config.clone();
    careful.combat.damage_variance *= 2.0;
    let mut state = bot.get_state().await.unwrap().state;
    let (mut fights, mut wins, mut trained) = (0, 0, 0);
    let mut finished_at = None;

    println!("hour level   gold   food    oil tools crates  hq buildings nodes units best");
    for step in 0..=288 {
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
            // Only fights that should be won without losing anyone. The
            // server rolls its own seed, and damage varies with it, so one
            // preview is not enough: a fight is taken when it comes out
            // safe under every one of a spread of seeds, with damage
            // varying twice as much as it will.
            let safe = |battle: &rules::Battle| {
                battle.report.attacker_won && battle.wounded + battle.dead == 0
            };
            let sure = (0..32u64).all(|seed| {
                let mut preview = state.clone();
                let expected =
                    rules::apply(&mut preview, &careful, &command, app.clock.now(), seed);
                expected.is_ok_and(|battle| battle.as_ref().is_some_and(safe))
            });
            if !sure {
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

        // A branch with no unit at all comes before everything else that
        // costs gold, or research and upgrades would take every coin.
        for branch in Branch::ALL {
            let has = |troop: &Troop| troop.branch == branch;
            let owned = state.units.iter().any(|unit| unit.branch == branch)
                || state.reserve.iter().any(has)
                || state.wounded.iter().any(|wounded| has(&wounded.troop))
                || state.training.iter().any(|training| has(&training.troop));
            let train = Command::Train {
                branch,
                level: 1,
                building: None,
            };
            if !owned && attempt(&app, &bot, &config, &mut state, train).await {
                trained += 1;
            }
        }

        // Research first: unlocks are listed before upgrades. Then build
        // what is missing, then upgrade, the HQ before the others.
        for node in &config.tech.nodes {
            let node = node.id.clone();
            attempt(&app, &bot, &config, &mut state, Command::Research { node }).await;
        }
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
        // Upgrades and more units take every coin there is, so they wait
        // while a new node could be started if only it were paid for.
        let saving = config.tech.nodes.iter().any(|node| {
            let research = Command::Research {
                node: node.id.clone(),
            };
            let refused = rules::check(&state, &config, &research, app.clock.now());
            state.tech_level(&node.id) == 0 && refused == Err(RuleError::NotEnoughResources)
        });
        if !saving {
            for building in state.buildings.clone() {
                let upgrade = Command::Upgrade {
                    building: building.id,
                };
                attempt(&app, &bot, &config, &mut state, upgrade).await;
            }
            for branch in Branch::ALL {
                for level in (1..=state.trainable_level(&config, branch)).rev() {
                    let train = Command::Train {
                        branch,
                        level,
                        building: None,
                    };
                    while attempt(&app, &bot, &config, &mut state, train.clone()).await {
                        trained += 1;
                    }
                }
            }
        }

        let kinds = BuildingKind::ALL;
        let built = kinds.iter().filter(|kind| state.built_levels(**kind) > 0);
        let built = built.count();
        let nodes = config.tech.nodes.iter();
        let researched = nodes.filter(|node| state.tech_level(&node.id) > 0).count();
        // The last building to finish may be a navy or air one, so the bot
        // goes on until a unit of every branch has been trained and placed.
        let fielded = |branch| state.units.iter().any(|unit| unit.branch == branch);
        let done = built == kinds.len()
            && researched == config.tech.nodes.len()
            && Branch::ALL.into_iter().all(fielded);
        if step % 12 == 0 || done {
            let r = state.resources;
            println!(
                "{:>4.1} {:>5} {:>6} {:>6} {:>6} {:>5} {:>6} {:>3} {:>9} {:>5} {:>5} {:>4}",
                f64::from(step) / 12.0,
                state.level(&config),
                r.gold,
                r.food,
                r.oil,
                r.build_tools,
                r.tech_crates,
                state.hq_level(),
                built,
                researched,
                state.units.len(),
                state.units.iter().map(|unit| unit.level).max().unwrap_or(0),
            );
        }
        if done {
            finished_at = Some(f64::from(step) / 12.0);
            break;
        }
        app.clock.advance(Duration::minutes(5));
        state = bot.get_state().await.unwrap().state;
    }
    println!("{wins} of {fights} fights won, {trained} units trained");

    assert_eq!(wins, fights);
    let hours = finished_at.expect("the bot did not get everything within a simulated day");
    println!("every building, tech node and branch after {hours:.1} hours");
}

/// The Mint needs no research, and pays for the time the player was away
/// when they next sign in.
#[tokio::test]
async fn a_mint_built_before_logging_out_has_paid_at_the_next_login() {
    let app = TestApp::spawn().await;
    let (player, _) = ready_player(&app).await;
    built(&app, &player, build(BuildingKind::Hq, 0, 3)).await;
    let state = built(&app, &player, build(BuildingKind::Mint, 1, 8)).await;
    let mint = state.buildings.last().unwrap().id;
    assert_eq!(state.minted_at, Some(app.clock.now()));

    // One order for several levels is for training buildings and the Mint,
    // and still stops at the HQ's level.
    assert_api_error(
        player
            .send_command(&Command::UpgradeMax { building: 0 })
            .await,
        422,
        "not_upgradable_at_once",
    );
    assert_api_error(
        player
            .send_command(&Command::UpgradeMax { building: mint })
            .await,
        422,
        "hq_level_too_low",
    );
    player.logout().await.unwrap();

    app.clock
        .advance(Duration::hours(2) + Duration::milliseconds(30_500));
    let (untouched, _) = stored(&app).await;
    assert_eq!(untouched.resources.gold, state.resources.gold);

    let player = app.login("alice", PASSWORD).await;
    let paid = player.get_state().await.unwrap().state;
    assert_eq!(paid.resources.gold, state.resources.gold + 1_807);
    assert_eq!(stored(&app).await.0, paid);
}
