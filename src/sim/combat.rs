//! Combat damage formula.
//!
//! Damage is fully deterministic for a given RNG state: one roll for the
//! variance, one roll for the critical chance.

use crate::sim::rng::GameRng;

/// Critical strike chance, in percent.
const CRIT_PERCENT: u8 = 10;

/// Rolls damage and a critical flag for one attack.
///
/// `dmg = (attack - defense / 2).max(1) + rng.range(-2, 3)`, clamped to at
/// least `1`; a critical hit doubles the result.
pub fn damage(rng: &mut GameRng, attack: i32, defense: i32) -> (i32, bool) {
    let base = (attack - defense / 2).max(1);
    let rolled = (base + rng.range(-2, 3)).max(1);
    let crit = rng.chance(CRIT_PERCENT);

    let damage = if crit { rolled * 2 } else { rolled };
    (damage, crit)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Damage without a critical strike stays inside the formula's range.
    #[test]
    fn damage_stays_within_the_expected_range() {
        let mut rng = GameRng::new(11);

        for _ in 0..500 {
            let (damage, _) = damage(&mut rng, 10, 4);

            assert!((1..=20).contains(&damage), "damage {damage} out of range");
        }
    }

    #[test]
    fn damage_is_never_below_one() {
        let mut rng = GameRng::new(3);

        for _ in 0..200 {
            let (damage, _) = damage(&mut rng, 0, 100);

            assert!(damage >= 1, "damage {damage} was below one");
        }
    }

    /// The same seed reproduces the same sequence of rolls.
    #[test]
    fn damage_is_deterministic_for_the_same_seed() {
        let mut a = GameRng::new(2024);
        let mut b = GameRng::new(2024);

        for _ in 0..64 {
            assert_eq!(damage(&mut a, 7, 2), damage(&mut b, 7, 2));
        }
    }

    /// A critical strike doubles the rolled value; the RNG stream order is
    /// `range` first, `chance` second.
    #[test]
    fn critical_hits_double_the_damage() {
        let mut rng = GameRng::new(99);
        let mut reference = GameRng::new(99);

        for _ in 0..200 {
            let (damage, crit) = damage(&mut rng, 12, 5);

            let base = 12 - 5 / 2;
            let rolled = (base + reference.range(-2, 3)).max(1);
            let expected_crit = reference.chance(10);
            let expected = if expected_crit { rolled * 2 } else { rolled };

            assert_eq!(crit, expected_crit);
            assert_eq!(damage, expected);
        }
    }
}
