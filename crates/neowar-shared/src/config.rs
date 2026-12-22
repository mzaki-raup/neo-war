//! The game's tunable numbers. The server stores versions of this document;
//! the rules read it and never hard-code a number of their own.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Branch {
    Army,
    Navy,
    Air,
}

impl Branch {
    pub const ALL: [Branch; 3] = [Branch::Army, Branch::Navy, Branch::Air];
}

/// One value per branch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerBranch<T> {
    pub army: T,
    pub navy: T,
    pub air: T,
}

impl<T> PerBranch<T> {
    pub fn get(&self, branch: Branch) -> &T {
        match branch {
            Branch::Army => &self.army,
            Branch::Navy => &self.navy,
            Branch::Air => &self.air,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameConfig {
    pub grid: GridConfig,
    pub units: UnitConfig,
    pub start: StartConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridConfig {
    /// Side of a new island's square grid, in tiles.
    pub start_size: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitConfig {
    /// Hit points and attack are multiplied by this for each level above 1.
    pub growth: f64,
    /// No unit of any branch can exceed this level.
    pub max_level: u8,
    /// A branch's level cap before its cap building adds to it.
    pub base_level_cap: u8,
    pub base_hp: PerBranch<f64>,
    pub base_attack: PerBranch<f64>,
    /// Display name of each level, first entry for level 1. One per level up
    /// to `max_level`. Rules never read these.
    pub names: PerBranch<Vec<String>>,
}

impl UnitConfig {
    /// The name of a unit level, for example "Grunt".
    pub fn name(&self, branch: Branch, level: u8) -> &str {
        self.names
            .get(branch)
            .get(usize::from(level).wrapping_sub(1))
            .map_or("Unit", String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartConfig {
    /// What a new player owns.
    pub units: Vec<StartUnits>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartUnits {
    pub branch: Branch,
    pub level: u8,
    pub count: u16,
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            grid: GridConfig { start_size: 12 },
            units: UnitConfig {
                growth: 2.2,
                max_level: 20,
                base_level_cap: 4,
                base_hp: PerBranch {
                    army: 100.0,
                    navy: 100.0,
                    air: 100.0,
                },
                base_attack: PerBranch {
                    army: 10.0,
                    navy: 10.0,
                    air: 10.0,
                },
                names: PerBranch {
                    army: names(&[
                        "Grunt",
                        "Rifleman",
                        "Grenadier",
                        "Machine Gunner",
                        "Mortar Team",
                        "Sniper",
                        "Jeep",
                        "Armored Car",
                        "Half-track",
                        "Light Tank",
                        "Tank",
                        "Heavy Tank",
                        "Tank Destroyer",
                        "Rocket Artillery",
                        "Main Battle Tank",
                        "Missile Launcher",
                        "Siege Tank",
                        "Assault Mech",
                        "Heavy Mech",
                        "Titan",
                    ]),
                    navy: names(&[
                        "Patrol Boat",
                        "Gunboat",
                        "Torpedo Boat",
                        "Corvette",
                        "Frigate",
                        "Destroyer",
                        "Submarine",
                        "Light Cruiser",
                        "Heavy Cruiser",
                        "Missile Cruiser",
                        "Battlecruiser",
                        "Battleship",
                        "Attack Submarine",
                        "Escort Carrier",
                        "Carrier",
                        "Missile Destroyer",
                        "Nuclear Submarine",
                        "Supercarrier",
                        "Dreadnought",
                        "Leviathan",
                    ]),
                    air: names(&[
                        "Scout Drone",
                        "Helicopter",
                        "Gunship",
                        "Biplane",
                        "Fighter",
                        "Interceptor",
                        "Dive Bomber",
                        "Jet Fighter",
                        "Strike Fighter",
                        "Attack Helicopter",
                        "Bomber",
                        "Heavy Bomber",
                        "Multirole Fighter",
                        "Stealth Fighter",
                        "Strategic Bomber",
                        "Stealth Bomber",
                        "Air Superiority Fighter",
                        "Hypersonic Fighter",
                        "Orbital Bomber",
                        "Sky Fortress",
                    ]),
                },
            },
            start: StartConfig {
                units: vec![StartUnits {
                    branch: Branch::Army,
                    level: 1,
                    count: 16,
                }],
            },
        }
    }
}

impl GameConfig {
    /// Checks that the numbers make a playable game. The message names the
    /// first problem found.
    pub fn validate(&self) -> Result<(), String> {
        let units = &self.units;
        if self.grid.start_size == 0 {
            return Err("grid.start_size must be at least 1".into());
        }
        if !(units.growth > 1.0 && units.growth.is_finite()) {
            return Err("units.growth must be a number above 1".into());
        }
        if units.max_level == 0 {
            return Err("units.max_level must be at least 1".into());
        }
        if units.base_level_cap == 0 || units.base_level_cap > units.max_level {
            return Err("units.base_level_cap must be between 1 and units.max_level".into());
        }
        for branch in Branch::ALL {
            let positive = |value: f64| value > 0.0 && value.is_finite();
            if !positive(*units.base_hp.get(branch)) || !positive(*units.base_attack.get(branch)) {
                return Err(format!(
                    "base hit points and attack of {branch:?} must be above 0"
                ));
            }
            let names = units.names.get(branch);
            if names.len() != usize::from(units.max_level)
                || names.iter().any(|name| name.trim().is_empty())
            {
                return Err(format!(
                    "units.names needs one non-empty name per level for {branch:?}"
                ));
            }
        }
        let mut start_count = 0u32;
        for start in &self.start.units {
            if start.level == 0 || start.level > units.base_level_cap {
                return Err(
                    "start units must have a level between 1 and units.base_level_cap".into(),
                );
            }
            start_count += u32::from(start.count);
        }
        if start_count > u32::from(self.grid.start_size).pow(2) {
            return Err("the start units do not fit on the start grid".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        GameConfig::default().validate().unwrap();
    }

    #[test]
    fn default_config_survives_json() {
        let config = GameConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        assert_eq!(serde_json::from_str::<GameConfig>(&json).unwrap(), config);
    }

    #[test]
    fn zero_growth_is_rejected() {
        let mut config = GameConfig::default();
        config.units.growth = 0.0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn a_missing_level_name_is_rejected() {
        let mut config = GameConfig::default();
        config.units.names.navy.pop();
        assert!(config.validate().is_err());
    }

    #[test]
    fn start_units_must_fit_the_grid_and_the_cap() {
        let mut config = GameConfig::default();
        config.grid.start_size = 3;
        assert!(config.validate().is_err());

        let mut config = GameConfig::default();
        config.start.units[0].level = 5;
        assert!(config.validate().is_err());
    }

    #[test]
    fn levels_have_names() {
        let config = GameConfig::default();
        assert_eq!(config.units.name(Branch::Army, 1), "Grunt");
        assert_eq!(config.units.name(Branch::Army, 11), "Tank");
        assert_eq!(config.units.name(Branch::Navy, 15), "Carrier");
        assert_eq!(config.units.name(Branch::Air, 14), "Stealth Fighter");
    }
}
