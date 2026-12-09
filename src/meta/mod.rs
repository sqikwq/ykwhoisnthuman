//! Persistent player profile and meta-progression.
//!
//! The profile is stored independently of a single run save, so item
//! identification survives death and restarts.

pub mod profile;

pub use profile::{Profile, ProfileStore};
