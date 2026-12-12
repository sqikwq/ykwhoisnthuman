//! Dark-fantasy palette and reusable styles.
//!
//! Colors are kept as constants so widgets never hardcode a palette entry.
//! Text styles are `const fn`s, which keeps them usable in `const` contexts
//! and avoids allocating while rendering.

use ratatui::style::{Color, Modifier, Style};

use crate::content::ItemKind;

/// Application background.
pub const BG: Color = Color::Rgb(10, 10, 14);
/// Default foreground text.
pub const FG: Color = Color::Rgb(214, 214, 220);
/// Muted text for hints, dividers, and secondary information.
pub const MUTED: Color = Color::Rgb(120, 120, 132);
/// Dimmed map tiles remembered from earlier turns.
pub const DIM: Color = Color::Rgb(64, 64, 76);
/// Accent used for titles, the player glyph, and filled progress bars.
pub const ACCENT: Color = Color::Rgb(198, 166, 96);
/// Health bar color.
pub const HP: Color = Color::Rgb(190, 64, 64);
/// Mana bar color.
pub const MP: Color = Color::Rgb(70, 112, 196);
/// Experience bar color.
pub const XP: Color = Color::Rgb(206, 176, 64);
/// Positive delta (gains).
pub const DELTA_POS: Color = Color::Rgb(96, 170, 96);
/// Negative delta (losses).
pub const DELTA_NEG: Color = Color::Rgb(190, 84, 84);
/// Border color for panels and popups.
pub const BORDER: Color = Color::Rgb(72, 72, 84);
/// Unfilled part of a progress bar.
pub const TRACK: Color = Color::Rgb(34, 34, 40);
/// Player glyph color.
pub const PLAYER: Color = Color::Rgb(240, 240, 240);

/// Informational log lines, e.g. descending a floor.
pub const INFO: Color = Color::Rgb(94, 190, 202);
/// Rat glyph color.
pub const RAT: Color = Color::Rgb(176, 138, 96);
/// Skeleton glyph color.
pub const SKELETON: Color = Color::Rgb(206, 206, 178);
/// Ghoul glyph color.
pub const GHOUL: Color = Color::Rgb(134, 170, 108);
/// Cultist glyph color.
pub const CULTIST: Color = Color::Rgb(178, 112, 168);
/// Scorched hound glyph color.
pub const HOUND: Color = Color::Rgb(214, 122, 74);
/// Forge golem glyph color.
pub const GOLEM: Color = Color::Rgb(164, 158, 148);
/// Crypt lich glyph color.
pub const LICH: Color = Color::Rgb(150, 196, 138);
/// Ash wyrm glyph color.
pub const WYRM: Color = Color::Rgb(226, 96, 72);
/// Forge titan glyph color.
pub const TITAN: Color = Color::Rgb(198, 176, 132);

/// Crypt wall palette entry.
pub const CRYPT_WALL: Color = Color::Rgb(68, 96, 92);
/// Crypt floor palette entry.
pub const CRYPT_FLOOR: Color = Color::Rgb(94, 124, 112);
/// Crypt accent palette entry.
pub const CRYPT_ACCENT: Color = Color::Rgb(126, 194, 176);
/// Scorched wall palette entry.
pub const SCORCH_WALL: Color = Color::Rgb(94, 62, 50);
/// Scorched floor palette entry.
pub const SCORCH_FLOOR: Color = Color::Rgb(122, 86, 64);
/// Scorched accent palette entry.
pub const SCORCH_ACCENT: Color = Color::Rgb(228, 142, 84);
/// Forge wall palette entry.
pub const FORGE_WALL: Color = Color::Rgb(84, 78, 74);
/// Forge floor palette entry.
pub const FORGE_FLOOR: Color = Color::Rgb(112, 104, 92);
/// Forge accent palette entry.
pub const FORGE_ACCENT: Color = Color::Rgb(232, 168, 88);

/// Weapon glyph color.
pub const ITEM_WEAPON: Color = Color::Rgb(204, 148, 92);
/// Armour glyph color.
pub const ITEM_ARMOR: Color = Color::Rgb(132, 162, 204);
/// Neck accessory glyph color.
pub const ITEM_ACCESSORY: Color = Color::Rgb(184, 150, 212);
/// Ring glyph color.
pub const ITEM_RING: Color = Color::Rgb(222, 192, 104);
/// Potion glyph color.
pub const ITEM_POTION: Color = Color::Rgb(116, 200, 150);
/// Scroll glyph color.
pub const ITEM_SCROLL: Color = Color::Rgb(206, 196, 164);

/// Maps a symbolic content color name to a palette entry.
///
/// Unknown names fall back to the default foreground instead of panicking, so
/// a content typo never takes the game down at runtime.
pub fn monster_color(name: &str) -> Color {
    match name {
        "rat" => RAT,
        "skeleton" => SKELETON,
        "ghoul" => GHOUL,
        "cultist" => CULTIST,
        "hound" => HOUND,
        "golem" => GOLEM,
        "lich" => LICH,
        "wyrm" => WYRM,
        "titan" => TITAN,
        _ => FG,
    }
}

/// Maps a symbolic biome wall color name to a palette entry.
///
/// Unknown names fall back to the muted border color instead of panicking.
pub fn biome_wall(name: &str) -> Color {
    match name {
        "crypt_wall" => CRYPT_WALL,
        "scorch_wall" => SCORCH_WALL,
        "forge_wall" => FORGE_WALL,
        _ => BORDER,
    }
}

/// Maps a symbolic biome floor color name to a palette entry.
///
/// Unknown names fall back to the muted text color instead of panicking.
pub fn biome_floor(name: &str) -> Color {
    match name {
        "crypt_floor" => CRYPT_FLOOR,
        "scorch_floor" => SCORCH_FLOOR,
        "forge_floor" => FORGE_FLOOR,
        _ => MUTED,
    }
}

/// Maps a symbolic biome accent color name to a palette entry.
///
/// Unknown names fall back to the default accent instead of panicking.
pub fn biome_accent(name: &str) -> Color {
    match name {
        "crypt_accent" => CRYPT_ACCENT,
        "scorch_accent" => SCORCH_ACCENT,
        "forge_accent" => FORGE_ACCENT,
        _ => ACCENT,
    }
}

/// Maps an item kind to its map glyph color.
pub const fn item_color(kind: ItemKind) -> Color {
    match kind {
        ItemKind::Weapon => ITEM_WEAPON,
        ItemKind::Armor => ITEM_ARMOR,
        ItemKind::Accessory => ITEM_ACCESSORY,
        ItemKind::Ring => ITEM_RING,
        ItemKind::Potion => ITEM_POTION,
        ItemKind::Scroll => ITEM_SCROLL,
    }
}

/// Default body text style.
pub const fn text() -> Style {
    Style::new().fg(FG)
}

/// Text style for HUD labels drawn directly on the application background.
///
/// An explicit background keeps the contrast stable and makes every label cell
/// use the same foreground/background pair.
pub const fn label() -> Style {
    Style::new().fg(FG).bg(BG)
}

/// Secondary, muted text style.
pub const fn muted() -> Style {
    Style::new().fg(MUTED)
}

/// Panel border style.
pub const fn border() -> Style {
    Style::new().fg(BORDER)
}

/// Panel title and emphasis style.
pub const fn accent() -> Style {
    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
}

/// Selected tab style.
pub const fn active_tab() -> Style {
    Style::new().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD)
}

/// Style for a progress delta line.
pub const fn delta(positive: bool) -> Style {
    Style::new().fg(if positive { DELTA_POS } else { DELTA_NEG })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_colors_resolve_and_fall_back() {
        assert_eq!(biome_wall("crypt_wall"), CRYPT_WALL);
        assert_eq!(biome_floor("scorch_floor"), SCORCH_FLOOR);
        assert_eq!(biome_accent("forge_accent"), FORGE_ACCENT);

        // Unknown names must never panic and use a readable default.
        assert_eq!(biome_wall("missing"), BORDER);
        assert_eq!(biome_floor("missing"), MUTED);
        assert_eq!(biome_accent("missing"), ACCENT);
    }

    #[test]
    fn biome_monster_colors_resolve() {
        assert_eq!(monster_color("hound"), HOUND);
        assert_eq!(monster_color("golem"), GOLEM);
        assert_eq!(monster_color("lich"), LICH);
        assert_eq!(monster_color("wyrm"), WYRM);
        assert_eq!(monster_color("titan"), TITAN);
        assert_eq!(monster_color("missing"), FG);
    }
}
