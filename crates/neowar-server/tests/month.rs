//! A measurement, not a check: how long a steady player takes to reach the
//! top of the game on the default numbers. It prints a line a day.
//!
//! ```text
//! cargo test -p neowar-server --test month -- --ignored --nocapture
//! ```

mod common;

use chrono::Duration;
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_server::world::{populate, run_due};
use neowar_shared::combat;
use neowar_shared::config::{Branch, BuildingKind, Cost, GameConfig, NodeKind, Stack, TechEffect};
use neowar_shared::protocol::Role;
use neowar_shared::rules::{self, Command, RuleError};
use neowar_shared::state::{PlayerState, Unit, UnitId};
use neowar_shared::world::{Mission, ObjectKind, StartMarch};

/// Hours from one sitting to the next: the player sits down at 08:00, 13:00
/// and 20:00, for twenty minutes each time.
const UNTIL_NEXT: [i64; 3] = [5, 7, 12];
/// A sitting is this many turns of five minutes.
const TURNS: usize = 4;
const DAYS: usize = 90;
/// A fight is taken when it comes out without a loss under this many seeds.
const SEEDS: u64 = 32;
/// A stage of the stronghold is taken when it is won under all of them with
/// at most this many units lost, for the hospital to mend.
const LOST_FOR_A_STAGE: u32 = 7;
/// Days played on after everything is at its highest level.
const DAYS_AFTER: usize = 7;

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

fn covers(state: &PlayerState, costs: &[Cost]) -> bool {
    let sum = |of: fn(&Cost) -> u64| costs.iter().map(of).sum::<u64>();
    let have = state.resources;
    have.gold >= sum(|cost| cost.gold)
        && have.food >= sum(|cost| cost.food)
        && have.oil >= sum(|cost| cost.oil)
}

/// The units at home, strongest first.
fn idle(state: &PlayerState) -> Vec<Unit> {
    let mut units: Vec<Unit> = state.units.to_vec();
    units.retain(|unit| unit.march.is_none());
    units.sort_by_key(|unit| std::cmp::Reverse(unit.level));
    units
}

fn stacks(units: &[Unit]) -> Vec<Stack> {
    let stack = |unit: &Unit| Stack {
        branch: unit.branch,
        level: unit.level,
        special: unit.special,
        count: 1,
    };
    units.iter().map(stack).collect()
}

/// What the island does in one turn: place, merge, fight what is safe,
/// heal, hire, research, build, upgrade, and train with what is left over
/// once the next upgrade is put aside. Returns the fights won.
async fn island_turn(
    app: &TestApp,
    bot: &Client,
    config: &GameConfig,
    state: &mut PlayerState,
) -> u32 {
    for troop in state.reserve.clone() {
        if let Some((x, y)) = free_area(state, 1) {
            let unit = troop.id;
            let place = Command::PlaceFromReserve { unit, x, y };
            attempt(app, bot, config, state, place).await;
        }
    }
    loop {
        let pair = state.units.iter().find_map(|a| {
            let twin = state.units.iter().find(|b| {
                let (from, to) = (a.id, b.id);
                let merge = Command::MergeAll { from, to };
                rules::check(state, config, &merge, app.clock.now()).is_ok()
            })?;
            Some((a.id, twin.id))
        });
        let Some((from, to)) = pair else { break };
        attempt(app, bot, config, state, Command::MergeAll { from, to }).await;
    }

    let mut wins = 0;
    for camp in 0..state.camps.len() {
        let size = state.force_size(config);
        let units: Vec<UnitId> = idle(state).iter().take(size).map(|unit| unit.id).collect();
        let command = Command::AttackBandits { camp, units };
        let safe = |battle: &rules::Battle| {
            battle.report.attacker_won && battle.wounded + battle.dead == 0
        };
        let sure = (0..SEEDS).all(|seed| {
            let mut preview = state.clone();
            let expected = rules::apply(&mut preview, config, &command, app.clock.now(), seed);
            expected.is_ok_and(|battle| battle.as_ref().is_some_and(safe))
        });
        if sure {
            *state = bot.send_command(&command).await.unwrap().state;
            wins += 1;
        }
    }
    loop {
        let size = state.force_size(config);
        let units: Vec<UnitId> = idle(state).iter().take(size).map(|unit| unit.id).collect();
        let command = Command::AttackStronghold { units };
        let sure = (0..SEEDS).all(|seed| {
            let mut preview = state.clone();
            let expected = rules::apply(&mut preview, config, &command, app.clock.now(), seed);
            expected.is_ok_and(|battle| {
                battle.is_some_and(|battle| {
                    battle.report.attacker_won && battle.wounded + battle.dead <= LOST_FOR_A_STAGE
                })
            })
        });
        if !sure {
            break;
        }
        *state = bot.send_command(&command).await.unwrap().state;
    }
    for wounded in state.wounded.clone() {
        let unit = wounded.troop.id;
        attempt(app, bot, config, state, Command::Heal { unit }).await;
    }
    for template in &config.heroes.templates {
        let template = template.id.clone();
        attempt(app, bot, config, state, Command::HireHero { template }).await;
    }
    // What gems and pearls buy first: they buy little else.
    let mut nodes: Vec<_> = config.tech.nodes.iter().collect();
    nodes.sort_by_key(|node| node.gems == 0);
    for node in nodes {
        let node = node.id.clone();
        attempt(app, bot, config, state, Command::Research { node }).await;
    }
    for kind in BuildingKind::ALL {
        let size = config.buildings.spec(kind).size;
        if let Some((x, y)) = free_area(state, size) {
            attempt(app, bot, config, state, Command::Build { kind, x, y }).await;
        }
    }
    // What the next upgrade costs is put aside before anything is trained:
    // the HQ's if only its price is in the way, else the cheapest.
    let mut aside: Vec<(bool, Cost)> = Vec::new();
    for building in state.buildings.clone() {
        let upgrade = Command::Upgrade {
            building: building.id,
        };
        match rules::check(state, config, &upgrade, app.clock.now()) {
            Ok(_) => {
                *state = bot.send_command(&upgrade).await.unwrap().state;
            }
            Err(RuleError::NotEnoughResources) => {
                let cost = config.buildings.cost(building.kind, building.level + 1);
                aside.push((building.kind != BuildingKind::Hq, cost));
            }
            Err(_) => {}
        }
    }
    aside.sort_by_key(|(other, cost)| (*other, cost.gold));
    let aside = aside.first().map(|(_, cost)| *cost);
    for branch in Branch::ALL {
        for level in (1..=state.trainable_level(config, branch)).rev() {
            let train = Command::Train {
                branch,
                level,
                building: None,
            };
            let price = config.training.cost(branch, level);
            let both: Vec<Cost> = aside.into_iter().chain([price]).collect();
            while covers(state, &both) && attempt(app, bot, config, state, train.clone()).await {}
        }
    }
    wins
}

/// What the marches do in one turn: the strongest idle units take every
/// pirate camp in sight that is safe, and the rest gather what the island
/// holds least of. Returns the pirate camps attacked and the fields
/// gathered from.
async fn world_turn(bot: &Client, config: &GameConfig, state: &mut PlayerState) -> (u32, u32) {
    let slots = config.world.march_slots(state.hq_level());
    let view = bot.world_view().await.unwrap();
    let (mut attacked, mut gathered) = (0, 0);

    let mut pirates: Vec<_> = view
        .objects
        .iter()
        .filter_map(|object| match object.kind {
            ObjectKind::Pirates { level } => Some((level, object.cell)),
            _ => None,
        })
        .collect();
    pirates.sort_by_key(|(level, _)| std::cmp::Reverse(*level));
    for (level, target) in pirates {
        if state.marches.len() >= slots {
            break;
        }
        let Some(camp) = config.world.pirate_level(level) else {
            continue;
        };
        let mut force = idle(state);
        force.truncate(state.force_size(config));
        let bonuses = (
            &state.march_bonuses(config, -1),
            &combat::Bonuses::default(),
        );
        let sure = !force.is_empty()
            && (0..SEEDS).all(|seed| {
                let report =
                    combat::resolve_with(&stacks(&force), &camp.force, bonuses, config, seed);
                let standing = report
                    .rounds
                    .last()
                    .map(|round| round.attacker_alive.clone());
                report.attacker_won && standing.is_some_and(|alive| alive.iter().all(|n| *n == 1))
            });
        if !sure {
            continue;
        }
        let order = StartMarch {
            mission: Mission::AttackPirates,
            target,
            units: force.iter().map(|unit| unit.id).collect(),
            hero: None,
        };
        if let Ok(response) = bot.start_march(&order).await {
            *state = response.state;
            attacked += 1;
        }
    }

    let mut fields: Vec<_> = view
        .objects
        .iter()
        .filter_map(|object| match object.kind {
            ObjectKind::Node {
                kind,
                amount,
                occupied: false,
            } if amount > 0 => Some((kind, amount, object.cell)),
            _ => None,
        })
        .collect();
    while state.marches.len() < slots {
        let have = state.resources;
        let wanted = [
            (have.gold, NodeKind::Gold),
            (have.food, NodeKind::Food),
            (have.oil, NodeKind::Oil),
        ];
        let wanted = wanted.iter().min_by_key(|(amount, _)| *amount).unwrap().1;
        let of_kind = fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.0 == wanted);
        let Some((index, _)) = of_kind.max_by_key(|(_, field)| field.1) else {
            break;
        };
        let (_, amount, target) = fields.swap_remove(index);
        // The weakest units that can carry the field away, as many as a
        // force may hold.
        let mut force = idle(state);
        force.reverse();
        force.truncate(state.force_size(config));
        let mut carry = 0;
        force.retain(|unit| {
            let needed = carry < amount;
            carry += u64::from(unit.level) * config.world.carry_per_level;
            needed
        });
        if force.is_empty() {
            break;
        }
        let order = StartMarch {
            mission: Mission::Gather,
            target,
            units: force.iter().map(|unit| unit.id).collect(),
            hero: None,
        };
        let Ok(response) = bot.start_march(&order).await else {
            break;
        };
        *state = response.state;
        gathered += 1;
    }
    (attacked, gathered)
}

/// Everything at its highest level: the player, every building the HQ
/// allows, and every tech node.
fn at_the_top(state: &PlayerState, config: &GameConfig) -> bool {
    let top = config.buildings.hq_levels.len() as u8;
    let allowed = |kind: BuildingKind| match kind {
        BuildingKind::Barracks | BuildingKind::Dock | BuildingKind::Hangar => usize::from(
            config
                .buildings
                .hq_levels
                .last()
                .unwrap()
                .capacity_buildings,
        ),
        _ => 1,
    };
    let built = BuildingKind::ALL.into_iter().all(|kind| {
        let of_kind = state.buildings.iter().filter(|b| b.kind == kind);
        of_kind.filter(|building| building.level == top).count() == allowed(kind)
    });
    let researched = config.tech.nodes.iter().all(|node| {
        let most = match node.effect {
            TechEffect::Upgrade { max_level, .. } => max_level,
            TechEffect::Unlock { .. } => 1,
        };
        state.tech_level(&node.id) == most
    });
    let level = 1 + config.progression.level_xp.len() as u32;
    built && researched && state.level(config) == level
}

#[tokio::test]
#[ignore = "a measurement that takes minutes: run it with --ignored --nocapture"]
async fn a_steady_player_plays_towards_the_top_of_the_game() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, mut bot) = app.user(&admin, "bot", Role::Player).await;
    let config = bot.get_config().await.unwrap().config;
    let mut state = bot.get_state().await.unwrap().state;
    let (mut bandits, mut pirates, mut trips) = (0, 0, 0);
    let mut finished = None;

    println!(
        " day level  hq builds  tech units best       gold       food        oil tools crates  gems pearls heroes bandits pirates trips stage"
    );
    for day in 1..=DAYS {
        // A session does not last the whole run.
        bot = app.login("bot", PASSWORD).await;
        for hours in UNTIL_NEXT {
            for _ in 0..TURNS {
                bandits += island_turn(&app, &bot, &config, &mut state).await;
                let (attacked, gathered) = world_turn(&bot, &config, &mut state).await;
                pirates += attacked;
                trips += gathered;
                if finished.is_none() && at_the_top(&state, &config) {
                    finished = Some(day);
                }
                app.clock.advance(Duration::minutes(5));
                run_due(&app.state).await.unwrap();
                populate(&app.state).await.unwrap();
                state = bot.get_state().await.unwrap().state;
            }
            app.clock
                .advance(Duration::hours(hours) - Duration::minutes(5 * TURNS as i64));
            run_due(&app.state).await.unwrap();
            populate(&app.state).await.unwrap();
            state = bot.get_state().await.unwrap().state;
        }
        let r = state.resources;
        let builds: u32 = state.buildings.iter().map(|b| u32::from(b.level)).sum();
        let tech: u32 = state.tech.values().map(|level| u32::from(*level)).sum();
        println!(
            "{day:>4} {:>5} {:>3} {builds:>6} {tech:>5} {:>5} {:>4} {:>10} {:>10} {:>10} {:>5} {:>6} {:>5} {:>6} {:>6} {bandits:>7} {pirates:>7} {trips:>5} {:>5}",
            state.level(&config),
            state.hq_level(),
            state.units.len() + state.reserve.len(),
            state.units.iter().map(|unit| unit.level).max().unwrap_or(0),
            r.gold,
            r.food,
            r.oil,
            r.build_tools,
            r.tech_crates,
            r.gems,
            r.pearls,
            state.heroes.len(),
            state.stronghold,
        );
        if finished.is_some_and(|finished| day >= finished + DAYS_AFTER) {
            break;
        }
    }
    match finished {
        Some(day) => println!("everything at its highest level on day {day}"),
        None => println!("not at the top after {DAYS} days"),
    }
}
