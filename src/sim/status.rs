//! Timed status effects on the player.
//!
//! Three kinds exist: `Bleed` and `Poison` deal [`STATUS_DAMAGE`] per turn,
//! while `Strength` adds [`STRENGTH_ATTACK_BONUS`] to the attack rating for as
//! long as it lasts. A status has a single instance per kind: reapplying one
//! refreshes its duration to the larger value instead of stacking.

/// Kind of timed status effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StatusKind {
    /// Bleeding: loses hit points every turn.
    Bleed,
    /// Poisoned: loses hit points every turn.
    Poison,
    /// Empowered: attack bonus while active.
    Strength,
}

impl StatusKind {
    /// Every status kind.
    pub const ALL: [StatusKind; 3] = [StatusKind::Bleed, StatusKind::Poison, StatusKind::Strength];

    /// Stable id used by saves and the TOML content.
    pub const fn id(self) -> &'static str {
        match self {
            StatusKind::Bleed => "bleed",
            StatusKind::Poison => "poison",
            StatusKind::Strength => "strength",
        }
    }

    /// Parses a stable id; unknown ids return `None`.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// Returns `true` for statuses that deal per-turn damage.
    pub const fn deals_damage(self) -> bool {
        matches!(self, StatusKind::Bleed | StatusKind::Poison)
    }
}

/// Damage dealt per turn by [`StatusKind::Bleed`] and [`StatusKind::Poison`].
pub const STATUS_DAMAGE: i32 = 1;

/// Attack bonus granted while [`StatusKind::Strength`] is active.
pub const STRENGTH_ATTACK_BONUS: i32 = 2;

/// One active status with its remaining turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Which effect this is.
    pub kind: StatusKind,
    /// Turns left before it expires.
    pub remaining: u32,
}

impl Status {
    /// Creates a status lasting `remaining` turns.
    pub const fn new(kind: StatusKind, remaining: u32) -> Self {
        Self { kind, remaining }
    }
}

/// Applies `kind` for `turns`, refreshing instead of stacking.
///
/// A zero-turn application is ignored. When the kind is already present, the
/// duration is raised to the larger of the current and the new value.
pub fn apply(statuses: &mut Vec<Status>, kind: StatusKind, turns: u32) {
    if turns == 0 {
        return;
    }

    if let Some(existing) = statuses.iter_mut().find(|status| status.kind == kind) {
        existing.remaining = existing.remaining.max(turns);
    } else {
        statuses.push(Status::new(kind, turns));
    }
}

/// Sum of attack bonuses from all active statuses.
pub fn attack_bonus(statuses: &[Status]) -> i32 {
    statuses
        .iter()
        .filter(|status| status.kind == StatusKind::Strength)
        .map(|_| STRENGTH_ATTACK_BONUS)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ids_roundtrip() {
        for kind in StatusKind::ALL {
            assert_eq!(StatusKind::from_id(kind.id()), Some(kind));
        }

        assert_eq!(StatusKind::from_id("burn"), None);
    }

    #[test]
    fn only_bleed_and_poison_deal_damage() {
        assert!(StatusKind::Bleed.deals_damage());
        assert!(StatusKind::Poison.deals_damage());
        assert!(!StatusKind::Strength.deals_damage());
    }

    #[test]
    fn applying_a_new_status_adds_one_instance() {
        let mut statuses = Vec::new();

        apply(&mut statuses, StatusKind::Bleed, 3);

        assert_eq!(statuses, vec![Status::new(StatusKind::Bleed, 3)]);
    }

    #[test]
    fn reapplying_refreshes_to_the_longer_duration() {
        let mut statuses = vec![Status::new(StatusKind::Poison, 2)];

        apply(&mut statuses, StatusKind::Poison, 5);
        assert_eq!(statuses, vec![Status::new(StatusKind::Poison, 5)]);

        apply(&mut statuses, StatusKind::Poison, 1);
        assert_eq!(statuses, vec![Status::new(StatusKind::Poison, 5)]);
    }

    #[test]
    fn zero_turns_is_ignored() {
        let mut statuses = Vec::new();

        apply(&mut statuses, StatusKind::Strength, 0);

        assert!(statuses.is_empty());
    }

    #[test]
    fn strength_contributes_an_attack_bonus() {
        let mut statuses = Vec::new();
        assert_eq!(attack_bonus(&statuses), 0);

        apply(&mut statuses, StatusKind::Strength, 4);
        assert_eq!(attack_bonus(&statuses), STRENGTH_ATTACK_BONUS);

        apply(&mut statuses, StatusKind::Bleed, 4);
        assert_eq!(attack_bonus(&statuses), STRENGTH_ATTACK_BONUS);
    }
}
