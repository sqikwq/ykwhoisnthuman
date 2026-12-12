//! Bottom HUD: hero stats, equipment, and the recent log.
//!
//! The HUD is split horizontally into 44% / 28% / 28% so that the gauges stay
//! readable while the log keeps room for messages. HP comes from the
//! simulation, XP from the skill totals, and MP stays a `(0, 0)` placeholder
//! until a magic-resource system exists.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{LineGauge, Paragraph, Wrap};

use crate::app::App;
use crate::ui::{fit_text, panel, theme};

/// Number of log lines shown in the HUD.
const LOG_LINES: usize = 3;

/// Renders the HUD in `area`.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let [hero_area, equipment_area, log_area] = Layout::horizontal([
        Constraint::Percentage(44),
        Constraint::Percentage(28),
        Constraint::Percentage(28),
    ])
    .areas(area);

    render_hero(frame, hero_area, app);
    render_equipment(frame, equipment_area, app);
    render_log(frame, log_area, app);
}

fn render_hero(frame: &mut Frame, area: Rect, app: &App) {
    let block = panel("Bohater");
    let inner = block.inner(area);

    frame.render_widget(block, area);

    let hp = (
        app.world.player.hp.max(0) as u32,
        app.world.player.max_hp_total().max(0) as u32,
    );

    let [hp_row, mp_row, xp_row] = Layout::vertical([Constraint::Length(1); 3]).areas(inner);

    let xp = app.world.skills.overall_progress();

    frame.render_widget(stat_gauge("HP", hp, theme::HP), hp_row);
    frame.render_widget(stat_gauge("MP", app.mp, theme::MP), mp_row);
    frame.render_widget(stat_gauge("XP", xp, theme::XP), xp_row);
}

fn render_equipment(frame: &mut Frame, area: Rect, app: &App) {
    let block = panel("Ekwipunek");
    let inner = block.inner(area);

    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let player = &app.world.player;
    let name = |id: Option<&'static str>| match id {
        Some(id) => crate::ui::item_label_compact(&app.world, id),
        None => "-".to_owned(),
    };
    let width = usize::from(inner.width);

    let mut lines = vec![
        Line::from(fit_text(
            &format!(
                "Atak {}  Obrona {}",
                player.attack_total(),
                player.defense_total()
            ),
            width,
        )),
        Line::from(slot_pair(
            &format!("B: {}", name(player.equipment.weapon)),
            &format!("P: {}", name(player.equipment.armor)),
            width,
        )),
        Line::from(slot_pair(
            &format!("A: {}", name(player.equipment.accessory)),
            &format!("R: {}", name(player.equipment.ring)),
            width,
        )),
    ];

    if inner.height >= 4 {
        lines.push(Line::from(fit_text(
            &format!("Zabójstwa: {}", app.world.kills),
            width,
        )));
    }

    // Never render more rows than the panel actually has.
    lines.truncate(usize::from(inner.height));

    frame.render_widget(Paragraph::new(lines).style(theme::text()), inner);
}

/// Splits one row into two equally wide slots, reserving a single separator.
///
/// Both halves are truncated by characters, so the result never exceeds
/// `width` even with Polish diacritics and the ellipsis glyph.
fn slot_pair(left: &str, right: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }

    let left_width = width / 2;
    let right_width = width - left_width;
    // Keep one column free as the visual separator between the slots.
    let left_text_width = left_width.saturating_sub(1);
    let left_text = fit_text(left, left_text_width);
    let right_text = fit_text(right, right_width);

    let mut line = format!("{left_text:<left_width$}");
    line.push_str(&right_text);
    line
}

fn render_log(frame: &mut Frame, area: Rect, app: &App) {
    let paragraph = Paragraph::new(app.log.widget_lines(LOG_LINES))
        .style(theme::text())
        .wrap(Wrap { trim: true })
        .block(panel("Log"));

    frame.render_widget(paragraph, area);
}

/// Builds a line gauge whose label sits outside the bar.
///
/// `LineGauge` draws the label first and the bar after it, so every label cell
/// keeps the same foreground/background pair regardless of the fill ratio.
fn stat_gauge(label: &str, value: (u32, u32), color: Color) -> LineGauge<'static> {
    let (current, maximum) = value;
    let ratio = if maximum == 0 {
        0.0
    } else {
        f64::from(current.min(maximum)) / f64::from(maximum)
    };

    LineGauge::default()
        .style(theme::label())
        .filled_style(Style::new().fg(color))
        .unfilled_style(Style::new().fg(theme::TRACK))
        .ratio(ratio)
        .label(format!("{label} {current}/{maximum}"))
}

#[cfg(test)]
mod tests {
    use super::slot_pair;

    use crate::app::App;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn draw_at(width: u16, height: u16, app: &App) -> String {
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

    fn draw(app: &App) -> String {
        draw_at(120, 40, app)
    }

    fn equipped_app() -> App {
        let mut app = App::new(42, false);
        app.world.player.equipment.weapon = Some("war_axe");
        app.world.player.equipment.armor = Some("chain_mail");
        app.world.player.equipment.accessory = Some("amulet_health");
        app.world.player.equipment.ring = Some("ring_protection");
        app
    }

    #[test]
    fn hud_shows_the_equipped_weapon_and_totals() {
        let mut app = App::new(42, false);
        app.world.player.equipment.weapon = Some("war_axe");

        let text = draw(&app);

        assert!(text.contains("B: Topór"), "buffer was: {text:?}");
        assert!(text.contains("Atak 10  Obrona 2"), "buffer was: {text:?}");
        assert!(text.contains("P: -"), "buffer was: {text:?}");
    }

    #[test]
    fn hud_shows_all_slots_at_both_supported_sizes() {
        let app = equipped_app();

        for (width, height) in [(120, 40), (100, 30)] {
            let text = draw_at(width, height, &app);

            for needle in [
                "Atak",
                "Obrona",
                "B:",
                "P:",
                "A:",
                "R:",
                "Kolczuga",
                "Pierścień",
            ] {
                assert!(
                    text.contains(needle),
                    "{width}x{height} missing {needle:?}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn slot_pairs_never_exceed_the_available_width() {
        for width in 0..=80 {
            let line = slot_pair("B: Topór wojenny", "P: Pierścień ochrony", width);

            assert!(
                line.chars().count() <= width,
                "width {width} produced {line:?}"
            );
        }
    }

    #[test]
    fn kills_line_appears_only_when_the_panel_is_tall_enough() {
        let mut app = App::new(42, false);
        app.world.kills = 3;

        let tall = draw_at(120, 40, &app);
        let short = draw_at(100, 30, &app);

        assert!(tall.contains("Zabójstwa: 3"), "buffer was: {tall:?}");
        assert!(!short.contains("Zabójstwa"), "buffer was: {short:?}");
    }

    #[test]
    fn hud_marks_cursed_gear_with_a_bang() {
        let mut app = App::new(42, false);
        app.world.player.equipment.weapon = Some("cursed_blade");

        let text = draw(&app);

        assert!(text.contains("B: !Ostrze"), "buffer was: {text:?}");
    }

    #[test]
    fn hud_hp_uses_the_equipment_bonus() {
        let mut app = App::new(42, false);
        app.world.player.equipment.accessory = Some("amulet_health");

        let text = draw(&app);

        assert!(text.contains("HP 50/60"), "buffer was: {text:?}");
    }
}
