//! Left sidebar with tabs: skills, run progress, and active statuses.
//!
//! The skills and statuses tabs read live simulation state. The progress tab
//! compares the current run against the profile's previous run.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Tabs};

use crate::app::{App, SidebarTab};
use crate::content;
use crate::meta::insights_earned;
use crate::sim::skills::SkillId;
use crate::sim::status::StatusKind;
use crate::ui::{fit_text, panel, status_name, theme, turns_label};

/// Width reserved for the skill name column.
const NAME_WIDTH: usize = 11;
/// Fixed width of the level segment, e.g. `" Lv 4 "` or `" Lv10 "`.
const LEVEL_WIDTH: usize = 6;

/// Renders the sidebar in `area`.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let [tabs_area, body_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);

    render_tabs(frame, tabs_area, app.tab);
    render_body(frame, body_area, app);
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

fn render_body(frame: &mut Frame, area: Rect, app: &App) {
    let block = panel(match app.tab {
        SidebarTab::Skills => "Umiejętności",
        SidebarTab::Progress => "Od ostatniej próby",
        SidebarTab::Statuses => "Statusy",
    });
    let inner = block.inner(area);

    let lines = match app.tab {
        SidebarTab::Skills => skill_lines(app, inner.width),
        SidebarTab::Progress => progress_lines(app, inner.width),
        SidebarTab::Statuses => status_lines(app, inner.width),
    };

    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(lines).style(theme::text()), inner);
}

/// Builds the live skill rows plus any unlocked perks.
fn skill_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    // Derive the bar width from the available space so lines never overflow
    // the narrowest supported sidebar.
    let bar_width = usize::from(width)
        .saturating_sub(NAME_WIDTH + LEVEL_WIDTH + 2)
        .max(1);
    let mut lines = Vec::new();

    for skill in SkillId::ALL {
        let template = content::skill(skill);
        let name = fit_text(&template.name, NAME_WIDTH);
        let level = app.world.skills.level(skill);
        let percent = app.world.skills.progress_percent(skill);

        lines.push(skill_line(&name, level, percent, bar_width));

        for perk in &template.perk {
            if app.world.skills.has_perk(skill, perk.level) {
                let text = fit_text(&format!("  + {}", perk.name), usize::from(width));
                lines.push(Line::styled(text, theme::accent()));

                let description =
                    fit_text(&format!("    {}", perk.description), usize::from(width));
                lines.push(Line::styled(description, theme::muted()));
            }
        }
    }

    lines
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

fn progress_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let width = usize::from(width);
    let depth = app.world.floor;
    let kills = app.world.kills;
    let turns = app.world.turn;

    let Some(previous) = app.profile.last_run.as_ref() else {
        return vec![
            Line::styled(fit_text("Pierwsza próba", width), theme::muted()),
            Line::styled(fit_text(&format!("Piętro: {depth}"), width), theme::text()),
            Line::styled(
                fit_text(&format!("Zabójstwa: {kills}"), width),
                theme::text(),
            ),
            Line::styled(fit_text(&format!("Tury: {turns}"), width), theme::text()),
            Line::styled(
                fit_text(
                    &format!("Insighty: +{}", insights_earned(depth, kills)),
                    width,
                ),
                theme::accent(),
            ),
            Line::styled(
                fit_text(&format!("Rekord piętra: {}", app.profile.best_depth), width),
                theme::muted(),
            ),
        ];
    };

    vec![
        delta_line("Piętro", u64::from(depth), u64::from(previous.depth), width),
        delta_line(
            "Zabójstwa",
            u64::from(kills),
            u64::from(previous.kills),
            width,
        ),
        delta_line("Tury", turns, previous.turns, width),
        Line::styled(
            fit_text(
                &format!("Insighty: +{}", insights_earned(depth, kills)),
                width,
            ),
            theme::accent(),
        ),
        Line::styled(
            fit_text(&format!("Rekord piętra: {}", app.profile.best_depth), width),
            theme::muted(),
        ),
    ]
}

/// Builds a labelled counter with an up/down delta against the previous run.
fn delta_line(label: &str, current: u64, previous: u64, width: usize) -> Line<'static> {
    if current == previous {
        return Line::styled(
            fit_text(&format!("{label}: {current}"), width),
            theme::text(),
        );
    }

    let (arrow, delta, positive) = if current > previous {
        ("▲", format!("+{}", current - previous), true)
    } else {
        ("▼", format!("-{}", previous - current), false)
    };

    Line::styled(
        fit_text(&format!("{label}: {current} {arrow} ({delta})"), width),
        theme::delta(positive),
    )
}

/// Builds the doom clock row plus the active status rows from live state.
///
/// The doom clock always leads the tab, so the pressure is visible even when
/// the player has no active statuses.
fn status_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let width = usize::from(width);
    let doom = if app.world.doom_turns > 0 {
        let text = format!(
            "Zagłada: {} {}",
            app.world.doom_turns,
            turns_label(app.world.doom_turns)
        );
        Line::styled(fit_text(&text, width), theme::muted())
    } else {
        Line::styled(fit_text("Zagłada nadeszła", width), theme::delta(false))
    };
    let statuses = &app.world.player.statuses;

    if statuses.is_empty() {
        return vec![
            doom,
            Line::styled(fit_text("(brak)", width), theme::muted()),
        ];
    }

    let mut lines = vec![doom];

    lines.extend(statuses.iter().map(|status| {
        let text = format!(
            "{} ({} {})",
            status_name(status.kind),
            status.remaining,
            turns_label(status.remaining)
        );
        let style = if status.kind == StatusKind::Strength {
            theme::delta(true)
        } else {
            theme::delta(false)
        };

        Line::styled(fit_text(&text, width), style)
    }));

    lines
}

/// Splits `percent` of `width` cells into filled and empty runs.
fn progress_bar(percent: u32, width: usize) -> (String, String) {
    let filled = ((percent as usize * width) / 100).min(width);

    ("#".repeat(filled), ".".repeat(width - filled))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sim::status::Status;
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

    #[test]
    fn skills_tab_shows_real_names_and_levels() {
        let mut app = App::new(42, false);
        app.world.skills.xp[SkillId::Combat.index()] = 80; // level 3

        let text = draw(120, 40, &app);

        assert!(text.contains("Walka wręcz"), "buffer was: {text:?}");
        assert!(text.contains("Broń biała"), "buffer was: {text:?}");
        assert!(text.contains("Lv 3"), "buffer was: {text:?}");
    }

    #[test]
    fn unlocked_perks_appear_under_their_skill() {
        let mut app = App::new(42, false);
        let perk_name = content::skill(SkillId::Combat).perk[0].name.clone();

        // Just below the perk threshold: hidden.
        app.world.skills.xp[SkillId::Combat.index()] = 40; // level 2
        let hidden = draw(120, 40, &app);
        assert!(!hidden.contains(&perk_name), "buffer was: {hidden:?}");

        // At the threshold: shown.
        app.world.skills.xp[SkillId::Combat.index()] = 80; // level 3
        let shown = draw(120, 40, &app);
        assert!(shown.contains(&perk_name), "buffer was: {shown:?}");
    }

    #[test]
    fn statuses_tab_shows_active_statuses() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Statuses;
        app.world.player.statuses = vec![
            Status::new(StatusKind::Poison, 2),
            Status::new(StatusKind::Strength, 1),
        ];

        let text = draw(120, 40, &app);

        assert!(text.contains("Otrucie (2 tury)"), "buffer was: {text:?}");
        assert!(text.contains("Siła (1 tura)"), "buffer was: {text:?}");
    }

    #[test]
    fn empty_statuses_tab_says_none() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Statuses;

        let text = draw(120, 40, &app);

        assert!(text.contains("(brak)"), "buffer was: {text:?}");
    }

    #[test]
    fn statuses_tab_leads_with_the_doom_clock() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Statuses;

        let text = draw(120, 40, &app);

        assert!(text.contains("Zagłada: 280 tur"), "buffer was: {text:?}");
        assert!(text.contains("(brak)"), "buffer was: {text:?}");

        app.world.doom_turns = 1;
        let text = draw(120, 40, &app);
        assert!(text.contains("Zagłada: 1 tura"), "buffer was: {text:?}");

        app.world.doom_turns = 0;
        let text = draw(120, 40, &app);
        assert!(text.contains("Zagłada nadeszła"), "buffer was: {text:?}");
    }

    #[test]
    fn progress_tab_says_first_attempt_without_history() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Progress;

        let text = draw(120, 40, &app);

        assert!(text.contains("Pierwsza próba"), "buffer was: {text:?}");
        assert!(text.contains("Piętro: 1"), "buffer was: {text:?}");
        assert!(text.contains("Zabójstwa: 0"), "buffer was: {text:?}");
        assert!(text.contains("Tury: 0"), "buffer was: {text:?}");
        assert!(text.contains("Insighty: +1"), "buffer was: {text:?}");
        assert!(text.contains("Rekord piętra: 0"), "buffer was: {text:?}");
    }

    #[test]
    fn progress_tab_shows_deltas_against_the_last_run() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Progress;
        app.world.floor = 3;
        app.world.kills = 4;
        app.world.turn = 120;
        app.profile.best_depth = 5;
        app.profile.last_run = Some(crate::meta::RunRecord {
            depth: 2,
            kills: 6,
            turns: 90,
            insights_earned: 4,
            seed: 1,
            cause: "monster".to_owned(),
        });

        let text = draw(120, 40, &app);

        assert!(text.contains("Piętro: 3 ▲ (+1)"), "buffer was: {text:?}");
        assert!(text.contains("Zabójstwa: 4 ▼ (-2)"), "buffer was: {text:?}");
        assert!(text.contains("Tury: 120 ▲ (+30)"), "buffer was: {text:?}");
        assert!(text.contains("Insighty: +5"), "buffer was: {text:?}");
        assert!(text.contains("Rekord piętra: 5"), "buffer was: {text:?}");
    }

    #[test]
    fn progress_tab_with_deltas_fits_the_minimum_terminal() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Progress;
        app.world.floor = 12;
        app.world.kills = 34;
        app.world.turn = 1234;
        app.profile.best_depth = 15;
        app.profile.last_run = Some(crate::meta::RunRecord {
            depth: 9,
            kills: 40,
            turns: 1000,
            insights_earned: 20,
            seed: 1,
            cause: "monster".to_owned(),
        });

        let text = draw(100, 30, &app);

        assert!(text.contains("Piętro: 12 ▲ (+3)"), "buffer was: {text:?}");
        assert!(
            text.contains("Zabójstwa: 34 ▼ (-6)"),
            "buffer was: {text:?}"
        );
        assert!(text.contains("Tury: 1234 ▲ (+234)"), "buffer was: {text:?}");
        assert!(text.contains("Rekord piętra: 15"), "buffer was: {text:?}");
    }

    #[test]
    fn progress_tab_omits_the_arrow_when_unchanged() {
        let mut app = App::new(42, false);
        app.tab = SidebarTab::Progress;
        app.world.floor = 2;
        app.world.kills = 3;
        app.world.turn = 10;
        app.profile.last_run = Some(crate::meta::RunRecord {
            depth: 2,
            kills: 3,
            turns: 10,
            insights_earned: 1,
            seed: 1,
            cause: "monster".to_owned(),
        });

        let text = draw(120, 40, &app);

        let progress = text
            .lines()
            .find(|line| line.contains("Piętro: 2"))
            .expect("progress line");

        assert!(!progress.contains('▲'), "buffer was: {text:?}");
        assert!(!progress.contains('▼'), "buffer was: {text:?}");
    }
}
