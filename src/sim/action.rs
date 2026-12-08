//! Player actions that drive the simulation.
//!
//! The UI maps keys to [`Action`] values; the simulation never sees key codes.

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
}
