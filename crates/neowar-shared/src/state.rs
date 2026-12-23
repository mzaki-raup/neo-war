//! One player's island. The server stores it as a single JSON document.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{Branch, Cost, GameConfig};

pub type UnitId = u32;

/// The shape of [`PlayerState`]. A stored document with an older number
/// cannot be read by this build.
pub const SCHEMA_VERSION: u32 = 2;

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
            });
            state.next_unit_id += 1;
        }
        state
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.id == id)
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

    /// Whether a unit could stand here.
    pub fn tile_free(&self, x: u8, y: u8) -> bool {
        self.in_bounds(x, y) && self.unit_at(x, y).is_none() && self.camp_at(x, y).is_none()
    }

    /// The highest level a unit of `branch` may reach by merging. Cap
    /// buildings will raise it; there are none yet.
    pub fn level_cap(&self, config: &GameConfig, _branch: Branch) -> u8 {
        config.units.base_level_cap.min(config.units.max_level)
    }

    /// The player level, from 1.
    pub fn level(&self, config: &GameConfig) -> u32 {
        config.progression.level(self.xp)
    }

    /// How many units one force may hold. The HQ will raise it.
    pub fn force_size(&self, config: &GameConfig) -> usize {
        usize::from(config.combat.base_force_size)
    }

    /// Whether another wounded unit of `branch` fits. Army units use one
    /// pool; navy and air units share the other.
    pub fn wounded_space(&self, config: &GameConfig, branch: Branch) -> bool {
        let same_pool = |other: Branch| (other == Branch::Army) == (branch == Branch::Army);
        let used = self
            .wounded
            .iter()
            .filter(|wounded| same_pool(wounded.troop.branch))
            .count();
        used < usize::from(config.healing.base_capacity)
    }

    /// The earliest moment at which [`crate::rules::settle`] would change
    /// something, if any timer is running.
    pub fn next_timer(&self) -> Option<DateTime<Utc>> {
        let camps = self.camps.iter().filter_map(|camp| camp.respawn_at);
        let healing = self.wounded.iter().filter_map(|unit| unit.healing_until);
        camps.chain(healing).min()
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
    fn state_survives_json() {
        let state = PlayerState::new(&GameConfig::default());
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<PlayerState>(&json).unwrap(), state);
    }
}
