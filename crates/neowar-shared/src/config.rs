//! The game's tunable numbers. The server stores versions of this document;
//! the rules read it and never hard-code a number of their own.

use std::collections::BTreeMap;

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
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PerBranch<T> {
    pub army: T,
    pub navy: T,
    pub air: T,
}

impl<T> PerBranch<T> {
    pub fn from_fn(value: impl Fn(Branch) -> T) -> Self {
        Self {
            army: value(Branch::Army),
            navy: value(Branch::Navy),
            air: value(Branch::Air),
        }
    }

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
    #[serde(default)]
    pub tech: TechConfig,
    #[serde(default)]
    pub special: SpecialConfig,
    #[serde(default)]
    pub heroes: HeroConfig,
    /// Absent in configs stored before the world map existed.
    #[serde(default)]
    pub world: WorldConfig,
    /// Absent in configs stored before raids existed.
    #[serde(default)]
    pub pvp: PvpConfig,
    /// The guest sandbox. Absent in configs stored before it existed.
    #[serde(default)]
    pub sandbox: SandboxConfig,
    /// Which set of default numbers this config started from. A server
    /// whose stored config is behind the build's own stores the build's
    /// defaults as a new version. 0 in configs stored before this existed.
    #[serde(default)]
    pub balance: u32,
}

/// The number of the default balance in this build. Raise it when the
/// defaults change and every server should take them.
pub const BALANCE: u32 = 7;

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
    /// How many units of one branch can be ordered at a time: those in
    /// training and those waiting for a place. A branch with more places
    /// than this still fills every place.
    #[serde(default = "default_training_queue")]
    pub queue: u8,
}

fn default_training_queue() -> u8 {
    5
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
    /// Extra capacity for each level of the pool's building (Hospital or
    /// Repair Center).
    #[serde(default = "default_capacity_per_level")]
    pub capacity_per_level: u16,
    /// Each level of the pool's building makes healing this much faster
    /// (0.1 is 10%).
    #[serde(default = "default_speed_per_level")]
    pub speed_per_level: f64,
}

fn default_capacity_per_level() -> u16 {
    10
}

fn default_speed_per_level() -> f64 {
    0.1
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

    /// Seconds to heal a unit when the pool's building has `building_level`.
    pub fn seconds(
        &self,
        training: &TrainingConfig,
        branch: Branch,
        level: u8,
        building_level: u8,
    ) -> i64 {
        let speed = 1.0 + self.speed_per_level * f64::from(building_level);
        (training.seconds(branch, level) * self.time_fraction / speed).ceil() as i64
    }

    pub fn capacity(&self, building_level: u8) -> usize {
        usize::from(self.base_capacity)
            + usize::from(self.capacity_per_level) * usize::from(building_level)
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
    /// Absent in configs stored before the stronghold existed.
    #[serde(default)]
    pub stronghold: StrongholdConfig,
}

/// The bandit stronghold every island has. It is beaten stage by stage,
/// without end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrongholdConfig {
    /// The player level from which it can be attacked.
    pub player_level: u32,
    /// Who defends it, at every stage.
    pub force: Vec<Stack>,
    /// Attack and hit points are multiplied by this for each stage beaten.
    pub growth: f64,
    /// Paid once for each stage.
    pub gems: u64,
    pub pearls: u64,
}

impl StrongholdConfig {
    /// What the defenders gain once `beaten` stages have fallen.
    pub fn bonus(&self, beaten: u32) -> f64 {
        self.growth.powf(f64::from(beaten)) - 1.0
    }
}

impl Default for StrongholdConfig {
    fn default() -> Self {
        let stack = |branch, count| Stack {
            branch,
            level: 12,
            special: false,
            count,
        };
        Self {
            player_level: 20,
            force: vec![
                stack(Branch::Army, 10),
                stack(Branch::Navy, 9),
                stack(Branch::Air, 9),
            ],
            growth: 1.1,
            gems: 10,
            pearls: 10,
        }
    }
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
    /// Build tools and tech crates given with every victory.
    #[serde(default)]
    pub build_tools: Amount,
    #[serde(default)]
    pub tech_crates: Amount,
    /// Chance of one build tool more (0 never, 1 always).
    pub build_tools_chance: f64,
    /// Chance of one tech crate more.
    pub tech_crate_chance: f64,
    pub gems: RareDrop,
    pub pearls: RareDrop,
}

/// A random amount from `min` to `max`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingKind {
    Hq,
    Camp,
    Barracks,
    Shipyard,
    Dock,
    Airfield,
    Hangar,
    Hospital,
    RepairCenter,
    TechCenter,
    CommandCenter,
    CommunicationCenter,
    SpecialForceCenter,
    Mint,
}

impl BuildingKind {
    pub const ALL: [BuildingKind; 14] = [
        BuildingKind::Hq,
        BuildingKind::Camp,
        BuildingKind::Barracks,
        BuildingKind::Shipyard,
        BuildingKind::Dock,
        BuildingKind::Airfield,
        BuildingKind::Hangar,
        BuildingKind::Hospital,
        BuildingKind::RepairCenter,
        BuildingKind::TechCenter,
        BuildingKind::CommandCenter,
        BuildingKind::CommunicationCenter,
        BuildingKind::SpecialForceCenter,
        BuildingKind::Mint,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BuildingKind::Hq => "HQ",
            BuildingKind::Camp => "Camp",
            BuildingKind::Barracks => "Barracks",
            BuildingKind::Shipyard => "Shipyard",
            BuildingKind::Dock => "Dock",
            BuildingKind::Airfield => "Airfield",
            BuildingKind::Hangar => "Hangar",
            BuildingKind::Hospital => "Hospital",
            BuildingKind::RepairCenter => "Repair Center",
            BuildingKind::TechCenter => "Tech Center",
            BuildingKind::CommandCenter => "Command Center",
            BuildingKind::CommunicationCenter => "Communication Center",
            BuildingKind::SpecialForceCenter => "Special Force Center",
            BuildingKind::Mint => "Mint",
        }
    }

    /// The building whose level raises the level cap of `branch`.
    pub fn cap_of(branch: Branch) -> BuildingKind {
        match branch {
            Branch::Army => BuildingKind::Camp,
            Branch::Navy => BuildingKind::Shipyard,
            Branch::Air => BuildingKind::Airfield,
        }
    }

    /// The building that trains units of `branch`. The HQ level sets how
    /// many of these a player may have; every other building is single.
    pub fn capacity_of(branch: Branch) -> BuildingKind {
        match branch {
            Branch::Army => BuildingKind::Barracks,
            Branch::Navy => BuildingKind::Dock,
            Branch::Air => BuildingKind::Hangar,
        }
    }

    /// The branch this building trains, if it is a training building.
    pub fn trains(self) -> Option<Branch> {
        Branch::ALL
            .into_iter()
            .find(|branch| BuildingKind::capacity_of(*branch) == self)
    }

    /// Whether one order can raise this building several levels: the
    /// training buildings and the Mint.
    pub fn upgrades_at_once(self) -> bool {
        self.trains().is_some() || self == BuildingKind::Mint
    }

    /// The building that holds and heals the wounded of `branch`.
    pub fn heals(branch: Branch) -> BuildingKind {
        match branch {
            Branch::Army => BuildingKind::Hospital,
            Branch::Navy | Branch::Air => BuildingKind::RepairCenter,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildingsConfig {
    /// Cost and time are multiplied by this for each level above 1.
    pub level_factor: f64,
    /// What each HQ level gives; first entry for level 1. Its length is the
    /// highest HQ level.
    pub hq_levels: Vec<HqLevel>,
    /// One entry for every kind of building. A stored config from before a
    /// kind existed gets that kind's default entry when it is read.
    #[serde(deserialize_with = "specs_with_new_kinds")]
    pub specs: BTreeMap<BuildingKind, BuildingSpec>,
    /// Gold the Mint makes each second, for each of its levels. A part of
    /// a coin is kept until it is whole (0.25 is a coin every four seconds
    /// at level 1, and one a second at level 4).
    pub mint_gold_per_second: f64,
}

fn specs_with_new_kinds<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<BuildingKind, BuildingSpec>, D::Error> {
    let mut specs = BTreeMap::<BuildingKind, BuildingSpec>::deserialize(deserializer)?;
    // Only kinds added since M4: a config that leaves out an older one is
    // still refused.
    let defaults = BuildingsConfig::default().specs;
    specs
        .entry(BuildingKind::Mint)
        .or_insert(defaults[&BuildingKind::Mint]);
    Ok(specs)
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
    /// A valid config has a spec for every kind.
    pub fn spec(&self, kind: BuildingKind) -> &BuildingSpec {
        &self.specs[&kind]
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
            // (kind, size, gold, oil, build tools, seconds)
            specs: [
                (BuildingKind::Hq, 2, 150, 40, 2, 60),
                (BuildingKind::Camp, 2, 100, 20, 1, 45),
                (BuildingKind::Barracks, 1, 80, 20, 1, 30),
                (BuildingKind::Shipyard, 2, 200, 80, 1, 60),
                (BuildingKind::Dock, 1, 150, 60, 1, 45),
                (BuildingKind::Airfield, 2, 300, 120, 1, 75),
                (BuildingKind::Hangar, 1, 200, 100, 1, 60),
                (BuildingKind::Hospital, 2, 150, 40, 1, 45),
                (BuildingKind::RepairCenter, 2, 200, 80, 1, 60),
                (BuildingKind::TechCenter, 2, 250, 100, 1, 60),
                (BuildingKind::CommandCenter, 2, 200, 60, 1, 60),
                (BuildingKind::CommunicationCenter, 1, 150, 60, 1, 45),
                (BuildingKind::SpecialForceCenter, 2, 400, 150, 2, 90),
                (BuildingKind::Mint, 1, 200, 40, 1, 60),
            ]
            .into_iter()
            .map(|(kind, size, gold, oil, build_tools, base_seconds)| {
                // Builders eat: half as much food as gold.
                let base_cost = Cost {
                    gold,
                    food: gold / 2,
                    oil,
                };
                let spec = BuildingSpec {
                    size,
                    base_cost,
                    build_tools,
                    base_seconds,
                };
                (kind, spec)
            })
            .collect(),
            mint_gold_per_second: 0.25,
        }
    }
}

// --- Tech tree -------------------------------------------------------------------

/// A unit stat that research and heroes can raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    Attack,
    Hp,
    TrainingSpeed,
    /// How fast a march of this branch moves on the world map.
    MarchSpeed,
}

impl Stat {
    pub fn name(self) -> &'static str {
        match self {
            Stat::Attack => "attack",
            Stat::Hp => "hit points",
            Stat::TrainingSpeed => "training speed",
            Stat::MarchSpeed => "march speed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechConfig {
    /// Cost and time of an upgrade node are multiplied by this for each
    /// level above 1.
    pub level_factor: f64,
    /// A node may only require nodes listed before it.
    pub nodes: Vec<TechNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechNode {
    /// Stable key; players' research is stored under it.
    pub id: String,
    pub name: String,
    /// Nodes that must be researched first.
    pub requires: Vec<String>,
    /// The HQ level needed to start it. Any research needs an HQ.
    pub hq_level: u8,
    pub effect: TechEffect,
    /// Cost of the first level.
    pub cost: Cost,
    /// Tech crates for one level: this many times the level researched.
    pub tech_crates: u64,
    /// Gems and pearls for one level: this many times the level researched.
    #[serde(default)]
    pub gems: u64,
    #[serde(default)]
    pub pearls: u64,
    /// Seconds for the first level.
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TechEffect {
    /// Researched once. These buildings cannot be built before it.
    Unlock { buildings: Vec<BuildingKind> },
    /// Researched level by level, never above the Tech Center's level.
    /// Each level adds `per_level` (0.05 is 5%) to one stat of one branch.
    Upgrade {
        branch: Branch,
        stat: Stat,
        per_level: f64,
        max_level: u8,
    },
}

impl TechNode {
    pub fn max_level(&self) -> u8 {
        match self.effect {
            TechEffect::Unlock { .. } => 1,
            TechEffect::Upgrade { max_level, .. } => max_level,
        }
    }
}

impl TechConfig {
    pub fn node(&self, id: &str) -> Option<&TechNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// The nodes that unlock `kind`. A building no node names is free to build.
    pub fn unlocks(&self, kind: BuildingKind) -> impl Iterator<Item = &TechNode> {
        self.nodes.iter().filter(move |node| {
            matches!(&node.effect, TechEffect::Unlock { buildings } if buildings.contains(&kind))
        })
    }

    fn scale(&self, level: u8) -> f64 {
        self.level_factor.powi(i32::from(level) - 1)
    }

    /// The price of researching `node` up to `level`.
    pub fn cost(&self, node: &TechNode, level: u8) -> Cost {
        let scaled = |amount: u64| (amount as f64 * self.scale(level)).round() as u64;
        Cost {
            gold: scaled(node.cost.gold),
            food: scaled(node.cost.food),
            oil: scaled(node.cost.oil),
        }
    }

    pub fn tech_crates(&self, node: &TechNode, level: u8) -> u64 {
        node.tech_crates * u64::from(level)
    }

    pub fn gems(&self, node: &TechNode, level: u8) -> u64 {
        node.gems * u64::from(level)
    }

    pub fn pearls(&self, node: &TechNode, level: u8) -> u64 {
        node.pearls * u64::from(level)
    }

    pub fn seconds(&self, node: &TechNode, level: u8) -> i64 {
        (f64::from(node.seconds) * self.scale(level)).ceil() as i64
    }
}

impl Default for TechConfig {
    fn default() -> Self {
        use BuildingKind as B;
        // (id, name, requires, HQ level, buildings, gold, oil, seconds)
        type Unlock<'a> = (&'a str, &'a str, &'a [&'a str], u8, &'a [B], u64, u64, u32);
        let unlocks: [Unlock; 9] = [
            ("army", "Army", &[], 1, &[B::Camp, B::Barracks], 100, 20, 30),
            (
                "command",
                "Command",
                &[],
                1,
                &[B::CommandCenter],
                150,
                40,
                45,
            ),
            (
                "medicine",
                "Field Medicine",
                &["army"],
                1,
                &[B::Hospital],
                150,
                40,
                45,
            ),
            (
                "navy",
                "Navy",
                &["army"],
                2,
                &[B::Shipyard, B::Dock],
                300,
                120,
                90,
            ),
            (
                "signals",
                "Signals",
                &["command"],
                2,
                &[B::CommunicationCenter],
                200,
                80,
                60,
            ),
            (
                "engineering",
                "Engineering",
                &["medicine"],
                2,
                &[B::TechCenter],
                300,
                120,
                90,
            ),
            (
                "repairs",
                "Repairs",
                &["navy"],
                2,
                &[B::RepairCenter],
                300,
                120,
                90,
            ),
            (
                "air",
                "Air Force",
                &["repairs"],
                3,
                &[B::Airfield, B::Hangar],
                500,
                250,
                120,
            ),
            (
                "special_forces",
                "Special Forces",
                &["engineering"],
                3,
                &[B::SpecialForceCenter],
                600,
                250,
                120,
            ),
        ];
        let mut nodes: Vec<TechNode> = unlocks
            .into_iter()
            .map(
                |(id, name, requires, hq_level, buildings, gold, oil, seconds)| TechNode {
                    id: id.into(),
                    name: name.into(),
                    requires: names(requires),
                    hq_level,
                    effect: TechEffect::Unlock {
                        buildings: buildings.to_vec(),
                    },
                    cost: Cost {
                        gold,
                        food: gold / 2,
                        oil,
                    },
                    tech_crates: 0,
                    gems: 0,
                    pearls: 0,
                    seconds,
                },
            )
            .collect();
        // Three upgrades per branch, each behind the Tech Center and the
        // branch's own unlock.
        for (branch, key, title) in [
            (Branch::Army, "army", "Army"),
            (Branch::Navy, "navy", "Navy"),
            (Branch::Air, "air", "Air Force"),
        ] {
            for (stat, suffix, word) in [
                (Stat::Attack, "attack", "Weapons"),
                (Stat::Hp, "hp", "Armour"),
                (Stat::TrainingSpeed, "training", "Drill"),
                (Stat::MarchSpeed, "march", "Logistics"),
            ] {
                nodes.push(TechNode {
                    id: format!("{key}_{suffix}"),
                    name: format!("{title} {word}"),
                    requires: names(&["engineering", key]),
                    hq_level: 1,
                    effect: TechEffect::Upgrade {
                        branch,
                        stat,
                        per_level: 0.05,
                        max_level: 10,
                    },
                    cost: Cost {
                        gold: 200,
                        food: 100,
                        oil: 0,
                    },
                    tech_crates: 1,
                    gems: 0,
                    pearls: 0,
                    seconds: 60,
                });
            }
        }
        // Special weapons: what gems and pearls are for once the heroes are
        // hired. A little more attack for each branch, on top of Weapons.
        // Few levels, as only one research runs at a time.
        for (branch, key, title) in [
            (Branch::Army, "army", "Army"),
            (Branch::Navy, "navy", "Navy"),
            (Branch::Air, "air", "Air Force"),
        ] {
            nodes.push(TechNode {
                id: format!("{key}_special_weapons"),
                name: format!("{title} Special Weapons"),
                requires: names(&["special_forces", key]),
                hq_level: 1,
                effect: TechEffect::Upgrade {
                    branch,
                    stat: Stat::Attack,
                    per_level: 0.04,
                    max_level: 5,
                },
                cost: Cost {
                    gold: 2_000,
                    food: 1_000,
                    oil: 1_000,
                },
                tech_crates: 0,
                gems: 20,
                pearls: 20,
                seconds: 300,
            });
        }
        Self {
            // An upgrade level always adds the same share, so its price
            // rises more gently than a building's.
            level_factor: 1.6,
            nodes,
        }
    }
}

// --- Special forces and heroes -------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecialConfig {
    /// Cost of converting a level-1 unit.
    pub base_cost: Cost,
    /// Gems and pearls for a conversion: this many times the unit's level.
    pub gems: u64,
    pub pearls: u64,
    /// The basic cost is multiplied by this for each unit level above 1.
    pub level_factor: f64,
    /// Each level of the Special Force Center allows units this many
    /// levels higher to be converted.
    pub levels_per_center_level: u8,
}

impl SpecialConfig {
    pub fn cost(&self, level: u8) -> Cost {
        let scale = self.level_factor.powi(i32::from(level) - 1);
        let scaled = |amount: u64| (amount as f64 * scale).round() as u64;
        Cost {
            gold: scaled(self.base_cost.gold),
            food: scaled(self.base_cost.food),
            oil: scaled(self.base_cost.oil),
        }
    }
}

impl Default for SpecialConfig {
    fn default() -> Self {
        Self {
            base_cost: Cost {
                gold: 200,
                food: 200,
                oil: 100,
            },
            gems: 1,
            pearls: 1,
            level_factor: 2.0,
            levels_per_center_level: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeroConfig {
    /// Total hero XP needed to reach level 2, level 3, and so on.
    pub level_xp: Vec<u64>,
    /// Each hero level above 1 adds this share to the hero's bonuses
    /// (0.1 makes a level-3 hero 20% better than at level 1).
    pub bonus_per_level: f64,
    pub templates: Vec<HeroTemplate>,
}

/// A hero that can be hired. Bonuses are shares (0.1 is 10%) and apply to
/// units of the hero's branch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeroTemplate {
    /// Stable key; a player's hero is stored under it.
    pub id: String,
    pub name: String,
    pub branch: Branch,
    pub attack: f64,
    pub hp: f64,
    pub training_speed: f64,
    /// Applies to a march this hero leads.
    #[serde(default)]
    pub march_speed: f64,
    pub gold: u64,
    pub gems: u64,
}

impl HeroTemplate {
    pub fn bonus(&self, stat: Stat) -> f64 {
        match stat {
            Stat::Attack => self.attack,
            Stat::Hp => self.hp,
            Stat::TrainingSpeed => self.training_speed,
            Stat::MarchSpeed => self.march_speed,
        }
    }
}

impl HeroConfig {
    pub fn template(&self, id: &str) -> Option<&HeroTemplate> {
        self.templates.iter().find(|template| template.id == id)
    }

    /// The hero level that `xp` amounts to. Levels start at 1.
    pub fn level(&self, xp: u64) -> u32 {
        1 + self.level_xp.iter().filter(|needed| xp >= **needed).count() as u32
    }

    /// What a hero's bonuses are multiplied by at this much XP.
    pub fn growth(&self, xp: u64) -> f64 {
        1.0 + self.bonus_per_level * f64::from(self.level(xp) - 1)
    }
}

impl Default for HeroConfig {
    fn default() -> Self {
        // (id, name, branch, attack, hit points, training speed)
        let templates = [
            ("sergeant", "Sergeant Stone", Branch::Army, 0.10, 0.05, 0.0),
            (
                "quartermaster",
                "Quartermaster Hale",
                Branch::Army,
                0.0,
                0.05,
                0.20,
            ),
            ("admiral", "Admiral Reyes", Branch::Navy, 0.10, 0.10, 0.0),
            ("ace", "Ace Novak", Branch::Air, 0.15, 0.0, 0.05),
        ];
        Self {
            level_xp: vec![50, 150, 300, 500, 800, 1_200, 1_700, 2_300, 3_000],
            bonus_per_level: 0.1,
            templates: templates
                .into_iter()
                .map(
                    |(id, name, branch, attack, hp, training_speed)| HeroTemplate {
                        id: id.into(),
                        name: name.into(),
                        branch,
                        attack,
                        hp,
                        training_speed,
                        march_speed: if id == "admiral" { 0.10 } else { 0.0 },
                        gold: 500,
                        gems: 25,
                    },
                )
                .collect(),
        }
    }
}

/// What a resource node on the world map gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Gold,
    Food,
    Oil,
    Gems,
    Pearls,
}

impl NodeKind {
    pub const ALL: [NodeKind; 5] = [
        NodeKind::Gold,
        NodeKind::Food,
        NodeKind::Oil,
        NodeKind::Gems,
        NodeKind::Pearls,
    ];

    /// The key this kind is stored under.
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Gold => "gold",
            NodeKind::Food => "food",
            NodeKind::Oil => "oil",
            NodeKind::Gems => "gems",
            NodeKind::Pearls => "pearls",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    pub fn name(self) -> &'static str {
        match self {
            NodeKind::Gold => "Gold",
            NodeKind::Food => "Food",
            NodeKind::Oil => "Oil",
            NodeKind::Gems => "Gems",
            NodeKind::Pearls => "Pearls",
        }
    }
}

/// One kind of resource node the server keeps on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeSpec {
    pub kind: NodeKind,
    /// How many of these the server keeps on the map.
    pub count: u32,
    /// What a new node holds.
    pub amount: Amount,
    /// How much a march gathers from it in an hour.
    pub per_hour: u64,
}

/// The shared map: its size, what a player sees of it, how marches move on
/// it, and what the server keeps on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldConfig {
    /// Side of the square map, in cells.
    pub size: u16,
    /// A new island is at least this many cells from every other island.
    pub island_spacing: u16,
    /// A new island is at most this many cells from some other island, so
    /// that players find each other. 0 puts it anywhere on the map.
    #[serde(default = "default_neighbour_within")]
    pub neighbour_within: u16,
    /// How far a player sees from their island, in cells.
    pub vision_radius: u16,
    /// Added to the vision radius for each Communication Center level.
    pub vision_per_level: u16,
    /// How far a player sees around each of their own marches.
    pub march_vision: u16,
    /// Cells a march covers in an hour. A force moves at the speed of its
    /// slowest branch.
    pub march_speed: PerBranch<f64>,
    /// Marches a player may have out at once, by HQ level: first entry for
    /// HQ level 1, the last one for every level above the list. None
    /// without an HQ.
    pub march_slots: Vec<u8>,
    /// How many pirate camps the server keeps on the map.
    pub pirate_camps: u32,
    /// What a pirate camp of each level holds and gives; first entry for
    /// level 1.
    pub pirates: Vec<BanditLevel>,
    /// Share of the units lost to pirates that are wounded, not dead.
    pub pirate_wounded_share: f64,
    pub nodes: Vec<NodeSpec>,
    /// What one unit carries home from a node: this much for each of its
    /// levels.
    pub carry_per_level: u64,
    /// Every this many minutes each gold, food and oil node that nobody is
    /// gathering from is filled up again. 0 never refills.
    #[serde(default = "default_node_refresh_minutes")]
    pub node_refresh_minutes: u32,
    /// Every island has at least this many nodes of each kind that refills
    /// within its `vision_radius`: the server adds what is missing. 0 leaves
    /// it to chance.
    #[serde(default = "default_fields_near_island")]
    pub fields_near_island: u32,
    /// Every island has at least this many pirate camps within its
    /// `vision_radius`: every `pirate_refresh_minutes` the server adds what
    /// is missing. 0 leaves it to chance.
    #[serde(default = "default_pirates_near_island")]
    pub pirates_near_island: u32,
    /// How often the pirate camps near the islands are made up to
    /// `pirates_near_island`. 0 never does.
    #[serde(default = "default_pirate_refresh_minutes")]
    pub pirate_refresh_minutes: u32,
}

fn default_fields_near_island() -> u32 {
    2
}

fn default_pirates_near_island() -> u32 {
    1
}

fn default_neighbour_within() -> u16 {
    16
}

fn default_pirate_refresh_minutes() -> u32 {
    60
}

fn default_node_refresh_minutes() -> u32 {
    15
}

impl WorldConfig {
    /// How many marches a player with this HQ level may have out at once.
    pub fn march_slots(&self, hq_level: u8) -> usize {
        let Some(index) = usize::from(hq_level).checked_sub(1) else {
            return 0;
        };
        let slots = self.march_slots.get(index).or(self.march_slots.last());
        usize::from(slots.copied().unwrap_or(0))
    }

    pub fn pirate_level(&self, level: u8) -> Option<&BanditLevel> {
        self.pirates.get(usize::from(level).checked_sub(1)?)
    }

    pub fn node(&self, kind: NodeKind) -> Option<&NodeSpec> {
        self.nodes.iter().find(|node| node.kind == kind)
    }

    /// Whether a node of `kind` is filled up again every
    /// `node_refresh_minutes`. Such a node stays on the map when it is
    /// emptied; any other is gone and a new one appears elsewhere.
    pub fn refills(&self, kind: NodeKind) -> bool {
        self.node_refresh_minutes > 0
            && matches!(kind, NodeKind::Gold | NodeKind::Food | NodeKind::Oil)
    }
}

/// Raids between players, and the shields that stop them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PvpConfig {
    /// The share of the defender's gold, food and oil a winning raid takes,
    /// before the limit of what the raiders can carry.
    pub loot_share: f64,
    /// Of the units each side loses, the share that is wounded, not dead.
    pub attacker_wounded_share: f64,
    pub defender_wounded_share: f64,
    /// A new island cannot be raided for this long.
    pub peace_shield_hours: u32,
    /// An island that lost a defence cannot be raided for this long.
    pub defeat_shield_hours: u32,
}

impl Default for PvpConfig {
    fn default() -> Self {
        Self {
            loot_share: 0.2,
            attacker_wounded_share: 0.5,
            defender_wounded_share: 0.7,
            peace_shield_hours: 48,
            defeat_shield_hours: 8,
        }
    }
}

/// The guest sandbox: a second world, apart from the real one, where
/// visitors without an account play against computer players.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SandboxConfig {
    /// How long a guest plays before the game starts again from nothing.
    pub guest_minutes: u32,
    /// How many guests may play at once. 0 closes the sandbox.
    pub max_guests: u32,
    /// How many computer players live in the sandbox.
    pub npc_players: u32,
    /// A computer player's island starts again from nothing this often.
    pub npc_reset_minutes: u32,
    /// A computer player leaves a guest alone for this long after the
    /// guest started.
    pub npc_raid_after_minutes: u32,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            guest_minutes: 15,
            max_guests: 20,
            npc_players: 8,
            npc_reset_minutes: 60,
            npc_raid_after_minutes: 5,
        }
    }
}

impl Default for WorldConfig {
    fn default() -> Self {
        let node = |kind, count, min, max, per_hour| NodeSpec {
            kind,
            count,
            amount: Amount { min, max },
            per_hour,
        };
        let stack = |branch, level, count| Stack {
            branch,
            level,
            special: false,
            count,
        };
        Self {
            size: 256,
            island_spacing: 6,
            neighbour_within: default_neighbour_within(),
            vision_radius: 8,
            vision_per_level: 4,
            march_vision: 2,
            march_speed: PerBranch {
                army: 600.0,
                navy: 900.0,
                air: 1800.0,
            },
            march_slots: vec![1, 1, 2, 2, 3, 3, 3, 4],
            pirate_camps: 1000,
            pirates: (1..=10u8)
                .map(|level| {
                    let force = vec![
                        stack(Branch::Navy, level, 2 + u32::from(level)),
                        stack(Branch::Army, level, 1 + u32::from(level)),
                    ];
                    // Pirates are a march away: half as much again, and
                    // the rare drops of a camp three levels higher.
                    camp_level(force, 40 * u64::from(level), level + 3, 1.5)
                })
                .chain((11..=14u8).map(|level| {
                    let force = vec![
                        stack(Branch::Navy, level, 2 + u32::from(level)),
                        stack(Branch::Army, level, 1 + u32::from(level)),
                    ];
                    let richness = 1.5 * late_richness(&force, 1_177_600, level);
                    camp_level(force, 40 * u64::from(level), level + 3, richness)
                }))
                .collect(),
            pirate_wounded_share: 0.7,
            nodes: vec![
                node(NodeKind::Gold, 400, 4000, 12000, 14400),
                node(NodeKind::Food, 400, 4000, 12000, 14400),
                node(NodeKind::Oil, 400, 4000, 12000, 14400),
                node(NodeKind::Gems, 30, 10, 30, 60),
                node(NodeKind::Pearls, 30, 10, 30, 60),
            ],
            carry_per_level: 400,
            node_refresh_minutes: default_node_refresh_minutes(),
            fields_near_island: default_fields_near_island(),
            pirates_near_island: default_pirates_near_island(),
            pirate_refresh_minutes: default_pirate_refresh_minutes(),
        }
    }
}

/// What it costs to train a level-1 unit, and how long it takes.
fn default_training() -> TrainingConfig {
    TrainingConfig {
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
        queue: default_training_queue(),
    }
}

/// A camp whose loot follows what its force would cost to train: about a
/// quarter of that in gold, a quarter in food and an eighth in oil, times
/// `richness`. Every victory gives some of everything; what differs is how
/// much. The rarer a thing, the less of it and the slower its most rises
/// with `tier`: build tools, tech crates, gems, then pearls.
fn camp_level(force: Vec<Stack>, xp: u64, tier: u8, richness: f64) -> BanditLevel {
    let training = default_training();
    let worth: u64 = force
        .iter()
        .map(|stack| {
            let cost = training.cost(stack.branch, stack.level);
            (cost.gold + cost.food + cost.oil) * u64::from(stack.count)
        })
        .sum();
    let share = |percent: f64| (worth as f64 * richness * percent / 100.0).round() as u64;
    let range = |min, max| Amount {
        min: share(min),
        max: share(max),
    };
    let few = |every: u8| Amount {
        min: 1,
        max: 1 + u64::from(tier / every),
    };
    let always = |amount: Amount| RareDrop {
        chance: 1.0,
        min: amount.min,
        max: amount.max,
    };
    BanditLevel {
        force,
        xp,
        loot: LootTable {
            gold: range(20.0, 30.0),
            food: range(20.0, 30.0),
            oil: range(10.0, 15.0),
            build_tools: few(2),
            tech_crates: few(3),
            build_tools_chance: 0.0,
            tech_crate_chance: 0.0,
            gems: always(few(4)),
            pearls: always(few(5)),
        },
    }
}

/// What a camp above level 10 is worth for its loot, as a share of what
/// its force costs to train. Forces there double from level to level, and
/// loot that did the same would pay for the whole game in a few fights:
/// it grows by a fifth a level instead, from `tenth`, what the camp of
/// level 10 is worth.
fn late_richness(force: &[Stack], tenth: u64, level: u8) -> f64 {
    let training = default_training();
    let worth: u64 = force
        .iter()
        .map(|stack| {
            let cost = training.cost(stack.branch, stack.level);
            (cost.gold + cost.food + cost.oil) * u64::from(stack.count)
        })
        .sum();
    tenth as f64 * 1.2f64.powi(i32::from(level) - 10) / worth as f64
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
            training: default_training(),
            healing: HealingConfig {
                cost_fraction: 0.25,
                time_fraction: 0.25,
                base_capacity: 10,
                capacity_per_level: default_capacity_per_level(),
                speed_per_level: default_speed_per_level(),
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
                    // From here a camp is a match for a player of its level.
                    (11, 5, 6),
                    (12, 6, 6),
                    (13, 7, 6),
                    (14, 8, 6),
                    (15, 9, 7),
                    (16, 10, 8),
                    (17, 11, 9),
                    (18, 11, 12),
                    (19, 12, 11),
                    (20, 12, 14),
                ]
                .into_iter()
                .map(|(level, unit_level, count): (u8, u8, u32)| {
                    let force = vec![Stack {
                        branch: Branch::Army,
                        level: unit_level,
                        special: false,
                        count,
                    }];
                    let richness = match level {
                        ..=10 => 1.0,
                        _ => late_richness(&force, 4_800, level),
                    };
                    camp_level(force, 10 * u64::from(level), level, richness)
                })
                .collect(),
                stronghold: StrongholdConfig::default(),
            },
            progression: ProgressionConfig {
                // The first levels come in a sitting; the last take days,
                // so the HQ's ten levels spread over about a month of play.
                level_xp: vec![
                    30, 80, 160, 300, 500, 800, 1_300, 2_000, 3_000, 4_500, 6_500, 9_000, 12_500,
                    17_000, 23_000, 31_000, 41_000, 54_000, 70_000,
                ],
            },
            buildings: BuildingsConfig::default(),
            tech: TechConfig::default(),
            special: SpecialConfig::default(),
            heroes: HeroConfig::default(),
            world: WorldConfig::default(),
            pvp: PvpConfig::default(),
            sandbox: SandboxConfig::default(),
            balance: BALANCE,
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
        if !(0.0..=1_000_000.0).contains(&buildings.mint_gold_per_second) {
            return Err("buildings.mint_gold_per_second must be between 0 and 1,000,000".into());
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
            let Some(spec) = buildings.specs.get(&kind) else {
                return Err(format!(
                    "buildings.specs has no entry for the {}",
                    kind.name()
                ));
            };
            if spec.size == 0 || spec.size > self.grid.start_size {
                return Err(format!("the {} must fit on the start grid", kind.name()));
            }
            if spec.base_seconds == 0 {
                return Err(format!("building the {} must take time", kind.name()));
            }
        }
        self.validate_tech()?;
        self.validate_special_and_heroes()?;
        self.validate_world()?;
        self.validate_pvp()
    }

    fn validate_tech(&self) -> Result<(), String> {
        let tech = &self.tech;
        if !(tech.level_factor >= 1.0 && tech.level_factor.is_finite()) {
            return Err("tech.level_factor must be at least 1".into());
        }
        for (index, node) in tech.nodes.iter().enumerate() {
            let earlier = &tech.nodes[..index];
            if node.id.trim().is_empty() || earlier.iter().any(|other| other.id == node.id) {
                return Err(format!("tech node {} needs an id of its own", index + 1));
            }
            let name = &node.id;
            if node.name.trim().is_empty() {
                return Err(format!("tech node {name} needs a name"));
            }
            let known = |id: &String| earlier.iter().any(|other| other.id == *id);
            if !node.requires.iter().all(known) {
                return Err(format!(
                    "tech node {name} may only require nodes listed before it"
                ));
            }
            if node.seconds == 0 {
                return Err(format!("tech node {name} must take time"));
            }
            if let TechEffect::Upgrade {
                per_level,
                max_level,
                ..
            } = node.effect
                && !(max_level >= 1 && per_level > 0.0 && per_level.is_finite())
            {
                return Err(format!(
                    "tech node {name} needs a max_level of at least 1 and a per_level above 0"
                ));
            }
        }
        Ok(())
    }

    fn validate_special_and_heroes(&self) -> Result<(), String> {
        let special = &self.special;
        if !(special.level_factor >= 1.0 && special.level_factor.is_finite()) {
            return Err("special.level_factor must be at least 1".into());
        }
        if special.levels_per_center_level == 0 {
            return Err("special.levels_per_center_level must be at least 1".into());
        }
        let heroes = &self.heroes;
        if !heroes.level_xp.is_sorted_by(|a, b| a < b) {
            return Err("heroes.level_xp must rise with every level".into());
        }
        if !(heroes.bonus_per_level >= 0.0 && heroes.bonus_per_level.is_finite()) {
            return Err("heroes.bonus_per_level must be at least 0".into());
        }
        for (index, hero) in heroes.templates.iter().enumerate() {
            let earlier = &heroes.templates[..index];
            if hero.id.trim().is_empty() || earlier.iter().any(|other| other.id == hero.id) {
                return Err(format!("hero {} needs an id of its own", index + 1));
            }
            let bonuses = [hero.attack, hero.hp, hero.training_speed];
            if hero.name.trim().is_empty()
                || !bonuses
                    .iter()
                    .all(|bonus| *bonus >= 0.0 && bonus.is_finite())
            {
                return Err(format!(
                    "hero {} needs a name and bonuses of at least 0",
                    hero.id
                ));
            }
        }
        if !is_share(self.healing.speed_per_level) {
            return Err("healing.speed_per_level must be between 0 and 1".into());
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
        let stronghold = &bandits.stronghold;
        let valid_stack = |stack: &Stack| {
            stack.count > 0 && stack.level >= 1 && stack.level <= self.units.max_level
        };
        if stronghold.force.is_empty() || !stronghold.force.iter().all(valid_stack) {
            return Err(
                "bandits.stronghold.force needs stacks with units of an existing level".into(),
            );
        }
        // At 1 it would pay without end for the same fight.
        if !(stronghold.growth > 1.0 && stronghold.growth <= 10.0) {
            return Err("bandits.stronghold.growth must be above 1 and at most 10".into());
        }
        self.validate_levels("bandits.levels", &bandits.levels)
    }

    /// Checks the forces and loot of bandit or pirate levels.
    fn validate_levels(&self, section: &str, levels: &[BanditLevel]) -> Result<(), String> {
        for (index, level) in levels.iter().enumerate() {
            let name = format!("{section}[{}]", index + 1);
            let valid_stack = |stack: &Stack| {
                stack.count > 0 && stack.level >= 1 && stack.level <= self.units.max_level
            };
            if level.force.is_empty() || !level.force.iter().all(valid_stack) {
                return Err(format!(
                    "{name}.force needs stacks with units of an existing level"
                ));
            }
            let loot = &level.loot;
            if [
                loot.gold,
                loot.food,
                loot.oil,
                loot.build_tools,
                loot.tech_crates,
            ]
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

    fn validate_pvp(&self) -> Result<(), String> {
        let pvp = &self.pvp;
        if !is_share(pvp.loot_share) {
            return Err("pvp.loot_share must be between 0 and 1".into());
        }
        if !is_share(pvp.attacker_wounded_share) || !is_share(pvp.defender_wounded_share) {
            return Err("pvp wounded shares must be between 0 and 1".into());
        }
        // A year: long enough for any shield, short enough to add to a date.
        if pvp.peace_shield_hours > 8760 || pvp.defeat_shield_hours > 8760 {
            return Err("pvp shields must be at most 8760 hours".into());
        }
        let sandbox = &self.sandbox;
        if !(1..=1440).contains(&sandbox.guest_minutes) {
            return Err("sandbox.guest_minutes must be 1..=1440".into());
        }
        if sandbox.max_guests > 1000 || sandbox.npc_players > 100 {
            return Err("sandbox allows at most 1000 guests and 100 computer players".into());
        }
        if !(1..=10_080).contains(&sandbox.npc_reset_minutes) {
            return Err("sandbox.npc_reset_minutes must be 1..=10,080".into());
        }
        if sandbox.npc_raid_after_minutes > 1440 {
            return Err("sandbox.npc_raid_after_minutes must be at most 1440".into());
        }
        Ok(())
    }

    fn validate_world(&self) -> Result<(), String> {
        let world = &self.world;
        if !(16..=1024).contains(&world.size) {
            return Err("world.size must be between 16 and 1024".into());
        }
        if world.island_spacing == 0 || world.island_spacing > world.size / 4 {
            return Err(
                "world.island_spacing must be between 1 and a quarter of world.size".into(),
            );
        }
        if world.neighbour_within != 0
            && !(world.island_spacing..=world.size).contains(&world.neighbour_within)
        {
            return Err(
                "world.neighbour_within must be 0, or between world.island_spacing and world.size"
                    .into(),
            );
        }
        if world.vision_radius == 0 {
            return Err("world.vision_radius must be at least 1".into());
        }
        for branch in Branch::ALL {
            let speed = *world.march_speed.get(branch);
            if !(speed >= 1.0 && speed.is_finite()) {
                return Err(format!(
                    "world.march_speed of {branch:?} must be at least 1"
                ));
            }
        }
        if world.march_slots.is_empty() {
            return Err("world.march_slots needs at least one entry".into());
        }
        if world.pirates.is_empty() || world.pirates.len() > 255 {
            return Err("world.pirates needs between 1 and 255 levels".into());
        }
        self.validate_levels("world.pirates", &world.pirates)?;
        if !is_share(world.pirate_wounded_share) {
            return Err("world.pirate_wounded_share must be between 0 and 1".into());
        }
        for (index, node) in world.nodes.iter().enumerate() {
            let name = format!("world.nodes[{}]", index + 1);
            if world.nodes[..index]
                .iter()
                .any(|other| other.kind == node.kind)
            {
                return Err(format!("{name} repeats a kind listed before it"));
            }
            let amount = node.amount;
            if amount.min == 0 || amount.min > amount.max || amount.max > 1_000_000_000 {
                return Err(format!(
                    "{name}.amount needs a min of at least 1, not above its max, and a max of at most 1,000,000,000"
                ));
            }
            if node.per_hour == 0 {
                return Err(format!("{name}.per_hour must be at least 1"));
            }
        }
        // A week: long enough for any refill, short enough to count in seconds.
        if world.node_refresh_minutes > 10_080 {
            return Err("world.node_refresh_minutes must be at most 10,080".into());
        }
        if world.fields_near_island > 10 {
            return Err("world.fields_near_island must be at most 10".into());
        }
        if world.pirates_near_island > 10 {
            return Err("world.pirates_near_island must be at most 10".into());
        }
        if world.pirate_refresh_minutes > 10_080 {
            return Err("world.pirate_refresh_minutes must be at most 10,080".into());
        }
        if world.carry_per_level == 0 || world.carry_per_level > 1_000_000 {
            return Err("world.carry_per_level must be between 1 and 1,000,000".into());
        }
        // The populator must always find a free cell.
        let nodes: u64 = world.nodes.iter().map(|node| u64::from(node.count)).sum();
        let cells = u64::from(world.size) * u64::from(world.size);
        if (u64::from(world.pirate_camps) + nodes) * 4 > cells {
            return Err(
                "world.pirate_camps and the node counts together may fill at most a quarter of the map"
                    .into(),
            );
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
        for section in ["buildings", "tech", "special", "heroes", "world", "pvp"] {
            json.as_object_mut().unwrap().remove(section);
        }
        let config: GameConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config, GameConfig::default());
    }

    #[test]
    fn the_world_section_is_validated() {
        type Breaker = (&'static str, fn(&mut GameConfig));
        let breakers: [Breaker; 18] = [
            ("a crowd of fields", |c| c.world.fields_near_island = 11),
            ("a crowd of pirates", |c| c.world.pirates_near_island = 11),
            ("a pirate refresh of months", |c| {
                c.world.pirate_refresh_minutes = 10_081
            }),
            ("tiny map", |c| c.world.size = 8),
            ("no spacing", |c| c.world.island_spacing = 0),
            ("neighbours too close", |c| c.world.neighbour_within = 5),
            ("blind", |c| c.world.vision_radius = 0),
            ("standing still", |c| c.world.march_speed.navy = 0.0),
            ("no slot table", |c| c.world.march_slots.clear()),
            ("no pirates", |c| c.world.pirates.clear()),
            ("pirates of no level", |c| {
                c.world.pirates[0].force[0].level = 0
            }),
            ("wounded share", |c| c.world.pirate_wounded_share = 1.5),
            ("twin node", |c| c.world.nodes[1].kind = NodeKind::Gold),
            ("empty node", |c| c.world.nodes[0].amount.min = 0),
            ("bottomless node", |c| {
                c.world.nodes[0].amount.max = u64::MAX
            }),
            ("crawling", |c| c.world.march_speed.army = 1e-8),
            ("refilling too rarely", |c| {
                c.world.node_refresh_minutes = 10_081
            }),
            ("crowded map", |c| c.world.pirate_camps = 60_000),
        ];
        for (name, breaker) in breakers {
            let mut config = GameConfig::default();
            breaker(&mut config);
            assert!(config.validate().is_err(), "{name} was accepted");
        }
    }

    #[test]
    fn the_pvp_section_is_validated() {
        type Breaker = (&'static str, fn(&mut GameConfig));
        let breakers: [Breaker; 11] = [
            ("no guest time", |c| c.sandbox.guest_minutes = 0),
            ("guests for days", |c| c.sandbox.guest_minutes = 1441),
            ("a crowd of guests", |c| c.sandbox.max_guests = 1001),
            ("a crowd of computers", |c| c.sandbox.npc_players = 101),
            ("computers reset at once", |c| {
                c.sandbox.npc_reset_minutes = 0
            }),
            ("computers wait for days", |c| {
                c.sandbox.npc_raid_after_minutes = 1441
            }),
            ("loot share", |c| c.pvp.loot_share = 1.1),
            ("attacker wounded", |c| c.pvp.attacker_wounded_share = -0.1),
            ("defender wounded", |c| {
                c.pvp.defender_wounded_share = f64::NAN
            }),
            ("endless peace", |c| c.pvp.peace_shield_hours = 9000),
            ("endless shield", |c| c.pvp.defeat_shield_hours = u32::MAX),
        ];
        for (name, breaker) in breakers {
            let mut config = GameConfig::default();
            breaker(&mut config);
            assert!(config.validate().is_err(), "{name} was accepted");
        }
        // No shields at all is a valid game.
        let mut config = GameConfig::default();
        config.pvp.peace_shield_hours = 0;
        config.pvp.defeat_shield_hours = 0;
        assert!(config.validate().is_ok());
    }

    #[test]
    fn march_slots_follow_the_hq_level() {
        let world = WorldConfig::default();
        let slots: Vec<usize> = (0..=10).map(|hq| world.march_slots(hq)).collect();
        assert_eq!(slots, [0, 1, 1, 2, 2, 3, 3, 3, 4, 4, 4]);
    }

    #[test]
    fn the_buildings_section_is_validated() {
        type Breaker = (&'static str, fn(&mut GameConfig));
        let breakers: [Breaker; 17] = [
            ("missing spec", |c| {
                c.buildings.specs.remove(&BuildingKind::Dock);
            }),
            ("tech factor", |c| c.tech.level_factor = 0.0),
            ("twin tech id", |c| c.tech.nodes[1].id = "army".into()),
            ("forward requirement", |c| {
                c.tech.nodes[0].requires = vec!["navy".into()];
            }),
            ("instant research", |c| c.tech.nodes[0].seconds = 0),
            ("upgrade without levels", |c| {
                let node = c.tech.nodes.last_mut().unwrap();
                node.effect = TechEffect::Upgrade {
                    branch: Branch::Air,
                    stat: Stat::Hp,
                    per_level: 0.05,
                    max_level: 0,
                };
            }),
            ("special reach", |c| c.special.levels_per_center_level = 0),
            ("hero xp", |c| c.heroes.level_xp = vec![5, 5]),
            ("twin hero id", |c| {
                c.heroes.templates[1].id = "sergeant".into()
            }),
            ("negative hero bonus", |c| c.heroes.templates[0].hp = -0.1),
            ("factor", |c| c.buildings.level_factor = 0.5),
            ("no hq levels", |c| c.buildings.hq_levels.clear()),
            ("shrinking grid", |c| {
                c.buildings.hq_levels[1].grid_size = 12
            }),
            ("huge grid", |c| c.buildings.hq_levels[9].grid_size = 65),
            ("empty force", |c| c.buildings.hq_levels[0].force_size = 0),
            ("no footprint", |c| {
                c.buildings.specs.get_mut(&BuildingKind::Camp).unwrap().size = 0;
            }),
            ("instant building", |c| {
                let spec = c.buildings.specs.get_mut(&BuildingKind::Barracks).unwrap();
                spec.base_seconds = 0;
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

    #[test]
    fn research_stored_before_it_could_cost_gems_still_loads() {
        let config = GameConfig::default();
        let mut stored = serde_json::to_value(&config.tech.nodes[0]).unwrap();
        for field in ["gems", "pearls"] {
            stored.as_object_mut().unwrap().remove(field).unwrap();
        }
        let node: TechNode = serde_json::from_value(stored).unwrap();
        assert_eq!(node, config.tech.nodes[0]);
    }

    #[test]
    fn a_config_stored_before_the_mint_existed_still_loads() {
        let mut json = serde_json::to_value(GameConfig::default()).unwrap();
        let buildings = json["buildings"].as_object_mut().unwrap();
        buildings.remove("mint_gold_per_second");
        buildings["specs"].as_object_mut().unwrap().remove("mint");
        let config: GameConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config, GameConfig::default());
        config.validate().unwrap();
    }

    #[test]
    fn default_loot_follows_what_the_force_costs_to_train() {
        let config = GameConfig::default();
        // Two Grunts cost 200 to train: a quarter of it in gold and in
        // food, give or take a fifth.
        let first = &config.bandits.levels[0].loot;
        assert_eq!((first.gold.min, first.gold.max), (40, 60));
        assert_eq!((first.food.min, first.food.max), (40, 60));
        assert_eq!((first.oil.min, first.oil.max), (20, 30));
        // Some of everything, and little of what is rare.
        assert_eq!((first.build_tools.min, first.build_tools.max), (1, 1));
        assert_eq!(
            (first.gems.chance, first.gems.min, first.gems.max),
            (1.0, 1, 1)
        );
        // Six level-4 units cost 4,800.
        let last = &config.bandits.levels[9].loot;
        assert_eq!((last.gold.min, last.gold.max), (960, 1440));
        assert_eq!((last.build_tools.min, last.build_tools.max), (1, 6));
        assert_eq!((last.tech_crates.min, last.tech_crates.max), (1, 4));
        assert_eq!((last.gems.max, last.pearls.max), (3, 3));
        assert_eq!((last.pearls.chance, last.pearls.min), (1.0, 1));
        // Pirates of level 10: 23 units at 51,200 each, half as much again.
        let pirates = &config.world.pirates[9].loot;
        assert_eq!(pirates.gold.min, 23 * 51_200 * 3 / 10);
        for levels in [&config.bandits.levels, &config.world.pirates] {
            let gold = levels.iter().map(|level| level.loot.gold.min);
            assert!(gold.is_sorted_by(|a, b| a < b));
        }
    }

    #[test]
    fn the_default_tech_tree_unlocks_every_building_but_the_hq() {
        let config = GameConfig::default();
        for kind in BuildingKind::ALL {
            let unlocked_by = config.tech.unlocks(kind).count();
            // The Mint, like the HQ, waits for no research (ADR-036).
            let free = matches!(kind, BuildingKind::Hq | BuildingKind::Mint);
            assert_eq!(unlocked_by, usize::from(!free), "{kind:?}");
        }
        assert_eq!(config.tech.nodes.len(), 24);
        let weapons = config.tech.node("navy_attack").unwrap();
        assert_eq!(weapons.name, "Navy Weapons");
        assert_eq!(config.tech.cost(weapons, 3).gold, 512);
        assert_eq!(config.tech.tech_crates(weapons, 3), 3);
        assert_eq!(config.tech.seconds(weapons, 3), 154);
    }

    #[test]
    fn heroes_grow_with_their_level() {
        let heroes = GameConfig::default().heroes;
        assert_eq!(
            (heroes.level(0), heroes.level(50), heroes.level(160)),
            (1, 2, 3)
        );
        assert!((heroes.growth(160) - 1.2).abs() < 1e-9);
        assert_eq!(heroes.template("ace").unwrap().branch, Branch::Air);
    }

    /// Each closure breaks one thing in a valid config.
    #[test]
    fn every_new_section_is_validated() {
        type Breaker = (&'static str, fn(&mut GameConfig));
        let breakers: [Breaker; 20] = [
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
            ("empty stronghold", |c| c.bandits.stronghold.force.clear()),
            ("endless pay", |c| c.bandits.stronghold.growth = 1.0),
            ("no growth", |c| c.bandits.stronghold.growth = f64::NAN),
            ("camp off grid", |c| c.bandits.camps[0].x = 12),
            ("camp on a soldier", |c| {
                (c.bandits.camps[0].x, c.bandits.camps[0].y) = (5, 5)
            }),
            ("camp level", |c| c.bandits.camps[5].level = 21),
            ("loot range", |c| c.bandits.levels[0].loot.gold.min = 1_000),
            ("tool range", |c| {
                c.bandits.levels[0].loot.build_tools.min = 9
            }),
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
            config.healing.seconds(&config.training, Branch::Army, 3, 0),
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
