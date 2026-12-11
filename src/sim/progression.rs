//! Permanent meta-progression bonuses.
//!
//! Purchased profile upgrades collapse into a single [`Bonuses`] value that a
//! new run applies to the starting player. The type lives in `sim` so the world
//! can consume it without depending on the persistent profile, and it carries
//! no UI text or I/O.

/// Starting-stat bonuses granted by meta upgrades.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bonuses {
    /// Extra starting and maximum hit points.
    pub max_hp: i32,
    /// Extra starting attack rating.
    pub attack: i32,
    /// Extra starting defense rating.
    pub defense: i32,
}
