//! Battle resolution. A fight is decided at once from the two forces and a
//! seed; the report holds everything needed to play it back or replay it.

use serde::{Deserialize, Serialize};

use crate::config::{GameConfig, PerBranch, Stack};
use crate::rng::Rng;

/// What research and a hero add to one side's units, per branch, as
/// shares: 0.1 is 10% more.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Bonuses {
    pub attack: PerBranch<f64>,
    pub hp: PerBranch<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BattleReport {
    /// With the same forces and config, this seed gives this exact report.
    pub seed: u64,
    pub attacker: Vec<Stack>,
    pub defender: Vec<Stack>,
    /// Absent in reports stored before bonuses existed.
    #[serde(default)]
    pub attacker_bonus: Bonuses,
    #[serde(default)]
    pub defender_bonus: Bonuses,
    pub rounds: Vec<Round>,
    pub attacker_won: bool,
    /// Units lost from each stack, in the order of `attacker` / `defender`.
    pub attacker_losses: Vec<u32>,
    pub defender_losses: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Round {
    /// Total damage each side dealt this round.
    pub attacker_damage: f64,
    pub defender_damage: f64,
    /// Units still standing in each stack after the round.
    pub attacker_alive: Vec<u32>,
    pub defender_alive: Vec<u32>,
}

/// Hit points of one unit of this kind.
pub fn unit_hp(config: &GameConfig, stack: &Stack) -> f64 {
    config.units.base_hp.get(stack.branch) * level_and_special(config, stack)
}

/// Damage one unit of this kind deals per round, before variance.
pub fn unit_attack(config: &GameConfig, stack: &Stack) -> f64 {
    config.units.base_attack.get(stack.branch) * level_and_special(config, stack)
}

fn level_and_special(config: &GameConfig, stack: &Stack) -> f64 {
    let special = if stack.special {
        config.combat.special_multiplier
    } else {
        1.0
    };
    config.units.growth.powi(i32::from(stack.level) - 1) * special
}

struct Fighter {
    stack: Stack,
    unit_hp: f64,
    unit_attack: f64,
    damage_taken: f64,
}

impl Fighter {
    fn lost(&self) -> u32 {
        ((self.damage_taken / self.unit_hp).floor() as u32).min(self.stack.count)
    }

    fn alive(&self) -> u32 {
        self.stack.count - self.lost()
    }

    fn hp_left(&self) -> f64 {
        (f64::from(self.stack.count) * self.unit_hp - self.damage_taken).max(0.0)
    }
}

fn side(stacks: &[Stack], bonus: &Bonuses, config: &GameConfig) -> Vec<Fighter> {
    stacks
        .iter()
        .map(|stack| Fighter {
            stack: *stack,
            unit_hp: unit_hp(config, stack) * (1.0 + bonus.hp.get(stack.branch)),
            unit_attack: unit_attack(config, stack) * (1.0 + bonus.attack.get(stack.branch)),
            damage_taken: 0.0,
        })
        .collect()
}

fn hp_left(side: &[Fighter]) -> f64 {
    side.iter().map(Fighter::hp_left).sum()
}

/// A side with this little left has no one standing.
const WIPED_OUT: f64 = 1e-6;

/// The damage each stack of `targets` takes from `attackers` this round.
fn strike(
    attackers: &[Fighter],
    targets: &[Fighter],
    config: &GameConfig,
    rng: &mut Rng,
) -> Vec<f64> {
    let total_hp = hp_left(targets);
    let mut taken = vec![0.0; targets.len()];
    for attacker in attackers {
        // Every stack draws its variance, standing or not, so the sequence
        // of random numbers does not depend on who is alive.
        let variance = 1.0 + config.combat.damage_variance * (2.0 * rng.unit() - 1.0);
        let damage = attacker.unit_attack * f64::from(attacker.alive()) * variance;
        if damage <= 0.0 || total_hp <= WIPED_OUT {
            continue;
        }
        for (target, taken) in targets.iter().zip(&mut taken) {
            let counter = if attacker.stack.branch.counters() == target.stack.branch {
                config.combat.counter_bonus
            } else {
                1.0
            };
            *taken += damage * (target.hp_left() / total_hp) * counter;
        }
    }
    taken
}

/// Resolves a fight between forces without bonuses.
pub fn resolve(
    attacker: &[Stack],
    defender: &[Stack],
    config: &GameConfig,
    seed: u64,
) -> BattleReport {
    let none = Bonuses::default();
    resolve_with(attacker, defender, (&none, &none), config, seed)
}

impl BattleReport {
    /// Fights the same fight again. With the config it was fought under,
    /// the result equals this report.
    pub fn replay(&self, config: &GameConfig) -> BattleReport {
        let bonuses = (&self.attacker_bonus, &self.defender_bonus);
        resolve_with(&self.attacker, &self.defender, bonuses, config, self.seed)
    }
}

/// Resolves a fight. `bonuses` are the attacker's and the defender's.
/// Empty stacks are allowed and never matter.
pub fn resolve_with(
    attacker: &[Stack],
    defender: &[Stack],
    bonuses: (&Bonuses, &Bonuses),
    config: &GameConfig,
    seed: u64,
) -> BattleReport {
    let mut rng = Rng::new(seed);
    let mut attackers = side(attacker, bonuses.0, config);
    let mut defenders = side(defender, bonuses.1, config);
    let mut rounds = Vec::new();

    for _ in 0..config.combat.max_rounds {
        if hp_left(&attackers) <= WIPED_OUT || hp_left(&defenders) <= WIPED_OUT {
            break;
        }
        // Both sides strike at the same time, from where they stood.
        let on_defenders = strike(&attackers, &defenders, config, &mut rng);
        let on_attackers = strike(&defenders, &attackers, config, &mut rng);
        for (fighter, damage) in defenders.iter_mut().zip(&on_defenders) {
            fighter.damage_taken += damage;
        }
        for (fighter, damage) in attackers.iter_mut().zip(&on_attackers) {
            fighter.damage_taken += damage;
        }
        rounds.push(Round {
            attacker_damage: on_defenders.iter().sum(),
            defender_damage: on_attackers.iter().sum(),
            attacker_alive: attackers.iter().map(Fighter::alive).collect(),
            defender_alive: defenders.iter().map(Fighter::alive).collect(),
        });
    }

    let attacker_standing = hp_left(&attackers) > WIPED_OUT;
    let defender_standing = hp_left(&defenders) > WIPED_OUT;
    // The defender wins every tie: both standing at the end, or both wiped out.
    let attacker_won = attacker_standing && !defender_standing;
    // The side that is wiped out loses everything it brought.
    let losses = |side: &[Fighter], standing: bool| {
        side.iter()
            .map(|fighter| {
                if standing {
                    fighter.lost()
                } else {
                    fighter.stack.count
                }
            })
            .collect()
    };
    BattleReport {
        seed,
        attacker: attacker.to_vec(),
        defender: defender.to_vec(),
        attacker_bonus: *bonuses.0,
        defender_bonus: *bonuses.1,
        attacker_won,
        attacker_losses: losses(&attackers, attacker_standing),
        defender_losses: losses(&defenders, defender_standing),
        rounds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Branch;

    fn stack(branch: Branch, level: u8, count: u32) -> Stack {
        Stack {
            branch,
            level,
            special: false,
            count,
        }
    }

    fn army(level: u8, count: u32) -> Stack {
        stack(Branch::Army, level, count)
    }

    #[test]
    fn stats_grow_by_the_growth_factor_and_the_special_multiplier() {
        let config = GameConfig::default();
        assert_eq!(unit_hp(&config, &army(1, 1)), 100.0);
        assert!((unit_hp(&config, &army(3, 1)) - 484.0).abs() < 1e-9);
        assert!((unit_attack(&config, &army(2, 1)) - 22.0).abs() < 1e-9);
        let special = Stack {
            special: true,
            ..army(1, 1)
        };
        assert_eq!(unit_hp(&config, &special), 150.0);
    }

    #[test]
    fn the_same_seed_gives_the_same_report() {
        let config = GameConfig::default();
        let (a, d) = ([army(2, 5), army(1, 3)], [army(1, 20)]);
        let first = resolve(&a, &d, &config, 99);
        assert_eq!(first, resolve(&a, &d, &config, 99));
        assert_ne!(first.rounds, resolve(&a, &d, &config, 100).rounds);
    }

    #[test]
    fn a_report_survives_json_exactly() {
        let config = GameConfig::default();
        let report = resolve(&[army(2, 5)], &[army(1, 9)], &config, 5);
        let json = serde_json::to_string(&report).unwrap();
        assert_eq!(serde_json::from_str::<BattleReport>(&json).unwrap(), report);
    }

    #[test]
    fn a_much_stronger_side_wins_without_losses() {
        let config = GameConfig::default();
        let report = resolve(&[army(4, 8)], &[army(1, 2)], &config, 1);
        assert!(report.attacker_won);
        assert_eq!(report.attacker_losses, [0]);
        assert_eq!(report.defender_losses, [2]);
        assert_eq!(report.rounds.len(), 1);
    }

    #[test]
    fn a_fight_undecided_after_the_last_round_goes_to_the_defender() {
        let config = GameConfig::default();
        // Equal sides cannot finish each other in ten rounds.
        let report = resolve(&[army(1, 100)], &[army(1, 100)], &config, 3);
        assert_eq!(report.rounds.len(), 10);
        assert!(!report.attacker_won);
        // Neither was wiped out, so both keep their survivors.
        assert!(report.attacker_losses[0] < 100);
        assert!(report.defender_losses[0] < 100);
    }

    #[test]
    fn the_loser_loses_everything() {
        let config = GameConfig::default();
        let report = resolve(&[army(1, 2)], &[army(3, 6)], &config, 3);
        assert!(!report.attacker_won);
        assert_eq!(report.attacker_losses, [2]);
        assert_eq!(report.defender_losses, [0]);
    }

    #[test]
    fn the_counter_triangle_decides_an_even_fight() {
        let mut config = GameConfig::default();
        config.combat.damage_variance = 0.0;
        config.combat.max_rounds = 50;
        let pairs = [
            (Branch::Army, Branch::Air),
            (Branch::Air, Branch::Navy),
            (Branch::Navy, Branch::Army),
        ];
        for (strong, weak) in pairs {
            let report = resolve(&[stack(strong, 1, 10)], &[stack(weak, 1, 10)], &config, 0);
            assert!(report.attacker_won, "{strong:?} should beat {weak:?}");
            let report = resolve(&[stack(weak, 1, 10)], &[stack(strong, 1, 10)], &config, 0);
            assert!(!report.attacker_won, "{weak:?} should lose to {strong:?}");
        }
    }

    #[test]
    fn damage_is_split_in_proportion_to_remaining_hit_points() {
        let mut config = GameConfig::default();
        config.combat.damage_variance = 0.0;
        config.combat.max_rounds = 1;
        // 100 damage against 300 + 100 hit points: 75 and 25.
        let report = resolve(&[army(1, 10)], &[army(1, 3), army(1, 1)], &config, 0);
        assert_eq!(report.rounds[0].attacker_damage, 100.0);
        // The single unit took 25 of its 100 hit points and stands.
        assert_eq!(report.rounds[0].defender_alive, [3, 1]);
    }

    #[test]
    fn variance_stays_within_five_percent() {
        let config = GameConfig::default();
        for seed in 0..200 {
            let report = resolve(&[army(1, 10)], &[army(1, 1000)], &config, seed);
            let damage = report.rounds[0].attacker_damage;
            assert!((95.0..=105.0).contains(&damage), "{damage}");
        }
    }
    #[test]
    fn bonuses_make_units_stronger_and_are_kept_for_the_replay() {
        let config = GameConfig::default();
        let mut bonus = Bonuses::default();
        bonus.attack.army = 0.5;
        bonus.hp.army = 1.0;
        let none = Bonuses::default();
        // Even forces: the defender wins the tie without bonuses...
        let plain = resolve(&[army(1, 10)], &[army(1, 10)], &config, 7);
        assert!(!plain.attacker_won);
        // ...and loses to an attacker with better weapons and armour.
        let boosted = resolve_with(&[army(1, 10)], &[army(1, 10)], (&bonus, &none), &config, 7);
        assert!(boosted.attacker_won);
        assert!(boosted.rounds[0].attacker_damage > plain.rounds[0].attacker_damage * 1.4);
        assert_eq!(boosted.replay(&config), boosted);
        // A report stored before bonuses existed reads as having none.
        let mut json = serde_json::to_value(&plain).unwrap();
        json.as_object_mut().unwrap().remove("attacker_bonus");
        assert_eq!(serde_json::from_value::<BattleReport>(json).unwrap(), plain);
    }
}
