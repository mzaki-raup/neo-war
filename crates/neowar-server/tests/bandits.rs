mod common;

use std::collections::BTreeMap;

use chrono::Duration;
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{Role, SaveConfigRequest, UserInfo};
use neowar_shared::rules::Command;
use neowar_shared::state::{PlayerState, Resources, UnitId};

async fn admin_and_player(app: &TestApp) -> (Client, UserInfo, Client) {
    let admin = app.admin().await;
    let (info, player) = app.user(&admin, "alice", Role::Player).await;
    (admin, info, player)
}

fn camp(state: &PlayerState, level: u8) -> usize {
    state
        .camps
        .iter()
        .position(|camp| camp.level == level && camp.respawn_at.is_none())
        .unwrap()
}

fn first_units(state: &PlayerState, count: usize) -> Vec<UnitId> {
    state.units.iter().take(count).map(|unit| unit.id).collect()
}

fn attack(state: &PlayerState, level: u8) -> Command {
    Command::AttackBandits {
        camp: camp(state, level),
        units: first_units(state, 8),
    }
}

// --- Fights and reports --------------------------------------------------------

#[tokio::test]
async fn a_won_fight_pays_out_and_is_stored_as_a_replayable_report() {
    let app = TestApp::spawn().await;
    let (_, _, player) = admin_and_player(&app).await;
    let before = player.get_state().await.unwrap().state;

    let response = player.send_command(&attack(&before, 1)).await.unwrap();
    let battle = response.battle.unwrap();
    assert!(battle.report.attacker_won);
    assert_eq!(response.state.resources, battle.loot);
    assert_eq!(response.state.xp, 10);
    assert!(battle.loot.gold >= 40 && battle.loot.gold <= 60);

    let reports = player.get_reports().await.unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].battle, battle);
    assert_eq!(reports[0].created_at, app.clock.now());

    // Anyone holding the report and the config can replay the fight exactly.
    let config = player.get_config().await.unwrap().config;
    let report = &reports[0].battle.report;
    assert_eq!(&report.replay(&config), report);
}

#[tokio::test]
async fn a_stronghold_stage_is_paid_once_and_kept_across_a_logout() {
    let app = TestApp::spawn().await;
    let (admin, info, player) = admin_and_player(&app).await;
    // A first stage that eight soldiers can take, so the rest is real.
    let current = player.get_config().await.unwrap();
    let mut config = current.config;
    config.bandits.stronghold.force = config.bandits.levels[0].force.clone();
    let save = SaveConfigRequest {
        config: config.clone(),
        base_version: current.version,
    };
    admin.save_config(&save).await.unwrap();

    let state = player.get_state().await.unwrap().state;
    let attack = Command::AttackStronghold {
        units: first_units(&state, 8),
    };
    assert_api_error(
        player.send_command(&attack).await,
        422,
        "player_level_too_low",
    );
    let top = *config.progression.level_xp.last().unwrap();
    admin.set_xp(info.id, top).await.unwrap();

    let response = player.send_command(&attack).await.unwrap();
    let battle = response.battle.unwrap();
    assert!(battle.report.attacker_won);
    assert_eq!((battle.stronghold, battle.xp), (Some(1), 0));
    let paid = response.state.resources;
    assert_eq!((paid.gems, paid.pearls), (10, 10));
    assert_eq!((paid.gold, response.state.xp), (0, top));

    let player = app.login("alice", PASSWORD).await;
    let state = player.get_state().await.unwrap().state;
    assert_eq!((state.stronghold, state.resources), (1, paid));
    let reports = player.get_reports().await.unwrap();
    assert_eq!(reports[0].battle, battle);
    // The next attack is on the next stage.
    let next = player.send_command(&attack).await.unwrap().battle.unwrap();
    assert_eq!(next.stronghold, Some(2));
}

#[tokio::test]
async fn reports_are_private_and_newest_first() {
    let app = TestApp::spawn().await;
    let (admin, _, alice) = admin_and_player(&app).await;
    let (_, bob) = app.user(&admin, "bob", Role::Player).await;

    let state = alice.get_state().await.unwrap().state;
    alice.send_command(&attack(&state, 1)).await.unwrap();
    app.clock.advance(Duration::seconds(5));
    alice.send_command(&attack(&state, 2)).await.unwrap();

    let levels: Vec<u8> = alice
        .get_reports()
        .await
        .unwrap()
        .iter()
        .map(|entry| entry.battle.camp_level)
        .collect();
    assert_eq!(levels, [2, 1]);
    assert!(bob.get_reports().await.unwrap().is_empty());
    assert_api_error(app.client.get_reports().await, 401, "unauthorized");
}

#[tokio::test]
async fn a_defeated_camp_is_back_after_thirty_minutes() {
    let app = TestApp::spawn().await;
    let (_, _, player) = admin_and_player(&app).await;
    let state = player.get_state().await.unwrap().state;
    let command = attack(&state, 1);
    let Command::AttackBandits { camp, .. } = command else {
        unreachable!()
    };
    player.send_command(&command).await.unwrap();
    assert_api_error(player.send_command(&command).await, 422, "camp_defeated");

    app.clock
        .advance(Duration::minutes(30) - Duration::seconds(1));
    let state = player.get_state().await.unwrap().state;
    assert!(state.camps[camp].respawn_at.is_some());

    app.clock.advance(Duration::seconds(1));
    let state = player.get_state().await.unwrap().state;
    assert_eq!(state.camps[camp].respawn_at, None);
    // The settled state was saved, not just shown.
    let stored: sqlx::types::Json<PlayerState> =
        sqlx::query_scalar("SELECT state FROM players LIMIT 1")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(stored.0, state);
    player.send_command(&command).await.unwrap();
}

#[tokio::test]
async fn wounded_units_are_healed_for_a_price_and_stand_on_their_tiles_again() {
    let app = TestApp::spawn().await;
    let (admin, info, player) = admin_and_player(&app).await;
    let state = player.get_state().await.unwrap().state;

    // Eight level-1 soldiers lose to the level-6 camp and are all wounded.
    let response = player.send_command(&attack(&state, 6)).await.unwrap();
    let battle = response.battle.unwrap();
    assert!(!battle.report.attacker_won);
    assert_eq!((battle.wounded, battle.dead), (8, 0));
    assert_eq!(response.state.wounded.len(), 8);
    let unit = response.state.wounded[0].troop.id;

    let heal = Command::Heal { unit };
    assert_api_error(
        player.send_command(&heal).await,
        422,
        "not_enough_resources",
    );
    let grant = Resources {
        gold: 100,
        food: 100,
        ..Resources::default()
    };
    admin.grant(info.id, &grant).await.unwrap();
    let healing = player.send_command(&heal).await.unwrap().state;
    // A quarter of 50 gold and 50 food, rounded.
    assert_eq!((healing.resources.gold, healing.resources.food), (87, 87));
    assert_api_error(player.send_command(&heal).await, 422, "already_healing");

    // A quarter of 60 seconds.
    app.clock.advance(Duration::seconds(15));
    let healed = player.get_state().await.unwrap().state;
    assert_eq!(healed.wounded.len(), 7);
    assert!(healed.reserve.is_empty());
    // It is back where it stood before the fight, and can be moved again.
    let before = state.unit(unit).unwrap();
    assert_eq!(healed.unit_at(before.x, before.y).unwrap().id, unit);
    let away = Command::Move { unit, x: 0, y: 0 };
    let moved = player.send_command(&away).await.unwrap().state;
    assert_eq!(moved.unit_at(0, 0).unwrap().id, unit);
    // A wounded unit's tile is taken.
    let taken = moved.wounded[0].tile.unwrap();
    let onto = Command::Move {
        unit,
        x: taken.0,
        y: taken.1,
    };
    assert_api_error(player.send_command(&onto).await, 422, "tile_occupied");
}

#[tokio::test]
async fn an_island_from_an_older_build_is_kept_and_brought_forward() {
    let app = TestApp::spawn().await;
    let (_, _, player) = admin_and_player(&app).await;
    player.get_state().await.unwrap();
    // As M2 stored it: schema 1, with a merged unit a new island has not.
    sqlx::query(
        r#"UPDATE players SET state = '{"schema_version": 1, "grid_size": 12, "next_unit_id": 17, "units": [
            {"id": 2, "branch": "army", "level": 2, "special": false, "x": 5, "y": 5},
            {"id": 3, "branch": "army", "level": 1, "special": false, "x": 6, "y": 5},
            {"id": 4, "branch": "army", "level": 1, "special": false, "x": 7, "y": 5}]}'"#,
    )
    .execute(&app.db)
    .await
    .unwrap();

    let state = player.get_state().await.unwrap().state;
    let units: Vec<_> = state.units.iter().map(|u| (u.id, u.level)).collect();
    assert_eq!(units, [(2, 2), (3, 1), (4, 1)]);
    assert_eq!(state.camps, PlayerState::new(&GameConfig::default()).camps);

    // It was saved in the new shape, and the game goes on from it.
    let (version,): (i64,) =
        sqlx::query_as("SELECT (state->>'schema_version')::bigint FROM players")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(version, 2);
    let merged = player
        .send_command(&Command::Merge { from: 3, to: 4 })
        .await
        .unwrap()
        .state;
    assert_eq!(merged.units.len(), 2);
    assert_eq!(merged.next_unit_id, 17);
}

// --- Admin: config ---------------------------------------------------------------

#[tokio::test]
async fn a_saved_loot_change_affects_the_next_fight_without_a_restart() {
    let app = TestApp::spawn().await;
    let (admin, _, player) = admin_and_player(&app).await;

    let live = admin.get_config().await.unwrap();
    let mut config = live.config.clone();
    config.bandits.levels[0].loot.gold.min = 5_000;
    config.bandits.levels[0].loot.gold.max = 5_000;
    let saved = admin
        .save_config(&SaveConfigRequest {
            base_version: live.version,
            config: config.clone(),
        })
        .await
        .unwrap();
    assert_eq!((saved.version, &saved.config), (2, &config));

    let state = player.get_state().await.unwrap();
    assert_eq!(state.config_version, 2);
    let response = player.send_command(&attack(&state.state, 1)).await.unwrap();
    assert_eq!(response.battle.unwrap().loot.gold, 5_000);
    assert_eq!(player.get_config().await.unwrap().config, config);
}

#[tokio::test]
async fn config_history_lists_versions_and_old_ones_can_be_read_for_rollback() {
    let app = TestApp::spawn().await;
    let (admin, _, _) = admin_and_player(&app).await;
    let mut config = GameConfig::default();
    config.bandits.respawn_seconds = 60;
    app.clock.advance(Duration::minutes(1));
    admin
        .save_config(&SaveConfigRequest {
            base_version: 1,
            config,
        })
        .await
        .unwrap();

    let history = admin.config_history().await.unwrap();
    let summary: Vec<_> = history
        .iter()
        .map(|entry| (entry.version, entry.updated_by.as_deref()))
        .collect();
    assert_eq!(summary, [(2, Some(ADMIN)), (1, None)]);
    assert_eq!(history[0].updated_at, app.clock.now());

    // Rolling back is saving an old version's content as a new version.
    let first = admin.config_version(1).await.unwrap();
    assert_eq!(first.config, GameConfig::default());
    let rolled_back = admin
        .save_config(&SaveConfigRequest {
            base_version: 2,
            config: first.config,
        })
        .await
        .unwrap();
    assert_eq!(rolled_back.version, 3);
    assert_eq!(
        admin.get_config().await.unwrap().config,
        GameConfig::default()
    );
    assert_api_error(admin.config_version(9).await, 404, "not_found");
}

#[tokio::test]
async fn stale_and_invalid_config_saves_are_rejected() {
    let app = TestApp::spawn().await;
    let (admin, _, _) = admin_and_player(&app).await;
    let save = |base_version, config| SaveConfigRequest {
        base_version,
        config,
    };

    let mut invalid = GameConfig::default();
    invalid.units.growth = 0.0;
    assert_api_error(
        admin.save_config(&save(1, invalid)).await,
        400,
        "invalid_config",
    );

    admin
        .save_config(&save(1, GameConfig::default()))
        .await
        .unwrap();
    // Someone still editing version 1 cannot overwrite version 2.
    assert_api_error(
        admin.save_config(&save(1, GameConfig::default())).await,
        409,
        "config_conflict",
    );
    assert_api_error(
        admin.save_config(&save(7, GameConfig::default())).await,
        409,
        "config_conflict",
    );
    assert_eq!(admin.get_config().await.unwrap().version, 2);
}

#[tokio::test]
async fn a_restart_keeps_the_newest_saved_config() {
    let app = TestApp::spawn().await;
    let (admin, _, _) = admin_and_player(&app).await;
    let mut config = GameConfig::default();
    config.bandits.respawn_seconds = 99;
    admin
        .save_config(&SaveConfigRequest {
            base_version: 1,
            config: config.clone(),
        })
        .await
        .unwrap();

    let restarted = neowar_server::AppState::load(app.db.clone(), app.clock.clone())
        .await
        .unwrap();
    assert_eq!(restarted.config().version, 2);
    assert_eq!(restarted.config().config, config);
}

// --- Admin: players ----------------------------------------------------------------

#[tokio::test]
async fn a_grant_appears_in_the_players_state() {
    let app = TestApp::spawn().await;
    let (admin, info, player) = admin_and_player(&app).await;
    let grant = Resources {
        gold: 500,
        gems: 3,
        build_tools: 2,
        ..Resources::default()
    };

    let granted = admin.grant(info.id, &grant).await.unwrap().state;
    assert_eq!(granted.resources, grant);
    admin.grant(info.id, &grant).await.unwrap();

    let state = player.get_state().await.unwrap().state;
    assert_eq!((state.resources.gold, state.resources.gems), (1_000, 6));
    assert_eq!(admin.player_state(info.id).await.unwrap().state, state);
    assert_api_error(admin.player_state(9_999).await, 404, "not_found");
    assert_api_error(admin.grant(9_999, &grant).await, 404, "not_found");

    // Set, where a grant adds: the amounts become exactly these, down as
    // well as up, and the rest of the island is untouched.
    let exact = Resources {
        gold: 7,
        pearls: 9,
        ..Resources::default()
    };
    let set = admin.set_resources(info.id, &exact).await.unwrap().state;
    assert_eq!(set.resources, exact);
    assert_eq!((set.units, set.xp), (state.units.clone(), state.xp));
    assert_eq!(player.get_state().await.unwrap().state.resources, exact);
    assert_api_error(admin.set_resources(9_999, &exact).await, 404, "not_found");

    // XP is set the same way, up and down, and the level follows it.
    let config = GameConfig::default();
    let raised = admin.set_xp(info.id, 9_000).await.unwrap().state;
    assert_eq!((raised.xp, raised.level(&config)), (9_000, 13));
    assert_eq!(raised.resources, exact);
    let lowered = admin.set_xp(info.id, 0).await.unwrap().state;
    assert_eq!((lowered.xp, lowered.level(&config)), (0, 1));
    assert_eq!(player.get_state().await.unwrap().state.xp, 0);
    assert_api_error(admin.set_xp(9_999, 1).await, 404, "not_found");

    // Research: every node at its highest level, then back to nothing. A
    // level above a node's highest, or a node nobody defined, changes
    // nothing.
    let most: BTreeMap<String, u8> = config
        .tech
        .nodes
        .iter()
        .map(|node| (node.id.clone(), node.max_level()))
        .collect();
    let learned = admin.set_tech(info.id, &most).await.unwrap().state;
    assert_eq!(learned.tech, most);
    let node = config.tech.nodes[0].id.clone();
    let over = BTreeMap::from([(node.clone(), config.tech.nodes[0].max_level() + 1)]);
    assert_api_error(
        admin.set_tech(info.id, &over).await,
        400,
        "invalid_research",
    );
    let unknown = BTreeMap::from([("no_such_node".to_string(), 1)]);
    assert_api_error(
        admin.set_tech(info.id, &unknown).await,
        400,
        "invalid_research",
    );
    assert_eq!(player.get_state().await.unwrap().state.tech, most);
    let none = BTreeMap::from([(node, 0)]);
    let forgotten = admin.set_tech(info.id, &none).await.unwrap().state;
    assert!(forgotten.tech.is_empty());
    assert_api_error(admin.set_tech(9_999, &most).await, 404, "not_found");
}

#[tokio::test]
async fn players_cannot_use_the_config_and_player_admin_routes() {
    let app = TestApp::spawn().await;
    let (_, info, player) = admin_and_player(&app).await;
    let save = SaveConfigRequest {
        base_version: 1,
        config: GameConfig::default(),
    };

    assert_api_error(player.config_history().await, 403, "forbidden");
    assert_api_error(player.config_version(1).await, 403, "forbidden");
    assert_api_error(player.save_config(&save).await, 403, "forbidden");
    assert_api_error(player.player_state(info.id).await, 403, "forbidden");
    assert_api_error(
        player.grant(info.id, &Resources::default()).await,
        403,
        "forbidden",
    );
    assert_api_error(player.set_xp(info.id, 1_000_000).await, 403, "forbidden");
    assert_api_error(
        player.set_tech(info.id, &BTreeMap::new()).await,
        403,
        "forbidden",
    );
    // Not on their own island either.
    assert_api_error(
        player.set_resources(info.id, &Resources::default()).await,
        403,
        "forbidden",
    );
}

// --- Bot -------------------------------------------------------------------------

/// A bot plays for eight simulated hours through the API alone: merge, fight
/// every camp it expects to beat, heal, put healed units back, wait for the
/// respawn, repeat. Run with `--nocapture` to see how resources and level grow.
#[tokio::test]
async fn a_bot_clears_the_island_for_eight_simulated_hours() {
    let app = TestApp::spawn().await;
    let (_, _, bot) = admin_and_player(&app).await;
    let config = bot.get_config().await.unwrap().config;
    let mut state = bot.get_state().await.unwrap().state;
    let (mut fights, mut wins) = (0, 0);

    println!("hour  level     xp   gold   food    oil  tools crates  units wounded");
    for half_hour in 0..=16 {
        // Merge whatever can be merged.
        loop {
            let pair = state.units.iter().find_map(|a| {
                let cap = state.level_cap(&config, a.branch);
                let twin = state.units.iter().find(|b| {
                    b.id != a.id && (b.branch, b.level) == (a.branch, a.level) && a.level < cap
                })?;
                Some((a.id, twin.id))
            });
            let Some((from, to)) = pair else { break };
            state = bot
                .send_command(&Command::Merge { from, to })
                .await
                .unwrap()
                .state;
        }

        // Fight every standing camp that a preview says can be beaten.
        for index in 0..state.camps.len() {
            let camp = state.camps[index];
            let mut strongest = state.units.clone();
            strongest.sort_by_key(|unit| std::cmp::Reverse(unit.level));
            let units: Vec<UnitId> = strongest.iter().take(8).map(|unit| unit.id).collect();
            if camp.respawn_at.is_some() || units.is_empty() {
                continue;
            }
            let command = Command::AttackBandits { camp: index, units };
            let mut preview = state.clone();
            let expected =
                neowar_shared::rules::apply(&mut preview, &config, &command, app.clock.now(), 0);
            if !expected.is_ok_and(|battle| battle.is_some_and(|b| b.report.attacker_won)) {
                continue;
            }
            let response = bot.send_command(&command).await.unwrap();
            fights += 1;
            wins += u32::from(response.battle.unwrap().report.attacker_won);
            state = response.state;

            // Heal the fallen, wait for them, and put them back.
            for wounded in state.wounded.clone() {
                let heal = Command::Heal {
                    unit: wounded.troop.id,
                };
                if wounded.healing_until.is_none() && bot.send_command(&heal).await.is_ok() {
                    state = bot.get_state().await.unwrap().state;
                }
            }
            if let Some(done) = state.wounded.iter().filter_map(|w| w.healing_until).max() {
                app.clock.advance(done - app.clock.now());
                state = bot.get_state().await.unwrap().state;
            }
            for troop in state.reserve.clone() {
                let free = (0..state.grid_size)
                    .flat_map(|y| (0..state.grid_size).map(move |x| (x, y)))
                    .find(|(x, y)| state.tile_free(*x, *y))
                    .unwrap();
                let place = Command::PlaceFromReserve {
                    unit: troop.id,
                    x: free.0,
                    y: free.1,
                };
                state = bot.send_command(&place).await.unwrap().state;
            }
        }

        let r = state.resources;
        println!(
            "{:>4.1} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>7}",
            f64::from(half_hour) / 2.0,
            state.level(&config),
            state.xp,
            r.gold,
            r.food,
            r.oil,
            r.build_tools,
            r.tech_crates,
            state.units.len(),
            state.wounded.len(),
        );
        app.clock.advance(Duration::minutes(31));
        state = bot.get_state().await.unwrap().state;
    }
    println!("{wins} of {fights} fights won");

    assert!(fights >= 20, "only {fights} fights in eight hours");
    assert!(state.level(&config) >= 4);
    assert!(state.resources.gold > 1_000);
    assert_eq!(
        bot.get_reports().await.unwrap().len(),
        50.min(fights as usize)
    );
}
