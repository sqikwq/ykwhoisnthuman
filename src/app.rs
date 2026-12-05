//! Application state and the main event loop.
//!
//! The loop blocks on terminal events (`crossterm::event::read`), so it does
//! not busy-wait. The UI is redrawn only after an event has been handled.

use std::io;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

use crate::ui;

/// Rolling window used to estimate the redraw rate.
const FPS_WINDOW: Duration = Duration::from_secs(1);

/// Tabs available in the left sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarTab {
    /// Skills with levels and progress.
    #[default]
    Skills,
    /// Deltas since the previous run.
    Progress,
    /// Active status effects.
    Statuses,
}

impl SidebarTab {
    /// Returns the next tab, cycling back to the first after the last one.
    pub const fn next(self) -> Self {
        match self {
            Self::Skills => Self::Progress,
            Self::Progress => Self::Statuses,
            Self::Statuses => Self::Skills,
        }
    }

    /// Returns the zero-based index used by the `Tabs` widget.
    pub const fn index(self) -> usize {
        match self {
            Self::Skills => 0,
            Self::Progress => 1,
            Self::Statuses => 2,
        }
    }
}

/// Top-level application state.
pub struct App {
    /// Seed for deterministic generation.
    pub seed: u64,
    /// Whether the debug overlay is currently visible.
    pub show_debug: bool,
    /// Current turn counter.
    pub turn: u64,
    /// Whether the event loop should keep running.
    pub running: bool,
    /// Currently selected sidebar tab.
    pub tab: SidebarTab,
    /// Hero health as `(current, maximum)`.
    pub hp: (u32, u32),
    /// Hero mana as `(current, maximum)`.
    pub mp: (u32, u32),
    /// Hero experience as `(current, maximum)`.
    pub xp: (u32, u32),
    /// Recent log entries, oldest first.
    pub log: Vec<String>,
    /// Total number of frames drawn so far.
    pub frames: u64,
    /// Timestamps of recent draws, used to estimate the redraw rate.
    frame_times: Vec<Instant>,
}

impl App {
    /// Creates a new application with the given seed and debug flag.
    pub fn new(seed: u64, debug: bool) -> Self {
        Self {
            seed,
            show_debug: debug,
            turn: 0,
            running: true,
            tab: SidebarTab::default(),
            hp: (42, 50),
            mp: (18, 30),
            xp: (120, 200),
            log: vec![
                "Budzisz się w krypcie.".to_owned(),
                "Światło drży na ścianach.".to_owned(),
                "Szczur przemyka w mroku.".to_owned(),
                "Północ: drzwi zamknięte.".to_owned(),
            ],
            frames: 0,
            frame_times: Vec::new(),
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
            KeyCode::Tab => self.tab = self.tab.next(),
            KeyCode::Char('1') => self.tab = SidebarTab::Skills,
            KeyCode::Char('2') => self.tab = SidebarTab::Progress,
            KeyCode::Char('3') => self.tab = SidebarTab::Statuses,
            KeyCode::F(1) => self.show_debug = !self.show_debug,
            _ => {}
        }
    }

    /// Records that a frame was drawn.
    ///
    /// Draw timestamps older than [`FPS_WINDOW`] are dropped so the vector does
    /// not grow without bound.
    pub fn record_frame(&mut self) {
        self.frames = self.frames.saturating_add(1);

        let now = Instant::now();
        self.frame_times.push(now);

        if let Some(cutoff) = now.checked_sub(FPS_WINDOW) {
            self.frame_times.retain(|timestamp| *timestamp >= cutoff);
        }
    }

    /// Number of frames drawn within the last [`FPS_WINDOW`].
    ///
    /// This is a redraw rate, not an animation frame rate: the loop only draws
    /// after an input event, so an idle application reports 0 FPS.
    pub fn fps(&self) -> usize {
        let Some(cutoff) = Instant::now().checked_sub(FPS_WINDOW) else {
            return self.frame_times.len();
        };

        self.frame_times
            .iter()
            .filter(|timestamp| **timestamp >= cutoff)
            .count()
    }

    /// Runs the application until the user quits.
    pub fn run(mut self, mut terminal: DefaultTerminal) -> io::Result<()> {
        self.draw(&mut terminal)?;

        while self.running {
            let event = event::read()?;
            self.handle_event(event);

            if !self.running {
                break;
            }

            self.draw(&mut terminal)?;
        }

        Ok(())
    }

    fn draw(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        terminal.draw(|frame| ui::render(frame, self))?;
        self.record_frame();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    fn press(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn new_preserves_seed_and_debug() {
        let app = App::new(1234, true);

        assert_eq!(app.seed, 1234);
        assert!(app.show_debug);
        assert_eq!(app.turn, 0);
        assert!(app.running);
        assert_eq!(app.tab, SidebarTab::Skills);
        assert_eq!(app.hp, (42, 50));
        assert_eq!(app.mp, (18, 30));
        assert_eq!(app.xp, (120, 200));
    }

    #[test]
    fn quit_key_stops_the_app() {
        let mut app = App::new(0, false);
        app.handle_event(press(KeyCode::Char('q')));

        assert!(!app.running);
    }

    #[test]
    fn escape_key_stops_the_app() {
        let mut app = App::new(0, false);
        app.handle_event(press(KeyCode::Esc));

        assert!(!app.running);
    }

    #[test]
    fn tab_cycles_through_sidebar_tabs() {
        let mut app = App::new(0, false);

        assert_eq!(app.tab, SidebarTab::Skills);
        app.handle_event(press(KeyCode::Tab));
        assert_eq!(app.tab, SidebarTab::Progress);
        app.handle_event(press(KeyCode::Tab));
        assert_eq!(app.tab, SidebarTab::Statuses);
        app.handle_event(press(KeyCode::Tab));
        assert_eq!(app.tab, SidebarTab::Skills);
    }

    #[test]
    fn number_keys_select_tabs_directly() {
        let mut app = App::new(0, false);

        app.handle_event(press(KeyCode::Char('2')));
        assert_eq!(app.tab, SidebarTab::Progress);

        app.handle_event(press(KeyCode::Char('3')));
        assert_eq!(app.tab, SidebarTab::Statuses);

        app.handle_event(press(KeyCode::Char('1')));
        assert_eq!(app.tab, SidebarTab::Skills);
    }

    #[test]
    fn f1_toggles_the_debug_overlay() {
        let mut app = App::new(0, false);

        assert!(!app.show_debug);
        app.handle_event(press(KeyCode::F(1)));
        assert!(app.show_debug);
        app.handle_event(press(KeyCode::F(1)));
        assert!(!app.show_debug);
    }

    #[test]
    fn record_frame_counts_frames_and_tracks_fps() {
        let mut app = App::new(0, false);

        assert_eq!(app.frames, 0);
        assert_eq!(app.fps(), 0);

        app.record_frame();
        app.record_frame();

        assert_eq!(app.frames, 2);
        assert_eq!(app.fps(), 2);
    }
}
