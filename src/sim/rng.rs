//! Deterministic random number generator for the simulation.
//!
//! All randomness flows through [`GameRng`], which wraps a seeded
//! [`ChaCha8Rng`]. Re-seeding with the same value reproduces the same stream,
//! which is the backbone of deterministic runs.

use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

/// Seeded generator shared by procgen and combat.
///
/// The internal `ChaCha8Rng` state is serialized with the save game so a loaded
/// run continues the exact same random stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRng {
    rng: ChaCha8Rng,
}

impl GameRng {
    /// Creates a generator seeded with `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    /// Returns a random integer in `min..max_exclusive`.
    ///
    /// An empty or inverted range yields `min` instead of panicking.
    pub fn range(&mut self, min: i32, max_exclusive: i32) -> i32 {
        if max_exclusive <= min {
            return min;
        }

        self.rng.random_range(min..max_exclusive)
    }

    /// Returns `true` with the given percentage chance (0-100).
    pub fn chance(&mut self, percent: u8) -> bool {
        match percent {
            0 => false,
            100.. => true,
            _ => self.rng.random_range(0..100u32) < u32::from(percent),
        }
    }

    /// Picks a random element from a non-empty slice.
    ///
    /// # Panics
    ///
    /// Panics if `items` is empty. Callers only pass non-empty slices.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        debug_assert!(!items.is_empty(), "cannot pick from an empty slice");
        let index = self.rng.random_range(0..items.len());
        &items[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_produces_the_same_stream() {
        let mut a = GameRng::new(1234);
        let mut b = GameRng::new(1234);

        for _ in 0..64 {
            assert_eq!(a.range(0, 100), b.range(0, 100));
        }
    }

    #[test]
    fn chance_is_bounded() {
        let mut rng = GameRng::new(7);

        for _ in 0..100 {
            assert!(!rng.chance(0));
            assert!(rng.chance(100));
        }
    }

    #[test]
    fn empty_range_returns_min() {
        let mut rng = GameRng::new(0);

        assert_eq!(rng.range(5, 5), 5);
        assert_eq!(rng.range(5, 2), 5);
    }
}
