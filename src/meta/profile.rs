//! Persistent player profile.
//!
//! The profile survives death and restarts: it currently records which item
//! templates the player has identified across all runs. It is stored next to
//! the run save and written atomically, so a crash never truncates it.
//!
//! A missing or corrupt profile falls back to the empty default instead of
//! breaking the game.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Current profile format version.
pub const PROFILE_VERSION: u32 = 1;
/// Name of the profile document.
const PROFILE_FILE: &str = "profile.json";
/// Temporary file used for the atomic rename.
const PROFILE_TMP: &str = "profile.json.tmp";

/// Run-independent player knowledge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Format version, used for future migrations.
    #[serde(default)]
    pub version: u32,
    /// Item template ids identified in any past run.
    #[serde(default)]
    pub known_items: BTreeSet<String>,
}

impl Profile {
    /// Creates an empty profile at the current format version.
    pub fn new() -> Self {
        Self {
            version: PROFILE_VERSION,
            known_items: BTreeSet::new(),
        }
    }
}

/// Owns the profile directory and performs atomic reads and writes.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    dir: PathBuf,
}

impl ProfileStore {
    /// Creates a store rooted at `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Loads the profile, or the empty default when it is missing or corrupt.
    pub fn load(&self) -> Result<Profile> {
        let path = self.dir.join(PROFILE_FILE);

        let data = match fs::read_to_string(&path) {
            Ok(data) => data,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Profile::new()),
            Err(error) => {
                return Err(error).with_context(|| format!("read {}", path.display()));
            }
        };

        match serde_json::from_str::<Profile>(&data) {
            Ok(profile) => Ok(profile),
            // A corrupt profile must never prevent the game from starting.
            Err(_) => Ok(Profile::new()),
        }
    }

    /// Atomically writes the profile.
    pub fn save(&self, profile: &Profile) -> Result<()> {
        let json = serde_json::to_string_pretty(profile).context("serialize profile")?;
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("create profile directory {}", self.dir.display()))?;

        let tmp = self.dir.join(PROFILE_TMP);
        let path = self.dir.join(PROFILE_FILE);

        fs::write(&tmp, json.as_bytes()).with_context(|| format!("write {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("replace {}", path.display()))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sim::world::World;
    use crate::test_util::TempDir;

    #[test]
    fn missing_profile_is_empty() {
        let dir = TempDir::new("profile-missing");
        let store = ProfileStore::new(dir.path());

        let profile = store.load().expect("missing profile loads");

        assert!(profile.known_items.is_empty());
        assert_eq!(profile.version, PROFILE_VERSION);
    }

    #[test]
    fn profile_roundtrips_atomically() {
        let dir = TempDir::new("profile-roundtrip");
        let store = ProfileStore::new(dir.path());
        let mut profile = Profile::new();
        profile.known_items.insert("potion_healing".to_owned());

        store.save(&profile).expect("save profile");

        for entry in fs::read_dir(dir.path()).expect("read dir") {
            let name = entry.expect("entry").file_name();
            assert_ne!(
                name,
                std::ffi::OsStr::new(PROFILE_TMP),
                "temp file left behind"
            );
        }

        let json = fs::read_to_string(dir.path().join(PROFILE_FILE)).expect("read profile");
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(value["version"], PROFILE_VERSION);

        let loaded = store.load().expect("load profile");
        assert_eq!(loaded, profile);
    }

    #[test]
    fn corrupt_profile_falls_back_to_default() {
        let dir = TempDir::new("profile-corrupt");
        let store = ProfileStore::new(dir.path());
        fs::write(dir.path().join(PROFILE_FILE), "{ broken").expect("write corrupt profile");

        let profile = store.load().expect("corrupt profile must not fail");
        assert!(profile.known_items.is_empty());
    }

    #[test]
    fn identified_items_are_known_to_new_worlds() {
        let dir = TempDir::new("profile-known");
        let store = ProfileStore::new(dir.path());
        let mut profile = Profile::new();
        profile.known_items.insert("potion_healing".to_owned());
        store.save(&profile).expect("save profile");

        let loaded = store.load().expect("load profile");
        let world = World::new_known(7, &loaded.known_items);

        assert_eq!(
            world.display_name("potion_healing"),
            crate::content::item("potion_healing")
                .expect("potion exists")
                .name
        );
        assert!(world.identified.contains("potion_healing"));
    }
}
