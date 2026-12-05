//! Dark-fantasy palette and reusable styles.
//!
//! Colors are kept as constants so widgets never hardcode a palette entry.
//! Text styles are `const fn`s, which keeps them usable in `const` contexts
//! and avoids allocating while rendering.

use ratatui::style::{Color, Modifier, Style};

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
