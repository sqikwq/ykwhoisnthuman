//! Deterministic dungeon generation.
//!
//! Odd floors use BSP rooms, even floors use cellular-automata caves. Both
//! paths end with the same post-processing: a connectivity pass that links
//! every floor component with L-shaped corridors, then validation that the
//! player can reach every walkable tile.
//!
//! Vaults are intentionally absent: they move to M7, where prefabricated
//! content and loot exist to fill them.

use std::collections::VecDeque;

use crate::sim::map::{MAP_HEIGHT, MAP_WIDTH, Map, Tile};
use crate::sim::point::Point;
use crate::sim::rng::GameRng;

/// Golden-ratio constant used to derive independent sub-seeds.
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;
/// Number of generation attempts before falling back to a debug assertion.
const MAX_ATTEMPTS: u32 = 5;
/// Minimum share of walkable tiles, in percent.
const MIN_FLOOR_PERCENT: usize = 25;
/// Minimum Chebyshev distance between the player start and the stairs.
const MIN_START_STAIRS_DISTANCE: i32 = 5;
/// Relaxed start/stairs distance for maps too small for the strict rule.
const RELAXED_START_STAIRS_DISTANCE: i32 = 3;
/// Preferred minimum orthogonally walkable neighbours for the spawn tile.
const PREFERRED_OPEN_NEIGHBOURS: u8 = 3;
/// Relaxed minimum orthogonally walkable neighbours for the spawn tile.
const MIN_OPEN_NEIGHBOURS: u8 = 2;
/// Minimum preferred-open pool size before the spawn rule is relaxed.
const MIN_OPEN_START_POOL: usize = 10;

/// Dimensions of the deterministic fallback room.
const FALLBACK_ROOM_W: i32 = 80;
/// Dimensions of the deterministic fallback room.
const FALLBACK_ROOM_H: i32 = 44;

/// Smallest BSP room width.
const MIN_ROOM_W: i32 = 6;
/// Smallest BSP room height.
const MIN_ROOM_H: i32 = 5;
/// Empty margin kept between a room and its region border.
const MARGIN: i32 = 1;
/// Smallest region that can host a room.
const MIN_REGION_W: i32 = MIN_ROOM_W + 2 * MARGIN;
/// Smallest region that can host a room.
const MIN_REGION_H: i32 = MIN_ROOM_H + 2 * MARGIN;

/// The result of generating one dungeon floor.
pub struct GeneratedFloor {
    /// The generated tile grid.
    pub map: Map,
    /// A guaranteed-walkable starting position.
    pub player_start: Point,
}

/// Generates floor `floor` deterministically from `seed`.
///
/// The floor seed is derived exactly as
/// `seed ^ (floor * 0x9E3779B97F4A7C15)`, and each retry uses
/// `floor_seed ^ (attempt * 0x9E3779B97F4A7C15)`.
///
/// # Panics
///
/// In debug builds, panics if all attempts fail validation. This is considered
/// a programming error; the fallback below keeps release builds usable.
pub fn generate(seed: u64, floor: u32) -> GeneratedFloor {
    let floor_seed = floor_seed(seed, floor);

    for attempt in 0..MAX_ATTEMPTS {
        let attempt_seed = floor_seed ^ u64::from(attempt).wrapping_mul(GOLDEN);

        if let Some(generated) = try_generate(attempt_seed, floor) {
            return generated;
        }
    }

    debug_assert!(
        false,
        "procgen failed to produce a connected floor after {MAX_ATTEMPTS} attempts"
    );

    fallback_floor()
}

/// Derives the deterministic seed for `floor`.
///
/// Shared with monster spawning so that floor content is a pure function of
/// the run seed and the floor number.
pub fn floor_seed(seed: u64, floor: u32) -> u64 {
    seed ^ u64::from(floor).wrapping_mul(GOLDEN)
}

/// Attempts one generation pass, returning `None` when validation fails.
fn try_generate(seed: u64, floor: u32) -> Option<GeneratedFloor> {
    let mut rng = GameRng::new(seed);
    let mut map = Map::new(MAP_WIDTH, MAP_HEIGHT, Tile::Wall);

    if floor % 2 == 1 {
        generate_bsp(&mut map, &mut rng);
    } else {
        generate_caves(&mut map, &mut rng);
    }

    connect_components(&mut map);

    let walkable = collect_walkable(&map);

    if walkable.is_empty() {
        return None;
    }

    let total = usize::from(MAP_WIDTH) * usize::from(MAP_HEIGHT);
    if walkable.len() * 100 < total * MIN_FLOOR_PERCENT {
        return None;
    }

    let player_start = select_start(&walkable, &map, &mut rng)?;

    let stairs = match select_stairs(&walkable, player_start, MIN_START_STAIRS_DISTANCE, &mut rng) {
        Some(stairs) => stairs,
        None => select_stairs(
            &walkable,
            player_start,
            RELAXED_START_STAIRS_DISTANCE,
            &mut rng,
        )?,
    };

    map.set(stairs, Tile::StairsDown);

    if !is_fully_connected(&map, player_start) {
        return None;
    }

    Some(GeneratedFloor { map, player_start })
}

/// Chooses a spawn tile, preferring well-connected open floor.
///
/// Tiles with at least [`PREFERRED_OPEN_NEIGHBOURS`] walkable orthogonal
/// neighbours are used when the pool is large enough; otherwise the threshold
/// relaxes to [`MIN_OPEN_NEIGHBOURS`] so corridors and dead ends are avoided.
fn select_start(walkable: &[Point], map: &Map, rng: &mut GameRng) -> Option<Point> {
    let preferred: Vec<Point> = walkable
        .iter()
        .copied()
        .filter(|&point| walkable_neighbours(map, point) >= PREFERRED_OPEN_NEIGHBOURS)
        .collect();

    let pool = if preferred.len() >= MIN_OPEN_START_POOL {
        preferred
    } else {
        walkable
            .iter()
            .copied()
            .filter(|&point| walkable_neighbours(map, point) >= MIN_OPEN_NEIGHBOURS)
            .collect()
    };

    if pool.is_empty() {
        return None;
    }

    Some(*rng.pick(&pool))
}

/// Picks a stairs tile at least `min_distance` away from `start` (Chebyshev).
fn select_stairs(
    walkable: &[Point],
    start: Point,
    min_distance: i32,
    rng: &mut GameRng,
) -> Option<Point> {
    let pool: Vec<Point> = walkable
        .iter()
        .copied()
        .filter(|&point| point != start && start.chebyshev(point) >= min_distance)
        .collect();

    if pool.is_empty() {
        return None;
    }

    Some(*rng.pick(&pool))
}

/// Counts walkable orthogonal neighbours of `point`.
fn walkable_neighbours(map: &Map, point: Point) -> u8 {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .filter(|&&(dx, dy)| map.is_walkable(point.offset(dx, dy)))
        .count() as u8
}

/// Rectangular BSP region.
#[derive(Clone, Copy)]
struct Region {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Carves BSP rooms down to a random depth of four or five levels.
fn generate_bsp(map: &mut Map, rng: &mut GameRng) {
    let depth = rng.range(4, 6);
    let root = Region {
        x: 0,
        y: 0,
        w: i32::from(MAP_WIDTH),
        h: i32::from(MAP_HEIGHT),
    };

    build_bsp(map, rng, root, depth);
}

fn build_bsp(map: &mut Map, rng: &mut GameRng, region: Region, depth: i32) {
    let can_split_vertical = region.w >= 2 * MIN_REGION_W;
    let can_split_horizontal = region.h >= 2 * MIN_REGION_H;

    if depth <= 0 || (!can_split_vertical && !can_split_horizontal) {
        carve_room(map, rng, region);
        return;
    }

    let split_vertical = match (can_split_vertical, can_split_horizontal) {
        (true, true) => {
            if region.w > region.h {
                rng.chance(70)
            } else if region.h > region.w {
                rng.chance(30)
            } else {
                rng.chance(50)
            }
        }
        (true, false) => true,
        _ => false,
    };

    if split_vertical {
        let split = rng.range(MIN_REGION_W, region.w - MIN_REGION_W + 1);
        build_bsp(
            map,
            rng,
            Region {
                x: region.x,
                y: region.y,
                w: split,
                h: region.h,
            },
            depth - 1,
        );
        build_bsp(
            map,
            rng,
            Region {
                x: region.x + split,
                y: region.y,
                w: region.w - split,
                h: region.h,
            },
            depth - 1,
        );
    } else {
        let split = rng.range(MIN_REGION_H, region.h - MIN_REGION_H + 1);
        build_bsp(
            map,
            rng,
            Region {
                x: region.x,
                y: region.y,
                w: region.w,
                h: split,
            },
            depth - 1,
        );
        build_bsp(
            map,
            rng,
            Region {
                x: region.x,
                y: region.y + split,
                w: region.w,
                h: region.h - split,
            },
            depth - 1,
        );
    }
}

/// Carves one room inside `region`, biased towards larger rooms so that the
/// 25% floor minimum is comfortably exceeded.
fn carve_room(map: &mut Map, rng: &mut GameRng, region: Region) {
    let max_w = region.w - 2 * MARGIN;
    let max_h = region.h - 2 * MARGIN;
    let min_w = (max_w * 2 / 3).clamp(MIN_ROOM_W, max_w);
    let min_h = (max_h * 2 / 3).clamp(MIN_ROOM_H, max_h);

    let w = rng.range(min_w, max_w + 1);
    let h = rng.range(min_h, max_h + 1);
    let x = region.x + MARGIN + rng.range(0, max_w - w + 1);
    let y = region.y + MARGIN + rng.range(0, max_h - h + 1);

    for py in y..y + h {
        for px in x..x + w {
            map.set(Point::new(px, py), Tile::Floor);
        }
    }
}

/// Carves a cellular-automata cave.
fn generate_caves(map: &mut Map, rng: &mut GameRng) {
    let width = usize::from(map.width());
    let height = usize::from(map.height());
    let total = width * height;
    let wall_chance = rng.range(45, 56) as u8;
    let mut tiles = vec![Tile::Wall; total];

    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let tile = if rng.chance(wall_chance) {
                Tile::Wall
            } else {
                Tile::Floor
            };
            tiles[y * width + x] = tile;
        }
    }

    let iterations = rng.range(4, 6);

    for _ in 0..iterations {
        tiles = smooth_caves(&tiles, width, height);
    }

    map.copy_tiles_from(&tiles);
}

/// Applies the classic 4-5 rule for one CA step on a flat tile buffer.
///
/// The border is left as [`Tile::Wall`] in the returned buffer.
fn smooth_caves(tiles: &[Tile], width: usize, height: usize) -> Vec<Tile> {
    let mut next = vec![Tile::Wall; tiles.len()];

    for y in 1..height - 1 {
        let mut index = y * width + 1;

        for x in 1..width - 1 {
            let mut walls = 0u8;

            for neighbour_y in y - 1..=y + 1 {
                let row = neighbour_y * width;

                for neighbour_x in x - 1..=x + 1 {
                    if neighbour_x == x && neighbour_y == y {
                        continue;
                    }

                    if tiles[row + neighbour_x].blocks_light() {
                        walls += 1;
                    }
                }
            }

            next[index] = if walls >= 5 { Tile::Wall } else { Tile::Floor };
            index += 1;
        }
    }

    next
}

/// Four-way neighbour indices, with [`usize::MAX`] for out-of-bounds slots.
fn neighbour_indices(index: usize, width: usize, total: usize) -> [usize; 4] {
    let x = index % width;
    let mut neighbours = [usize::MAX; 4];

    if x > 0 {
        neighbours[0] = index - 1;
    }
    if x + 1 < width {
        neighbours[1] = index + 1;
    }
    if index >= width {
        neighbours[2] = index - width;
    }
    if index + width < total {
        neighbours[3] = index + width;
    }

    neighbours
}

/// Links all disconnected floor components so the floor is fully traversable.
///
/// A single BFS grows outwards from the first component over the whole grid.
/// Whenever it touches a floor of another component, it carves the BFS path
/// back to the connected region. The pass is O(map area) and uses flat index
/// buffers to stay fast in debug builds.
fn connect_components(map: &mut Map) {
    let width = usize::from(map.width());
    let total = usize::from(map.width()) * usize::from(map.height());
    let mut tiles = map.tiles().to_vec();
    let (component_of, component_count) = label_components(&tiles, width, total);

    if component_count <= 1 {
        return;
    }

    let mut connected = vec![false; component_count];
    connected[0] = true;
    let mut remaining = component_count - 1;

    let mut visited = vec![false; total];
    let mut parent = vec![usize::MAX; total];
    let mut queue = VecDeque::new();

    for index in 0..total {
        if component_of[index] == 0 {
            visited[index] = true;
            queue.push_back(index);
        }
    }

    while remaining > 0 {
        let Some(current) = queue.pop_front() else {
            break;
        };

        for neighbour in neighbour_indices(current, width, total) {
            if neighbour == usize::MAX || visited[neighbour] {
                continue;
            }

            visited[neighbour] = true;
            parent[neighbour] = current;

            let component = component_of[neighbour];

            if component != usize::MAX && !connected[component] {
                connected[component] = true;
                remaining -= 1;

                let mut path = neighbour;
                loop {
                    if tiles[path] == Tile::Wall {
                        tiles[path] = Tile::Floor;
                    }

                    let previous = parent[path];
                    if previous == usize::MAX {
                        break;
                    }
                    path = previous;
                }
            }

            queue.push_back(neighbour);
        }
    }

    map.copy_tiles_from(&tiles);
}

/// Labels every walkable connected component in one pass.
fn label_components(tiles: &[Tile], width: usize, total: usize) -> (Vec<usize>, usize) {
    let mut component_of = vec![usize::MAX; total];
    let mut stack = Vec::new();
    let mut count = 0;

    for start in 0..total {
        if !tiles[start].is_walkable() || component_of[start] != usize::MAX {
            continue;
        }

        let id = count;
        count += 1;
        component_of[start] = id;
        stack.push(start);

        while let Some(current) = stack.pop() {
            for neighbour in neighbour_indices(current, width, total) {
                if neighbour == usize::MAX
                    || component_of[neighbour] != usize::MAX
                    || !tiles[neighbour].is_walkable()
                {
                    continue;
                }

                component_of[neighbour] = id;
                stack.push(neighbour);
            }
        }
    }

    (component_of, count)
}

fn collect_walkable(map: &Map) -> Vec<Point> {
    let width = usize::from(map.width());

    map.tiles()
        .iter()
        .enumerate()
        .filter(|(_, tile)| tile.is_walkable())
        .map(|(index, _)| point_from_index(index, width))
        .collect()
}

/// Returns `true` when every walkable tile is reachable from `start`.
pub(crate) fn is_fully_connected(map: &Map, start: Point) -> bool {
    if !map.is_walkable(start) {
        return false;
    }

    let width = usize::from(map.width());
    let total = usize::from(map.width()) * usize::from(map.height());
    let tiles = map.tiles();
    let total_walkable = tiles.iter().filter(|tile| tile.is_walkable()).count();

    let mut visited = vec![false; total];
    let mut stack = Vec::new();
    let start_index = start.y as usize * width + start.x as usize;
    visited[start_index] = true;
    stack.push(start_index);
    let mut reachable = 0;

    while let Some(current) = stack.pop() {
        reachable += 1;

        for neighbour in neighbour_indices(current, width, total) {
            if neighbour == usize::MAX || visited[neighbour] || !tiles[neighbour].is_walkable() {
                continue;
            }

            visited[neighbour] = true;
            stack.push(neighbour);
        }
    }

    reachable == total_walkable
}

fn point_from_index(index: usize, width: usize) -> Point {
    Point::new((index % width) as i32, (index / width) as i32)
}

/// A deterministic, fully valid open room used only if every regular attempt
/// fails. It keeps the center spawn, exceeds the 25% floor minimum, and places
/// the stairs exactly at the required distance.
fn fallback_floor() -> GeneratedFloor {
    let mut map = Map::new(MAP_WIDTH, MAP_HEIGHT, Tile::Wall);

    let center = Point::new(i32::from(MAP_WIDTH) / 2, i32::from(MAP_HEIGHT) / 2);
    let origin = Point::new(
        center.x - FALLBACK_ROOM_W / 2,
        center.y - FALLBACK_ROOM_H / 2,
    );

    for y in origin.y..origin.y + FALLBACK_ROOM_H {
        for x in origin.x..origin.x + FALLBACK_ROOM_W {
            map.set(Point::new(x, y), Tile::Floor);
        }
    }

    let player_start = center;
    map.set(
        Point::new(center.x + MIN_START_STAIRS_DISTANCE, center.y),
        Tile::StairsDown,
    );

    GeneratedFloor { map, player_start }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reachable_count(map: &Map, start: Point) -> usize {
        let width = usize::from(map.width());
        let total = usize::from(map.width()) * usize::from(map.height());
        let tiles = map.tiles();
        let mut visited = vec![false; total];
        let mut stack = vec![start.y as usize * width + start.x as usize];
        visited[stack[0]] = true;
        let mut count = 0;

        while let Some(current) = stack.pop() {
            count += 1;

            for neighbour in neighbour_indices(current, width, total) {
                if neighbour == usize::MAX || visited[neighbour] || !tiles[neighbour].is_walkable()
                {
                    continue;
                }

                visited[neighbour] = true;
                stack.push(neighbour);
            }
        }

        count
    }

    #[test]
    fn generation_is_deterministic() {
        for floor in 1..=3 {
            let first = generate(9876, floor);
            let second = generate(9876, floor);

            assert_eq!(first.map.tiles(), second.map.tiles());
            assert_eq!(first.player_start, second.player_start);
        }
    }

    #[test]
    fn different_seeds_produce_different_maps() {
        let a = generate(1, 1);
        let b = generate(2, 1);

        assert_ne!(a.map.tiles(), b.map.tiles());
    }

    #[test]
    fn thousand_seeds_are_connected_and_have_one_stairs() {
        for seed in 0..1000u64 {
            for floor in 1..=6 {
                let generated = generate(seed, floor);
                let map = &generated.map;
                let walkable = collect_walkable(map);

                assert!(
                    walkable.len() * 100 >= usize::from(MAP_WIDTH) * usize::from(MAP_HEIGHT) * 25,
                    "seed {seed} floor {floor} has too few walkable tiles"
                );
                assert_eq!(
                    reachable_count(map, generated.player_start),
                    walkable.len(),
                    "seed {seed} floor {floor} is not fully connected"
                );

                let stairs = walkable
                    .iter()
                    .filter(|&&point| map.get(point) == Some(Tile::StairsDown))
                    .count();

                assert_eq!(stairs, 1, "seed {seed} floor {floor} stairs count");
                assert_ne!(
                    map.get(generated.player_start),
                    Some(Tile::StairsDown),
                    "seed {seed} floor {floor} player starts on stairs"
                );
            }
        }
    }

    fn stairs_point(map: &Map) -> Point {
        for y in 0..i32::from(map.height()) {
            for x in 0..i32::from(map.width()) {
                let point = Point::new(x, y);

                if map.get(point) == Some(Tile::StairsDown) {
                    return point;
                }
            }
        }

        panic!("generated floor has no stairs");
    }

    #[test]
    fn thousand_seeds_keep_start_open_and_stairs_far() {
        for seed in 0..1000u64 {
            for floor in 1..=6 {
                let generated = generate(seed, floor);
                let map = &generated.map;
                let stairs = stairs_point(map);

                assert!(
                    generated.player_start.chebyshev(stairs) >= MIN_START_STAIRS_DISTANCE,
                    "seed {seed} floor {floor}: start {} is too close to stairs {stairs}",
                    generated.player_start
                );
                assert!(
                    walkable_neighbours(map, generated.player_start) >= MIN_OPEN_NEIGHBOURS,
                    "seed {seed} floor {floor}: start {} is a dead end",
                    generated.player_start
                );
            }
        }
    }

    #[test]
    fn fallback_floor_satisfies_all_generation_rules() {
        let generated = fallback_floor();
        let map = &generated.map;
        let walkable = collect_walkable(map);
        let total = usize::from(MAP_WIDTH) * usize::from(MAP_HEIGHT);

        assert!(walkable.len() * 100 >= total * MIN_FLOOR_PERCENT);
        assert!(is_fully_connected(map, generated.player_start));
        assert_eq!(map.get(generated.player_start), Some(Tile::Floor));
        assert!(walkable_neighbours(map, generated.player_start) >= MIN_OPEN_NEIGHBOURS);

        let stairs = stairs_point(map);
        assert_eq!(
            walkable
                .iter()
                .filter(|&&point| map.get(point) == Some(Tile::StairsDown))
                .count(),
            1
        );
        assert!(generated.player_start.chebyshev(stairs) >= MIN_START_STAIRS_DISTANCE);
    }
}
