//! Skill progression: experience, levels, and perk thresholds.
//!
//! Skills grow through use (hitting, killing, casting, dodging, sneaking) and
//! level up deterministically. Every level costs [`XP_PER_LEVEL`] experience,
//! stored cumulatively so overflow carries into later levels. Perks are
//! unlocked at the levels defined in `content/skills.toml`; in this milestone
//! they are informational only and grant no stat bonuses.

/// Experience required to advance one skill level.
pub const XP_PER_LEVEL: u32 = 40;

/// The five trainable skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkillId {
    /// Composure and accuracy in any fight.
    Combat,
    /// Skill with a weapon equipped.
    Melee,
    /// Evasion while taking hits.
    Dodge,
    /// Moving quietly near enemies.
    Stealth,
    /// Power behind potions, scrolls, and magic.
    Magic,
}

impl SkillId {
    /// Every skill, in display order.
    pub const ALL: [SkillId; 5] = [
        SkillId::Combat,
        SkillId::Melee,
        SkillId::Dodge,
        SkillId::Stealth,
        SkillId::Magic,
    ];

    /// Stable id used by saves and the TOML content.
    pub const fn id(self) -> &'static str {
        match self {
            SkillId::Combat => "combat",
            SkillId::Melee => "melee",
            SkillId::Dodge => "dodge",
            SkillId::Stealth => "stealth",
            SkillId::Magic => "magic",
        }
    }

    /// Parses a stable id; unknown ids return `None`.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|skill| skill.id() == id)
    }

    /// Index into [`Skills::xp`].
    pub const fn index(self) -> usize {
        match self {
            SkillId::Combat => 0,
            SkillId::Melee => 1,
            SkillId::Dodge => 2,
            SkillId::Stealth => 3,
            SkillId::Magic => 4,
        }
    }
}

/// Cumulative experience for every skill.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Skills {
    /// Cumulative experience per skill, indexed by [`SkillId::index`].
    pub xp: [u32; 5],
}

impl Skills {
    /// Creates a skill set with every skill at level one and no progress.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `amount` experience to `skill`.
    ///
    /// Returns the new level when the skill levelled up, including when a large
    /// award crosses several thresholds at once. Overflow carries automatically
    /// because experience is stored cumulatively.
    pub fn award(&mut self, skill: SkillId, amount: u32) -> Option<u32> {
        let index = skill.index();
        let before = self.level(skill);

        self.xp[index] = self.xp[index].saturating_add(amount);

        let after = self.level(skill);
        (after > before).then_some(after)
    }

    /// Current level of `skill`, starting at one.
    pub fn level(&self, skill: SkillId) -> u32 {
        self.xp[skill.index()] / XP_PER_LEVEL + 1
    }

    /// Experience accumulated inside the current level of `skill`.
    pub fn xp_in_level(&self, skill: SkillId) -> u32 {
        self.xp[skill.index()] % XP_PER_LEVEL
    }

    /// Progress towards the next level of `skill`, in `0..=99` percent.
    pub fn progress_percent(&self, skill: SkillId) -> u32 {
        self.xp_in_level(skill) * 100 / XP_PER_LEVEL
    }

    /// Returns `true` once `skill` has reached `perk_level`.
    pub fn has_perk(&self, skill: SkillId, perk_level: u32) -> bool {
        self.level(skill) >= perk_level
    }

    /// Total accumulated experience and the cumulative experience required to
    /// advance every skill by one level.
    ///
    /// The second value is `sum(level) * XP_PER_LEVEL`, which stays above the
    /// first while any skill has progress, keeping the HUD gauge valid. Both are
    /// zero only when no skills exist (impossible with [`SkillId::ALL`]).
    pub fn overall_progress(&self) -> (u32, u32) {
        let mut current: u32 = 0;
        let mut levels: u32 = 0;

        for skill in SkillId::ALL {
            current = current.saturating_add(self.xp[skill.index()]);
            levels = levels.saturating_add(self.level(skill));
        }

        (current, levels.saturating_mul(XP_PER_LEVEL))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skill_starts_at_level_one() {
        let skills = Skills::new();

        for skill in SkillId::ALL {
            assert_eq!(skills.level(skill), 1);
            assert_eq!(skills.xp_in_level(skill), 0);
            assert_eq!(skills.progress_percent(skill), 0);
        }
    }

    #[test]
    fn stable_ids_roundtrip() {
        for skill in SkillId::ALL {
            assert_eq!(SkillId::from_id(skill.id()), Some(skill));
        }

        assert_eq!(SkillId::from_id("unknown"), None);
    }

    #[test]
    fn award_reports_the_new_level_at_the_threshold() {
        let mut skills = Skills::new();

        assert_eq!(skills.award(SkillId::Combat, XP_PER_LEVEL - 1), None);
        assert_eq!(skills.level(SkillId::Combat), 1);

        assert_eq!(skills.award(SkillId::Combat, 1), Some(2));
        assert_eq!(skills.level(SkillId::Combat), 2);
        assert_eq!(skills.xp_in_level(SkillId::Combat), 0);
        assert_eq!(skills.progress_percent(SkillId::Combat), 0);
    }

    #[test]
    fn overflow_carries_into_the_next_level() {
        let mut skills = Skills::new();

        assert_eq!(skills.award(SkillId::Melee, XP_PER_LEVEL + 5), Some(2));
        assert_eq!(skills.level(SkillId::Melee), 2);
        assert_eq!(skills.xp_in_level(SkillId::Melee), 5);
        assert_eq!(
            skills.progress_percent(SkillId::Melee),
            5 * 100 / XP_PER_LEVEL
        );
    }

    #[test]
    fn a_large_award_can_cross_several_levels() {
        let mut skills = Skills::new();

        assert_eq!(skills.award(SkillId::Magic, XP_PER_LEVEL * 3), Some(4));
        assert_eq!(skills.level(SkillId::Magic), 4);
    }

    #[test]
    fn perks_unlock_at_their_level() {
        let mut skills = Skills::new();

        assert!(!skills.has_perk(SkillId::Dodge, 3));

        skills.award(SkillId::Dodge, XP_PER_LEVEL * 2);
        assert_eq!(skills.level(SkillId::Dodge), 3);
        assert!(skills.has_perk(SkillId::Dodge, 3));
    }

    #[test]
    fn overall_progress_sums_experience_and_tracks_the_next_level() {
        let mut skills = Skills::new();

        assert_eq!(skills.overall_progress(), (0, XP_PER_LEVEL * 5));

        skills.award(SkillId::Combat, 30);
        skills.award(SkillId::Dodge, 10);

        let (current, needed) = skills.overall_progress();
        assert_eq!(current, 40);
        assert_eq!(needed, XP_PER_LEVEL * 5);
        assert!(current < needed);
    }
}
