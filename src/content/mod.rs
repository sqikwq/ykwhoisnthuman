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

static MONSTERS: LazyLock<MonsterDb> = LazyLock::new(|| {
    let db: MonsterDb = match toml::from_str(include_str!("monsters.toml")) {
        Ok(db) => db,
        Err(error) => panic!("invalid monsters.toml: {error}"),
    };

    validate(&db);
    db
});

/// Returns the validated monster catalogue.
pub fn monsters() -> &'static MonsterDb {
    &MONSTERS
}

/// Checks the invariants that the simulation and UI rely on.
fn validate(db: &MonsterDb) {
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
}
