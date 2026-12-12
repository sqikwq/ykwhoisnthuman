//! Deterministic headless bot used by the balance sweeps.
//!
//! Test-only: [`crate::sim`] gates this module behind `#[cfg(test)]`, so it
//! never ships in the binary. The bot drives [`World::step`] with simple greedy
//! choices, which lets a sweep measure balance without a terminal or a human.

use std::collections::HashSet;

use pathfinding::prelude::astar;

use crate::sim::action::Action;
use crate::sim::entity::Monster;
use crate::sim::event::Event;
use crate::sim::map::{Map, Tile};
use crate::sim::point::Point;
use crate::sim::world::{Cause, GameState, World};

/// Turn budget for a single floor before the bot gives up.
pub const FLOOR_TURN_LIMIT: u64 = 2000;
/// Turn budget for a whole bot run.
pub const TOTAL_TURN_LIMIT: u64 = 30000;
/// Floor the balance sweep aims for.
pub const SWEEP_TARGET_FLOOR: u32 = 10;

/// The eight neighbouring directions, orthogonals first for stable tie-breaks.
const DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];
/// Integer cost of an orthogonal step (1.0 scaled by ten).
const STEP_COST: u32 = 10;
/// Integer cost of a diagonal step (≈1.41 scaled by ten).
const DIAGONAL_COST: u32 = 14;

/// Why a bot run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotEnd {
    /// Reached the target floor alive.
    ReachedTarget,
    /// A monster or a status ended the run.
    Died,
    /// Spent [`FLOOR_TURN_LIMIT`] turns on a single floor.
    FloorLimit,
    /// Spent [`TOTAL_TURN_LIMIT`] turns on the whole run.
    TotalLimit,
}

/// Result of one headless run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotOutcome {
    /// Floor the run ended on.
    pub floor: u32,
    /// Turns spent by the whole run.
    pub turns: u64,
    /// Whether the hero was still alive when the run stopped.
    pub alive: bool,
    /// Death cause, when the run ended in death.
    pub cause: Option<Cause>,
    /// Why the bot stopped.
    pub end: BotEnd,
    /// How many times the doom clock announced itself during the run.
    pub doom_started: u32,
    /// How many monsters the doom clock summoned during the run.
    pub doom_spawns: u32,
}

impl BotOutcome {
    /// Stable label for death-cause histograms in the sweep output.
    pub fn cause_label(&self) -> String {
        match self.cause {
            Some(Cause::Monster(name)) => format!("monster:{name}"),
            Some(Cause::Status(kind)) => format!("status:{}", kind.id()),
            None => "none".to_owned(),
        }
    }
}

/// Runs the bot from floor one on `seed` until it reaches `target_floor`.
pub fn run(seed: u64, target_floor: u32) -> BotOutcome {
    run_world(World::new(seed), target_floor)
}

/// Runs the bot on an existing world, which keeps tests able to stage one.
fn run_world(mut world: World, target_floor: u32) -> BotOutcome {
    let mut agent = Agent::new();
    let start_turn = world.turn;
    let mut floor_start = world.turn;
    let mut doom_started = 0;
    let mut doom_spawns = 0;

    loop {
        if world.is_dead() {
            return outcome(&world, start_turn, BotEnd::Died, doom_started, doom_spawns);
        }

        if world.floor >= target_floor {
            return outcome(
                &world,
                start_turn,
                BotEnd::ReachedTarget,
                doom_started,
                doom_spawns,
            );
        }

        if world.turn.saturating_sub(start_turn) >= TOTAL_TURN_LIMIT {
            return outcome(
                &world,
                start_turn,
                BotEnd::TotalLimit,
                doom_started,
                doom_spawns,
            );
        }

        if world.turn.saturating_sub(floor_start) >= FLOOR_TURN_LIMIT {
            return outcome(
                &world,
                start_turn,
                BotEnd::FloorLimit,
                doom_started,
                doom_spawns,
            );
        }

        let floor = world.floor;

        for event in world.step(agent.next_action(&world)) {
            match event {
                Event::DoomStarted => doom_started += 1,
                Event::DoomSpawn { .. } => doom_spawns += 1,
                _ => {}
            }
        }

        if world.floor != floor {
            floor_start = world.turn;
        }
    }
}

/// Snapshots the final state into a [`BotOutcome`].
fn outcome(
    world: &World,
    start_turn: u64,
    end: BotEnd,
    doom_started: u32,
    doom_spawns: u32,
) -> BotOutcome {
    let cause = match world.state {
        GameState::Dead { cause } => Some(cause),
        GameState::Playing => None,
    };

    BotOutcome {
        floor: world.floor,
        turns: world.turn.saturating_sub(start_turn),
        alive: !world.is_dead(),
        cause,
        end,
        doom_started,
        doom_spawns,
    }
}

/// Greedy bot state: a cached path that survives between turns.
///
/// Replanning only when the cached path is unusable keeps the sweep cheap while
/// staying fully deterministic: the bot itself never touches any RNG.
struct Agent {
    /// Remaining tiles of the current plan to the stairs, excluding the tile
    /// the player already stands on.
    path: Vec<Point>,
}

impl Agent {
    fn new() -> Self {
        Self { path: Vec::new() }
    }

    /// Picks the next action: attack, descend, or walk towards the stairs.
    fn next_action(&mut self, world: &World) -> Action {
        let player = world.player.pos;

        // Adjacent monsters always come first.
        if let Some(monster) = world
            .monsters
            .iter()
            .find(|monster| player.chebyshev(monster.pos) <= 1)
        {
            return step_action(player, monster.pos);
        }

        if world.on_stairs() {
            self.path.clear();
            return Action::Descend;
        }

        // Follow the cached plan while its next step is still walkable. Attacking
        // does not invalidate the plan, so long fights replan nothing.
        if let Some(&next) = self.path.first() {
            if world.map.is_walkable(next) {
                self.path.remove(0);
                return step_action(player, next);
            }

            self.path.clear();
        }

        let Some(stairs) = find_stairs(&world.map) else {
            return Action::Wait;
        };

        self.path = plan_path(&world.map, player, stairs, &world.monsters, true)
            // A monster can wall off the only corridor; in that case walk at the
            // blocker and let the bump attack clear the way.
            .or_else(|| plan_path(&world.map, player, stairs, &world.monsters, false))
            .map(|mut path| {
                if path.first() == Some(&player) {
                    path.remove(0);
                }
                path
            })
            .unwrap_or_default();

        match self.path.first().copied() {
            Some(next) => {
                self.path.remove(0);
                step_action(player, next)
            }
            None => Action::Wait,
        }
    }
}

/// Turns a target tile into the movement action that heads towards it.
fn step_action(from: Point, to: Point) -> Action {
    Action::Move {
        dx: (to.x - from.x).signum(),
        dy: (to.y - from.y).signum(),
    }
}

/// Finds the downstairs tile, if the floor has one.
fn find_stairs(map: &Map) -> Option<Point> {
    (0..i32::from(map.height()))
        .flat_map(|y| (0..i32::from(map.width())).map(move |x| Point::new(x, y)))
        .find(|&point| map.get(point) == Some(Tile::StairsDown))
}

/// Plans a path from `from` to `goal` around walls, and optionally monsters.
///
/// With `avoid_monsters` set, living monsters block the route; the caller uses
/// a second, unblocked plan when a monster walls off the only corridor. The goal
/// tile always stays reachable, so the bot walks up and attacks a blocker
/// instead of waiting forever.
fn plan_path(
    map: &Map,
    from: Point,
    goal: Point,
    monsters: &[Monster],
    avoid_monsters: bool,
) -> Option<Vec<Point>> {
    let blocked: HashSet<Point> = monsters.iter().map(|monster| monster.pos).collect();
    let occupied = &blocked;

    astar(
        &from,
        |point: &Point| {
            let current = *point;

            // A lazy iterator keeps A* from allocating a `Vec` per node.
            DIRECTIONS.iter().filter_map(move |&(dx, dy)| {
                let neighbour = current.offset(dx, dy);
                let blocked_by_monster =
                    avoid_monsters && neighbour != goal && occupied.contains(&neighbour);
                let free = map.is_walkable(neighbour) && !blocked_by_monster;

                free.then_some((neighbour, step_cost(current, neighbour)))
            })
        },
        |point| heuristic(*point, goal),
        |point| *point == goal,
    )
    .map(|(path, _)| path)
}

const fn step_cost(from: Point, to: Point) -> u32 {
    if from.x == to.x || from.y == to.y {
        STEP_COST
    } else {
        DIAGONAL_COST
    }
}

/// Admissible octile heuristic: `10·(dx+dy) − 6·min(dx,dy)`.
fn heuristic(from: Point, goal: Point) -> u32 {
    let dx = (from.x - goal.x).unsigned_abs();
    let dy = (from.y - goal.y).unsigned_abs();
    let min = dx.min(dy);

    (dx + dy) * STEP_COST - min * 6
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use crate::content;

    #[test]
    fn bot_attacks_an_adjacent_monster() {
        let mut world = World::new(5);
        world.monsters.clear();

        let player = world.player.pos;
        let target = DIRECTIONS
            .iter()
            .map(|&(dx, dy)| player.offset(dx, dy))
            .find(|&point| world.map.is_walkable(point))
            .expect("an open neighbour exists");

        world.monsters.push(Monster::new(
            content::monster("rat").expect("rat exists"),
            target,
        ));

        let action = Agent::new().next_action(&world);

        assert_eq!(action, step_action(player, target));

        // Stepping into the monster attacks it instead of moving.
        let before = world.player.pos;
        world.step(action);

        assert_eq!(world.player.pos, before);

        let damaged = world
            .monsters
            .iter()
            .all(|monster| monster.hp < monster.template.hp);

        assert!(damaged || world.monsters.is_empty());
    }

    #[test]
    fn bot_walks_to_the_stairs_and_descends() {
        let mut world = World::new(3);
        world.monsters.clear();
        world.ground.clear();

        let result = run_world(world, 2);

        assert_eq!(result.end, BotEnd::ReachedTarget);
        assert!(result.alive);
        assert_eq!(result.floor, 2);
        assert!(result.turns > 0);
        assert!(result.turns <= TOTAL_TURN_LIMIT);
    }

    #[test]
    fn balance_sweep_smoke() {
        for seed in 0..100 {
            let result = run(seed, SWEEP_TARGET_FLOOR);

            assert!(
                result.floor >= 1 && result.floor <= SWEEP_TARGET_FLOOR,
                "seed {seed}: ended on floor {}",
                result.floor
            );
            assert!(
                result.turns <= TOTAL_TURN_LIMIT,
                "seed {seed}: ran {} turns",
                result.turns
            );

            match result.end {
                BotEnd::Died => {
                    assert!(!result.alive, "seed {seed}: a dead run reported alive");
                    assert!(result.cause.is_some(), "seed {seed}: death without a cause");
                }
                BotEnd::ReachedTarget => {
                    assert!(result.alive, "seed {seed}: reached the target dead");
                    assert!(result.floor >= SWEEP_TARGET_FLOOR);
                }
                BotEnd::FloorLimit | BotEnd::TotalLimit => {
                    assert!(result.alive, "seed {seed}: a limit stop reported dead");
                }
            }
        }

        // The same seeds always replay the same runs.
        for seed in 0..5 {
            assert_eq!(
                run(seed, SWEEP_TARGET_FLOOR),
                run(seed, SWEEP_TARGET_FLOOR),
                "seed {seed} was not deterministic"
            );
        }
    }

    #[test]
    #[ignore = "1000-seed balance sweep; run with --ignored --nocapture"]
    fn balance_sweep_thousand_seeds() {
        const RUNS: u32 = 1000;

        let mut wins = 0;
        let mut floor_sum = 0u64;
        let mut turn_sum = 0u64;
        let mut doom_started = 0u32;
        let mut doom_spawns = 0u32;
        let mut causes: BTreeMap<String, u32> = BTreeMap::new();

        for seed in 0..u64::from(RUNS) {
            let result = run(seed, SWEEP_TARGET_FLOOR);

            assert!(
                result.turns <= TOTAL_TURN_LIMIT,
                "seed {seed}: ran {} turns",
                result.turns
            );

            if result.end == BotEnd::ReachedTarget {
                wins += 1;
            }

            floor_sum += u64::from(result.floor);
            turn_sum += result.turns;
            doom_started += result.doom_started;
            doom_spawns += result.doom_spawns;
            *causes.entry(result.cause_label()).or_default() += 1;
        }

        let runs = f64::from(RUNS);
        let win_rate = f64::from(wins) / runs;
        let mean_floor = floor_sum as f64 / runs;
        let mean_turns = turn_sum as f64 / runs;

        println!("balance sweep: {RUNS} seeds, target floor {SWEEP_TARGET_FLOOR}");
        println!("win rate: {win_rate:.3} ({wins}/{RUNS})");
        println!("mean floor: {mean_floor:.2}");
        println!("mean turns: {mean_turns:.1}");
        println!("doom: {doom_started} started, {doom_spawns} spawns");
        println!("ends:");

        for (cause, count) in &causes {
            println!("  {cause}: {count}");
        }

        // Gentle regression guards around the numbers recorded in HANDOFF.
        assert!(
            (0.0..=0.6).contains(&win_rate),
            "win rate {win_rate:.3} left 0.0..=0.6"
        );
        assert!(
            (2.0..=9.0).contains(&mean_floor),
            "mean floor {mean_floor:.2} left 2.0..=9.0"
        );
    }
}
