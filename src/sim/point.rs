//! Integer grid coordinates used by the simulation.
//!
//! `Point` is deliberately minimal: it has no arithmetic operator overloads so
//! that accidental coordinate math is explicit and easy to audit.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A position on the dungeon grid, in tile coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub struct Point {
    /// Horizontal coordinate (grows to the right).
    pub x: i32,
    /// Vertical coordinate (grows downwards).
    pub y: i32,
}

impl Point {
    /// Creates a point at `(x, y)`.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Returns a new point shifted by `(dx, dy)`.
    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }

    /// Chebyshev (king-move) distance to `other`.
    pub fn chebyshev(self, other: Self) -> i32 {
        (self.x - other.x).abs().max((self.y - other.y).abs())
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.x, self.y)
    }
}
