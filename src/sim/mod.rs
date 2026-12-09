//! Deterministic, UI-independent simulation.
//!
//! Modules here must never import `ratatui` or `crossterm`. All state changes
//! are driven by [`world::World`] and all randomness by [`rng::GameRng`].
//!
//! TODO(M5): skills, perks, and status effects.

pub mod action;
pub mod ai;
pub mod combat;
pub mod entity;
pub mod event;
pub mod item;
pub mod map;
pub mod point;
pub mod procgen;
pub mod rng;
pub mod spawn;
pub mod world;
