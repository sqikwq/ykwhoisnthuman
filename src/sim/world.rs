//! The mutable game world: map, player position, floor, and turn counter.
//!
//! Every mutating action is expressed as one explicit method so the turn model
//! stays auditable: a successful move or a descend advances exactly one turn,
//! while a blocked move advances nothing.

use crate::sim::map::{FOV_RADIUS, Map, Tile};
use crate::sim::point::Point;
use crate::sim::procgen;

/// State of a single dungeon run.
pub struct World {
    /// The current floor's tile grid.
    pub map: Map,
    /// Player position on the current floor.
    pub player: Point,
    /// Current dungeon depth, starting at 1.
    pub floor: u32,
    /// Number of turns elapsed.
    pub turn: u64,
    /// Seed used to regenerate floors deterministically.
    pub seed: u64,
}

impl World {
    /// Creates a world on floor 1 and computes the initial FOV.
    pub fn new(seed: u64) -> Self {
        let floor = 1;
        let generated = procgen::generate(seed, floor);

        let mut world = Self {
            map: generated.map,
            player: generated.player_start,
            floor,
            turn: 0,
            seed,
        };

        world.map.compute_fov(world.player, FOV_RADIUS);
        world
    }

    /// Attempts to move the player by `(dx, dy)`.
    ///
    /// Returns `true` when the move happened. Blocked moves (walls or the map
    /// edge) leave the position, turn counter, and FOV untouched.
    pub fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let target = self.player.offset(dx, dy);

        if !self.map.is_walkable(target) {
            return false;
        }

        self.player = target;
        self.turn += 1;
        self.map.compute_fov(self.player, FOV_RADIUS);
        true
    }

    /// Spends one turn without moving.
    pub fn wait(&mut self) {
        self.turn += 1;
    }

    /// Descends to the next floor when standing on stairs.
    ///
    /// Returns `false` and changes nothing when the player is not on stairs.
    pub fn descend(&mut self) -> bool {
        if !self.on_stairs() {
            return false;
        }

        let next_floor = self.floor + 1;
        let generated = procgen::generate(self.seed, next_floor);

        self.floor = next_floor;
        self.map = generated.map;
        self.player = generated.player_start;
        self.turn += 1;
        self.map.compute_fov(self.player, FOV_RADIUS);
        true
    }

    /// Returns `true` when the player stands on a downstairs tile.
    pub fn on_stairs(&self) -> bool {
        self.map.get(self.player) == Some(Tile::StairsDown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a tiny 5×5 room where `(2, 2)` is floor and walls surround it.
    fn room_world(player: Point, tile: Tile) -> World {
        let mut map = Map::new(5, 5, Tile::Wall);

        for y in 1..4 {
            for x in 1..4 {
                map.set(Point::new(x, y), Tile::Floor);
            }
        }

        map.set(player, tile);

        World {
            map,
            player,
            floor: 1,
            turn: 10,
            seed: 42,
        }
    }

    #[test]
    fn blocked_move_into_wall_keeps_position_and_turn() {
        let mut world = room_world(Point::new(3, 3), Tile::Floor);

        // Moving diagonally from the bottom-right floor hits the wall corner.
        assert!(!world.try_move(1, 1));
        assert_eq!(world.player, Point::new(3, 3));
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn moving_onto_floor_advances_the_turn() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        assert!(world.try_move(1, 0));
        assert_eq!(world.player, Point::new(3, 2));
        assert_eq!(world.turn, 11);
    }

    #[test]
    fn moving_out_of_bounds_fails() {
        let mut world = room_world(Point::new(1, 1), Tile::Floor);

        assert!(!world.try_move(-1, 0));
        assert_eq!(world.player, Point::new(1, 1));
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn waiting_advances_the_turn_without_moving() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        world.wait();

        assert_eq!(world.player, Point::new(2, 2));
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
        assert_eq!(world.map.get(world.player), Some(Tile::Floor));
        assert!(world.map.is_visible(world.player));
    }

    #[test]
    fn a_new_world_is_seeded_and_has_fov() {
        let world = World::new(123);

        assert_eq!(world.seed, 123);
        assert_eq!(world.floor, 1);
        assert_eq!(world.turn, 0);
        assert_eq!(world.map.get(world.player), Some(Tile::Floor));
        assert!(world.map.is_visible(world.player));
    }
}
