//! The mutable game world: map, player, monsters, floor, and turn counter.
//!
//! Every player action goes through [`World::step`]. A step resolves the player
//! action first; if it consumed a turn and the player survived, every monster
//! then takes exactly one AI action in `Vec` order. Blocked moves and descend
//! attempts off the stairs consume nothing.

use crate::content;
use crate::sim::action::Action;
use crate::sim::ai::{self, AiContext, Decision};
use crate::sim::combat;
use crate::sim::entity::Monster;
use crate::sim::event::Event;
use crate::sim::map::{FOV_RADIUS, Map, Tile};
use crate::sim::point::Point;
use crate::sim::procgen;
use crate::sim::rng::GameRng;

/// The player's starting and maximum hit points.
const PLAYER_MAX_HP: i32 = 50;
/// The player's attack rating.
const PLAYER_ATTACK: i32 = 7;
/// The player's defense rating.
const PLAYER_DEFENSE: i32 = 2;
/// Salt for the independent combat RNG stream.
const COMBAT_SEED_SALT: u64 = 0x9E37_79B9_7F4A_7C15;
/// Salt for the independent monster-spawn RNG stream.
const SPAWN_SEED_SALT: u64 = 0x5EED_5EED_5EED_5EED;
/// Base number of monsters on floor one.
const SPAWN_BASE: u32 = 3;
/// Extra monsters per floor beyond the first.
const SPAWN_PER_FLOOR: u32 = 2;
/// Hard cap on monsters per floor.
const SPAWN_MAX: u32 = 18;
/// Preferred minimum Chebyshev distance between the player start and a spawn.
const SPAWN_MIN_DISTANCE: i32 = 10;

/// Player state on the current floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Player {
    /// Current position on the floor.
    pub pos: Point,
    /// Current hit points.
    pub hp: i32,
    /// Maximum hit points.
    pub max_hp: i32,
    /// Attack rating used by the damage formula.
    pub attack: i32,
    /// Defense rating used by the damage formula.
    pub defense: i32,
}

/// Lifecycle state of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    /// The run is in progress.
    Playing,
    /// The player died; the value is the killer's display name.
    Dead {
        /// Display name of the monster that landed the killing blow.
        killer: &'static str,
    },
}

/// State of a single dungeon run.
pub struct World {
    /// The current floor's tile grid.
    pub map: Map,
    /// Player state on the current floor.
    pub player: Player,
    /// Living monsters on the current floor.
    pub monsters: Vec<Monster>,
    /// Current dungeon depth, starting at 1.
    pub floor: u32,
    /// Number of turns elapsed.
    pub turn: u64,
    /// Seed used to regenerate floors deterministically.
    pub seed: u64,
    /// Monsters killed during the run.
    pub kills: u32,
    /// Experience accumulated from kills.
    pub xp: u32,
    /// Whether the run is still going.
    pub state: GameState,
    /// Combat-only RNG stream, independent of procgen and spawns.
    combat_rng: GameRng,
    /// Reusable FOV buffer for monster perception, sized to the map.
    visibility_scratch: Vec<bool>,
}

impl World {
    /// Creates a world on floor 1 with a full-health player and spawned monsters.
    pub fn new(seed: u64) -> Self {
        let generated = procgen::generate(seed, 1);
        let player = Player {
            pos: generated.player_start,
            hp: PLAYER_MAX_HP,
            max_hp: PLAYER_MAX_HP,
            attack: PLAYER_ATTACK,
            defense: PLAYER_DEFENSE,
        };
        let monsters = spawn_monsters(seed, 1, &generated.map, player.pos);
        let visibility_scratch =
            vec![false; usize::from(generated.map.width()) * usize::from(generated.map.height())];

        let mut world = Self {
            map: generated.map,
            player,
            monsters,
            floor: 1,
            turn: 0,
            seed,
            kills: 0,
            xp: 0,
            state: GameState::Playing,
            combat_rng: GameRng::new(seed ^ COMBAT_SEED_SALT),
            visibility_scratch,
        };

        world.map.compute_fov(world.player.pos, FOV_RADIUS);
        world
    }

    /// Resolves one player action and the monsters' reactions.
    pub fn step(&mut self, action: Action) -> Vec<Event> {
        let mut events = Vec::new();

        if self.is_dead() {
            return events;
        }

        let mut turn_used = false;
        let mut made_noise = false;

        match action {
            Action::Move { dx, dy } => {
                let target = self.player.pos.offset(dx, dy);

                if let Some(index) = self.monster_at(target) {
                    self.player_attacks(index, &mut events);
                    turn_used = true;
                    made_noise = true;
                } else if self.map.is_walkable(target) {
                    self.player.pos = target;
                    turn_used = true;
                    made_noise = true;
                } else {
                    events.push(Event::Blocked);
                }
            }
            Action::Wait => turn_used = true,
            Action::Descend => {
                if self.on_stairs() {
                    let next_floor = self.floor + 1;
                    self.load_floor(next_floor);
                    events.push(Event::Descended { floor: next_floor });
                    turn_used = true;
                    made_noise = true;
                }
            }
        }

        if !turn_used {
            return events;
        }

        self.turn += 1;
        self.map.compute_fov(self.player.pos, FOV_RADIUS);
        self.run_ai(made_noise, &mut events);

        events
    }

    /// Moves the player by `(dx, dy)` through [`World::step`].
    ///
    /// Returns `true` only when the player actually changed position; a bump
    /// attack or a blocked move returns `false`.
    ///
    /// Kept as a test-facing wrapper around the event-returning [`World::step`].
    #[cfg(test)]
    pub fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let before = self.player.pos;
        self.step(Action::Move { dx, dy });
        self.player.pos != before
    }

    /// Spends one turn without moving.
    #[cfg(test)]
    pub fn wait(&mut self) {
        self.step(Action::Wait);
    }

    /// Descends when standing on stairs, returning `true` on success.
    #[cfg(test)]
    pub fn descend(&mut self) -> bool {
        let before = self.floor;
        self.step(Action::Descend);
        self.floor != before
    }

    /// Returns `true` when the player stands on a downstairs tile.
    pub fn on_stairs(&self) -> bool {
        self.map.get(self.player.pos) == Some(Tile::StairsDown)
    }

    /// Returns the index of the monster occupying `p`, if any.
    pub fn monster_at(&self, p: Point) -> Option<usize> {
        self.monsters.iter().position(|monster| monster.pos == p)
    }

    /// Returns `true` when the run has ended.
    pub fn is_dead(&self) -> bool {
        matches!(self.state, GameState::Dead { .. })
    }

    /// Replaces the current floor with `floor` and spawns its monsters.
    fn load_floor(&mut self, floor: u32) {
        let generated = procgen::generate(self.seed, floor);

        self.floor = floor;
        self.player.pos = generated.player_start;
        self.monsters = spawn_monsters(self.seed, floor, &generated.map, generated.player_start);
        self.visibility_scratch.resize(
            usize::from(generated.map.width()) * usize::from(generated.map.height()),
            false,
        );
        self.map = generated.map;
    }

    fn player_attacks(&mut self, index: usize, events: &mut Vec<Event>) {
        let (damage, crit) = combat::damage(
            &mut self.combat_rng,
            self.player.attack,
            self.monsters[index].template.defense,
        );
        let name = self.monsters[index].name();
        self.monsters[index].hp -= damage;
        events.push(Event::PlayerHit {
            monster: name,
            damage,
            crit,
        });

        if !self.monsters[index].is_alive() {
            self.xp = self.xp.saturating_add(self.monsters[index].template.xp);
            self.monsters.remove(index);
            self.kills = self.kills.saturating_add(1);
            events.push(Event::MonsterKilled { monster: name });
        }
    }

    fn run_ai(&mut self, heard_noise: bool, events: &mut Vec<Event>) {
        let mut index = 0;

        while index < self.monsters.len() {
            let decision = {
                let occupied: Vec<Point> = self
                    .monsters
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != index)
                    .map(|(_, monster)| monster.pos)
                    .collect();
                let context = AiContext {
                    map: &self.map,
                    player: self.player.pos,
                    occupied: &occupied,
                    heard_noise,
                };

                ai::decide(
                    &mut self.monsters[index],
                    &context,
                    &mut self.combat_rng,
                    &mut self.visibility_scratch,
                )
            };

            match decision {
                Decision::Stay => {}
                Decision::Move(pos) => self.monsters[index].pos = pos,
                Decision::Attack => {
                    if self.monster_attacks(index, events) {
                        return;
                    }
                }
            }

            index += 1;
        }
    }

    /// Resolves one monster attack; returns `true` when it killed the player.
    fn monster_attacks(&mut self, index: usize, events: &mut Vec<Event>) -> bool {
        let (damage, _crit) = combat::damage(
            &mut self.combat_rng,
            self.monsters[index].template.attack,
            self.player.defense,
        );
        let name = self.monsters[index].name();

        events.push(Event::MonsterHit {
            monster: name,
            damage,
        });
        self.player.hp = (self.player.hp - damage).max(0);

        if self.player.hp == 0 {
            self.state = GameState::Dead { killer: name };
            events.push(Event::PlayerDied { killer: name });
            return true;
        }

        false
    }
}

/// Builds the monsters for `floor` from an independent spawn RNG stream.
fn spawn_monsters(seed: u64, floor: u32, map: &Map, player: Point) -> Vec<Monster> {
    let count = (SPAWN_BASE + floor * SPAWN_PER_FLOOR).min(SPAWN_MAX) as usize;
    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ SPAWN_SEED_SALT);

    let mut strict = Vec::new();
    let mut relaxed = Vec::new();

    for y in 0..i32::from(map.height()) {
        for x in 0..i32::from(map.width()) {
            let point = Point::new(x, y);

            if !map.is_walkable(point)
                || point == player
                || map.get(point) == Some(Tile::StairsDown)
            {
                continue;
            }

            relaxed.push(point);

            if point.chebyshev(player) >= SPAWN_MIN_DISTANCE {
                strict.push(point);
            }
        }
    }

    // Prefer tiles far from the player; tiny maps may have none, in which case
    // any free walkable tile keeps the floor populated.
    let mut pool = if strict.is_empty() { relaxed } else { strict };
    let mut monsters = Vec::new();

    while monsters.len() < count && !pool.is_empty() {
        let index = rng.range(0, pool.len() as i32) as usize;
        let pos = pool.swap_remove(index);
        monsters.push(Monster::new(pick_template(&mut rng, floor), pos));
    }

    monsters
}

/// Picks a random monster template for `floor`.
///
/// Floor one is restricted to rats and skeletons; deeper floors use the whole
/// catalogue with equal weights.
fn pick_template(rng: &mut GameRng, floor: u32) -> &'static content::MonsterTemplate {
    let db = content::monsters();
    let pool: Vec<&'static content::MonsterTemplate> = db
        .monsters
        .iter()
        .filter(|monster| floor > 1 || matches!(monster.id.as_str(), "rat" | "skeleton"))
        .collect();

    if pool.is_empty() {
        // Content validation guarantees a non-empty catalogue.
        &db.monsters[0]
    } else {
        let index = rng.range(0, pool.len() as i32) as usize;
        pool[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    use crate::sim::entity::AiState;

    fn template(id: &str) -> &'static content::MonsterTemplate {
        content::monsters()
            .monsters
            .iter()
            .find(|monster| monster.id == id)
            .expect("template exists")
    }

    /// Builds a `size` × `size` room with solid walls and a floor interior.
    fn open_map(size: i32) -> Map {
        let mut map = Map::new(size as u16, size as u16, Tile::Wall);

        for y in 1..size - 1 {
            for x in 1..size - 1 {
                map.set(Point::new(x, y), Tile::Floor);
            }
        }

        map
    }

    fn world_from_map(map: Map, player: Point) -> World {
        let visibility_scratch = vec![false; usize::from(map.width()) * usize::from(map.height())];

        World {
            map,
            player: Player {
                pos: player,
                hp: PLAYER_MAX_HP,
                max_hp: PLAYER_MAX_HP,
                attack: PLAYER_ATTACK,
                defense: PLAYER_DEFENSE,
            },
            monsters: Vec::new(),
            floor: 1,
            turn: 0,
            seed: 42,
            kills: 0,
            xp: 0,
            state: GameState::Playing,
            combat_rng: GameRng::new(42),
            visibility_scratch,
        }
    }

    /// Builds a tiny 5×5 room where `(2, 2)` is floor and walls surround it.
    fn room_world(player: Point, tile: Tile) -> World {
        let mut map = Map::new(5, 5, Tile::Wall);

        for y in 1..4 {
            for x in 1..4 {
                map.set(Point::new(x, y), Tile::Floor);
            }
        }

        map.set(player, tile);

        let mut world = world_from_map(map, player);
        world.turn = 10;
        world
    }

    fn spawn_spec(floor: u32) -> usize {
        (SPAWN_BASE + floor * SPAWN_PER_FLOOR).min(SPAWN_MAX) as usize
    }

    fn assert_valid_spawn(world: &World) {
        let expected = spawn_spec(world.floor);

        assert_eq!(
            world.monsters.len(),
            expected,
            "seed {} floor {} spawned {} monsters",
            world.seed,
            world.floor,
            world.monsters.len()
        );
        assert!(world.monsters.len() <= SPAWN_MAX as usize);

        let mut seen = HashSet::new();

        for monster in &world.monsters {
            assert!(
                seen.insert(monster.pos),
                "seed {} floor {}: duplicate monster at {}",
                world.seed,
                world.floor,
                monster.pos
            );
            assert!(
                world.map.is_walkable(monster.pos),
                "seed {} floor {}: monster on a wall at {}",
                world.seed,
                world.floor,
                monster.pos
            );
            assert_ne!(monster.pos, world.player.pos);
            assert_ne!(
                world.map.get(monster.pos),
                Some(Tile::StairsDown),
                "monster spawned on the stairs"
            );
            assert!(
                monster.pos.chebyshev(world.player.pos) >= SPAWN_MIN_DISTANCE,
                "seed {} floor {}: monster only {} away",
                world.seed,
                world.floor,
                monster.pos.chebyshev(world.player.pos)
            );
            assert_eq!(monster.hp, monster.template.hp);
            assert_eq!(monster.state, AiState::Asleep);
        }
    }

    #[test]
    fn blocked_move_into_wall_keeps_position_and_turn() {
        let mut world = room_world(Point::new(3, 3), Tile::Floor);

        assert!(!world.try_move(1, 1));
        assert_eq!(world.player.pos, Point::new(3, 3));
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn moving_onto_floor_advances_the_turn() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        assert!(world.try_move(1, 0));
        assert_eq!(world.player.pos, Point::new(3, 2));
        assert_eq!(world.turn, 11);
    }

    #[test]
    fn blocked_move_emits_a_blocked_event() {
        let mut world = room_world(Point::new(1, 1), Tile::Floor);
        let events = world.step(Action::Move { dx: -1, dy: 0 });

        assert_eq!(events, vec![Event::Blocked]);
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn moving_out_of_bounds_fails() {
        let mut world = room_world(Point::new(1, 1), Tile::Floor);

        assert!(!world.try_move(-1, 0));
        assert_eq!(world.player.pos, Point::new(1, 1));
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn waiting_advances_the_turn_without_moving() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        world.wait();

        assert_eq!(world.player.pos, Point::new(2, 2));
        assert_eq!(world.turn, 11);
    }

    #[test]
    fn descending_off_stairs_fails() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        assert!(!world.descend());
        assert_eq!(world.floor, 1);
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn descending_on_stairs_generates_the_next_floor() {
        let mut world = room_world(Point::new(2, 2), Tile::StairsDown);
        let old_tiles = world.map.tiles().to_vec();

        assert!(world.descend());

        assert_eq!(world.floor, 2);
        assert_eq!(world.turn, 11);
        assert_ne!(world.map.tiles(), old_tiles);
        assert_eq!(world.map.get(world.player.pos), Some(Tile::Floor));
        assert!(world.map.is_visible(world.player.pos));
    }

    #[test]
    fn a_new_world_is_seeded_and_has_fov() {
        let world = World::new(123);

        assert_eq!(world.seed, 123);
        assert_eq!(world.floor, 1);
        assert_eq!(world.turn, 0);
        assert_eq!(world.kills, 0);
        assert_eq!(world.player.hp, PLAYER_MAX_HP);
        assert_eq!(world.map.get(world.player.pos), Some(Tile::Floor));
        assert!(world.map.is_visible(world.player.pos));
    }

    #[test]
    fn bumping_into_a_monster_attacks_without_moving() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let mut rat = Monster::new(template("rat"), Point::new(3, 2));
        rat.hp = 20;
        world.monsters.push(rat);

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        assert_eq!(world.player.pos, Point::new(2, 2));
        assert_eq!(world.turn, 1);
        assert!(world.monsters[0].hp < 20);

        let hit = events
            .iter()
            .find(|event| matches!(event, Event::PlayerHit { .. }))
            .expect("player attack event");

        match hit {
            Event::PlayerHit {
                monster, damage, ..
            } => {
                assert_eq!(*monster, "Szczur");
                assert!(*damage >= 1 && *damage <= 20);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn killing_a_monster_removes_it_and_awards_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let mut rat = Monster::new(template("rat"), Point::new(3, 2));
        rat.hp = 1;
        world.monsters.push(rat);

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        assert!(world.monsters.is_empty());
        assert_eq!(world.kills, 1);
        assert_eq!(world.xp, template("rat").xp);
        assert!(events.iter().any(
            |event| matches!(event, Event::MonsterKilled { monster } if *monster == "Szczur")
        ));
    }

    #[test]
    fn adjacent_monsters_attack_the_player() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world
            .monsters
            .push(Monster::new(template("skeleton"), Point::new(3, 2)));

        let events = world.step(Action::Wait);

        assert!(world.player.hp < PLAYER_MAX_HP);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::MonsterHit { damage, .. } if *damage >= 1))
        );
    }

    #[test]
    fn player_death_ends_the_run_and_freezes_turns() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.hp = 1;
        world
            .monsters
            .push(Monster::new(template("cultist"), Point::new(3, 2)));

        let events = world.step(Action::Wait);

        assert_eq!(world.state, GameState::Dead { killer: "Kultysta" });
        assert!(
            events.iter().any(
                |event| matches!(event, Event::PlayerDied { killer } if *killer == "Kultysta")
            )
        );

        let turn = world.turn;
        let after = world.step(Action::Wait);

        assert!(after.is_empty());
        assert_eq!(world.turn, turn);
        assert!(world.is_dead());
    }

    #[test]
    fn spawning_is_deterministic_per_seed_and_floor() {
        let first = World::new(77);
        let second = World::new(77);

        assert_eq!(first.monsters.len(), second.monsters.len());

        for (a, b) in first.monsters.iter().zip(&second.monsters) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.template.id, b.template.id);
        }
    }

    #[test]
    fn floor_one_spawns_only_rats_and_skeletons() {
        for seed in 0..50 {
            let world = World::new(seed);

            assert_valid_spawn(&world);

            for monster in &world.monsters {
                assert!(
                    matches!(monster.template.id.as_str(), "rat" | "skeleton"),
                    "seed {seed}: unexpected floor-one monster `{}`",
                    monster.template.id
                );
            }
        }
    }

    #[test]
    fn deeper_floors_use_the_whole_catalogue() {
        let mut world = World::new(5);

        world.load_floor(2);

        // With seven spawns on floor two, at least one non-floor-one species
        // appears for every seed used in this test.
        assert!(
            world
                .monsters
                .iter()
                .any(|monster| !matches!(monster.template.id.as_str(), "rat" | "skeleton"))
        );
        assert_valid_spawn(&world);
    }

    #[test]
    fn descending_replaces_monsters_and_advances_the_floor() {
        let mut world = World::new(31);
        let stairs = (0..i32::from(world.map.height()))
            .flat_map(|y| (0..i32::from(world.map.width())).map(move |x| Point::new(x, y)))
            .find(|&point| world.map.get(point) == Some(Tile::StairsDown))
            .expect("floor has stairs");

        world.player.pos = stairs;
        let old_count = world.monsters.len();
        let events = world.step(Action::Descend);

        assert_eq!(world.floor, 2);
        assert_eq!(world.turn, 1);
        assert_ne!(old_count, world.monsters.len());
        assert_eq!(world.monsters.len(), spawn_spec(2));
        assert_eq!(world.monsters.len(), 7);
        assert!(events.contains(&Event::Descended { floor: 2 }));
        assert_valid_spawn(&world);
    }

    #[test]
    fn thousand_seeds_spawn_valid_monsters_on_three_floors() {
        for seed in 0..1000 {
            let mut world = World::new(seed);

            assert_valid_spawn(&world);

            for floor in 2..=3 {
                world.load_floor(floor);
                assert_valid_spawn(&world);
            }
        }
    }
}
