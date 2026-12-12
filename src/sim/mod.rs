//! Deterministic, UI-independent simulation.
//!
//! Modules here must never import `ratatui` or `crossterm`. All state changes
//! are driven by [`world::World`] and all randomness by [`rng::GameRng`].

pub mod action;
pub mod ai;
pub mod biome;
#[cfg(test)]
pub mod bot;
pub mod combat;
pub mod entity;
pub mod event;
pub mod item;
pub mod map;
pub mod point;
pub mod procgen;
pub mod progression;
pub mod rng;
pub mod skills;
pub mod spawn;
pub mod status;
pub mod vault;
pub mod world;
