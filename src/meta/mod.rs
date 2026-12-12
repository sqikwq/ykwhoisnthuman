//! Persistent player profile and meta-progression.
//!
//! The profile is stored independently of a single run save, so item
//! identification, records, insights, and purchased upgrades survive death and
//! restarts.

pub mod profile;

pub use profile::{
    BuyError, DeathReport, Profile, ProfileStore, RunRecord, WEAKNESS_KILLS, insights_earned,
};
