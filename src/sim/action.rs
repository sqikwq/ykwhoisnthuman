//! Player actions that drive the simulation.
//!
//! The UI maps keys to [`Action`] values; the simulation never sees key codes.

use crate::sim::item::Slot;

/// One player action, resolved by [`World::step`](crate::sim::world::World::step).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Move one tile (or bump-attack a monster standing on `target`).
    Move {
        /// Horizontal delta (-1, 0, or 1).
        dx: i32,
        /// Vertical delta (-1, 0, or 1).
        dy: i32,
    },
    /// Spend one turn without moving.
    Wait,
    /// Descend when standing on downstairs.
    Descend,
    /// Pick up the item under the player.
    Pickup,
    /// Use the inventory item at the given index.
    Use(usize),
    /// Equip the inventory item at the given index.
    Equip(usize),
    /// Drop the inventory item at the given index.
    Drop(usize),
    /// Remove the item worn in the given slot back into the inventory.
    Unequip(Slot),
}
