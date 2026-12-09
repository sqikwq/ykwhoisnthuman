//! Simulation events.
//!
//! Events carry data only, never rendered text: the UI decides how to phrase
//! and color them. Monster fields hold the display name from the TOML content;
//! item fields hold the name the player currently perceives.

use crate::content::Effect;
use crate::sim::item::Slot;

/// Something that happened during one simulation step.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// The player picked an item up.
    ItemPicked {
        /// Name shown for the item at the moment it was picked up.
        display_name: String,
    },
    /// The player used a consumable.
    ItemUsed {
        /// Name shown for the item before identification.
        display_name: String,
        /// Effect that was applied.
        effect: Effect,
    },
    /// The player equipped an item.
    ItemEquipped {
        /// Display name of the equipped item.
        display_name: String,
        /// Slot the item went into.
        slot: Slot,
    },
    /// The player dropped an item.
    ItemDropped {
        /// Name shown for the item at the moment it was dropped.
        display_name: String,
    },
    /// An item became known to the player.
    ItemIdentified {
        /// Stable content id, recorded in the persistent profile.
        id: &'static str,
        /// True name of the newly identified item.
        real_name: String,
    },
    /// A healing effect restored hit points.
    Healed {
        /// Hit points actually restored.
        amount: i32,
    },
    /// The inventory cannot hold another item.
    InventoryFull,
    /// There is no item under the player.
    NothingHere,
    /// An item or effect did nothing.
    NoEffect,
}
