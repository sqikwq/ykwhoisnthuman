//! Monster behaviour.
//!
//! Every monster takes exactly one [`Decision`] per player turn. Decisions are
//! computed from immutable world data ([`AiContext`]) plus the combat RNG; the
//! caller applies them, which keeps movement-order rules explicit in
//! [`World::step`](crate::sim::world::World::step).

use pathfinding::prelude::astar;

use crate::sim::entity::{AiState, Monster};
use crate::sim::map::{FOV_RADIUS, Map, visible_tiles_into};
use crate::sim::point::Point;
use crate::sim::rng::GameRng;

/// Chebyshev distance at which a monster can attack instead of moving.
const ATTACK_RANGE: i32 = 1;
/// Maximum distance at which a wounded monster reacts to the player.
const FLEE_RANGE: i32 = 2;
/// Integer cost of an orthogonal step (1.0 scaled by ten).
const STEP_COST: u32 = 10;
/// Integer cost of a diagonal step (≈1.41 scaled by ten).
const DIAGONAL_COST: u32 = 14;
/// Chance to take a random step while patrolling, in percent.
const PATROL_STEP_PERCENT: u8 = 50;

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

/// What a monster does this turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Hold position.
    Stay,
    /// Step onto the given tile (already checked as walkable and unoccupied).
    Move(Point),
    /// Strike the player.
    Attack,
}

/// Immutable world data a monster bases its decision on.
pub struct AiContext<'a> {
    /// Current floor tiles.
    pub map: &'a Map,
    /// Current player position.
    pub player: Point,
    /// Positions of every other living monster.
    pub occupied: &'a [Point],
    /// Whether the player made noise this turn.
    pub heard_noise: bool,
}

/// Decides one action for `monster`.
///
/// `monster` is mutated only for its AI state and last-known target; the
/// position is changed by the caller. `visibility` is caller-owned scratch
/// storage with one slot per map tile; reusing it avoids allocating a fresh FOV
/// buffer for every monster and every turn.
pub fn decide(
    monster: &mut Monster,
    ctx: &AiContext<'_>,
    rng: &mut GameRng,
    visibility: &mut [bool],
) -> Decision {
    let distance = monster.pos.chebyshev(ctx.player);
    let sees_player = can_see(monster.pos, ctx.player, ctx.map, visibility);

    // A wounded monster with the player close by flees for the rest of its
    // life; state never leaves `Flee` once entered.
    if monster.state != AiState::Flee
        && monster.template.flee_hp_percent > 0
        && monster.hp * 100 <= monster.template.hp * monster.template.flee_hp_percent as i32
        && distance <= FLEE_RANGE
    {
        monster.state = AiState::Flee;
    }

    match monster.state {
        AiState::Asleep => {
            if sees_player {
                monster.state = AiState::Chase;
                monster.target = Some(ctx.player);
            } else if ctx.heard_noise && distance <= monster.template.noise_radius as i32 {
                monster.state = AiState::Investigate;
                monster.target = Some(ctx.player);
            } else {
                return Decision::Stay;
            }
        }
        AiState::Patrol => {
            if sees_player {
                monster.state = AiState::Chase;
                monster.target = Some(ctx.player);
            } else if rng.chance(PATROL_STEP_PERCENT) {
                return random_step(monster.pos, ctx, rng);
            } else {
                return Decision::Stay;
            }
        }
        AiState::Chase | AiState::Investigate | AiState::Flee => {}
    }

    if monster.state == AiState::Flee {
        return flee(monster, ctx, distance);
    }

    if sees_player {
        monster.state = AiState::Chase;
        monster.target = Some(ctx.player);
    }

    if distance <= ATTACK_RANGE {
        return Decision::Attack;
    }

    let Some(target) = monster.target else {
        monster.state = AiState::Patrol;
        return Decision::Stay;
    };

    if monster.pos == target {
        // Reached the remembered position without spotting the player.
        monster.state = AiState::Patrol;
        monster.target = None;
        return Decision::Stay;
    }

    match step_towards(monster.pos, target, ctx) {
        Some(step) => Decision::Move(step),
        None => random_step(monster.pos, ctx, rng),
    }
}

/// Runs away from the player, or attacks when cornered.
fn flee(monster: &Monster, ctx: &AiContext<'_>, distance: i32) -> Decision {
    let best = free_neighbours(monster.pos, ctx)
        .into_iter()
        .filter(|point| point.chebyshev(ctx.player) > distance)
        .max_by_key(|point| (point.chebyshev(ctx.player), point.y, point.x));

    if let Some(point) = best {
        return Decision::Move(point);
    }

    if distance <= ATTACK_RANGE {
        return Decision::Attack;
    }

    Decision::Stay
}

/// Returns `true` when `from` has line of sight to `to` within the FOV radius.
fn can_see(from: Point, to: Point, map: &Map, visibility: &mut [bool]) -> bool {
    if !map.in_bounds(to) {
        return false;
    }

    visible_tiles_into(map, from, FOV_RADIUS, visibility);
    let index = to.y as usize * usize::from(map.width()) + to.x as usize;
    visibility.get(index).copied().unwrap_or(false)
}

/// Walks one step along an A* path towards `target`.
///
/// When the target is the player's current tile, the path is routed to a free
/// tile adjacent to the player instead, because monsters never step onto the
/// player. Returns `None` when no path exists.
fn step_towards(from: Point, target: Point, ctx: &AiContext<'_>) -> Option<Point> {
    let goal = if target == ctx.player {
        adjacent_goal(from, ctx)?
    } else {
        target
    };

    let (path, _) = astar(
        &from,
        |point: &Point| {
            // A lazy iterator keeps A* from allocating a `Vec` per expanded
            // node; the successor set is only eight directions.
            let current = *point;
            DIRECTIONS.iter().filter_map(move |&(dx, dy)| {
                let neighbour = current.offset(dx, dy);
                is_free(neighbour, ctx).then_some((neighbour, step_cost(current, neighbour)))
            })
        },
        |point| heuristic(*point, goal),
        |point| *point == goal,
    )?;

    path.get(1).copied()
}

/// Picks the free tile next to the player that is closest to `from`.
fn adjacent_goal(from: Point, ctx: &AiContext<'_>) -> Option<Point> {
    DIRECTIONS
        .iter()
        .map(|&(dx, dy)| ctx.player.offset(dx, dy))
        .filter(|point| is_free(*point, ctx))
        .min_by_key(|point| (point.chebyshev(from), point.y, point.x))
}

/// Walkable neighbours that are neither the player nor another monster.
fn free_neighbours(point: Point, ctx: &AiContext<'_>) -> Vec<Point> {
    DIRECTIONS
        .iter()
        .map(|&(dx, dy)| point.offset(dx, dy))
        .filter(|candidate| is_free(*candidate, ctx))
        .collect()
}

fn is_free(point: Point, ctx: &AiContext<'_>) -> bool {
    point != ctx.player && ctx.map.is_walkable(point) && !ctx.occupied.contains(&point)
}

fn random_step(from: Point, ctx: &AiContext<'_>, rng: &mut GameRng) -> Decision {
    let options = free_neighbours(from, ctx);

    if options.is_empty() {
        return Decision::Stay;
    }

    Decision::Move(*rng.pick(&options))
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
    use crate::sim::map::Tile;

    fn template(id: &str) -> &'static crate::content::MonsterTemplate {
        crate::content::monsters()
            .monsters
            .iter()
            .find(|monster| monster.id == id)
            .expect("template exists")
    }

    /// A 15×15 room with solid walls and one pillar at `(7, 7)`.
    fn room() -> Map {
        let mut map = Map::new(15, 15, Tile::Wall);

        for y in 1..14 {
            for x in 1..14 {
                map.set(Point::new(x, y), Tile::Floor);
            }
        }

        map.set(Point::new(7, 7), Tile::Wall);
        map
    }

    fn decide_with(monster: &mut Monster, ctx: &AiContext<'_>, rng: &mut GameRng) -> Decision {
        let mut visibility =
            vec![false; usize::from(ctx.map.width()) * usize::from(ctx.map.height())];
        decide(monster, ctx, rng, &mut visibility)
    }

    fn context<'a>(map: &'a Map, player: Point, occupied: &'a [Point]) -> AiContext<'a> {
        AiContext {
            map,
            player,
            occupied,
            heard_noise: false,
        }
    }

    #[test]
    fn chasing_monster_closes_the_distance() {
        let map = room();
        let player = Point::new(2, 2);
        let mut monster = Monster::new(template("ghoul"), Point::new(12, 12));
        monster.state = AiState::Chase;
        monster.target = Some(player);
        let ctx = context(&map, player, &[]);
        let mut rng = GameRng::new(5);

        let mut distance = monster.pos.chebyshev(player);
        let mut previous = monster.pos;

        for _ in 0..12 {
            match decide_with(&mut monster, &ctx, &mut rng) {
                Decision::Move(next) => {
                    assert!(map.is_walkable(next), "monster stepped into a wall");
                    assert_ne!(next, player, "monster stepped onto the player");
                    assert_ne!(next, previous);
                    monster.pos = next;
                }
                Decision::Attack => return,
                Decision::Stay => panic!("chasing monster should move"),
            }
            previous = monster.pos;

            let now = monster.pos.chebyshev(player);
            assert!(now <= distance, "distance grew from {distance} to {now}");
            distance = now;
        }

        assert!(
            distance <= 2,
            "monster did not approach: distance {distance}"
        );
    }

    #[test]
    fn noise_wakes_monsters_inside_the_radius_only() {
        let mut map = room();

        // A solid wall between the player and both monsters blocks sight.
        for y in 1..14 {
            map.set(Point::new(4, y), Tile::Wall);
        }

        let player = Point::new(2, 3);
        let mut listener = Monster::new(template("cultist"), Point::new(6, 3));
        let mut deaf = Monster::new(template("cultist"), Point::new(6, 9));
        let noisy = AiContext {
            map: &map,
            player,
            occupied: &[],
            heard_noise: true,
        };

        let mut visibility = vec![false; usize::from(map.width()) * usize::from(map.height())];
        assert!(!can_see(listener.pos, player, &map, &mut visibility));
        assert_eq!(listener.pos.chebyshev(player), 4);

        let decision = decide_with(&mut listener, &noisy, &mut GameRng::new(1));

        assert_eq!(listener.state, AiState::Investigate);
        assert_eq!(listener.target, Some(player));
        assert!(matches!(decision, Decision::Move(_)));

        // Six tiles away is outside the cultist's noise radius of four.
        assert_eq!(deaf.pos.chebyshev(player), 6);
        assert_eq!(
            decide_with(&mut deaf, &noisy, &mut GameRng::new(1)),
            Decision::Stay
        );
        assert_eq!(deaf.state, AiState::Asleep);
    }

    #[test]
    fn wounded_monster_flees_or_attacks_when_cornered() {
        let map = room();
        let player = Point::new(7, 6);
        let mut monster = Monster::new(template("rat"), Point::new(7, 8));
        monster.hp = 1;
        monster.state = AiState::Asleep;
        let ctx = context(&map, player, &[]);
        let mut rng = GameRng::new(2);

        let decision = decide_with(&mut monster, &ctx, &mut rng);

        assert_eq!(monster.state, AiState::Flee);

        match decision {
            Decision::Move(next) => {
                assert!(next.chebyshev(player) >= monster.pos.chebyshev(player));
            }
            Decision::Attack => {}
            Decision::Stay => panic!("wounded monster should react"),
        }

        // In a dead end with the player adjacent, it can only attack.
        let mut cornered = Monster::new(template("rat"), Point::new(1, 1));
        cornered.hp = 1;
        cornered.state = AiState::Flee;
        let corner_ctx = context(&map, Point::new(2, 2), &[]);

        assert_eq!(
            decide_with(&mut cornered, &corner_ctx, &mut GameRng::new(2)),
            Decision::Attack
        );
    }

    #[test]
    fn monsters_never_share_a_tile_when_chasing() {
        let map = room();
        let player = Point::new(2, 2);
        let mut monsters = vec![
            Monster::new(template("skeleton"), Point::new(12, 12)),
            Monster::new(template("skeleton"), Point::new(12, 11)),
        ];

        for monster in &mut monsters {
            monster.state = AiState::Chase;
            monster.target = Some(player);
        }

        let mut rng = GameRng::new(9);

        for _ in 0..10 {
            for index in 0..monsters.len() {
                let occupied: Vec<Point> = monsters
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != index)
                    .map(|(_, monster)| monster.pos)
                    .collect();
                let ctx = AiContext {
                    map: &map,
                    player,
                    occupied: &occupied,
                    heard_noise: false,
                };

                if let Decision::Move(next) = decide_with(&mut monsters[index], &ctx, &mut rng) {
                    assert!(!occupied.contains(&next), "two monsters shared a tile");
                    monsters[index].pos = next;
                }
            }
        }

        for (index, monster) in monsters.iter().enumerate() {
            assert!(
                !monsters[index + 1..]
                    .iter()
                    .any(|other| other.pos == monster.pos),
                "duplicate monster position"
            );
        }
    }

    #[test]
    fn an_asleep_monster_without_inputs_stays_put() {
        let map = room();
        let mut monster = Monster::new(template("ghoul"), Point::new(12, 12));
        let player = Point::new(2, 2);
        let ctx = context(&map, player, &[]);

        assert_eq!(
            decide_with(&mut monster, &ctx, &mut GameRng::new(4)),
            Decision::Stay
        );
        assert_eq!(monster.state, AiState::Asleep);
    }
}
