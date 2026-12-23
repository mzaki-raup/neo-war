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

    /// The branch this one deals extra damage to:
    /// army beats air force, air force beats navy, navy beats army.
    pub fn counters(self) -> Branch {
        match self {
            Branch::Army => Branch::Air,
            Branch::Air => Branch::Navy,
            Branch::Navy => Branch::Army,
        }
    }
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
    pub combat: CombatConfig,
    pub training: TrainingConfig,
    pub healing: HealingConfig,
    pub bandits: BanditConfig,
    pub progression: ProgressionConfig,
    /// Absent in configs stored before buildings existed.
    #[serde(default)]
    pub buildings: BuildingsConfig,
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

/// Identical units fighting together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub branch: Branch,
    pub level: u8,
    pub special: bool,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatConfig {
    /// A fight still undecided after this many rounds goes to the defender.
    pub max_rounds: u8,
    /// Each stack's damage varies by plus or minus this share (0.05 is 5%).
    pub damage_variance: f64,
    /// Damage multiplier against the branch the attacker counters.
    pub counter_bonus: f64,
    /// Hit point and attack multiplier of special forces.
    pub special_multiplier: f64,
    /// How many units a force may hold before the HQ raises it.
    pub base_force_size: u16,
    /// Share of the units lost to island bandits that are wounded, not dead.
    pub bandit_wounded_share: f64,
}

/// A price in basic resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cost {
    pub gold: u64,
    pub food: u64,
    pub oil: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainingConfig {
    /// Cost of a level-1 unit.
    pub base_cost: PerBranch<Cost>,
    /// Seconds to train a level-1 unit.
    pub base_seconds: PerBranch<u32>,
    /// Cost and time are multiplied by this for each level above 1.
    pub level_factor: f64,
}

impl TrainingConfig {
    fn scale(&self, level: u8) -> f64 {
        self.level_factor.powi(i32::from(level) - 1)
    }

    pub fn cost(&self, branch: Branch, level: u8) -> Cost {
        let base = self.base_cost.get(branch);
        let scaled = |amount: u64| (amount as f64 * self.scale(level)).round() as u64;
        Cost {
            gold: scaled(base.gold),
            food: scaled(base.food),
            oil: scaled(base.oil),
        }
    }

    pub fn seconds(&self, branch: Branch, level: u8) -> f64 {
        f64::from(*self.base_seconds.get(branch)) * self.scale(level)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealingConfig {
    /// Healing a unit costs this share of its training cost...
    pub cost_fraction: f64,
    /// ...and takes this share of its training time.
    pub time_fraction: f64,
    /// Wounded units each pool holds without its building. Army units use
    /// one pool; navy and air units share the other.
    pub base_capacity: u16,
}

impl HealingConfig {
    pub fn cost(&self, training: &TrainingConfig, branch: Branch, level: u8) -> Cost {
        let full = training.cost(branch, level);
        let share = |amount: u64| (amount as f64 * self.cost_fraction).round() as u64;
        Cost {
            gold: share(full.gold),
            food: share(full.food),
            oil: share(full.oil),
        }
    }

    pub fn seconds(&self, training: &TrainingConfig, branch: Branch, level: u8) -> i64 {
        (training.seconds(branch, level) * self.time_fraction).ceil() as i64
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BanditConfig {
    /// Seconds until a defeated camp is back.
    pub respawn_seconds: u32,
    /// The camps of a new island: fixed tiles, each with its first level.
    pub camps: Vec<CampSlot>,
    /// What a camp of each level holds and gives; first entry for level 1.
    pub levels: Vec<BanditLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampSlot {
    pub x: u8,
    pub y: u8,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BanditLevel {
    pub force: Vec<Stack>,
    /// Player XP for beating it.
    pub xp: u64,
    pub loot: LootTable,
}

/// One roll on this table is granted for each victory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootTable {
    pub gold: Amount,
    pub food: Amount,
    pub oil: Amount,
    /// Chance of one build tool (0 never, 1 always).
    pub build_tools_chance: f64,
    /// Chance of one tech crate.
    pub tech_crate_chance: f64,
    pub gems: RareDrop,
    pub pearls: RareDrop,
}

/// A random amount from `min` to `max`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amount {
    pub min: u64,
    pub max: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RareDrop {
    pub chance: f64,
    pub min: u64,
    pub max: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionConfig {
    /// Total XP needed to reach level 2, level 3, and so on.
    pub level_xp: Vec<u64>,
}

impl ProgressionConfig {
    /// The player level that `xp` amounts to. Levels start at 1.
    pub fn level(&self, xp: u64) -> u32 {
        1 + self.level_xp.iter().filter(|needed| xp >= **needed).count() as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingKind {
    Hq,
    Camp,
    Barracks,
}

impl BuildingKind {
    pub const ALL: [BuildingKind; 3] =
        [BuildingKind::Hq, BuildingKind::Camp, BuildingKind::Barracks];

    pub fn name(self) -> &'static str {
        match self {
            BuildingKind::Hq => "HQ",
            BuildingKind::Camp => "Camp",
            BuildingKind::Barracks => "Barracks",
        }
    }

    /// The building whose level raises the level cap of `branch`, once
    /// that branch has one.
    pub fn cap_of(branch: Branch) -> Option<BuildingKind> {
        (branch == Branch::Army).then_some(BuildingKind::Camp)
    }

    /// The building that trains units of `branch`, once that branch has one.
    pub fn capacity_of(branch: Branch) -> Option<BuildingKind> {
        (branch == Branch::Army).then_some(BuildingKind::Barracks)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingsConfig {
    /// Cost and time are multiplied by this for each level above 1.
    pub level_factor: f64,
    /// What each HQ level gives; first entry for level 1. Its length is the
    /// highest HQ level.
    pub hq_levels: Vec<HqLevel>,
    pub hq: BuildingSpec,
    pub camp: BuildingSpec,
    pub barracks: BuildingSpec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HqLevel {
    /// The player level needed to start building this HQ level.
    pub min_player_level: u32,
    /// Side of the island's grid at this HQ level.
    pub grid_size: u8,
    /// How many units one force may hold.
    pub force_size: u16,
    /// How many training buildings of each kind are allowed.
    pub capacity_buildings: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingSpec {
    /// Side of the square of tiles it stands on.
    pub size: u8,
    /// Cost of level 1.
    pub base_cost: Cost,
    /// Build tools for an upgrade: this many for each level already built.
    /// The first construction needs none.
    pub build_tools: u64,
    /// Seconds to build level 1.
    pub base_seconds: u32,
}

impl BuildingsConfig {
    pub fn spec(&self, kind: BuildingKind) -> &BuildingSpec {
        match kind {
            BuildingKind::Hq => &self.hq,
            BuildingKind::Camp => &self.camp,
            BuildingKind::Barracks => &self.barracks,
        }
    }

    fn scale(&self, level: u8) -> f64 {
        self.level_factor.powi(i32::from(level) - 1)
    }

    /// The price of building `kind` up to `level` from the level below.
    pub fn cost(&self, kind: BuildingKind, level: u8) -> Cost {
        let base = self.spec(kind).base_cost;
        let scaled = |amount: u64| (amount as f64 * self.scale(level)).round() as u64;
        Cost {
            gold: scaled(base.gold),
            food: scaled(base.food),
            oil: scaled(base.oil),
        }
    }

    pub fn build_tools(&self, kind: BuildingKind, level: u8) -> u64 {
        self.spec(kind).build_tools * u64::from(level.saturating_sub(1))
    }

    pub fn seconds(&self, kind: BuildingKind, level: u8) -> i64 {
        (f64::from(self.spec(kind).base_seconds) * self.scale(level)).ceil() as i64
    }

    /// What HQ `level` gives; nothing at level 0.
    pub fn hq_level(&self, level: u8) -> Option<&HqLevel> {
        self.hq_levels.get(usize::from(level).checked_sub(1)?)
    }
}

impl Default for BuildingsConfig {
    fn default() -> Self {
        Self {
            level_factor: 2.0,
            hq_levels: (1..=10u8)
                .map(|level| HqLevel {
                    min_player_level: 2 * u32::from(level),
                    grid_size: (12 + 2 * level).min(24),
                    force_size: 8 + 2 * u16::from(level),
                    capacity_buildings: level.div_ceil(2),
                })
                .collect(),
            hq: BuildingSpec {
                size: 2,
                base_cost: Cost {
                    gold: 150,
                    food: 0,
                    oil: 40,
                },
                build_tools: 2,
                base_seconds: 60,
            },
            camp: BuildingSpec {
                size: 2,
                base_cost: Cost {
                    gold: 100,
                    food: 0,
                    oil: 20,
                },
                build_tools: 1,
                base_seconds: 45,
            },
            barracks: BuildingSpec {
                size: 1,
                base_cost: Cost {
                    gold: 80,
                    food: 0,
                    oil: 20,
                },
                build_tools: 1,
                base_seconds: 30,
            },
        }
    }
}

fn bandit_level(level: u64, unit_level: u8, count: u32) -> BanditLevel {
    BanditLevel {
        force: vec![Stack {
            branch: Branch::Army,
            level: unit_level,
            special: false,
            count,
        }],
        xp: 10 * level,
        loot: LootTable {
            gold: Amount {
                min: 40 * level,
                max: 60 * level,
            },
            food: Amount {
                min: 30 * level,
                max: 50 * level,
            },
            oil: Amount {
                min: 10 * level,
                max: 20 * level,
            },
            build_tools_chance: 0.3,
            tech_crate_chance: 0.15,
            gems: RareDrop {
                chance: 0.05,
                min: 1,
                max: 3,
            },
            pearls: RareDrop {
                chance: 0.02,
                min: 1,
                max: 2,
            },
        },
    }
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
            combat: CombatConfig {
                max_rounds: 10,
                damage_variance: 0.05,
                counter_bonus: 1.25,
                special_multiplier: 1.5,
                base_force_size: 8,
                bandit_wounded_share: 1.0,
            },
            training: TrainingConfig {
                base_cost: PerBranch {
                    army: Cost {
                        gold: 50,
                        food: 50,
                        oil: 0,
                    },
                    navy: Cost {
                        gold: 60,
                        food: 0,
                        oil: 40,
                    },
                    air: Cost {
                        gold: 70,
                        food: 0,
                        oil: 50,
                    },
                },
                base_seconds: PerBranch {
                    army: 60,
                    navy: 90,
                    air: 90,
                },
                level_factor: 2.0,
            },
            healing: HealingConfig {
                cost_fraction: 0.25,
                time_fraction: 0.25,
                base_capacity: 10,
            },
            bandits: BanditConfig {
                respawn_seconds: 30 * 60,
                camps: vec![
                    CampSlot {
                        x: 1,
                        y: 1,
                        level: 1,
                    },
                    CampSlot {
                        x: 10,
                        y: 2,
                        level: 2,
                    },
                    CampSlot {
                        x: 2,
                        y: 9,
                        level: 3,
                    },
                    CampSlot {
                        x: 6,
                        y: 0,
                        level: 4,
                    },
                    CampSlot {
                        x: 5,
                        y: 11,
                        level: 5,
                    },
                    CampSlot {
                        x: 10,
                        y: 10,
                        level: 6,
                    },
                ],
                // (camp level, level of its units, how many)
                levels: [
                    (1, 1, 2),
                    (2, 1, 4),
                    (3, 2, 3),
                    (4, 2, 4),
                    (5, 2, 5),
                    (6, 3, 3),
                    (7, 3, 4),
                    (8, 4, 3),
                    (9, 4, 4),
                    (10, 4, 6),
                ]
                .into_iter()
                .map(|(level, unit_level, count)| bandit_level(level, unit_level, count))
                .collect(),
            },
            progression: ProgressionConfig {
                level_xp: vec![
                    30, 80, 160, 280, 450, 700, 1_000, 1_400, 1_900, 2_500, 3_300, 4_300, 5_500,
                    7_000, 9_000, 11_500, 14_500, 18_000, 22_000,
                ],
            },
            buildings: BuildingsConfig::default(),
        }
    }
}

fn is_share(value: f64) -> bool {
    (0.0..=1.0).contains(&value)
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
        self.validate_combat()?;
        self.validate_training_and_healing()?;
        self.validate_bandits()?;
        if !self.progression.level_xp.is_sorted_by(|a, b| a < b) {
            return Err("progression.level_xp must rise with every level".into());
        }
        self.validate_buildings()
    }

    fn validate_buildings(&self) -> Result<(), String> {
        let buildings = &self.buildings;
        if !(buildings.level_factor >= 1.0 && buildings.level_factor.is_finite()) {
            return Err("buildings.level_factor must be at least 1".into());
        }
        if buildings.hq_levels.is_empty() || buildings.hq_levels.len() > 255 {
            return Err("buildings.hq_levels needs between 1 and 255 levels".into());
        }
        let mut grid = self.grid.start_size;
        for (index, level) in buildings.hq_levels.iter().enumerate() {
            // Tiles are numbered with one byte, and the island is shifted to
            // stay centred when it grows.
            if level.grid_size < grid || level.grid_size > 64 {
                return Err(format!(
                    "buildings.hq_levels[{}].grid_size must not shrink and must be at most 64",
                    index + 1
                ));
            }
            grid = level.grid_size;
            if level.force_size == 0 {
                return Err(format!(
                    "buildings.hq_levels[{}].force_size must be at least 1",
                    index + 1
                ));
            }
        }
        for kind in BuildingKind::ALL {
            let spec = buildings.spec(kind);
            if spec.size == 0 || spec.size > self.grid.start_size {
                return Err(format!("the {} must fit on the start grid", kind.name()));
            }
            if spec.base_seconds == 0 {
                return Err(format!("building the {} must take time", kind.name()));
            }
        }
        Ok(())
    }

    fn validate_combat(&self) -> Result<(), String> {
        let combat = &self.combat;
        if combat.max_rounds == 0 {
            return Err("combat.max_rounds must be at least 1".into());
        }
        if !(0.0..1.0).contains(&combat.damage_variance) {
            return Err("combat.damage_variance must be at least 0 and below 1".into());
        }
        if !(combat.counter_bonus >= 1.0 && combat.counter_bonus.is_finite()) {
            return Err("combat.counter_bonus must be at least 1".into());
        }
        if !(combat.special_multiplier >= 1.0 && combat.special_multiplier.is_finite()) {
            return Err("combat.special_multiplier must be at least 1".into());
        }
        if combat.base_force_size == 0 {
            return Err("combat.base_force_size must be at least 1".into());
        }
        if !is_share(combat.bandit_wounded_share) {
            return Err("combat.bandit_wounded_share must be between 0 and 1".into());
        }
        Ok(())
    }

    fn validate_training_and_healing(&self) -> Result<(), String> {
        let training = &self.training;
        if !(training.level_factor >= 1.0 && training.level_factor.is_finite()) {
            return Err("training.level_factor must be at least 1".into());
        }
        for branch in Branch::ALL {
            let cost = training.base_cost.get(branch);
            if cost.gold + cost.food + cost.oil == 0 {
                return Err(format!("training {branch:?} units must cost something"));
            }
            if *training.base_seconds.get(branch) == 0 {
                return Err(format!("training {branch:?} units must take time"));
            }
        }
        if !is_share(self.healing.cost_fraction) || !is_share(self.healing.time_fraction) {
            return Err("healing fractions must be between 0 and 1".into());
        }
        Ok(())
    }

    fn validate_bandits(&self) -> Result<(), String> {
        let bandits = &self.bandits;
        if bandits.respawn_seconds == 0 {
            return Err("bandits.respawn_seconds must be at least 1".into());
        }
        if bandits.levels.is_empty() || bandits.levels.len() > 255 {
            return Err("bandits.levels needs between 1 and 255 levels".into());
        }
        let start_tiles = crate::state::start_tiles(self);
        for (index, camp) in bandits.camps.iter().enumerate() {
            let size = self.grid.start_size;
            if camp.x >= size || camp.y >= size {
                return Err(format!(
                    "bandit camp {} is outside the start grid",
                    index + 1
                ));
            }
            if camp.level == 0 || usize::from(camp.level) > bandits.levels.len() {
                return Err(format!("bandit camp {} has an undefined level", index + 1));
            }
            let tile = (camp.x, camp.y);
            let shared = bandits.camps[..index]
                .iter()
                .any(|other| (other.x, other.y) == tile);
            if shared || start_tiles.contains(&tile) {
                return Err(format!(
                    "bandit camp {} shares its tile with something else",
                    index + 1
                ));
            }
        }
        if bandits.camps.len() > 255 {
            return Err("there can be at most 255 bandit camps".into());
        }
        for (index, level) in bandits.levels.iter().enumerate() {
            let name = format!("bandits.levels[{}]", index + 1);
            let valid_stack = |stack: &Stack| {
                stack.count > 0 && stack.level >= 1 && stack.level <= self.units.max_level
            };
            if level.force.is_empty() || !level.force.iter().all(valid_stack) {
                return Err(format!(
                    "{name}.force needs stacks with units of an existing level"
                ));
            }
            let loot = &level.loot;
            if [loot.gold, loot.food, loot.oil]
                .iter()
                .any(|amount| amount.min > amount.max)
            {
                return Err(format!(
                    "{name}.loot has a range whose min is above its max"
                ));
            }
            let rare_ok = |drop: &RareDrop| is_share(drop.chance) && drop.min <= drop.max;
            if !is_share(loot.build_tools_chance)
                || !is_share(loot.tech_crate_chance)
                || !rare_ok(&loot.gems)
                || !rare_ok(&loot.pearls)
            {
                return Err(format!(
                    "{name}.loot chances must be between 0 and 1, with min not above max"
                ));
            }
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
    fn a_config_stored_before_buildings_existed_still_loads() {
        let mut json = serde_json::to_value(GameConfig::default()).unwrap();
        json.as_object_mut().unwrap().remove("buildings");
        let config: GameConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config, GameConfig::default());
    }

    #[test]
    fn the_buildings_section_is_validated() {
        type Breaker = (&'static str, fn(&mut GameConfig));
        let breakers: [Breaker; 7] = [
            ("factor", |c| c.buildings.level_factor = 0.5),
            ("no hq levels", |c| c.buildings.hq_levels.clear()),
            ("shrinking grid", |c| {
                c.buildings.hq_levels[1].grid_size = 12
            }),
            ("huge grid", |c| c.buildings.hq_levels[9].grid_size = 65),
            ("empty force", |c| c.buildings.hq_levels[0].force_size = 0),
            ("no footprint", |c| c.buildings.camp.size = 0),
            ("instant building", |c| {
                c.buildings.barracks.base_seconds = 0
            }),
        ];
        for (name, breaker) in breakers {
            let mut config = GameConfig::default();
            breaker(&mut config);
            assert!(config.validate().is_err(), "{name} was accepted");
        }
    }

    #[test]
    fn building_prices_double_with_each_level_and_the_first_needs_no_tools() {
        let buildings = GameConfig::default().buildings;
        let hq = BuildingKind::Hq;
        assert_eq!(buildings.cost(hq, 1).gold, 150);
        assert_eq!(buildings.cost(hq, 3).gold, 600);
        assert_eq!(buildings.seconds(hq, 3), 240);
        assert_eq!(buildings.build_tools(hq, 1), 0);
        assert_eq!(buildings.build_tools(hq, 3), 4);
        assert_eq!(buildings.hq_level(0), None);
        assert_eq!(buildings.hq_level(1).unwrap().grid_size, 14);
        assert_eq!(buildings.hq_level(6).unwrap().grid_size, 24);
        assert_eq!(buildings.hq_level(10).unwrap().grid_size, 24);
    }

    /// Each closure breaks one thing in a valid config.
    #[test]
    fn every_new_section_is_validated() {
        type Breaker = (&'static str, fn(&mut GameConfig));
        let breakers: [Breaker; 16] = [
            ("rounds", |c| c.combat.max_rounds = 0),
            ("variance", |c| c.combat.damage_variance = 1.0),
            ("counter", |c| c.combat.counter_bonus = 0.5),
            ("special", |c| c.combat.special_multiplier = f64::NAN),
            ("force size", |c| c.combat.base_force_size = 0),
            ("wounded share", |c| c.combat.bandit_wounded_share = 1.5),
            ("level factor", |c| c.training.level_factor = 0.0),
            ("free unit", |c| c.training.base_cost.navy = Cost::default()),
            ("instant unit", |c| c.training.base_seconds.air = 0),
            ("heal cost", |c| c.healing.cost_fraction = -0.1),
            ("respawn", |c| c.bandits.respawn_seconds = 0),
            ("camp off grid", |c| c.bandits.camps[0].x = 12),
            ("camp on a soldier", |c| {
                (c.bandits.camps[0].x, c.bandits.camps[0].y) = (5, 5)
            }),
            ("camp level", |c| c.bandits.camps[5].level = 11),
            ("loot range", |c| c.bandits.levels[0].loot.gold.min = 1_000),
            ("xp table", |c| c.progression.level_xp[3] = 1),
        ];
        for (name, break_it) in breakers {
            let mut config = GameConfig::default();
            break_it(&mut config);
            assert!(config.validate().is_err(), "{name} was accepted");
        }
    }

    #[test]
    fn two_camps_cannot_share_a_tile_and_forces_need_units() {
        let mut config = GameConfig::default();
        config.bandits.camps[1] = config.bandits.camps[0];
        assert!(config.validate().is_err());

        let mut config = GameConfig::default();
        config.bandits.levels[2].force.clear();
        assert!(config.validate().is_err());

        let mut config = GameConfig::default();
        config.bandits.levels[2].loot.gems.chance = 2.0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn costs_double_per_level_and_healing_takes_a_share() {
        let config = GameConfig::default();
        assert_eq!(
            config.training.cost(Branch::Army, 3),
            Cost {
                gold: 200,
                food: 200,
                oil: 0
            }
        );
        assert_eq!(config.training.seconds(Branch::Army, 3), 240.0);
        assert_eq!(
            config.healing.cost(&config.training, Branch::Army, 3),
            Cost {
                gold: 50,
                food: 50,
                oil: 0
            }
        );
        assert_eq!(
            config.healing.seconds(&config.training, Branch::Army, 3),
            60
        );
    }

    #[test]
    fn player_level_follows_the_xp_table() {
        let progression = GameConfig::default().progression;
        assert_eq!(progression.level(0), 1);
        assert_eq!(progression.level(29), 1);
        assert_eq!(progression.level(30), 2);
        assert_eq!(progression.level(210), 4);
        assert_eq!(progression.level(u64::MAX), 20);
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
