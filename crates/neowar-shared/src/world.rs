//! The shared world map: what is on it, what a player sees of it, and where
//! new things go. Pure, like the rules: the time and the seed are arguments.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{BuildingKind, GameConfig, NodeKind, WorldConfig};
use crate::rng::Rng;
use crate::state::{MarchId, PlayerState, Resources, UnitId};

/// One cell of the map, `0..size` on both axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}

impl Cell {
    pub fn point(self) -> Point {
        (f64::from(self.x), f64::from(self.y))
    }
}

/// A place on the map that need not be the middle of a cell: a march on its
/// way is between cells.
pub type Point = (f64, f64);

pub fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Whole seconds a march needs for `cells` at `cells_per_hour`; at least one.
pub fn travel_seconds(cells: f64, cells_per_hour: f64) -> i64 {
    ((cells / cells_per_hour * 3600.0).ceil() as i64).max(1)
}

/// Whole seconds to gather `amount` at `per_hour`; at least one.
pub fn gather_seconds(amount: u64, per_hour: u64) -> i64 {
    ((amount as f64 / per_hour as f64 * 3600.0).ceil() as i64).max(1)
}

/// What a march has gathered after `seconds` at `per_hour`, at most `limit`.
pub fn gathered(per_hour: u64, seconds: i64, limit: u64) -> u64 {
    let amount = per_hour as f64 * seconds.max(0) as f64 / 3600.0;
    (amount.floor() as u64).min(limit)
}

/// `amount` of what a node of `kind` gives.
pub fn cargo_of(kind: NodeKind, amount: u64) -> Resources {
    let mut cargo = Resources::default();
    *match kind {
        NodeKind::Gold => &mut cargo.gold,
        NodeKind::Food => &mut cargo.food,
        NodeKind::Oil => &mut cargo.oil,
        NodeKind::Gems => &mut cargo.gems,
        NodeKind::Pearls => &mut cargo.pearls,
    } = amount;
    cargo
}

/// Where something that left `from` at `started` and reaches `to` at
/// `arrives` is at `now`.
pub fn position(
    from: Point,
    to: Point,
    started: DateTime<Utc>,
    arrives: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Point {
    let whole = (arrives - started).num_milliseconds();
    if whole <= 0 {
        return to;
    }
    let done = ((now - started).num_milliseconds() as f64 / whole as f64).clamp(0.0, 1.0);
    (
        from.0 + (to.0 - from.0) * done,
        from.1 + (to.1 - from.1) * done,
    )
}

/// How far a player sees from their island, in cells.
pub fn vision_radius(state: &PlayerState, config: &GameConfig) -> f64 {
    let centers = state.built_levels(BuildingKind::CommunicationCenter);
    let world = &config.world;
    f64::from(world.vision_radius) + f64::from(world.vision_per_level) * f64::from(centers)
}

/// Everything a player can see: a disc around their island and a small one
/// around each of their own marches. The rest is fog.
#[derive(Debug, Clone, PartialEq)]
pub struct Sight {
    pub home: Cell,
    pub radius: f64,
    /// Where the player's own marches are right now.
    pub marches: Vec<Point>,
    pub march_radius: f64,
}

impl Sight {
    pub fn sees(&self, point: Point) -> bool {
        distance(self.home.point(), point) <= self.radius
            || self
                .marches
                .iter()
                .any(|march| distance(*march, point) <= self.march_radius)
    }
}

/// A free cell for a new island, at least `island_spacing` from every other
/// island and, while there is room, within `neighbour_within` of one of
/// them. `taken` holds every cell with anything on it. Nothing when the
/// map has no such cell left.
pub fn place_island(
    world: &WorldConfig,
    islands: &[Cell],
    taken: &HashSet<Cell>,
    seed: u64,
) -> Option<Cell> {
    let size = u64::from(world.size);
    let spacing = f64::from(world.island_spacing);
    let fits = |cell: Cell| {
        !taken.contains(&cell)
            && islands
                .iter()
                .all(|other| distance(other.point(), cell.point()) >= spacing)
    };
    let cell_at = |index: u64| Cell {
        x: (index % size) as i32,
        y: (index / size) as i32,
    };
    let mut rng = Rng::new(seed);
    // Beside an island picked by chance, so that a few players on a large
    // map find each other.
    let within = i32::from(world.neighbour_within);
    if within > 0 && !islands.is_empty() {
        for _ in 0..200 {
            let beside = islands[rng.range(0, islands.len() as u64 - 1) as usize];
            let mut offset = || rng.range(0, 2 * within as u64) as i32 - within;
            let cell = Cell {
                x: beside.x + offset(),
                y: beside.y + offset(),
            };
            let map = 0..i32::from(world.size);
            if map.contains(&cell.x)
                && map.contains(&cell.y)
                && distance(beside.point(), cell.point()) <= f64::from(within)
                && fits(cell)
            {
                return Some(cell);
            }
        }
    }
    for _ in 0..200 {
        let cell = cell_at(rng.range(0, size * size - 1));
        if fits(cell) {
            return Some(cell);
        }
    }
    // A crowded map: look at every cell, from a random one on.
    let first = rng.range(0, size * size - 1);
    (0..size * size)
        .map(|step| cell_at((first + step) % (size * size)))
        .find(|cell| fits(*cell))
}

/// Something the server puts on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spawn {
    Pirates { level: u8 },
    Node { kind: NodeKind, amount: u64 },
}

/// What to add so the map holds as many pirate camps and resource nodes as
/// the config asks for. `pirates` and `nodes` say how many there are now;
/// `taken` holds every cell with anything on it.
pub fn restock(
    world: &WorldConfig,
    pirates: u32,
    nodes: &[(NodeKind, u32)],
    taken: &HashSet<Cell>,
    seed: u64,
) -> Vec<(Cell, Spawn)> {
    let mut rng = Rng::new(seed);
    let mut wanted = Vec::new();
    for _ in pirates..world.pirate_camps {
        // Low levels are the common ones.
        let roll = rng.unit();
        let level = 1 + (roll * roll * world.pirates.len() as f64) as u8;
        wanted.push(Spawn::Pirates { level });
    }
    for spec in &world.nodes {
        let have = nodes.iter().find(|(kind, _)| *kind == spec.kind);
        for _ in have.map_or(0, |(_, count)| *count)..spec.count {
            let amount = rng.range(spec.amount.min, spec.amount.max);
            wanted.push(Spawn::Node {
                kind: spec.kind,
                amount,
            });
        }
    }

    let size = u64::from(world.size);
    let mut used = HashSet::new();
    let mut placed = Vec::with_capacity(wanted.len());
    for spawn in wanted {
        // The config keeps three quarters of the map free, so a free cell
        // turns up within a few tries.
        for _ in 0..64 {
            let cell = Cell {
                x: rng.range(0, size - 1) as i32,
                y: rng.range(0, size - 1) as i32,
            };
            if !taken.contains(&cell) && used.insert(cell) {
                placed.push((cell, spawn));
                break;
            }
        }
    }
    placed
}

/// What stands on a cell of the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ObjectKind {
    /// A player's island. While `shield_until` is in the future it cannot
    /// be raided.
    Island {
        owner: String,
        own: bool,
        #[serde(default)]
        shield_until: Option<DateTime<Utc>>,
    },
    Pirates {
        level: u8,
    },
    /// A resource node. `occupied` while a march is gathering from it.
    Node {
        kind: NodeKind,
        amount: u64,
        occupied: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldObject {
    pub id: i64,
    pub cell: Cell,
    pub kind: ObjectKind,
}

/// What a march was sent to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mission {
    AttackPirates,
    Gather,
    /// Attack another player's island and carry off a share of what it holds.
    Raid,
}

impl Mission {
    pub fn as_str(self) -> &'static str {
        match self {
            Mission::AttackPirates => "attack_pirates",
            Mission::Gather => "gather",
            Mission::Raid => "raid",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Mission::AttackPirates, Mission::Gather, Mission::Raid]
            .into_iter()
            .find(|mission| mission.as_str() == text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarchState {
    Outbound,
    Gathering,
    Returning,
}

impl MarchState {
    pub fn as_str(self) -> &'static str {
        match self {
            MarchState::Outbound => "outbound",
            MarchState::Gathering => "gathering",
            MarchState::Returning => "returning",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            MarchState::Outbound,
            MarchState::Gathering,
            MarchState::Returning,
        ]
        .into_iter()
        .find(|state| state.as_str() == text)
    }
}

/// A march as a player is shown it. It moves in a straight line from `from`
/// to `to` between `started_at` and `arrives_at`; a gathering march stands
/// still until `arrives_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarchView {
    pub id: MarchId,
    pub owner: String,
    pub state: MarchState,
    pub from: Point,
    pub to: Point,
    pub started_at: DateTime<Utc>,
    pub arrives_at: DateTime<Utc>,
    /// Only for the player's own marches: what it was sent to do, where, and
    /// what it carries.
    #[serde(default)]
    pub own: Option<OwnMarch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnMarch {
    pub mission: Mission,
    pub target: Cell,
    pub cargo: Resources,
}

impl MarchView {
    pub fn position(&self, now: DateTime<Utc>) -> Point {
        position(self.from, self.to, self.started_at, self.arrives_at, now)
    }
}

/// Answer to `GET /api/world/view`: everything the caller can see, and
/// nothing else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldView {
    pub server_time: DateTime<Utc>,
    pub home: Cell,
    pub radius: f64,
    pub march_radius: f64,
    pub objects: Vec<WorldObject>,
    pub marches: Vec<MarchView>,
}

impl WorldView {
    /// What the caller sees at `now`, from what this view holds.
    pub fn sight(&self, now: DateTime<Utc>) -> Sight {
        let own = self.marches.iter().filter(|march| march.own.is_some());
        Sight {
            home: self.home,
            radius: self.radius,
            marches: own.map(|march| march.position(now)).collect(),
            march_radius: self.march_radius,
        }
    }
}

/// Body of `POST /api/world/marches`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartMarch {
    pub mission: Mission,
    pub target: Cell,
    pub units: Vec<UnitId>,
    /// The hero who leads the march, by template id.
    #[serde(default)]
    pub hero: Option<String>,
}

/// What to add so that every island has `world.fields_near_island` nodes of
/// each kind that refills within its starting sight. Chance alone leaves
/// about three islands in ten with no field of a given kind in view.
/// `nodes` says what is on the map now; `taken` holds every cell with
/// anything on it.
pub fn fields_near_islands(
    world: &WorldConfig,
    islands: &[Cell],
    nodes: &[(NodeKind, Cell)],
    taken: &HashSet<Cell>,
    seed: u64,
) -> Vec<(Cell, Spawn)> {
    let mut rng = Rng::new(seed);
    let radius = i64::from(world.vision_radius);
    let reach = f64::from(world.vision_radius);
    let size = i64::from(world.size);
    let mut placed: Vec<(Cell, Spawn)> = Vec::new();
    for island in islands {
        let near = |cell: Cell| distance(island.point(), cell.point()) <= reach;
        for spec in world.nodes.iter().filter(|spec| world.refills(spec.kind)) {
            let have = nodes
                .iter()
                .filter(|(kind, cell)| *kind == spec.kind && near(*cell))
                .count();
            let added = placed.iter().filter(|(cell, spawn)| {
                matches!(spawn, Spawn::Node { kind, .. } if *kind == spec.kind) && near(*cell)
            });
            for _ in (have + added.count()) as u32..world.fields_near_island {
                for _ in 0..64 {
                    let step = |rng: &mut Rng| rng.range(0, 2 * radius as u64) as i64 - radius;
                    let (x, y) = (
                        i64::from(island.x) + step(&mut rng),
                        i64::from(island.y) + step(&mut rng),
                    );
                    let cell = Cell {
                        x: x as i32,
                        y: y as i32,
                    };
                    let free = !taken.contains(&cell) && placed.iter().all(|(at, _)| *at != cell);
                    if (0..size).contains(&x) && (0..size).contains(&y) && near(cell) && free {
                        let amount = rng.range(spec.amount.min, spec.amount.max);
                        let kind = spec.kind;
                        placed.push((cell, Spawn::Node { kind, amount }));
                        break;
                    }
                }
            }
        }
    }
    placed
}

/// The strongest pirate camp placed beside the island of a player of
/// `player_level`: one that player's best force can be expected to beat.
pub fn pirates_for(world: &WorldConfig, player_level: u32) -> u8 {
    (1 + player_level / 2).min(world.pirates.len() as u32) as u8
}

/// What to add so that every island has `world.pirates_near_island` pirate
/// camps its owner can take on within its starting sight. Camps are
/// replaced anywhere on the map when beaten, so without this a player's own
/// corner of it empties. An island comes with the strongest camp to place
/// beside it ([`pirates_for`]); a new camp is of any level up to that, low
/// ones the common ones as everywhere, and only camps no stronger than that
/// count as there already, or camps too strong to fight would take the
/// places for good. `pirates`
/// says where camps are now and of what level; `taken` holds every cell
/// with anything on it.
pub fn pirates_near_islands(
    world: &WorldConfig,
    islands: &[(Cell, u8)],
    pirates: &[(Cell, u8)],
    taken: &HashSet<Cell>,
    seed: u64,
) -> Vec<(Cell, Spawn)> {
    let mut rng = Rng::new(seed);
    let radius = i64::from(world.vision_radius);
    let reach = f64::from(world.vision_radius);
    let size = i64::from(world.size);
    let mut placed: Vec<(Cell, Spawn)> = Vec::new();
    for &(island, top) in islands {
        let near = |cell: Cell| distance(island.point(), cell.point()) <= reach;
        let have = pirates
            .iter()
            .filter(|(cell, level)| near(*cell) && *level <= top);
        let have = have.count();
        let fits = |(cell, spawn): &&(Cell, Spawn)| {
            near(*cell) && matches!(spawn, Spawn::Pirates { level } if *level <= top)
        };
        let added = placed.iter().filter(fits).count();
        for _ in (have + added) as u32..world.pirates_near_island {
            for _ in 0..64 {
                let step = |rng: &mut Rng| rng.range(0, 2 * radius as u64) as i64 - radius;
                let (x, y) = (
                    i64::from(island.x) + step(&mut rng),
                    i64::from(island.y) + step(&mut rng),
                );
                let cell = Cell {
                    x: x as i32,
                    y: y as i32,
                };
                let free = !taken.contains(&cell) && placed.iter().all(|(at, _)| *at != cell);
                if (0..size).contains(&x) && (0..size).contains(&y) && near(cell) && free {
                    // Low levels are the common ones, as everywhere.
                    let roll = rng.unit();
                    let level = 1 + (roll * roll * f64::from(top)) as u8;
                    placed.push((cell, Spawn::Pirates { level }));
                    break;
                }
            }
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn travel_time_is_distance_over_speed() {
        assert_eq!(distance((0.0, 0.0), (3.0, 4.0)), 5.0);
        assert_eq!(travel_seconds(5.0, 60.0), 300);
        assert_eq!(travel_seconds(0.0, 60.0), 1);
    }

    #[test]
    fn gathering_stops_at_the_limit() {
        assert_eq!(gather_seconds(1800, 3600), 1800);
        assert_eq!(gathered(3600, 600, 5000), 600);
        assert_eq!(gathered(3600, 7200, 5000), 5000);
        assert_eq!(gathered(3600, -5, 5000), 0);
    }

    #[test]
    fn a_march_moves_in_a_straight_line_and_stops_at_its_end() {
        let (start, end) = (at("2026-01-01T00:00:00Z"), at("2026-01-01T00:10:00Z"));
        let leg = |now| position((0.0, 0.0), (10.0, 20.0), start, end, now);
        assert_eq!(leg(at("2025-12-31T00:00:00Z")), (0.0, 0.0));
        assert_eq!(leg(at("2026-01-01T00:05:00Z")), (5.0, 10.0));
        assert_eq!(leg(at("2026-01-02T00:00:00Z")), (10.0, 20.0));
        assert_eq!(
            position((1.0, 1.0), (2.0, 2.0), start, start, start),
            (2.0, 2.0)
        );
    }

    #[test]
    fn the_communication_center_widens_the_view() {
        let config = GameConfig::default();
        let mut state = PlayerState::new(&config);
        assert_eq!(vision_radius(&state, &config), 8.0);
        state.buildings.push(crate::state::Building {
            id: 0,
            kind: BuildingKind::CommunicationCenter,
            level: 2,
            size: 2,
            x: 0,
            y: 0,
            busy_until: None,
            rising: 0,
        });
        assert_eq!(vision_radius(&state, &config), 16.0);
    }

    #[test]
    fn sight_is_a_disc_at_home_and_a_small_one_at_each_march() {
        let sight = Sight {
            home: Cell { x: 100, y: 100 },
            radius: 8.0,
            marches: vec![(150.0, 100.0)],
            march_radius: 2.0,
        };
        assert!(sight.sees((108.0, 100.0)));
        assert!(!sight.sees((108.0, 101.0)));
        assert!(sight.sees((151.0, 101.0)));
        assert!(!sight.sees((152.0, 101.0)));
    }

    #[test]
    fn islands_keep_their_distance_and_the_same_seed_gives_the_same_cell() {
        let world = WorldConfig {
            size: 32,
            ..WorldConfig::default()
        };
        let mut taken = HashSet::new();
        let mut islands = Vec::new();
        for seed in 0..12 {
            let cell = place_island(&world, &islands, &taken, seed).unwrap();
            assert_eq!(place_island(&world, &islands, &taken, seed), Some(cell));
            assert!((0..32).contains(&cell.x) && (0..32).contains(&cell.y));
            for other in &islands {
                assert!(distance(cell.point(), other.point()) >= 6.0);
            }
            assert!(taken.insert(cell), "two islands on one cell");
            islands.push(cell);
        }
    }

    #[test]
    fn a_new_island_lands_near_another_one() {
        let grow = |world: &WorldConfig, seeds: std::ops::Range<u64>| {
            let (mut taken, mut islands) = (HashSet::new(), Vec::<Cell>::new());
            for seed in seeds {
                let cell = place_island(world, &islands, &taken, seed).unwrap();
                assert!(taken.insert(cell));
                islands.push(cell);
            }
            islands
        };
        let nearest = |islands: &[Cell], index: usize| {
            (0..islands.len())
                .filter(|other| *other != index)
                .map(|other| distance(islands[index].point(), islands[other].point()))
                .fold(f64::MAX, f64::min)
        };
        let world = WorldConfig::default();
        for first in 0..50 {
            let islands = grow(&world, first * 100..first * 100 + 20);
            for index in 0..islands.len() {
                let near = nearest(&islands, index);
                assert!((6.0..=16.0).contains(&near), "{near} cells");
            }
        }
        // Turned off, they lie anywhere.
        let anywhere = WorldConfig {
            neighbour_within: 0,
            ..WorldConfig::default()
        };
        let islands = grow(&anywhere, 0..5);
        assert!((0..5).any(|index| nearest(&islands, index) > 16.0));
        // Once there is no room beside an island, the rest of the map is used.
        let crowded = WorldConfig {
            size: 64,
            neighbour_within: 6,
            ..WorldConfig::default()
        };
        assert_eq!(grow(&crowded, 0..40).len(), 40);
    }

    #[test]
    fn a_full_map_has_no_place_for_an_island() {
        let world = WorldConfig {
            size: 16,
            island_spacing: 4,
            ..WorldConfig::default()
        };
        let mut taken = HashSet::new();
        let mut islands = Vec::new();
        while let Some(cell) = place_island(&world, &islands, &taken, islands.len() as u64) {
            taken.insert(cell);
            islands.push(cell);
            assert!(islands.len() <= 256);
        }
        // Every cell left is too close to an island.
        assert!(islands.len() >= 9);
        assert_eq!(place_island(&world, &islands, &taken, 99), None);
    }

    #[test]
    fn every_island_gets_its_pirate_camps_in_sight() {
        let mut world = WorldConfig {
            pirates_near_island: 3,
            ..WorldConfig::default()
        };
        // A new player's island in a corner. A stronger player's in the
        // middle, with a camp it can take beside it, one too strong for it,
        // and one out of sight.
        let (corner, middle) = (Cell { x: 0, y: 0 }, Cell { x: 100, y: 100 });
        let islands = [(corner, 1), (middle, 6)];
        let pirates = [
            (Cell { x: 103, y: 100 }, 5),
            (Cell { x: 100, y: 104 }, 9),
            (Cell { x: 120, y: 100 }, 2),
        ];
        let mut taken: HashSet<Cell> = [corner, middle].into_iter().collect();
        taken.extend(pirates.iter().map(|(cell, _)| *cell));
        let added = pirates_near_islands(&world, &islands, &pirates, &taken, 7);
        let again = pirates_near_islands(&world, &islands, &pirates, &taken, 7);
        assert_eq!(added, again);
        let near = |island: Cell, cell: Cell| distance(island.point(), cell.point()) <= 8.0;
        for (island, wanted, levels) in [(corner, 3, 1..=1), (middle, 2, 1..=6)] {
            let here = added.iter().filter(|(cell, _)| near(island, *cell));
            assert_eq!(here.clone().count(), wanted, "near {island:?}");
            for (_, spawn) in here {
                assert!(matches!(spawn, Spawn::Pirates { level } if levels.contains(level)));
            }
        }
        for (cell, _) in &added {
            assert!(!taken.contains(cell) && cell.x >= 0 && cell.y >= 0);
        }
        // With them on the map nothing more is asked for.
        let mut pirates = pirates.to_vec();
        for (cell, spawn) in added {
            let Spawn::Pirates { level } = spawn else {
                unreachable!()
            };
            pirates.push((cell, level));
            taken.insert(cell);
        }
        let more = pirates_near_islands(&world, &islands, &pirates, &taken, 8);
        assert_eq!(more, []);
        // And nothing at all when it is left to chance.
        let mut chance = world.clone();
        chance.pirates_near_island = 0;
        assert_eq!(pirates_near_islands(&chance, &islands, &[], &taken, 9), []);

        // Beside a strong player's island the camps are of many levels,
        // none above what that player can take on.
        world.pirates_near_island = 10;
        let strong = pirates_near_islands(&world, &[(middle, 9)], &[], &taken, 9);
        let levels: HashSet<u8> = strong
            .iter()
            .map(|(_, spawn)| match spawn {
                Spawn::Pirates { level } => *level,
                Spawn::Node { .. } => unreachable!(),
            })
            .collect();
        assert_eq!(strong.len(), 10);
        assert!(levels.len() > 2 && levels.iter().all(|level| (1..=9).contains(level)));

        // The strongest camp beside an island follows its owner's level.
        let tops = [1, 2, 9, 20, 40].map(|level| pirates_for(&world, level));
        assert_eq!(tops, [1, 2, 5, 11, 14]);
    }

    #[test]
    fn every_island_gets_two_fields_of_each_kind_in_sight() {
        let world = WorldConfig::default();
        // One island in a corner, one in the middle with an oil field
        // already beside it and a gems node, which does not count.
        let islands = [Cell { x: 0, y: 0 }, Cell { x: 100, y: 100 }];
        let nodes = [
            (NodeKind::Oil, Cell { x: 103, y: 100 }),
            (NodeKind::Gems, Cell { x: 101, y: 100 }),
            (NodeKind::Gold, Cell { x: 120, y: 100 }),
        ];
        let taken: HashSet<Cell> = islands
            .iter()
            .copied()
            .chain(nodes.iter().map(|(_, cell)| *cell))
            .collect();
        let added = fields_near_islands(&world, &islands, &nodes, &taken, 7);
        // Six for the corner, five for the middle.
        assert_eq!(added.len(), 11);
        for (island, kinds) in [(islands[0], [2, 2, 2]), (islands[1], [2, 2, 1])] {
            for (kind, wanted) in [NodeKind::Gold, NodeKind::Food, NodeKind::Oil]
                .into_iter()
                .zip(kinds)
            {
                let here = added.iter().filter(|(cell, spawn)| {
                    distance(island.point(), cell.point()) <= 8.0
                        && matches!(spawn, Spawn::Node { kind: of, .. } if *of == kind)
                });
                assert_eq!(here.count(), wanted, "{kind:?} near {island:?}");
            }
        }
        for (cell, spawn) in &added {
            assert!(!taken.contains(cell) && cell.x >= 0 && cell.y >= 0);
            assert!(matches!(spawn, Spawn::Node { amount, .. } if (4000..=12000).contains(amount)));
        }
        // With them on the map nothing more is asked for.
        let mut nodes = nodes.to_vec();
        let mut taken = taken;
        for (cell, spawn) in added {
            let Spawn::Node { kind, .. } = spawn else {
                unreachable!()
            };
            nodes.push((kind, cell));
            taken.insert(cell);
        }
        assert_eq!(fields_near_islands(&world, &islands, &nodes, &taken, 8), []);
        // And nothing at all where fields do not refill.
        let mut never = world.clone();
        never.node_refresh_minutes = 0;
        assert_eq!(fields_near_islands(&never, &islands, &[], &taken, 9), []);
    }

    #[test]
    fn restocking_fills_the_map_to_the_configured_counts_and_no_further() {
        let world = WorldConfig::default();
        let mut taken = HashSet::new();
        let first = restock(&world, 0, &[], &taken, 7);
        assert_eq!(first, restock(&world, 0, &[], &taken, 7));

        let count = |wanted: fn(&Spawn) -> bool| first.iter().filter(|(_, s)| wanted(s)).count();
        assert_eq!(count(|s| matches!(s, Spawn::Pirates { .. })), 1000);
        for spec in &world.nodes {
            let of_kind = first
                .iter()
                .filter(|(_, s)| matches!(s, Spawn::Node { kind, .. } if *kind == spec.kind));
            assert_eq!(of_kind.count(), spec.count as usize);
        }
        for (cell, spawn) in &first {
            assert!(taken.insert(*cell), "two objects on one cell");
            match *spawn {
                Spawn::Pirates { level } => assert!((1..=14).contains(&level)),
                Spawn::Node { kind, amount } => {
                    let spec = world.node(kind).unwrap();
                    assert!((spec.amount.min..=spec.amount.max).contains(&amount));
                }
            }
        }

        // A full map gets nothing; a map short of three camps gets three.
        let nodes: Vec<(NodeKind, u32)> = world.nodes.iter().map(|n| (n.kind, n.count)).collect();
        assert!(restock(&world, 1000, &nodes, &taken, 8).is_empty());
        let more = restock(&world, 997, &nodes, &taken, 8);
        assert_eq!(more.len(), 3);
        assert!(more.iter().all(|(cell, _)| !taken.contains(cell)));
    }
}
