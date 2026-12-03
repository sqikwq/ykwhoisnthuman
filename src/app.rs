//! Application state and the main event loop.
//!
//! The loop blocks on terminal events (`crossterm::event::read`), so it does
//! not busy-wait. The UI is redrawn only after an event has been handled.

use std::io;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

use crate::ui;

/// Top-level application state.
pub struct App {
    /// Seed for deterministic generation.
    pub seed: u64,
    /// Whether the debug overlay is enabled.
    pub debug: bool,
    /// Current turn counter.
    // TODO(M2): read once turns are actually simulated.
    #[allow(dead_code)]
    pub turn: u64,
    /// Whether the event loop should keep running.
    pub running: bool,
}

impl App {
    /// Creates a new application with the given seed and debug flag.
    pub const fn new(seed: u64, debug: bool) -> Self {
        Self {
            seed,
            debug,
            turn: 0,
            running: true,
        }
    }

    /// Handles a single terminal event.
    pub fn handle_event(&mut self, event: Event) {
        let Event::Key(key) = event else {
            // Resize needs no handling: the loop redraws after every event.
            return;
        };

        // Ignore key release/repeat events on platforms that emit them.
        if key.kind != KeyEventKind::Press {
            return;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.running = false,
            _ => {}
        }
    }

    /// Runs the application until the user quits.
    pub fn run(mut self, mut terminal: DefaultTerminal) -> io::Result<()> {
        terminal.draw(|frame| ui::render(frame, &self))?;

        while self.running {
            let event = event::read()?;
            self.handle_event(event);

            if !self.running {
                break;
            }

            terminal.draw(|frame| ui::render(frame, &self))?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_preserves_seed_and_debug() {
        let app = App::new(1234, true);

        assert_eq!(app.seed, 1234);
        assert!(app.debug);
        assert_eq!(app.turn, 0);
        assert!(app.running);
    }

    #[test]
    fn quit_key_stops_the_app() {
        use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

        let mut app = App::new(0, false);
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE,
        )));

        assert!(!app.running);
    }
}
