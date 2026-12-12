//! Styled event log.
//!
//! The simulation emits data-only [`Event`]s; this module is the single place
//! that turns them into Polish text and colors. The log keeps a bounded
//! history, and the HUD renders only the newest few lines.

use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

use crate::content::{self, Effect};
use crate::sim::event::Event;
use crate::sim::status::StatusKind;
use crate::ui::{status_name, theme, turns_label};

/// Maximum number of retained log lines.
pub const MAX_LOG_LINES: usize = 50;

/// One styled log entry.
#[derive(Debug, Clone)]
pub struct LogLine {
    /// Rendered text, already in Polish.
    pub text: String,
    /// Foreground style for the whole line.
    pub style: Style,
}

/// Bounded, oldest-first log.
#[derive(Debug, Default)]
pub struct Log {
    lines: Vec<LogLine>,
}

impl Log {
    /// Creates an empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends one line, dropping the oldest entry past [`MAX_LOG_LINES`].
    pub fn push(&mut self, text: impl Into<String>, style: Style) {
        self.lines.push(LogLine {
            text: text.into(),
            style,
        });

        if self.lines.len() > MAX_LOG_LINES {
            self.lines.remove(0);
        }
    }

    /// Appends the Polish rendering of `event`.
    pub fn push_event(&mut self, event: &Event) {
        let (text, style) = describe(event);
        self.push(text, style);
    }

    /// Removes every entry.
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// Returns the retained entries, oldest first.
    #[cfg(test)]
    pub fn lines(&self) -> &[LogLine] {
        &self.lines
    }

    /// Returns the newest `count` entries, oldest first.
    pub fn tail(&self, count: usize) -> &[LogLine] {
        let start = self.lines.len().saturating_sub(count);
        &self.lines[start..]
    }

    /// Returns the newest `count` entries as renderable, styled lines.
    pub fn widget_lines(&self, count: usize) -> Vec<Line<'static>> {
        self.tail(count)
            .iter()
            .map(|entry| Line::styled(entry.text.clone(), entry.style))
            .collect()
    }
}

/// Maps an event to its Polish text and color.
fn describe(event: &Event) -> (String, Style) {
    match event {
        Event::PlayerHit {
            monster,
            damage,
            crit,
        } => {
            let suffix = if *crit { " (kryt!)" } else { "" };
            (
                format!("Uderzasz {monster} za {damage}{suffix}"),
                Style::new().fg(theme::DELTA_POS),
            )
        }
        Event::MonsterHit { monster, damage } => (
            format!("{monster} trafia cię za {damage}."),
            Style::new().fg(theme::DELTA_NEG),
        ),
        Event::MonsterKilled { monster, .. } => {
            (format!("Pokonujesz {monster}."), Style::new().fg(theme::XP))
        }
        Event::PlayerDied { killer } => (
            format!("Giniesz z rąk: {killer}."),
            Style::new()
                .fg(theme::DELTA_NEG)
                .add_modifier(Modifier::BOLD),
        ),
        Event::PlayerDiedByStatus { kind } => (
            format!("Giniesz od: {}.", status_name(*kind)),
            Style::new()
                .fg(theme::DELTA_NEG)
                .add_modifier(Modifier::BOLD),
        ),
        Event::Descended { floor } => (
            format!("Schodzisz na poziom {floor}."),
            Style::new().fg(theme::INFO),
        ),
        Event::Blocked => (
            "Ściana blokuje drogę.".to_owned(),
            Style::new().fg(theme::MUTED),
        ),
        Event::ItemPicked { display_name } => (
            format!("Podnosisz {display_name}."),
            Style::new().fg(theme::INFO),
        ),
        Event::ItemUsed {
            display_name,
            effect,
        } => match effect {
            Effect::MagicMapping => (
                "Mapa zostaje odkryta.".to_owned(),
                Style::new().fg(theme::INFO),
            ),
            Effect::Blink => (
                "Migotasz w inne miejsce.".to_owned(),
                Style::new().fg(theme::INFO),
            ),
            Effect::Heal(_) => (
                format!("Używasz {display_name}."),
                Style::new().fg(theme::INFO),
            ),
            Effect::Strength(_) => (
                "Czujesz przypływ siły.".to_owned(),
                Style::new().fg(theme::DELTA_POS),
            ),
        },
        Event::ItemEquipped {
            display_name,
            cursed,
            ..
        } => {
            let suffix = if *cursed { " (przeklęty)" } else { "" };
            (
                format!("Zakładasz {display_name}{suffix}."),
                Style::new().fg(theme::DELTA_POS),
            )
        }
        Event::ItemDropped { display_name } => (
            format!("Upuszczasz {display_name}."),
            Style::new().fg(theme::MUTED),
        ),
        Event::ItemUnequipped { display_name, .. } => (
            format!("Zdejmujesz {display_name}."),
            Style::new().fg(theme::INFO),
        ),
        Event::ItemIdentified { real_name, .. } => (
            format!("Rozpoznajesz: {real_name}."),
            Style::new().fg(theme::XP),
        ),
        Event::Healed { amount } => (
            format!("Leczysz {amount} HP."),
            Style::new().fg(theme::DELTA_POS),
        ),
        Event::InventoryFull => (
            "Ekwipunek pełny.".to_owned(),
            Style::new().fg(theme::DELTA_NEG),
        ),
        Event::NothingHere => ("Nic tu nie ma.".to_owned(), Style::new().fg(theme::MUTED)),
        Event::NoEffect => (
            "Nic się nie dzieje.".to_owned(),
            Style::new().fg(theme::MUTED),
        ),
        Event::SkillRaised { skill, level } => (
            format!(
                "Umiejętność {} osiąga poziom {level}.",
                content::skill(*skill).name
            ),
            Style::new().fg(theme::XP),
        ),
        Event::StatusApplied { kind, turns } => (
            format!(
                "Status: {} ({} {}).",
                status_name(*kind),
                turns,
                turns_label(*turns)
            ),
            Style::new().fg(if *kind == StatusKind::Strength {
                theme::DELTA_POS
            } else {
                theme::DELTA_NEG
            }),
        ),
        Event::StatusTicked { kind, damage } => (
            format!("{} zabiera ci {damage} HP.", status_name(*kind)),
            Style::new().fg(theme::DELTA_NEG),
        ),
        Event::StatusExpired { kind } => (
            format!("{} mija.", status_name(*kind)),
            Style::new().fg(theme::MUTED),
        ),
        Event::DoomStarted => (
            "Zagłada nadeszła! Loch wysyła kolejne bestie.".to_owned(),
            Style::new()
                .fg(theme::DELTA_NEG)
                .add_modifier(Modifier::BOLD),
        ),
        Event::DoomSpawn { monster } => (
            format!("Zagłada przyzywa: {monster}."),
            Style::new().fg(theme::DELTA_NEG),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_rendered_in_polish() {
        let mut log = Log::new();

        log.push_event(&Event::PlayerHit {
            monster: "Szczur",
            damage: 6,
            crit: false,
        });
        log.push_event(&Event::PlayerHit {
            monster: "Szczur",
            damage: 12,
            crit: true,
        });
        log.push_event(&Event::MonsterHit {
            monster: "Szkielet",
            damage: 4,
        });
        log.push_event(&Event::MonsterKilled {
            monster: "Szczur",
            id: "rat",
        });
        log.push_event(&Event::Descended { floor: 3 });
        log.push_event(&Event::PlayerDied { killer: "Ghul" });
        log.push_event(&Event::Blocked);

        let texts: Vec<&str> = log.lines().iter().map(|line| line.text.as_str()).collect();

        assert_eq!(
            texts,
            vec![
                "Uderzasz Szczur za 6",
                "Uderzasz Szczur za 12 (kryt!)",
                "Szkielet trafia cię za 4.",
                "Pokonujesz Szczur.",
                "Schodzisz na poziom 3.",
                "Giniesz z rąk: Ghul.",
                "Ściana blokuje drogę.",
            ]
        );
    }

    #[test]
    fn log_retains_only_the_newest_lines() {
        let mut log = Log::new();

        for index in 0..(MAX_LOG_LINES + 10) {
            log.push(format!("linia {index}"), theme::text());
        }

        assert_eq!(log.lines().len(), MAX_LOG_LINES);
        assert_eq!(
            log.lines().first().map(|line| line.text.as_str()),
            Some("linia 10")
        );

        let tail = log.widget_lines(3);

        assert_eq!(tail.len(), 3);
        assert_eq!(
            tail[2].spans[0].content,
            format!("linia {}", MAX_LOG_LINES + 9)
        );
    }

    #[test]
    fn tail_handles_short_logs() {
        let mut log = Log::new();
        log.push("jeden", theme::text());

        assert_eq!(log.tail(3).len(), 1);
        assert!(Log::new().tail(3).is_empty());
    }

    #[test]
    fn death_line_is_bold_and_red() {
        let mut log = Log::new();
        log.push_event(&Event::PlayerDied { killer: "Ghul" });

        let line = &log.lines()[0];

        assert_eq!(line.style.fg, Some(theme::DELTA_NEG));
        assert!(line.style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn new_events_are_rendered_in_polish() {
        use crate::sim::skills::SkillId;

        let mut log = Log::new();

        log.push_event(&Event::ItemUnequipped {
            display_name: "Topór wojenny".to_owned(),
            slot: crate::sim::item::Slot::Weapon,
        });
        log.push_event(&Event::SkillRaised {
            skill: SkillId::Combat,
            level: 3,
        });
        log.push_event(&Event::StatusApplied {
            kind: StatusKind::Poison,
            turns: 3,
        });
        log.push_event(&Event::StatusTicked {
            kind: StatusKind::Bleed,
            damage: 1,
        });
        log.push_event(&Event::StatusExpired {
            kind: StatusKind::Strength,
        });
        log.push_event(&Event::PlayerDiedByStatus {
            kind: StatusKind::Poison,
        });

        let texts: Vec<&str> = log.lines().iter().map(|line| line.text.as_str()).collect();

        assert_eq!(
            texts,
            vec![
                "Zdejmujesz Topór wojenny.",
                "Umiejętność Walka wręcz osiąga poziom 3.",
                "Status: Otrucie (3 tury).",
                "Krwawienie zabiera ci 1 HP.",
                "Siła mija.",
                "Giniesz od: Otrucie.",
            ]
        );
    }

    #[test]
    fn equipping_a_cursed_item_mentions_the_curse() {
        let mut log = Log::new();

        log.push_event(&Event::ItemEquipped {
            display_name: "Ostrze zgorzkniałego".to_owned(),
            slot: crate::sim::item::Slot::Weapon,
            cursed: true,
        });
        log.push_event(&Event::ItemEquipped {
            display_name: "Topór wojenny".to_owned(),
            slot: crate::sim::item::Slot::Weapon,
            cursed: false,
        });

        let texts: Vec<&str> = log.lines().iter().map(|line| line.text.as_str()).collect();

        assert_eq!(
            texts,
            vec![
                "Zakładasz Ostrze zgorzkniałego (przeklęty).",
                "Zakładasz Topór wojenny.",
            ]
        );
    }

    #[test]
    fn doom_events_are_rendered_as_warnings() {
        let mut log = Log::new();

        log.push_event(&Event::DoomStarted);
        log.push_event(&Event::DoomSpawn { monster: "Ghul" });

        let texts: Vec<&str> = log.lines().iter().map(|line| line.text.as_str()).collect();

        assert_eq!(
            texts,
            vec![
                "Zagłada nadeszła! Loch wysyła kolejne bestie.",
                "Zagłada przyzywa: Ghul.",
            ]
        );

        for line in log.lines() {
            assert_eq!(line.style.fg, Some(theme::DELTA_NEG));
        }
        assert!(log.lines()[0].style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn clear_empties_the_log() {
        let mut log = Log::new();
        log.push("wpis", theme::text());
        log.clear();

        assert!(log.lines().is_empty());
    }
}
