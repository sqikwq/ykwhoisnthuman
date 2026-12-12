//! Inventory overlay: the carried items, their stats, and the key hints.
//!
//! The overlay is a centered popup rendered above the normal layout. It never
//! touches simulation state directly; [`App`](crate::app::App) translates the
//! keys into use, equip, and drop actions.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};

use crate::app::App;
use crate::content::{ItemKind, ItemTemplate};
use crate::sim::world::INVENTORY_MAX;
use crate::ui::{fit_text, theme};

/// Preferred popup width in columns.
const WIDTH: u16 = 80;
/// Preferred popup height in rows: equipped line, 20 slots, footer, and border.
const HEIGHT: u16 = 24;

/// Renders the inventory popup over `area`.
pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let popup = area.centered(
        Constraint::Length(WIDTH.min(area.width)),
        Constraint::Length(HEIGHT.min(area.height)),
    );
    frame.render_widget(Clear, popup);

    let title = format!(
        "Ekwipunek {}/{INVENTORY_MAX}",
        app.world.player.inventory.len()
    );
    let block = crate::ui::panel(&title);
    let inner = block.inner(popup);

    frame.render_widget(block, popup);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    // Worn gear is no longer in the inventory, so it gets its own header line.
    let equipped_area = Rect::new(inner.x, inner.y, inner.width, 1);
    let equipped = Line::styled(
        equipped_line(app, usize::from(inner.width)),
        theme::accent(),
    );
    frame.render_widget(Paragraph::new(equipped), equipped_area);

    if inner.height < 2 {
        return;
    }

    let list_height = inner.height - 2;
    let visible_rows = usize::from(list_height);
    let offset = if visible_rows == 0 || app.inventory_selected < visible_rows {
        0
    } else {
        app.inventory_selected + 1 - visible_rows
    };

    let mut lines = Vec::new();

    for row in 0..visible_rows {
        lines.push(item_line(app, offset + row));
    }

    let list_area = Rect::new(inner.x, inner.y.saturating_add(1), inner.width, list_height);
    frame.render_widget(Paragraph::new(lines).style(theme::text()), list_area);

    let footer = Line::styled(
        "j/k wybór  e użyj/założ  d upuść  b/p/a/r zdejmij  Esc zamknij",
        theme::muted(),
    );
    let footer_area = Rect::new(
        inner.x,
        inner.y.saturating_add(1).saturating_add(list_height),
        inner.width,
        1,
    );
    frame.render_widget(Paragraph::new(footer), footer_area);
}

/// Builds the `Założone: B:… P:… A:… R:…` header, truncated to `width`.
fn equipped_line(app: &App, width: usize) -> String {
    let equipment = &app.world.player.equipment;
    let name = |id: Option<&'static str>| match id {
        Some(id) => crate::ui::item_label(&app.world, id),
        None => "-".to_owned(),
    };

    fit_text(
        &format!(
            "Założone: B:{} P:{} A:{} R:{}",
            name(equipment.weapon),
            name(equipment.armor),
            name(equipment.accessory),
            name(equipment.ring)
        ),
        width,
    )
}

/// Builds one slot row.
fn item_line(app: &App, index: usize) -> Line<'static> {
    let letter = char::from(b'a' + u8::try_from(index).unwrap_or(0));

    let Some(item) = app.world.player.inventory.get(index) else {
        let text = format!("{letter}) -");
        let style = if index == app.inventory_selected && app.world.player.inventory.is_empty() {
            selected_style()
        } else {
            theme::muted()
        };
        return Line::styled(text, style);
    };

    let name = crate::ui::item_label(&app.world, item.template_id);
    let stats = content_stats(item.template_id);
    let text = if stats.is_empty() {
        format!("{letter}) {name}")
    } else {
        format!("{letter}) {name}  {stats}")
    };

    let style = if index == app.inventory_selected {
        selected_style()
    } else {
        theme::text()
    };

    Line::styled(text, style)
}

fn selected_style() -> Style {
    Style::new().fg(theme::BG).bg(theme::ACCENT)
}

/// Formats the numbers a template grants or its consumable effect.
fn content_stats(template_id: &str) -> String {
    let Some(template) = crate::content::item(template_id) else {
        return String::new();
    };

    stats_text(template)
}

fn stats_text(template: &ItemTemplate) -> String {
    let mut parts = Vec::new();

    // Signed values keep cursed trade-offs visible next to their bonus.
    if template.attack != 0 {
        parts.push(format!("{:+} atk", template.attack));
    }
    if template.defense != 0 {
        parts.push(format!("{:+} obr", template.defense));
    }
    if template.max_hp != 0 {
        parts.push(format!("{:+} HP", template.max_hp));
    }

    if let Some(effect) = template.effect {
        let text = match effect {
            crate::content::Effect::Heal(amount) => format!("leczy {amount}"),
            crate::content::Effect::MagicMapping => "mapa".to_owned(),
            crate::content::Effect::Blink => "migotanie".to_owned(),
            crate::content::Effect::Strength(turns) => format!("siła {turns} tur"),
        };
        parts.push(text);
    }

    // Keep potions/scrolls distinguishable even without numeric bonuses.
    if parts.is_empty() {
        match template.kind {
            ItemKind::Potion => parts.push("mikstura".to_owned()),
            ItemKind::Scroll => parts.push("zwój".to_owned()),
            _ => {}
        }
    }

    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::app::App;
    use crate::sim::item::{Equipment, InvItem};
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

    fn inventory_app() -> App {
        let mut app = App::new(42, false);
        app.inventory_open = true;
        app.world.player.inventory = vec![
            InvItem {
                template_id: "war_axe",
            },
            InvItem {
                template_id: "potion_healing",
            },
        ];
        app.world.player.equipment = Equipment {
            weapon: Some("war_axe"),
            armor: Some("chain_mail"),
            accessory: Some("amulet_health"),
            ring: Some("ring_protection"),
        };
        app
    }

    #[test]
    fn stats_include_equipment_bonuses() {
        assert_eq!(content_stats("war_axe"), "+3 atk");
        assert_eq!(content_stats("chain_mail"), "+3 obr");
        assert_eq!(content_stats("amulet_health"), "+10 HP");
        assert_eq!(content_stats("potion_healing"), "leczy 15");
        assert_eq!(content_stats("potion_strength"), "siła 10 tur");
        assert_eq!(content_stats("cursed_blade"), "+3 atk -2 obr");
        assert_eq!(content_stats("ash_armor"), "+2 obr -5 HP");
        assert_eq!(content_stats("greed_ring"), "+2 atk -1 obr");
    }

    #[test]
    fn cursed_items_are_marked_in_the_overlay() {
        let mut app = App::new(42, false);
        app.inventory_open = true;
        app.world.player.inventory = vec![InvItem {
            template_id: "cursed_blade",
        }];
        app.world.player.equipment.ring = Some("greed_ring");

        let text = draw(120, 40, &app);

        assert!(
            text.contains("a) Ostrze zgorzkniałego (przeklęty)"),
            "buffer was: {text:?}"
        );
        assert!(
            text.contains("R:Pierścień chciwości (przeklęty)"),
            "buffer was: {text:?}"
        );
    }

    #[test]
    fn overlay_shows_equipped_items_items_and_footer() {
        let app = inventory_app();

        for (width, height) in [(120, 40), (100, 30)] {
            let text = draw(width, height, &app);

            assert!(
                text.contains("Ekwipunek 2/20"),
                "{width}x{height} buffer was: {text:?}"
            );
            assert!(
                text.contains(
                    "Założone: B:Topór wojenny P:Kolczuga A:Amulet zdrowia R:Pierścień ochrony"
                ),
                "{width}x{height} buffer was: {text:?}"
            );
            assert!(text.contains("a) Topór wojenny"), "buffer was: {text:?}");
            assert!(text.contains("b) "), "buffer was: {text:?}");
            assert!(text.contains("+3 atk"), "buffer was: {text:?}");
            assert!(
                text.contains("j/k wybór  e użyj/założ  d upuść  b/p/a/r zdejmij  Esc zamknij"),
                "buffer was: {text:?}"
            );
            assert!(!text.contains('*'), "worn marker must be gone: {text:?}");
        }
    }

    #[test]
    fn equipped_header_is_truncated_to_the_available_width() {
        let app = inventory_app();

        for width in 0..=90 {
            let line = equipped_line(&app, width);

            assert!(
                line.chars().count() <= width,
                "width {width} produced {line:?}"
            );
        }
    }

    #[test]
    fn empty_inventory_renders_dashes() {
        let mut app = App::new(1, false);
        app.inventory_open = true;

        let text = draw(120, 40, &app);

        assert!(text.contains("Ekwipunek 0/20"), "buffer was: {text:?}");
        assert!(text.contains("a) -"), "buffer was: {text:?}");
    }
}
