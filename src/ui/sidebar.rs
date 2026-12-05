//! Left sidebar with tabs and per-tab placeholder content.
//!
//! The data shown here is intentionally hardcoded until M3/M5 wire the sidebar
//! to the simulation. Layout and styling are final for M1.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Tabs};

use crate::app::{App, SidebarTab};
use crate::ui::{panel, theme};

/// Width reserved for the skill name column.
const NAME_WIDTH: usize = 11;
/// Fixed width of the level segment, e.g. `" Lv 4 "` or `" Lv10 "`.
const LEVEL_WIDTH: usize = 6;

/// Placeholder skills: `(name, level, progress percent)`.
const SKILLS: [(&str, u32, u32); 5] = [
    ("Walka wrecz", 4, 60),
    ("Bron biala", 3, 45),
    ("Unik", 2, 30),
    ("Skradanie", 1, 15),
    ("Magia", 0, 5),
];

/// Placeholder deltas since the previous run: `(text, positive)`.
const PROGRESS: [(&str, bool); 5] = [
    ("+1 Walka wrecz", true),
    ("+5 HP maks.", true),
    ("+ Nowy wpis: Szczur", true),
    ("-2 Unik", false),
    ("-1 Skradanie", false),
];

/// Placeholder active statuses.
const STATUSES: [&str; 2] = ["Krwawienie (2 tury)", "Otrucie (1 tura)"];

/// Renders the sidebar in `area`.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let [tabs_area, body_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);

    render_tabs(frame, tabs_area, app.tab);
    render_body(frame, body_area, app.tab);
}

fn render_tabs(frame: &mut Frame, area: Rect, tab: SidebarTab) {
    let tabs = Tabs::new(["Skille", "Postęp", "Statusy"])
        .select(tab.index())
        .style(theme::muted())
        .highlight_style(theme::active_tab())
        .divider(symbols::line::VERTICAL)
        // No padding so all three tabs fit the minimum sidebar width.
        .padding("", "");

    frame.render_widget(tabs, area);
}

fn render_body(frame: &mut Frame, area: Rect, tab: SidebarTab) {
    let block = panel(match tab {
        SidebarTab::Skills => "Umiejętności",
        SidebarTab::Progress => "Od ostatniej próby",
        SidebarTab::Statuses => "Statusy",
    });
    let inner = block.inner(area);

    let lines = match tab {
        SidebarTab::Skills => skill_lines(inner.width),
        SidebarTab::Progress => progress_lines(),
        SidebarTab::Statuses => status_lines(),
    };

    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(lines).style(theme::text()), inner);
}

/// Builds the aligned skill rows.
fn skill_lines(width: u16) -> Vec<Line<'static>> {
    // Derive the bar width from the available space so lines never overflow
    // the narrowest supported sidebar.
    let bar_width = usize::from(width)
        .saturating_sub(NAME_WIDTH + LEVEL_WIDTH + 2)
        .max(1);

    SKILLS
        .iter()
        .map(|&(name, level, percent)| skill_line(name, level, percent, bar_width))
        .collect()
}

fn skill_line(name: &str, level: u32, percent: u32, bar_width: usize) -> Line<'static> {
    let (filled, empty) = progress_bar(percent, bar_width);

    Line::from(vec![
        Span::styled(format!("{name:<NAME_WIDTH$}"), theme::text()),
        Span::styled(format!(" Lv{level:>2} "), theme::accent()),
        Span::styled("[", theme::muted()),
        Span::styled(filled, theme::accent()),
        Span::styled(empty, theme::muted()),
        Span::styled("]", theme::muted()),
    ])
}

fn progress_lines() -> Vec<Line<'static>> {
    PROGRESS
        .iter()
        .map(|&(text, positive)| Line::from(Span::styled(text, theme::delta(positive))))
        .collect()
}

fn status_lines() -> Vec<Line<'static>> {
    STATUSES
        .iter()
        .map(|status| Line::from(Span::styled(*status, theme::delta(false))))
        .collect()
}

/// Splits `percent` of `width` cells into filled and empty runs.
fn progress_bar(percent: u32, width: usize) -> (String, String) {
    let filled = ((percent as usize * width) / 100).min(width);

    ("#".repeat(filled), ".".repeat(width - filled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_bar_splits_percentage() {
        assert_eq!(
            progress_bar(0, 10),
            ("".to_owned(), "..........".to_owned())
        );
        assert_eq!(
            progress_bar(50, 10),
            ("#####".to_owned(), ".....".to_owned())
        );
        assert_eq!(
            progress_bar(100, 10),
            ("##########".to_owned(), "".to_owned())
        );
        // Values above 100% are clamped instead of panicking.
        assert_eq!(
            progress_bar(150, 10),
            ("##########".to_owned(), "".to_owned())
        );
    }

    #[test]
    fn level_column_has_fixed_width() {
        let single_digit = skill_line("Walka wrecz", 4, 60, 5);
        let double_digit = skill_line("Walka wrecz", 10, 60, 5);

        assert_eq!(single_digit.width(), double_digit.width());

        let prefix_width = |line: &Line<'_>| -> usize {
            line.spans
                .iter()
                .take(2)
                .map(|span| span.content.chars().count())
                .sum()
        };

        assert_eq!(prefix_width(&single_digit), NAME_WIDTH + LEVEL_WIDTH);
        assert_eq!(prefix_width(&double_digit), NAME_WIDTH + LEVEL_WIDTH);
    }
}
