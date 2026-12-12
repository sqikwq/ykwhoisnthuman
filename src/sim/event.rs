//! Simulation events.
//!
//! Events carry data only, never rendered text: the UI decides how to phrase
//! and color them. Monster fields hold the display name from the TOML content;
//! item fields hold the name the player currently perceives.

use crate::content::Effect;
use crate::sim::item::Slot;
use crate::sim::skills::SkillId;
use crate::sim::status::StatusKind;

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
        /// Stable content id, recorded in the persistent bestiary.
        id: &'static str,
    },
    /// The player died.
    PlayerDied {
        /// Display name of the killing monster.
        killer: &'static str,
    },
    /// The player died to a lingering status effect.
    PlayerDiedByStatus {
        /// Status kind that ended the run.
        kind: StatusKind,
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
        /// Whether the item carries a curse the UI should mention.
        cursed: bool,
    },
    /// The player dropped an item.
    ItemDropped {
        /// Name shown for the item at the moment it was dropped.
        display_name: String,
    },
    /// The player removed a worn item.
    ItemUnequipped {
        /// Display name of the removed item.
        display_name: String,
        /// Slot the item was taken from.
        slot: Slot,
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
    /// A skill reached a new level.
    SkillRaised {
        /// The skill that levelled up.
        skill: SkillId,
        /// Its new level.
        level: u32,
    },
    /// A status effect was applied to the player.
    StatusApplied {
        /// Status kind that was applied.
        kind: StatusKind,
        /// Number of turns it lasts.
        turns: u32,
    },
    /// A status effect dealt damage this turn.
    StatusTicked {
        /// Status kind that ticked.
        kind: StatusKind,
        /// Damage dealt.
        damage: i32,
    },
    /// A status effect ran out.
    StatusExpired {
        /// Status kind that expired.
        kind: StatusKind,
    },
    /// The doom clock ran out on this floor.
    DoomStarted,
    /// The doom clock summoned an extra monster.
    DoomSpawn {
        /// Display name of the summoned monster.
        monster: &'static str,
    },
}
