//! Game content loaded from TOML files.
//!
//! The data is compiled into the binary with `include_str!`, so a malformed
//! catalogue is a programming error rather than user input. Validation runs
//! exactly once, on first use, and panics with a readable message.
//!
//! These types are plain data: they know nothing about the simulation or the
//! terminal UI, which only borrows them.

use std::sync::LazyLock;

use serde::Deserialize;

use crate::sim::biome::BiomeId;
use crate::sim::skills::SkillId;

/// Color names accepted in `monsters.toml`.
///
/// The UI maps these names to palette entries in `ui::theme`, so content never
/// stores raw hex values.
pub const MONSTER_COLORS: [&str; 6] = ["rat", "skeleton", "ghoul", "cultist", "hound", "golem"];

/// Color names accepted in `biomes.toml` for wall, floor, and accent entries.
///
/// As with [`MONSTER_COLORS`], the UI resolves these names to palette entries
/// and falls back to a sane default for unknown values.
pub const BIOME_COLORS: [&str; 9] = [
    "crypt_wall",
    "crypt_floor",
    "crypt_accent",
    "scorch_wall",
    "scorch_floor",
    "scorch_accent",
    "forge_wall",
    "forge_floor",
    "forge_accent",
];

/// One monster species.
#[derive(Debug, Clone, Deserialize)]
pub struct MonsterTemplate {
    /// Stable machine identifier, also used for floor-one spawn filtering.
    pub id: String,
    /// Polish display name shown in the UI.
    pub name: String,
    /// Single-character glyph drawn on the map.
    pub glyph: char,
    /// Maximum (and starting) hit points.
    pub hp: i32,
    /// Attack rating used by the damage formula.
    pub attack: i32,
    /// Defense rating used by the damage formula.
    pub defense: i32,
    /// Experience awarded on kill.
    pub xp: u32,
    /// Hit-point percentage at or below which the monster flees.
    ///
    /// `0` disables fleeing entirely.
    pub flee_hp_percent: u32,
    /// Chebyshev radius in which player noise wakes the monster.
    pub noise_radius: u32,
    /// Symbolic palette name, one of [`MONSTER_COLORS`].
    pub color: String,
    /// Optional status the monster can inflict on a successful hit.
    #[serde(default)]
    pub on_hit: Option<OnHit>,
}

/// A status a monster can inflict when it hits the player.
#[derive(Debug, Clone, Deserialize)]
pub struct OnHit {
    /// Stable status id, one of `poison` or `bleed`.
    pub status: String,
    /// Chance to apply the status, in percent (`0..=100`).
    pub chance: u32,
    /// Number of turns the status lasts.
    pub turns: u32,
}

/// The full monster catalogue.
#[derive(Debug, Clone, Deserialize)]
pub struct MonsterDb {
    /// All monster species, in file order.
    pub monsters: Vec<MonsterTemplate>,
}

/// One monster entry in a biome's spawn pool.
#[derive(Debug, Clone, Deserialize)]
pub struct BiomeMonster {
    /// Stable id of an existing [`MonsterTemplate`].
    pub id: String,
    /// Relative spawn weight within the biome pool.
    pub weight: u32,
    /// Shallowest floor on which this entry may spawn.
    pub min_floor: u32,
}

/// One biome: palette names, monster pool, and reserved vault slots.
#[derive(Debug, Clone, Deserialize)]
pub struct BiomeTemplate {
    /// Stable machine identifier, matching a [`BiomeId`].
    pub id: String,
    /// Polish display name shown in the map panel title.
    pub name: String,
    /// Symbolic wall color name, one of [`BIOME_COLORS`].
    pub wall: String,
    /// Symbolic floor color name, one of [`BIOME_COLORS`].
    pub floor: String,
    /// Symbolic accent color name, one of [`BIOME_COLORS`].
    pub accent: String,
    /// Weighted monster pool for floors owned by this biome.
    #[serde(default)]
    pub monsters: Vec<BiomeMonster>,
    /// Reserved vault ids for the M7 vault pass.
    #[serde(default)]
    pub vaults: Vec<String>,
}

/// The full biome catalogue.
#[derive(Debug, Clone, Deserialize)]
pub struct BiomeDb {
    /// All biomes, in file order.
    pub biome: Vec<BiomeTemplate>,
}

/// One vault prefab: a rectangular layout plus its biome and floor limits.
///
/// Layout characters are `#` (wall), `.` (floor), `$` (loot), and `g` (guard).
/// Validation guarantees a rectangle of equal-length rows, a closed border with
/// exactly one opening, and at least one loot tile.
#[derive(Debug, Clone, Deserialize)]
pub struct VaultTemplate {
    /// Stable machine identifier, referenced from `biomes.toml`.
    pub id: String,
    /// Polish display name.
    pub name: String,
    /// Rows of the layout, all of the same length.
    pub layout: Vec<String>,
    /// Biome ids this vault belongs to.
    #[serde(default)]
    pub biomes: Vec<String>,
    /// Shallowest floor on which the vault may appear.
    pub min_floor: u32,
    /// Relative weight inside the biome's vault pool.
    pub weight: u32,
}

/// The full vault catalogue.
#[derive(Debug, Clone, Deserialize)]
pub struct VaultDb {
    /// All vaults, in file order.
    pub vault: Vec<VaultTemplate>,
}

/// Smallest accepted vault width and height.
pub const VAULT_MIN_SIDE: usize = 3;
/// Largest accepted vault width and height.
pub const VAULT_MAX_SIDE: usize = 15;

/// One perk unlocked when a skill reaches its level.
#[derive(Debug, Clone, Deserialize)]
pub struct SkillPerk {
    /// Level at which the perk unlocks (at least two).
    pub level: u32,
    /// Stable machine identifier.
    pub id: String,
    /// Polish perk name shown in the UI.
    pub name: String,
    /// Short Polish description of the perk.
    pub description: String,
}

/// One trainable skill and its perks.
#[derive(Debug, Clone, Deserialize)]
pub struct SkillTemplate {
    /// Stable machine identifier, matching a [`SkillId`].
    pub id: String,
    /// Polish display name shown in the UI.
    pub name: String,
    /// Perks unlocked at level thresholds.
    #[serde(default)]
    pub perk: Vec<SkillPerk>,
}

/// The full skill catalogue.
#[derive(Debug, Clone, Deserialize)]
pub struct SkillDb {
    /// All skills, in file order.
    pub skill: Vec<SkillTemplate>,
}

/// One permanent meta upgrade bought with insights.
#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeTemplate {
    /// Stable machine identifier used by saves and the profile.
    pub id: String,
    /// Polish display name shown in the UI.
    pub name: String,
    /// Short Polish description of the effect.
    pub description: String,
    /// Highest level that can be bought.
    pub max_level: u32,
    /// Price of the first level; later levels scale with the current level.
    pub cost: u32,
    /// Extra maximum hit points granted per level.
    #[serde(default)]
    pub max_hp: i32,
    /// Extra attack rating granted per level.
    #[serde(default)]
    pub attack: i32,
    /// Extra defense rating granted per level.
    #[serde(default)]
    pub defense: i32,
    /// Optional upgrade that must reach `level` before this one unlocks.
    #[serde(default)]
    pub requires: Option<UpgradeRequirement>,
}

/// A prerequisite for buying an upgrade.
#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeRequirement {
    /// Stable id of the upgrade that must be levelled first.
    pub id: String,
    /// Minimum level of the prerequisite.
    pub level: u32,
}

/// The full upgrade catalogue.
#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeDb {
    /// All upgrades, in file order.
    pub upgrade: Vec<UpgradeTemplate>,
}

/// What kind of equipment slot an item occupies, or that it is consumable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// Hand weapon.
    Weapon,
    /// Body armour.
    Armor,
    /// Neck accessory.
    Accessory,
    /// Finger ring.
    Ring,
    /// Drinkable potion.
    Potion,
    /// Readable scroll.
    Scroll,
}

/// One-shot effect applied when a consumable is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Restores up to the given hit points.
    Heal(u32),
    /// Reveals the whole floor layout.
    MagicMapping,
    /// Teleports the player to a random walkable tile.
    Blink,
    /// Grants the strength status for the given number of turns.
    Strength(u32),
}

/// One item definition.
#[derive(Debug, Clone, Deserialize)]
pub struct ItemTemplate {
    /// Stable machine identifier used by saves and identification.
    pub id: String,
    /// Polish display name shown once the item is identified.
    pub name: String,
    /// Equipment slot or consumable category.
    pub kind: ItemKind,
    /// Single-character glyph drawn on the floor.
    pub glyph: String,
    /// Attack bonus while equipped.
    pub attack: i32,
    /// Defense bonus while equipped.
    pub defense: i32,
    /// Maximum hit-point bonus while equipped.
    pub max_hp: i32,
    /// Effect applied on use; required for potions and scrolls.
    #[serde(default)]
    pub effect: Option<Effect>,
    /// Relative spawn weight.
    pub weight: u32,
    /// Shallowest floor on which the item may spawn.
    pub min_floor: u32,
    /// Biome ids that may spawn this item; empty means every biome.
    #[serde(default)]
    pub biomes: Vec<String>,
}

/// The full item catalogue plus the unknown-item appearance pools.
#[derive(Debug, Clone)]
pub struct ItemDb {
    /// All item definitions, in file order.
    pub items: Vec<ItemTemplate>,
    /// Names shown for unidentified potions.
    pub potion_appearances: Vec<String>,
    /// Names shown for unidentified scrolls.
    pub scroll_appearances: Vec<String>,
}

/// Intermediate shape matching the `[appearances]` table in `items.toml`.
#[derive(Debug, Deserialize)]
struct RawAppearances {
    potion_appearances: Vec<String>,
    scroll_appearances: Vec<String>,
}

/// Intermediate shape matching the whole `items.toml` document.
#[derive(Debug, Deserialize)]
struct RawItemDb {
    items: Vec<ItemTemplate>,
    appearances: RawAppearances,
}

static MONSTERS: LazyLock<MonsterDb> = LazyLock::new(|| {
    let db: MonsterDb = match toml::from_str(include_str!("monsters.toml")) {
        Ok(db) => db,
        Err(error) => panic!("invalid monsters.toml: {error}"),
    };

    validate_monsters(&db);
    db
});

static ITEMS: LazyLock<ItemDb> = LazyLock::new(|| {
    let raw: RawItemDb = match toml::from_str(include_str!("items.toml")) {
        Ok(raw) => raw,
        Err(error) => panic!("invalid items.toml: {error}"),
    };

    let db = ItemDb {
        items: raw.items,
        potion_appearances: raw.appearances.potion_appearances,
        scroll_appearances: raw.appearances.scroll_appearances,
    };

    validate(&db);
    db
});

static SKILLS: LazyLock<SkillDb> = LazyLock::new(|| {
    let db: SkillDb = match toml::from_str(include_str!("skills.toml")) {
        Ok(db) => db,
        Err(error) => panic!("invalid skills.toml: {error}"),
    };

    validate_skills(&db);
    db
});

static UPGRADES: LazyLock<UpgradeDb> = LazyLock::new(|| {
    let db: UpgradeDb = match toml::from_str(include_str!("upgrades.toml")) {
        Ok(db) => db,
        Err(error) => panic!("invalid upgrades.toml: {error}"),
    };

    validate_upgrades(&db);
    db
});

static BIOMES: LazyLock<BiomeDb> = LazyLock::new(|| {
    let db: BiomeDb = match toml::from_str(include_str!("biomes.toml")) {
        Ok(db) => db,
        Err(error) => panic!("invalid biomes.toml: {error}"),
    };

    validate_biomes(&db);
    db
});

static VAULTS: LazyLock<VaultDb> = LazyLock::new(|| {
    let db: VaultDb = match toml::from_str(include_str!("vaults.toml")) {
        Ok(db) => db,
        Err(error) => panic!("invalid vaults.toml: {error}"),
    };

    validate_vaults(&db);
    db
});

/// Returns the validated monster catalogue.
pub fn monsters() -> &'static MonsterDb {
    &MONSTERS
}

/// Returns the validated item catalogue.
pub fn items() -> &'static ItemDb {
    &ITEMS
}

/// Returns the validated skill catalogue.
pub fn skills() -> &'static SkillDb {
    &SKILLS
}

/// Returns the validated upgrade catalogue.
pub fn upgrades() -> &'static UpgradeDb {
    &UPGRADES
}

/// Returns the validated biome catalogue.
pub fn biomes() -> &'static BiomeDb {
    &BIOMES
}

/// Returns the validated vault catalogue.
pub fn vaults() -> &'static VaultDb {
    &VAULTS
}

/// Looks up a biome template by its stable id.
///
/// Validation guarantees that every [`BiomeId`] has a template, so this never
/// panics on the built-in catalogue.
pub fn biome(id: BiomeId) -> &'static BiomeTemplate {
    biomes()
        .biome
        .iter()
        .find(|biome| biome.id == id.id())
        .expect("biomes.toml defines every BiomeId")
}

/// Looks up a skill template by its stable id.
///
/// Validation guarantees that every [`SkillId`] has a template, so this never
/// panics on the built-in catalogue.
pub fn skill(id: SkillId) -> &'static SkillTemplate {
    skills()
        .skill
        .iter()
        .find(|skill| skill.id == id.id())
        .expect("skills.toml defines every SkillId")
}

/// Looks up an item template by its stable id.
pub fn item(id: &str) -> Option<&'static ItemTemplate> {
    items().items.iter().find(|item| item.id.as_str() == id)
}

/// Looks up a monster template by its stable id.
pub fn monster(id: &str) -> Option<&'static MonsterTemplate> {
    monsters().monsters.iter().find(|monster| monster.id == id)
}

/// Looks up an upgrade template by its stable id.
pub fn upgrade(id: &str) -> Option<&'static UpgradeTemplate> {
    upgrades().upgrade.iter().find(|upgrade| upgrade.id == id)
}

/// Looks up a vault template by its stable id.
pub fn vault(id: &str) -> Option<&'static VaultTemplate> {
    vaults().vault.iter().find(|vault| vault.id == id)
}

/// Checks the invariants that the simulation and UI rely on.
fn validate_monsters(db: &MonsterDb) {
    assert!(
        !db.monsters.is_empty(),
        "monsters.toml must define at least one monster"
    );

    for monster in &db.monsters {
        assert!(!monster.id.is_empty(), "monster with an empty id");
        assert!(
            !monster.name.is_empty(),
            "monster `{}` has an empty name",
            monster.id
        );
        assert!(
            monster.glyph.len_utf8() == 1,
            "monster `{}` glyph must be a single ASCII byte, got `{}`",
            monster.id,
            monster.glyph
        );
        assert!(
            monster.hp > 0,
            "monster `{}` has non-positive hp {}",
            monster.id,
            monster.hp
        );
        assert!(
            monster.attack >= 0,
            "monster `{}` has negative attack {}",
            monster.id,
            monster.attack
        );
        assert!(
            monster.defense >= 0,
            "monster `{}` has negative defense {}",
            monster.id,
            monster.defense
        );
        assert!(
            monster.flee_hp_percent <= 100,
            "monster `{}` flee_hp_percent {} is above 100",
            monster.id,
            monster.flee_hp_percent
        );
        assert!(
            MONSTER_COLORS.contains(&monster.color.as_str()),
            "monster `{}` uses unknown color `{}`",
            monster.id,
            monster.color
        );

        if let Some(on_hit) = &monster.on_hit {
            assert!(
                matches!(on_hit.status.as_str(), "poison" | "bleed"),
                "monster `{}` on_hit status `{}` must be `poison` or `bleed`",
                monster.id,
                on_hit.status
            );
            assert!(
                on_hit.chance <= 100,
                "monster `{}` on_hit chance {} is above 100",
                monster.id,
                on_hit.chance
            );
            assert!(
                on_hit.turns >= 1,
                "monster `{}` on_hit must last at least one turn",
                monster.id
            );
        }
    }

    for (index, monster) in db.monsters.iter().enumerate() {
        assert!(
            !db.monsters[index + 1..]
                .iter()
                .any(|other| other.id == monster.id),
            "duplicate monster id `{}`",
            monster.id
        );
    }
}

/// Checks the item catalogue invariants.
fn validate(db: &ItemDb) {
    assert!(
        !db.items.is_empty(),
        "items.toml must define at least one item"
    );
    assert!(
        !db.potion_appearances.is_empty(),
        "items.toml must define potion appearances"
    );
    assert!(
        !db.scroll_appearances.is_empty(),
        "items.toml must define scroll appearances"
    );

    for item in &db.items {
        assert!(!item.id.is_empty(), "item with an empty id");
        assert!(
            !item.name.is_empty(),
            "item `{}` has an empty name",
            item.id
        );
        assert!(
            item.glyph.chars().count() == 1,
            "item `{}` glyph must be exactly one character, got `{}`",
            item.id,
            item.glyph
        );
        assert!(
            item.attack >= 0,
            "item `{}` has negative attack {}",
            item.id,
            item.attack
        );
        assert!(
            item.defense >= 0,
            "item `{}` has negative defense {}",
            item.id,
            item.defense
        );
        assert!(
            item.max_hp >= 0,
            "item `{}` has negative max_hp {}",
            item.id,
            item.max_hp
        );
        assert!(item.weight > 0, "item `{}` has zero spawn weight", item.id);

        for biome in &item.biomes {
            assert!(
                BiomeId::from_id(biome).is_some(),
                "item `{}` lists unknown biome `{}`",
                item.id,
                biome
            );
        }

        match item.kind {
            ItemKind::Potion | ItemKind::Scroll => assert!(
                item.effect.is_some(),
                "consumable `{}` must define an effect",
                item.id
            ),
            ItemKind::Weapon | ItemKind::Armor => assert!(
                item.effect.is_none(),
                "equipment `{}` must not define an effect",
                item.id
            ),
            ItemKind::Accessory | ItemKind::Ring => {}
        }

        if let Some(effect) = item.effect {
            match effect {
                Effect::Heal(hp) => {
                    assert!(hp >= 1, "item `{}` must heal at least 1 hit point", item.id)
                }
                Effect::Strength(turns) => assert!(
                    turns >= 1,
                    "item `{}` must grant strength for at least 1 turn",
                    item.id
                ),
                Effect::MagicMapping | Effect::Blink => {}
            }
        }
    }

    for (index, item) in db.items.iter().enumerate() {
        assert!(
            !db.items[index + 1..]
                .iter()
                .any(|other| other.id == item.id),
            "duplicate item id `{}`",
            item.id
        );
    }
}

/// Checks the skill catalogue invariants.
fn validate_skills(db: &SkillDb) {
    assert!(
        !db.skill.is_empty(),
        "skills.toml must define at least one skill"
    );

    for (index, skill) in db.skill.iter().enumerate() {
        assert!(
            !db.skill[index + 1..]
                .iter()
                .any(|other| other.id == skill.id),
            "duplicate skill id `{}`",
            skill.id
        );
    }

    assert_eq!(
        db.skill.len(),
        SkillId::ALL.len(),
        "skills.toml must define exactly {} skills",
        SkillId::ALL.len()
    );

    for skill in &db.skill {
        assert!(
            SkillId::from_id(&skill.id).is_some(),
            "skill `{}` is not a known SkillId",
            skill.id
        );
        assert!(
            !skill.name.is_empty(),
            "skill `{}` has an empty name",
            skill.id
        );
        assert!(
            !skill.perk.is_empty(),
            "skill `{}` must define at least one perk",
            skill.id
        );

        for perk in &skill.perk {
            assert!(
                !perk.id.is_empty(),
                "skill `{}` has a perk with an empty id",
                skill.id
            );
            assert!(
                !perk.name.is_empty(),
                "perk `{}` has an empty name",
                perk.id
            );
            assert!(
                perk.level >= 2,
                "perk `{}` level {} must be at least 2",
                perk.id,
                perk.level
            );
        }
    }

    for skill in SkillId::ALL {
        assert!(
            db.skill.iter().any(|candidate| candidate.id == skill.id()),
            "skills.toml is missing skill `{}`",
            skill.id()
        );
    }
}

/// Checks the upgrade catalogue invariants.
fn validate_upgrades(db: &UpgradeDb) {
    assert!(
        !db.upgrade.is_empty(),
        "upgrades.toml must define at least one upgrade"
    );

    for (index, upgrade) in db.upgrade.iter().enumerate() {
        assert!(!upgrade.id.is_empty(), "upgrade with an empty id");
        assert!(
            !upgrade.name.is_empty(),
            "upgrade `{}` has an empty name",
            upgrade.id
        );
        assert!(
            !upgrade.description.is_empty(),
            "upgrade `{}` has an empty description",
            upgrade.id
        );
        assert!(
            upgrade.max_level >= 1,
            "upgrade `{}` has non-positive max_level {}",
            upgrade.id,
            upgrade.max_level
        );
        assert!(
            upgrade.cost >= 1,
            "upgrade `{}` has non-positive cost {}",
            upgrade.id,
            upgrade.cost
        );
        assert!(
            upgrade.max_hp >= 0 && upgrade.attack >= 0 && upgrade.defense >= 0,
            "upgrade `{}` has a negative bonus",
            upgrade.id
        );
        assert!(
            upgrade.max_hp != 0 || upgrade.attack != 0 || upgrade.defense != 0,
            "upgrade `{}` grants no bonus",
            upgrade.id
        );
        assert!(
            !db.upgrade[index + 1..]
                .iter()
                .any(|other| other.id == upgrade.id),
            "duplicate upgrade id `{}`",
            upgrade.id
        );
    }

    for upgrade in &db.upgrade {
        if let Some(requirement) = &upgrade.requires {
            assert!(
                requirement.level >= 1,
                "upgrade `{}` requires level 0 of `{}`",
                upgrade.id,
                requirement.id
            );
            assert!(
                db.upgrade.iter().any(|other| other.id == requirement.id),
                "upgrade `{}` requires unknown upgrade `{}`",
                upgrade.id,
                requirement.id
            );
        }
    }
}

/// Checks the biome catalogue invariants.
fn validate_biomes(db: &BiomeDb) {
    assert_eq!(
        db.biome.len(),
        BiomeId::ALL.len(),
        "biomes.toml must define exactly {} biomes",
        BiomeId::ALL.len()
    );

    for (index, biome) in db.biome.iter().enumerate() {
        assert!(
            !db.biome[index + 1..]
                .iter()
                .any(|other| other.id == biome.id),
            "duplicate biome id `{}`",
            biome.id
        );
    }

    for biome in &db.biome {
        assert!(
            BiomeId::from_id(&biome.id).is_some(),
            "biome `{}` is not a known BiomeId",
            biome.id
        );
        assert!(
            !biome.name.is_empty(),
            "biome `{}` has an empty name",
            biome.id
        );

        for (label, color) in [
            ("wall", &biome.wall),
            ("floor", &biome.floor),
            ("accent", &biome.accent),
        ] {
            assert!(
                BIOME_COLORS.contains(&color.as_str()),
                "biome `{}` uses unknown {label} color `{color}`",
                biome.id
            );
        }

        assert!(
            !biome.monsters.is_empty(),
            "biome `{}` must define at least one monster",
            biome.id
        );

        for spawn in &biome.monsters {
            assert!(
                monster(&spawn.id).is_some(),
                "biome `{}` lists unknown monster `{}`",
                biome.id,
                spawn.id
            );
            assert!(
                spawn.weight > 0,
                "biome `{}` monster `{}` has zero weight",
                biome.id,
                spawn.id
            );
            assert!(
                spawn.min_floor >= 1,
                "biome `{}` monster `{}` has min_floor 0",
                biome.id,
                spawn.id
            );
        }

        for (index, vault_id) in biome.vaults.iter().enumerate() {
            assert!(
                !vault_id.is_empty(),
                "biome `{}` has an empty vault id",
                biome.id
            );
            assert!(
                !biome.vaults[index + 1..].contains(vault_id),
                "biome `{}` has duplicate vault `{vault_id}`",
                biome.id
            );

            let Some(template) = vault(vault_id) else {
                panic!("biome `{}` lists unknown vault `{vault_id}`", biome.id);
            };
            assert!(
                template.biomes.contains(&biome.id),
                "vault `{}` does not list biome `{}`",
                template.id,
                biome.id
            );
        }
    }

    for biome_id in BiomeId::ALL {
        assert!(
            db.biome.iter().any(|biome| biome.id == biome_id.id()),
            "biomes.toml is missing biome `{}`",
            biome_id.id()
        );
    }
}

/// Checks the vault catalogue invariants.
fn validate_vaults(db: &VaultDb) {
    assert!(
        !db.vault.is_empty(),
        "vaults.toml must define at least one vault"
    );

    for (index, vault) in db.vault.iter().enumerate() {
        assert!(!vault.id.is_empty(), "vault with an empty id");
        assert!(
            !vault.name.is_empty(),
            "vault `{}` has an empty name",
            vault.id
        );
        assert!(vault.weight > 0, "vault `{}` has zero weight", vault.id);
        assert!(vault.min_floor >= 1, "vault `{}` has min_floor 0", vault.id);
        assert!(
            !vault.biomes.is_empty(),
            "vault `{}` must list at least one biome",
            vault.id
        );
        assert!(
            !db.vault[index + 1..]
                .iter()
                .any(|other| other.id == vault.id),
            "duplicate vault id `{}`",
            vault.id
        );

        for (biome_index, biome) in vault.biomes.iter().enumerate() {
            assert!(
                BiomeId::from_id(biome).is_some(),
                "vault `{}` lists unknown biome `{}`",
                vault.id,
                biome
            );
            assert!(
                !vault.biomes[biome_index + 1..].contains(biome),
                "vault `{}` lists biome `{}` twice",
                vault.id,
                biome
            );
        }

        validate_vault_layout(&vault.id, &vault.layout);
    }
}

/// Checks one vault layout: rectangle, closed border with one opening, loot.
fn validate_vault_layout(id: &str, layout: &[String]) {
    assert!(!layout.is_empty(), "vault `{id}` layout is empty");

    let height = layout.len();
    let width = layout[0].chars().count();

    assert!(
        (VAULT_MIN_SIDE..=VAULT_MAX_SIDE).contains(&width),
        "vault `{id}` layout width {width} is outside {VAULT_MIN_SIDE}..={VAULT_MAX_SIDE}"
    );
    assert!(
        (VAULT_MIN_SIDE..=VAULT_MAX_SIDE).contains(&height),
        "vault `{id}` layout height {height} is outside {VAULT_MIN_SIDE}..={VAULT_MAX_SIDE}"
    );

    for row in layout {
        assert!(
            row.chars().count() == width,
            "vault `{id}` layout rows must have equal length"
        );

        for tile in row.chars() {
            assert!(
                matches!(tile, '#' | '.' | '$' | 'g'),
                "vault `{id}` layout has unknown tile `{tile}`"
            );
        }
    }

    let mut openings = Vec::new();
    let mut loot = 0;

    for (y, row) in layout.iter().enumerate() {
        for (x, tile) in row.chars().enumerate() {
            if tile == '$' {
                loot += 1;
            }

            let border = x == 0 || y == 0 || x == width - 1 || y == height - 1;

            if !border {
                continue;
            }

            if tile == '.' {
                openings.push((x, y));
            } else {
                assert!(
                    tile == '#',
                    "vault `{id}` border must be walls except one opening, found `{tile}`"
                );
            }
        }
    }

    assert_eq!(
        openings.len(),
        1,
        "vault `{id}` layout needs exactly one opening, found {}",
        openings.len()
    );

    let (x, y) = openings[0];
    let corner = (x == 0 || x == width - 1) && (y == 0 || y == height - 1);
    assert!(
        !corner,
        "vault `{id}` opening must be on an edge, not in a corner"
    );
    assert!(
        loot >= 1,
        "vault `{id}` layout must contain at least one `$`"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_loads_and_contains_the_six_species() {
        let db = monsters();

        assert_eq!(db.monsters.len(), 6);

        for id in ["rat", "skeleton", "ghoul", "cultist", "hound", "golem"] {
            assert!(
                db.monsters.iter().any(|monster| monster.id == id),
                "missing monster `{id}`"
            );
        }
    }

    #[test]
    fn biome_species_match_the_design() {
        let hound = monster("hound").expect("hound exists");
        assert_eq!(hound.name, "Zgliszczowy ogar");
        assert_eq!(hound.glyph, 'h');
        assert_eq!((hound.hp, hound.attack, hound.defense), (9, 4, 1));
        assert_eq!(
            (hound.xp, hound.flee_hp_percent, hound.noise_radius),
            (10, 30, 6)
        );
        assert_eq!(hound.color, "hound");
        let on_hit = hound.on_hit.as_ref().expect("hound inflicts bleed");
        assert_eq!(on_hit.status, "bleed");
        assert_eq!((on_hit.chance, on_hit.turns), (25, 2));

        let golem = monster("golem").expect("golem exists");
        assert_eq!(golem.name, "Kuźniczy golem");
        assert_eq!(golem.glyph, 'G');
        assert_eq!((golem.hp, golem.attack, golem.defense), (22, 8, 4));
        assert_eq!(
            (golem.xp, golem.flee_hp_percent, golem.noise_radius),
            (30, 0, 2)
        );
        assert_eq!(golem.color, "golem");
        assert!(golem.on_hit.is_none());
    }

    #[test]
    fn catalogue_values_match_the_design() {
        let db = monsters();
        let rat = db
            .monsters
            .iter()
            .find(|monster| monster.id == "rat")
            .expect("rat exists");

        assert_eq!(rat.name, "Szczur");
        assert_eq!(rat.glyph, 'r');
        assert_eq!((rat.hp, rat.attack, rat.defense), (4, 3, 0));
        assert_eq!((rat.xp, rat.flee_hp_percent, rat.noise_radius), (5, 25, 4));
        assert_eq!(rat.color, "rat");
    }

    #[test]
    fn item_catalogue_loads_with_the_thirteen_definitions() {
        let db = items();

        assert_eq!(db.items.len(), 13);
        assert_eq!(db.potion_appearances.len(), 6);
        assert_eq!(db.scroll_appearances.len(), 4);

        for id in [
            "rusty_sword",
            "war_axe",
            "leather_armor",
            "chain_mail",
            "ring_protection",
            "amulet_health",
            "ember_charm",
            "bog_ring",
            "potion_healing",
            "potion_vigor",
            "potion_strength",
            "scroll_mapping",
            "scroll_blink",
        ] {
            assert!(item(id).is_some(), "missing item `{id}`");
        }

        let sword = item("rusty_sword").expect("sword exists");
        assert_eq!(sword.name, "Rdzawy miecz");
        assert_eq!(sword.kind, ItemKind::Weapon);
        assert_eq!((sword.attack, sword.defense, sword.max_hp), (1, 0, 0));
        assert_eq!(sword.weight, 30);
        assert_eq!(sword.min_floor, 1);

        let potion = item("potion_healing").expect("potion exists");
        assert_eq!(potion.effect, Some(Effect::Heal(15)));

        let strength = item("potion_strength").expect("strength potion exists");
        assert_eq!(strength.name, "Mikstura siły");
        assert_eq!(strength.effect, Some(Effect::Strength(10)));

        let scroll = item("scroll_mapping").expect("scroll exists");
        assert_eq!(scroll.effect, Some(Effect::MagicMapping));

        let ember = item("ember_charm").expect("ember charm exists");
        assert_eq!(ember.name, "Węglowy talizman");
        assert_eq!(ember.kind, ItemKind::Accessory);
        assert_eq!((ember.attack, ember.defense), (1, 0));
        assert_eq!((ember.weight, ember.min_floor), (2, 3));
        assert_eq!(ember.biomes, vec!["forges".to_owned()]);

        let bog = item("bog_ring").expect("bog ring exists");
        assert_eq!(bog.name, "Pierścień z mokradła");
        assert_eq!(bog.kind, ItemKind::Ring);
        assert_eq!((bog.attack, bog.defense), (0, 1));
        assert_eq!((bog.weight, bog.min_floor), (2, 3));
        assert_eq!(bog.biomes, vec!["crypts".to_owned()]);

        // Unfiltered items spawn everywhere.
        assert!(sword.biomes.is_empty());
    }

    #[test]
    fn biome_catalogue_covers_the_three_biomes() {
        let db = biomes();

        assert_eq!(db.biome.len(), 3);

        for biome_id in BiomeId::ALL {
            let biome = biome(biome_id);
            assert_eq!(biome.id, biome_id.id());
            assert!(!biome.name.is_empty());
            assert!(!biome.monsters.is_empty());
            assert!(!biome.vaults.is_empty());
        }

        assert_eq!(biome(BiomeId::Crypts).name, "Zalane Krypty");
        assert_eq!(biome(BiomeId::Scorched).name, "Zgliszcza");
        assert_eq!(biome(BiomeId::Forges).name, "Kuźnie");

        let crypts = biome(BiomeId::Crypts);
        assert_eq!(crypts.wall, "crypt_wall");
        assert_eq!(crypts.floor, "crypt_floor");
        assert_eq!(crypts.accent, "crypt_accent");
        assert!(
            crypts
                .monsters
                .iter()
                .any(|spawn| spawn.id == "rat" && spawn.min_floor == 1)
        );

        let forges = biome(BiomeId::Forges);
        assert!(
            forges
                .monsters
                .iter()
                .any(|spawn| spawn.id == "golem" && spawn.min_floor == 5)
        );
    }

    #[test]
    fn monster_on_hit_is_parsed_and_validated() {
        let rat = monster("rat").expect("rat exists");
        let on_hit = rat.on_hit.as_ref().expect("rat inflicts poison");
        assert_eq!(on_hit.status, "poison");
        assert_eq!(on_hit.chance, 35);
        assert_eq!(on_hit.turns, 3);

        let ghoul = monster("ghoul").expect("ghoul exists");
        let on_hit = ghoul.on_hit.as_ref().expect("ghoul inflicts bleed");
        assert_eq!(on_hit.status, "bleed");
        assert_eq!(on_hit.chance, 50);
        assert_eq!(on_hit.turns, 3);

        assert!(monster("skeleton").expect("skeleton").on_hit.is_none());
        assert!(monster("cultist").expect("cultist").on_hit.is_none());
    }

    #[test]
    fn skill_catalogue_lists_the_five_skills_with_perks() {
        let db = skills();

        assert_eq!(db.skill.len(), 5);

        for skill_id in SkillId::ALL {
            let template = skill(skill_id);
            assert_eq!(template.id, skill_id.id());
            assert!(!template.name.is_empty());
            assert_eq!(template.perk.len(), 1);
            assert!(template.perk[0].level >= 2);
        }

        assert_eq!(skill(SkillId::Combat).name, "Walka wręcz");
        assert_eq!(skill(SkillId::Melee).name, "Broń biała");
        assert_eq!(skill(SkillId::Dodge).name, "Unik");
        assert_eq!(skill(SkillId::Stealth).name, "Skradanie");
        assert_eq!(skill(SkillId::Magic).name, "Magia");
    }

    fn copy_db() -> ItemDb {
        items().clone()
    }

    #[test]
    #[should_panic(expected = "duplicate item id")]
    fn validation_rejects_duplicate_ids() {
        let mut db = copy_db();
        let duplicate = db.items[0].clone();
        db.items.push(duplicate);
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "must not define an effect")]
    fn validation_rejects_effects_on_equipment() {
        let mut db = copy_db();
        db.items[0].effect = Some(Effect::Heal(5));
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "negative attack")]
    fn validation_rejects_negative_attack() {
        let mut db = copy_db();
        db.items[0].attack = -1;
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "glyph must be exactly one character")]
    fn validation_rejects_multi_character_glyphs() {
        let mut db = copy_db();
        db.items[0].glyph = "ab".to_owned();
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "must define an effect")]
    fn validation_rejects_consumables_without_an_effect() {
        let mut db = copy_db();
        let potion = db
            .items
            .iter_mut()
            .find(|item| item.kind == ItemKind::Potion)
            .expect("a potion exists");
        potion.effect = None;
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "zero spawn weight")]
    fn validation_rejects_zero_weight() {
        let mut db = copy_db();
        db.items[0].weight = 0;
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "must heal at least 1 hit point")]
    fn validation_rejects_zero_heal() {
        let mut db = copy_db();
        let potion = db
            .items
            .iter_mut()
            .find(|item| item.kind == ItemKind::Potion)
            .expect("a potion exists");
        potion.effect = Some(Effect::Heal(0));
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "must grant strength for at least 1 turn")]
    fn validation_rejects_zero_strength_turns() {
        let mut db = copy_db();
        let potion = db
            .items
            .iter_mut()
            .find(|item| item.kind == ItemKind::Potion)
            .expect("a potion exists");
        potion.effect = Some(Effect::Strength(0));
        validate(&db);
    }

    #[test]
    #[should_panic(expected = "lists unknown biome")]
    fn validation_rejects_unknown_item_biomes() {
        let mut db = copy_db();
        db.items[0].biomes = vec!["swamp".to_owned()];
        validate(&db);
    }

    fn copy_skills() -> SkillDb {
        skills().clone()
    }

    #[test]
    #[should_panic(expected = "duplicate skill id")]
    fn skill_validation_rejects_duplicate_ids() {
        let mut db = copy_skills();
        let duplicate = db.skill[0].clone();
        db.skill.push(duplicate);
        validate_skills(&db);
    }

    #[test]
    #[should_panic(expected = "has an empty name")]
    fn skill_validation_rejects_empty_names() {
        let mut db = copy_skills();
        db.skill[0].name.clear();
        validate_skills(&db);
    }

    #[test]
    #[should_panic(expected = "must be at least 2")]
    fn skill_validation_rejects_low_perk_levels() {
        let mut db = copy_skills();
        db.skill[0].perk[0].level = 1;
        validate_skills(&db);
    }

    #[test]
    #[should_panic(expected = "is not a known SkillId")]
    fn skill_validation_rejects_unknown_ids() {
        let mut db = copy_skills();
        db.skill[0].id = "archery".to_owned();
        validate_skills(&db);
    }

    fn copy_monsters() -> MonsterDb {
        monsters().clone()
    }

    #[test]
    #[should_panic(expected = "must be `poison` or `bleed`")]
    fn monster_validation_rejects_unknown_on_hit_status() {
        let mut db = copy_monsters();
        if let Some(on_hit) = db.monsters[0].on_hit.as_mut() {
            on_hit.status = "burn".to_owned();
        } else {
            db.monsters[0].on_hit = Some(OnHit {
                status: "burn".to_owned(),
                chance: 10,
                turns: 1,
            });
        }
        validate_monsters(&db);
    }

    #[test]
    #[should_panic(expected = "chance 101 is above 100")]
    fn monster_validation_rejects_high_on_hit_chance() {
        let mut db = copy_monsters();
        db.monsters[0].on_hit = Some(OnHit {
            status: "poison".to_owned(),
            chance: 101,
            turns: 1,
        });
        validate_monsters(&db);
    }

    #[test]
    #[should_panic(expected = "must last at least one turn")]
    fn monster_validation_rejects_zero_on_hit_turns() {
        let mut db = copy_monsters();
        db.monsters[0].on_hit = Some(OnHit {
            status: "poison".to_owned(),
            chance: 10,
            turns: 0,
        });
        validate_monsters(&db);
    }

    fn copy_upgrades() -> UpgradeDb {
        upgrades().clone()
    }

    #[test]
    fn upgrade_catalogue_lists_the_three_upgrades() {
        assert_eq!(upgrades().upgrade.len(), 3);

        let vitality = upgrade("vitality").expect("vitality exists");
        assert_eq!(vitality.name, "Witalność");
        assert_eq!(
            (vitality.max_hp, vitality.attack, vitality.defense),
            (5, 0, 0)
        );
        assert_eq!((vitality.max_level, vitality.cost), (3, 2));
        assert!(vitality.requires.is_none());

        let might = upgrade("might").expect("might exists");
        assert_eq!(might.name, "Potęga");
        assert_eq!(might.attack, 1);
        let requirement = might.requires.as_ref().expect("might requires vitality");
        assert_eq!(requirement.id, "vitality");
        assert_eq!(requirement.level, 1);

        let warding = upgrade("warding").expect("warding exists");
        assert_eq!(warding.name, "Ochrona");
        assert_eq!(warding.defense, 1);
    }

    #[test]
    #[should_panic(expected = "duplicate upgrade id")]
    fn upgrade_validation_rejects_duplicate_ids() {
        let mut db = copy_upgrades();
        let duplicate = db.upgrade[0].clone();
        db.upgrade.push(duplicate);
        validate_upgrades(&db);
    }

    #[test]
    #[should_panic(expected = "requires unknown upgrade")]
    fn upgrade_validation_rejects_unknown_requirements() {
        let mut db = copy_upgrades();
        db.upgrade[1].requires = Some(UpgradeRequirement {
            id: "missing".to_owned(),
            level: 1,
        });
        validate_upgrades(&db);
    }

    #[test]
    #[should_panic(expected = "grants no bonus")]
    fn upgrade_validation_rejects_zero_bonuses() {
        let mut db = copy_upgrades();
        db.upgrade[0].max_hp = 0;
        db.upgrade[0].attack = 0;
        db.upgrade[0].defense = 0;
        validate_upgrades(&db);
    }

    #[test]
    #[should_panic(expected = "non-positive cost")]
    fn upgrade_validation_rejects_zero_cost() {
        let mut db = copy_upgrades();
        db.upgrade[0].cost = 0;
        validate_upgrades(&db);
    }

    #[test]
    #[should_panic(expected = "empty description")]
    fn upgrade_validation_rejects_empty_descriptions() {
        let mut db = copy_upgrades();
        db.upgrade[0].description.clear();
        validate_upgrades(&db);
    }

    fn copy_biomes() -> BiomeDb {
        biomes().clone()
    }

    #[test]
    #[should_panic(expected = "duplicate biome id")]
    fn biome_validation_rejects_duplicate_ids() {
        let mut db = copy_biomes();
        db.biome[1].id = db.biome[0].id.clone();
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "is not a known BiomeId")]
    fn biome_validation_rejects_unknown_ids() {
        let mut db = copy_biomes();
        db.biome[0].id = "swamp".to_owned();
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "unknown wall color")]
    fn biome_validation_rejects_unknown_colors() {
        let mut db = copy_biomes();
        db.biome[0].wall = "neon_pink".to_owned();
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "lists unknown monster")]
    fn biome_validation_rejects_unknown_monsters() {
        let mut db = copy_biomes();
        db.biome[0].monsters[0].id = "dragon".to_owned();
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "has zero weight")]
    fn biome_validation_rejects_zero_weights() {
        let mut db = copy_biomes();
        db.biome[0].monsters[0].weight = 0;
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "has min_floor 0")]
    fn biome_validation_rejects_zero_min_floor() {
        let mut db = copy_biomes();
        db.biome[0].monsters[0].min_floor = 0;
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "must define exactly 3 biomes")]
    fn biome_validation_rejects_a_missing_biome() {
        let mut db = copy_biomes();
        db.biome.pop();
        validate_biomes(&db);
    }

    fn copy_vaults() -> VaultDb {
        vaults().clone()
    }

    #[test]
    fn vault_catalogue_lists_three_prefabs() {
        let db = vaults();

        assert_eq!(db.vault.len(), 3);

        for (id, name, biome_id, min_floor, loot, guards) in [
            ("crypt_ossuary", "Krypta ossuarium", "crypts", 2, 2, 0),
            ("scorched_forge", "Spalona kuźnia", "scorched", 3, 2, 0),
            ("forge_cache", "Kuźnicza skrytka", "forges", 5, 2, 1),
        ] {
            let vault = vault(id).unwrap_or_else(|| panic!("missing vault `{id}`"));
            assert_eq!(vault.name, name);
            assert_eq!(vault.biomes, vec![biome_id.to_owned()]);
            assert_eq!(vault.min_floor, min_floor);
            assert!(vault.weight > 0);

            let cells: Vec<char> = vault.layout.iter().flat_map(|row| row.chars()).collect();
            assert_eq!(cells.iter().filter(|&&cell| cell == '$').count(), loot);
            assert_eq!(cells.iter().filter(|&&cell| cell == 'g').count(), guards);
        }

        for (biome_id, vault_id) in [
            (BiomeId::Crypts, "crypt_ossuary"),
            (BiomeId::Scorched, "scorched_forge"),
            (BiomeId::Forges, "forge_cache"),
        ] {
            assert!(
                biome(biome_id).vaults.iter().any(|id| id == vault_id),
                "biome `{}` does not reference `{vault_id}`",
                biome_id.id()
            );
        }
    }

    #[test]
    #[should_panic(expected = "duplicate vault id")]
    fn vault_validation_rejects_duplicate_ids() {
        let mut db = copy_vaults();
        let duplicate = db.vault[0].clone();
        db.vault.push(duplicate);
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "has zero weight")]
    fn vault_validation_rejects_zero_weight() {
        let mut db = copy_vaults();
        db.vault[0].weight = 0;
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "has min_floor 0")]
    fn vault_validation_rejects_zero_min_floor() {
        let mut db = copy_vaults();
        db.vault[0].min_floor = 0;
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "lists unknown biome")]
    fn vault_validation_rejects_unknown_biomes() {
        let mut db = copy_vaults();
        db.vault[0].biomes = vec!["swamp".to_owned()];
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "rows must have equal length")]
    fn vault_validation_rejects_uneven_rows() {
        let mut db = copy_vaults();
        db.vault[0].layout[1].push('#');
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "unknown tile")]
    fn vault_validation_rejects_unknown_tiles() {
        let mut db = copy_vaults();
        db.vault[0].layout[1] = "#..%..#".to_owned();
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "needs exactly one opening")]
    fn vault_validation_rejects_a_missing_opening() {
        let mut db = copy_vaults();
        db.vault[0].layout[6] = "#######".to_owned();
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "needs exactly one opening")]
    fn vault_validation_rejects_two_openings() {
        let mut db = copy_vaults();
        db.vault[0].layout[6] = "#.#.###".to_owned();
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "must contain at least one")]
    fn vault_validation_rejects_missing_loot() {
        let mut db = copy_vaults();
        db.vault[0].layout = db.vault[0]
            .layout
            .iter()
            .map(|row| row.replace('$', "."))
            .collect();
        validate_vaults(&db);
    }

    #[test]
    #[should_panic(expected = "lists unknown vault")]
    fn biome_validation_rejects_unknown_vaults() {
        let mut db = copy_biomes();
        db.biome[0].vaults = vec!["missing_vault".to_owned()];
        validate_biomes(&db);
    }

    #[test]
    #[should_panic(expected = "does not list biome")]
    fn biome_validation_rejects_vaults_from_other_biomes() {
        let mut db = copy_biomes();
        db.biome[0].vaults = vec!["forge_cache".to_owned()];
        validate_biomes(&db);
    }
}
