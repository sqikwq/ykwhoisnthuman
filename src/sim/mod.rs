//! Deterministic, UI-independent simulation.
//!
//! Modules here must never import `ratatui` or `crossterm`. All state changes
//! are driven by [`world::World`] and all randomness by [`rng::GameRng`].
//!
//! TODO(M3): combat and monster AI.
//! TODO(M4): items and inventory.
//! TODO(M5): skills, perks, and status effects.

pub mod map;
pub mod point;
pub mod procgen;
pub mod rng;
pub mod world;
