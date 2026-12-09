//! Tile map, field of view, and exploration memory.
//!
//! Rendering-independent: the map knows nothing about terminal cells. It only
//! stores tiles plus two parallel masks (`visible` for the current FOV and
//! `explored` for everything ever seen), which the UI later translates into
//! glyphs and colors.

use serde::{Deserialize, Serialize};

use crate::sim::point::Point;

/// Default dungeon width in tiles.
pub const MAP_WIDTH: u16 = 120;
/// Default dungeon height in tiles.
pub const MAP_HEIGHT: u16 = 60;
/// Radius of the player's field of view, in tiles.
pub const FOV_RADIUS: u8 = 8;

/// A single dungeon tile.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tile {
    /// Solid rock; blocks movement and light.
    Wall,
    /// Walkable ground.
    Floor,
    /// Walkable ground leading to the next floor.
    StairsDown,
}

impl Tile {
    /// Returns `true` when an actor can stand on this tile.
    pub const fn is_walkable(self) -> bool {
        matches!(self, Self::Floor | Self::StairsDown)
    }

    /// Returns `true` when the tile blocks line of sight.
    pub const fn blocks_light(self) -> bool {
        matches!(self, Self::Wall)
    }
}

/// A rectangular grid of tiles with FOV and exploration state.
pub struct Map {
    width: u16,
    height: u16,
    tiles: Vec<Tile>,
    explored: Vec<bool>,
    visible: Vec<bool>,
}

impl Map {
    /// Creates a map of `width` × `height`, filled with `fill`.
    pub fn new(width: u16, height: u16, fill: Tile) -> Self {
        let cells = usize::from(width) * usize::from(height);

        Self {
            width,
            height,
            tiles: vec![fill; cells],
            explored: vec![false; cells],
            visible: vec![false; cells],
        }
    }

    /// Returns the map width in tiles.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Returns the map height in tiles.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Returns the underlying tile slice in row-major order.
    pub fn tiles(&self) -> &[Tile] {
        &self.tiles
    }

    /// Returns the exploration mask in row-major order.
    pub fn explored(&self) -> &[bool] {
        &self.explored
    }

    /// Rebuilds a map from saved tiles and exploration memory.
    ///
    /// The visible mask starts empty; callers recompute the FOV afterwards.
    /// Returns `None` when the slice lengths do not match the dimensions.
    pub(crate) fn from_parts(
        width: u16,
        height: u16,
        tiles: Vec<Tile>,
        explored: Vec<bool>,
    ) -> Option<Self> {
        let cells = usize::from(width) * usize::from(height);

        if tiles.len() != cells || explored.len() != cells {
            return None;
        }

        Some(Self {
            width,
            height,
            tiles,
            explored,
            visible: vec![false; cells],
        })
    }

    /// Returns `true` when `p` lies inside the map.
    pub fn in_bounds(&self, p: Point) -> bool {
        if p.x < 0 || p.y < 0 {
            return false;
        }

        let x = p.x as u32;
        let y = p.y as u32;

        x < u32::from(self.width) && y < u32::from(self.height)
    }

    /// Returns the tile at `p`, or `None` when out of bounds.
    pub fn get(&self, p: Point) -> Option<Tile> {
        self.index(p).map(|index| self.tiles[index])
    }

    /// Writes `tile` at `p`, ignoring positions outside the map.
    pub fn set(&mut self, p: Point, tile: Tile) {
        if let Some(index) = self.index(p) {
            self.tiles[index] = tile;
        }
    }

    /// Replaces every tile from a slice of the same length.
    ///
    /// Used by procgen passes that build the next generation in a scratch
    /// buffer and commit it in one go.
    pub fn copy_tiles_from(&mut self, tiles: &[Tile]) {
        if tiles.len() == self.tiles.len() {
            self.tiles.copy_from_slice(tiles);
        }
    }

    /// Returns `true` when `p` is inside the map and walkable.
    pub fn is_walkable(&self, p: Point) -> bool {
        self.get(p).is_some_and(Tile::is_walkable)
    }

    /// Recomputes the visible mask around `origin` using recursive
    /// shadowcasting and marks every visible tile as explored.
    pub fn compute_fov(&mut self, origin: Point, radius: u8) {
        let visible = visible_tiles(self, origin, radius);

        for (index, lit) in visible.into_iter().enumerate() {
            self.visible[index] = lit;

            if lit {
                self.explored[index] = true;
            }
        }
    }

    /// Returns `true` when `p` is currently lit by the player's FOV.
    pub fn is_visible(&self, p: Point) -> bool {
        self.index(p).is_some_and(|index| self.visible[index])
    }

    /// Marks every tile as explored without changing the visible mask.
    ///
    /// Used by the magic-mapping scroll: the whole layout becomes known, but
    /// the current field of view still decides what is lit right now.
    pub fn reveal_all(&mut self) {
        self.explored.fill(true);
    }

    /// Returns `true` when `p` has ever been seen.
    pub fn is_explored(&self, p: Point) -> bool {
        self.index(p).is_some_and(|index| self.explored[index])
    }

    fn index(&self, p: Point) -> Option<usize> {
        if !self.in_bounds(p) {
            return None;
        }

        Some(p.y as usize * usize::from(self.width) + p.x as usize)
    }
}

/// Computes visibility from `origin` without mutating the map.
///
/// Returns one flag per tile in row-major order. This is the pure core used by
/// [`Map::compute_fov`] and by monster perception, which must not touch the
/// player's fog of war.
pub fn visible_tiles(map: &Map, origin: Point, radius: u8) -> Vec<bool> {
    let mut visible = vec![false; map.tiles.len()];
    visible_tiles_into(map, origin, radius, &mut visible);
    visible
}

/// Fills `visible` with the tiles lit from `origin`, reusing caller storage.
///
/// `visible` must have one flag per map tile; a mismatched buffer is cleared and
/// left all-false instead of panicking. No allocation happens here, which makes
/// this the hot path for monster perception.
pub fn visible_tiles_into(map: &Map, origin: Point, radius: u8, visible: &mut [bool]) {
    visible.fill(false);

    if visible.len() != map.tiles.len() || !map.in_bounds(origin) {
        return;
    }

    let radius = i32::from(radius);
    let index = origin.y as usize * usize::from(map.width()) + origin.x as usize;
    visible[index] = true;

    let mut shadowcast = Shadowcast {
        map,
        origin,
        radius,
        visible,
    };

    for octant in OCTANTS {
        shadowcast.cast(1, 1.0, 0.0, octant);
    }
}

/// The eight octants as `[xx, xy, yx, yy]` transform vectors, ordered
/// clockwise starting from the north.
const OCTANTS: [[i32; 4]; 8] = [
    [1, 0, 0, -1],
    [0, 1, -1, 0],
    [0, -1, -1, 0],
    [-1, 0, 0, -1],
    [-1, 0, 0, 1],
    [0, -1, 1, 0],
    [0, 1, 1, 0],
    [1, 0, 0, 1],
];

/// Borrowed state for one shadowcasting pass.
struct Shadowcast<'a> {
    map: &'a Map,
    origin: Point,
    radius: i32,
    visible: &'a mut [bool],
}

impl Shadowcast<'_> {
    /// Scans one row of one octant, recursing whenever a wall opens a shadow.
    fn cast(&mut self, row: i32, start_slope: f64, end_slope: f64, [xx, xy, yx, yy]: [i32; 4]) {
        if start_slope < end_slope {
            return;
        }

        let mut start = start_slope;
        let mut next_start = start_slope;
        let radius = self.radius;

        for distance in row..=radius {
            let dy = -distance;
            let mut dx = -distance - 1;
            let mut blocked = false;

            while dx <= 0 {
                dx += 1;

                let x = self.origin.x + dx * xx + dy * xy;
                let y = self.origin.y + dx * yx + dy * yy;
                let point = Point::new(x, y);

                let left_slope = (f64::from(dx) - 0.5) / (f64::from(dy) + 0.5);
                let right_slope = (f64::from(dx) + 0.5) / (f64::from(dy) - 0.5);

                if start < right_slope {
                    continue;
                }

                if end_slope > left_slope {
                    break;
                }

                let tile = self.map.get(point);
                let within_radius = dx * dx + dy * dy <= radius * radius;

                if within_radius && let Some(index) = self.map.index(point) {
                    self.visible[index] = true;
                }

                let wall = tile.is_none_or(Tile::blocks_light);

                if blocked {
                    if wall {
                        next_start = right_slope;
                        continue;
                    }

                    blocked = false;
                    start = next_start;
                } else if wall && distance < radius {
                    blocked = true;
                    self.cast(distance + 1, start, left_slope, [xx, xy, yx, yy]);
                    next_start = right_slope;
                }
            }

            if blocked {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_room() -> Map {
        let mut map = Map::new(15, 15, Tile::Floor);

        for x in 0..15 {
            map.set(Point::new(x, 0), Tile::Wall);
            map.set(Point::new(x, 14), Tile::Wall);
        }
        for y in 0..15 {
            map.set(Point::new(0, y), Tile::Wall);
            map.set(Point::new(14, y), Tile::Wall);
        }

        map
    }

    #[test]
    fn open_room_cells_within_radius_are_visible() {
        let mut map = open_room();
        let origin = Point::new(7, 7);

        map.compute_fov(origin, 5);

        for p in [
            origin,
            origin.offset(1, 0),
            origin.offset(0, -4),
            origin.offset(-3, 2),
            origin.offset(4, 3),
        ] {
            assert!(map.is_visible(p), "{p} should be visible");
            assert!(map.is_explored(p), "{p} should be explored");
        }
    }

    #[test]
    fn wall_is_visible_but_blocks_cells_behind_it() {
        let mut map = open_room();
        let origin = Point::new(3, 7);
        let wall = Point::new(6, 7);

        // Build a one-cell-thick wall to the east of the origin.
        for y in 0..15 {
            map.set(Point::new(6, y), Tile::Wall);
        }

        map.compute_fov(origin, 8);

        assert!(map.is_visible(wall), "the wall itself must be visible");
        assert!(
            !map.is_visible(origin.offset(4, 0)),
            "the cell directly behind the wall must stay hidden"
        );
    }

    #[test]
    fn cells_outside_the_radius_are_not_visible() {
        let mut map = open_room();

        map.compute_fov(Point::new(7, 7), 3);

        assert!(!map.is_visible(Point::new(7, 1)));
        assert!(!map.is_explored(Point::new(7, 1)));
    }

    #[test]
    fn visible_tiles_matches_compute_fov_without_mutation() {
        let mut map = open_room();

        // Hide part of the room behind a pillar.
        for y in 4..11 {
            map.set(Point::new(6, y), Tile::Wall);
        }

        let origin = Point::new(3, 7);
        let pure = visible_tiles(&map, origin, 8);

        map.compute_fov(origin, 8);

        for y in 0..i32::from(map.height()) {
            for x in 0..i32::from(map.width()) {
                let point = Point::new(x, y);
                let index = y as usize * usize::from(map.width()) + x as usize;

                assert_eq!(
                    pure[index],
                    map.is_visible(point),
                    "mismatch at {point} (visible_tiles vs compute_fov)"
                );
            }
        }

        // A fresh copy starts with empty masks; calling the pure function on it
        // must not write visibility or exploration state.
        let mut fresh = open_room();

        for y in 4..11 {
            fresh.set(Point::new(6, y), Tile::Wall);
        }

        let _ = visible_tiles(&fresh, origin, 8);

        assert!(
            !fresh.is_visible(origin),
            "visible_tiles must not write the visibility mask"
        );
        assert!(
            !fresh.is_explored(origin),
            "visible_tiles must not write exploration memory"
        );
    }

    #[test]
    fn visible_tiles_handles_out_of_bounds_origin() {
        let map = open_room();
        let visible = visible_tiles(&map, Point::new(-5, -5), 8);

        assert_eq!(
            visible.len(),
            usize::from(map.width()) * usize::from(map.height())
        );
        assert!(visible.iter().all(|flag| !flag));
    }

    #[test]
    fn exploration_survives_resetting_the_fov() {
        let mut map = open_room();
        let origin = Point::new(7, 7);

        map.compute_fov(origin, 5);
        assert!(map.is_visible(origin.offset(1, 0)));
        assert!(map.is_explored(origin.offset(1, 0)));

        // A zero-radius recompute from a different tile clears visibility but
        // keeps exploration memory intact.
        map.compute_fov(origin.offset(2, 2), 0);

        assert!(!map.is_visible(origin.offset(1, 0)));
        assert!(map.is_explored(origin.offset(1, 0)));
    }
}
