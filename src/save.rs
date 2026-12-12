//! Save and load with atomic writes and format migrations.
//!
//! Saves are JSON documents built from owned DTOs, because the simulation
//! stores `&'static str` content ids that cannot be deserialized directly.
//! Writes go to `save.json.tmp` first and are then renamed onto `save.json`,
//! which keeps a crash mid-write from destroying the previous save.
//!
//! Only living runs are saved: a dead world is deleted by the application, so
//! `save` silently skips `GameState::Dead`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};

use crate::content;
use crate::sim::entity::{AiState, Monster};
use crate::sim::item::{Equipment, GroundItem, InvItem, Slot};
use crate::sim::map::{FOV_RADIUS, MAP_HEIGHT, MAP_WIDTH, Map, Tile};
use crate::sim::point::Point;
use crate::sim::rng::GameRng;
use crate::sim::skills::{SkillId, Skills};
use crate::sim::status::{Status, StatusKind};
use crate::sim::world::{GameState, INVENTORY_MAX, Player, World, doom_for_floor, doom_rng_for};

/// Current save format version.
pub const SAVE_VERSION: u32 = 3;
/// Name of the save document.
const SAVE_FILE: &str = "save.json";
/// Temporary file used for the atomic rename.
const SAVE_TMP: &str = "save.json.tmp";
/// Application directory below the resolved data directory.
const APP_DIR: &str = "ykwhoisnthuman";

/// Owned save document. Content ids are plain strings here; the simulation
/// borrows its ids from the static catalogue instead.
#[derive(Debug, Serialize, Deserialize)]
struct SaveGame {
    version: u32,
    seed: u64,
    floor: u32,
    turn: u64,
    kills: u32,
    xp: u32,
    player: PlayerSave,
    map: MapSave,
    monsters: Vec<MonsterSave>,
    ground: Vec<GroundSave>,
    disguises: BTreeMap<String, String>,
    identified: Vec<String>,
    /// Cumulative experience per skill id. Missing in v1 saves (defaults to none).
    #[serde(default)]
    skills: BTreeMap<String, u32>,
    /// Turns left on the floor's doom clock. Missing before v3.
    #[serde(default)]
    doom_turns: u32,
    /// Doom spawn stream. Missing before v3 and derived from the floor seed.
    #[serde(default)]
    doom_rng: Option<GameRng>,
    /// Whether the doom clock already ran out on the current floor. Missing
    /// before v3.
    #[serde(default)]
    doom_started: bool,
    rng: GameRng,
    state: String,
}

/// Serializable player state.
#[derive(Debug, Serialize, Deserialize)]
struct PlayerSave {
    pos: Point,
    hp: i32,
    max_hp: i32,
    attack: i32,
    defense: i32,
    inventory: Vec<String>,
    /// Weapon, armour, accessory, ring.
    equipment: [Option<String>; 4],
    /// Active status effects. Missing in v1 saves (defaults to none).
    #[serde(default)]
    statuses: Vec<StatusSave>,
}

/// Serializable status effect.
#[derive(Debug, Serialize, Deserialize)]
struct StatusSave {
    /// Stable status id.
    kind: String,
    /// Turns left.
    remaining: u32,
}

/// Serializable map state. Visibility is recomputed on load.
#[derive(Debug, Serialize, Deserialize)]
struct MapSave {
    width: u16,
    height: u16,
    tiles: Vec<Tile>,
    explored: Vec<bool>,
}

/// Serializable monster state.
#[derive(Debug, Serialize, Deserialize)]
struct MonsterSave {
    template_id: String,
    pos: Point,
    hp: i32,
    state: AiState,
    target: Option<Point>,
}

/// Serializable ground item.
#[derive(Debug, Serialize, Deserialize)]
struct GroundSave {
    template_id: String,
    pos: Point,
}

/// Owns the save directory and performs atomic reads and writes.
#[derive(Debug, Clone)]
pub struct SaveManager {
    dir: PathBuf,
}

impl SaveManager {
    /// Creates a manager rooted at `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Resolves the platform save directory.
    ///
    /// Priority: `YKW_SAVE_DIR`, then `XDG_DATA_HOME`, then
    /// `$HOME/.local/share`, then the current directory.
    pub fn default_dir() -> PathBuf {
        let xdg = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let override_dir = std::env::var_os("YKW_SAVE_DIR").map(PathBuf::from);

        resolve_dir(xdg.as_deref(), home.as_deref(), override_dir.as_deref())
    }

    /// Returns the directory this manager writes to.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Serializes and atomically writes the run.
    ///
    /// A dead world is a no-op: permadeath deletes the save instead.
    pub fn save(&self, world: &World) -> Result<()> {
        let Some(save) = world_to_save(world) else {
            return Ok(());
        };

        let json = serde_json::to_string(&save).context("serialize save game")?;
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("create save directory {}", self.dir.display()))?;

        let tmp = self.dir.join(SAVE_TMP);
        let path = self.dir.join(SAVE_FILE);

        fs::write(&tmp, json.as_bytes()).with_context(|| format!("write {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("replace {}", path.display()))?;

        Ok(())
    }

    /// Loads the run, or returns `None` when no save exists.
    ///
    /// Unreadable JSON is moved to a timestamped `save.corrupt-*.json` backup
    /// and reported as an error so the caller can start a fresh run.
    pub fn load(&self) -> Result<Option<World>> {
        let path = self.dir.join(SAVE_FILE);

        if !path.exists() {
            return Ok(None);
        }

        let data = fs::read_to_string(&path)
            .with_context(|| format!("read save file {}", path.display()))?;

        match serde_json::from_str::<SaveGame>(&data) {
            Ok(save) => save_to_world(save)
                .with_context(|| format!("validate save file {}", path.display()))
                .map(Some),
            Err(error) => {
                let backup = backup_corrupt(&path)?;
                Err(anyhow!(
                    "corrupt save file {}: {error} (moved to {})",
                    path.display(),
                    backup.display()
                ))
            }
        }
    }

    /// Deletes the save document. A missing file is not an error.
    pub fn delete(&self) -> Result<()> {
        let path = self.dir.join(SAVE_FILE);

        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error).with_context(|| format!("remove {}", path.display())),
        }
    }
}

/// Pure directory resolution, kept separate from the environment for tests.
fn resolve_dir(xdg: Option<&Path>, home: Option<&Path>, override_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = override_dir {
        return dir.to_path_buf();
    }

    if let Some(xdg) = xdg {
        return xdg.join(APP_DIR);
    }

    if let Some(home) = home {
        return home.join(".local").join("share").join(APP_DIR);
    }

    PathBuf::from(".")
}

/// Moves a corrupt save aside without overwriting earlier backups.
fn backup_corrupt(path: &Path) -> Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let mut candidate = dir.join(format!("save.corrupt-{secs}.json"));
    let mut counter = 1;

    while candidate.exists() {
        candidate = dir.join(format!("save.corrupt-{secs}-{counter}.json"));
        counter += 1;
    }

    fs::rename(path, &candidate)
        .with_context(|| format!("back up corrupt save to {}", candidate.display()))?;

    Ok(candidate)
}

/// Converts a living world into its owned save shape.
fn world_to_save(world: &World) -> Option<SaveGame> {
    if world.is_dead() {
        return None;
    }

    Some(SaveGame {
        version: SAVE_VERSION,
        seed: world.seed,
        floor: world.floor,
        turn: world.turn,
        kills: world.kills,
        xp: world.xp,
        player: PlayerSave {
            pos: world.player.pos,
            hp: world.player.hp,
            max_hp: world.player.max_hp,
            attack: world.player.attack,
            defense: world.player.defense,
            inventory: world
                .player
                .inventory
                .iter()
                .map(|item| item.template_id.to_owned())
                .collect(),
            equipment: equipment_to_save(&world.player.equipment),
            statuses: world
                .player
                .statuses
                .iter()
                .map(|status| StatusSave {
                    kind: status.kind.id().to_owned(),
                    remaining: status.remaining,
                })
                .collect(),
        },
        map: MapSave {
            width: world.map.width(),
            height: world.map.height(),
            tiles: world.map.tiles().to_vec(),
            explored: world.map.explored().to_vec(),
        },
        monsters: world
            .monsters
            .iter()
            .map(|monster| MonsterSave {
                template_id: monster.template.id.clone(),
                pos: monster.pos,
                hp: monster.hp,
                state: monster.state,
                target: monster.target,
            })
            .collect(),
        ground: world
            .ground
            .iter()
            .map(|item| GroundSave {
                template_id: item.template_id.to_owned(),
                pos: item.pos,
            })
            .collect(),
        disguises: world
            .disguises
            .iter()
            .map(|(id, appearance)| ((*id).to_owned(), (*appearance).to_owned()))
            .collect(),
        identified: world.identified.iter().map(|id| (*id).to_owned()).collect(),
        skills: SkillId::ALL
            .iter()
            .map(|skill| (skill.id().to_owned(), world.skills.xp[skill.index()]))
            .collect(),
        rng: world.combat_rng.clone(),
        doom_turns: world.doom_turns,
        doom_rng: Some(world.doom_rng.clone()),
        doom_started: world.doom_started,
        state: "playing".to_owned(),
    })
}

/// Applies format migrations in place, rejecting unknown versions.
///
/// v1 documents lack `skills` and `statuses`; serde defaults already leave both
/// empty, which `save_to_world` turns into default skills and no active
/// statuses. v1 and v2 documents also lack the doom clock, so the migration
/// derives a fresh, not-yet-started clock for the current floor. Loading stays
/// idempotent.
fn migrate(save: &mut SaveGame) -> Result<()> {
    match save.version {
        1 | 2 => {
            save.doom_turns = doom_for_floor(save.floor);
            save.doom_rng = Some(doom_rng_for(save.seed, save.floor));
            save.doom_started = false;
            save.version = 3;
        }
        3 => {}
        version => {
            return Err(anyhow!(
                "unsupported save version {version} (supported 1..={SAVE_VERSION})"
            ));
        }
    }

    Ok(())
}

/// Validates and rebuilds a world from a save document.
fn save_to_world(mut save: SaveGame) -> Result<World> {
    migrate(&mut save)?;

    ensure!(
        save.state == "playing",
        "save holds a finished run (`{}`)",
        save.state
    );
    ensure!(
        save.map.width == MAP_WIDTH && save.map.height == MAP_HEIGHT,
        "map is {}x{}, expected {}x{}",
        save.map.width,
        save.map.height,
        MAP_WIDTH,
        MAP_HEIGHT
    );

    let cells = usize::from(MAP_WIDTH) * usize::from(MAP_HEIGHT);

    ensure!(
        save.map.tiles.len() == cells,
        "map has {} tiles, expected {cells}",
        save.map.tiles.len()
    );
    ensure!(
        save.map.explored.len() == cells,
        "map has {} explored flags, expected {cells}",
        save.map.explored.len()
    );
    ensure!(
        save.player.inventory.len() <= INVENTORY_MAX,
        "inventory holds {} items, maximum is {INVENTORY_MAX}",
        save.player.inventory.len()
    );
    ensure!(
        save.player.hp >= 0,
        "player hp {} is negative",
        save.player.hp
    );
    ensure!(
        save.player.max_hp >= 0,
        "player max hp {} is negative",
        save.player.max_hp
    );

    let mut map = Map::from_parts(
        save.map.width,
        save.map.height,
        save.map.tiles,
        save.map.explored,
    )
    .ok_or_else(|| anyhow!("map buffers do not match the declared dimensions"))?;

    ensure!(
        map.is_walkable(save.player.pos),
        "player position {} is not walkable",
        save.player.pos
    );

    // FOV is not stored: rebuild the visible mask from the loaded position.
    map.compute_fov(save.player.pos, FOV_RADIUS);

    let inventory = save
        .player
        .inventory
        .iter()
        .map(|id| resolve_item(id).map(|template_id| InvItem { template_id }))
        .collect::<Result<Vec<_>>>()?;

    let equipment = equipment_from_save(save.player.equipment)?;

    let mut monsters = Vec::with_capacity(save.monsters.len());

    for monster in save.monsters {
        let template = content::monster(&monster.template_id)
            .ok_or_else(|| anyhow!("unknown monster template `{}`", monster.template_id))?;

        ensure!(
            map.is_walkable(monster.pos),
            "monster `{}` stands on a non-walkable tile {}",
            monster.template_id,
            monster.pos
        );
        ensure!(
            monster.hp > 0,
            "monster `{}` has non-positive hp {}",
            monster.template_id,
            monster.hp
        );

        if let Some(target) = monster.target {
            ensure!(
                map.in_bounds(target),
                "monster `{}` targets an out-of-bounds tile {}",
                monster.template_id,
                target
            );
        }

        monsters.push(Monster {
            template,
            pos: monster.pos,
            hp: monster.hp,
            state: monster.state,
            target: monster.target,
        });
    }

    let mut ground = Vec::with_capacity(save.ground.len());

    for item in save.ground {
        let template_id = resolve_item(&item.template_id)?;

        ensure!(
            map.is_walkable(item.pos),
            "item `{}` lies on a non-walkable tile {}",
            item.template_id,
            item.pos
        );

        ground.push(GroundItem {
            pos: item.pos,
            template_id,
        });
    }

    let mut disguises = BTreeMap::new();
    let db = content::items();

    for (id, appearance) in save.disguises {
        let template_id = resolve_item(&id)?;
        ensure!(!appearance.is_empty(), "empty disguise for item `{id}`");
        let appearance = db
            .potion_appearances
            .iter()
            .chain(db.scroll_appearances.iter())
            .find(|candidate| candidate.as_str() == appearance)
            .map(|candidate| candidate.as_str())
            .ok_or_else(|| anyhow!("unknown disguise `{appearance}` for item `{id}`"))?;
        disguises.insert(template_id, appearance);
    }

    let mut identified = BTreeSet::new();

    for id in save.identified {
        identified.insert(resolve_item(&id)?);
    }

    // Skills and statuses are absent in v1 saves. The two loaders are
    // intentionally asymmetric: skills are content data, so unknown ids are
    // ignored for forward compatibility; statuses are simulation enums, so an
    // unknown id means a corrupt save and is rejected below.
    let mut skills = Skills::new();

    for (id, xp) in &save.skills {
        if let Some(skill) = SkillId::from_id(id) {
            skills.xp[skill.index()] = *xp;
        }
    }

    let mut statuses = Vec::with_capacity(save.player.statuses.len());

    for status in &save.player.statuses {
        let kind = StatusKind::from_id(&status.kind)
            .ok_or_else(|| anyhow!("unknown status `{}`", status.kind))?;

        ensure!(
            status.remaining > 0,
            "status `{}` has zero remaining turns",
            status.kind
        );
        statuses.push(Status {
            kind,
            remaining: status.remaining,
        });
    }

    let mut player = Player {
        pos: save.player.pos,
        hp: save.player.hp,
        max_hp: save.player.max_hp,
        attack: save.player.attack,
        defense: save.player.defense,
        inventory,
        equipment,
        statuses,
    };

    // Overflow is clamped instead of rejected: equipment bonuses may have
    // changed since the save was written, but the run must still load.
    let max_hp = player.max_hp_total().max(0);
    player.hp = player.hp.min(max_hp);

    let visibility_scratch = vec![false; usize::from(map.width()) * usize::from(map.height())];

    // A v3 document always carries its doom stream; anything older was migrated
    // above. A doctored document missing it re-derives the floor stream rather
    // than failing the whole load.
    let seed = save.seed;
    let floor = save.floor;
    let doom_rng = save.doom_rng.unwrap_or_else(|| doom_rng_for(seed, floor));

    Ok(World {
        map,
        player,
        monsters,
        ground,
        disguises,
        identified,
        floor: save.floor,
        turn: save.turn,
        seed: save.seed,
        kills: save.kills,
        xp: save.xp,
        skills,
        state: GameState::Playing,
        doom_turns: save.doom_turns,
        doom_started: save.doom_started,
        doom_rng,
        combat_rng: save.rng,
        visibility_scratch,
    })
}

/// Resolves a content id to its `'static` catalogue id.
fn resolve_item(id: &str) -> Result<&'static str> {
    content::item(id)
        .map(|template| template.id.as_str())
        .ok_or_else(|| anyhow!("unknown item template `{id}`"))
}

/// Converts worn equipment into its fixed save order.
fn equipment_to_save(equipment: &Equipment) -> [Option<String>; 4] {
    [
        equipment.weapon.map(str::to_owned),
        equipment.armor.map(str::to_owned),
        equipment.accessory.map(str::to_owned),
        equipment.ring.map(str::to_owned),
    ]
}

/// Rebuilds equipment, validating ids and slot compatibility.
fn equipment_from_save(slots: [Option<String>; 4]) -> Result<Equipment> {
    let [weapon, armor, accessory, ring] = slots;

    Ok(Equipment {
        weapon: resolve_equipment(weapon, Slot::Weapon)?,
        armor: resolve_equipment(armor, Slot::Armor)?,
        accessory: resolve_equipment(accessory, Slot::Accessory)?,
        ring: resolve_equipment(ring, Slot::Ring)?,
    })
}

/// Resolves one worn item and confirms it belongs in `slot`.
fn resolve_equipment(id: Option<String>, slot: Slot) -> Result<Option<&'static str>> {
    let Some(id) = id else {
        return Ok(None);
    };
    let template =
        content::item(&id).ok_or_else(|| anyhow!("unknown equipment template `{id}`"))?;

    ensure!(
        Equipment::slot_for(template.kind) == Some(slot),
        "item `{id}` does not fit the {slot:?} slot"
    );

    Ok(Some(template.id.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sim::action::Action;
    use crate::sim::entity::AiState;
    use crate::sim::event::Event;
    use crate::sim::item::{Equipment, Slot};
    use crate::sim::world::Cause;
    use crate::test_util::TempDir;

    fn free_points(world: &World, count: usize) -> Vec<Point> {
        let mut points = Vec::new();

        for y in 0..i32::from(world.map.height()) {
            for x in 0..i32::from(world.map.width()) {
                let point = Point::new(x, y);

                if point != world.player.pos && world.map.is_walkable(point) {
                    points.push(point);

                    if points.len() == count {
                        return points;
                    }
                }
            }
        }

        points
    }

    fn sample_world() -> World {
        let mut world = World::new(4242);
        let free = free_points(&world, 2);

        world.floor = 2;
        world.turn = 37;
        world.kills = 4;
        world.xp = 60;
        world.player.hp = 31;
        world.player.attack = 9;
        world.player.defense = 4;
        world.player.statuses = vec![
            Status::new(StatusKind::Bleed, 3),
            Status::new(StatusKind::Strength, 7),
        ];
        world.skills.xp = [80, 45, 12, 0, 120];
        world.player.inventory = vec![
            InvItem {
                template_id: "potion_healing",
            },
            InvItem {
                template_id: "rusty_sword",
            },
        ];
        world.player.equipment.weapon = Some("war_axe");
        world.player.equipment.ring = Some("ring_protection");
        world.identified.insert("potion_healing");
        world.disguises.insert("scroll_blink", "zwój z gwiazdą");
        world.ground = vec![GroundItem {
            pos: free[0],
            template_id: "leather_armor",
        }];
        world.monsters = vec![Monster {
            template: content::monster("ghoul").expect("ghoul exists"),
            pos: free[1],
            hp: 3,
            state: AiState::Flee,
            target: Some(world.player.pos),
        }];
        world.map.reveal_all();

        world
    }

    fn write_document(dir: &Path, save: &SaveGame) {
        let json = serde_json::to_string(save).expect("serialize test save");
        fs::write(dir.join(SAVE_FILE), json).expect("write test save");
    }

    #[test]
    fn roundtrip_preserves_the_run_state() {
        let dir = TempDir::new("roundtrip");
        let manager = SaveManager::new(dir.path());
        let world = sample_world();

        manager.save(&world).expect("save succeeds");
        let loaded = manager.load().expect("load succeeds").expect("save exists");

        assert_eq!(loaded.seed, world.seed);
        assert_eq!(loaded.floor, world.floor);
        assert_eq!(loaded.turn, world.turn);
        assert_eq!(loaded.kills, world.kills);
        assert_eq!(loaded.xp, world.xp);
        assert_eq!(loaded.skills, world.skills);
        assert_eq!(loaded.player.pos, world.player.pos);
        assert_eq!(loaded.player.hp, world.player.hp);
        assert_eq!(loaded.player.max_hp, world.player.max_hp);
        assert_eq!(loaded.player.attack, world.player.attack);
        assert_eq!(loaded.player.defense, world.player.defense);
        assert_eq!(loaded.player.inventory, world.player.inventory);
        assert_eq!(loaded.player.equipment, world.player.equipment);
        assert_eq!(loaded.player.statuses, world.player.statuses);
        assert_eq!(loaded.map.tiles(), world.map.tiles());
        assert_eq!(loaded.map.explored(), world.map.explored());
        assert_eq!(loaded.monsters.len(), world.monsters.len());
        assert_eq!(loaded.monsters[0].pos, world.monsters[0].pos);
        assert_eq!(loaded.monsters[0].hp, world.monsters[0].hp);
        assert_eq!(loaded.monsters[0].state, world.monsters[0].state);
        assert_eq!(loaded.monsters[0].target, world.monsters[0].target);
        assert_eq!(loaded.ground, world.ground);
        assert_eq!(loaded.disguises, world.disguises);
        assert_eq!(loaded.identified, world.identified);
        assert_eq!(loaded.doom_turns, world.doom_turns);
        assert_eq!(loaded.doom_started, world.doom_started);
        assert!(loaded.map.is_visible(loaded.player.pos));
    }

    #[test]
    fn rng_stream_continues_after_load() {
        let dir = TempDir::new("rng");
        let manager = SaveManager::new(dir.path());

        let adjacent_world = || {
            let mut world = World::new(9001);
            let neighbour = (0..i32::from(world.map.height()))
                .flat_map(|y| (0..i32::from(world.map.width())).map(move |x| Point::new(x, y)))
                .find(|&point| point != world.player.pos && world.map.is_walkable(point))
                .expect("a walkable neighbour exists");

            world.player.hp = 1_000_000;
            world.player.max_hp = 1_000_000;
            world.monsters = vec![Monster {
                template: content::monster("cultist").expect("cultist exists"),
                pos: neighbour,
                hp: 1_000_000,
                state: AiState::Chase,
                target: Some(world.player.pos),
            }];
            world.ground.clear();
            world
        };

        let mut straight = adjacent_world();
        let mut resumed = adjacent_world();

        for _ in 0..20 {
            straight.step(Action::Wait);
            resumed.step(Action::Wait);
        }

        manager.save(&resumed).expect("save succeeds");
        let mut resumed = manager.load().expect("load succeeds").expect("save exists");

        let expected: Vec<_> = (0..20).flat_map(|_| straight.step(Action::Wait)).collect();
        let actual: Vec<_> = (0..20).flat_map(|_| resumed.step(Action::Wait)).collect();

        assert_eq!(actual, expected);
        assert_eq!(resumed.player.hp, straight.player.hp);
        assert_eq!(resumed.monsters[0].hp, straight.monsters[0].hp);
        assert_eq!(resumed.turn, straight.turn);
    }

    #[test]
    fn save_is_atomic_and_overwrites() {
        let dir = TempDir::new("atomic");
        let manager = SaveManager::new(dir.path());
        let mut world = sample_world();

        manager.save(&world).expect("first save");

        for entry in fs::read_dir(dir.path()).expect("read dir") {
            let name = entry.expect("entry").file_name();
            assert_ne!(
                name,
                std::ffi::OsStr::new(SAVE_TMP),
                "temp file left behind"
            );
        }

        let path = dir.path().join(SAVE_FILE);
        let json = fs::read_to_string(&path).expect("read save");
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(value["version"], SAVE_VERSION);

        world.turn = 999;
        manager.save(&world).expect("second save");

        let loaded = manager.load().expect("load").expect("save exists");
        assert_eq!(loaded.turn, 999);
    }

    #[test]
    fn corrupt_json_is_backed_up_and_reported() {
        let dir = TempDir::new("corrupt");
        let manager = SaveManager::new(dir.path());
        fs::write(dir.path().join(SAVE_FILE), "{ definitely not json").expect("write corrupt");

        let error = manager.load().err().expect("corrupt save must fail");
        assert!(error.to_string().contains("corrupt"), "error was {error}");

        let backups: Vec<_> = fs::read_dir(dir.path())
            .expect("read dir")
            .map(|entry| entry.expect("entry").file_name())
            .filter(|name| name.to_string_lossy().starts_with("save.corrupt-"))
            .collect();

        assert_eq!(backups.len(), 1);
        assert!(!dir.path().join(SAVE_FILE).exists());
    }

    #[test]
    fn missing_save_is_not_an_error() {
        let dir = TempDir::new("missing");
        let manager = SaveManager::new(dir.path());

        assert!(manager.load().expect("load succeeds").is_none());
        manager.delete().expect("deleting a missing save is fine");
    }

    #[test]
    fn invalid_version_is_rejected() {
        let dir = TempDir::new("version");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.version = 99;
        write_document(dir.path(), &save);

        let error = manager.load().err().expect("bad version");
        let text = format!("{error:#}");
        assert!(text.contains("version"), "error was {text}");
    }

    #[test]
    fn invalid_map_dimensions_are_rejected() {
        let dir = TempDir::new("dimensions");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.map.width = MAP_WIDTH - 1;
        write_document(dir.path(), &save);

        let error = manager.load().err().expect("bad dimensions");
        let text = format!("{error:#}");
        assert!(text.contains("map is"), "error was {text}");
    }

    #[test]
    fn unknown_item_template_is_rejected() {
        let dir = TempDir::new("item-id");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.ground[0].template_id = "unknown_artifact".to_owned();
        write_document(dir.path(), &save);

        let error = manager.load().err().expect("unknown item");
        let text = format!("{error:#}");
        assert!(text.contains("unknown item template"), "error was {text}");
    }

    #[test]
    fn unknown_monster_template_is_rejected() {
        let dir = TempDir::new("monster-id");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.monsters[0].template_id = "dragon".to_owned();
        write_document(dir.path(), &save);

        let error = manager.load().err().expect("unknown monster");
        let text = format!("{error:#}");
        assert!(
            text.contains("unknown monster template"),
            "error was {text}"
        );
    }

    #[test]
    fn negative_player_hp_is_rejected() {
        let dir = TempDir::new("player-hp");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.player.hp = -5;
        write_document(dir.path(), &save);

        let error = manager.load().err().expect("negative hp must fail");
        let text = format!("{error:#}");
        assert!(text.contains("player hp"), "error was {text}");
    }

    #[test]
    fn non_positive_monster_hp_is_rejected() {
        for hp in [0, -1] {
            let dir = TempDir::new("monster-hp");
            let manager = SaveManager::new(dir.path());
            let mut save = world_to_save(&sample_world()).expect("living world");
            save.monsters[0].hp = hp;
            write_document(dir.path(), &save);

            let error = manager.load().err().expect("monster hp must fail");
            let text = format!("{error:#}");
            assert!(
                text.contains("non-positive hp"),
                "hp {hp}: error was {text}"
            );
        }
    }

    #[test]
    fn player_hp_above_max_is_clamped_on_load() {
        let dir = TempDir::new("hp-clamp");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.player.hp = 999;
        write_document(dir.path(), &save);

        let loaded = manager.load().expect("load").expect("save exists");

        assert_eq!(loaded.player.hp, loaded.player.max_hp_total());
        assert!(loaded.player.hp < 999);
    }

    #[test]
    fn compact_save_has_no_pretty_whitespace() {
        let dir = TempDir::new("compact");
        let manager = SaveManager::new(dir.path());
        let world = sample_world();

        manager.save(&world).expect("save");

        let json = fs::read_to_string(dir.path().join(SAVE_FILE)).expect("read save");

        assert!(!json.contains('\n'), "compact JSON must be one line");
        assert!(!json.contains("  \""), "compact JSON must not be indented");
        assert!(
            json.len() < 120 * 1024,
            "full save was {} bytes",
            json.len()
        );

        let loaded = manager.load().expect("load").expect("save exists");
        assert_eq!(loaded.turn, world.turn);
        assert_eq!(loaded.map.tiles(), world.map.tiles());
    }

    #[test]
    fn dead_worlds_are_not_saved() {
        let dir = TempDir::new("dead");
        let manager = SaveManager::new(dir.path());
        let mut world = sample_world();
        world.state = GameState::Dead {
            cause: Cause::Monster("Ghul"),
        };

        manager.save(&world).expect("save is a no-op");
        assert!(!dir.path().join(SAVE_FILE).exists());
    }

    #[test]
    fn resolve_dir_prefers_override_then_xdg_then_home() {
        let xdg = Path::new("/xdg");
        let home = Path::new("/home/player");
        let override_dir = Path::new("/custom/saves");

        assert_eq!(
            resolve_dir(Some(xdg), Some(home), Some(override_dir)),
            PathBuf::from("/custom/saves")
        );
        assert_eq!(
            resolve_dir(Some(xdg), Some(home), None),
            PathBuf::from("/xdg/ykwhoisnthuman")
        );
        assert_eq!(
            resolve_dir(None, Some(home), None),
            PathBuf::from("/home/player/.local/share/ykwhoisnthuman")
        );
        assert_eq!(resolve_dir(None, None, None), PathBuf::from("."));
    }

    #[test]
    fn unwritable_directory_returns_an_error() {
        let dir = TempDir::new("unwritable");
        let blocked = dir.path().join("blocked");
        fs::write(&blocked, "not a directory").expect("create blocking file");

        let manager = SaveManager::new(&blocked);
        assert!(manager.save(&sample_world()).is_err());
    }

    #[test]
    fn equipment_slots_survive_the_roundtrip() {
        let dir = TempDir::new("equipment");
        let manager = SaveManager::new(dir.path());
        let mut world = sample_world();
        world.player.equipment = Equipment {
            weapon: Some("war_axe"),
            armor: Some("chain_mail"),
            accessory: Some("amulet_health"),
            ring: Some("ring_protection"),
        };

        manager.save(&world).expect("save");
        let loaded = manager.load().expect("load").expect("save exists");

        assert_eq!(loaded.player.equipment.get(Slot::Weapon), Some("war_axe"));
        assert_eq!(loaded.player.equipment.get(Slot::Armor), Some("chain_mail"));
        assert_eq!(
            loaded.player.equipment.get(Slot::Accessory),
            Some("amulet_health")
        );
        assert_eq!(
            loaded.player.equipment.get(Slot::Ring),
            Some("ring_protection")
        );
    }

    #[test]
    fn cursed_equipment_survives_the_roundtrip() {
        let dir = TempDir::new("cursed-equipment");
        let manager = SaveManager::new(dir.path());
        let mut world = sample_world();
        world.player.equipment.weapon = Some("cursed_blade");
        world.player.equipment.armor = Some("ash_armor");
        world.player.inventory.push(InvItem {
            template_id: "greed_ring",
        });

        manager.save(&world).expect("save");
        let loaded = manager.load().expect("load").expect("save exists");

        assert_eq!(
            loaded.player.equipment.get(Slot::Weapon),
            Some("cursed_blade")
        );
        assert_eq!(loaded.player.equipment.get(Slot::Armor), Some("ash_armor"));
        assert!(
            loaded
                .player
                .inventory
                .iter()
                .any(|item| item.template_id == "greed_ring")
        );
        // The negative max-HP bonus is applied on load, not rejected.
        assert_eq!(loaded.player.max_hp_total(), loaded.player.max_hp - 5);
        assert!(loaded.player.hp <= loaded.player.max_hp_total());
    }

    #[test]
    fn version_one_save_migrates_with_default_skills_and_statuses() {
        let dir = TempDir::new("migrate-v1");
        let manager = SaveManager::new(dir.path());

        let world = World::new(4242);
        let mut value = serde_json::to_value(world_to_save(&world).expect("living world"))
            .expect("serialize save to value");
        value["version"] = serde_json::json!(1);
        value
            .as_object_mut()
            .expect("save is an object")
            .remove("skills");
        value["player"]
            .as_object_mut()
            .expect("player is an object")
            .remove("statuses");

        fs::write(
            dir.path().join(SAVE_FILE),
            serde_json::to_string(&value).expect("serialize v1 doc"),
        )
        .expect("write v1 save");

        let loaded = manager.load().expect("v1 migrates").expect("save exists");

        assert_eq!(loaded.skills, Skills::new());
        assert!(loaded.player.statuses.is_empty());
        assert_eq!(loaded.seed, world.seed);
    }

    #[test]
    fn version_two_save_migrates_with_a_fresh_doom_clock() {
        let dir = TempDir::new("migrate-v2");
        let manager = SaveManager::new(dir.path());
        let world = sample_world();

        let mut value = serde_json::to_value(world_to_save(&world).expect("living world"))
            .expect("serialize save to value");
        value["version"] = serde_json::json!(2);

        for field in ["doom_turns", "doom_rng", "doom_started"] {
            value
                .as_object_mut()
                .expect("save is an object")
                .remove(field);
        }

        fs::write(
            dir.path().join(SAVE_FILE),
            serde_json::to_string(&value).expect("serialize v2 doc"),
        )
        .expect("write v2 save");

        let loaded = manager.load().expect("v2 migrates").expect("save exists");

        assert_eq!(loaded.floor, world.floor);
        assert_eq!(loaded.doom_turns, doom_for_floor(world.floor));
        assert!(!loaded.doom_started);

        // The derived stream is the documented one for this seed and floor.
        let mut expected = doom_rng_for(world.seed, world.floor);
        let mut actual = loaded.doom_rng.clone();

        for _ in 0..8 {
            assert_eq!(actual.range(0, 1000), expected.range(0, 1000));
        }
    }

    #[test]
    fn version_three_save_loads_unchanged() {
        let dir = TempDir::new("migrate-v3");
        let manager = SaveManager::new(dir.path());
        let world = sample_world();

        manager.save(&world).expect("save v3");
        let loaded = manager.load().expect("v3 loads").expect("save exists");

        assert_eq!(loaded.turn, world.turn);
        assert_eq!(loaded.skills, world.skills);
        assert_eq!(loaded.player.statuses, world.player.statuses);
        assert_eq!(loaded.doom_turns, world.doom_turns);
        assert_eq!(loaded.doom_started, world.doom_started);
    }

    #[test]
    fn version_four_save_is_rejected() {
        let dir = TempDir::new("migrate-v4");
        let manager = SaveManager::new(dir.path());
        let mut save = world_to_save(&sample_world()).expect("living world");
        save.version = 4;
        write_document(dir.path(), &save);

        let error = manager.load().err().expect("v4 must be rejected");
        let text = format!("{error:#}");

        assert!(text.contains("version"), "error was {text}");
        assert!(text.contains('4'), "error was {text}");
    }

    #[test]
    fn doom_stream_continues_after_load() {
        let dir = TempDir::new("doom-rng");
        let manager = SaveManager::new(dir.path());
        let mut world = World::new(9001);
        world.doom_turns = 3;
        world.doom_started = false;

        manager.save(&world).expect("save succeeds");
        let mut loaded = manager.load().expect("load succeeds").expect("save exists");

        assert_eq!(loaded.doom_turns, world.doom_turns);
        assert!(!loaded.doom_started);

        let mut expected = world.doom_rng.clone();

        for _ in 0..8 {
            assert_eq!(loaded.doom_rng.range(0, 1000), expected.range(0, 1000));
        }
    }

    #[test]
    fn statuses_do_not_tick_twice_after_load() {
        let dir = TempDir::new("status-load");
        let manager = SaveManager::new(dir.path());

        let mut world = World::new(30);
        world.monsters.clear();
        world.ground.clear();
        world.player.statuses = vec![Status::new(StatusKind::Bleed, 5)];
        let hp = world.player.hp;

        manager.save(&world).expect("save");
        let mut loaded = manager.load().expect("load").expect("save exists");

        let events = loaded.step(Action::Wait);

        assert_eq!(loaded.player.hp, hp - crate::sim::status::STATUS_DAMAGE);
        assert_eq!(loaded.player.statuses[0].remaining, 4);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, Event::StatusTicked { .. }))
                .count(),
            1,
            "a loaded status must tick exactly once: {events:?}"
        );
    }
}
