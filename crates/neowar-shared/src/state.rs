//! One player's island. The server stores it as a single JSON document.

use serde::{Deserialize, Serialize};

use crate::config::{Branch, GameConfig};

pub type UnitId = u32;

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    /// Bumped when the document's shape changes in a way serde defaults cannot cover.
    pub schema_version: u32,
    /// Side of the square grid, in tiles.
    pub grid_size: u8,
    pub units: Vec<Unit>,
    /// Id the next new unit gets. Ids are never reused.
    pub next_unit_id: UnitId,
}

impl PlayerState {
    /// A new player's island: the start units in a block at the centre of the grid.
    ///
    /// `config` must be valid, which guarantees the units fit.
    pub fn new(config: &GameConfig) -> Self {
        let size = config.grid.start_size;
        let count: u32 = config
            .start
            .units
            .iter()
            .map(|start| u32::from(start.count))
            .sum();
        // The smallest square block that holds every unit.
        let block = (1..=size).find(|side| u32::from(*side).pow(2) >= count);
        let block = block.unwrap_or(size);
        let origin = (size - block) / 2;

        let mut state = Self {
            schema_version: 1,
            grid_size: size,
            units: Vec::new(),
            next_unit_id: 1,
        };
        let mut tiles = (0..block).flat_map(|y| (0..block).map(move |x| (origin + x, origin + y)));
        for start in &config.start.units {
            for _ in 0..start.count {
                let (x, y) = tiles.next().expect("a valid config fits its start units");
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
        }
        state
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.id == id)
    }

    pub fn unit_at(&self, x: u8, y: u8) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.x == x && unit.y == y)
    }

    pub fn in_bounds(&self, x: u8, y: u8) -> bool {
        x < self.grid_size && y < self.grid_size
    }

    /// The highest level a unit of `branch` may reach by merging. Cap
    /// buildings will raise it; there are none yet.
    pub fn level_cap(&self, config: &GameConfig, _branch: Branch) -> u8 {
        config.units.base_level_cap.min(config.units.max_level)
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
    fn state_survives_json() {
        let state = PlayerState::new(&GameConfig::default());
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<PlayerState>(&json).unwrap(), state);
    }
}
