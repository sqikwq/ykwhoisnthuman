//! Floor biomes.
//!
//! A biome groups the tile palette, monster pool, and item pool for a range of
//! floors. The mapping is a pure function of the floor number, so a saved run
//! never needs to store the biome itself.

/// One of the three dungeon biomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BiomeId {
    /// Floors 1–2, 7–8, …: flooded crypts.
    Crypts,
    /// Floors 3–4, 9–10, …: scorched ruins.
    Scorched,
    /// Floors 5–6, 11–12, …: forge halls.
    Forges,
}

impl BiomeId {
    /// All biomes in floor order.
    pub const ALL: [BiomeId; 3] = [Self::Crypts, Self::Scorched, Self::Forges];

    /// Stable machine identifier used in TOML and saves.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Crypts => "crypts",
            Self::Scorched => "scorched",
            Self::Forges => "forges",
        }
    }

    /// Parses a stable identifier, returning `None` for unknown names.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|biome| biome.id() == id)
    }

    /// Returns the biome that owns `floor`.
    ///
    /// Two floors share a biome: 1–2 crypts, 3–4 scorched, 5–6 forges, then the
    /// cycle repeats. Floors below 1 are treated as floor 1.
    pub const fn for_floor(floor: u32) -> Self {
        Self::ALL[((floor.saturating_sub(1) / 2) % Self::ALL.len() as u32) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ids_roundtrip() {
        for biome in BiomeId::ALL {
            assert_eq!(BiomeId::from_id(biome.id()), Some(biome));
        }

        assert_eq!(BiomeId::Crypts.id(), "crypts");
        assert_eq!(BiomeId::Scorched.id(), "scorched");
        assert_eq!(BiomeId::Forges.id(), "forges");
        assert_eq!(BiomeId::from_id("missing"), None);
    }

    #[test]
    fn floors_cycle_through_the_biomes() {
        let expected = [
            BiomeId::Crypts,
            BiomeId::Crypts,
            BiomeId::Scorched,
            BiomeId::Scorched,
            BiomeId::Forges,
            BiomeId::Forges,
            BiomeId::Crypts,
            BiomeId::Crypts,
            BiomeId::Scorched,
            BiomeId::Scorched,
        ];

        for (index, biome) in expected.iter().enumerate() {
            assert_eq!(BiomeId::for_floor(index as u32 + 1), *biome);
        }

        // The cycle repeats every six floors.
        for floor in 1..=6 {
            assert_eq!(BiomeId::for_floor(floor + 6), BiomeId::for_floor(floor));
        }

        // Out-of-range floors degrade to the first biome instead of panicking.
        assert_eq!(BiomeId::for_floor(0), BiomeId::Crypts);
    }
}
