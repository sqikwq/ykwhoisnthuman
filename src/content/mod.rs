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

/// Color names accepted in `monsters.toml`.
///
/// The UI maps these names to palette entries in `ui::theme`, so content never
/// stores raw hex values.
pub const MONSTER_COLORS: [&str; 4] = ["rat", "skeleton", "ghoul", "cultist"];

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
}

/// The full monster catalogue.
#[derive(Debug, Deserialize)]
pub struct MonsterDb {
    /// All monster species, in file order.
    pub monsters: Vec<MonsterTemplate>,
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

/// Returns the validated monster catalogue.
pub fn monsters() -> &'static MonsterDb {
    &MONSTERS
}

/// Returns the validated item catalogue.
pub fn items() -> &'static ItemDb {
    &ITEMS
}

/// Looks up an item template by its stable id.
pub fn item(id: &str) -> Option<&'static ItemTemplate> {
    items().items.iter().find(|item| item.id.as_str() == id)
}

/// Looks up a monster template by its stable id.
pub fn monster(id: &str) -> Option<&'static MonsterTemplate> {
    monsters().monsters.iter().find(|monster| monster.id == id)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_loads_and_contains_the_four_species() {
        let db = monsters();

        assert_eq!(db.monsters.len(), 4);

        for id in ["rat", "skeleton", "ghoul", "cultist"] {
            assert!(
                db.monsters.iter().any(|monster| monster.id == id),
                "missing monster `{id}`"
            );
        }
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
    fn item_catalogue_loads_with_the_ten_definitions() {
        let db = items();

        assert_eq!(db.items.len(), 10);
        assert_eq!(db.potion_appearances.len(), 6);
        assert_eq!(db.scroll_appearances.len(), 4);

        for id in [
            "rusty_sword",
            "war_axe",
            "leather_armor",
            "chain_mail",
            "ring_protection",
            "amulet_health",
            "potion_healing",
            "potion_vigor",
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

        let scroll = item("scroll_mapping").expect("scroll exists");
        assert_eq!(scroll.effect, Some(Effect::MagicMapping));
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
}
