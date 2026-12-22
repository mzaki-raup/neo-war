//! What a player may do to their island. Pure: no clock, no I/O, no globals.
//! The server uses these to decide; clients use them only to preview.

use serde::{Deserialize, Serialize};

use crate::config::GameConfig;
use crate::state::{PlayerState, UnitId};

/// One island action a player asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Merge `from` into `to`: `from` disappears and `to` gains a level.
    Merge { from: UnitId, to: UnitId },
    /// Move a unit to a free tile.
    Move { unit: UnitId, x: u8, y: u8 },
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
        }
    }
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RuleError::UnitNotFound => "That unit no longer exists.",
            RuleError::SameUnit => "A unit cannot merge with itself.",
            RuleError::UnitsDiffer => "Only identical units of the same level can merge.",
            RuleError::LevelCapReached => "These units are already at the level cap.",
            RuleError::OutOfBounds => "That tile is outside the island.",
            RuleError::TileOccupied => "That tile is occupied.",
        })
    }
}

impl std::error::Error for RuleError {}

/// Validates and performs one command. On error the state is untouched.
pub fn apply(
    state: &mut PlayerState,
    config: &GameConfig,
    command: Command,
) -> Result<(), RuleError> {
    match command {
        Command::Merge { from, to } => merge(state, config, from, to),
        Command::Move { unit, x, y } => move_unit(state, unit, x, y),
    }
}

/// Whether `command` would succeed, without changing anything.
pub fn check(state: &PlayerState, config: &GameConfig, command: Command) -> Result<(), RuleError> {
    apply(&mut state.clone(), config, command)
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

fn move_unit(state: &mut PlayerState, id: UnitId, x: u8, y: u8) -> Result<(), RuleError> {
    if state.unit(id).is_none() {
        return Err(RuleError::UnitNotFound);
    }
    if !state.in_bounds(x, y) {
        return Err(RuleError::OutOfBounds);
    }
    if state.unit_at(x, y).is_some() {
        return Err(RuleError::TileOccupied);
    }
    for unit in &mut state.units {
        if unit.id == id {
            (unit.x, unit.y) = (x, y);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Branch;

    fn setup() -> (PlayerState, GameConfig) {
        let config = GameConfig::default();
        (PlayerState::new(&config), config)
    }

    /// Two level-1 soldiers are worth one level-2 soldier, and so on.
    fn total_value(state: &PlayerState) -> u64 {
        state
            .units
            .iter()
            .map(|unit| 1u64 << (unit.level - 1))
            .sum()
    }

    #[test]
    fn merge_removes_the_source_and_levels_the_target_in_place() {
        let (mut state, config) = setup();
        let (from, to) = (state.units[0], state.units[1]);
        apply(
            &mut state,
            &config,
            Command::Merge {
                from: from.id,
                to: to.id,
            },
        )
        .unwrap();

        assert_eq!(state.units.len(), 15);
        assert!(state.unit(from.id).is_none());
        let merged = state.unit(to.id).unwrap();
        assert_eq!((merged.level, merged.x, merged.y), (2, to.x, to.y));
    }

    #[test]
    fn merge_refusals() {
        let (mut state, config) = setup();
        let ids: Vec<_> = state.units.iter().map(|unit| unit.id).collect();
        let merge = |from, to| Command::Merge { from, to };

        assert_eq!(
            check(&state, &config, merge(ids[0], ids[0])),
            Err(RuleError::SameUnit)
        );
        assert_eq!(
            check(&state, &config, merge(ids[0], 9999)),
            Err(RuleError::UnitNotFound)
        );
        assert_eq!(
            check(&state, &config, merge(9999, ids[0])),
            Err(RuleError::UnitNotFound)
        );

        // Different level.
        apply(&mut state, &config, merge(ids[0], ids[1])).unwrap();
        assert_eq!(
            check(&state, &config, merge(ids[2], ids[1])),
            Err(RuleError::UnitsDiffer)
        );
        // Different branch and different special flag.
        state.units[5].branch = Branch::Navy;
        state.units[6].special = true;
        let (navy, special, plain) = (state.units[5].id, state.units[6].id, state.units[7].id);
        assert_eq!(
            check(&state, &config, merge(navy, plain)),
            Err(RuleError::UnitsDiffer)
        );
        assert_eq!(
            check(&state, &config, merge(special, plain)),
            Err(RuleError::UnitsDiffer)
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
            apply(&mut state, &config, command),
            Err(RuleError::LevelCapReached)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn move_goes_to_a_free_tile_only() {
        let (mut state, config) = setup();
        let (unit, other) = (state.units[0], state.units[1]);
        let go = |x, y| Command::Move {
            unit: unit.id,
            x,
            y,
        };

        assert_eq!(
            check(&state, &config, go(other.x, other.y)),
            Err(RuleError::TileOccupied)
        );
        assert_eq!(
            check(&state, &config, go(unit.x, unit.y)),
            Err(RuleError::TileOccupied)
        );
        assert_eq!(
            check(&state, &config, go(state.grid_size, 0)),
            Err(RuleError::OutOfBounds)
        );
        assert_eq!(
            check(&state, &config, go(0, 255)),
            Err(RuleError::OutOfBounds)
        );
        assert_eq!(
            check(
                &state,
                &config,
                Command::Move {
                    unit: 9999,
                    x: 0,
                    y: 0
                }
            ),
            Err(RuleError::UnitNotFound)
        );

        apply(&mut state, &config, go(0, 0)).unwrap();
        let moved = state.unit(unit.id).unwrap();
        assert_eq!((moved.x, moved.y), (0, 0));
        assert_eq!(state.units.len(), 16);
    }

    /// Thousands of random commands, valid or not: the total unit value never
    /// changes, no two units share a tile, and a refusal changes nothing.
    #[test]
    fn random_commands_keep_the_island_consistent() {
        let (mut state, config) = setup();
        let value = total_value(&state);
        // A small fixed-seed generator keeps the test repeatable.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |bound: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % u64::from(bound)) as u32
        };

        for _ in 0..5000 {
            let pick = |n: u32, state: &PlayerState| state.units[n as usize].id;
            let count = state.units.len() as u32;
            let command = if next(2) == 0 {
                Command::Merge {
                    from: pick(next(count), &state),
                    to: pick(next(count), &state),
                }
            } else {
                Command::Move {
                    unit: pick(next(count), &state),
                    x: next(14) as u8,
                    y: next(14) as u8,
                }
            };
            let before = state.clone();
            if apply(&mut state, &config, command).is_err() {
                assert_eq!(state, before);
            }

            assert_eq!(total_value(&state), value);
            let mut tiles: Vec<_> = state.units.iter().map(|unit| (unit.x, unit.y)).collect();
            tiles.sort_unstable();
            tiles.dedup();
            assert_eq!(tiles.len(), state.units.len());
            assert!(state.units.iter().all(|unit| {
                state.in_bounds(unit.x, unit.y)
                    && unit.level <= state.level_cap(&config, unit.branch)
            }));
        }
        // Sixteen soldiers under a cap of 4 always end as two level-4 units.
        assert_eq!(state.units.len(), 2);
    }

    #[test]
    fn commands_have_a_stable_json_shape() {
        let json = serde_json::to_string(&Command::Merge { from: 1, to: 2 }).unwrap();
        assert_eq!(json, r#"{"type":"merge","from":1,"to":2}"#);
        let json = serde_json::to_string(&Command::Move {
            unit: 3,
            x: 4,
            y: 5,
        })
        .unwrap();
        assert_eq!(json, r#"{"type":"move","unit":3,"x":4,"y":5}"#);
    }
}
