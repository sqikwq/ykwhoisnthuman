//! Monster instances and their AI state.

use serde::{Deserialize, Serialize};

use crate::content::MonsterTemplate;
use crate::sim::point::Point;

/// Behavioural state of a monster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiState {
    /// Unaware; wakes on sight or noise.
    Asleep,
    /// Wandering randomly until it spots the player.
    Patrol,
    /// Actively pursuing the last known player position.
    Chase,
    /// Wounded and running away from the player.
    Flee,
    /// Walking towards a remembered noise.
    Investigate,
}

/// A live monster on the current floor.
#[derive(Debug, Clone)]
pub struct Monster {
    /// Static template from the content catalogue.
    pub template: &'static MonsterTemplate,
    /// Current position on the floor.
    pub pos: Point,
    /// Current hit points.
    pub hp: i32,
    /// Current AI state.
    pub state: AiState,
    /// Last known player position, used by chase and investigate.
    pub target: Option<Point>,
}

impl Monster {
    /// Spawns a monster at full health in the [`AiState::Asleep`] state.
    pub fn new(template: &'static MonsterTemplate, pos: Point) -> Self {
        Self {
            template,
            pos,
            hp: template.hp,
            state: AiState::Asleep,
            target: None,
        }
    }

    /// Polish display name from the content catalogue.
    pub fn name(&self) -> &'static str {
        self.template.name.as_str()
    }

    /// Returns `true` while the monster has hit points left.
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }
}
