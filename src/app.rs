//! Application state and the main event loop.
//!
//! The loop blocks on terminal events (`crossterm::event::read`), so it does
//! not busy-wait. The UI is redrawn only after an event has been handled.

use std::io;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

use crate::sim::action::Action;
use crate::sim::world::World;
use crate::ui::log::Log;
use crate::ui::{self, theme};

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
    /// Mutable simulation state: map, player, monsters, floor, and turns.
    pub world: World,
    /// Whether the event loop should keep running.
    pub running: bool,
    /// Currently selected sidebar tab.
    pub tab: SidebarTab,
    /// Hero mana as `(current, maximum)`.
    pub mp: (u32, u32),
    /// Hero experience as `(current, maximum)`.
    pub xp: (u32, u32),
    /// Recent, already-translated log entries.
    pub log: Log,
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
            world: World::new(seed),
            running: true,
            tab: SidebarTab::default(),
            mp: (18, 30),
            xp: (120, 200),
            log: initial_log(),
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

        // After death only a new attempt or quitting is meaningful.
        if self.world.is_dead() {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => self.running = false,
                KeyCode::Char('r') => self.restart(),
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.running = false,
            KeyCode::Tab => self.tab = self.tab.next(),
            KeyCode::Char('1') => self.tab = SidebarTab::Skills,
            KeyCode::Char('2') => self.tab = SidebarTab::Progress,
            KeyCode::Char('3') => self.tab = SidebarTab::Statuses,
            KeyCode::F(1) => self.show_debug = !self.show_debug,
            KeyCode::Char('h') | KeyCode::Left => self.apply(Action::Move { dx: -1, dy: 0 }),
            KeyCode::Char('l') | KeyCode::Right => self.apply(Action::Move { dx: 1, dy: 0 }),
            KeyCode::Char('k') | KeyCode::Up => self.apply(Action::Move { dx: 0, dy: -1 }),
            KeyCode::Char('j') | KeyCode::Down => self.apply(Action::Move { dx: 0, dy: 1 }),
            KeyCode::Char('y') => self.apply(Action::Move { dx: -1, dy: -1 }),
            KeyCode::Char('u') => self.apply(Action::Move { dx: 1, dy: -1 }),
            KeyCode::Char('b') => self.apply(Action::Move { dx: -1, dy: 1 }),
            KeyCode::Char('n') => self.apply(Action::Move { dx: 1, dy: 1 }),
            KeyCode::Char('.') | KeyCode::Char('5') => self.apply(Action::Wait),
            KeyCode::Char('>') => self.apply(Action::Descend),
            _ => {}
        }
    }

    /// Runs one simulation action and appends its events to the log.
    fn apply(&mut self, action: Action) {
        let events = self.world.step(action);

        for event in &events {
            self.log.push_event(event);
        }
    }

    /// Starts a fresh run on the next seed, keeping UI preferences.
    fn restart(&mut self) {
        self.seed = self.seed.wrapping_add(1);
        self.world = World::new(self.seed);
        self.log = initial_log();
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

/// Builds the flavour lines shown at the start of every attempt.
fn initial_log() -> Log {
    let mut log = Log::new();

    log.push("Budzisz się w krypcie.", theme::text());
    log.push("Światło drży na ścianach.", theme::text());
    log.push("Szczur przemyka w mroku.", theme::text());
    log.push("Północ: drzwi zamknięte.", theme::text());

    log
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    fn press(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn log_texts(app: &App) -> Vec<&str> {
        app.log
            .lines()
            .iter()
            .map(|line| line.text.as_str())
            .collect()
    }

    #[test]
    fn new_preserves_seed_and_debug() {
        let app = App::new(1234, true);

        assert_eq!(app.seed, 1234);
        assert!(app.show_debug);
        assert_eq!(app.world.turn, 0);
        assert_eq!(app.world.player.hp, app.world.player.max_hp);
        assert!(app.running);
        assert_eq!(app.tab, SidebarTab::Skills);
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

    #[test]
    fn wait_keys_advance_the_turn() {
        let mut app = App::new(0, false);

        app.handle_event(press(KeyCode::Char('.')));
        assert_eq!(app.world.turn, 1);

        app.handle_event(press(KeyCode::Char('5')));
        assert_eq!(app.world.turn, 2);
    }

    #[test]
    fn movement_keys_attempt_a_step() {
        let mut app = App::new(0, false);
        let player = app.world.player.pos;

        // The player always starts connected to at least one other floor tile.
        let (key, dx, dy) = [
            (KeyCode::Char('h'), -1, 0),
            (KeyCode::Char('l'), 1, 0),
            (KeyCode::Char('k'), 0, -1),
            (KeyCode::Char('j'), 0, 1),
        ]
        .into_iter()
        .find(|&(_, dx, dy)| app.world.map.is_walkable(player.offset(dx, dy)))
        .expect("player must have a walkable neighbour");

        app.handle_event(press(key));

        assert_eq!(app.world.player.pos, player.offset(dx, dy));
        assert_eq!(app.world.turn, 1);
    }

    #[test]
    fn descend_key_moves_to_the_next_floor_and_logs_it() {
        use crate::sim::map::Tile;

        let mut app = App::new(7, false);
        let stairs = (0..i32::from(app.world.map.height()))
            .flat_map(|y| (0..i32::from(app.world.map.width())).map(move |x| (x, y)))
            .map(|(x, y)| crate::sim::point::Point::new(x, y))
            .find(|&point| app.world.map.get(point) == Some(Tile::StairsDown))
            .expect("generated floor always has stairs");

        app.world.player.pos = stairs;
        app.handle_event(press(KeyCode::Char('>')));

        assert_eq!(app.world.floor, 2);
        assert!(
            log_texts(&app).contains(&"Schodzisz na poziom 2."),
            "log was: {:?}",
            log_texts(&app)
        );
    }

    #[test]
    fn descend_key_off_stairs_does_nothing() {
        let mut app = App::new(7, false);
        let floor = app.world.floor;
        let turn = app.world.turn;

        // A fresh spawn is never on the stairs, so `>` must be a no-op.
        app.handle_event(press(KeyCode::Char('>')));

        assert_eq!(app.world.floor, floor);
        assert_eq!(app.world.turn, turn);
    }

    #[test]
    fn dying_disables_movement_and_restart_resets_the_run() {
        use crate::sim::world::GameState;

        let mut app = App::new(11, true);
        app.world.player.hp = 0;
        app.world.state = GameState::Dead { killer: "Kultysta" };
        app.log.push("Giniesz z rąk: Kultysta.", theme::text());

        let turn = app.world.turn;
        app.handle_event(press(KeyCode::Char('h')));
        assert_eq!(app.world.turn, turn);

        app.handle_event(press(KeyCode::Char('r')));

        assert_eq!(app.seed, 12);
        assert_eq!(app.world.seed, 12);
        assert_eq!(app.world.floor, 1);
        assert_eq!(app.world.turn, 0);
        assert_eq!(app.world.kills, 0);
        assert_eq!(app.world.player.hp, app.world.player.max_hp);
        assert!(!app.world.is_dead());
        assert!(app.show_debug, "the --debug flag must survive a restart");
        assert!(
            !log_texts(&app).contains(&"Giniesz z rąk: Kultysta."),
            "restart must clear the log"
        );
    }
}
