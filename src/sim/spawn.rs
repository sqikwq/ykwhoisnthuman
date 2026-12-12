//! Deterministic item placement on a floor.
//!
//! Items use their own RNG stream, derived from the run seed and floor, so
//! player actions never shift the loot layout. The spawner runs before monsters
//! and the caller excludes the returned tiles from the monster spawn pool.

use crate::content::{self, ItemTemplate};
use crate::sim::biome::BiomeId;
use crate::sim::item::GroundItem;
use crate::sim::map::{Map, Tile};
use crate::sim::point::Point;
use crate::sim::procgen;
use crate::sim::rng::GameRng;

/// Salt for the independent item-spawn RNG stream.
const ITEM_SEED_SALT: u64 = 0x17E3_5EED_17E3_5EED;
/// Salt for the independent vault-loot RNG stream.
const VAULT_LOOT_SEED_SALT: u64 = 0x10A7_5EED_10A7_5EED;
/// Base number of items on floor one.
const ITEM_BASE: u32 = 3;
/// Extra items per two floors beyond the first.
const ITEM_PER_FLOOR: u32 = 2;
/// Hard cap on items per floor.
const ITEM_MAX: u32 = 10;
/// Preferred minimum Chebyshev distance between the player start and an item.
const ITEM_MIN_DISTANCE: i32 = 4;

/// Places the floor's items on plain floor tiles away from the player.
///
/// `biome` filters the catalogue: an item with a non-empty `biomes` list only
/// spawns when its list contains the current biome. Tiles in `blocked` (vault
/// loot and guards) are skipped so nothing shares a tile with a vault.
pub fn spawn_items(
    seed: u64,
    floor: u32,
    biome: BiomeId,
    map: &Map,
    player: Point,
    blocked: &[Point],
) -> Vec<GroundItem> {
    let count = item_count(floor) as usize;
    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ ITEM_SEED_SALT);

    let mut pool = Vec::new();

    for y in 0..i32::from(map.height()) {
        for x in 0..i32::from(map.width()) {
            let point = Point::new(x, y);

            if map.get(point) != Some(Tile::Floor)
                || point == player
                || point.chebyshev(player) < ITEM_MIN_DISTANCE
                || blocked.contains(&point)
            {
                continue;
            }

            pool.push(point);
        }
    }

    let mut items = Vec::new();

    while items.len() < count && !pool.is_empty() {
        let Some(template) = pick_template(&mut rng, floor, biome) else {
            break;
        };
        let index = rng.range(0, pool.len() as i32) as usize;
        let pos = pool.swap_remove(index);

        items.push(GroundItem {
            pos,
            template_id: template.id.as_str(),
        });
    }

    items
}

/// Places one item on each vault loot tile, using the same floor and biome
/// filter as [`spawn_items`].
///
/// The vault-loot stream is independent of the regular item stream, so normal
/// loot placement is unaffected by whether a vault exists.
pub fn spawn_vault_loot(
    seed: u64,
    floor: u32,
    biome: BiomeId,
    positions: &[Point],
) -> Vec<GroundItem> {
    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ VAULT_LOOT_SEED_SALT);
    let mut items = Vec::new();

    for &pos in positions {
        let Some(template) = pick_template(&mut rng, floor, biome) else {
            break;
        };

        items.push(GroundItem {
            pos,
            template_id: template.id.as_str(),
        });
    }

    items
}

/// Number of items on `floor`: `(3 + floor / 2).min(10)`.
pub fn item_count(floor: u32) -> u32 {
    (ITEM_BASE + floor / ITEM_PER_FLOOR).min(ITEM_MAX)
}

/// Picks a floor- and biome-eligible template using the catalogue weights.
fn pick_template(rng: &mut GameRng, floor: u32, biome: BiomeId) -> Option<&'static ItemTemplate> {
    let eligible: Vec<&'static ItemTemplate> = content::items()
        .items
        .iter()
        .filter(|item| item.min_floor <= floor)
        .filter(|item| item.biomes.is_empty() || item.biomes.iter().any(|id| id == biome.id()))
        .collect();

    let total: u32 = eligible.iter().map(|item| item.weight).sum();

    if total == 0 {
        return eligible.first().copied();
    }

    let mut roll = rng.range(0, total as i32) as u32;

    for item in &eligible {
        if roll < item.weight {
            return Some(item);
        }

        roll -= item.weight;
    }

    eligible.last().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_count_grows_and_is_capped() {
        assert_eq!(item_count(1), 3);
        assert_eq!(item_count(2), 4);
        assert_eq!(item_count(3), 4);
        assert_eq!(item_count(14), 10);
        assert_eq!(item_count(100), 10);
    }

    #[test]
    fn floor_one_only_yields_shallow_items() {
        let only_shallow = content::items()
            .items
            .iter()
            .filter(|item| item.min_floor <= 1)
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>();

        for seed in 0..100 {
            let generated = procgen::generate(seed, 1);
            let items = spawn_items(
                seed,
                1,
                BiomeId::for_floor(1),
                &generated.map,
                generated.player_start,
                &[],
            );

            for item in &items {
                assert!(
                    only_shallow.contains(&item.template_id),
                    "seed {seed}: floor one spawned `{}`",
                    item.template_id
                );
            }
        }
    }

    #[test]
    fn placement_is_deterministic_per_seed_and_floor() {
        for floor in 1..=3 {
            let generated = procgen::generate(1234, floor);
            let biome = BiomeId::for_floor(floor);
            let first = spawn_items(
                1234,
                floor,
                biome,
                &generated.map,
                generated.player_start,
                &[],
            );
            let second = spawn_items(
                1234,
                floor,
                biome,
                &generated.map,
                generated.player_start,
                &[],
            );

            assert_eq!(first, second);
        }
    }

    #[test]
    fn forge_floors_can_spawn_embers_but_never_bog_rings() {
        let mut saw_ember = false;

        for seed in 0..200 {
            let generated = procgen::generate(seed, 5);
            let items = spawn_items(
                seed,
                5,
                BiomeId::Forges,
                &generated.map,
                generated.player_start,
                &[],
            );

            for item in &items {
                assert_ne!(
                    item.template_id, "bog_ring",
                    "seed {seed}: a crypt ring spawned in the forges"
                );

                if item.template_id == "ember_charm" {
                    saw_ember = true;
                }
            }
        }

        assert!(saw_ember, "no forge floor spawned an ember charm");
    }

    #[test]
    fn vault_loot_lands_on_the_requested_tiles_and_is_deterministic() {
        let positions = [Point::new(10, 10), Point::new(11, 10)];

        let first = spawn_vault_loot(7, 5, BiomeId::Forges, &positions);
        let second = spawn_vault_loot(7, 5, BiomeId::Forges, &positions);

        assert_eq!(first, second);
        assert_eq!(first.len(), positions.len());

        for (item, position) in first.iter().zip(positions) {
            assert_eq!(item.pos, position);
            assert!(content::item(item.template_id).is_some());
        }
    }

    #[test]
    fn blocked_tiles_never_receive_regular_items() {
        let generated = procgen::generate(7, 3);
        let blocked = [Point::new(10, 10)];

        let items = spawn_items(
            7,
            3,
            BiomeId::for_floor(3),
            &generated.map,
            generated.player_start,
            &blocked,
        );

        assert!(items.iter().all(|item| item.pos != blocked[0]));
    }
}
