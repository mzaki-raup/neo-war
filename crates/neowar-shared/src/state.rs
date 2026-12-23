//! One player's island. The server stores it as a single JSON document.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use crate::combat::Bonuses;
use crate::config::{Branch, BuildingKind, Cost, GameConfig, PerBranch, Stat, TechEffect};

pub type UnitId = u32;
pub type BuildingId = u32;

/// The shape of [`PlayerState`]. A stored document with an older number
/// cannot be read by this build.
pub const SCHEMA_VERSION: u32 = 2;

/// A march on the world map. The server numbers them.
pub type MarchId = i64;

/// A unit standing on the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub branch: Branch,
    pub level: u8,
    pub special: bool,
    /// Tile on the grid, `0..grid_size` on both axes.
    pub x: u8,
    pub y: u8,
    /// The march this unit is away on. Its tile stays reserved, and it
    /// cannot be merged, moved or sent anywhere else until it is back.
    #[serde(default)]
    pub march: Option<MarchId>,
}

/// A unit off the grid, waiting in the reserve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Troop {
    pub id: UnitId,
    pub branch: Branch,
    pub level: u8,
    pub special: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wounded {
    pub troop: Troop,
    /// Set once healing was paid for; the unit joins the reserve at this time.
    pub healing_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Camp {
    pub x: u8,
    pub y: u8,
    pub level: u8,
    /// The level this camp slot had on a new island. Respawn levels are
    /// spread around the player's level by it.
    pub first_level: u8,
    /// Set while the camp is defeated; it is back at this time.
    pub respawn_at: Option<DateTime<Utc>>,
}

/// A building on the grid. It covers the square of `size` tiles whose
/// corner nearest the origin is (`x`, `y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Building {
    pub id: BuildingId,
    pub kind: BuildingKind,
    /// 0 while it is first being built; it does nothing until level 1.
    pub level: u8,
    pub size: u8,
    pub x: u8,
    pub y: u8,
    /// Set while it is being built or upgraded; it gains a level at this time.
    pub busy_until: Option<DateTime<Utc>>,
}

impl Building {
    pub fn covers(&self, x: u8, y: u8) -> bool {
        let inside = |start: u8, at: u8| at >= start && at - start < self.size;
        inside(self.x, x) && inside(self.y, y)
    }
}

/// A unit in training. It joins the reserve when done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Training {
    pub troop: Troop,
    pub done_at: DateTime<Utc>,
}

/// The tech node being researched. It gains a level when done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Research {
    pub node: String,
    pub done_at: DateTime<Utc>,
}

/// A hired hero, named by the id of its template in the config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hero {
    pub template: String,
    pub xp: u64,
    /// The march this hero leads. While away it leads nothing else.
    #[serde(default)]
    pub march: Option<MarchId>,
}

/// Everything a player can own in bulk: basic resources (gold, food, oil),
/// special resources (gems, pearls) and items (build tools, tech crates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Resources {
    pub gold: u64,
    pub food: u64,
    pub oil: u64,
    pub gems: u64,
    pub pearls: u64,
    pub build_tools: u64,
    pub tech_crates: u64,
}

impl Resources {
    pub fn add(&mut self, other: &Resources) {
        self.gold = self.gold.saturating_add(other.gold);
        self.food = self.food.saturating_add(other.food);
        self.oil = self.oil.saturating_add(other.oil);
        self.gems = self.gems.saturating_add(other.gems);
        self.pearls = self.pearls.saturating_add(other.pearls);
        self.build_tools = self.build_tools.saturating_add(other.build_tools);
        self.tech_crates = self.tech_crates.saturating_add(other.tech_crates);
    }

    pub fn can_pay(&self, cost: &Cost) -> bool {
        self.gold >= cost.gold && self.food >= cost.food && self.oil >= cost.oil
    }

    /// Takes `cost` away. Call only after [`Resources::can_pay`].
    pub fn pay(&mut self, cost: &Cost) {
        self.gold -= cost.gold;
        self.food -= cost.food;
        self.oil -= cost.oil;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub schema_version: u32,
    /// Side of the square grid, in tiles.
    pub grid_size: u8,
    pub units: Vec<Unit>,
    /// Id the next new unit gets. Ids are never reused.
    pub next_unit_id: UnitId,
    pub resources: Resources,
    /// Total experience. The player level is derived from it.
    pub xp: u64,
    /// Units off the grid. They do not fight or merge until placed.
    pub reserve: Vec<Troop>,
    pub wounded: Vec<Wounded>,
    /// Bandit camps, one per slot of the config. A camp's tile is never free.
    pub camps: Vec<Camp>,
    #[serde(default)]
    pub buildings: Vec<Building>,
    /// Id the next new building gets, counted from 0.
    #[serde(default)]
    pub next_building_id: BuildingId,
    #[serde(default)]
    pub training: Vec<Training>,
    /// The level researched of each tech node, by node id.
    #[serde(default)]
    pub tech: BTreeMap<String, u8>,
    #[serde(default)]
    pub research: Option<Research>,
    #[serde(default)]
    pub heroes: Vec<Hero>,
    /// The hero who leads attacks, by template id. Its bonuses apply to
    /// the units of its branch in the force.
    #[serde(default)]
    pub leader: Option<String>,
    /// The marches this player has out on the world map.
    #[serde(default)]
    pub marches: Vec<MarchId>,
    /// Until then no other player can raid this island.
    #[serde(default)]
    pub shield_until: Option<DateTime<Utc>>,
    /// Raids on this island whose reports the player has not opened yet.
    #[serde(default)]
    pub unread_raids: u32,
}

/// The tiles a new island's start units stand on: a block at the centre of
/// the grid, row by row. `config` must already fit them on its grid.
pub fn start_tiles(config: &GameConfig) -> Vec<(u8, u8)> {
    let size = config.grid.start_size;
    let count: usize = config
        .start
        .units
        .iter()
        .map(|start| usize::from(start.count))
        .sum();
    // The smallest square block that holds every unit.
    let block = (1..=size)
        .find(|side| usize::from(*side).pow(2) >= count)
        .unwrap_or(size);
    let origin = (size - block) / 2;
    (0..block)
        .flat_map(|y| (0..block).map(move |x| (origin + x, origin + y)))
        .take(count)
        .collect()
}

impl PlayerState {
    /// A new player's island. `config` must be valid.
    pub fn new(config: &GameConfig) -> Self {
        let mut state = Self {
            schema_version: SCHEMA_VERSION,
            grid_size: config.grid.start_size,
            units: Vec::new(),
            next_unit_id: 1,
            resources: Resources::default(),
            xp: 0,
            reserve: Vec::new(),
            wounded: Vec::new(),
            camps: config
                .bandits
                .camps
                .iter()
                .map(|slot| Camp {
                    x: slot.x,
                    y: slot.y,
                    level: slot.level,
                    first_level: slot.level,
                    respawn_at: None,
                })
                .collect(),
            buildings: Vec::new(),
            next_building_id: 0,
            training: Vec::new(),
            tech: BTreeMap::new(),
            research: None,
            heroes: Vec::new(),
            leader: None,
            marches: Vec::new(),
            shield_until: None,
            unread_raids: 0,
        };
        let kinds = config
            .start
            .units
            .iter()
            .flat_map(|start| std::iter::repeat_n(start, usize::from(start.count)));
        for (start, (x, y)) in kinds.zip(start_tiles(config)) {
            state.units.push(Unit {
                id: state.next_unit_id,
                branch: start.branch,
                level: start.level,
                special: false,
                x,
                y,
                march: None,
            });
            state.next_unit_id += 1;
        }
        state
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.id == id)
    }

    /// The units away on march `id`.
    pub fn march_units(&self, id: MarchId) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(move |unit| unit.march == Some(id))
    }

    pub fn unit_at(&self, x: u8, y: u8) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.x == x && unit.y == y)
    }

    /// Index and camp on this tile, defeated or not.
    pub fn camp_at(&self, x: u8, y: u8) -> Option<(usize, &Camp)> {
        self.camps
            .iter()
            .enumerate()
            .find(|(_, camp)| camp.x == x && camp.y == y)
    }

    pub fn in_bounds(&self, x: u8, y: u8) -> bool {
        x < self.grid_size && y < self.grid_size
    }

    pub fn building(&self, id: BuildingId) -> Option<&Building> {
        self.buildings.iter().find(|building| building.id == id)
    }

    pub fn building_at(&self, x: u8, y: u8) -> Option<&Building> {
        self.buildings.iter().find(|building| building.covers(x, y))
    }

    /// Whether a unit could stand here.
    pub fn tile_free(&self, x: u8, y: u8) -> bool {
        self.in_bounds(x, y)
            && self.unit_at(x, y).is_none()
            && self.camp_at(x, y).is_none()
            && self.building_at(x, y).is_none()
    }

    /// Whether a building of `size` could stand with its corner here.
    /// `moving` is a building that is leaving its own tiles.
    pub fn area_free(&self, x: u8, y: u8, size: u8, moving: Option<BuildingId>) -> bool {
        (0..size).all(|dx| {
            (0..size).all(|dy| {
                let (Some(x), Some(y)) = (x.checked_add(dx), y.checked_add(dy)) else {
                    return false;
                };
                self.in_bounds(x, y)
                    && self.unit_at(x, y).is_none()
                    && self.camp_at(x, y).is_none()
                    && self
                        .building_at(x, y)
                        .is_none_or(|building| Some(building.id) == moving)
            })
        })
    }

    /// The HQ's level; 0 without a finished HQ.
    pub fn hq_level(&self) -> u8 {
        self.built_levels(BuildingKind::Hq)
    }

    /// The levels of every building of `kind` added up. A building still
    /// under first construction counts nothing.
    pub fn built_levels(&self, kind: BuildingKind) -> u8 {
        let levels = self
            .buildings
            .iter()
            .filter(|building| building.kind == kind);
        levels.fold(0, |sum, building| sum.saturating_add(building.level))
    }

    /// The building being built or upgraded. There is at most one.
    pub fn construction(&self) -> Option<&Building> {
        self.buildings
            .iter()
            .find(|building| building.busy_until.is_some())
    }

    /// The highest level a unit of `branch` may reach by merging: the base
    /// cap plus the level of the branch's cap building.
    pub fn level_cap(&self, config: &GameConfig, branch: Branch) -> u8 {
        let bonus = self.built_levels(BuildingKind::cap_of(branch));
        config
            .units
            .base_level_cap
            .saturating_add(bonus)
            .min(config.units.max_level)
    }

    /// The highest level at which a unit of `branch` can be trained.
    pub fn trainable_level(&self, config: &GameConfig, branch: Branch) -> u8 {
        self.level_cap(config, branch).saturating_sub(2)
    }

    /// How many units of `branch` can be in training at once.
    pub fn training_slots(&self, branch: Branch) -> usize {
        usize::from(self.built_levels(BuildingKind::capacity_of(branch)))
    }

    pub fn training_count(&self, branch: Branch) -> usize {
        let jobs = self.training.iter();
        jobs.filter(|job| job.troop.branch == branch).count()
    }

    /// The player level, from 1.
    pub fn level(&self, config: &GameConfig) -> u32 {
        config.progression.level(self.xp)
    }

    /// How many units one force may hold. The HQ raises it.
    pub fn force_size(&self, config: &GameConfig) -> usize {
        let hq = config.buildings.hq_level(self.hq_level());
        usize::from(hq.map_or(config.combat.base_force_size, |hq| hq.force_size))
    }

    /// Whether another wounded unit of `branch` fits. Army units use one
    /// pool, enlarged by the Hospital; navy and air units share the other,
    /// enlarged by the Repair Center.
    pub fn wounded_space(&self, config: &GameConfig, branch: Branch) -> bool {
        let pool = BuildingKind::heals(branch);
        let used = self
            .wounded
            .iter()
            .filter(|wounded| BuildingKind::heals(wounded.troop.branch) == pool)
            .count();
        used < config.healing.capacity(self.built_levels(pool))
    }

    /// The level researched of a tech node; 0 if never.
    pub fn tech_level(&self, id: &str) -> u8 {
        self.tech.get(id).copied().unwrap_or(0)
    }

    /// Whether research allows building `kind`. A building that no tech
    /// node names needs none.
    pub fn unlocked(&self, config: &GameConfig, kind: BuildingKind) -> bool {
        let mut nodes = config.tech.unlocks(kind).peekable();
        nodes.peek().is_none() || nodes.any(|node| self.tech_level(&node.id) > 0)
    }

    /// What research adds to `stat` of `branch`, as a share.
    pub fn tech_bonus(&self, config: &GameConfig, branch: Branch, stat: Stat) -> f64 {
        let bonus = |node: &crate::config::TechNode| match node.effect {
            TechEffect::Upgrade {
                branch: of,
                stat: raises,
                per_level,
                ..
            } if (of, raises) == (branch, stat) => per_level * f64::from(self.tech_level(&node.id)),
            _ => 0.0,
        };
        config.tech.nodes.iter().map(bonus).sum()
    }

    pub fn hero(&self, id: &str) -> Option<&Hero> {
        self.heroes.iter().find(|hero| hero.template == id)
    }

    /// What the hero `id` adds to `stat` of `branch`, as a share. Nothing
    /// if the player does not own it or it belongs to another branch.
    pub fn hero_bonus(&self, config: &GameConfig, id: &str, branch: Branch, stat: Stat) -> f64 {
        let (Some(hero), Some(template)) = (self.hero(id), config.heroes.template(id)) else {
            return 0.0;
        };
        if template.branch != branch {
            return 0.0;
        }
        template.bonus(stat) * config.heroes.growth(hero.xp)
    }

    /// How much faster units of `branch` train, as a share: research plus
    /// every hero, since all of them are at base.
    pub fn training_bonus(&self, config: &GameConfig, branch: Branch) -> f64 {
        let stat = Stat::TrainingSpeed;
        let heroes = self.heroes.iter();
        let heroes = heroes.map(|hero| self.hero_bonus(config, &hero.template, branch, stat));
        self.tech_bonus(config, branch, stat) + heroes.sum::<f64>()
    }

    /// The island as a player first gets it at `now`: under the peace
    /// shield of the config.
    pub fn with_peace_shield(mut self, config: &GameConfig, now: DateTime<Utc>) -> Self {
        let hours = i64::from(config.pvp.peace_shield_hours);
        self.shield_until = (hours > 0).then(|| now + chrono::Duration::hours(hours));
        self
    }

    /// Whether the island cannot be raided at `now`.
    pub fn shielded(&self, now: DateTime<Utc>) -> bool {
        self.shield_until.is_some_and(|until| until > now)
    }

    /// What this player's units get in a fight on their island: research
    /// plus the leading hero, unless that hero is away on a march.
    pub fn attack_bonuses(&self, config: &GameConfig) -> Bonuses {
        let leader = self.leader.as_deref();
        let at_base = |id: &&str| self.hero(id).is_some_and(|hero| hero.march.is_none());
        self.bonuses_with(config, leader.filter(at_base))
    }

    /// What the units of march `id` get in a fight: research plus the hero
    /// who leads that march.
    pub fn march_bonuses(&self, config: &GameConfig, id: MarchId) -> Bonuses {
        self.bonuses_with(config, self.march_hero(id))
    }

    /// The hero who leads march `id`, by template id.
    pub fn march_hero(&self, id: MarchId) -> Option<&str> {
        let hero = self.heroes.iter().find(|hero| hero.march == Some(id));
        hero.map(|hero| hero.template.as_str())
    }

    fn bonuses_with(&self, config: &GameConfig, hero: Option<&str>) -> Bonuses {
        let of = |stat: Stat| {
            PerBranch::from_fn(|branch| {
                let hero = hero.map_or(0.0, |id| self.hero_bonus(config, id, branch, stat));
                self.tech_bonus(config, branch, stat) + hero
            })
        };
        Bonuses {
            attack: of(Stat::Attack),
            hp: of(Stat::Hp),
        }
    }

    /// The earliest moment at which [`crate::rules::settle`] would change
    /// something, if any timer is running.
    pub fn next_timer(&self) -> Option<DateTime<Utc>> {
        let camps = self.camps.iter().filter_map(|camp| camp.respawn_at);
        let healing = self.wounded.iter().filter_map(|unit| unit.healing_until);
        let building = self.buildings.iter().filter_map(|b| b.busy_until);
        let training = self.training.iter().map(|job| job.done_at);
        let research = self.research.iter().map(|research| research.done_at);
        camps
            .chain(healing)
            .chain(building)
            .chain(training)
            .chain(research)
            .min()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn new_state_has_sixteen_soldiers_on_distinct_tiles() {
        let state = PlayerState::new(&GameConfig::default());
        assert_eq!(state.units.len(), 16);
        assert!(
            state
                .units
                .iter()
                .all(|unit| unit.branch == Branch::Army && unit.level == 1 && !unit.special)
        );
        assert!(
            state
                .units
                .iter()
                .all(|unit| state.in_bounds(unit.x, unit.y))
        );
        let tiles: HashSet<_> = state.units.iter().map(|unit| (unit.x, unit.y)).collect();
        assert_eq!(tiles.len(), 16);
        let ids: HashSet<_> = state.units.iter().map(|unit| unit.id).collect();
        assert_eq!(ids.len(), 16);
    }

    #[test]
    fn new_state_has_six_camps_of_levels_one_to_six_and_nothing_else() {
        let state = PlayerState::new(&GameConfig::default());
        let mut levels: Vec<u8> = state.camps.iter().map(|camp| camp.level).collect();
        levels.sort_unstable();
        assert_eq!(levels, [1, 2, 3, 4, 5, 6]);
        assert!(state.camps.iter().all(|camp| camp.respawn_at.is_none()));
        for camp in &state.camps {
            assert!(state.in_bounds(camp.x, camp.y));
            assert!(state.unit_at(camp.x, camp.y).is_none());
            assert!(!state.tile_free(camp.x, camp.y));
        }

        assert_eq!(state.resources, Resources::default());
        assert_eq!((state.xp, state.level(&GameConfig::default())), (0, 1));
        assert!(state.reserve.is_empty() && state.wounded.is_empty());
        assert_eq!(state.next_timer(), None);
    }

    #[test]
    fn an_island_stored_before_buildings_existed_still_loads() {
        let state = PlayerState::new(&GameConfig::default());
        let mut json = serde_json::to_value(&state).unwrap();
        for field in [
            "buildings",
            "next_building_id",
            "training",
            "tech",
            "research",
            "heroes",
            "leader",
        ] {
            json.as_object_mut().unwrap().remove(field);
        }
        assert_eq!(serde_json::from_value::<PlayerState>(json).unwrap(), state);
    }

    #[test]
    fn state_survives_json() {
        let state = PlayerState::new(&GameConfig::default());
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<PlayerState>(&json).unwrap(), state);
    }
}
