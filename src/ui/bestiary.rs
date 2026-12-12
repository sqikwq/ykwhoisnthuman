//! Bestiary overlay: persistent kill counts and learned weaknesses.
//!
//! The list follows the content catalogue order. A species the player has never
//! killed stays an unknown entry, its weakness is hidden until
//! [`WEAKNESS_KILLS`] kills, and only then are the Polish weakness name and its
//! hint revealed. Rendering never touches simulation state; [`App`] owns the
//! selection and the simulation only records kills in the profile.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};

use crate::app::App;
use crate::content::{self, MonsterTemplate};
use crate::meta::WEAKNESS_KILLS;
use crate::ui::{fit_text, panel, theme};

/// Preferred popup width in columns.
const WIDTH: u16 = 88;
/// Rows taken by the border and the footer.
const CHROME: u16 = 3;

/// Renders the bestiary popup over `area`.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let entries = u16::try_from(content::monsters().monsters.len()).unwrap_or(u16::MAX);
    let popup = area.centered(
        Constraint::Length(WIDTH.min(area.width)),
        Constraint::Length(entries.saturating_add(CHROME).min(area.height)),
    );
    frame.render_widget(Clear, popup);

    let block = panel("Bestiariusz");
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    // One footer row, the rest is the scrolling list.
    if inner.width == 0 || inner.height < 2 {
        return;
    }

    let list_height = inner.height - 1;
    let visible_rows = usize::from(list_height);
    let offset = if app.bestiary_selected < visible_rows {
        0
    } else {
        app.bestiary_selected + 1 - visible_rows
    };
    let width = usize::from(inner.width);

    let mut lines = Vec::new();

    for row in 0..visible_rows {
        lines.push(monster_line(app, offset + row, width));
    }

    let list_area = Rect::new(inner.x, inner.y, inner.width, list_height);
    frame.render_widget(Paragraph::new(lines).style(theme::text()), list_area);

    let footer = Line::styled(
        fit_text("j/k wybór  Esc/v zamknij  q wyjście", width),
        theme::muted(),
    );
    let footer_area = Rect::new(inner.x, inner.y.saturating_add(list_height), inner.width, 1);
    frame.render_widget(Paragraph::new(footer), footer_area);
}

/// Builds one bestiary row; out-of-range indices render an empty line.
fn monster_line(app: &App, index: usize, width: usize) -> Line<'static> {
    let Some(template) = content::monsters().monsters.get(index) else {
        return Line::styled(String::new(), theme::muted());
    };

    let selected = index == app.bestiary_selected;
    let style = if selected {
        Style::new().fg(theme::BG).bg(theme::ACCENT)
    } else {
        theme::text()
    };

    Line::styled(fit_text(&row_text(app, template), width), style)
}

/// Formats one bestiary entry from the profile's kill counter.
fn row_text(app: &App, template: &MonsterTemplate) -> String {
    let kills = app.profile.monster_kills(&template.id);

    if kills == 0 {
        return "??? (nie spotkany)".to_owned();
    }

    format!(
        "{} — zabójstwa: {kills} — {}",
        template.name,
        weakness_text(template, kills)
    )
}

/// Reveals the weakness name and hint only after enough kills.
fn weakness_text(template: &MonsterTemplate, kills: u32) -> String {
    if kills < WEAKNESS_KILLS {
        return format!("słabość: ? (pokonaj {WEAKNESS_KILLS}×)");
    }

    match (&template.weakness, &template.weakness_hint) {
        (Some(weakness), Some(hint)) => {
            format!("słabość: {} ({hint})", weakness_name(weakness))
        }
        (Some(weakness), None) => format!("słabość: {}", weakness_name(weakness)),
        (None, _) => "słabość: brak".to_owned(),
    }
}

/// Polish label for a content weakness id.
fn weakness_name(weakness: &str) -> &'static str {
    match weakness {
        "fire" => "ogień",
        "silver" => "srebro",
        "holy" => "świętość",
        "frost" => "mróz",
        "acid" => "kwas",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn draw(width: u16, height: u16, app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");

        terminal
            .draw(|frame| crate::ui::render(frame, app))
            .expect("headless draw");

        let buffer = terminal.backend().buffer();

        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect()
    }

    fn overlay_app() -> App {
        let mut app = App::new(7, false);
        app.bestiary_open = true;
        app
    }

    #[test]
    fn overlay_fits_both_supported_sizes() {
        let app = overlay_app();

        for (width, height) in [(100, 30), (120, 40)] {
            let text = draw(width, height, &app);

            assert!(text.contains("Bestiariusz"), "{width}x{height}: {text:?}");
            assert!(text.contains("Esc/v zamknij"), "{width}x{height}: {text:?}");
            // Every catalogue entry is visible at the minimum size.
            assert_eq!(
                text.matches("??? (nie spotkany)").count(),
                content::monsters().monsters.len(),
                "{width}x{height}: {text:?}"
            );
        }
    }

    #[test]
    fn unseen_species_stay_hidden() {
        let app = overlay_app();
        let text = draw(100, 30, &app);

        assert!(text.contains("??? (nie spotkany)"), "buffer was: {text:?}");
        assert!(!text.contains("Lisz Krypty"), "buffer was: {text:?}");
    }

    #[test]
    fn kills_show_the_creature_and_hide_the_weakness_until_the_threshold() {
        let mut app = overlay_app();
        app.profile.seen_monsters.insert("rat".to_owned(), 1);
        app.profile
            .seen_monsters
            .insert("crypt_lich".to_owned(), WEAKNESS_KILLS - 1);

        let text = draw(120, 40, &app);

        assert!(
            text.contains("Szczur — zabójstwa: 1"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("Lisz Krypty — zabójstwa: 2"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("słabość: ? (pokonaj 3×)"),
            "buffer was: {text:?}"
        );
        assert!(
            !text.contains("słabość: świętość"),
            "the weakness must stay hidden: {text:?}"
        );
    }

    #[test]
    fn three_kills_reveal_the_weakness_name_and_hint() {
        let mut app = overlay_app();
        app.profile
            .seen_monsters
            .insert("crypt_lich".to_owned(), WEAKNESS_KILLS);

        let text = draw(120, 40, &app);

        assert!(
            text.contains("Lisz Krypty — zabójstwa: 3"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("słabość: świętość (Święcona stal pali nieumarłych.)"),
            "buffer was: {text:?}"
        );
    }

    #[test]
    fn creatures_without_a_weakness_say_so() {
        let mut app = overlay_app();
        app.profile.seen_monsters.insert("rat".to_owned(), 10);

        let text = draw(120, 40, &app);

        assert!(text.contains("słabość: brak"), "buffer was: {text:?}");
    }

    #[test]
    fn selection_scrolls_the_list_in_a_short_panel() {
        let mut app = overlay_app();
        app.profile
            .seen_monsters
            .insert("rat".to_owned(), WEAKNESS_KILLS);

        let top = draw(100, 6, &app);
        assert!(top.contains("Szczur"), "buffer was: {top:?}");

        // Three visible rows: selecting the fourth scrolls the first row away.
        app.bestiary_selected = 3;
        let scrolled = draw(100, 6, &app);

        assert!(!scrolled.contains("Szczur"), "buffer was: {scrolled:?}");
        assert!(scrolled.contains("???"), "buffer was: {scrolled:?}");
    }

    #[test]
    fn row_text_covers_every_state() {
        let template = content::monster("crypt_lich").expect("lich exists");

        assert_eq!(weakness_text(template, 0), "słabość: ? (pokonaj 3×)");
        assert_eq!(
            weakness_text(template, WEAKNESS_KILLS),
            "słabość: świętość (Święcona stal pali nieumarłych.)"
        );
    }
}
