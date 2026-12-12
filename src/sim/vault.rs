//! Prefabricated vault rooms with loot and guards.
//!
//! A vault is a small hand-authored rectangle stamped into an existing floor.
//! Placement uses its own RNG stream, so player actions can never shift the
//! layout, and only considers rectangles made entirely of plain floor: a vault
//! never overwrites walls, items, monsters, the player start, or the stairs.
//!
//! After stamping, the floor is validated with a flood fill. A stamp that
//! disconnects any walkable tile (or leaves anything but exactly one staircase)
//! is reverted in full and the next candidate is tried.

use crate::content::{self, VaultTemplate};
use crate::sim::biome::BiomeId;
use crate::sim::map::{Map, Tile};
use crate::sim::point::Point;
use crate::sim::procgen;
use crate::sim::rng::GameRng;

/// Salt for the independent vault RNG stream.
const VAULT_SEED_SALT: u64 = 0x7A17_5EED_7A17_5EED;
/// Shallowest floor that may host a vault.
const MIN_FLOOR: u32 = 2;
/// Chance of a vault on an eligible floor, in percent.
const CHANCE: u8 = 50;
/// Maximum candidate rectangles tried before giving up.
const MAX_ATTEMPTS: usize = 24;
/// Minimum Chebyshev clearance between a vault and the start or the stairs.
const CLEARANCE: i32 = 3;
/// Required map margin around a stamped vault.
const MARGIN: i32 = 1;

/// Loot and guard tiles produced by a placed vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultPlacement {
    /// Stable id of the chosen vault template.
    pub id: String,
    /// Every tile covered by the stamped rectangle, walls included.
    pub tiles: Vec<Point>,
    /// Tiles where the layout's `$` cells landed.
    pub loot: Vec<Point>,
    /// Tiles where the layout's `g` cells landed.
    pub guards: Vec<Point>,
}

/// Rolls for and stamps at most one vault on `floor`.
///
/// Returns `None` on floors below [`MIN_FLOOR`], when the chance roll fails,
/// when the biome has no vault eligible for this floor, or when no candidate
/// rectangle keeps the floor connected. On `None` the map is left untouched.
pub fn place_vault(
    seed: u64,
    floor: u32,
    biome: BiomeId,
    map: &mut Map,
    player: Point,
    stairs: Point,
) -> Option<VaultPlacement> {
    if floor < MIN_FLOOR {
        return None;
    }

    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ VAULT_SEED_SALT);

    if !rng.chance(CHANCE) {
        return None;
    }

    let template = pick_template(&mut rng, floor, biome)?;
    let first_row = template.layout.first()?;

    let width = first_row.len() as i32;
    let height = template.layout.len() as i32;
    let map_width = i32::from(map.width());
    let map_height = i32::from(map.height());

    if width + 2 * MARGIN > map_width || height + 2 * MARGIN > map_height {
        return None;
    }

    let prefix = floor_prefix(map);
    let stride = usize::from(map.width()) + 1;
    let mut candidates = Vec::new();

    for y in MARGIN..=map_height - height - MARGIN {
        for x in MARGIN..=map_width - width - MARGIN {
            let origin = Point::new(x, y);

            // Every cell of the rectangle must currently be plain floor.
            if floor_in_rect(&prefix, stride, origin, width, height) != width * height {
                continue;
            }

            if rect_clearance(player, origin, width, height) < CLEARANCE
                || rect_clearance(stairs, origin, width, height) < CLEARANCE
            {
                continue;
            }

            let Some(outside) = opening_outside(template, origin) else {
                continue;
            };

            // The tile the vault opens onto must belong to the rest of the map.
            if map.get(outside) != Some(Tile::Floor) {
                continue;
            }

            candidates.push(origin);
        }
    }

    for _ in 0..MAX_ATTEMPTS {
        if candidates.is_empty() {
            break;
        }

        let index = rng.range(0, candidates.len() as i32) as usize;
        let origin = candidates.swap_remove(index);

        if let Some(placement) = try_stamp(map, template, origin, player) {
            return Some(placement);
        }
    }

    None
}

/// Stamps `template` at `origin`, reverting every change when the result is
/// not a single connected floor with exactly one staircase.
fn try_stamp(
    map: &mut Map,
    template: &VaultTemplate,
    origin: Point,
    player: Point,
) -> Option<VaultPlacement> {
    let original = map.tiles().to_vec();
    let placement = stamp(map, template, origin);

    let stairs = map
        .tiles()
        .iter()
        .filter(|tile| **tile == Tile::StairsDown)
        .count();

    if stairs == 1 && procgen::is_fully_connected(map, player) {
        Some(placement)
    } else {
        map.copy_tiles_from(&original);
        None
    }
}

/// Writes the layout into the map and collects its loot and guard tiles.
fn stamp(map: &mut Map, template: &VaultTemplate, origin: Point) -> VaultPlacement {
    let mut tiles = Vec::new();
    let mut loot = Vec::new();
    let mut guards = Vec::new();

    for (y, row) in template.layout.iter().enumerate() {
        for (x, tile) in row.chars().enumerate() {
            let point = origin.offset(x as i32, y as i32);
            tiles.push(point);

            match tile {
                '#' => map.set(point, Tile::Wall),
                '$' => {
                    map.set(point, Tile::Floor);
                    loot.push(point);
                }
                'g' => {
                    map.set(point, Tile::Floor);
                    guards.push(point);
                }
                _ => map.set(point, Tile::Floor),
            }
        }
    }

    VaultPlacement {
        id: template.id.clone(),
        tiles,
        loot,
        guards,
    }
}

/// Picks a weighted vault template from the biome's pool eligible for `floor`.
fn pick_template(rng: &mut GameRng, floor: u32, biome: BiomeId) -> Option<&'static VaultTemplate> {
    let pool: Vec<(&'static VaultTemplate, u32)> = content::biome(biome)
        .vaults
        .iter()
        .filter_map(|id| content::vault(id))
        .filter(|vault| vault.min_floor <= floor)
        .map(|vault| (vault, vault.weight))
        .collect();

    let total: u32 = pool.iter().map(|(_, weight)| *weight).sum();

    if total == 0 {
        return pool.first().map(|(vault, _)| *vault);
    }

    let mut roll = rng.range(0, total as i32) as u32;

    for (vault, weight) in &pool {
        if roll < *weight {
            return Some(vault);
        }

        roll -= *weight;
    }

    pool.last().map(|(vault, _)| *vault)
}

/// Returns the map tile just outside the layout's single border opening.
fn opening_outside(template: &VaultTemplate, origin: Point) -> Option<Point> {
    let height = template.layout.len() as i32;
    let width = template.layout.first()?.len() as i32;

    for (y, row) in template.layout.iter().enumerate() {
        for (x, tile) in row.chars().enumerate() {
            if tile != '.' {
                continue;
            }

            let x = x as i32;
            let y = y as i32;
            let border = x == 0 || y == 0 || x == width - 1 || y == height - 1;

            if !border {
                continue;
            }

            let outside = if x == 0 {
                Point::new(origin.x - 1, origin.y + y)
            } else if x == width - 1 {
                Point::new(origin.x + width, origin.y + y)
            } else if y == 0 {
                Point::new(origin.x + x, origin.y - 1)
            } else {
                Point::new(origin.x + x, origin.y + height)
            };

            return Some(outside);
        }
    }

    None
}

/// Chebyshev distance from `point` to the rectangle `origin` + `width`×`height`.
fn rect_clearance(point: Point, origin: Point, width: i32, height: i32) -> i32 {
    let dx = (origin.x - point.x)
        .max(point.x - (origin.x + width - 1))
        .max(0);
    let dy = (origin.y - point.y)
        .max(point.y - (origin.y + height - 1))
        .max(0);

    dx.max(dy)
}

/// Builds a summed-area table counting plain floor tiles per rectangle.
///
/// The table has `(width + 1) * (height + 1)` entries with a zero row and
/// column, so a rectangle query is four lookups and no bounds care.
fn floor_prefix(map: &Map) -> Vec<i32> {
    let width = usize::from(map.width());
    let height = usize::from(map.height());
    let stride = width + 1;
    let mut prefix = vec![0i32; stride * (height + 1)];

    for y in 0..height {
        for x in 0..width {
            let floor = if map.tiles()[y * width + x] == Tile::Floor {
                1
            } else {
                0
            };

            prefix[(y + 1) * stride + x + 1] =
                floor + prefix[y * stride + x + 1] + prefix[(y + 1) * stride + x]
                    - prefix[y * stride + x];
        }
    }

    prefix
}

/// Counts plain floor tiles inside `origin` + `width`×`height` using a table
/// built by [`floor_prefix`].
fn floor_in_rect(prefix: &[i32], stride: usize, origin: Point, width: i32, height: i32) -> i32 {
    let x0 = origin.x as usize;
    let y0 = origin.y as usize;
    let x1 = x0 + width as usize;
    let y1 = y0 + height as usize;

    prefix[y1 * stride + x1] - prefix[y0 * stride + x1] - prefix[y1 * stride + x0]
        + prefix[y0 * stride + x0]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Builds a wall-filled map with the given floor rectangles carved out.
    fn room_map(width: u16, height: u16, rooms: &[(i32, i32, i32, i32)]) -> Map {
        let mut map = Map::new(width, height, Tile::Wall);

        for &(x, y, w, h) in rooms {
            for py in y..y + h {
                for px in x..x + w {
                    map.set(Point::new(px, py), Tile::Floor);
                }
            }
        }

        map
    }

    fn find_stairs(map: &Map) -> Point {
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

    /// A 3×3 room with a single opening on its bottom edge.
    fn small_template() -> VaultTemplate {
        VaultTemplate {
            id: "test_cache".to_owned(),
            name: "Test".to_owned(),
            layout: vec!["###".to_owned(), "#$#".to_owned(), "#.#".to_owned()],
            biomes: vec!["crypts".to_owned()],
            min_floor: 1,
            weight: 1,
        }
    }

    #[test]
    fn floor_prefix_counts_floor_tiles_in_a_rectangle() {
        let map = room_map(10, 10, &[(2, 2, 4, 3)]);
        let prefix = floor_prefix(&map);
        let stride = usize::from(map.width()) + 1;

        assert_eq!(floor_in_rect(&prefix, stride, Point::new(2, 2), 4, 3), 12);
        assert_eq!(floor_in_rect(&prefix, stride, Point::new(1, 1), 3, 3), 4);
        assert_eq!(floor_in_rect(&prefix, stride, Point::new(0, 0), 10, 10), 12);
        assert_eq!(floor_in_rect(&prefix, stride, Point::new(0, 0), 2, 2), 0);
    }

    #[test]
    fn stamp_writes_walls_and_collects_loot() {
        let mut map = room_map(10, 10, &[(2, 2, 5, 5)]);
        let template = small_template();

        let placement = stamp(&mut map, &template, Point::new(2, 2));

        assert_eq!(placement.id, "test_cache");
        assert_eq!(placement.loot, vec![Point::new(3, 3)]);
        assert!(placement.guards.is_empty());
        assert_eq!(map.get(Point::new(2, 2)), Some(Tile::Wall));
        assert_eq!(map.get(Point::new(3, 3)), Some(Tile::Floor));
        assert_eq!(map.get(Point::new(3, 4)), Some(Tile::Floor));
    }

    #[test]
    fn try_stamp_reverts_a_stamp_that_disconnects_the_floor() {
        // A dumbbell: left room, a wide corridor, and a right room with stairs.
        let rooms = [
            (2, 2, 7, 6),  // left room (x2..8, y2..7)
            (9, 3, 6, 5),  // corridor (x9..14, y3..7)
            (15, 3, 6, 5), // right room (x15..20, y3..7)
        ];
        let mut map = room_map(24, 10, &rooms);
        let stairs = Point::new(18, 5);
        map.set(stairs, Tile::StairsDown);
        let before = map.tiles().to_vec();

        // The layout covers the corridor and walls it off from the right room.
        let template = VaultTemplate {
            id: "blocker".to_owned(),
            name: "Blocker".to_owned(),
            layout: vec![
                "######".to_owned(),
                "#....#".to_owned(),
                ".....#".to_owned(),
                "#....#".to_owned(),
                "######".to_owned(),
            ],
            biomes: vec!["crypts".to_owned()],
            min_floor: 1,
            weight: 1,
        };

        let placement = try_stamp(&mut map, &template, Point::new(8, 3), Point::new(5, 5));

        assert!(placement.is_none(), "the stamp must be reverted");
        assert_eq!(
            map.tiles(),
            before.as_slice(),
            "the map must stay unchanged"
        );
    }

    #[test]
    fn try_stamp_keeps_a_connected_vault() {
        let mut map = room_map(12, 12, &[(2, 2, 8, 8)]);
        let player = Point::new(8, 8);
        map.set(Point::new(7, 7), Tile::StairsDown);

        let placement = try_stamp(&mut map, &small_template(), Point::new(3, 3), player)
            .expect("a connected vault is kept");

        assert_eq!(placement.loot, vec![Point::new(4, 4)]);
        assert_eq!(map.get(Point::new(4, 4)), Some(Tile::Floor));
        assert_eq!(map.get(Point::new(3, 3)), Some(Tile::Wall));
        assert!(procgen::is_fully_connected(&map, player));
    }

    #[test]
    fn floor_one_never_places_a_vault() {
        for seed in 0..100 {
            let mut generated = procgen::generate(seed, 1);
            let stairs = find_stairs(&generated.map);
            let before = generated.map.tiles().to_vec();

            let placement = place_vault(
                seed,
                1,
                BiomeId::for_floor(1),
                &mut generated.map,
                generated.player_start,
                stairs,
            );

            assert!(placement.is_none(), "seed {seed}: floor one got a vault");
            assert_eq!(generated.map.tiles(), before.as_slice());
        }
    }

    #[test]
    fn placement_is_deterministic_per_seed_and_floor() {
        for seed in [0, 7, 42, 1234] {
            for floor in 2..=6 {
                let mut first = procgen::generate(seed, floor);
                let mut second = procgen::generate(seed, floor);
                let first_stairs = find_stairs(&first.map);
                let second_stairs = find_stairs(&second.map);
                let biome = BiomeId::for_floor(floor);

                let a = place_vault(
                    seed,
                    floor,
                    biome,
                    &mut first.map,
                    first.player_start,
                    first_stairs,
                );
                let b = place_vault(
                    seed,
                    floor,
                    biome,
                    &mut second.map,
                    second.player_start,
                    second_stairs,
                );

                assert_eq!(a, b, "seed {seed} floor {floor}");
                assert_eq!(first.map.tiles(), second.map.tiles());
            }
        }
    }

    #[test]
    fn some_seeds_have_a_vault_and_some_do_not() {
        let mut with = 0;
        let mut without = 0;

        for seed in 0..100 {
            for floor in 2..=4 {
                let mut generated = procgen::generate(seed, floor);
                let stairs = find_stairs(&generated.map);
                let placement = place_vault(
                    seed,
                    floor,
                    BiomeId::for_floor(floor),
                    &mut generated.map,
                    generated.player_start,
                    stairs,
                );

                match placement {
                    Some(_) => with += 1,
                    None => without += 1,
                }
            }
        }

        assert!(with > 0, "no seed produced a vault");
        assert!(without > 0, "every seed produced a vault");
    }

    #[test]
    fn thousand_seeds_keep_vaulted_floors_valid() {
        for seed in 0..1000 {
            for floor in 1..=6 {
                let mut generated = procgen::generate(seed, floor);
                let stairs = find_stairs(&generated.map);
                let map_height = i32::from(generated.map.height());
                let map_width = i32::from(generated.map.width());
                let placement = place_vault(
                    seed,
                    floor,
                    BiomeId::for_floor(floor),
                    &mut generated.map,
                    generated.player_start,
                    stairs,
                );

                if floor == 1 {
                    assert!(placement.is_none(), "seed {seed}: floor one got a vault");
                }

                let map = &generated.map;
                let stairs_count = map
                    .tiles()
                    .iter()
                    .filter(|tile| **tile == Tile::StairsDown)
                    .count();

                assert_eq!(stairs_count, 1, "seed {seed} floor {floor}");
                assert!(
                    procgen::is_fully_connected(map, generated.player_start),
                    "seed {seed} floor {floor} is not fully connected"
                );
                assert!(
                    generated.player_start.chebyshev(stairs) >= 5,
                    "seed {seed} floor {floor}: start is too close to the stairs"
                );

                let Some(placement) = placement else {
                    continue;
                };

                assert!(!placement.loot.is_empty());

                let mut seen = HashSet::new();

                for point in placement.loot.iter().chain(&placement.guards) {
                    assert!(map.in_bounds(*point), "seed {seed} floor {floor}");
                    assert_eq!(
                        map.get(*point),
                        Some(Tile::Floor),
                        "seed {seed} floor {floor}: vault tile {point} is not floor"
                    );
                    assert!(
                        seen.insert(*point),
                        "seed {seed} floor {floor}: duplicate vault tile {point}"
                    );
                    assert_ne!(*point, generated.player_start);
                    assert_ne!(*point, stairs);
                    assert!(point.chebyshev(generated.player_start) >= CLEARANCE);
                    assert!(point.x > 0 && point.y > 0);
                    assert!(point.x < map_width - 1 && point.y < map_height - 1);
                }
            }
        }
    }
}
