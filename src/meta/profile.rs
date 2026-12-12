//! Persistent player profile.
//!
//! The profile survives death and restarts: it records which item templates the
//! player has identified across all runs, how those runs ended, and the insights
//! and permanent upgrades earned along the way. It is stored next to the run
//! save and written atomically, so a crash never truncates it.
//!
//! A missing profile falls back to the empty default. A corrupt one is moved
//! to a timestamped backup and reported, so the caller can warn and start with
//! a fresh profile instead of silently losing the reason.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::content;
use crate::sim::progression::Bonuses;

/// Current profile format version.
pub const PROFILE_VERSION: u32 = 3;
/// Kills of one species needed before the bestiary reveals its weakness.
pub const WEAKNESS_KILLS: u32 = 3;
/// Name of the profile document.
const PROFILE_FILE: &str = "profile.json";
/// Temporary file used for the atomic rename.
const PROFILE_TMP: &str = "profile.json.tmp";
/// Prefix used when moving an unreadable profile aside.
const PROFILE_CORRUPT_PREFIX: &str = "profile.corrupt-";

/// Run-independent player knowledge and meta-progression.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Format version, used for future migrations.
    #[serde(default)]
    pub version: u32,
    /// Item template ids identified in any past run.
    #[serde(default)]
    pub known_items: BTreeSet<String>,
    /// Monster kills per species id, feeding the persistent bestiary.
    #[serde(default)]
    pub seen_monsters: BTreeMap<String, u32>,
    /// Number of finished runs recorded so far.
    #[serde(default)]
    pub runs: u32,
    /// Deepest floor ever reached.
    #[serde(default)]
    pub best_depth: u32,
    /// Most kills in a single run.
    #[serde(default)]
    pub best_kills: u32,
    /// Kills summed over every recorded run.
    #[serde(default)]
    pub total_kills: u64,
    /// Insight currency available to spend on upgrades.
    #[serde(default)]
    pub insights: u32,
    /// Purchased upgrade levels, keyed by upgrade id. Zero means "not bought".
    #[serde(default)]
    pub upgrades: BTreeMap<String, u32>,
    /// Summary of the most recent finished run.
    #[serde(default)]
    pub last_run: Option<RunRecord>,
}

/// Summary of one finished run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    /// Deepest floor reached during the run.
    pub depth: u32,
    /// Monsters killed during the run.
    pub kills: u32,
    /// Turns elapsed.
    pub turns: u64,
    /// Insights awarded for the run.
    pub insights_earned: u32,
    /// Run seed, so a report can point back at the exact dungeon.
    pub seed: u64,
    /// Stable death cause id: `"monster"` or `"status:<id>"`.
    pub cause: String,
}

impl RunRecord {
    /// Builds a record, deriving the insight reward from depth and kills.
    pub fn new(depth: u32, kills: u32, turns: u64, seed: u64, cause: impl Into<String>) -> Self {
        Self {
            depth,
            kills,
            turns,
            insights_earned: insights_earned(depth, kills),
            seed,
            cause: cause.into(),
        }
    }
}

/// Insight reward for a run.
///
/// Every run is worth at least one insight so a quick death still moves the
/// meta-progression forward.
pub fn insights_earned(depth: u32, kills: u32) -> u32 {
    (depth + kills / 2).max(1)
}

/// Price of upgrading from `level` to the next level, saturating on overflow.
fn level_cost(cost: u32, level: u32) -> u32 {
    cost.saturating_mul(level.saturating_add(1))
}

/// Meta-progression summary returned after a run is recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathReport {
    /// Insights earned by this run.
    pub insights_earned: u32,
    /// Insight balance after the reward.
    pub total_insights: u32,
    /// Deepest floor after this run.
    pub best_depth: u32,
    /// Most kills in a single run after this run.
    pub best_kills: u32,
    /// Whether this run set a new depth record.
    pub new_best_depth: bool,
    /// Whether this run set a new kills record.
    pub new_best_kills: bool,
    /// Total number of recorded runs after this run.
    pub runs: u32,
}

/// Why an upgrade cannot be bought.
///
/// The variants carry no text: the UI translates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuyError {
    /// No upgrade with that id exists.
    Unknown,
    /// The upgrade is already at its maximum level.
    MaxLevel,
    /// A required upgrade has not reached the needed level.
    Locked,
    /// The player cannot afford the next level.
    NotEnoughInsights,
}

impl Profile {
    /// Creates an empty profile at the current format version.
    pub fn new() -> Self {
        Self {
            version: PROFILE_VERSION,
            ..Self::default()
        }
    }

    /// Current level of `id`, or zero when it was never bought.
    pub fn upgrade_level(&self, id: &str) -> u32 {
        self.upgrades.get(id).copied().unwrap_or(0)
    }

    /// Number of times `id` has been killed across every recorded run.
    pub fn monster_kills(&self, id: &str) -> u32 {
        self.seen_monsters.get(id).copied().unwrap_or(0)
    }

    /// Records one kill of the monster species `id`.
    ///
    /// The bestiary reads these counters; the caller persists the profile.
    pub fn record_kill(&mut self, id: &str) {
        let kills = self.seen_monsters.entry(id.to_owned()).or_insert(0);
        *kills = kills.saturating_add(1);
    }

    /// Price of the next level of `id`, or `None` when unknown or maxed.
    pub fn next_cost(&self, id: &str) -> Option<u32> {
        let template = content::upgrade(id)?;
        let level = self.upgrade_level(id);

        (level < template.max_level).then(|| level_cost(template.cost, level))
    }

    /// Sums the bonuses of every purchased upgrade.
    ///
    /// Unknown ids are ignored so a profile written by a newer build never
    /// breaks an older one.
    pub fn bonuses(&self) -> Bonuses {
        let mut bonuses = Bonuses::default();

        for (id, &level) in &self.upgrades {
            if level == 0 {
                continue;
            }
            let Some(template) = content::upgrade(id) else {
                continue;
            };
            let level = level as i32;

            bonuses.max_hp += template.max_hp * level;
            bonuses.attack += template.attack * level;
            bonuses.defense += template.defense * level;
        }

        bonuses
    }

    /// Checks whether `id` can be bought right now.
    pub fn can_buy(&self, id: &str) -> Result<(), BuyError> {
        let Some(template) = content::upgrade(id) else {
            return Err(BuyError::Unknown);
        };
        let level = self.upgrade_level(id);

        if level >= template.max_level {
            return Err(BuyError::MaxLevel);
        }

        if let Some(requirement) = &template.requires
            && self.upgrade_level(&requirement.id) < requirement.level
        {
            return Err(BuyError::Locked);
        }

        if self.insights < level_cost(template.cost, level) {
            return Err(BuyError::NotEnoughInsights);
        }

        Ok(())
    }

    /// Buys the next level of `id`, deducting its cost.
    pub fn buy(&mut self, id: &str) -> Result<(), BuyError> {
        self.can_buy(id)?;

        let Some(template) = content::upgrade(id) else {
            return Err(BuyError::Unknown);
        };
        let level = self.upgrade_level(id);

        self.insights = self
            .insights
            .saturating_sub(level_cost(template.cost, level));
        self.upgrades.insert(id.to_owned(), level + 1);

        Ok(())
    }

    /// Records a finished run and returns the report shown on the death screen.
    pub fn record_run(&mut self, record: RunRecord) -> DeathReport {
        let new_best_depth = record.depth > self.best_depth;
        let new_best_kills = record.kills > self.best_kills;

        self.runs = self.runs.saturating_add(1);
        self.total_kills = self.total_kills.saturating_add(u64::from(record.kills));
        self.best_depth = self.best_depth.max(record.depth);
        self.best_kills = self.best_kills.max(record.kills);
        self.insights = self.insights.saturating_add(record.insights_earned);
        self.last_run = Some(record.clone());

        DeathReport {
            insights_earned: record.insights_earned,
            total_insights: self.insights,
            best_depth: self.best_depth,
            best_kills: self.best_kills,
            new_best_depth,
            new_best_kills,
            runs: self.runs,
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

    /// Loads the profile, or the empty default when it is missing.
    ///
    /// A version newer than [`PROFILE_VERSION`] is rejected, while older
    /// documents (including a missing `version`, read as v1) migrate in place
    /// by filling defaults. A corrupt document is moved to a timestamped backup
    /// and reported; an unreadable file is reported as an error.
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
            Ok(mut profile) => {
                // A missing version field deserializes as 0; treat it as v1.
                let version = profile.version.max(1);

                if version > PROFILE_VERSION {
                    return Err(anyhow!(
                        "unsupported profile version {version} (supported 1..={PROFILE_VERSION})"
                    ));
                }

                profile.version = PROFILE_VERSION;
                Ok(profile)
            }
            Err(error) => {
                let backup = backup_corrupt_profile(&path)?;
                Err(anyhow!(
                    "corrupt profile file {}: {error} (moved to {})",
                    path.display(),
                    backup.display()
                ))
            }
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

/// Moves an unreadable profile aside without overwriting earlier backups.
fn backup_corrupt_profile(path: &Path) -> Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let mut candidate = dir.join(format!("{PROFILE_CORRUPT_PREFIX}{secs}.json"));
    let mut counter = 1;

    while candidate.exists() {
        candidate = dir.join(format!("{PROFILE_CORRUPT_PREFIX}{secs}-{counter}.json"));
        counter += 1;
    }

    fs::rename(path, &candidate)
        .with_context(|| format!("back up corrupt profile to {}", candidate.display()))?;

    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sim::world::World;
    use crate::test_util::TempDir;

    fn sample_record(depth: u32, kills: u32, turns: u64) -> RunRecord {
        RunRecord::new(depth, kills, turns, 7, "monster")
    }

    #[test]
    fn missing_profile_is_empty() {
        let dir = TempDir::new("profile-missing");
        let store = ProfileStore::new(dir.path());

        let profile = store.load().expect("missing profile loads");

        assert!(profile.known_items.is_empty());
        assert_eq!(profile.version, PROFILE_VERSION);
        assert_eq!(profile.runs, 0);
        assert_eq!(profile.insights, 0);
        assert!(profile.last_run.is_none());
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
    fn profile_v2_roundtrips_every_meta_field() {
        let dir = TempDir::new("profile-v2");
        let store = ProfileStore::new(dir.path());
        let mut profile = Profile::new();
        profile.known_items.insert("potion_healing".to_owned());
        profile.runs = 3;
        profile.best_depth = 5;
        profile.best_kills = 6;
        profile.total_kills = 20;
        profile.insights = 11;
        profile.upgrades.insert("vitality".to_owned(), 2);
        profile.seen_monsters.insert("rat".to_owned(), 4);
        profile.last_run = Some(RunRecord::new(4, 5, 120, 9, "status:poison"));

        store.save(&profile).expect("save profile");
        let loaded = store.load().expect("load profile");

        assert_eq!(loaded, profile);
        assert_eq!(loaded.version, PROFILE_VERSION);
        assert_eq!(
            loaded.last_run.as_ref().map(|run| run.cause.as_str()),
            Some("status:poison")
        );
    }

    #[test]
    fn version_one_profile_migrates_with_defaults() {
        let dir = TempDir::new("profile-v1");
        let store = ProfileStore::new(dir.path());
        fs::write(
            dir.path().join(PROFILE_FILE),
            r#"{"version":1,"known_items":["potion_healing"]}"#,
        )
        .expect("write v1 profile");

        let profile = store.load().expect("v1 migrates");

        assert_eq!(profile.version, PROFILE_VERSION);
        assert!(profile.known_items.contains("potion_healing"));
        assert_eq!(profile.runs, 0);
        assert_eq!(profile.best_depth, 0);
        assert_eq!(profile.best_kills, 0);
        assert_eq!(profile.total_kills, 0);
        assert_eq!(profile.insights, 0);
        assert!(profile.upgrades.is_empty());
        assert!(profile.last_run.is_none());
    }

    #[test]
    fn corrupt_profile_is_backed_up_and_reported() {
        let dir = TempDir::new("profile-corrupt");
        let store = ProfileStore::new(dir.path());
        fs::write(dir.path().join(PROFILE_FILE), "{ broken").expect("write corrupt profile");

        let error = store.load().expect_err("corrupt profile must fail");
        assert!(error.to_string().contains("corrupt"), "error was {error}");

        let backups: Vec<_> = fs::read_dir(dir.path())
            .expect("read dir")
            .map(|entry| entry.expect("entry").file_name())
            .filter(|name| name.to_string_lossy().starts_with(PROFILE_CORRUPT_PREFIX))
            .collect();

        assert_eq!(backups.len(), 1, "backups were {backups:?}");
        assert!(!dir.path().join(PROFILE_FILE).exists());
    }

    #[test]
    fn unreadable_profile_returns_an_error() {
        let dir = TempDir::new("profile-unreadable");
        let store = ProfileStore::new(dir.path());
        // A directory cannot be read as a file; load must report, not panic.
        fs::create_dir_all(dir.path().join(PROFILE_FILE)).expect("create blocking directory");

        assert!(store.load().is_err());
    }

    #[test]
    fn missing_version_migrates_as_v1() {
        let dir = TempDir::new("profile-v0");
        let store = ProfileStore::new(dir.path());
        fs::write(
            dir.path().join(PROFILE_FILE),
            r#"{"known_items":["potion_healing"]}"#,
        )
        .expect("write v0 profile");

        let profile = store.load().expect("v0 migrates");

        assert_eq!(profile.version, PROFILE_VERSION);
        assert!(profile.known_items.contains("potion_healing"));
        assert_eq!(profile.runs, 0);
    }

    #[test]
    fn version_two_profile_loads_unchanged() {
        let dir = TempDir::new("profile-v2-load");
        let store = ProfileStore::new(dir.path());
        fs::write(
            dir.path().join(PROFILE_FILE),
            r#"{"version":2,"known_items":[],"runs":4,"best_depth":6,"best_kills":3,"total_kills":12,"insights":9,"upgrades":{"vitality":1},"last_run":null}"#,
        )
        .expect("write v2 profile");

        let profile = store.load().expect("v2 loads");

        assert_eq!(profile.version, PROFILE_VERSION);
        assert_eq!(profile.runs, 4);
        assert_eq!(profile.best_depth, 6);
        assert_eq!(profile.best_kills, 3);
        assert_eq!(profile.total_kills, 12);
        assert_eq!(profile.insights, 9);
        assert_eq!(profile.upgrade_level("vitality"), 1);
    }

    #[test]
    fn version_two_profile_migrates_to_v3_with_an_empty_bestiary() {
        let dir = TempDir::new("profile-v2-migrate");
        let store = ProfileStore::new(dir.path());
        fs::write(
            dir.path().join(PROFILE_FILE),
            r#"{"version":2,"known_items":["potion_healing"],"runs":4,"best_depth":6,"best_kills":3,"total_kills":12,"insights":9,"upgrades":{"vitality":1},"last_run":null}"#,
        )
        .expect("write v2 profile");

        let profile = store.load().expect("v2 migrates");

        assert_eq!(profile.version, PROFILE_VERSION);
        assert_eq!(profile.runs, 4);
        assert_eq!(profile.upgrade_level("vitality"), 1);
        assert!(profile.seen_monsters.is_empty());

        // The migrated document round-trips at the new version.
        store.save(&profile).expect("save migrated profile");
        let reloaded = store.load().expect("migrated profile loads");
        assert_eq!(reloaded, profile);
    }

    #[test]
    fn record_kill_counts_each_species() {
        let mut profile = Profile::new();

        assert_eq!(profile.monster_kills("rat"), 0);

        profile.record_kill("rat");
        profile.record_kill("rat");
        profile.record_kill("crypt_lich");

        assert_eq!(profile.monster_kills("rat"), 2);
        assert_eq!(profile.monster_kills("crypt_lich"), 1);
        assert_eq!(profile.monster_kills("ghoul"), 0);
        assert_eq!(WEAKNESS_KILLS, 3);
    }

    #[test]
    fn future_profile_version_is_rejected() {
        let dir = TempDir::new("profile-v4");
        let store = ProfileStore::new(dir.path());
        fs::write(
            dir.path().join(PROFILE_FILE),
            format!(r#"{{"version":{}}}"#, PROFILE_VERSION + 1),
        )
        .expect("write future profile");

        let error = store.load().expect_err("future versions must be rejected");
        let text = error.to_string();

        assert!(text.contains("version"), "error was {text}");
        assert!(
            text.contains(&(PROFILE_VERSION + 1).to_string()),
            "error was {text}"
        );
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

    #[test]
    fn insights_formula_has_a_floor_of_one() {
        assert_eq!(insights_earned(1, 0), 1);
        assert_eq!(insights_earned(0, 1), 1);
        assert_eq!(insights_earned(3, 4), 5);
        assert_eq!(insights_earned(10, 20), 20);
    }

    #[test]
    fn record_run_updates_records_insights_and_last_run() {
        let mut profile = Profile::new();

        let report = profile.record_run(sample_record(3, 4, 50));

        assert_eq!(report.runs, 1);
        assert_eq!(report.insights_earned, 5);
        assert_eq!(report.total_insights, 5);
        assert_eq!(report.best_depth, 3);
        assert_eq!(report.best_kills, 4);
        assert!(report.new_best_depth);
        assert!(report.new_best_kills);
        assert_eq!(profile.runs, 1);
        assert_eq!(profile.total_kills, 4);
        assert_eq!(profile.insights, 5);
        assert_eq!(profile.last_run.as_ref().map(|run| run.depth), Some(3));
        assert_eq!(
            profile.last_run.as_ref().map(|run| run.cause.as_str()),
            Some("monster")
        );
    }

    #[test]
    fn record_run_keeps_previous_bests() {
        let mut profile = Profile::new();
        profile.record_run(sample_record(5, 6, 100));

        let report = profile.record_run(sample_record(2, 1, 30));

        assert!(!report.new_best_depth);
        assert!(!report.new_best_kills);
        assert_eq!(report.best_depth, 5);
        assert_eq!(report.best_kills, 6);
        assert_eq!(report.runs, 2);
        assert_eq!(profile.total_kills, 7);
        assert_eq!(profile.last_run.map(|run| run.depth), Some(2));
    }

    #[test]
    fn upgrade_cost_grows_with_each_level() {
        let mut profile = Profile::new();
        profile.insights = 20;

        assert_eq!(profile.next_cost("vitality"), Some(2));
        profile.buy("vitality").expect("first level");
        assert_eq!(profile.next_cost("vitality"), Some(4));
        profile.buy("vitality").expect("second level");
        assert_eq!(profile.next_cost("vitality"), Some(6));
        profile.buy("vitality").expect("third level");
        assert_eq!(profile.next_cost("vitality"), None);
        assert_eq!(profile.next_cost("missing"), None);
    }

    #[test]
    fn buying_requires_insights_prerequisites_and_level_room() {
        let mut profile = Profile::new();

        assert_eq!(
            profile.can_buy("vitality"),
            Err(BuyError::NotEnoughInsights)
        );
        profile.insights = 100;
        assert_eq!(profile.can_buy("might"), Err(BuyError::Locked));
        assert_eq!(profile.can_buy("vitality"), Ok(()));

        profile.buy("vitality").expect("unlocks might");
        assert_eq!(profile.can_buy("might"), Ok(()));

        profile.upgrades.insert("vitality".to_owned(), 3);
        assert_eq!(profile.can_buy("vitality"), Err(BuyError::MaxLevel));
        assert_eq!(profile.can_buy("unknown"), Err(BuyError::Unknown));
    }

    #[test]
    fn buy_deducts_insights_and_raises_the_level() {
        let mut profile = Profile::new();
        profile.insights = 7;

        profile.buy("vitality").expect("first level");
        assert_eq!(profile.upgrade_level("vitality"), 1);
        assert_eq!(profile.insights, 5);

        profile.buy("vitality").expect("second level");
        assert_eq!(profile.upgrade_level("vitality"), 2);
        assert_eq!(profile.insights, 1);

        assert_eq!(profile.buy("vitality"), Err(BuyError::NotEnoughInsights));
    }

    #[test]
    fn buy_succeeds_with_exactly_enough_insights() {
        let mut profile = Profile::new();
        profile.insights = 2;

        assert_eq!(profile.can_buy("vitality"), Ok(()));
        profile.buy("vitality").expect("exact balance buys");

        assert_eq!(profile.insights, 0);
        assert_eq!(profile.upgrade_level("vitality"), 1);
    }

    #[test]
    fn bonuses_sum_levels_of_purchased_upgrades() {
        let mut profile = Profile::new();
        assert_eq!(profile.bonuses(), Bonuses::default());

        profile.insights = 100;
        profile.buy("vitality").expect("vitality one");
        profile.buy("vitality").expect("vitality two");
        profile.buy("might").expect("might one");

        let bonuses = profile.bonuses();
        assert_eq!(bonuses.max_hp, 10);
        assert_eq!(bonuses.attack, 1);
        assert_eq!(bonuses.defense, 0);
    }
}
