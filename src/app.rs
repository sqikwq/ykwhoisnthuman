//! Application state and the main event loop.
//!
//! The loop blocks on terminal events (`crossterm::event::read`), so it does
//! not busy-wait. The UI is redrawn only after an event has been handled.

use std::io;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

use crate::content::{self, ItemKind};
use crate::meta::{DeathReport, Profile, ProfileStore, RunRecord};
use crate::save::SaveManager;
use crate::sim::action::Action;
use crate::sim::event::Event as SimEvent;
use crate::sim::item::Slot;
use crate::sim::world::{Cause, GameState, World};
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
    ///
    /// Mana has no simulation backing yet, so this stays a `(0, 0)` placeholder
    /// until a magic-resource system arrives.
    pub mp: (u32, u32),
    /// Recent, already-translated log entries.
    pub log: Log,
    /// Whether the inventory overlay is open.
    pub inventory_open: bool,
    /// Selected inventory row while the overlay is open.
    pub inventory_selected: usize,
    /// Total number of frames drawn so far.
    pub frames: u64,
    /// Timestamps of recent draws, used to estimate the redraw rate.
    frame_times: Vec<Instant>,
    /// Run save manager; tests using [`App::new`] have no persistent store.
    save: Option<SaveManager>,
    /// Persistent profile store.
    profile_store: Option<ProfileStore>,
    /// Knowledge shared between runs.
    pub profile: Profile,
    /// Report from the most recent recorded run, shown on the death screen.
    pub death_report: Option<DeathReport>,
    /// Whether the current death was already recorded in the profile.
    pub run_recorded: bool,
    /// Whether the upgrade overlay is open.
    pub upgrades_open: bool,
    /// Selected upgrade row while the overlay is open.
    pub upgrade_selected: usize,
    /// Whether the bestiary overlay is open.
    pub bestiary_open: bool,
    /// Selected bestiary row while the overlay is open.
    pub bestiary_selected: usize,
    /// Whether an I/O failure was already reported in this session.
    save_error_logged: bool,
}

impl App {
    /// Creates a new in-memory application with the given seed and debug flag.
    ///
    /// This constructor performs no I/O and does not touch the save directory,
    /// which keeps unit tests isolated.
    #[cfg(test)]
    pub fn new(seed: u64, debug: bool) -> Self {
        Self {
            seed,
            show_debug: debug,
            world: World::new(seed),
            running: true,
            tab: SidebarTab::default(),
            mp: (0, 0),
            log: initial_log(),
            inventory_open: false,
            inventory_selected: 0,
            frames: 0,
            frame_times: Vec::new(),
            save: None,
            profile_store: None,
            profile: Profile::new(),
            death_report: None,
            run_recorded: false,
            upgrades_open: false,
            upgrade_selected: 0,
            bestiary_open: false,
            bestiary_selected: 0,
            save_error_logged: false,
        }
    }

    /// Opens the application with persistent saves and the shared profile.
    ///
    /// Unless `fresh` is set, an existing save is resumed. A failed load logs a
    /// warning and falls back to a new run instead of aborting the process.
    pub fn open(seed: u64, debug: bool, save: &SaveManager, fresh: bool) -> anyhow::Result<Self> {
        let profile_store = ProfileStore::new(save.dir().to_path_buf());
        let mut warnings = Vec::new();

        let profile = match profile_store.load() {
            Ok(profile) => profile,
            Err(_) => {
                warnings.push("Nie udało się wczytać profilu. Postępy meta zostaną utracone.");
                Profile::new()
            }
        };
        let bonuses = profile.bonuses();

        let world = if fresh {
            // `--new` drops the previous run so the next session cannot resume it.
            let _ = save.delete();
            World::new_with(seed, &profile.known_items, bonuses)
        } else {
            match save.load() {
                Ok(Some(world)) => world,
                Ok(None) => World::new_with(seed, &profile.known_items, bonuses),
                Err(_) => {
                    warnings.push("Nie udało się wczytać zapisu. Zaczynasz od nowa.");
                    World::new_with(seed, &profile.known_items, bonuses)
                }
            }
        };

        let mut log = initial_log();

        for text in warnings {
            log.push(text, ratatui::style::Style::new().fg(theme::DELTA_NEG));
        }

        let mut app = Self {
            // The run's own seed wins: resuming a save must keep its dungeon.
            seed: world.seed,
            show_debug: debug,
            world,
            running: true,
            tab: SidebarTab::default(),
            mp: (0, 0),
            log,
            inventory_open: false,
            inventory_selected: 0,
            frames: 0,
            frame_times: Vec::new(),
            save: Some(save.clone()),
            profile_store: Some(profile_store),
            profile,
            death_report: None,
            run_recorded: false,
            upgrades_open: false,
            upgrade_selected: 0,
            bestiary_open: false,
            bestiary_selected: 0,
            save_error_logged: false,
        };

        if fresh {
            // Persist the fresh run immediately so a quick crash loses nothing.
            app.autosave();
        }

        Ok(app)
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

        // The upgrade overlay owns the keyboard whenever it is open, both while
        // alive and after death.
        if self.upgrades_open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('m') => self.upgrades_open = false,
                KeyCode::Char('q') => self.running = false,
                KeyCode::Char('j') | KeyCode::Down => self.move_upgrade_selection(1),
                KeyCode::Char('k') | KeyCode::Up => self.move_upgrade_selection(-1),
                KeyCode::Char('e') | KeyCode::Enter => self.buy_selected_upgrade(),
                _ => {}
            }
            return;
        }

        // After death only a new attempt, the upgrade overlay, or quitting is
        // meaningful.
        if self.world.is_dead() {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => self.running = false,
                KeyCode::Char('r') => self.restart(),
                KeyCode::Char('m') => self.open_upgrades(),
                _ => {}
            }
            return;
        }

        // The inventory overlay owns the keyboard while it is open; movement,
        // waiting, and descending are all blocked.
        if self.inventory_open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('i') => self.inventory_open = false,
                KeyCode::Char('q') => self.running = false,
                KeyCode::F(1) => self.show_debug = !self.show_debug,
                KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
                KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
                KeyCode::Char('e') | KeyCode::Enter => self.activate_selected(),
                KeyCode::Char('d') => self.drop_selected(),
                KeyCode::Char('b') => self.unequip(Slot::Weapon),
                KeyCode::Char('p') => self.unequip(Slot::Armor),
                KeyCode::Char('a') => self.unequip(Slot::Accessory),
                KeyCode::Char('r') => self.unequip(Slot::Ring),
                _ => {}
            }
            return;
        }

        // The bestiary overlay also owns the keyboard while it is open. It can
        // only be opened from the normal gameplay screen.
        if self.bestiary_open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('v') => self.bestiary_open = false,
                KeyCode::Char('q') => self.running = false,
                KeyCode::F(1) => self.show_debug = !self.show_debug,
                KeyCode::Char('j') | KeyCode::Down => self.move_bestiary_selection(1),
                KeyCode::Char('k') | KeyCode::Up => self.move_bestiary_selection(-1),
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
            KeyCode::Char('i') => {
                self.inventory_open = true;
                self.clamp_selection();
            }
            KeyCode::Char('m') => self.open_upgrades(),
            KeyCode::Char('v') => self.open_bestiary(),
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
            KeyCode::Char('g') => self.apply(Action::Pickup),
            _ => {}
        }
    }

    /// Runs one simulation action, logs its events, and autosaves changes.
    fn apply(&mut self, action: Action) {
        let before = (
            self.world.turn,
            self.world.player.inventory.len(),
            self.world.ground.len(),
            self.world.player.equipment,
        );
        let events = self.world.step(action);

        for event in &events {
            self.log.push_event(event);

            match event {
                SimEvent::ItemIdentified { id, .. } => {
                    if self.profile.known_items.insert((*id).to_owned()) {
                        self.persist_profile();
                    }
                }
                SimEvent::MonsterKilled { id, .. } => {
                    self.profile.record_kill(id);
                    self.persist_profile();
                }
                _ => {}
            }
        }

        if self.world.is_dead() {
            // Permadeath: the run save goes away, the profile is kept.
            self.delete_save();
            self.inventory_open = false;
            self.record_death();
            return;
        }

        let after = (
            self.world.turn,
            self.world.player.inventory.len(),
            self.world.ground.len(),
            self.world.player.equipment,
        );

        if after != before {
            self.autosave();
        }
    }

    /// Records the finished run in the profile exactly once.
    ///
    /// Guarded by [`App::run_recorded`] so repeated `apply` calls after death
    /// never award the same run twice.
    fn record_death(&mut self) {
        if self.run_recorded {
            return;
        }

        let GameState::Dead { cause } = self.world.state else {
            return;
        };
        self.run_recorded = true;

        let record = RunRecord::new(
            self.world.floor,
            self.world.kills,
            self.world.turn,
            self.world.seed,
            cause_id(cause),
        );

        self.death_report = Some(self.profile.record_run(record));
        self.persist_profile();
    }

    /// Opens the upgrade overlay and keeps its selection inside the catalogue.
    fn open_upgrades(&mut self) {
        self.upgrades_open = true;
        self.clamp_upgrade_selection();
    }

    /// Opens the bestiary overlay and keeps its selection inside the catalogue.
    fn open_bestiary(&mut self) {
        self.bestiary_open = true;
        self.clamp_bestiary_selection();
    }

    /// Moves the bestiary selection, clamping to the catalogue length.
    fn move_bestiary_selection(&mut self, delta: i32) {
        let len = content::monsters().monsters.len();

        if len == 0 {
            self.bestiary_selected = 0;
            return;
        }

        let max = len - 1;
        let current = self.bestiary_selected.min(max);
        self.bestiary_selected = if delta > 0 {
            (current + 1).min(max)
        } else {
            current.saturating_sub(1)
        };
    }

    /// Keeps the bestiary selection inside the current catalogue bounds.
    fn clamp_bestiary_selection(&mut self) {
        let len = content::monsters().monsters.len();
        self.bestiary_selected = if len == 0 {
            0
        } else {
            self.bestiary_selected.min(len - 1)
        };
    }

    /// Moves the upgrade selection, clamping to the catalogue length.
    fn move_upgrade_selection(&mut self, delta: i32) {
        let len = content::upgrades().upgrade.len();

        if len == 0 {
            self.upgrade_selected = 0;
            return;
        }

        let max = len - 1;
        let current = self.upgrade_selected.min(max);
        self.upgrade_selected = if delta > 0 {
            (current + 1).min(max)
        } else {
            current.saturating_sub(1)
        };
    }

    /// Keeps the upgrade selection inside the current catalogue bounds.
    fn clamp_upgrade_selection(&mut self) {
        let len = content::upgrades().upgrade.len();
        self.upgrade_selected = if len == 0 {
            0
        } else {
            self.upgrade_selected.min(len - 1)
        };
    }

    /// Buys the selected upgrade and persists the profile immediately.
    ///
    /// The bonus only applies to the next run, so the current fight is
    /// untouched; errors (locked, maxed, too poor) simply leave the state alone.
    fn buy_selected_upgrade(&mut self) {
        let Some(template) = content::upgrades().upgrade.get(self.upgrade_selected) else {
            return;
        };

        if self.profile.buy(&template.id).is_ok() {
            self.persist_profile();
        }
    }

    /// Moves the inventory selection, clamping to the carried items.
    fn move_selection(&mut self, delta: i32) {
        let len = self.world.player.inventory.len();

        if len == 0 {
            self.inventory_selected = 0;
            return;
        }

        let max = len - 1;
        let current = self.inventory_selected.min(max);
        self.inventory_selected = if delta > 0 {
            (current + 1).min(max)
        } else {
            current.saturating_sub(1)
        };
    }

    /// Keeps the selection inside the current inventory bounds.
    fn clamp_selection(&mut self) {
        let len = self.world.player.inventory.len();
        self.inventory_selected = if len == 0 {
            0
        } else {
            self.inventory_selected.min(len - 1)
        };
    }

    /// Uses consumables and equips gear from the selected inventory row.
    fn activate_selected(&mut self) {
        let index = self.inventory_selected;
        let Some(item) = self.world.player.inventory.get(index) else {
            return;
        };
        let Some(template) = content::item(item.template_id) else {
            return;
        };

        let action = match template.kind {
            ItemKind::Potion | ItemKind::Scroll => Action::Use(index),
            ItemKind::Weapon | ItemKind::Armor | ItemKind::Accessory | ItemKind::Ring => {
                Action::Equip(index)
            }
        };

        self.apply(action);
        self.clamp_selection();
    }

    /// Drops the selected inventory row onto the floor.
    fn drop_selected(&mut self) {
        let index = self.inventory_selected;

        if index >= self.world.player.inventory.len() {
            return;
        }

        self.apply(Action::Drop(index));
        self.clamp_selection();
    }

    /// Removes the item worn in `slot` back into the inventory.
    fn unequip(&mut self, slot: Slot) {
        self.apply(Action::Unequip(slot));
        self.clamp_selection();
    }

    /// Writes the current run, reporting an I/O failure at most once.
    fn autosave(&mut self) {
        let Some(result) = self.save.as_ref().map(|save| save.save(&self.world)) else {
            return;
        };

        if result.is_err() && !self.save_error_logged {
            self.save_error_logged = true;
            self.log.push(
                "Nie udało się zapisać gry.",
                ratatui::style::Style::new().fg(theme::DELTA_NEG),
            );
        }
    }

    /// Writes the shared profile after new identifications.
    fn persist_profile(&mut self) {
        let Some(store) = self.profile_store.clone() else {
            return;
        };

        if store.save(&self.profile).is_err() && !self.save_error_logged {
            self.save_error_logged = true;
            self.log.push(
                "Nie udało się zapisać gry.",
                ratatui::style::Style::new().fg(theme::DELTA_NEG),
            );
        }
    }

    /// Deletes the run save without failing the game on I/O errors.
    fn delete_save(&mut self) {
        if let Some(save) = self.save.clone() {
            let _ = save.delete();
        }
    }

    /// Starts a fresh run on the next seed, keeping UI preferences and profile.
    fn restart(&mut self) {
        self.seed = self.world.seed.wrapping_add(1);
        self.world = World::new_with(self.seed, &self.profile.known_items, self.profile.bonuses());
        self.log = initial_log();
        self.inventory_open = false;
        self.inventory_selected = 0;
        self.death_report = None;
        self.run_recorded = false;
        self.upgrades_open = false;
        self.upgrade_selected = 0;
        self.bestiary_open = false;
        self.bestiary_selected = 0;
        self.autosave();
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

/// Maps a death cause to the stable id stored in the profile.
fn cause_id(cause: Cause) -> String {
    match cause {
        Cause::Monster(_) => "monster".to_owned(),
        Cause::Status(kind) => format!("status:{}", kind.id()),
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

    use crate::meta::ProfileStore;
    use crate::save::SaveManager;
    use crate::sim::item::InvItem;
    use crate::sim::world::GameState;
    use crate::test_util::TempDir;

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
        assert_eq!(app.mp, (0, 0));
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
        app.world.state = GameState::Dead {
            cause: crate::sim::world::Cause::Monster("Kultysta"),
        };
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

    fn saved_world(turn: u64) -> World {
        let mut world = World::new_known(5, &std::collections::BTreeSet::new());
        world.turn = turn;
        world
    }

    #[test]
    fn open_resumes_an_existing_save() {
        let dir = TempDir::new("app-resume");
        let save = SaveManager::new(dir.path());
        save.save(&saved_world(7)).expect("seed save");

        let app = App::open(0, false, &save, false).expect("open succeeds");

        assert_eq!(app.world.turn, 7);
        assert_eq!(app.world.seed, 5);
    }

    #[test]
    fn open_recovers_from_a_corrupt_save() {
        let dir = TempDir::new("app-corrupt");
        let save = SaveManager::new(dir.path());
        std::fs::write(dir.path().join("save.json"), "{ not json").expect("write corrupt save");

        let app = App::open(4, false, &save, false).expect("open still succeeds");

        assert_eq!(app.world.turn, 0);
        assert_eq!(app.world.seed, 4);
        assert!(
            log_texts(&app)
                .iter()
                .any(|line| line.contains("Nie udało się wczytać zapisu")),
            "log was: {:?}",
            log_texts(&app)
        );
    }

    #[test]
    fn open_warns_when_the_profile_is_corrupt() {
        let dir = TempDir::new("app-profile-corrupt");
        let save = SaveManager::new(dir.path());
        std::fs::write(dir.path().join("profile.json"), "{ broken").expect("write corrupt profile");

        let app = App::open(3, false, &save, true).expect("open still succeeds");

        assert_eq!(app.profile, Profile::new());
        assert!(
            log_texts(&app)
                .iter()
                .any(|line| line.contains("Nie udało się wczytać profilu")),
            "log was: {:?}",
            log_texts(&app)
        );
        assert!(
            std::fs::read_dir(dir.path())
                .expect("read dir")
                .flatten()
                .any(|entry| entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("profile.corrupt-")),
            "corrupt profile must be backed up"
        );
    }

    #[test]
    fn resuming_uses_the_saved_seed_and_restart_advances_it() {
        let dir = TempDir::new("app-seed-resume");
        let save = SaveManager::new(dir.path());
        let mut world = World::new_known(123, &std::collections::BTreeSet::new());
        world.turn = 4;
        save.save(&world).expect("seed save");

        let mut app = App::open(0, false, &save, false).expect("open succeeds");
        assert_eq!(app.seed, 123, "the saved run seed wins over the CLI seed");
        assert_eq!(app.world.seed, 123);

        kill(&mut app, Cause::Monster("Ghul"));
        app.apply(Action::Wait);

        let record = ProfileStore::new(dir.path())
            .load()
            .expect("profile loads")
            .last_run
            .expect("run recorded");
        assert_eq!(record.seed, 123, "the report must carry the real seed");

        app.handle_event(press(KeyCode::Char('r')));

        assert_eq!(app.seed, 124);
        assert_eq!(app.world.seed, 124);
    }

    #[test]
    fn open_fresh_ignores_the_previous_run() {
        let dir = TempDir::new("app-fresh");
        let save = SaveManager::new(dir.path());
        save.save(&saved_world(7)).expect("seed save");

        let app = App::open(3, false, &save, true).expect("open succeeds");

        assert_eq!(app.world.turn, 0);
        assert_eq!(app.world.seed, 3);

        // The old run was replaced by the fresh autosave.
        let stored = save.load().expect("load").expect("fresh save exists");
        assert_eq!(stored.turn, 0);
        assert_eq!(stored.seed, 3);
    }

    #[test]
    fn every_step_autosaves_the_current_turn() {
        let dir = TempDir::new("app-autosave");
        let save = SaveManager::new(dir.path());
        let mut app = App::open(9, false, &save, true).expect("open succeeds");

        app.handle_event(press(KeyCode::Char('.')));

        let stored = save.load().expect("load").expect("save exists");
        assert_eq!(stored.turn, app.world.turn);
        assert_eq!(stored.turn, 1);
    }

    #[test]
    fn save_failures_are_logged_only_once() {
        let dir = TempDir::new("app-save-error");
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").expect("create blocking file");
        let save = SaveManager::new(&blocked);

        let mut app = App::open(0, false, &save, true).expect("open still succeeds");
        app.handle_event(press(KeyCode::Char('.')));
        app.handle_event(press(KeyCode::Char('.')));

        let warnings = log_texts(&app)
            .iter()
            .filter(|line| **line == "Nie udało się zapisać gry.")
            .count();

        assert_eq!(warnings, 1, "log was: {:?}", log_texts(&app));
    }

    #[test]
    fn death_deletes_the_save_but_keeps_the_profile() {
        let dir = TempDir::new("app-death");
        let save = SaveManager::new(dir.path());
        let profile_store = ProfileStore::new(dir.path());
        let mut profile = crate::meta::Profile::new();
        profile.known_items.insert("potion_healing".to_owned());
        profile_store.save(&profile).expect("save profile");
        save.save(&saved_world(3)).expect("seed save");

        let mut app = App::open(0, false, &save, false).expect("open succeeds");
        app.world.player.hp = 0;
        app.world.state = GameState::Dead {
            cause: crate::sim::world::Cause::Monster("Ghul"),
        };
        app.apply(Action::Wait);

        assert!(!dir.path().join("save.json").exists());
        let profile = profile_store.load().expect("profile loads");
        assert!(profile.known_items.contains("potion_healing"));
    }

    #[test]
    fn inventory_keys_equip_and_move_with_clamping() {
        let mut app = App::new(4, false);
        app.world.player.inventory = vec![
            InvItem {
                template_id: "potion_healing",
            },
            InvItem {
                template_id: "rusty_sword",
            },
            InvItem {
                template_id: "war_axe",
            },
        ];

        app.handle_event(press(KeyCode::Char('i')));
        assert!(app.inventory_open);

        app.handle_event(press(KeyCode::Char('j')));
        app.handle_event(press(KeyCode::Char('j')));
        app.handle_event(press(KeyCode::Char('j')));
        assert_eq!(app.inventory_selected, 2);

        app.handle_event(press(KeyCode::Char('k')));
        assert_eq!(app.inventory_selected, 1);

        app.handle_event(press(KeyCode::Char('e')));
        assert_eq!(app.world.player.equipment.weapon, Some("rusty_sword"));
        assert_eq!(app.inventory_selected, 1);

        app.handle_event(press(KeyCode::Char('i')));
        assert!(!app.inventory_open);
    }

    #[test]
    fn inventory_use_and_drop_actions() {
        let mut app = App::new(4, false);
        let ground_before = app.world.ground.len();
        app.world.player.hp = 10;
        app.world.player.inventory = vec![
            InvItem {
                template_id: "potion_healing",
            },
            InvItem {
                template_id: "rusty_sword",
            },
        ];

        app.handle_event(press(KeyCode::Char('i')));
        app.handle_event(press(KeyCode::Char('e')));
        assert_eq!(app.world.player.hp, 25);
        assert_eq!(app.world.player.inventory.len(), 1);

        app.handle_event(press(KeyCode::Char('d')));
        assert!(app.world.player.inventory.is_empty());
        assert_eq!(app.world.ground.len(), ground_before + 1);
        assert_eq!(
            app.world.ground.last().map(|item| item.template_id),
            Some("rusty_sword")
        );

        app.handle_event(press(KeyCode::Esc));
        assert!(!app.inventory_open);
    }

    #[test]
    fn inventory_unequip_keys_remove_worn_gear() {
        let mut app = App::new(4, false);
        app.world.player.equipment.weapon = Some("war_axe");
        app.world.player.equipment.ring = Some("ring_protection");

        app.handle_event(press(KeyCode::Char('i')));
        app.handle_event(press(KeyCode::Char('b')));
        assert_eq!(app.world.player.equipment.weapon, None);
        assert!(
            app.world
                .player
                .inventory
                .iter()
                .any(|item| item.template_id == "war_axe")
        );

        app.handle_event(press(KeyCode::Char('r')));
        assert_eq!(app.world.player.equipment.ring, None);
        assert!(
            app.world
                .player
                .inventory
                .iter()
                .any(|item| item.template_id == "ring_protection")
        );

        // Quitting still works while the overlay is open.
        app.handle_event(press(KeyCode::Char('q')));
        assert!(!app.running);
    }

    #[test]
    fn open_inventory_blocks_movement_and_waiting() {
        let mut app = App::new(6, false);
        let turn = app.world.turn;
        let player = app.world.player.pos;

        app.handle_event(press(KeyCode::Char('i')));
        app.handle_event(press(KeyCode::Char('l')));
        app.handle_event(press(KeyCode::Char('.')));

        assert_eq!(app.world.turn, turn);
        assert_eq!(app.world.player.pos, player);
        assert!(app.inventory_open);
    }

    #[test]
    fn identifications_reach_the_profile_and_survive_restart() {
        let dir = TempDir::new("app-profile");
        let save = SaveManager::new(dir.path());
        let mut app = App::open(2, false, &save, true).expect("open succeeds");
        app.world.player.hp = 10;
        app.world.player.inventory.push(InvItem {
            template_id: "potion_healing",
        });

        app.handle_event(press(KeyCode::Char('i')));
        app.handle_event(press(KeyCode::Char('e')));

        let profile = ProfileStore::new(dir.path()).load().expect("profile loads");
        assert!(profile.known_items.contains("potion_healing"));

        app.world.player.hp = 0;
        app.world.state = GameState::Dead {
            cause: crate::sim::world::Cause::Monster("Ghul"),
        };
        app.handle_event(press(KeyCode::Char('r')));

        assert!(!app.world.is_dead());
        assert_eq!(
            app.world.display_name("potion_healing"),
            "Mikstura leczenia"
        );
    }

    fn kill(app: &mut App, cause: Cause) {
        app.world.player.hp = 0;
        app.world.state = GameState::Dead { cause };
    }

    #[test]
    fn death_records_the_run_exactly_once() {
        let dir = TempDir::new("app-record");
        let save = SaveManager::new(dir.path());
        let profile_store = ProfileStore::new(dir.path());
        let mut app = App::open(5, false, &save, true).expect("open succeeds");
        app.world.floor = 4;
        app.world.kills = 3;
        app.world.turn = 50;
        kill(&mut app, Cause::Monster("Ghul"));

        app.apply(Action::Wait);
        app.apply(Action::Wait);

        let profile = profile_store.load().expect("profile loads");
        assert_eq!(profile.runs, 1, "a repeated apply must not record twice");
        assert_eq!(profile.insights, crate::meta::insights_earned(4, 3));
        assert_eq!(profile.total_kills, 3);
        assert_eq!(profile.best_depth, 4);
        assert_eq!(profile.best_kills, 3);

        let record = profile.last_run.expect("last run is stored");
        assert_eq!(record.depth, 4);
        assert_eq!(record.kills, 3);
        assert_eq!(record.turns, 50);
        assert_eq!(record.seed, 5);
        assert_eq!(record.cause, "monster");

        let report = app.death_report.expect("death report is set");
        assert_eq!(report.runs, 1);
        assert_eq!(report.insights_earned, 5);
        assert!(report.new_best_depth);
    }

    #[test]
    fn status_death_is_recorded_with_a_stable_id() {
        let dir = TempDir::new("app-record-status");
        let save = SaveManager::new(dir.path());
        let profile_store = ProfileStore::new(dir.path());
        let mut app = App::open(8, false, &save, true).expect("open succeeds");
        kill(
            &mut app,
            Cause::Status(crate::sim::status::StatusKind::Poison),
        );

        app.apply(Action::Wait);

        let profile = profile_store.load().expect("profile loads");
        assert_eq!(
            profile.last_run.map(|run| run.cause),
            Some("status:poison".to_owned())
        );
    }

    #[test]
    fn open_applies_profile_bonuses_to_a_new_run() {
        let dir = TempDir::new("app-bonuses");
        let save = SaveManager::new(dir.path());
        let profile_store = ProfileStore::new(dir.path());
        let mut profile = Profile::new();
        profile.insights = 10;
        profile.buy("vitality").expect("buy vitality");
        profile_store.save(&profile).expect("save profile");

        let app = App::open(1, false, &save, true).expect("open succeeds");
        let baseline = World::new_known(1, &std::collections::BTreeSet::new());

        assert_eq!(app.world.player.max_hp, baseline.player.max_hp + 5);
        assert_eq!(app.world.player.hp, app.world.player.max_hp);
    }

    #[test]
    fn restart_applies_profile_bonuses_and_clears_the_report() {
        let mut app = App::new(3, false);
        app.profile.insights = 10;
        app.profile.buy("vitality").expect("buy vitality");
        app.death_report = Some(crate::meta::DeathReport {
            insights_earned: 1,
            total_insights: 1,
            best_depth: 1,
            best_kills: 0,
            new_best_depth: true,
            new_best_kills: false,
            runs: 1,
        });
        app.run_recorded = true;
        kill(&mut app, Cause::Monster("Ghul"));

        app.handle_event(press(KeyCode::Char('r')));

        let baseline = World::new_known(4, &std::collections::BTreeSet::new());
        assert_eq!(app.seed, 4);
        assert_eq!(app.world.player.max_hp, baseline.player.max_hp + 5);
        assert!(app.death_report.is_none());
        assert!(!app.run_recorded);
        assert!(!app.upgrades_open);
        assert!(!app.bestiary_open);
    }

    #[test]
    fn upgrade_overlay_buys_with_e_and_persists_the_profile() {
        let dir = TempDir::new("app-upgrade");
        let save = SaveManager::new(dir.path());
        let profile_store = ProfileStore::new(dir.path());
        let mut profile = Profile::new();
        profile.insights = 10;
        profile_store.save(&profile).expect("save profile");

        let mut app = App::open(1, false, &save, true).expect("open succeeds");
        app.handle_event(press(KeyCode::Char('m')));
        assert!(app.upgrades_open);
        assert_eq!(app.upgrade_selected, 0);

        app.handle_event(press(KeyCode::Char('e')));

        assert_eq!(app.profile.upgrade_level("vitality"), 1);
        let stored = profile_store.load().expect("profile loads");
        assert_eq!(stored.upgrade_level("vitality"), 1);
        assert_eq!(stored.insights, 8);
        assert!(app.upgrades_open, "buying keeps the overlay open");

        app.handle_event(press(KeyCode::Char('m')));
        assert!(!app.upgrades_open);
    }

    #[test]
    fn upgrade_overlay_blocks_unaffordable_and_locked_upgrades() {
        let dir = TempDir::new("app-upgrade-blocked");
        let save = SaveManager::new(dir.path());
        let mut app = App::open(1, false, &save, true).expect("open succeeds");

        app.handle_event(press(KeyCode::Char('m')));
        app.handle_event(press(KeyCode::Char('e')));
        assert_eq!(app.profile.upgrade_level("vitality"), 0);

        app.handle_event(press(KeyCode::Char('j')));
        assert_eq!(app.upgrade_selected, 1);
        app.handle_event(press(KeyCode::Char('e')));
        assert_eq!(app.profile.upgrade_level("might"), 0);

        app.handle_event(press(KeyCode::Esc));
        assert!(!app.upgrades_open);
    }

    #[test]
    fn bestiary_key_opens_and_closes_without_a_turn() {
        let mut app = App::new(3, false);
        let turn = app.world.turn;

        app.handle_event(press(KeyCode::Char('v')));
        assert!(app.bestiary_open);

        app.handle_event(press(KeyCode::Char('j')));
        app.handle_event(press(KeyCode::Char('k')));
        assert_eq!(app.world.turn, turn, "the bestiary must not consume turns");

        app.handle_event(press(KeyCode::Char('v')));
        assert!(!app.bestiary_open);

        app.handle_event(press(KeyCode::Char('v')));
        app.handle_event(press(KeyCode::Esc));
        assert!(!app.bestiary_open);
    }

    #[test]
    fn bestiary_selection_is_clamped_to_the_catalogue() {
        let mut app = App::new(3, false);
        let len = content::monsters().monsters.len();

        app.handle_event(press(KeyCode::Char('v')));

        for _ in 0..(len + 5) {
            app.handle_event(press(KeyCode::Char('j')));
        }
        assert_eq!(app.bestiary_selected, len - 1);

        for _ in 0..(len + 5) {
            app.handle_event(press(KeyCode::Char('k')));
        }
        assert_eq!(app.bestiary_selected, 0);
    }

    #[test]
    fn open_bestiary_blocks_movement_and_quits_with_q() {
        let mut app = App::new(6, false);
        let turn = app.world.turn;
        let player = app.world.player.pos;

        app.handle_event(press(KeyCode::Char('v')));
        app.handle_event(press(KeyCode::Char('l')));
        app.handle_event(press(KeyCode::Char('.')));

        assert_eq!(app.world.turn, turn);
        assert_eq!(app.world.player.pos, player);
        assert!(app.bestiary_open);

        app.handle_event(press(KeyCode::Char('q')));
        assert!(!app.running);
    }

    #[test]
    fn bestiary_does_not_open_over_the_inventory() {
        let mut app = App::new(3, false);

        app.handle_event(press(KeyCode::Char('i')));
        app.handle_event(press(KeyCode::Char('v')));

        assert!(app.inventory_open);
        assert!(!app.bestiary_open);
    }

    #[test]
    fn kills_are_recorded_in_the_profile_and_persisted() {
        let dir = TempDir::new("app-bestiary");
        let save = SaveManager::new(dir.path());
        let profile_store = ProfileStore::new(dir.path());
        let mut app = App::open(4, false, &save, true).expect("open succeeds");

        let player = app.world.player.pos;
        let target = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dy)| player.offset(dx, dy))
            .find(|point| {
                app.world.map.is_walkable(*point) && app.world.monster_at(*point).is_none()
            })
            .expect("a walkable neighbour exists");
        let mut rat =
            crate::sim::entity::Monster::new(content::monster("rat").expect("rat exists"), target);
        rat.hp = 1;
        app.world.monsters.push(rat);

        app.apply(Action::Move {
            dx: target.x - player.x,
            dy: target.y - player.y,
        });

        assert_eq!(app.profile.monster_kills("rat"), 1);
        let stored = profile_store.load().expect("profile loads");
        assert_eq!(stored.monster_kills("rat"), 1);
    }

    #[test]
    fn upgrade_key_opens_the_overlay_after_death() {
        let mut app = App::new(2, false);
        kill(&mut app, Cause::Monster("Ghul"));

        app.handle_event(press(KeyCode::Char('m')));

        assert!(app.upgrades_open);
        app.handle_event(press(KeyCode::Char('m')));
        assert!(!app.upgrades_open);
        assert!(app.running);
    }
}
