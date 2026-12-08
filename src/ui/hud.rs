//! Bottom HUD: hero stats, equipment, and the recent log.
//!
//! The HUD is split horizontally into 44% / 28% / 28% so that the gauges stay
//! readable while the log keeps room for messages. HP comes from the
//! simulation; MP and XP stay placeholders until M4/M5.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{LineGauge, Paragraph, Wrap};

use crate::app::App;
use crate::ui::{panel, theme};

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
    render_equipment(frame, equipment_area);
    render_log(frame, log_area, app);
}

fn render_hero(frame: &mut Frame, area: Rect, app: &App) {
    let block = panel("Bohater");
    let inner = block.inner(area);

    frame.render_widget(block, area);

    let hp = (
        app.world.player.hp.max(0) as u32,
        app.world.player.max_hp.max(0) as u32,
    );

    // The kill counter needs a fourth row; short HUDs keep the three gauges.
    if inner.height >= 4 {
        let [hp_row, mp_row, xp_row, kills_row] =
            Layout::vertical([Constraint::Length(1); 4]).areas(inner);

        frame.render_widget(stat_gauge("HP", hp, theme::HP), hp_row);
        frame.render_widget(stat_gauge("MP", app.mp, theme::MP), mp_row);
        frame.render_widget(stat_gauge("XP", app.xp, theme::XP), xp_row);
        frame.render_widget(
            Paragraph::new(Line::from(format!("Zabójstwa: {}", app.world.kills)))
                .style(theme::text()),
            kills_row,
        );
    } else {
        let [hp_row, mp_row, xp_row] = Layout::vertical([Constraint::Length(1); 3]).areas(inner);

        frame.render_widget(stat_gauge("HP", hp, theme::HP), hp_row);
        frame.render_widget(stat_gauge("MP", app.mp, theme::MP), mp_row);
        frame.render_widget(stat_gauge("XP", app.xp, theme::XP), xp_row);
    }
}

fn render_equipment(frame: &mut Frame, area: Rect) {
    let lines = vec![
        Line::from("Bron: Rdzawy miecz"),
        Line::from("Pancerz: Skorzany kaptur"),
        Line::from("Akcesorium: -"),
    ];

    let paragraph = Paragraph::new(lines)
        .style(theme::text())
        .block(panel("Ekwipunek"));

    frame.render_widget(paragraph, area);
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
