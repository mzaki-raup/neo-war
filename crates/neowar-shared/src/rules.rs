//! What a player may do to their island. Pure: the time and the random seed
//! are arguments, and nothing here reads a clock, a file or a global.
//! The server uses these to decide; clients use them only to preview.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::combat::{self, BattleReport};
use crate::config::{Branch, BuildingKind, GameConfig, LootTable, PerBranch, Stack, TechEffect};
use crate::rng::Rng;
use crate::state::{
    Building, BuildingId, Hero, MarchId, PlayerState, Research, Resources, Training, Troop, Unit,
    UnitId, Wounded,
};

/// One island action a player asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Merge `from` into `to`: `from` disappears and `to` gains a level.
    Merge { from: UnitId, to: UnitId },
    /// Merge `from` into `to`, and every other pair of units like them on
    /// the island as well. With an odd number, one is left as it was.
    MergeAll { from: UnitId, to: UnitId },
    /// Move a unit to a free tile.
    Move { unit: UnitId, x: u8, y: u8 },
    /// Send units from the grid against the bandit camp at index `camp`.
    AttackBandits { camp: usize, units: Vec<UnitId> },
    /// Send units from the grid against the next stage of the stronghold.
    AttackStronghold { units: Vec<UnitId> },
    /// Pay to heal a wounded unit. It is back on its tile when done.
    Heal { unit: UnitId },
    /// Put a unit from the reserve onto a free tile.
    PlaceFromReserve { unit: UnitId, x: u8, y: u8 },
    /// Start a new building with its corner on a tile.
    Build { kind: BuildingKind, x: u8, y: u8 },
    /// Start raising a building by one level.
    Upgrade { building: BuildingId },
    /// Start raising a training building or the Mint as many levels as the
    /// HQ allows and the player can pay for.
    UpgradeMax { building: BuildingId },
    /// Move a building to free tiles.
    MoveBuilding { building: BuildingId, x: u8, y: u8 },
    /// Start training one unit. When done it takes a free tile by its
    /// training building, or joins the reserve when the island is full.
    /// `building` is the training building it is ordered in; without one it
    /// goes to the building of its branch with the fewest orders.
    Train {
        branch: Branch,
        level: u8,
        #[serde(default)]
        building: Option<BuildingId>,
    },
    /// Start researching the next level of a tech node.
    Research { node: String },
    /// Turn an army unit on the grid into a special-force unit.
    ConvertSpecial { unit: UnitId },
    /// Hire a hero from the config's templates.
    HireHero { template: String },
    /// Choose the hero who leads attacks, or none.
    AssignHero { hero: Option<String> },
    /// The player has opened the reports of the raids on their island.
    ReadReports,
}

/// Why a command was refused. Nothing changes when one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleError {
    UnitNotFound,
    UnitAway,
    HeroAway,
    NoMarchSlot,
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
    BuildingNotFound,
    HqRequired,
    BuildingLimit,
    BuilderBusy,
    MaxLevel,
    NotUpgradableAtOnce,
    HqLevelTooLow,
    PlayerLevelTooLow,
    TrainingBuildingRequired,
    TrainingFull,
    LevelNotTrainable,
    ResearchRequired,
    TechNotFound,
    ResearchBusy,
    TechCenterTooLow,
    SpecialCenterRequired,
    CannotConvert,
    UnitLevelTooHigh,
    HeroNotFound,
    HeroOwned,
    HeroLimit,
}

impl RuleError {
    /// Stable code, safe for clients to match on.
    pub fn code(self) -> &'static str {
        match self {
            RuleError::UnitNotFound => "unit_not_found",
            RuleError::UnitAway => "unit_away",
            RuleError::HeroAway => "hero_away",
            RuleError::NoMarchSlot => "no_march_slot",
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
            RuleError::BuildingNotFound => "building_not_found",
            RuleError::HqRequired => "hq_required",
            RuleError::BuildingLimit => "building_limit",
            RuleError::BuilderBusy => "builder_busy",
            RuleError::MaxLevel => "max_level",
            RuleError::NotUpgradableAtOnce => "not_upgradable_at_once",
            RuleError::HqLevelTooLow => "hq_level_too_low",
            RuleError::PlayerLevelTooLow => "player_level_too_low",
            RuleError::TrainingBuildingRequired => "training_building_required",
            RuleError::TrainingFull => "training_full",
            RuleError::LevelNotTrainable => "level_not_trainable",
            RuleError::ResearchRequired => "research_required",
            RuleError::TechNotFound => "tech_not_found",
            RuleError::ResearchBusy => "research_busy",
            RuleError::TechCenterTooLow => "tech_center_too_low",
            RuleError::SpecialCenterRequired => "special_center_required",
            RuleError::CannotConvert => "cannot_convert",
            RuleError::UnitLevelTooHigh => "unit_level_too_high",
            RuleError::HeroNotFound => "hero_not_found",
            RuleError::HeroOwned => "hero_owned",
            RuleError::HeroLimit => "hero_limit",
        }
    }
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RuleError::UnitNotFound => "That unit is not there any more.",
            RuleError::UnitAway => "That unit is away on a march.",
            RuleError::HeroAway => "That hero is away on a march.",
            RuleError::NoMarchSlot => {
                "All your marches are out. Build or upgrade the HQ to send more."
            }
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
            RuleError::BuildingNotFound => "That building is not there any more.",
            RuleError::HqRequired => "Build the HQ first.",
            RuleError::BuildingLimit => "You cannot have more buildings of that kind yet.",
            RuleError::BuilderBusy => "Another building is still under construction.",
            RuleError::MaxLevel => "That building is at its highest level.",
            RuleError::NotUpgradableAtOnce => {
                "Only training buildings and the Mint go up several levels at once."
            }
            RuleError::HqLevelTooLow => "Upgrade the HQ first.",
            RuleError::PlayerLevelTooLow => "Your player level is too low for that.",
            RuleError::TrainingBuildingRequired => "There is no building to train that unit in.",
            RuleError::TrainingFull => "The training queue is full.",
            RuleError::LevelNotTrainable => "Units of that level cannot be trained yet.",
            RuleError::ResearchRequired => "That needs research first.",
            RuleError::TechNotFound => "There is no such research.",
            RuleError::ResearchBusy => "Other research is still under way.",
            RuleError::TechCenterTooLow => "Build or upgrade the Tech Center first.",
            RuleError::SpecialCenterRequired => "That needs a Special Force Center.",
            RuleError::CannotConvert => "Only ordinary army units can become special forces.",
            RuleError::UnitLevelTooHigh => {
                "Upgrade the Special Force Center to convert units of that level."
            }
            RuleError::HeroNotFound => "There is no such hero.",
            RuleError::HeroOwned => "That hero already works for you.",
            RuleError::HeroLimit => "Build or upgrade the Command Center to hire another hero.",
        })
    }
}

impl std::error::Error for RuleError {}

/// The two players of a raid, and what the fight cost the defender.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Raid {
    pub attacker: String,
    pub defender: String,
    pub defender_wounded: u32,
    pub defender_dead: u32,
}

/// What a fight against a bandit camp, a pirate camp on the world map, or
/// another player's island came to. Everything is from the attacker's side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Battle {
    /// Set when the fight was a raid on a player; `camp_level` is then 0
    /// and `loot` is what was taken from the defender.
    #[serde(default)]
    pub raid: Option<Raid>,
    /// Whether the camp was a pirate camp on the world map.
    #[serde(default)]
    pub pirates: bool,
    /// The stage fought for, when the fight was against the stronghold;
    /// `camp_level` is then 0.
    #[serde(default)]
    pub stronghold: Option<u32>,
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

/// Completes every timer that is due at `now`: defeated camps come back,
/// healed units stand on their tiles again, trained units take a tile,
/// a building gains its level, and the Mint pays. Returns whether anything
/// changed.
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
        let troop = wounded.troop;
        match wounded.tile {
            Some((x, y)) => state.units.push(Unit {
                id: troop.id,
                branch: troop.branch,
                level: troop.level,
                special: troop.special,
                x,
                y,
                march: None,
            }),
            None => state.reserve.push(troop),
        }
        changed = true;
    }
    state.wounded.retain(|wounded| !healed(wounded));

    let mut trained: Vec<_> = state
        .training
        .iter()
        .filter(|job| job.done_at <= now)
        .collect();
    trained.sort_by_key(|job| job.done_at);
    let trained: Vec<_> = trained
        .into_iter()
        .map(|job| (job.troop, job.tile, state.training_home(job)))
        .collect();
    state.training.retain(|job| job.done_at > now);
    for (troop, tile, home) in trained {
        // It stands where it was kept a tile; an order that found the
        // island full looks for one now.
        match tile.or_else(|| landing_tile(state, home)) {
            Some((x, y)) => state.units.push(Unit {
                id: troop.id,
                branch: troop.branch,
                level: troop.level,
                special: troop.special,
                x,
                y,
                march: None,
            }),
            None => state.reserve.push(troop),
        }
        changed = true;
    }

    if state.research.as_ref().is_some_and(|r| r.done_at <= now) {
        let research = state.research.take().expect("checked just above");
        *state.tech.entry(research.node).or_insert(0) += 1;
        changed = true;
    }

    changed |= finish_buildings(state, config, now);
    changed
}

/// Raises every building whose work is over at `now`, and pays the Mint.
/// Building takes no time, so this follows a build or an upgrade at once;
/// `settle` calls it too, for the Mint and for work an island stored before
/// had under way.
fn finish_buildings(state: &mut PlayerState, config: &GameConfig, now: DateTime<Utc>) -> bool {
    let mut changed = false;
    // A Mint that finishes now pays up to that moment at its old level.
    let due = |building: &&Building| building.busy_until.is_some_and(|at| at <= now);
    let mint = |building: &&Building| building.kind == BuildingKind::Mint;
    let mint_done = state.buildings.iter().filter(mint).find(due);
    let mint_done = mint_done.and_then(|building| building.busy_until);
    if let Some(at) = mint_done {
        changed |= mint_pays(state, config, at);
    }

    let mut hq_finished = false;
    for building in &mut state.buildings {
        if building.busy_until.is_some_and(|at| at <= now) {
            building.level = building.level.saturating_add(building.rising.max(1));
            building.rising = 0;
            building.busy_until = None;
            hq_finished |= building.kind == BuildingKind::Hq;
            changed = true;
        }
    }
    if hq_finished {
        grow_grid(state, config);
    }
    if state.minted_at.is_none() {
        state.minted_at = mint_done;
    }
    changed |= mint_pays(state, config, now);
    changed
}

/// Pays the whole coins the Mint has made up to `until`; the time that
/// made a part of a coin stays unpaid until the coin is whole. `settle`
/// does this; a client calls it to show the gold the server will find.
pub fn mint_pays(state: &mut PlayerState, config: &GameConfig, until: DateTime<Utc>) -> bool {
    let Some(from) = state.minted_at else {
        return false;
    };
    if state.built_levels(BuildingKind::Mint) == 0 {
        return false;
    }
    let rate = state.mint_rate(config);
    if rate <= 0.0 {
        // A Mint that makes nothing owes nothing for this time.
        state.minted_at = Some(until.max(from));
        return false;
    }
    let gold = state.minted(config, until);
    if gold == 0 {
        return false;
    }
    state.resources.gold = state.resources.gold.saturating_add(gold);
    let paid_for = (gold as f64 / rate * 1000.0).ceil() as i64;
    state.minted_at = Some((from + Duration::milliseconds(paid_for)).min(until));
    true
}

/// Where a newly trained unit stands: the free tile nearest the building
/// it was trained in. `None` when the island has no free tile.
fn landing_tile(state: &PlayerState, home: Option<BuildingId>) -> Option<(u8, u8)> {
    let home = home.and_then(|id| state.building(id));
    let (home_x, home_y) = home.map_or((0, 0), |building| (building.x, building.y));
    let tiles = (0..state.grid_size).flat_map(|y| (0..state.grid_size).map(move |x| (x, y)));
    tiles
        .filter(|&(x, y)| state.tile_free(x, y))
        .min_by_key(|&(x, y)| (x.abs_diff(home_x).max(y.abs_diff(home_y)), y, x))
}

/// Makes the grid as large as the HQ level allows. Everything moves with
/// it so the island stays centred on what was already there.
fn grow_grid(state: &mut PlayerState, config: &GameConfig) {
    let Some(hq) = config.buildings.hq_level(state.hq_level()) else {
        return;
    };
    if hq.grid_size <= state.grid_size {
        return;
    }
    let shift = (hq.grid_size - state.grid_size) / 2;
    state.grid_size = hq.grid_size;
    for unit in &mut state.units {
        (unit.x, unit.y) = (unit.x + shift, unit.y + shift);
    }
    for camp in &mut state.camps {
        (camp.x, camp.y) = (camp.x + shift, camp.y + shift);
    }
    for wounded in &mut state.wounded {
        wounded.tile = wounded.tile.map(|(x, y)| (x + shift, y + shift));
    }
    for job in &mut state.training {
        job.tile = job.tile.map(|(x, y)| (x + shift, y + shift));
    }
    for building in &mut state.buildings {
        (building.x, building.y) = (building.x + shift, building.y + shift);
    }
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
        Command::MergeAll { from, to } => merge_all(state, config, from, to)?,
        Command::Move { unit, x, y } => move_unit(state, unit, x, y)?,
        Command::AttackBandits { camp, ref units } => {
            return attack_bandits(state, config, camp, units, now, seed).map(Some);
        }
        Command::AttackStronghold { ref units } => {
            return attack_stronghold(state, config, units, seed).map(Some);
        }
        Command::Heal { unit } => heal(state, config, unit, now)?,
        Command::PlaceFromReserve { unit, x, y } => place_from_reserve(state, unit, x, y)?,
        Command::Build { kind, x, y } => build(state, config, kind, x, y, now)?,
        Command::Upgrade { building } => upgrade(state, config, building, now)?,
        Command::UpgradeMax { building } => upgrade_max(state, config, building, now)?,
        Command::MoveBuilding { building, x, y } => move_building(state, building, x, y)?,
        Command::Train {
            branch,
            level,
            building,
        } => train(state, config, branch, level, building, now)?,
        Command::Research { ref node } => research(state, config, node, now)?,
        Command::ConvertSpecial { unit } => convert_special(state, config, unit)?,
        Command::HireHero { ref template } => hire_hero(state, config, template)?,
        Command::AssignHero { ref hero } => assign_hero(state, hero.as_deref())?,
        Command::ReadReports => state.unread_raids = 0,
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
    // The server settles first, so the Mint's gold up to now counts.
    let mut trial = state.clone();
    mint_pays(&mut trial, config, now);
    apply(&mut trial, config, command, now, 0).map(drop)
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
    let source = idle(state, from)?;
    let target = idle(state, to)?;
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

/// Merges `from` into `to`, then pairs up the other units of their kind
/// that are on the island and not away, in the order they were made: the
/// older of each pair disappears and the newer gains a level where it
/// stands. The results are not merged again.
fn merge_all(
    state: &mut PlayerState,
    config: &GameConfig,
    from: UnitId,
    to: UnitId,
) -> Result<(), RuleError> {
    let kind = |unit: &Unit| (unit.branch, unit.level, unit.special, unit.march.is_none());
    let wanted = state.unit(from).map(kind);
    merge(state, config, from, to)?;
    let mut alike: Vec<UnitId> = state
        .units
        .iter()
        .filter(|unit| unit.id != to && Some(kind(unit)) == wanted)
        .map(|unit| unit.id)
        .collect();
    alike.sort_unstable();
    for &[older, newer] in alike.as_chunks::<2>().0 {
        merge(state, config, older, newer)?;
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

/// A unit on the grid that is not away on a march.
fn idle(state: &PlayerState, id: UnitId) -> Result<Unit, RuleError> {
    let unit = *state.unit(id).ok_or(RuleError::UnitNotFound)?;
    match unit.march {
        Some(_) => Err(RuleError::UnitAway),
        None => Ok(unit),
    }
}

fn move_unit(state: &mut PlayerState, id: UnitId, x: u8, y: u8) -> Result<(), RuleError> {
    idle(state, id)?;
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
        march: None,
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
    let pool = state.built_levels(BuildingKind::heals(branch));
    let seconds = config
        .healing
        .seconds(&config.training, branch, level, pool);
    state.wounded[index].healing_until = Some(now + Duration::seconds(seconds));
    Ok(())
}

fn check_area(
    state: &PlayerState,
    x: u8,
    y: u8,
    size: u8,
    moving: Option<BuildingId>,
) -> Result<(), RuleError> {
    let end = |start: u8| u16::from(start) + u16::from(size);
    if end(x) > u16::from(state.grid_size) || end(y) > u16::from(state.grid_size) {
        Err(RuleError::OutOfBounds)
    } else if !state.area_free(x, y, size, moving) {
        Err(RuleError::TileOccupied)
    } else {
        Ok(())
    }
}

/// Checks everything about raising a building of `kind` to `level` except
/// its place, and takes the price. The work itself takes no time.
fn start_construction(
    state: &mut PlayerState,
    config: &GameConfig,
    kind: BuildingKind,
    level: u8,
) -> Result<(), RuleError> {
    let buildings = &config.buildings;
    if kind == BuildingKind::Hq {
        let hq = buildings.hq_level(level).ok_or(RuleError::MaxLevel)?;
        if state.level(config) < hq.min_player_level {
            return Err(RuleError::PlayerLevelTooLow);
        }
    } else if state.hq_level() == 0 {
        return Err(RuleError::HqRequired);
    } else if level > state.hq_level() {
        return Err(RuleError::HqLevelTooLow);
    }
    if state.construction().is_some() {
        return Err(RuleError::BuilderBusy);
    }
    let cost = buildings.cost(kind, level);
    let tools = buildings.build_tools(kind, level);
    if !state.resources.can_pay(&cost) || state.resources.build_tools < tools {
        return Err(RuleError::NotEnoughResources);
    }
    state.resources.pay(&cost);
    state.resources.build_tools -= tools;
    Ok(())
}

fn build(
    state: &mut PlayerState,
    config: &GameConfig,
    kind: BuildingKind,
    x: u8,
    y: u8,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    // Training buildings come in numbers set by the HQ; the rest are single.
    let allowed = match kind.trains() {
        None => 1,
        Some(_) => {
            let hq = config.buildings.hq_level(state.hq_level());
            hq.map_or(0, |hq| usize::from(hq.capacity_buildings))
        }
    };
    let owned = state.buildings.iter().filter(|b| b.kind == kind).count();
    if kind != BuildingKind::Hq && state.hq_level() == 0 {
        return Err(RuleError::HqRequired);
    }
    if !state.unlocked(config, kind) {
        return Err(RuleError::ResearchRequired);
    }
    if owned >= allowed {
        return Err(RuleError::BuildingLimit);
    }
    let size = config.buildings.spec(kind).size;
    check_area(state, x, y, size, None)?;
    start_construction(state, config, kind, 1)?;
    state.buildings.push(Building {
        id: state.next_building_id,
        kind,
        level: 0,
        size,
        x,
        y,
        busy_until: Some(now),
        rising: 0,
    });
    state.next_building_id += 1;
    finish_buildings(state, config, now);
    Ok(())
}

fn upgrade(
    state: &mut PlayerState,
    config: &GameConfig,
    id: BuildingId,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    let building = *state.building(id).ok_or(RuleError::BuildingNotFound)?;
    let level = building.level.checked_add(1).ok_or(RuleError::MaxLevel)?;
    start_construction(state, config, building.kind, level)?;
    for building in &mut state.buildings {
        if building.id == id {
            building.busy_until = Some(now);
        }
    }
    finish_buildings(state, config, now);
    Ok(())
}

fn upgrade_max(
    state: &mut PlayerState,
    config: &GameConfig,
    id: BuildingId,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    let building = *state.building(id).ok_or(RuleError::BuildingNotFound)?;
    let kind = building.kind;
    if !kind.upgrades_at_once() {
        return Err(RuleError::NotUpgradableAtOnce);
    }
    // The first level is an ordinary upgrade, with its refusals. Each
    // further level is added while the HQ allows it and it can be paid.
    let mut level = building.level.checked_add(1).ok_or(RuleError::MaxLevel)?;
    start_construction(state, config, kind, level)?;
    while level < state.hq_level() {
        let cost = config.buildings.cost(kind, level + 1);
        let tools = config.buildings.build_tools(kind, level + 1);
        if !state.resources.can_pay(&cost) || state.resources.build_tools < tools {
            break;
        }
        state.resources.pay(&cost);
        state.resources.build_tools -= tools;
        level += 1;
    }
    for building in &mut state.buildings {
        if building.id == id {
            building.busy_until = Some(now);
            building.rising = level - building.level;
        }
    }
    finish_buildings(state, config, now);
    Ok(())
}

fn move_building(state: &mut PlayerState, id: BuildingId, x: u8, y: u8) -> Result<(), RuleError> {
    let building = *state.building(id).ok_or(RuleError::BuildingNotFound)?;
    check_area(state, x, y, building.size, Some(id))?;
    for building in &mut state.buildings {
        if building.id == id {
            (building.x, building.y) = (x, y);
        }
    }
    Ok(())
}

fn train(
    state: &mut PlayerState,
    config: &GameConfig,
    branch: Branch,
    level: u8,
    building: Option<BuildingId>,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    let kind = BuildingKind::capacity_of(branch);
    let trains = |building: &&Building| building.kind == kind && building.level > 0;
    let home = match building {
        Some(id) => {
            let named = state.building(id).ok_or(RuleError::BuildingNotFound)?;
            Some(named).filter(trains)
        }
        // The one with the fewest orders; the first built among equals.
        None => {
            let homes = state.buildings.iter().filter(trains);
            homes.min_by_key(|home| state.training_orders(home.id).count())
        }
    };
    let home = *home.ok_or(RuleError::TrainingBuildingRequired)?;
    if level == 0 || level > state.trainable_level(config, branch) {
        return Err(RuleError::LevelNotTrainable);
    }
    // Each training building has its own places and its own queue.
    let slots = usize::from(home.level);
    let orders = state.training_orders(home.id).count();
    if orders >= slots.max(usize::from(config.training.queue)) {
        return Err(RuleError::TrainingFull);
    }
    let cost = config.training.cost(branch, level);
    if !state.resources.can_pay(&cost) {
        return Err(RuleError::NotEnoughResources);
    }
    state.resources.pay(&cost);
    // With every place taken it waits for the first one to come free: each
    // place is held by one of the `slots` orders that finish last.
    let mut ends: Vec<_> = state
        .training_orders(home.id)
        .map(|job| job.done_at)
        .collect();
    ends.sort_unstable_by(|a, b| b.cmp(a));
    let starts_at = ends.get(slots - 1).copied().unwrap_or(now).max(now);
    let speed = 1.0 + state.training_bonus(config, branch);
    let seconds = (config.training.seconds(branch, level) / speed).ceil() as i64;
    state.training.push(Training {
        troop: Troop {
            id: state.next_unit_id,
            branch,
            level,
            special: false,
        },
        starts_at,
        done_at: starts_at + Duration::seconds(seconds),
        building: Some(home.id),
        tile: landing_tile(state, Some(home.id)),
    });
    state.next_unit_id += 1;
    Ok(())
}

fn research(
    state: &mut PlayerState,
    config: &GameConfig,
    id: &str,
    now: DateTime<Utc>,
) -> Result<(), RuleError> {
    let node = config.tech.node(id).ok_or(RuleError::TechNotFound)?;
    if state.hq_level() == 0 {
        return Err(RuleError::HqRequired);
    }
    if state.hq_level() < node.hq_level {
        return Err(RuleError::HqLevelTooLow);
    }
    if !node.requires.iter().all(|id| state.tech_level(id) > 0) {
        return Err(RuleError::ResearchRequired);
    }
    let level = state.tech_level(id) + 1;
    if level > node.max_level() {
        return Err(RuleError::MaxLevel);
    }
    let upgrade = matches!(node.effect, TechEffect::Upgrade { .. });
    if upgrade && level > state.built_levels(BuildingKind::TechCenter) {
        return Err(RuleError::TechCenterTooLow);
    }
    if state.research.is_some() {
        return Err(RuleError::ResearchBusy);
    }
    let cost = config.tech.cost(node, level);
    let crates = config.tech.tech_crates(node, level);
    let gems = config.tech.gems(node, level);
    let pearls = config.tech.pearls(node, level);
    let resources = &mut state.resources;
    if !resources.can_pay(&cost)
        || resources.tech_crates < crates
        || resources.gems < gems
        || resources.pearls < pearls
    {
        return Err(RuleError::NotEnoughResources);
    }
    resources.pay(&cost);
    resources.tech_crates -= crates;
    resources.gems -= gems;
    resources.pearls -= pearls;
    state.research = Some(Research {
        node: id.to_owned(),
        done_at: now + Duration::seconds(config.tech.seconds(node, level)),
    });
    Ok(())
}

fn convert_special(
    state: &mut PlayerState,
    config: &GameConfig,
    id: UnitId,
) -> Result<(), RuleError> {
    let unit = idle(state, id)?;
    let center = state.built_levels(BuildingKind::SpecialForceCenter);
    if center == 0 {
        return Err(RuleError::SpecialCenterRequired);
    }
    if unit.branch != Branch::Army || unit.special {
        return Err(RuleError::CannotConvert);
    }
    let special = &config.special;
    if unit.level > center.saturating_mul(special.levels_per_center_level) {
        return Err(RuleError::UnitLevelTooHigh);
    }
    let cost = special.cost(unit.level);
    let gems = special.gems * u64::from(unit.level);
    let pearls = special.pearls * u64::from(unit.level);
    let resources = &mut state.resources;
    if !resources.can_pay(&cost) || resources.gems < gems || resources.pearls < pearls {
        return Err(RuleError::NotEnoughResources);
    }
    resources.pay(&cost);
    resources.gems -= gems;
    resources.pearls -= pearls;
    for unit in &mut state.units {
        if unit.id == id {
            unit.special = true;
        }
    }
    Ok(())
}

fn hire_hero(state: &mut PlayerState, config: &GameConfig, id: &str) -> Result<(), RuleError> {
    let template = config.heroes.template(id).ok_or(RuleError::HeroNotFound)?;
    if state.hero(id).is_some() {
        return Err(RuleError::HeroOwned);
    }
    if state.heroes.len() >= usize::from(state.built_levels(BuildingKind::CommandCenter)) {
        return Err(RuleError::HeroLimit);
    }
    let resources = &mut state.resources;
    if resources.gold < template.gold || resources.gems < template.gems {
        return Err(RuleError::NotEnoughResources);
    }
    resources.gold -= template.gold;
    resources.gems -= template.gems;
    state.heroes.push(Hero {
        template: id.to_owned(),
        xp: 0,
        march: None,
    });
    // The first hero leads until the player says otherwise.
    if state.leader.is_none() {
        state.leader = Some(id.to_owned());
    }
    Ok(())
}

fn assign_hero(state: &mut PlayerState, hero: Option<&str>) -> Result<(), RuleError> {
    if hero.is_some_and(|id| state.hero(id).is_none()) {
        return Err(RuleError::HeroNotFound);
    }
    state.leader = hero.map(str::to_owned);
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
    loot.build_tools += rng.range(table.build_tools.min, table.build_tools.max);
    loot.tech_crates += rng.range(table.tech_crates.min, table.tech_crates.max);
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
    let none = combat::Bonuses::default();
    let (report, wounded, dead) =
        fight_bandits(state, config, picked, (&bandits.force, &none), seed)?;

    let (mut loot, mut xp) = (Resources::default(), 0);
    if report.attacker_won {
        // A separate stream, so loot does not depend on how long the fight ran.
        loot = roll_loot(&bandits.loot, &mut Rng::new(seed ^ 0x6c6f_6f74));
        xp = bandits.xp;
        state.resources.add(&loot);
        state.xp = state.xp.saturating_add(xp);
        // The leading hero learns from the fight too.
        let leader = state.leader.clone();
        for hero in &mut state.heroes {
            if Some(&hero.template) == leader.as_ref() {
                hero.xp = hero.xp.saturating_add(xp);
            }
        }
        let respawn = Duration::seconds(i64::from(config.bandits.respawn_seconds));
        state.camps[camp_index].respawn_at = Some(now + respawn);
    }
    Ok(Battle {
        raid: None,
        pirates: false,
        stronghold: None,
        camp_level: camp.level,
        report,
        loot,
        xp,
        wounded,
        dead,
    })
}

/// A fight for the next stage of the stronghold. A stage pays once, in
/// gems and pearls; there is no XP, so it does not hurry the climb.
fn attack_stronghold(
    state: &mut PlayerState,
    config: &GameConfig,
    picked: &[UnitId],
    seed: u64,
) -> Result<Battle, RuleError> {
    let stronghold = &config.bandits.stronghold;
    if state.level(config) < stronghold.player_level {
        return Err(RuleError::PlayerLevelTooLow);
    }
    let bonus = PerBranch::from_fn(|_| stronghold.bonus(state.stronghold));
    let bonuses = combat::Bonuses {
        attack: bonus,
        hp: bonus,
    };
    let enemy = (stronghold.force.as_slice(), &bonuses);
    let (report, wounded, dead) = fight_bandits(state, config, picked, enemy, seed)?;

    let stage = state.stronghold.saturating_add(1);
    let mut loot = Resources::default();
    if report.attacker_won {
        loot.gems = stronghold.gems;
        loot.pearls = stronghold.pearls;
        state.resources.add(&loot);
        state.stronghold = stage;
    }
    Ok(Battle {
        raid: None,
        pirates: false,
        stronghold: Some(stage),
        camp_level: 0,
        report,
        loot,
        xp: 0,
        wounded,
        dead,
    })
}

/// The picked units against bandits on the island. Returns the report and
/// how many of the player's units were wounded and how many died.
fn fight_bandits(
    state: &mut PlayerState,
    config: &GameConfig,
    picked: &[UnitId],
    (bandits, bandit_bonuses): (&[Stack], &combat::Bonuses),
    seed: u64,
) -> Result<(combat::BattleReport, u32, u32), RuleError> {
    if picked.is_empty() {
        return Err(RuleError::NoUnitsPicked);
    }
    if picked.len() > state.force_size(config) {
        return Err(RuleError::ForceTooLarge);
    }
    let force = group(state, picked, None)?;
    let stacks: Vec<Stack> = force.iter().map(|(stack, _)| *stack).collect();
    let bonuses = (&state.attack_bonuses(config), bandit_bonuses);
    let report = combat::resolve_with(&stacks, bandits, bonuses, config, seed);
    let share = config.combat.bandit_wounded_share;
    let (wounded, dead) = take_losses(state, config, &force, &report.attacker_losses, share);
    Ok((report, wounded, dead))
}

/// The picked units grouped into stacks, with the units in each. Every unit
/// must be on march `away`, or on no march when that is `None`.
fn group(
    state: &PlayerState,
    picked: &[UnitId],
    away: Option<MarchId>,
) -> Result<Vec<(Stack, Vec<UnitId>)>, RuleError> {
    let mut force: Vec<(Stack, Vec<UnitId>)> = Vec::new();
    for (position, id) in picked.iter().enumerate() {
        if picked[..position].contains(id) {
            return Err(RuleError::SameUnit);
        }
        let unit = state.unit(*id).ok_or(RuleError::UnitNotFound)?;
        if unit.march != away {
            return Err(RuleError::UnitAway);
        }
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
    Ok(force)
}

/// Removes the units a force lost: the first units of each stack are the
/// ones lost. `wounded_share` of them are wounded while there is room, and
/// keep their tiles; the rest die. Returns how many were wounded and how
/// many died.
fn take_losses(
    state: &mut PlayerState,
    config: &GameConfig,
    force: &[(Stack, Vec<UnitId>)],
    losses: &[u32],
    wounded_share: f64,
) -> (u32, u32) {
    let (mut wounded, mut dead) = (0, 0);
    for ((_, members), lost) in force.iter().zip(losses) {
        let lost = &members[..*lost as usize];
        let can_be_wounded = (lost.len() as f64 * wounded_share).round() as usize;
        for (position, id) in lost.iter().enumerate() {
            let unit = *state
                .unit(*id)
                .expect("the force is made of units on the grid");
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
                    tile: Some((unit.x, unit.y)),
                });
                wounded += 1;
            } else {
                dead += 1;
            }
        }
    }
    (wounded, dead)
}

/// Sends the picked units away on march `id`, led by `hero` if one is
/// named. They stay on the island but can do nothing else until
/// [`finish_march`].
pub fn start_march(
    state: &mut PlayerState,
    config: &GameConfig,
    id: MarchId,
    picked: &[UnitId],
    hero: Option<&str>,
) -> Result<(), RuleError> {
    if state.marches.len() >= config.world.march_slots(state.hq_level()) {
        return Err(RuleError::NoMarchSlot);
    }
    if picked.is_empty() {
        return Err(RuleError::NoUnitsPicked);
    }
    if picked.len() > state.force_size(config) {
        return Err(RuleError::ForceTooLarge);
    }
    group(state, picked, None)?;
    if let Some(hero) = hero {
        let owned = state.hero(hero).ok_or(RuleError::HeroNotFound)?;
        if owned.march.is_some() {
            return Err(RuleError::HeroAway);
        }
    }
    for unit in &mut state.units {
        if picked.contains(&unit.id) {
            unit.march = Some(id);
        }
    }
    for owned in &mut state.heroes {
        if Some(owned.template.as_str()) == hero {
            owned.march = Some(id);
        }
    }
    state.marches.push(id);
    Ok(())
}

/// Cells an hour march `id` covers: the speed of its slowest branch, each
/// branch raised by its research and by the hero leading the march.
/// Nothing when none of its units is left.
pub fn march_speed(state: &PlayerState, config: &GameConfig, id: MarchId) -> Option<f64> {
    let stat = crate::config::Stat::MarchSpeed;
    let hero = state.march_hero(id);
    let speed = |branch: Branch| {
        let led = hero.map_or(0.0, |hero| state.hero_bonus(config, hero, branch, stat));
        let bonus = state.tech_bonus(config, branch, stat) + led;
        config.world.march_speed.get(branch) * (1.0 + bonus)
    };
    let speeds = state.march_units(id).map(|unit| speed(unit.branch));
    speeds.reduce(f64::min)
}

/// How much march `id` can carry home from a resource node.
pub fn march_carry(state: &PlayerState, config: &GameConfig, id: MarchId) -> u64 {
    let levels: u64 = state
        .march_units(id)
        .map(|unit| u64::from(unit.level))
        .sum();
    levels.saturating_mul(config.world.carry_per_level)
}

/// March `id` fights a pirate camp of `level`. The player gains the XP at
/// once; the loot is in the result and reaches the player only when the
/// march is home ([`finish_march`]). Nothing when the march has no units or
/// the level is not in the config.
pub fn fight_pirates(
    state: &mut PlayerState,
    config: &GameConfig,
    id: MarchId,
    level: u8,
    seed: u64,
) -> Option<Battle> {
    let pirates = config.world.pirate_level(level)?;
    let members: Vec<UnitId> = state.march_units(id).map(|unit| unit.id).collect();
    let force = group(state, &members, Some(id)).ok()?;
    if force.is_empty() {
        return None;
    }
    let stacks: Vec<Stack> = force.iter().map(|(stack, _)| *stack).collect();
    let bonuses = (
        &state.march_bonuses(config, id),
        &combat::Bonuses::default(),
    );
    let report = combat::resolve_with(&stacks, &pirates.force, bonuses, config, seed);
    let share = config.world.pirate_wounded_share;
    let (wounded, dead) = take_losses(state, config, &force, &report.attacker_losses, share);

    let (mut loot, mut xp) = (Resources::default(), 0);
    if report.attacker_won {
        loot = roll_loot(&pirates.loot, &mut Rng::new(seed ^ 0x6c6f_6f74));
        xp = pirates.xp;
        state.xp = state.xp.saturating_add(xp);
        // The hero leading the march learns from the fight too.
        for hero in &mut state.heroes {
            if hero.march == Some(id) {
                hero.xp = hero.xp.saturating_add(xp);
            }
        }
    }
    Some(Battle {
        raid: None,
        pirates: true,
        stronghold: None,
        camp_level: level,
        report,
        loot,
        xp,
        wounded,
        dead,
    })
}

/// Sends `picked` units out as march `id` to raid a player. As
/// [`start_march`], and whoever raids gives up their own shield.
pub fn start_raid(
    state: &mut PlayerState,
    config: &GameConfig,
    id: MarchId,
    picked: &[UnitId],
    hero: Option<&str>,
) -> Result<(), RuleError> {
    start_march(state, config, id, picked, hero)?;
    state.shield_until = None;
    Ok(())
}

/// What a winning raid takes: `share` of the gold, food and oil in `have`,
/// scaled down together when that is more than the raiders can `carry`.
/// Gems, pearls and items are never taken.
pub fn raid_loot(have: &Resources, share: f64, carry: u64) -> Resources {
    let part = |amount: u64| (amount as f64 * share).floor() as u64;
    let (gold, food, oil) = (part(have.gold), part(have.food), part(have.oil));
    let total = gold.saturating_add(food).saturating_add(oil);
    let fit = |amount: u64| match total > carry {
        true => (amount as f64 * (carry as f64 / total as f64)).floor() as u64,
        false => amount,
    };
    Resources {
        gold: fit(gold),
        food: fit(food),
        oil: fit(oil),
        ..Resources::default()
    }
}

/// March `id` of `attacker` raids the island of `defender` at `at`. Every
/// idle unit on the island defends, with its leader if at base. A winning
/// raid takes its loot from the defender at once (it reaches the attacker
/// when the march is home, [`finish_march`]) and leaves the island under a
/// shield. `names` are the attacker's and the defender's, for the report.
/// Nothing happens, and nothing is returned, when the island is shielded or
/// the march has no units.
pub fn fight_raid(
    attacker: &mut PlayerState,
    defender: &mut PlayerState,
    config: &GameConfig,
    id: MarchId,
    names: (&str, &str),
    at: DateTime<Utc>,
    seed: u64,
) -> Option<Battle> {
    if defender.shielded(at) {
        return None;
    }
    let members: Vec<UnitId> = attacker.march_units(id).map(|unit| unit.id).collect();
    let force = group(attacker, &members, Some(id)).ok()?;
    if force.is_empty() {
        return None;
    }
    let idle = defender.units.iter().filter(|unit| unit.march.is_none());
    let idle: Vec<UnitId> = idle.map(|unit| unit.id).collect();
    let defence = group(defender, &idle, None).ok()?;

    let stacks = |force: &[(Stack, Vec<UnitId>)]| -> Vec<Stack> {
        force.iter().map(|(stack, _)| *stack).collect()
    };
    let bonuses = (
        &attacker.march_bonuses(config, id),
        &defender.attack_bonuses(config),
    );
    let report = combat::resolve_with(&stacks(&force), &stacks(&defence), bonuses, config, seed);
    let pvp = &config.pvp;
    let share = pvp.attacker_wounded_share;
    let (wounded, dead) = take_losses(attacker, config, &force, &report.attacker_losses, share);
    let share = pvp.defender_wounded_share;
    let (defender_wounded, defender_dead) =
        take_losses(defender, config, &defence, &report.defender_losses, share);

    let mut loot = Resources::default();
    if report.attacker_won {
        // Only the survivors carry anything home.
        let carry = march_carry(attacker, config, id);
        loot = raid_loot(&defender.resources, pvp.loot_share, carry);
        defender.resources.gold -= loot.gold;
        defender.resources.food -= loot.food;
        defender.resources.oil -= loot.oil;
        let shield = at + Duration::hours(i64::from(pvp.defeat_shield_hours));
        if shield > at {
            defender.shield_until = Some(shield);
        }
    }
    defender.unread_raids = defender.unread_raids.saturating_add(1);
    Some(Battle {
        raid: Some(Raid {
            attacker: names.0.to_owned(),
            defender: names.1.to_owned(),
            defender_wounded,
            defender_dead,
        }),
        pirates: false,
        stronghold: None,
        camp_level: 0,
        report,
        loot,
        xp: 0,
        wounded,
        dead,
    })
}

/// March `id` is home: its units are free again and what it carried is the
/// player's.
pub fn finish_march(state: &mut PlayerState, id: MarchId, cargo: &Resources) {
    for unit in &mut state.units {
        if unit.march == Some(id) {
            unit.march = None;
        }
    }
    for hero in &mut state.heroes {
        if hero.march == Some(id) {
            hero.march = None;
        }
    }
    state.marches.retain(|march| *march != id);
    state.resources.add(cargo);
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
    fn merging_all_pairs_up_every_unit_of_the_kind_and_leaves_the_odd_one() {
        let (mut state, config) = setup();
        // Sixteen Grunts; one is away and one is of another branch, so
        // fourteen can merge: the dragged pair and six more.
        state.units[5].march = Some(1);
        state.units[6].branch = Branch::Navy;
        let (from, to) = (state.units[3], state.units[9]);
        let all = Command::MergeAll {
            from: from.id,
            to: to.id,
        };
        assert_eq!(run(&mut state, &config, all), Ok(None));
        assert!(state.unit(from.id).is_none());
        let merged = state.unit(to.id).unwrap();
        assert_eq!((merged.level, merged.x, merged.y), (2, to.x, to.y));
        let level = |level: u8| state.units.iter().filter(move |unit| unit.level == level);
        assert_eq!((level(2).count(), level(1).count()), (7, 2));
        assert_eq!(
            state.unit(state.units[0].id).map(|unit| unit.level),
            Some(2)
        );

        // Seven of level 2: three pairs, and the odd one stays level 2.
        let twos: Vec<Unit> = level(2).copied().collect();
        let again = Command::MergeAll {
            from: twos[0].id,
            to: twos[1].id,
        };
        assert_eq!(run(&mut state, &config, again), Ok(None));
        let level = |level: u8| state.units.iter().filter(move |unit| unit.level == level);
        assert_eq!((level(3).count(), level(2).count()), (3, 1));

        // It refuses what a single merge refuses, and changes nothing.
        let before = state.clone();
        let differ = Command::MergeAll {
            from: state.units[0].id,
            to: 9_999,
        };
        assert_eq!(
            refusal(&state, &config, differ),
            Some(RuleError::UnitNotFound)
        );
        assert_eq!(state, before);
    }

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
    fn the_stronghold_is_beaten_stage_by_stage_and_pays_once_for_each() {
        let (mut state, config) = setup();
        let attack = Command::AttackStronghold {
            units: ids(&state, 8),
        };
        assert_eq!(
            refusal(&state, &config, attack.clone()),
            Some(RuleError::PlayerLevelTooLow)
        );
        state.xp = 1_000_000;
        let none = Command::AttackStronghold { units: vec![] };
        assert_eq!(
            refusal(&state, &config, none),
            Some(RuleError::NoUnitsPicked)
        );
        let many = Command::AttackStronghold {
            units: ids(&state, 9),
        };
        assert_eq!(
            refusal(&state, &config, many),
            Some(RuleError::ForceTooLarge)
        );

        // Too weak: the stage stands, nothing is paid, the units are hurt.
        let mut weak = state.clone();
        let battle = run(&mut weak, &config, attack.clone()).unwrap().unwrap();
        assert!(!battle.report.attacker_won);
        assert_eq!((battle.stronghold, weak.stronghold), (Some(1), 0));
        assert_eq!(weak.resources, state.resources);
        assert_eq!(battle.wounded + battle.dead, 8);

        // Strong enough: stage after stage, each paid once, with no XP.
        for unit in &mut state.units {
            unit.level = 20;
        }
        let xp = state.xp;
        for stage in 1..=3 {
            let battle = run(&mut state, &config, attack.clone()).unwrap().unwrap();
            assert!(battle.report.attacker_won);
            assert_eq!((battle.stronghold, battle.xp), (Some(stage), 0));
            assert_eq!(state.stronghold, stage);
            let paid = u64::from(stage) * 10;
            assert_eq!((state.resources.gems, state.resources.pearls), (paid, paid));
            // Each stage is a tenth stronger than the one before.
            let gained = 1.0 + battle.report.defender_bonus.attack.navy;
            assert!((gained - 1.1f64.powi(stage as i32 - 1)).abs() < 1e-9);
            assert_eq!(battle.report.replay(&config), battle.report);
        }
        assert_eq!(state.xp, xp);

        // No force wins for ever.
        state.stronghold = 200;
        let battle = run(&mut state, &config, attack).unwrap().unwrap();
        assert!(!battle.report.attacker_won);
        assert_eq!(state.stronghold, 200);
    }

    #[test]
    fn every_victory_gives_some_of_everything_within_the_table() {
        let config = GameConfig::default();
        for table in [
            &config.bandits.levels[0].loot,
            &config.bandits.levels[9].loot,
            &config.world.pirates[9].loot,
        ] {
            let mut most_tools = 0;
            for seed in 0..500 {
                let loot = roll_loot(table, &mut Rng::new(seed));
                assert!((table.gold.min..=table.gold.max).contains(&loot.gold));
                assert!((table.food.min..=table.food.max).contains(&loot.food));
                assert!((table.oil.min..=table.oil.max).contains(&loot.oil));
                let tools = table.build_tools;
                assert!((tools.min..=tools.max).contains(&loot.build_tools));
                let crates = table.tech_crates;
                assert!((crates.min..=crates.max).contains(&loot.tech_crates));
                assert!((table.gems.min..=table.gems.max).contains(&loot.gems));
                assert!((table.pearls.min..=table.pearls.max).contains(&loot.pearls));
                assert!(loot.build_tools >= 1 && loot.tech_crates >= 1);
                assert!(loot.gems >= 1 && loot.pearls >= 1);
                most_tools = most_tools.max(loot.build_tools);
            }
            assert_eq!(most_tools, table.build_tools.max);
        }
    }

    #[test]
    fn the_chances_of_a_loot_table_still_add_one_more_sometimes() {
        let mut table = GameConfig::default().bandits.levels[0].loot.clone();
        table.build_tools_chance = 0.3;
        table.gems.chance = 0.05;
        let (mut extra, mut gems) = (0, 0);
        for seed in 0..2000 {
            let loot = roll_loot(&table, &mut Rng::new(seed));
            extra += loot.build_tools - 1;
            gems += u64::from(loot.gems > 0);
        }
        // 30% and 5% of 2000 rolls.
        assert!((500..700).contains(&extra), "{extra}");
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
        assert_eq!(&report.replay(&config), report);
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
        assert_eq!(levels_after_respawn(&mut state), [18, 19, 20, 20, 20, 20]);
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
            tile: Some((unit.x, unit.y)),
        });
        (state, config, unit.id)
    }

    #[test]
    fn a_unit_wounded_in_a_fight_keeps_its_tile_and_can_do_nothing() {
        let (mut state, config) = setup();
        let (lost, other) = (state.units[0], state.units[1]);
        let camp = (0..state.camps.len())
            .max_by_key(|&index| state.camps[index].level)
            .unwrap();
        let attack = Command::AttackBandits {
            camp,
            units: vec![lost.id],
        };
        run(&mut state, &config, attack).unwrap();
        assert_eq!(state.wounded[0].tile, Some((lost.x, lost.y)));
        assert!(state.unit(lost.id).is_none());
        assert!(!state.tile_free(lost.x, lost.y));
        let (x, y) = (lost.x, lost.y);
        let unit = other.id;
        assert_eq!(
            refusal(&state, &config, Command::Move { unit, x, y }),
            Some(RuleError::TileOccupied)
        );
        let merge = Command::Merge {
            from: other.id,
            to: lost.id,
        };
        assert_eq!(
            refusal(&state, &config, merge),
            Some(RuleError::UnitNotFound)
        );
    }

    #[test]
    fn healing_charges_the_cost_and_returns_the_unit_to_its_tile_when_due() {
        let (mut state, config, id) = with_one_wounded(3);
        let tile = state.wounded[0].tile.unwrap();
        // One from an island stored before the wounded kept their tiles.
        let mut old = state.wounded[0];
        (old.troop.id, old.tile) = (9_000, None);
        old.healing_until = Some(now());
        state.wounded.push(old);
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

        assert!(settle(&mut state, &config, due - Duration::seconds(1)));
        assert_eq!(state.reserve[0].id, 9_000);
        assert!(state.unit(id).is_none());
        assert!(settle(&mut state, &config, due));
        assert!(state.wounded.is_empty());
        let healed = state.unit(id).unwrap();
        assert_eq!((healed.level, (healed.x, healed.y)), (3, tile));
        assert_eq!(state.reserve.len(), 1);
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
    // --- Buildings and training --------------------------------------------------

    fn rich(state: &mut PlayerState) {
        state.resources.gold = 1_000_000;
        state.resources.food = 1_000_000;
        state.resources.oil = 1_000_000;
        state.resources.build_tools = 1_000;
        state.resources.tech_crates = 1_000;
        state.resources.gems = 1_000;
        state.resources.pearls = 1_000;
        state.xp = 1_000_000;
        // Every building is unlocked; upgrade research is left to the tests.
        for node in GameConfig::default().tech.nodes {
            if matches!(node.effect, TechEffect::Unlock { .. }) {
                state.tech.insert(node.id, 1);
            }
        }
    }

    fn later(seconds: i64) -> DateTime<Utc> {
        now() + Duration::seconds(seconds)
    }

    /// Builds a building at `at`. Returns its id.
    fn built(
        state: &mut PlayerState,
        config: &GameConfig,
        kind: BuildingKind,
        (x, y): (u8, u8),
        at: DateTime<Utc>,
    ) -> BuildingId {
        apply(state, config, &Command::Build { kind, x, y }, at, 1).unwrap();
        state.buildings.last().unwrap().id
    }

    #[test]
    fn the_hq_costs_resources_and_grows_the_island_at_once() {
        let (mut state, config) = setup();
        let build = Command::Build {
            kind: BuildingKind::Hq,
            x: 0,
            y: 3,
        };
        assert_eq!(
            refusal(&state, &config, build.clone()),
            Some(RuleError::PlayerLevelTooLow)
        );
        state.xp = 30;
        assert_eq!(
            refusal(&state, &config, build.clone()),
            Some(RuleError::NotEnoughResources)
        );
        state.resources.gold = 200;
        state.resources.food = 100;
        state.resources.oil = 50;
        let unit = state.units[0];
        let camp = state.camps[0];
        run(&mut state, &config, build).unwrap();

        // Paid for and an HQ at once: building takes no time.
        let left = state.resources;
        assert_eq!((left.gold, left.food, left.oil), (50, 25, 10));
        assert_eq!(state.hq_level(), 1);
        assert_eq!((state.grid_size, state.force_size(&config)), (14, 10));
        // Everything moved one tile inwards with the larger grid.
        assert_eq!(state.unit(unit.id).unwrap().x, unit.x + 1);
        assert_eq!(
            (state.camps[0].x, state.camps[0].y),
            (camp.x + 1, camp.y + 1)
        );
        assert_eq!((state.buildings[0].x, state.buildings[0].y), (1, 4));
        assert_eq!(state.next_timer(), None);
    }

    #[test]
    fn work_an_island_was_stored_with_still_finishes_on_its_time() {
        let (mut state, config) = setup();
        rich(&mut state);
        let hq = built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        // As an earlier build left it: an upgrade under way for a minute.
        state.buildings[0].busy_until = Some(later(60));
        assert_eq!(state.next_timer(), Some(later(60)));
        assert_eq!(
            refusal(&state, &config, Command::Upgrade { building: hq }),
            Some(RuleError::BuilderBusy)
        );
        assert!(!settle(&mut state, &config, later(59)));
        assert_eq!(state.hq_level(), 1);
        assert!(settle(&mut state, &config, later(60)));
        assert_eq!((state.hq_level(), state.grid_size), (2, 16));
    }

    #[test]
    fn buildings_need_free_tiles_inside_the_island() {
        let (mut state, config) = setup();
        rich(&mut state);
        let hq = |x, y| Command::Build {
            kind: BuildingKind::Hq,
            x,
            y,
        };
        // The HQ covers two tiles each way.
        assert_eq!(
            refusal(&state, &config, hq(11, 5)),
            Some(RuleError::OutOfBounds)
        );
        assert_eq!(
            refusal(&state, &config, hq(255, 255)),
            Some(RuleError::OutOfBounds)
        );
        let unit = state.units[0];
        assert_eq!(
            refusal(&state, &config, hq(unit.x - 1, unit.y - 1)),
            Some(RuleError::TileOccupied)
        );
        let camp = state.camps[0];
        assert_eq!(
            refusal(&state, &config, hq(camp.x, camp.y)),
            Some(RuleError::TileOccupied)
        );

        let id = built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        // Units cannot move onto a building, and it can move to free tiles,
        // overlapping only itself.
        let unit = state.units[0].id;
        assert_eq!(
            refusal(&state, &config, Command::Move { unit, x: 2, y: 5 }),
            Some(RuleError::TileOccupied)
        );
        let moved = |x, y| Command::MoveBuilding { building: id, x, y };
        assert_eq!(
            refusal(&state, &config, moved(13, 0)),
            Some(RuleError::OutOfBounds)
        );
        assert_eq!(
            refusal(
                &state,
                &config,
                Command::MoveBuilding {
                    building: 99,
                    x: 0,
                    y: 0
                }
            ),
            Some(RuleError::BuildingNotFound)
        );
        run(&mut state, &config, moved(2, 4)).unwrap();
        assert_eq!((state.buildings[0].x, state.buildings[0].y), (2, 4));
    }

    #[test]
    fn the_hq_gates_every_other_building() {
        let (mut state, config) = setup();
        rich(&mut state);
        let build = |kind, x, y| Command::Build { kind, x, y };
        assert_eq!(
            refusal(&state, &config, build(BuildingKind::Camp, 0, 3)),
            Some(RuleError::HqRequired)
        );
        run(&mut state, &config, build(BuildingKind::Hq, 0, 3)).unwrap();
        assert_eq!(
            refusal(&state, &config, build(BuildingKind::Hq, 8, 0)),
            Some(RuleError::BuildingLimit)
        );

        let camp = built(&mut state, &config, BuildingKind::Camp, (0, 7), later(60));
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 10),
            later(200),
        );
        assert_eq!(
            refusal(&state, &config, build(BuildingKind::Camp, 3, 0)),
            Some(RuleError::BuildingLimit)
        );
        // HQ level 1 allows one Barracks, and no building above level 1.
        assert_eq!(
            refusal(&state, &config, build(BuildingKind::Barracks, 3, 0)),
            Some(RuleError::BuildingLimit)
        );
        assert_eq!(
            refusal(&state, &config, Command::Upgrade { building: camp }),
            Some(RuleError::HqLevelTooLow)
        );
        assert_eq!(
            refusal(&state, &config, Command::Upgrade { building: 99 }),
            Some(RuleError::BuildingNotFound)
        );
    }

    #[test]
    fn upgrades_cost_build_tools_and_need_the_player_level() {
        let (mut state, config) = setup();
        rich(&mut state);
        let hq = built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        let upgrade = Command::Upgrade { building: hq };

        state.xp = 30; // level 2; HQ level 2 needs level 4
        assert_eq!(
            refusal(&state, &config, upgrade.clone()),
            Some(RuleError::PlayerLevelTooLow)
        );
        state.xp = 160;
        state.resources.build_tools = 1;
        assert_eq!(
            refusal(&state, &config, upgrade.clone()),
            Some(RuleError::NotEnoughResources)
        );
        state.resources.build_tools = 2;
        let gold = state.resources.gold;
        apply(&mut state, &config, &upgrade, later(100), 1).unwrap();
        assert_eq!(state.resources.build_tools, 0);
        assert_eq!(state.resources.gold, gold - 300);
        // The new level is there at once.
        assert_eq!((state.hq_level(), state.grid_size), (2, 16));

        // The table ends at level 10.
        rich(&mut state);
        for building in &mut state.buildings {
            building.level = 10;
        }
        assert_eq!(refusal(&state, &config, upgrade), Some(RuleError::MaxLevel));
    }

    #[test]
    fn the_camp_raises_the_level_cap() {
        let (mut state, config) = setup();
        rich(&mut state);
        assert_eq!(state.level_cap(&config, Branch::Army), 4);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        built(&mut state, &config, BuildingKind::Camp, (1, 8), later(60));
        assert_eq!(state.level_cap(&config, Branch::Army), 5);
        assert_eq!(state.level_cap(&config, Branch::Navy), 4);

        // Two level-4 units can now merge.
        let (a, b) = (state.units[0].id, state.units[1].id);
        for unit in &mut state.units[..2] {
            unit.level = 4;
        }
        run(&mut state, &config, Command::Merge { from: a, to: b }).unwrap();
        assert_eq!(state.unit(b).unwrap().level, 5);
    }

    #[test]
    fn training_needs_a_barracks_a_free_place_and_the_price() {
        let (mut state, config) = setup();
        rich(&mut state);
        let train = |branch, level| Command::Train {
            branch,
            level,
            building: None,
        };
        assert_eq!(
            refusal(&state, &config, train(Branch::Army, 1)),
            Some(RuleError::TrainingBuildingRequired)
        );
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(60),
        );
        let start = later(1_000);
        let run_at =
            |state: &mut PlayerState, command: Command| apply(state, &config, &command, start, 1);

        // No navy buildings exist yet; levels run from 1 to the cap less 2.
        assert_eq!(
            run_at(&mut state, train(Branch::Navy, 1)),
            Err(RuleError::TrainingBuildingRequired)
        );
        for level in [0, 3] {
            assert_eq!(
                run_at(&mut state, train(Branch::Army, level)),
                Err(RuleError::LevelNotTrainable)
            );
        }
        state.resources.food = 99;
        assert_eq!(
            run_at(&mut state, train(Branch::Army, 2)),
            Err(RuleError::NotEnoughResources)
        );
        state.resources.food = 100;
        let gold = state.resources.gold;
        let next_id = state.next_unit_id;
        run_at(&mut state, train(Branch::Army, 2)).unwrap();
        assert_eq!(
            (state.resources.food, state.resources.gold),
            (0, gold - 100)
        );

        // A level-2 soldier takes 120 seconds, then stands on the island.
        state.resources.food = 1_000;
        let done = start + Duration::seconds(120);
        assert_eq!(state.next_timer(), Some(done));
        assert!(!settle(&mut state, &config, done - Duration::seconds(1)));
        assert!(settle(&mut state, &config, done));
        assert!(state.training.is_empty());
        let troop = *state.units.last().unwrap();
        assert_eq!(
            (troop.id, troop.branch, troop.level),
            (next_id, Branch::Army, 2)
        );
        apply(&mut state, &config, &train(Branch::Army, 1), done, 1).unwrap();
    }

    #[test]
    fn the_mint_pays_gold_for_each_second_and_each_level() {
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        let mint = built(&mut state, &config, BuildingKind::Mint, (0, 6), later(100));
        let ready = state.minted_at.unwrap();
        let at = |seconds| ready + Duration::seconds(seconds);
        let gold = state.resources.gold;
        // The Mint is no timer: what it has made is read from the state.
        assert_eq!(state.next_timer(), None);
        assert_eq!(state.minted(&config, at(9)), 2);

        // A coin every four seconds at level 1; a part of one is not lost.
        assert!(!settle(&mut state, &config, at(3)));
        assert!(settle(&mut state, &config, at(150)));
        assert_eq!(state.resources.gold, gold + 37);
        assert_eq!(state.minted(&config, at(150)), 0);
        assert!(settle(&mut state, &config, at(180)));
        assert_eq!(state.resources.gold, gold + 45);
        for second in 181..=200 {
            settle(&mut state, &config, at(second));
        }
        assert_eq!(state.resources.gold, gold + 50);

        // An upgrade is there at once and pays the new level from then on.
        state.buildings[0].level = 2;
        let upgrade = Command::Upgrade { building: mint };
        apply(&mut state, &config, &upgrade, at(200), 1).unwrap();
        let gold = state.resources.gold;
        assert_eq!(state.building(mint).unwrap().level, 2);
        assert!(settle(&mut state, &config, at(420)));
        assert_eq!(state.resources.gold, gold + 110);

        // A Mint switched off in the config owes nothing for that time.
        let mut off = config.clone();
        off.buildings.mint_gold_per_second = 0.0;
        assert!(!settle(&mut state, &off, at(1_000)));
        assert!(!settle(&mut state, &config, at(1_001)));
    }

    #[test]
    fn a_training_building_or_the_mint_goes_up_as_far_as_the_hq_and_the_purse_allow() {
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        let camp = built(&mut state, &config, BuildingKind::Camp, (0, 6), later(100));
        let barracks = built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (3, 6),
            later(200),
        );
        let start = later(1_000);
        let all = |building| Command::UpgradeMax { building };
        assert_eq!(
            refusal(&state, &config, all(camp)),
            Some(RuleError::NotUpgradableAtOnce)
        );
        assert_eq!(
            refusal(&state, &config, all(99)),
            Some(RuleError::BuildingNotFound)
        );
        // With the HQ at level 1 there is nowhere to go.
        assert_eq!(
            refusal(&state, &config, all(barracks)),
            Some(RuleError::HqLevelTooLow)
        );

        // HQ 4: levels 2, 3 and 4 cost 160 + 320 + 640 gold, half as much
        // food, 40 + 80 + 160 oil and 1 + 2 + 3 build tools.
        state.buildings[0].level = 4;
        let before = state.resources;
        apply(&mut state, &config, &all(barracks), start, 1).unwrap();
        let paid = |now: u64, then: u64| then - now;
        assert_eq!(paid(state.resources.gold, before.gold), 1_120);
        assert_eq!(paid(state.resources.food, before.food), 560);
        assert_eq!(paid(state.resources.oil, before.oil), 280);
        assert_eq!(paid(state.resources.build_tools, before.build_tools), 6);
        let done = start;
        let raised = *state.building(barracks).unwrap();
        assert_eq!(
            (raised.level, raised.rising, raised.busy_until),
            (4, 0, None)
        );
        assert_eq!(
            refusal(&state, &config, all(barracks)),
            Some(RuleError::HqLevelTooLow)
        );

        // Gold for two levels only: it stops there.
        state.buildings[0].level = 8;
        state.resources.gold = 1_280 + 2_560 + 100;
        apply(&mut state, &config, &all(barracks), done, 1).unwrap();
        assert_eq!(state.resources.gold, 100);
        assert_eq!(state.building(barracks).unwrap().level, 6);
        // And without the price of one level it is refused.
        let mut poor = state.clone();
        let (x, y) = (0..poor.grid_size)
            .map(|x| (x, 0))
            .find(|&(x, y)| poor.tile_free(x, y))
            .unwrap();
        let kind = BuildingKind::Mint;
        let mint = Command::Build { kind, x, y };
        poor.resources.gold = 10_000;
        apply(&mut poor, &config, &mint, done + Duration::days(1), 1).unwrap();
        poor.resources.gold = 0;
        let mint = poor.buildings.last().unwrap().id;
        assert_eq!(
            refusal(&poor, &config, all(mint)),
            Some(RuleError::NotEnoughResources)
        );
    }

    #[test]
    fn each_training_building_has_its_own_places_and_queue() {
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        // HQ 3 allows two Barracks.
        state.buildings[0].level = 3;
        let camp = built(&mut state, &config, BuildingKind::Camp, (0, 6), later(100));
        let near = built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (3, 6),
            later(200),
        );
        let far = built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (13, 13),
            later(300),
        );
        let start = later(1_000);
        let order = |building| Command::Train {
            branch: Branch::Army,
            level: 1,
            building,
        };
        assert_eq!(
            refusal(&state, &config, order(Some(99))),
            Some(RuleError::BuildingNotFound)
        );
        assert_eq!(
            refusal(&state, &config, order(Some(camp))),
            Some(RuleError::TrainingBuildingRequired)
        );

        // Five in the first, one after another; the sixth is refused there
        // and taken by the second, which starts at once.
        for _ in 0..5 {
            apply(&mut state, &config, &order(Some(near)), start, 1).unwrap();
        }
        assert_eq!(
            refusal(&state, &config, order(Some(near))),
            Some(RuleError::TrainingFull)
        );
        apply(&mut state, &config, &order(Some(far)), start, 1).unwrap();
        let last = *state.training.last().unwrap();
        assert_eq!((last.building, last.starts_at), (Some(far), start));
        assert_eq!(state.training_orders(near).count(), 5);
        assert_eq!(state.training_orders(far).count(), 1);
        assert_eq!(state.training[4].starts_at, start + Duration::seconds(240));

        // An order that names no building goes to the one with fewer.
        apply(&mut state, &config, &order(None), start, 1).unwrap();
        assert_eq!(state.training_orders(far).count(), 2);

        // An order stored before this counts for the first building.
        state.training[5].building = None;
        assert_eq!(state.training_orders(near).count(), 6);
        state.training[5].building = Some(far);

        // Each unit stands by the building it came from.
        let fielded = state.units.len();
        assert!(settle(&mut state, &config, start + Duration::seconds(60)));
        let by = |unit: &Unit, id| {
            let home = state.building(id).unwrap();
            unit.x.abs_diff(home.x).max(unit.y.abs_diff(home.y))
        };
        let (first, second) = (state.units[fielded], state.units[fielded + 1]);
        assert_eq!((by(&first, near), by(&second, far)), (1, 1));
    }

    #[test]
    fn a_trained_unit_stands_by_its_building_or_waits_in_the_reserve_when_the_island_is_full() {
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        let barracks = built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(60),
        );
        let train = Command::Train {
            branch: Branch::Army,
            level: 1,
            building: None,
        };
        let start = later(1_000);
        apply(&mut state, &config, &train, start, 1).unwrap();
        apply(&mut state, &config, &train, start, 1).unwrap();
        // Each order keeps its tile from the start: nothing else may take it.
        let kept: Vec<_> = state.training.iter().map(|job| job.tile.unwrap()).collect();
        assert_ne!(kept[0], kept[1]);
        for &(x, y) in &kept {
            assert!(state.training_at(x, y).is_some() && !state.tile_free(x, y));
            let onto = Command::Move {
                unit: state.units[0].id,
                x,
                y,
            };
            assert!(refusal(&state, &config, onto).is_some());
            assert!(!state.area_free(x, y, 1, None));
        }
        let before = state.units.len();
        assert!(settle(&mut state, &config, start + Duration::hours(1)));
        assert_eq!((state.units.len(), state.reserve.len()), (before + 2, 0));
        let home = *state.building(barracks).unwrap();
        let first = state.units[before];
        let second = state.units[before + 1];
        assert_eq!(vec![(first.x, first.y), (second.x, second.y)], kept);
        for unit in [first, second] {
            assert!(!home.covers(unit.x, unit.y));
            let reach = |from: u8, at: u8| (i16::from(at) - i16::from(from)) as i32;
            let (dx, dy) = (reach(home.x, unit.x), reach(home.y, unit.y));
            let size = i32::from(home.size);
            assert!((-1..=size).contains(&dx) && (-1..=size).contains(&dy));
        }

        // Ordered with every tile taken, the next one keeps none and waits
        // in the reserve.
        for y in 0..state.grid_size {
            for x in 0..state.grid_size {
                if state.tile_free(x, y) {
                    let id = state.next_unit_id;
                    state.next_unit_id += 1;
                    state.units.push(Unit { x, y, id, ..first });
                }
            }
        }
        apply(&mut state, &config, &train, start + Duration::hours(1), 1).unwrap();
        assert_eq!(state.training[0].tile, None);
        let fielded = state.units.len();
        assert!(settle(&mut state, &config, start + Duration::hours(2)));
        assert_eq!((state.units.len(), state.reserve.len()), (fielded, 1));
    }

    #[test]
    fn a_kept_training_tile_moves_with_the_island_when_the_hq_grows_it() {
        let (mut state, config) = setup();
        rich(&mut state);
        let hq = built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(60),
        );
        let train = Command::Train {
            branch: Branch::Army,
            level: 1,
            building: None,
        };
        apply(&mut state, &config, &train, later(100), 1).unwrap();
        let (x, y) = state.training[0].tile.unwrap();
        let size = state.grid_size;

        let upgrade = Command::Upgrade { building: hq };
        apply(&mut state, &config, &upgrade, later(101), 1).unwrap();
        let shift = (state.grid_size - size) / 2;
        assert!(shift > 0);
        assert_eq!(state.training[0].tile, Some((x + shift, y + shift)));
        assert!(settle(&mut state, &config, later(1_000)));
        let unit = state.units.last().unwrap();
        assert_eq!((unit.x, unit.y), (x + shift, y + shift));
    }

    #[test]
    fn orders_beyond_the_training_places_wait_their_turn_up_to_the_queue() {
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(60),
        );
        let start = later(1_000);
        let train = Command::Train {
            branch: Branch::Army,
            level: 1,
            building: None,
        };
        let at = |seconds| start + Duration::seconds(seconds);

        // One place: five orders are trained one after another, a minute each.
        for _ in 0..5 {
            apply(&mut state, &config, &train, start, 1).unwrap();
        }
        let times = |state: &PlayerState| -> Vec<_> {
            let jobs = state.training.iter();
            jobs.map(|job| (job.starts_at, job.done_at)).collect()
        };
        let one_by_one: Vec<_> = (0..5).map(|n| (at(n * 60), at(n * 60 + 60))).collect();
        assert_eq!(times(&state), one_by_one);
        assert_eq!(
            apply(&mut state, &config, &train, start, 1),
            Err(RuleError::TrainingFull)
        );

        // Two are done after two minutes; a new order goes to the back.
        let fielded = state.units.len();
        assert!(settle(&mut state, &config, at(120)));
        assert_eq!((state.units.len() - fielded, state.training.len()), (2, 3));
        apply(&mut state, &config, &train, at(130), 1).unwrap();
        assert_eq!(times(&state)[3], (at(300), at(360)));

        // With two places two are trained at once.
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(60),
        );
        state.buildings.last_mut().unwrap().level = 2;
        for _ in 0..5 {
            apply(&mut state, &config, &train, start, 1).unwrap();
        }
        let in_pairs = [(0, 60), (0, 60), (60, 120), (60, 120), (120, 180)];
        assert_eq!(times(&state), in_pairs.map(|(from, to)| (at(from), at(to))));

        // A queue of none leaves only the places.
        let mut config = config;
        config.training.queue = 0;
        state.training.clear();
        apply(&mut state, &config, &train, start, 1).unwrap();
        apply(&mut state, &config, &train, start, 1).unwrap();
        assert_eq!(
            apply(&mut state, &config, &train, start, 1),
            Err(RuleError::TrainingFull)
        );
    }

    #[test]
    fn everything_due_is_settled_at_once_however_late() {
        let (mut state, config) = setup();
        rich(&mut state);
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(60),
        );
        let start = later(1_000);
        let train = Command::Train {
            branch: Branch::Army,
            level: 1,
            building: None,
        };
        apply(&mut state, &config, &train, start, 1).unwrap();
        let camp = Command::Build {
            kind: BuildingKind::Camp,
            x: 1,
            y: 9,
        };
        apply(&mut state, &config, &camp, start, 1).unwrap();

        // A month later, one settle finishes both.
        let fielded = state.units.len();
        assert!(settle(&mut state, &config, start + Duration::days(30)));
        assert_eq!(state.units.len(), fielded + 1);
        assert_eq!(state.built_levels(BuildingKind::Camp), 1);
        assert_eq!(state.next_timer(), None);
        assert!(!settle(&mut state, &config, start + Duration::days(31)));
    }

    #[test]
    fn building_commands_survive_json() {
        let command = Command::Build {
            kind: BuildingKind::Hq,
            x: 1,
            y: 2,
        };
        let json = serde_json::to_string(&command).unwrap();
        assert_eq!(json, r#"{"type":"build","kind":"hq","x":1,"y":2}"#);
        assert_eq!(serde_json::from_str::<Command>(&json).unwrap(), command);
    }
    // --- Research, branches, special forces and heroes ----------------------------

    /// A rich player with an HQ of `level` and no research at all.
    fn with_hq(level: u8) -> (PlayerState, GameConfig) {
        let (mut state, config) = setup();
        rich(&mut state);
        state.tech.clear();
        built(&mut state, &config, BuildingKind::Hq, (0, 3), now());
        state.buildings[0].level = level;
        (state, config)
    }

    fn research_of(node: &str) -> Command {
        Command::Research { node: node.into() }
    }

    /// Researches one level of `node` and waits for it.
    fn researched(state: &mut PlayerState, config: &GameConfig, node: &str) {
        apply(state, config, &research_of(node), later(5_000), 1).unwrap();
        let done = state.research.as_ref().unwrap().done_at;
        assert!(settle(state, config, done));
    }

    #[test]
    fn buildings_wait_for_their_research() {
        let (mut state, config) = with_hq(1);
        let camp = Command::Build {
            kind: BuildingKind::Camp,
            x: 1,
            y: 8,
        };
        assert_eq!(
            refusal(&state, &config, camp.clone()),
            Some(RuleError::ResearchRequired)
        );

        let gold = state.resources.gold;
        run(&mut state, &config, research_of("army")).unwrap();
        assert_eq!(state.resources.gold, gold - 100);
        assert_eq!(state.next_timer(), Some(later(30)));
        // One node at a time, and not finished until its time has passed.
        assert_eq!(
            refusal(&state, &config, research_of("command")),
            Some(RuleError::ResearchBusy)
        );
        assert!(!settle(&mut state, &config, later(29)));
        assert_eq!(
            refusal(&state, &config, camp.clone()),
            Some(RuleError::ResearchRequired)
        );
        assert!(settle(&mut state, &config, later(30)));
        assert_eq!(state.tech_level("army"), 1);
        apply(&mut state, &config, &camp, later(30), 1).unwrap();
    }

    #[test]
    fn research_refusals() {
        let (mut state, config) = setup();
        rich(&mut state);
        state.tech.clear();
        assert_eq!(
            refusal(&state, &config, research_of("army")),
            Some(RuleError::HqRequired)
        );
        let (mut state, config) = with_hq(1);
        assert_eq!(
            refusal(&state, &config, research_of("warp_drive")),
            Some(RuleError::TechNotFound)
        );
        // Medicine needs the army node; the navy node needs HQ level 2 too.
        assert_eq!(
            refusal(&state, &config, research_of("medicine")),
            Some(RuleError::ResearchRequired)
        );
        researched(&mut state, &config, "army");
        assert_eq!(
            refusal(&state, &config, research_of("navy")),
            Some(RuleError::HqLevelTooLow)
        );
        assert_eq!(
            refusal(&state, &config, research_of("army")),
            Some(RuleError::MaxLevel)
        );
        state.resources.gold = 149;
        assert_eq!(
            refusal(&state, &config, research_of("medicine")),
            Some(RuleError::NotEnoughResources)
        );
    }

    #[test]
    fn upgrade_research_follows_the_tech_center_and_strengthens_units() {
        let (mut state, config) = with_hq(3);
        for node in ["army", "medicine", "engineering"] {
            researched(&mut state, &config, node);
        }
        assert_eq!(
            refusal(&state, &config, research_of("army_attack")),
            Some(RuleError::TechCenterTooLow)
        );
        built(
            &mut state,
            &config,
            BuildingKind::TechCenter,
            (0, 6),
            later(9_000),
        );

        state.resources.tech_crates = 0;
        assert_eq!(
            refusal(&state, &config, research_of("army_attack")),
            Some(RuleError::NotEnoughResources)
        );
        state.resources.tech_crates = 1;
        researched(&mut state, &config, "army_attack");
        assert_eq!(state.resources.tech_crates, 0);
        // Level 2 needs a level-2 Tech Center.
        state.resources.tech_crates = 10;
        assert_eq!(
            refusal(&state, &config, research_of("army_attack")),
            Some(RuleError::TechCenterTooLow)
        );

        researched(&mut state, &config, "army_training");
        let bonuses = state.attack_bonuses(&config);
        assert!((bonuses.attack.army - 0.05).abs() < 1e-9);
        assert_eq!((bonuses.hp.army, bonuses.attack.navy), (0.0, 0.0));
        assert!((state.training_bonus(&config, Branch::Army) - 0.05).abs() < 1e-9);

        // The bonus is in the fight and in its report.
        let attack = Command::AttackBandits {
            camp: camp(&state, 1),
            units: ids(&state, 4),
        };
        let battle = run(&mut state, &config, attack).unwrap().unwrap();
        assert_eq!(battle.report.attacker_bonus, bonuses);
        assert_eq!(battle.report.replay(&config), battle.report);
    }

    #[test]
    fn special_weapons_are_paid_in_gems_and_pearls_and_add_to_weapons() {
        let (mut state, config) = with_hq(3);
        let special = || research_of("army_special_weapons");
        for node in ["army", "medicine", "engineering"] {
            researched(&mut state, &config, node);
        }
        assert_eq!(
            refusal(&state, &config, special()),
            Some(RuleError::ResearchRequired)
        );
        researched(&mut state, &config, "special_forces");
        let tile = (0, 6);
        built(
            &mut state,
            &config,
            BuildingKind::TechCenter,
            tile,
            later(9_000),
        );

        // Either one missing refuses it, and nothing is taken.
        for (gems, pearls) in [(19, 20), (20, 19)] {
            (state.resources.gems, state.resources.pearls) = (gems, pearls);
            assert_eq!(
                refusal(&state, &config, special()),
                Some(RuleError::NotEnoughResources)
            );
        }
        (state.resources.gems, state.resources.pearls) = (21, 22);
        researched(&mut state, &config, "army_special_weapons");
        assert_eq!((state.resources.gems, state.resources.pearls), (1, 2));

        // It adds to the Weapons research, for its own branch only.
        state.tech.insert("army_attack".into(), 10);
        state.tech.insert("army_special_weapons".into(), 5);
        let attack = state.attack_bonuses(&config).attack;
        assert!((attack.army - 0.70).abs() < 1e-9);
        assert_eq!(attack.navy, 0.0);
    }

    #[test]
    fn navy_and_air_follow_the_army_pattern() {
        let (mut state, config) = with_hq(3);
        rich(&mut state);
        let tiles = [(0, 6), (0, 9), (3, 0), (6, 0), (9, 0), (9, 3)];
        for ((branch, cap, capacity), pair) in [
            (Branch::Navy, BuildingKind::Shipyard, BuildingKind::Dock),
            (Branch::Air, BuildingKind::Airfield, BuildingKind::Hangar),
        ]
        .into_iter()
        .zip(tiles.chunks(2))
        {
            let train = Command::Train {
                branch,
                level: 1,
                building: None,
            };
            assert_eq!(
                refusal(&state, &config, train.clone()),
                Some(RuleError::TrainingBuildingRequired)
            );
            built(&mut state, &config, cap, pair[0], later(100));
            built(&mut state, &config, capacity, pair[1], later(1_000));
            assert_eq!(state.level_cap(&config, branch), 5);
            assert_eq!(state.training_slots(branch), 1);

            let oil = state.resources.oil;
            apply(&mut state, &config, &train, later(2_000), 1).unwrap();
            assert!(state.resources.oil < oil);
            assert!(settle(&mut state, &config, later(2_000 + 90)));
            assert_eq!(state.units.last().unwrap().branch, branch);
        }
        // The army cap is untouched by the other branches' buildings.
        assert_eq!(state.level_cap(&config, Branch::Army), 4);
    }

    #[test]
    fn the_hospital_and_repair_center_hold_more_wounded_and_heal_faster() {
        let (mut state, config) = with_hq(2);
        rich(&mut state);
        let wounded = |id, branch| Wounded {
            troop: Troop {
                id,
                branch,
                level: 2,
                special: false,
            },
            healing_until: None,
            tile: None,
        };
        state.wounded = (0..10).map(|id| wounded(900 + id, Branch::Army)).collect();
        assert!(!state.wounded_space(&config, Branch::Army));
        assert!(state.wounded_space(&config, Branch::Navy));

        built(
            &mut state,
            &config,
            BuildingKind::Hospital,
            (0, 6),
            later(100),
        );
        assert!(state.wounded_space(&config, Branch::Army));
        // A level-2 soldier heals in 30 seconds; a level-1 Hospital makes
        // that 10% faster.
        let start = later(1_000);
        apply(&mut state, &config, &Command::Heal { unit: 900 }, start, 1).unwrap();
        assert_eq!(
            state.wounded[0].healing_until,
            Some(start + Duration::seconds(28))
        );

        // Navy and air share the Repair Center's pool.
        state.wounded = (0..10).map(|id| wounded(900 + id, Branch::Air)).collect();
        assert!(!state.wounded_space(&config, Branch::Navy));
        assert!(state.wounded_space(&config, Branch::Army));
        built(
            &mut state,
            &config,
            BuildingKind::RepairCenter,
            (0, 9),
            later(2_000),
        );
        assert!(state.wounded_space(&config, Branch::Navy));
    }

    #[test]
    fn special_forces_are_converted_at_the_center_for_a_price() {
        let (mut state, config) = with_hq(4);
        rich(&mut state);
        let unit = state.units[0].id;
        let convert = Command::ConvertSpecial { unit };
        assert_eq!(
            refusal(&state, &config, convert.clone()),
            Some(RuleError::SpecialCenterRequired)
        );
        built(
            &mut state,
            &config,
            BuildingKind::SpecialForceCenter,
            (0, 6),
            later(100),
        );

        // A level-1 center converts units up to level 3.
        state.units[1].level = 4;
        state.units[2].branch = Branch::Navy;
        let (high, navy) = (state.units[1].id, state.units[2].id);
        assert_eq!(
            refusal(&state, &config, Command::ConvertSpecial { unit: high }),
            Some(RuleError::UnitLevelTooHigh)
        );
        assert_eq!(
            refusal(&state, &config, Command::ConvertSpecial { unit: navy }),
            Some(RuleError::CannotConvert)
        );
        assert_eq!(
            refusal(&state, &config, Command::ConvertSpecial { unit: 9_999 }),
            Some(RuleError::UnitNotFound)
        );
        state.resources.pearls = 0;
        assert_eq!(
            refusal(&state, &config, convert.clone()),
            Some(RuleError::NotEnoughResources)
        );
        state.resources.pearls = 5;
        let before = state.resources;
        run(&mut state, &config, convert.clone()).unwrap();
        assert!(state.unit(unit).unwrap().special);
        let after = state.resources;
        assert_eq!(
            (
                before.gold - after.gold,
                before.food - after.food,
                before.oil - after.oil
            ),
            (200, 200, 100)
        );
        assert_eq!((before.gems - after.gems, after.pearls), (1, 4));
        // Once is enough, and it merges only with its own kind.
        assert_eq!(
            refusal(&state, &config, convert),
            Some(RuleError::CannotConvert)
        );
        let plain = state.units[3].id;
        assert_eq!(
            refusal(
                &state,
                &config,
                Command::Merge {
                    from: plain,
                    to: unit
                }
            ),
            Some(RuleError::UnitsDiffer)
        );
    }

    #[test]
    fn heroes_are_hired_lead_attacks_and_learn_from_them() {
        let (mut state, config) = with_hq(2);
        rich(&mut state);
        let hire = |template: &str| Command::HireHero {
            template: template.into(),
        };
        assert_eq!(
            refusal(&state, &config, hire("sergeant")),
            Some(RuleError::HeroLimit)
        );
        built(
            &mut state,
            &config,
            BuildingKind::CommandCenter,
            (0, 6),
            later(100),
        );
        assert_eq!(
            refusal(&state, &config, hire("nobody")),
            Some(RuleError::HeroNotFound)
        );
        state.resources.gems = 24;
        assert_eq!(
            refusal(&state, &config, hire("sergeant")),
            Some(RuleError::NotEnoughResources)
        );
        state.resources.gems = 32;
        let gold = state.resources.gold;
        run(&mut state, &config, hire("sergeant")).unwrap();
        assert_eq!(
            (state.resources.gems, state.resources.gold),
            (7, gold - 500)
        );
        assert_eq!(state.leader.as_deref(), Some("sergeant"));
        assert_eq!(
            refusal(&state, &config, hire("sergeant")),
            Some(RuleError::HeroOwned)
        );
        // A level-1 Command Center holds one hero.
        assert_eq!(
            refusal(&state, &config, hire("ace")),
            Some(RuleError::HeroLimit)
        );

        // The sergeant gives the army 10% attack and 5% hit points.
        let bonuses = state.attack_bonuses(&config);
        assert!((bonuses.attack.army - 0.10).abs() < 1e-9);
        assert!((bonuses.hp.army - 0.05).abs() < 1e-9);
        assert_eq!(bonuses.attack.navy, 0.0);

        // Winning against a level-5 camp gives the hero 50 XP: level 2,
        // and bonuses 10% better.
        state.units[0].level = 6;
        let attack = Command::AttackBandits {
            camp: camp(&state, 5),
            units: vec![state.units[0].id],
        };
        let battle = run(&mut state, &config, attack).unwrap().unwrap();
        assert!(battle.report.attacker_won);
        assert_eq!(battle.report.attacker_bonus, bonuses);
        assert_eq!(state.heroes[0].xp, 50);
        assert!((state.attack_bonuses(&config).attack.army - 0.11).abs() < 1e-9);

        // Without a leader only research counts.
        assert_eq!(
            refusal(
                &state,
                &config,
                Command::AssignHero {
                    hero: Some("ace".into())
                }
            ),
            Some(RuleError::HeroNotFound)
        );
        run(&mut state, &config, Command::AssignHero { hero: None }).unwrap();
        assert_eq!(state.attack_bonuses(&config).attack.army, 0.0);
    }

    #[test]
    fn a_training_hero_shortens_training() {
        let (mut state, config) = with_hq(2);
        rich(&mut state);
        built(
            &mut state,
            &config,
            BuildingKind::Barracks,
            (0, 6),
            later(100),
        );
        built(
            &mut state,
            &config,
            BuildingKind::CommandCenter,
            (0, 8),
            later(1_000),
        );
        let hire = Command::HireHero {
            template: "quartermaster".into(),
        };
        apply(&mut state, &config, &hire, later(2_000), 1).unwrap();
        let train = Command::Train {
            branch: Branch::Army,
            level: 1,
            building: None,
        };
        apply(&mut state, &config, &train, later(2_000), 1).unwrap();
        // 60 seconds, 20% faster.
        assert_eq!(state.training[0].done_at, later(2_000 + 50));
    }

    #[test]
    fn a_march_needs_a_free_slot_and_idle_units() {
        let (state, config) = setup();
        let picked = ids(&state, 3);
        // No HQ, no marches.
        let refused = start_march(&mut state.clone(), &config, 1, &picked, None);
        assert_eq!(refused, Err(RuleError::NoMarchSlot));

        let (mut state, mut config) = with_hq(1);
        let picked = ids(&state, 3);
        let try_with = |state: &PlayerState, config: &GameConfig, picked: &[UnitId]| {
            start_march(&mut state.clone(), config, 1, picked, None)
        };
        assert_eq!(
            try_with(&state, &config, &[]),
            Err(RuleError::NoUnitsPicked)
        );
        let twice = [picked[0], picked[0]];
        assert_eq!(try_with(&state, &config, &twice), Err(RuleError::SameUnit));
        assert_eq!(
            try_with(&state, &config, &[9_999]),
            Err(RuleError::UnitNotFound)
        );
        let crowd = ids(&state, 11);
        assert_eq!(
            try_with(&state, &config, &crowd),
            Err(RuleError::ForceTooLarge)
        );

        start_march(&mut state, &config, 1, &picked, None).unwrap();
        assert_eq!(state.marches, [1]);
        assert_eq!(state.march_units(1).count(), 3);
        // HQ level 1 has one slot.
        let others: Vec<UnitId> = ids(&state, 6)[3..].to_vec();
        assert_eq!(
            try_with(&state, &config, &others),
            Err(RuleError::NoMarchSlot)
        );
        // With a second slot, the units already away still cannot go.
        config.world.march_slots = vec![2];
        assert_eq!(try_with(&state, &config, &picked), Err(RuleError::UnitAway));
        start_march(&mut state, &config, 2, &others, None).unwrap();
        assert_eq!(state.marches, [1, 2]);
    }

    #[test]
    fn a_unit_on_a_march_can_do_nothing_else() {
        let (mut state, config) = with_hq(1);
        rich(&mut state);
        let picked = ids(&state, 2);
        let free = state.units[2].id;
        start_march(&mut state, &config, 1, &picked, None).unwrap();
        let away = picked[0];

        let commands = [
            Command::Merge {
                from: away,
                to: free,
            },
            Command::Merge {
                from: free,
                to: away,
            },
            Command::Move {
                unit: away,
                x: 0,
                y: 0,
            },
            Command::AttackBandits {
                camp: 0,
                units: vec![away],
            },
            Command::ConvertSpecial { unit: away },
        ];
        for command in commands {
            let refused = refusal(&state, &config, command.clone());
            assert_eq!(refused, Some(RuleError::UnitAway), "{command:?}");
        }
        // Its tile stays reserved.
        let tile = state.unit(away).unwrap();
        let onto = Command::Move {
            unit: free,
            x: tile.x,
            y: tile.y,
        };
        assert_eq!(
            refusal(&state, &config, onto),
            Some(RuleError::TileOccupied)
        );
    }

    #[test]
    fn pirate_loot_reaches_the_player_only_when_the_march_is_home() {
        let (mut state, config) = with_hq(1);
        let picked = ids(&state, 6);
        for unit in &mut state.units {
            unit.level = 6;
        }
        start_march(&mut state, &config, 7, &picked, None).unwrap();
        let before = state.clone();

        let battle = fight_pirates(&mut state, &config, 7, 1, 42).unwrap();
        assert!(battle.pirates && battle.report.attacker_won);
        assert_eq!(battle.report.replay(&config), battle.report);
        assert_eq!(battle.xp, config.world.pirates[0].xp);
        assert_eq!(state.xp, before.xp + battle.xp);
        assert!(battle.loot.gold > 0);
        assert_eq!(state.resources, before.resources);
        // The same seed gives the same fight.
        let again = fight_pirates(&mut before.clone(), &config, 7, 1, 42).unwrap();
        assert_eq!(again, battle);

        finish_march(&mut state, 7, &battle.loot);
        assert_eq!(
            state.resources.gold,
            before.resources.gold + battle.loot.gold
        );
        assert!(state.marches.is_empty());
        assert!(state.units.iter().all(|unit| unit.march.is_none()));
    }

    #[test]
    fn a_fight_lost_to_pirates_leaves_seven_in_ten_wounded() {
        let (mut state, config) = with_hq(1);
        let picked = ids(&state, 10);
        start_march(&mut state, &config, 3, &picked, None).unwrap();
        let units = state.units.len();

        let battle = fight_pirates(&mut state, &config, 3, 10, 5).unwrap();
        assert!(!battle.report.attacker_won);
        assert_eq!((battle.wounded, battle.dead), (7, 3));
        assert_eq!((battle.xp, battle.loot), (0, Resources::default()));
        assert_eq!(state.units.len(), units - 10);
        assert_eq!(state.wounded.len(), 7);
        // Nobody is left on the march.
        assert_eq!(march_speed(&state, &config, 3), None);
        assert_eq!(fight_pirates(&mut state, &config, 3, 1, 5), None);
        finish_march(&mut state, 3, &Resources::default());
        assert!(state.marches.is_empty());
    }

    #[test]
    fn a_march_is_as_fast_as_its_slowest_branch_and_carries_by_level() {
        let (mut state, config) = with_hq(1);
        let picked = ids(&state, 3);
        state.units[0].branch = Branch::Air;
        state.units[1].branch = Branch::Navy;
        state.units[1].level = 4;
        start_march(&mut state, &config, 1, &picked, None).unwrap();
        assert_eq!(march_speed(&state, &config, 1), Some(600.0));
        assert_eq!(march_carry(&state, &config, 1), 6 * 400);

        state.units[2].march = None;
        assert_eq!(march_speed(&state, &config, 1), Some(900.0));
        assert_eq!(fight_pirates(&mut state, &config, 1, 99, 1), None);
    }

    #[test]
    fn an_island_stored_before_marches_existed_still_loads() {
        let (state, _) = setup();
        let mut json = serde_json::to_value(&state).unwrap();
        json.as_object_mut().unwrap().remove("marches");
        for unit in json["units"].as_array_mut().unwrap() {
            unit.as_object_mut().unwrap().remove("march");
        }
        assert_eq!(serde_json::from_value::<PlayerState>(json).unwrap(), state);
    }

    #[test]
    fn a_hero_leads_one_march_at_a_time_and_not_the_island_meanwhile() {
        let (mut state, mut config) = with_hq(1);
        config.world.march_slots = vec![2];
        for template in ["sergeant", "admiral"] {
            state.heroes.push(Hero {
                template: template.into(),
                xp: 0,
                march: None,
            });
        }
        state.leader = Some("sergeant".into());
        let (first, second) = (ids(&state, 2), ids(&state, 4)[2..].to_vec());
        let home = state.attack_bonuses(&config);
        assert_eq!(home.attack.army, 0.10);

        let nobody = start_march(&mut state.clone(), &config, 1, &first, Some("general"));
        assert_eq!(nobody, Err(RuleError::HeroNotFound));
        start_march(&mut state, &config, 1, &first, Some("sergeant")).unwrap();
        assert_eq!(state.march_hero(1), Some("sergeant"));
        let again = start_march(&mut state.clone(), &config, 2, &second, Some("sergeant"));
        assert_eq!(again, Err(RuleError::HeroAway));
        // The march fights with its hero; the island fights without him.
        assert_eq!(state.march_bonuses(&config, 1).attack.army, 0.10);
        assert_eq!(state.attack_bonuses(&config).attack.army, 0.0);
        start_march(&mut state, &config, 2, &second, None).unwrap();
        assert_eq!(state.march_bonuses(&config, 2).attack.army, 0.0);

        // Winning teaches the hero; coming home frees him.
        for unit in &mut state.units {
            unit.level = 6;
        }
        let battle = fight_pirates(&mut state, &config, 1, 1, 9).unwrap();
        assert_eq!(battle.report.attacker_bonus.attack.army, 0.10);
        assert_eq!(state.hero("sergeant").unwrap().xp, battle.xp);
        finish_march(&mut state, 1, &Resources::default());
        assert_eq!(state.march_hero(1), None);
        assert_eq!(state.attack_bonuses(&config).attack.army, 0.10);
    }

    /// An attacker with an HQ whose first `count` units, of `level`, are
    /// out as march 1, and a defender with the start units and `gold`.
    fn raid(count: usize, level: u8, gold: u64) -> (PlayerState, PlayerState, GameConfig) {
        let (mut attacker, config) = with_hq(1);
        attacker.resources = Resources::default();
        let picked = ids(&attacker, count);
        for unit in &mut attacker.units {
            if picked.contains(&unit.id) {
                unit.level = level;
            }
        }
        start_raid(&mut attacker, &config, 1, &picked, None).unwrap();
        let mut defender = PlayerState::new(&config);
        defender.resources.gold = gold;
        defender.resources.gems = 50;
        (attacker, defender, config)
    }

    const NAMES: (&str, &str) = ("alice", "bob");

    #[test]
    fn raid_loot_is_a_share_of_the_basics_within_the_carry() {
        let have = Resources {
            gold: 1000,
            food: 500,
            oil: 99,
            gems: 40,
            pearls: 40,
            build_tools: 4,
            tech_crates: 4,
        };
        let basics = |gold, food, oil| Resources {
            gold,
            food,
            oil,
            ..Resources::default()
        };
        assert_eq!(raid_loot(&have, 0.2, 10_000), basics(200, 100, 19));
        // 319 wanted, 160 carried: each is scaled down, never rounded up.
        let limited = raid_loot(&have, 0.2, 160);
        assert_eq!(limited, basics(100, 50, 9));
        assert!(limited.gold + limited.food + limited.oil <= 160);
        assert_eq!(raid_loot(&have, 0.2, 0), Resources::default());
        assert_eq!(raid_loot(&have, 0.0, 10_000), Resources::default());
        assert_eq!(
            raid_loot(&Resources::default(), 0.2, 100),
            Resources::default()
        );
    }

    #[test]
    fn a_winning_raid_takes_loot_and_leaves_a_shield() {
        let (mut attacker, mut defender, config) = raid(8, 5, 10_000);
        let before = attacker.clone();
        let battle = fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, now(), 7).unwrap();
        assert!(battle.report.attacker_won);
        assert_eq!(battle.report, battle.report.replay(&config));
        let sides = battle.raid.clone().unwrap();
        assert_eq!((sides.attacker.as_str(), sides.defender.as_str()), NAMES);

        // A fifth of the gold is gone from the island; gems are untouched.
        assert_eq!(battle.loot.gold, 2000);
        assert_eq!(defender.resources.gold, 8000);
        assert_eq!(defender.resources.gems, 50);
        // The attacker has it only once the march is home, and gains no XP.
        assert_eq!(attacker.resources, before.resources);
        assert_eq!((battle.xp, attacker.xp), (0, before.xp));
        finish_march(&mut attacker, 1, &battle.loot);
        assert_eq!(attacker.resources.gold, 2000);

        // All sixteen defenders fought, more than a force may hold, and fell.
        let defending: u32 = battle.report.defender.iter().map(|stack| stack.count).sum();
        assert_eq!(defending, 16);
        assert!(defending as usize > defender.force_size(&config));
        assert!(defender.units.is_empty());
        assert_eq!(sides.defender_wounded + sides.defender_dead, 16);
        assert_eq!(defender.wounded.len() as u32, sides.defender_wounded);

        let hours = i64::from(config.pvp.defeat_shield_hours);
        assert_eq!(defender.shield_until, Some(now() + Duration::hours(hours)));
        assert!(defender.shielded(now() + Duration::hours(hours) - Duration::seconds(1)));
        assert!(!defender.shielded(now() + Duration::hours(hours)));
        assert_eq!(defender.unread_raids, 1);
    }

    #[test]
    fn a_raid_carries_no_more_than_its_survivors_can() {
        let (mut attacker, mut defender, mut config) = raid(8, 5, 1_000_000);
        config.world.carry_per_level = 10;
        let battle = fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, now(), 7).unwrap();
        let carry = march_carry(&attacker, &config, 1);
        assert!(carry > 0 && carry <= 8 * 5 * 10);
        assert_eq!(battle.loot.gold, carry);
        assert_eq!(defender.resources.gold, 1_000_000 - carry);
    }

    #[test]
    fn a_failed_raid_takes_nothing_and_leaves_no_shield() {
        let (mut attacker, mut defender, config) = raid(2, 1, 10_000);
        let battle = fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, now(), 7).unwrap();
        assert!(!battle.report.attacker_won);
        assert_eq!(battle.loot, Resources::default());
        assert_eq!(defender.resources.gold, 10_000);
        assert_eq!(defender.shield_until, None);
        // The defender still hears of it.
        assert_eq!(defender.unread_raids, 1);
        // The raiders are lost: half wounded, half dead.
        assert_eq!(attacker.march_units(1).count(), 0);
        assert_eq!((battle.wounded, battle.dead), (1, 1));
        apply(&mut defender, &config, &Command::ReadReports, now(), 0).unwrap();
        assert_eq!(defender.unread_raids, 0);
    }

    #[test]
    fn a_shielded_island_is_not_fought() {
        let (mut attacker, mut defender, config) = raid(8, 5, 10_000);
        defender = defender.with_peace_shield(&config, now());
        let hours = i64::from(config.pvp.peace_shield_hours);
        assert_eq!(defender.shield_until, Some(now() + Duration::hours(hours)));
        let (a, d) = (attacker.clone(), defender.clone());
        let during = now() + Duration::hours(hours) - Duration::seconds(1);
        let fought = fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, during, 7);
        assert_eq!(fought, None);
        assert_eq!((&attacker, &defender), (&a, &d));
        // The moment it ends, the island can be raided.
        let after = now() + Duration::hours(hours);
        assert!(fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, after, 7).is_some());

        // With no peace shield in the config, a new island has none.
        let mut open = config.clone();
        open.pvp.peace_shield_hours = 0;
        let island = PlayerState::new(&open).with_peace_shield(&open, now());
        assert_eq!(island.shield_until, None);
    }

    #[test]
    fn raiding_ends_the_raiders_own_shield_and_a_march_elsewhere_does_not() {
        let (state, config) = with_hq(1);
        let shielded = state.with_peace_shield(&config, now());
        let picked = ids(&shielded, 2);

        let mut marching = shielded.clone();
        start_march(&mut marching, &config, 1, &picked, None).unwrap();
        assert!(marching.shielded(now()));

        let mut raiding = shielded.clone();
        start_raid(&mut raiding, &config, 1, &picked, None).unwrap();
        assert_eq!(raiding.shield_until, None);

        // A refused raid changes nothing, the shield included.
        let mut refused = shielded.clone();
        assert_eq!(
            start_raid(&mut refused, &config, 1, &[], None),
            Err(RuleError::NoUnitsPicked)
        );
        assert_eq!(refused, shielded);
    }

    #[test]
    fn only_idle_units_defend_and_an_empty_island_falls_without_a_fight() {
        let (mut attacker, mut defender, config) = raid(8, 5, 10_000);
        // Four are away, one is in the reserve, one is wounded.
        let away = ids(&defender, 4);
        for unit in &mut defender.units {
            if away.contains(&unit.id) {
                unit.march = Some(9);
            }
        }
        let moved: Vec<Unit> = defender.units.iter().rev().take(2).copied().collect();
        defender.units.retain(|unit| !moved.contains(unit));
        let troop = |unit: &Unit| Troop {
            id: unit.id,
            branch: unit.branch,
            level: unit.level,
            special: unit.special,
        };
        defender.reserve.push(troop(&moved[0]));
        defender.wounded.push(Wounded {
            troop: troop(&moved[1]),
            healing_until: None,
            tile: None,
        });

        let mut island = defender.clone();
        let battle = fight_raid(
            &mut attacker.clone(),
            &mut island,
            &config,
            1,
            NAMES,
            now(),
            7,
        );
        let battle = battle.unwrap();
        let defending: u32 = battle.report.defender.iter().map(|stack| stack.count).sum();
        assert_eq!(defending, 10);
        assert_eq!(island.march_units(9).count(), 4);
        assert_eq!(island.reserve, defender.reserve);

        // Nobody idle at all: the raid wins without a round.
        defender.units.retain(|unit| unit.march.is_some());
        let battle = fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, now(), 7).unwrap();
        assert!(battle.report.attacker_won && battle.report.rounds.is_empty());
        assert_eq!(battle.loot.gold, 2000);
        assert!(defender.shielded(now()));
    }

    #[test]
    fn the_islands_leader_defends_it_unless_away() {
        let (mut attacker, mut defender, config) = raid(8, 5, 0);
        defender.heroes.push(Hero {
            template: "sergeant".into(),
            xp: 0,
            march: None,
        });
        defender.leader = Some("sergeant".into());
        let mut island = defender.clone();
        let battle = fight_raid(
            &mut attacker.clone(),
            &mut island,
            &config,
            1,
            NAMES,
            now(),
            7,
        );
        assert_eq!(battle.unwrap().report.defender_bonus.attack.army, 0.10);

        defender.heroes[0].march = Some(9);
        let battle = fight_raid(&mut attacker, &mut defender, &config, 1, NAMES, now(), 7);
        assert_eq!(battle.unwrap().report.defender_bonus.attack.army, 0.0);
    }

    #[test]
    fn an_island_stored_before_raids_existed_loads_without_a_shield() {
        let (state, _) = setup();
        let mut json = serde_json::to_value(&state).unwrap();
        for field in ["shield_until", "unread_raids"] {
            json.as_object_mut().unwrap().remove(field);
        }
        let loaded: PlayerState = serde_json::from_value(json).unwrap();
        assert_eq!(loaded, state);
        assert!(!loaded.shielded(now()));
    }

    #[test]
    fn research_and_a_hero_make_a_march_faster() {
        let (mut state, mut config) = with_hq(1);
        config.world.march_slots = vec![2];
        state.heroes.push(Hero {
            template: "admiral".into(),
            xp: 0,
            march: None,
        });
        state.units[0].branch = Branch::Navy;
        let (navy, army) = (vec![state.units[0].id], vec![state.units[1].id]);
        start_march(&mut state, &config, 1, &navy, Some("admiral")).unwrap();
        start_march(&mut state, &config, 2, &army, None).unwrap();
        // The admiral adds 10% to the navy's 90.
        assert!((march_speed(&state, &config, 1).unwrap() - 990.0).abs() < 1e-9);
        assert_eq!(march_speed(&state, &config, 2), Some(600.0));
        state.tech.insert("army_march".into(), 4);
        assert!((march_speed(&state, &config, 2).unwrap() - 720.0).abs() < 1e-9);
        // A hero of another branch does not hurry the army.
        assert!((march_speed(&state, &config, 1).unwrap() - 990.0).abs() < 1e-9);
    }

    #[test]
    fn a_hero_stored_before_marches_existed_still_loads() {
        let hero: Hero = serde_json::from_str(r#"{"template":"ace","xp":7}"#).unwrap();
        assert_eq!(hero.march, None);
    }
}
