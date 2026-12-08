//! Simulation events.
//!
//! Events carry data only, never rendered text: the UI decides how to phrase
//! and color them. Monster fields hold the display name from the TOML content.

/// Something that happened during one simulation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The player hit a monster.
    PlayerHit {
        /// Display name of the monster.
        monster: &'static str,
        /// Damage dealt.
        damage: i32,
        /// Whether the hit was a critical strike.
        crit: bool,
    },
    /// A monster hit the player.
    MonsterHit {
        /// Display name of the monster.
        monster: &'static str,
        /// Damage dealt.
        damage: i32,
    },
    /// A monster was killed and removed from the floor.
    MonsterKilled {
        /// Display name of the monster.
        monster: &'static str,
    },
    /// The player died.
    PlayerDied {
        /// Display name of the killing monster.
        killer: &'static str,
    },
    /// The player descended to a new floor.
    Descended {
        /// The new floor number.
        floor: u32,
    },
    /// The player tried to move into a wall or off the map.
    Blocked,
}
