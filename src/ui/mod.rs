//! Terminal UI rendering.

pub mod terminal;
pub mod theme;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::app::App;

/// Renders the current application state.
///
/// This is a placeholder for M0. The Preset A layout arrives in M1.
pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();

    let [_, center, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(6),
        Constraint::Fill(1),
    ])
    .areas(area);

    let debug = if app.debug { "on" } else { "off" };
    let lines = vec![
        Line::from("ykwhoisnthuman"),
        Line::from("M0: setup projektu"),
        Line::from(format!("seed: {}", app.seed)),
        Line::from(format!("debug: {debug}")),
        Line::from("q - wyjscie"),
    ];

    let paragraph = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .style(Style::default());

    frame.render_widget(paragraph, center);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn render_draws_the_title() {
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("test terminal");
        let app = App::new(42, false);

        terminal
            .draw(|frame| render(frame, &app))
            .expect("headless draw");

        let buffer = terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|cell| cell.symbol()).collect();

        assert!(text.contains("ykwhoisnthuman"), "buffer was: {text:?}");
        assert!(text.contains("M0: setup projektu"));
    }
}
