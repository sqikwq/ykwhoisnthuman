//! Terminal UI rendering.
//!
//! [`render`] is the single entry point. It computes the Preset A layout,
//! delegates each region to a module, and draws the optional debug overlay.

pub mod bestiary;
pub mod death_screen;
pub mod hud;
pub mod inventory;
pub mod layout;
pub mod log;
pub mod map_view;
pub mod meta;
pub mod sidebar;
pub mod terminal;
pub mod theme;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::symbols;
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::app::App;
use crate::content;
use crate::sim::status::StatusKind;
use crate::sim::world::World;

/// Renders the current application state.
pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();

    // Paint the whole screen first so every panel sits on the same dark
    // background instead of inheriting the terminal's default color.
    frame.render_widget(Block::default().style(Style::new().bg(theme::BG)), area);

    if app.world.is_dead() {
        death_screen::render(frame, area, app);
    } else {
        match layout::compute(area) {
            Ok(layout) => {
                sidebar::render(frame, layout.sidebar, app);
                map_view::render(frame, layout.map, &app.world);
                hud::render(frame, layout.hud, app);

                if app.inventory_open {
                    inventory::render(frame, area, app);
                }
            }
            Err(_) => render_too_small(frame, area),
        }
    }

    // The bestiary is a read-only overlay drawn above the normal HUD.
    if app.bestiary_open {
        bestiary::render(frame, area, app);
    }

    // The upgrade overlay sits above both the gameplay screen and the death
    // screen so a player can spend insights either way.
    if app.upgrades_open {
        meta::render(frame, area, app);
    }

    if app.show_debug {
        render_debug_overlay(frame, area, app);
    }
}

/// Renders the minimum-size message and nothing else.
fn render_too_small(frame: &mut Frame, area: Rect) {
    let [_, middle, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(area);

    let lines = vec![
        Line::from("Terminal za maly"),
        Line::from(format!(
            "wymagane {}x{}, masz {}x{}",
            layout::MIN_WIDTH,
            layout::MIN_HEIGHT,
            area.width,
            area.height
        )),
    ];

    frame.render_widget(Paragraph::new(lines).centered(), middle);
}

fn render_debug_overlay(frame: &mut Frame, area: Rect, app: &App) {
    let width = area.width.min(46);
    let height = area.height.min(12);
    let overlay = area.centered(Constraint::Length(width), Constraint::Length(height));

    frame.render_widget(Clear, overlay);

    let lines = vec![
        Line::from(format!("seed: {}", app.seed)),
        Line::from(format!("rozmiar: {}x{}", area.width, area.height)),
        Line::from(format!("tura: {}", app.world.turn)),
        Line::from(format!("ramki: {}", app.frames)),
        Line::from(format!("fps: {}", app.fps())),
        Line::from(format!("pos: {}", app.world.player.pos)),
        Line::from(format!("pietro: {}", app.world.floor)),
        Line::from(format!("potwory: {}", app.world.monsters.len())),
        Line::from(format!(
            "ekwipunek: {}/{}",
            app.world.player.inventory.len(),
            crate::sim::world::INVENTORY_MAX
        )),
        Line::from(format!(
            "stan: {}",
            if app.world.is_dead() {
                "Dead"
            } else {
                "Playing"
            }
        )),
    ];

    let paragraph = Paragraph::new(lines)
        .style(theme::text())
        .block(panel("DEBUG (F1)"));

    frame.render_widget(paragraph, overlay);
}

/// Truncates `text` to at most `width` characters (UTF-8 scalar values).
///
/// Overlong text loses its last character to an ellipsis so callers never
/// overflow a panel; an empty width yields an empty string.
pub(crate) fn fit_text(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }

    if text.chars().count() <= width {
        return text.to_owned();
    }

    let mut fitted: String = text.chars().take(width - 1).collect();
    fitted.push('…');
    fitted
}

/// Resolves an item name for the inventory overlay, flagging curses.
///
/// The suffix is appended before truncation, so cursed gear stays recognisable
/// even in a narrow row; non-cursed items keep their plain display name.
pub(crate) fn item_label(world: &World, template_id: &'static str) -> String {
    let name = world.display_name(template_id);

    match content::item(template_id) {
        Some(template) if template.cursed => format!("{name} (przeklęty)"),
        _ => name,
    }
}

/// Resolves an item name for the narrow HUD slots, marking curses with `!`.
pub(crate) fn item_label_compact(world: &World, template_id: &'static str) -> String {
    let name = world.display_name(template_id);

    match content::item(template_id) {
        Some(template) if template.cursed => format!("!{name}"),
        _ => name,
    }
}

/// Polish label for a status kind.
///
/// UI-only text lives here so the simulation stays free of rendered strings.
pub(crate) fn status_name(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Bleed => "Krwawienie",
        StatusKind::Poison => "Otrucie",
        StatusKind::Strength => "Siła",
    }
}

/// Polish label for a count of turns, e.g. `1 tura`, `2 tury`, `5 tur`.
pub(crate) fn turns_label(turns: u32) -> &'static str {
    let last = turns % 10;
    let hundreds = turns % 100;

    if turns == 1 {
        "tura"
    } else if (2..=4).contains(&last) && !(12..=14).contains(&hundreds) {
        "tury"
    } else {
        "tur"
    }
}

/// Builds a bordered panel with an accent title.
///
/// Titles are padded with one space on each side when they fit the narrowest
/// panel (the sidebar at 100 columns); longer titles are left as-is so they are
/// not truncated.
pub(crate) fn panel(title: &str) -> Block<'static> {
    const NARROWEST_TITLE_WIDTH: usize = 20;

    let label = if title.chars().count() + 2 <= NARROWEST_TITLE_WIDTH {
        format!(" {title} ")
    } else {
        title.to_owned()
    };

    Block::bordered()
        .border_set(symbols::border::ROUNDED)
        .border_style(theme::border())
        .title(Line::from(label).style(theme::accent()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::SidebarTab;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;

    fn draw_rows(width: u16, height: u16, app: &App) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");

        terminal
            .draw(|frame| render(frame, app))
            .expect("headless draw");

        let buffer = terminal.backend().buffer();

        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    fn draw(width: u16, height: u16, app: &App) -> String {
        draw_rows(width, height, app).concat()
    }

    fn find_text(buffer: &Buffer, needle: &str) -> (u16, u16) {
        for y in 0..buffer.area.height {
            let row: String = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect();

            if let Some(byte_index) = row.find(needle) {
                let x = row[..byte_index].chars().count() as u16;
                return (x, y);
            }
        }

        panic!("missing text {needle:?}");
    }

    fn relative_luminance(color: Color) -> f64 {
        let Color::Rgb(red, green, blue) = color else {
            panic!("expected an RGB color, got {color:?}");
        };

        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };

        0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
    }

    fn contrast_ratio(a: Color, b: Color) -> f64 {
        let (lighter, darker) = {
            let (a, b) = (relative_luminance(a), relative_luminance(b));
            if a >= b { (a, b) } else { (b, a) }
        };

        (lighter + 0.05) / (darker + 0.05)
    }

    #[test]
    fn renders_all_regions_on_a_full_size_terminal() {
        let app = App::new(42, false);
        let text = draw(120, 40, &app);

        assert!(text.contains("Skille"), "buffer was: {text:?}");
        assert!(text.contains("Piętro 1"), "buffer was: {text:?}");
        assert!(text.contains("HP 50/50"), "buffer was: {text:?}");
        assert!(text.contains("MP 0/0"), "buffer was: {text:?}");
        assert!(text.contains("XP 0/200"), "buffer was: {text:?}");
    }

    #[test]
    fn progress_tab_title_is_visible_at_minimum_size() {
        let mut app = App::new(0, false);
        app.tab = SidebarTab::Progress;

        let rows = draw_rows(100, 30, &app);
        // Row 0 holds the tabs; row 1 is the top border of the tab body.
        let sidebar_top: String = rows[1].chars().take(22).collect();

        assert!(
            sidebar_top.contains("Od ostatniej próby"),
            "row was: {sidebar_top:?}"
        );
    }

    #[test]
    fn gauge_labels_are_uniform_and_high_contrast_at_minimum_size() {
        let mut app = App::new(42, false);
        // Damage the hero so the HP bar has both filled and unfilled cells, and
        // add partial skill XP so the XP bar has a filled run too.
        app.world.player.hp = 25;
        app.world.skills.xp[crate::sim::skills::SkillId::Combat.index()] = 20;

        for (width, height) in [(100, 30), (120, 40)] {
            let mut terminal =
                Terminal::new(TestBackend::new(width, height)).expect("test terminal");

            terminal
                .draw(|frame| render(frame, &app))
                .expect("headless draw");

            let buffer = terminal.backend().buffer();

            for (label, fill, has_fill) in [
                ("HP 25/50", theme::HP, true),
                ("MP 0/0", theme::MP, false),
                ("XP 20/200", theme::XP, true),
            ] {
                let (x, y) = find_text(buffer, label);
                let first = &buffer[(x, y)];

                assert_eq!(first.fg, theme::FG, "{width}x{height} {label:?} fg");
                assert_eq!(first.bg, theme::BG, "{width}x{height} {label:?} bg");

                for offset in 0..label.chars().count() as u16 {
                    let cell = &buffer[(x + offset, y)];
                    assert_eq!(
                        cell.fg, first.fg,
                        "{width}x{height} {label:?} cell {offset} fg"
                    );
                    assert_eq!(
                        cell.bg, first.bg,
                        "{width}x{height} {label:?} cell {offset} bg"
                    );
                }

                let contrast = contrast_ratio(first.fg, first.bg);
                assert!(
                    contrast >= 4.5,
                    "{width}x{height} contrast for {label:?} was {contrast}"
                );

                let bar_cells: Vec<_> = (0..width)
                    .map(|column| &buffer[(column, y)])
                    .filter(|cell| cell.symbol() == "─")
                    .collect();

                let expected_first = if has_fill { fill } else { theme::TRACK };

                assert_eq!(
                    bar_cells.first().map(|cell| cell.fg),
                    Some(expected_first),
                    "{width}x{height} first bar cell for {label:?}"
                );
                assert_eq!(
                    bar_cells.last().map(|cell| cell.fg),
                    Some(theme::TRACK),
                    "{width}x{height} unfilled bar for {label:?}"
                );
            }
        }
    }

    #[test]
    fn long_log_entry_wraps_across_multiple_rows() {
        let mut app = App::new(42, false);
        let entry = "slowo ".repeat(16);
        app.log = log::Log::new();
        app.log.push(entry.clone(), theme::text());

        let rows = draw_rows(100, 30, &app);
        let hud = layout::compute(Rect::new(0, 0, 100, 30))
            .expect("100x30 is supported")
            .hud;
        let [_, _, log_area] = Layout::horizontal([
            Constraint::Percentage(44),
            Constraint::Percentage(28),
            Constraint::Percentage(28),
        ])
        .areas(hud);
        let inner = panel("Log").inner(log_area);

        let log_rows: Vec<String> = (inner.top()..inner.bottom())
            .map(|y| {
                (inner.left()..inner.right())
                    .map(|x| rows[y as usize].chars().nth(x as usize).unwrap_or(' '))
                    .collect()
            })
            .collect();

        let non_empty = log_rows.iter().filter(|row| !row.trim().is_empty()).count();

        assert!(non_empty >= 2, "log rows were: {log_rows:?}");

        for row in &log_rows {
            assert!(
                !row.contains(&entry),
                "single row contained the whole entry: {row:?}"
            );
        }
    }

    #[test]
    fn renders_too_small_message_and_nothing_else() {
        let app = App::new(42, false);
        let text = draw(60, 20, &app);

        assert!(text.contains("Terminal za maly"), "buffer was: {text:?}");
        assert!(text.contains("wymagane 100x30, masz 60x20"));
        assert!(!text.contains("Piętro 1"), "buffer was: {text:?}");
    }

    #[test]
    fn debug_overlay_shows_seed_and_size() {
        let app = App::new(7, true);
        let text = draw(120, 40, &app);

        assert!(text.contains("DEBUG (F1)"), "buffer was: {text:?}");
        assert!(text.contains("seed: 7"), "buffer was: {text:?}");
        assert!(text.contains("rozmiar: 120x40"), "buffer was: {text:?}");
    }

    #[test]
    fn hud_shows_real_player_hit_points_and_kills() {
        let mut app = App::new(42, false);
        app.world.player.hp = 37;
        app.world.kills = 3;

        let text = draw(120, 40, &app);

        assert!(text.contains("HP 37/50"), "buffer was: {text:?}");
        assert!(text.contains("Zabójstwa: 3"), "buffer was: {text:?}");
    }
}
