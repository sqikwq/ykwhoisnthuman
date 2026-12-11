//! Meta-upgrade overlay.
//!
//! Lists the permanent upgrades bought with insights. Navigation and purchases
//! are handled by [`App`](crate::app::App); this module only renders the
//! catalogue and its current state. The overlay never touches the simulation.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};

use crate::app::App;
use crate::content::{self, UpgradeTemplate};
use crate::meta::BuyError;
use crate::ui::{fit_text, panel, theme};

/// Preferred popup width in columns.
const WIDTH: u16 = 62;

/// Preferred height: border, header, blank spacer, two rows per upgrade, footer.
fn popup_height() -> u16 {
    let upgrades = u16::try_from(content::upgrades().upgrade.len()).unwrap_or(u16::MAX);

    // 2 border + 1 header + 1 spacer + 2 per upgrade + 1 footer.
    5u16.saturating_add(upgrades.saturating_mul(2))
}

/// Renders the upgrade popup over `area`.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let popup = area.centered(
        Constraint::Length(WIDTH.min(area.width)),
        Constraint::Length(popup_height().min(area.height)),
    );
    frame.render_widget(Clear, popup);

    let block = panel("Ulepszenia");
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let width = usize::from(inner.width);
    let mut lines = vec![
        Line::styled(
            fit_text(
                &format!(
                    "Insighty: {}  (działają od następnej próby)",
                    app.profile.insights
                ),
                width,
            ),
            theme::accent(),
        ),
        Line::styled("", theme::text()),
    ];

    for (index, template) in content::upgrades().upgrade.iter().enumerate() {
        let selected = index == app.upgrade_selected;

        lines.push(upgrade_line(app, template, selected, width));
        lines.push(Line::styled(
            fit_text(&format!("  {}", template.description), width),
            theme::muted(),
        ));
    }

    lines.push(Line::styled(
        fit_text("j/k wybór  e kup  Esc/m zamknij", width),
        theme::muted(),
    ));

    frame.render_widget(Paragraph::new(lines).style(theme::text()), inner);
}

/// Builds one upgrade header row: name, level, and the purchase state.
fn upgrade_line(
    app: &App,
    template: &UpgradeTemplate,
    selected: bool,
    width: usize,
) -> Line<'static> {
    let level = app.profile.upgrade_level(&template.id);
    let status = match app.profile.can_buy(&template.id) {
        Ok(()) => match app.profile.next_cost(&template.id) {
            Some(cost) => format!("koszt: {cost}"),
            None => "max".to_owned(),
        },
        Err(BuyError::MaxLevel) => "max".to_owned(),
        Err(BuyError::Locked) => match &template.requires {
            Some(requirement) => format!(
                "zablokowane: wymaga {} Lv{}",
                requirement_name(&requirement.id),
                requirement.level
            ),
            None => "zablokowane".to_owned(),
        },
        Err(BuyError::NotEnoughInsights) => match app.profile.next_cost(&template.id) {
            Some(cost) => format!("za mało insightów (koszt: {cost})"),
            None => "za mało insightów".to_owned(),
        },
        Err(BuyError::Unknown) => "?".to_owned(),
    };

    let text = fit_text(
        &format!(
            "{:<12} Lv{}/{}  {}",
            template.name, level, template.max_level, status
        ),
        width,
    );

    if selected {
        Line::styled(
            text,
            Style::new()
                .fg(theme::BG)
                .bg(theme::ACCENT)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Line::styled(text, theme::text())
    }
}

/// Resolves the display name of a prerequisite, falling back to its id.
fn requirement_name(id: &str) -> String {
    content::upgrade(id)
        .map(|template| template.name.clone())
        .unwrap_or_else(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::sim::world::{Cause, GameState};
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

    fn overlay_app(insights: u32) -> App {
        let mut app = App::new(7, false);
        app.upgrades_open = true;
        app.profile.insights = insights;
        app
    }

    #[test]
    fn overlay_lists_every_upgrade_on_supported_sizes() {
        let app = overlay_app(10);

        for (width, height) in [(100, 30), (120, 40)] {
            let text = draw(width, height, &app);

            assert!(text.contains("Ulepszenia"), "{width}x{height}: {text:?}");
            assert!(text.contains("Witalność"), "{width}x{height}: {text:?}");
            assert!(text.contains("Potęga"), "{width}x{height}: {text:?}");
            assert!(text.contains("Ochrona"), "{width}x{height}: {text:?}");
            assert!(text.contains("Insighty: 10"), "{width}x{height}: {text:?}");
            assert!(
                text.contains("działają od następnej próby"),
                "{width}x{height}: {text:?}"
            );
        }
    }

    #[test]
    fn overlay_shows_lock_poverty_and_cost_states() {
        let app = overlay_app(0);
        let text = draw(120, 40, &app);

        assert!(
            text.contains("za mało insightów (koszt: 2)"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("zablokowane: wymaga Witalność Lv1"),
            "buffer was: {text:?}"
        );
    }

    #[test]
    fn overlay_shows_max_level_and_affordable_costs() {
        let mut app = overlay_app(20);
        app.profile.upgrades.insert("vitality".to_owned(), 3);

        let text = draw(120, 40, &app);

        assert!(text.contains("Lv3/3  max"), "buffer was: {text:?}");
        assert!(text.contains("Lv0/3  koszt: 2"), "buffer was: {text:?}");
    }

    #[test]
    fn overlay_renders_above_the_death_screen() {
        let mut app = overlay_app(0);
        app.world.player.hp = 0;
        app.world.state = GameState::Dead {
            cause: Cause::Monster("Ghul"),
        };

        let text = draw(120, 40, &app);

        assert!(text.contains("ZGINĄŁEŚ"), "buffer was: {text:?}");
        assert!(text.contains("Ulepszenia"), "buffer was: {text:?}");
    }
}
