//! What a player may do to their island. Pure: the time and the random seed
//! are arguments, and nothing here reads a clock, a file or a global.
//! The server uses these to decide; clients use them only to preview.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::combat::{self, BattleReport};
use crate::config::{GameConfig, LootTable, Stack};
use crate::rng::Rng;
use crate::state::{PlayerState, Resources, Troop, Unit, UnitId, Wounded};

/// One island action a player asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Merge `from` into `to`: `from` disappears and `to` gains a level.
    Merge { from: UnitId, to: UnitId },
    /// Move a unit to a free tile.
    Move { unit: UnitId, x: u8, y: u8 },
    /// Send units from the grid against the bandit camp at index `camp`.
    AttackBandits { camp: usize, units: Vec<UnitId> },
    /// Pay to heal a wounded unit. It joins the reserve when done.
    Heal { unit: UnitId },
    /// Put a unit from the reserve onto a free tile.
    PlaceFromReserve { unit: UnitId, x: u8, y: u8 },
}

/// Why a command was refused. Nothing changes when one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleError {
    UnitNotFound,
    SameUnit,
    UnitsDiffer,
    LevelCapReached,
    OutOfBounds,
    TileOccupied,
    CampNotFound,
    CampDefeated,
    NoUnitsPicked,
    ForceTooLarge,
    AlreadyHealing,
    NotEnoughResources,
}

impl RuleError {
    /// Stable code, safe for clients to match on.
    pub fn code(self) -> &'static str {
        match self {
            RuleError::UnitNotFound => "unit_not_found",
            RuleError::SameUnit => "same_unit",
            RuleError::UnitsDiffer => "units_differ",
            RuleError::LevelCapReached => "level_cap_reached",
            RuleError::OutOfBounds => "out_of_bounds",
            RuleError::TileOccupied => "tile_occupied",
            RuleError::CampNotFound => "camp_not_found",
            RuleError::CampDefeated => "camp_defeated",
            RuleError::NoUnitsPicked => "no_units_picked",
            RuleError::ForceTooLarge => "force_too_large",
            RuleError::AlreadyHealing => "already_healing",
            RuleError::NotEnoughResources => "not_enough_resources",
        }
    }
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RuleError::UnitNotFound => "That unit is not there any more.",
            RuleError::SameUnit => "A unit cannot be used twice.",
            RuleError::UnitsDiffer => "Only identical units of the same level can merge.",
            RuleError::LevelCapReached => "These units are already at the level cap.",
            RuleError::OutOfBounds => "That tile is outside the island.",
            RuleError::TileOccupied => "That tile is occupied.",
            RuleError::CampNotFound => "There is no such bandit camp.",
            RuleError::CampDefeated => "That camp is already defeated.",
            RuleError::NoUnitsPicked => "Pick at least one unit for the attack.",
            RuleError::ForceTooLarge => "That is more units than one force can hold.",
            RuleError::AlreadyHealing => "That unit is already being healed.",
            RuleError::NotEnoughResources => "You do not have enough resources.",
        })
    }
}

impl std::error::Error for RuleError {}

/// What a fight against a bandit camp came to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Battle {
    pub camp_level: u8,
    pub report: BattleReport,
    /// Nothing when the attack failed.
    pub loot: Resources,
    pub xp: u64,
    /// Of the units the player lost: how many can be healed, and how many
    /// are gone for good.
    pub wounded: u32,
    pub dead: u32,
}

/// Completes every timer that is due at `now`: defeated camps come back and
/// healed units join the reserve. Returns whether anything changed.
pub fn settle(state: &mut PlayerState, config: &GameConfig, now: DateTime<Utc>) -> bool {
    let mut changed = false;
    let player_level = i64::from(state.level(config));
    for camp in &mut state.camps {
        if camp.respawn_at.is_some_and(|at| at <= now) {
            // Six camps spread from two levels below the player to three above.
            let level = player_level + i64::from(camp.first_level) - 3;
            camp.level = level.clamp(1, config.bandits.levels.len() as i64) as u8;
            camp.respawn_at = None;
            changed = true;
        }
    }
    let healed = |wounded: &Wounded| wounded.healing_until.is_some_and(|at| at <= now);
    for wounded in state.wounded.iter().filter(|wounded| healed(wounded)) {
        state.reserve.push(wounded.troop);
        changed = true;
    }
    state.wounded.retain(|wounded| !healed(wounded));
    changed
}

/// Validates and performs one command on a settled state. On error the state
/// is untouched. `seed` drives every random outcome of the command.
pub fn apply(
    state: &mut PlayerState,
    config: &GameConfig,
    command: &Command,
    now: DateTime<Utc>,
    seed: u64,
) -> Result<Option<Battle>, RuleError> {
    match *command {
        Command::Merge { from, to } => merge(state, config, from, to)?,
        Command::Move { unit, x, y } => move_unit(state, unit, x, y)?,
        Command::AttackBandits { camp, ref units } => {
            return attack_bandits(state, config, camp, units, now, seed).map(Some);
        }
        Command::Heal { unit } => heal(state, config, unit, now)?,
        Command::PlaceFromReserve { unit, x, y } => place_from_reserve(state, unit, x, y)?,
    }
    Ok(None)
}

/// Whether `command` would be accepted, without changing anything.
pub fn check(
    state: &PlayerState,
    config: &GameConfig,
    command: &Command,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    apply(&mut state.clone(), config, command, now, 0).map(drop)
}

fn merge(
    state: &mut PlayerState,
    config: &GameConfig,
    from: UnitId,
    to: UnitId,
) -> Result<(), RuleError> {
    if from == to {
        return Err(RuleError::SameUnit);
    }
    let source = *state.unit(from).ok_or(RuleError::UnitNotFound)?;
    let target = *state.unit(to).ok_or(RuleError::UnitNotFound)?;
    if (source.branch, source.level, source.special)
        != (target.branch, target.level, target.special)
    {
        return Err(RuleError::UnitsDiffer);
    }
    if target.level >= state.level_cap(config, target.branch) {
        return Err(RuleError::LevelCapReached);
    }
    state.units.retain(|unit| unit.id != from);
    for unit in &mut state.units {
        if unit.id == to {
            unit.level += 1;
        }
    }
    Ok(())
}

fn check_free(state: &PlayerState, x: u8, y: u8) -> Result<(), RuleError> {
    if !state.in_bounds(x, y) {
        Err(RuleError::OutOfBounds)
    } else if !state.tile_free(x, y) {
        Err(RuleError::TileOccupied)
    } else {
        Ok(())
    }
}

fn move_unit(state: &mut PlayerState, id: UnitId, x: u8, y: u8) -> Result<(), RuleError> {
    if state.unit(id).is_none() {
        return Err(RuleError::UnitNotFound);
    }
    check_free(state, x, y)?;
    for unit in &mut state.units {
        if unit.id == id {
            (unit.x, unit.y) = (x, y);
        }
    }
    Ok(())
}

fn place_from_reserve(state: &mut PlayerState, id: UnitId, x: u8, y: u8) -> Result<(), RuleError> {
    let index = state.reserve.iter().position(|troop| troop.id == id);
    let index = index.ok_or(RuleError::UnitNotFound)?;
    check_free(state, x, y)?;
    let troop = state.reserve.remove(index);
    state.units.push(Unit {
        id: troop.id,
        branch: troop.branch,
        level: troop.level,
        special: troop.special,
        x,
        y,
    });
    Ok(())
}

fn heal(
    state: &mut PlayerState,
    config: &GameConfig,
    id: UnitId,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    let index = state.wounded.iter().position(|unit| unit.troop.id == id);
    let index = index.ok_or(RuleError::UnitNotFound)?;
    let wounded = state.wounded[index];
    if wounded.healing_until.is_some() {
        return Err(RuleError::AlreadyHealing);
    }
    let (branch, level) = (wounded.troop.branch, wounded.troop.level);
    let cost = config.healing.cost(&config.training, branch, level);
    if !state.resources.can_pay(&cost) {
        return Err(RuleError::NotEnoughResources);
    }
    state.resources.pay(&cost);
    let seconds = config.healing.seconds(&config.training, branch, level);
    state.wounded[index].healing_until = Some(now + Duration::seconds(seconds));
    Ok(())
}

/// One roll on a loot table.
pub fn roll_loot(table: &LootTable, rng: &mut Rng) -> Resources {
    let mut loot = Resources {
        gold: rng.range(table.gold.min, table.gold.max),
        food: rng.range(table.food.min, table.food.max),
        oil: rng.range(table.oil.min, table.oil.max),
        ..Resources::default()
    };
    if rng.chance(table.build_tools_chance) {
        loot.build_tools = 1;
    }
    if rng.chance(table.tech_crate_chance) {
        loot.tech_crates = 1;
    }
    if rng.chance(table.gems.chance) {
        loot.gems = rng.range(table.gems.min, table.gems.max);
    }
    if rng.chance(table.pearls.chance) {
        loot.pearls = rng.range(table.pearls.min, table.pearls.max);
    }
    loot
}

fn attack_bandits(
    state: &mut PlayerState,
    config: &GameConfig,
    camp_index: usize,
    picked: &[UnitId],
    now: DateTime<Utc>,
    seed: u64,
) -> Result<Battle, RuleError> {
    let camp = *state.camps.get(camp_index).ok_or(RuleError::CampNotFound)?;
    if camp.respawn_at.is_some() {
        return Err(RuleError::CampDefeated);
    }
    let bandits = config
        .bandits
        .levels
        .get(usize::from(camp.level).wrapping_sub(1))
        .ok_or(RuleError::CampNotFound)?;
    if picked.is_empty() {
        return Err(RuleError::NoUnitsPicked);
    }
    if picked.len() > state.force_size(config) {
        return Err(RuleError::ForceTooLarge);
    }

    // Group the picked units into stacks, remembering who is in each.
    let mut force: Vec<(Stack, Vec<UnitId>)> = Vec::new();
    for (position, id) in picked.iter().enumerate() {
        if picked[..position].contains(id) {
            return Err(RuleError::SameUnit);
        }
        let unit = state.unit(*id).ok_or(RuleError::UnitNotFound)?;
        let same = |stack: &Stack| {
            (stack.branch, stack.level, stack.special) == (unit.branch, unit.level, unit.special)
        };
        match force.iter_mut().find(|(stack, _)| same(stack)) {
            Some((stack, members)) => {
                stack.count += 1;
                members.push(*id);
            }
            None => force.push((
                Stack {
                    branch: unit.branch,
                    level: unit.level,
                    special: unit.special,
                    count: 1,
                },
                vec![*id],
            )),
        }
    }

    let stacks: Vec<Stack> = force.iter().map(|(stack, _)| *stack).collect();
    let report = combat::resolve(&stacks, &bandits.force, config, seed);

    // Casualties: the first units picked of each kind are the ones lost.
    let (mut wounded, mut dead) = (0, 0);
    for ((_, members), lost) in force.iter().zip(&report.attacker_losses) {
        let lost = &members[..*lost as usize];
        let can_be_wounded =
            (lost.len() as f64 * config.combat.bandit_wounded_share).round() as usize;
        for (position, id) in lost.iter().enumerate() {
            let unit = *state.unit(*id).expect("picked units were checked above");
            state.units.retain(|other| other.id != *id);
            if position < can_be_wounded && state.wounded_space(config, unit.branch) {
                state.wounded.push(Wounded {
                    troop: Troop {
                        id: unit.id,
                        branch: unit.branch,
                        level: unit.level,
                        special: unit.special,
                    },
                    healing_until: None,
                });
                wounded += 1;
            } else {
                dead += 1;
            }
        }
    }

    let (mut loot, mut xp) = (Resources::default(), 0);
    if report.attacker_won {
        // A separate stream, so loot does not depend on how long the fight ran.
        loot = roll_loot(&bandits.loot, &mut Rng::new(seed ^ 0x6c6f_6f74));
        xp = bandits.xp;
        state.resources.add(&loot);
        state.xp = state.xp.saturating_add(xp);
        let respawn = Duration::seconds(i64::from(config.bandits.respawn_seconds));
        state.camps[camp_index].respawn_at = Some(now + respawn);
    }
    Ok(Battle {
        camp_level: camp.level,
        report,
        loot,
        xp,
        wounded,
        dead,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Branch;

    fn now() -> DateTime<Utc> {
        "2026-01-01T00:00:00Z".parse().unwrap()
    }

    fn setup() -> (PlayerState, GameConfig) {
        let config = GameConfig::default();
        (PlayerState::new(&config), config)
    }

    fn run(
        state: &mut PlayerState,
        config: &GameConfig,
        command: Command,
    ) -> Result<Option<Battle>, RuleError> {
        apply(state, config, &command, now(), 1)
    }

    fn refusal(state: &PlayerState, config: &GameConfig, command: Command) -> Option<RuleError> {
        check(state, config, &command, now()).err()
    }

    fn ids(state: &PlayerState, count: usize) -> Vec<UnitId> {
        state.units.iter().take(count).map(|unit| unit.id).collect()
    }

    /// The index of the camp that currently has `level`.
    fn camp(state: &PlayerState, level: u8) -> usize {
        state
            .camps
            .iter()
            .position(|camp| camp.level == level)
            .unwrap()
    }

    /// Two level-1 soldiers are worth one level-2 soldier, and so on.
    fn total_value(state: &PlayerState) -> u64 {
        state
            .units
            .iter()
            .map(|unit| 1u64 << (unit.level - 1))
            .sum()
    }

    // --- Merge and move ------------------------------------------------------

    #[test]
    fn merge_removes_the_source_and_levels_the_target_in_place() {
        let (mut state, config) = setup();
        let (from, to) = (state.units[0], state.units[1]);
        let merge = Command::Merge {
            from: from.id,
            to: to.id,
        };
        assert_eq!(run(&mut state, &config, merge), Ok(None));

        assert_eq!(state.units.len(), 15);
        assert!(state.unit(from.id).is_none());
        let merged = state.unit(to.id).unwrap();
        assert_eq!((merged.level, merged.x, merged.y), (2, to.x, to.y));
    }

    #[test]
    fn merge_refusals() {
        let (mut state, config) = setup();
        let ids = ids(&state, 16);
        let merge = |from, to| Command::Merge { from, to };

        assert_eq!(
            refusal(&state, &config, merge(ids[0], ids[0])),
            Some(RuleError::SameUnit)
        );
        assert_eq!(
            refusal(&state, &config, merge(ids[0], 9999)),
            Some(RuleError::UnitNotFound)
        );
        assert_eq!(
            refusal(&state, &config, merge(9999, ids[0])),
            Some(RuleError::UnitNotFound)
        );

        // Different level.
        run(&mut state, &config, merge(ids[0], ids[1])).unwrap();
        assert_eq!(
            refusal(&state, &config, merge(ids[2], ids[1])),
            Some(RuleError::UnitsDiffer)
        );
        // Different branch and different special flag.
        state.units[5].branch = Branch::Navy;
        state.units[6].special = true;
        let (navy, special, plain) = (state.units[5].id, state.units[6].id, state.units[7].id);
        assert_eq!(
            refusal(&state, &config, merge(navy, plain)),
            Some(RuleError::UnitsDiffer)
        );
        assert_eq!(
            refusal(&state, &config, merge(special, plain)),
            Some(RuleError::UnitsDiffer)
        );
    }

    #[test]
    fn merging_stops_at_the_level_cap() {
        let (mut state, config) = setup();
        let cap = state.level_cap(&config, Branch::Army);
        assert_eq!(cap, 4);
        state.units[0].level = cap;
        state.units[1].level = cap;
        let command = Command::Merge {
            from: state.units[0].id,
            to: state.units[1].id,
        };
        let before = state.clone();
        assert_eq!(
            run(&mut state, &config, command),
            Err(RuleError::LevelCapReached)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn move_goes_to_a_free_tile_only() {
        let (mut state, config) = setup();
        let (unit, other, camp) = (state.units[0], state.units[1], state.camps[0]);
        let go = |x, y| Command::Move {
            unit: unit.id,
            x,
            y,
        };

        for (x, y) in [(other.x, other.y), (unit.x, unit.y), (camp.x, camp.y)] {
            assert_eq!(
                refusal(&state, &config, go(x, y)),
                Some(RuleError::TileOccupied)
            );
        }
        for (x, y) in [(state.grid_size, 0), (0, 255)] {
            assert_eq!(
                refusal(&state, &config, go(x, y)),
                Some(RuleError::OutOfBounds)
            );
        }
        let ghost = Command::Move {
            unit: 9999,
            x: 0,
            y: 0,
        };
        assert_eq!(
            refusal(&state, &config, ghost),
            Some(RuleError::UnitNotFound)
        );

        run(&mut state, &config, go(0, 0)).unwrap();
        let moved = state.unit(unit.id).unwrap();
        assert_eq!((moved.x, moved.y), (0, 0));
        assert_eq!(state.units.len(), 16);
    }

    /// Thousands of random merges and moves, valid or not: the total unit
    /// value never changes, no two things share a tile, and a refusal
    /// changes nothing.
    #[test]
    fn random_commands_keep_the_island_consistent() {
        let (mut state, config) = setup();
        let value = total_value(&state);
        let mut rng = Rng::new(0x2545_f491_4f6c_dd1d);

        for _ in 0..5000 {
            let count = state.units.len() as u64;
            let pick = |rng: &mut Rng| state.units[rng.range(0, count - 1) as usize].id;
            let command = if rng.chance(0.5) {
                Command::Merge {
                    from: pick(&mut rng),
                    to: pick(&mut rng),
                }
            } else {
                Command::Move {
                    unit: pick(&mut rng),
                    x: rng.range(0, 13) as u8,
                    y: rng.range(0, 13) as u8,
                }
            };
            let before = state.clone();
            if run(&mut state, &config, command).is_err() {
                assert_eq!(state, before);
            }

            assert_eq!(total_value(&state), value);
            let mut tiles: Vec<_> = state.units.iter().map(|unit| (unit.x, unit.y)).collect();
            tiles.extend(state.camps.iter().map(|camp| (camp.x, camp.y)));
            tiles.sort_unstable();
            tiles.dedup();
            assert_eq!(tiles.len(), state.units.len() + state.camps.len());
            assert!(state.units.iter().all(|unit| {
                state.in_bounds(unit.x, unit.y)
                    && unit.level <= state.level_cap(&config, unit.branch)
            }));
        }
        // Sixteen soldiers under a cap of 4 always end as two level-4 units.
        assert_eq!(state.units.len(), 2);
    }

    // --- Bandits -------------------------------------------------------------

    #[test]
    fn beating_a_camp_gives_loot_and_xp_and_starts_its_respawn() {
        let (mut state, config) = setup();
        let target = camp(&state, 1);
        let attack = Command::AttackBandits {
            camp: target,
            units: ids(&state, 8),
        };
        let battle = run(&mut state, &config, attack.clone()).unwrap().unwrap();

        assert!(battle.report.attacker_won);
        assert_eq!((battle.camp_level, battle.xp), (1, 10));
        assert_eq!((battle.wounded, battle.dead), (0, 0));
        assert_eq!(state.units.len(), 16);
        assert_eq!((state.xp, state.resources), (10, battle.loot));
        assert_eq!(
            state.camps[target].respawn_at,
            Some(now() + Duration::minutes(30))
        );
        assert_eq!(state.next_timer(), state.camps[target].respawn_at);

        // It cannot be attacked again while it is gone.
        assert_eq!(
            refusal(&state, &config, attack),
            Some(RuleError::CampDefeated)
        );
    }

    #[test]
    fn loot_stays_within_the_table_and_rare_drops_happen_sometimes() {
        let config = GameConfig::default();
        let table = &config.bandits.levels[2].loot;
        let (mut tools, mut gems) = (0, 0);
        for seed in 0..2000 {
            let loot = roll_loot(table, &mut Rng::new(seed));
            assert!((table.gold.min..=table.gold.max).contains(&loot.gold));
            assert!((table.food.min..=table.food.max).contains(&loot.food));
            assert!((table.oil.min..=table.oil.max).contains(&loot.oil));
            assert!(loot.build_tools <= 1 && loot.tech_crates <= 1);
            assert!(loot.gems <= table.gems.max && loot.pearls <= table.pearls.max);
            tools += loot.build_tools;
            gems += u64::from(loot.gems > 0);
        }
        // 30% and 5% of 2000 rolls.
        assert!((500..700).contains(&tools), "{tools}");
        assert!((60..140).contains(&gems), "{gems}");
    }

    #[test]
    fn a_battle_replays_from_its_seed() {
        let (mut state, config) = setup();
        let attack = Command::AttackBandits {
            camp: camp(&state, 3),
            units: ids(&state, 8),
        };
        let battle = apply(&mut state, &config, &attack, now(), 77)
            .unwrap()
            .unwrap();
        let report = &battle.report;
        assert_eq!(report.seed, 77);
        assert_eq!(
            &combat::resolve(&report.attacker, &report.defender, &config, report.seed),
            report
        );
    }

    #[test]
    fn a_lost_attack_costs_the_force_and_leaves_the_camp() {
        let (mut state, config) = setup();
        let target = camp(&state, 6);
        let picked = ids(&state, 8);
        let attack = Command::AttackBandits {
            camp: target,
            units: picked.clone(),
        };
        let battle = run(&mut state, &config, attack).unwrap().unwrap();

        assert!(!battle.report.attacker_won);
        assert_eq!((battle.xp, battle.loot), (0, Resources::default()));
        assert_eq!(state.camps[target].respawn_at, None);
        // On the player's own island every lost unit is wounded, not dead.
        assert_eq!((battle.wounded, battle.dead), (8, 0));
        assert_eq!(state.units.len(), 8);
        let wounded: Vec<_> = state.wounded.iter().map(|unit| unit.troop.id).collect();
        assert_eq!(wounded, picked);
    }

    #[test]
    fn losses_beyond_the_wounded_capacity_are_gone() {
        let (mut state, mut config) = setup();
        config.healing.base_capacity = 3;
        let attack = Command::AttackBandits {
            camp: camp(&state, 6),
            units: ids(&state, 8),
        };
        let battle = run(&mut state, &config, attack).unwrap().unwrap();
        assert_eq!((battle.wounded, battle.dead), (3, 5));
        assert_eq!((state.units.len(), state.wounded.len()), (8, 3));

        // And with a wounded share of zero, nobody is saved.
        let (mut state, mut config) = setup();
        config.combat.bandit_wounded_share = 0.0;
        let attack = Command::AttackBandits {
            camp: camp(&state, 6),
            units: ids(&state, 8),
        };
        let battle = run(&mut state, &config, attack).unwrap().unwrap();
        assert_eq!((battle.wounded, battle.dead), (0, 8));
        assert!(state.wounded.is_empty());
    }

    #[test]
    fn attack_refusals() {
        let (mut state, config) = setup();
        let attack = |camp, units| Command::AttackBandits { camp, units };
        let some = ids(&state, 2);

        assert_eq!(
            refusal(&state, &config, attack(99, some.clone())),
            Some(RuleError::CampNotFound)
        );
        assert_eq!(
            refusal(&state, &config, attack(0, vec![])),
            Some(RuleError::NoUnitsPicked)
        );
        assert_eq!(
            refusal(&state, &config, attack(0, ids(&state, 9))),
            Some(RuleError::ForceTooLarge)
        );
        assert_eq!(
            refusal(&state, &config, attack(0, vec![some[0], some[0]])),
            Some(RuleError::SameUnit)
        );
        assert_eq!(
            refusal(&state, &config, attack(0, vec![some[0], 9999])),
            Some(RuleError::UnitNotFound)
        );

        // A unit that is not on the grid cannot fight.
        let benched = state.units.remove(0);
        state.reserve.push(Troop {
            id: benched.id,
            branch: benched.branch,
            level: benched.level,
            special: false,
        });
        assert_eq!(
            refusal(&state, &config, attack(0, vec![benched.id])),
            Some(RuleError::UnitNotFound)
        );
    }

    #[test]
    fn a_camp_is_back_after_thirty_minutes_and_not_before() {
        let (mut state, config) = setup();
        let target = camp(&state, 1);
        let attack = Command::AttackBandits {
            camp: target,
            units: ids(&state, 8),
        };
        run(&mut state, &config, attack).unwrap();
        let due = now() + Duration::minutes(30);

        assert!(!settle(&mut state, &config, due - Duration::seconds(1)));
        assert!(state.camps[target].respawn_at.is_some());

        assert!(settle(&mut state, &config, due));
        assert_eq!(state.camps[target].respawn_at, None);
        assert!(!settle(&mut state, &config, due));
    }

    #[test]
    fn respawn_levels_follow_the_player_level() {
        let (mut state, config) = setup();
        let levels_after_respawn = |state: &mut PlayerState| {
            for camp in &mut state.camps {
                camp.respawn_at = Some(now());
            }
            settle(state, &config, now());
            let mut levels: Vec<u8> = state.camps.iter().map(|camp| camp.level).collect();
            levels.sort_unstable();
            levels
        };
        // Player level 1: nothing below level 1.
        assert_eq!(levels_after_respawn(&mut state), [1, 1, 1, 2, 3, 4]);
        // Player level 4.
        state.xp = 210;
        assert_eq!(levels_after_respawn(&mut state), [2, 3, 4, 5, 6, 7]);
        // The top of the table is the limit.
        state.xp = u64::MAX;
        assert_eq!(levels_after_respawn(&mut state), [10; 6]);
    }

    // --- Healing and the reserve ---------------------------------------------

    fn with_one_wounded(level: u8) -> (PlayerState, GameConfig, UnitId) {
        let (mut state, config) = setup();
        let unit = state.units.remove(0);
        state.wounded.push(Wounded {
            troop: Troop {
                id: unit.id,
                branch: unit.branch,
                level,
                special: false,
            },
            healing_until: None,
        });
        (state, config, unit.id)
    }

    #[test]
    fn healing_charges_the_cost_and_returns_the_unit_to_the_reserve_when_due() {
        let (mut state, config, id) = with_one_wounded(3);
        state.resources.gold = 60;
        state.resources.food = 50;
        let heal = Command::Heal { unit: id };
        run(&mut state, &config, heal.clone()).unwrap();

        // A level-3 soldier costs 200 gold and food to train; healing is a quarter.
        assert_eq!((state.resources.gold, state.resources.food), (10, 0));
        let due = now() + Duration::seconds(60);
        assert_eq!(state.wounded[0].healing_until, Some(due));
        assert_eq!(
            refusal(&state, &config, heal),
            Some(RuleError::AlreadyHealing)
        );

        assert!(!settle(&mut state, &config, due - Duration::seconds(1)));
        assert!(state.reserve.is_empty());
        assert!(settle(&mut state, &config, due));
        assert!(state.wounded.is_empty());
        assert_eq!((state.reserve[0].id, state.reserve[0].level), (id, 3));
    }

    #[test]
    fn heal_refusals() {
        let (state, config, id) = with_one_wounded(3);
        assert_eq!(
            refusal(&state, &config, Command::Heal { unit: id }),
            Some(RuleError::NotEnoughResources)
        );
        assert_eq!(
            refusal(&state, &config, Command::Heal { unit: 9999 }),
            Some(RuleError::UnitNotFound)
        );
        // A healthy unit on the grid is not in the wounded pool.
        let healthy = state.units[0].id;
        assert_eq!(
            refusal(&state, &config, Command::Heal { unit: healthy }),
            Some(RuleError::UnitNotFound)
        );
    }

    #[test]
    fn a_reserve_unit_is_placed_on_a_free_tile_only() {
        let (mut state, config) = setup();
        let benched = state.units.remove(0);
        state.reserve.push(Troop {
            id: benched.id,
            branch: benched.branch,
            level: 2,
            special: false,
        });
        let place = |unit, x, y| Command::PlaceFromReserve { unit, x, y };
        let (other, camp) = (state.units[0], state.camps[0]);

        for (x, y) in [(other.x, other.y), (camp.x, camp.y)] {
            assert_eq!(
                refusal(&state, &config, place(benched.id, x, y)),
                Some(RuleError::TileOccupied)
            );
        }
        assert_eq!(
            refusal(&state, &config, place(benched.id, 12, 0)),
            Some(RuleError::OutOfBounds)
        );
        assert_eq!(
            refusal(&state, &config, place(other.id, 0, 0)),
            Some(RuleError::UnitNotFound)
        );

        run(&mut state, &config, place(benched.id, 0, 0)).unwrap();
        assert!(state.reserve.is_empty());
        let placed = state.unit(benched.id).unwrap();
        assert_eq!((placed.level, placed.x, placed.y), (2, 0, 0));
    }

    /// The start army can clear a new island, healing along the way,
    /// whatever the dice say.
    #[test]
    fn the_start_army_can_clear_a_new_island() {
        for luck in 0..200 {
            clear_a_new_island(luck);
        }
    }

    fn clear_a_new_island(luck: u64) {
        let (mut state, config) = setup();
        // Merge down to two level-4 units.
        loop {
            let pair = state.units.iter().find_map(|a| {
                let twin = state
                    .units
                    .iter()
                    .find(|b| b.id != a.id && b.level == a.level && a.level < 4)?;
                Some((a.id, twin.id))
            });
            let Some((from, to)) = pair else { break };
            run(&mut state, &config, Command::Merge { from, to }).unwrap();
        }
        assert_eq!(state.units.len(), 2);

        let mut time = now();
        for level in 1..=6 {
            let attack = Command::AttackBandits {
                camp: camp(&state, level),
                units: ids(&state, 8),
            };
            let seed = luck * 100 + u64::from(level);
            let battle = apply(&mut state, &config, &attack, time, seed)
                .unwrap()
                .unwrap();
            assert!(
                battle.report.attacker_won,
                "lost to camp level {level} with luck {luck}"
            );

            // Heal whoever fell and put them back before the next fight.
            for wounded in state.wounded.clone() {
                let heal = Command::Heal {
                    unit: wounded.troop.id,
                };
                apply(&mut state, &config, &heal, time, 0).unwrap();
            }
            if let Some(done) = state.wounded.iter().filter_map(|w| w.healing_until).max() {
                time = done;
                settle(&mut state, &config, time);
            }
            for (slot, troop) in state.reserve.clone().into_iter().enumerate() {
                let place = Command::PlaceFromReserve {
                    unit: troop.id,
                    x: slot as u8,
                    y: 5,
                };
                apply(&mut state, &config, &place, time, 0).unwrap();
            }
        }
        assert!(state.camps.iter().all(|camp| camp.respawn_at.is_some()));
        assert_eq!(state.xp, 210);
        assert_eq!(state.level(&config), 4);
        assert_eq!(state.units.len(), 2);
    }

    #[test]
    fn commands_have_a_stable_json_shape() {
        let shapes = [
            (
                Command::Merge { from: 1, to: 2 },
                r#"{"type":"merge","from":1,"to":2}"#,
            ),
            (
                Command::Move {
                    unit: 3,
                    x: 4,
                    y: 5,
                },
                r#"{"type":"move","unit":3,"x":4,"y":5}"#,
            ),
            (
                Command::AttackBandits {
                    camp: 0,
                    units: vec![1, 2],
                },
                r#"{"type":"attack_bandits","camp":0,"units":[1,2]}"#,
            ),
            (Command::Heal { unit: 7 }, r#"{"type":"heal","unit":7}"#),
            (
                Command::PlaceFromReserve {
                    unit: 7,
                    x: 1,
                    y: 2,
                },
                r#"{"type":"place_from_reserve","unit":7,"x":1,"y":2}"#,
            ),
        ];
        for (command, json) in shapes {
            assert_eq!(serde_json::to_string(&command).unwrap(), json);
            assert_eq!(serde_json::from_str::<Command>(json).unwrap(), command);
        }
    }
}
