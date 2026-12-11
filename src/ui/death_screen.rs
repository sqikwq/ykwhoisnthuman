//! Full-screen death summary.
//!
//! Rendered instead of the normal Preset A layout once the run ends. It keeps
//! the run's key facts visible and offers the two valid actions: restart or
//! quit.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::app::App;
use crate::meta::DeathReport;
use crate::sim::world::{Cause, GameState};
use crate::ui::{panel, status_name, theme};

/// Popup width in columns, clamped to the terminal.
const WIDTH: u16 = 48;
/// Popup height in rows, clamped to the terminal.
const HEIGHT: u16 = 15;

/// Renders the death overlay for the whole terminal.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    frame.render_widget(Block::default().style(Style::new().bg(theme::BG)), area);

    let popup = area.centered(
        Constraint::Length(WIDTH.min(area.width)),
        Constraint::Length(HEIGHT.min(area.height)),
    );
    frame.render_widget(Clear, popup);

    let cause_line = match app.world.state {
        GameState::Dead {
            cause: Cause::Monster(name),
        } => format!("Zabił cię: {name}"),
        GameState::Dead {
            cause: Cause::Status(kind),
        } => format!("Zginąłeś od: {}", status_name(kind)),
        GameState::Playing => "Przyczyna nieznana".to_owned(),
    };

    let title = Line::styled(
        "ZGINĄŁEŚ",
        Style::new()
            .fg(theme::DELTA_NEG)
            .add_modifier(Modifier::BOLD),
    );

    let mut lines = vec![
        title,
        Line::from(cause_line),
        Line::from(format!("Piętro: {}", app.world.floor)),
        Line::from(format!("Tury: {}", app.world.turn)),
        Line::from(format!("Zabójstwa: {}", app.world.kills)),
        Line::from(format!("Seed: {}", app.seed)),
        Line::from(""),
        Line::styled(
            "r — nowa próba, m — ulepszenia, q — wyjście",
            theme::muted(),
        ),
    ];

    if let Some(report) = &app.death_report {
        lines.splice(7..7, report_lines(report));
    }

    let paragraph = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .style(theme::text())
        .block(panel("Koniec próby"));

    frame.render_widget(paragraph, popup);
}

/// Builds the meta-progression report block shown between the run facts and the
/// key hints.
fn report_lines(report: &DeathReport) -> Vec<Line<'static>> {
    let mut depth = vec![Span::styled(
        format!("Rekord piętra: {}", report.best_depth),
        theme::text(),
    )];
    if report.new_best_depth {
        depth.push(Span::styled(" (nowy rekord!)", theme::delta(true)));
    }

    let mut kills = vec![Span::styled(
        format!("Rekord zabójstw: {}", report.best_kills),
        theme::text(),
    )];
    if report.new_best_kills {
        kills.push(Span::styled(" (nowy rekord!)", theme::delta(true)));
    }

    vec![
        Line::styled(
            format!(
                "Zdobyte insighty: +{} (razem {})",
                report.insights_earned, report.total_insights
            ),
            theme::accent(),
        ),
        Line::from(depth),
        Line::from(kills),
        Line::from(format!("Próba: {}", report.runs)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::status::StatusKind;
    use crate::sim::world::{Cause, GameState};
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

    fn dead_app() -> App {
        let mut app = App::new(7, false);
        app.world.player.hp = 0;
        app.world.state = GameState::Dead {
            cause: Cause::Monster("Ghul"),
        };
        app
    }

    #[test]
    fn death_screen_shows_the_run_summary() {
        let app = dead_app();
        let text = draw(&app);

        assert!(text.contains("ZGINĄŁEŚ"), "buffer was: {text:?}");
        assert!(text.contains("Zabił cię: Ghul"));
        assert!(text.contains("Piętro: 1"));
        assert!(text.contains("Tury: 0"));
        assert!(text.contains("Zabójstwa: 0"));
        assert!(text.contains("Seed: 7"));
        assert!(text.contains("r — nowa próba"));
    }

    #[test]
    fn death_screen_replaces_the_normal_panels() {
        let app = dead_app();
        let text = draw(&app);

        assert!(!text.contains("Skille"), "buffer was: {text:?}");
        assert!(!text.contains("Bohater"), "buffer was: {text:?}");
        assert!(!text.contains("Ekwipunek"), "buffer was: {text:?}");
    }

    #[test]
    fn death_screen_shows_a_status_cause() {
        let mut app = App::new(7, false);
        app.world.player.hp = 0;
        app.world.state = GameState::Dead {
            cause: Cause::Status(StatusKind::Poison),
        };

        let text = draw(&app);

        assert!(
            text.contains("Zginąłeś od: Otrucie"),
            "buffer was: {text:?}"
        );
    }

    #[test]
    fn death_screen_fits_the_minimum_terminal() {
        let app = dead_app();
        let text = draw_at(100, 30, &app);

        assert!(text.contains("ZGINĄŁEŚ"), "buffer was: {text:?}");
        assert!(text.contains("Zabił cię: Ghul"));
        assert!(
            text.contains("r — nowa próba, m — ulepszenia, q — wyjście"),
            "buffer was: {text:?}"
        );
    }

    fn report() -> crate::meta::DeathReport {
        crate::meta::DeathReport {
            insights_earned: 3,
            total_insights: 8,
            best_depth: 5,
            best_kills: 4,
            new_best_depth: true,
            new_best_kills: false,
            runs: 2,
        }
    }

    #[test]
    fn death_screen_shows_the_meta_report() {
        let mut app = dead_app();
        app.death_report = Some(report());

        let text = draw(&app);

        assert!(
            text.contains("Zdobyte insighty: +3 (razem 8)"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("Rekord piętra: 5 (nowy rekord!)"),
            "buffer was: {text:?}"
        );
        assert!(text.contains("Rekord zabójstw: 4"), "buffer was: {text:?}");
        assert!(
            !text.contains("Rekord zabójstw: 4 (nowy rekord!)"),
            "buffer was: {text:?}"
        );
        assert!(text.contains("Próba: 2"), "buffer was: {text:?}");
    }

    #[test]
    fn death_report_fits_the_minimum_terminal() {
        let mut app = dead_app();
        app.death_report = Some(report());

        let text = draw_at(100, 30, &app);

        assert!(
            text.contains("Zdobyte insighty: +3 (razem 8)"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("Rekord piętra: 5 (nowy rekord!)"),
            "buffer was: {text:?}"
        );
        assert!(text.contains("Próba: 2"), "buffer was: {text:?}");
        assert!(
            text.contains("r — nowa próba, m — ulepszenia, q — wyjście"),
            "buffer was: {text:?}"
        );
    }
}
