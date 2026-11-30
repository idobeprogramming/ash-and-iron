//! Armor sets, physical/elemental/bleed defenses, poise bonuses, and
//! Souls-like Equip Load roll tiers (Fast / Mid / Fat) for Ash & Iron.

use serde::{Deserialize, Serialize};

pub const ARMOR_COUNT: usize = 6;
pub const BASE_PLAYER_POISE: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum ArmorId {
    #[default]
    TatteredShroud = 0,
    AshenKnightPlate = 1,
    WeepingCryptRobes = 2,
    RustedSentinelMail = 3,
    BlackIronJuggernaut = 4,
    SepulcherLordRegalia = 5,
}

impl ArmorId {
    pub const COUNT: usize = ARMOR_COUNT;

    pub const ALL: [ArmorId; ARMOR_COUNT] = [
        ArmorId::TatteredShroud,
        ArmorId::AshenKnightPlate,
        ArmorId::WeepingCryptRobes,
        ArmorId::RustedSentinelMail,
        ArmorId::BlackIronJuggernaut,
        ArmorId::SepulcherLordRegalia,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(ArmorId::TatteredShroud),
            1 => Some(ArmorId::AshenKnightPlate),
            2 => Some(ArmorId::WeepingCryptRobes),
            3 => Some(ArmorId::RustedSentinelMail),
            4 => Some(ArmorId::BlackIronJuggernaut),
            5 => Some(ArmorId::SepulcherLordRegalia),
            _ => None,
        }
    }

    #[inline]
    pub fn stats(self) -> &'static ArmorStats {
        &ARMOR_TABLE[self.index()]
    }

    #[inline]
    pub const fn code_name(self) -> &'static str {
        match self {
            ArmorId::TatteredShroud => "TatteredShroud",
            ArmorId::AshenKnightPlate => "AshenKnightPlate",
            ArmorId::WeepingCryptRobes => "WeepingCryptRobes",
            ArmorId::RustedSentinelMail => "RustedSentinelMail",
            ArmorId::BlackIronJuggernaut => "BlackIronJuggernaut",
            ArmorId::SepulcherLordRegalia => "SepulcherLordRegalia",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmorWeightClass {
    Light,
    Medium,
    Heavy,
}

impl ArmorWeightClass {
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            ArmorWeightClass::Light => "Light",
            ArmorWeightClass::Medium => "Medium",
            ArmorWeightClass::Heavy => "Heavy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RollTier {
    Fast,
    Mid,
    Fat,
}

impl RollTier {
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            RollTier::Fast => "FAST",
            RollTier::Mid => "MID",
            RollTier::Fat => "FAT",
        }
    }

    #[inline]
    pub const fn index(self) -> u8 {
        match self {
            RollTier::Fast => 0,
            RollTier::Mid => 1,
            RollTier::Fat => 2,
        }
    }

    #[inline]
    pub const fn duration_ms(self) -> u32 {
        match self {
            RollTier::Fast => 330,
            RollTier::Mid => 380,
            RollTier::Fat => 520,
        }
    }

    #[inline]
    pub const fn iframe_sec(self) -> f32 {
        match self {
            RollTier::Fast => 0.30,
            RollTier::Mid => 0.26,
            RollTier::Fat => 0.18,
        }
    }

    #[inline]
    pub const fn stamina_cost(self) -> f32 {
        match self {
            RollTier::Fast => 18.0,
            RollTier::Mid => 21.0,
            RollTier::Fat => 27.0,
        }
    }

    #[inline]
    pub const fn speed_multiplier(self) -> f32 {
        match self {
            RollTier::Fast => 1.15,
            RollTier::Mid => 1.00,
            RollTier::Fat => 0.72,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorStats {
    pub id: ArmorId,
    pub name: &'static str,
    pub class: ArmorWeightClass,
    pub weight: f32,
    /// Physical damage reduction ratio in `[0.0, 0.6]`.
    pub phys_def: f32,
    /// Elemental (fire, frost, darkness) damage reduction ratio in `[0.0, 0.6]`.
    pub elem_def: f32,
    /// Bleed buildup reduction ratio in `[0.0, 0.75]`.
    pub bleed_res: f32,
    /// Added on top of `BASE_PLAYER_POISE` (`28.0`).
    pub poise_bonus: f32,
    pub lore: &'static str,
}

pub const ARMOR_TABLE: [ArmorStats; ARMOR_COUNT] = [
    ArmorStats {
        id: ArmorId::TatteredShroud,
        name: "Tattered Shroud",
        class: ArmorWeightClass::Light,
        weight: 3.5,
        phys_def: 0.00,
        elem_def: 0.08,
        bleed_res: 0.05,
        poise_bonus: 14.0,
        lore: "Ash-stained burial rags worn by those awakened inside an Iron Spike Tomb.",
    },
    ArmorStats {
        id: ArmorId::AshenKnightPlate,
        name: "Ashen Knight Plate",
        class: ArmorWeightClass::Medium,
        weight: 12.0,
        phys_def: 0.16,
        elem_def: 0.12,
        bleed_res: 0.20,
        poise_bonus: 28.0,
        lore: "Fluted steel plate and visored helm of the sanctuary knights who guarded the graveyard.",
    },
    ArmorStats {
        id: ArmorId::WeepingCryptRobes,
        name: "Weeping Crypt Robes",
        class: ArmorWeightClass::Light,
        weight: 6.5,
        phys_def: 0.09,
        elem_def: 0.30,
        bleed_res: 0.35,
        poise_bonus: 18.0,
        lore: "Woven cathedral shrouds steeped in salt and incense to ward off darkness and hemorrhage.",
    },
    ArmorStats {
        id: ArmorId::RustedSentinelMail,
        name: "Rusted Sentinel Mail",
        class: ArmorWeightClass::Medium,
        weight: 16.5,
        phys_def: 0.24,
        elem_def: 0.18,
        bleed_res: 0.30,
        poise_bonus: 42.0,
        lore: "Oxidized horned helm and scale brigandine salvaged from the flooded basin watch.",
    },
    ArmorStats {
        id: ArmorId::BlackIronJuggernaut,
        name: "Black Iron Juggernaut",
        class: ArmorWeightClass::Heavy,
        weight: 24.0,
        phys_def: 0.36,
        elem_def: 0.26,
        bleed_res: 0.45,
        poise_bonus: 62.0,
        lore: "Slab-forged fortress plate of the cloister wardens; turns aside blades through sheer mass.",
    },
    ArmorStats {
        id: ArmorId::SepulcherLordRegalia,
        name: "Sepulcher Lord Regalia",
        class: ArmorWeightClass::Heavy,
        weight: 19.5,
        phys_def: 0.32,
        elem_def: 0.36,
        bleed_res: 0.50,
        poise_bonus: 54.0,
        lore: "Crowned obsidian plate inlaid with pale gold, once worn by the Heir of Ash.",
    },
];

/// Maximum Equip Load scales with Endurance (`34.0` at END 10, `+2.5` per level).
#[inline]
pub fn calc_max_equip_load(end: u32) -> f32 {
    34.0 + (end.saturating_sub(10) as f32) * 2.5
}

/// Computes Souls-like roll tier from current load vs max load:
/// - Fast Roll: `<= 40%`
/// - Mid Roll:  `<= 75%`
/// - Fat Roll:  `> 75%`
#[inline]
pub fn compute_roll_tier(current_load: f32, max_load: f32) -> RollTier {
    let ratio = if max_load > 0.01 && current_load.is_finite() {
        (current_load.max(0.0)) / max_load
    } else {
        1.0
    };
    if ratio <= 0.40 {
        RollTier::Fast
    } else if ratio <= 0.75 {
        RollTier::Mid
    } else {
        RollTier::Fat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_armors_are_valid_ascii_and_distinct() {
        let mut names = std::collections::HashSet::new();
        for (i, &id) in ArmorId::ALL.iter().enumerate() {
            assert_eq!(id.index(), i);
            assert_eq!(ArmorId::from_index(i), Some(id));
            let st = id.stats();
            assert_eq!(st.id, id);
            assert!(names.insert(st.name), "duplicate armor name {}", st.name);
            assert!(st.name.is_ascii() && !st.name.is_empty());
            assert!(st.lore.is_ascii() && !st.lore.is_empty());
            assert!(st.weight > 0.0 && st.weight < 40.0);
            assert!((0.0..=0.55).contains(&st.phys_def));
            assert!((0.0..=0.55).contains(&st.elem_def));
            assert!((0.0..=0.70).contains(&st.bleed_res));
            assert!(st.poise_bonus >= 10.0);
        }
        assert_eq!(ArmorId::from_index(ARMOR_COUNT), None);
    }

    #[test]
    fn equip_load_and_roll_tiers_scale_correctly() {
        let max_base = calc_max_equip_load(10);
        assert!((max_base - 34.0).abs() < 1e-4);
        assert!(calc_max_equip_load(20) > max_base);

        // Starter Tattered Shroud (3.5) + Forgotten Blade (4.5) = 8.0 / 34.0 = 23.5% -> Fast
        assert_eq!(compute_roll_tier(8.0, max_base), RollTier::Fast);
        // Ashen Knight Plate (12.0) + Forgotten Blade (4.5) = 16.5 / 34.0 = 48.5% -> Mid
        assert_eq!(compute_roll_tier(16.5, max_base), RollTier::Mid);
        // Black Iron Juggernaut (24.0) + Greatsword (12.0) = 36.0 / 34.0 = 105.8% -> Fat
        assert_eq!(compute_roll_tier(36.0, max_base), RollTier::Fat);

        assert!(RollTier::Fast.iframe_sec() > RollTier::Mid.iframe_sec());
        assert!(RollTier::Mid.iframe_sec() > RollTier::Fat.iframe_sec());
        assert!(RollTier::Fast.duration_ms() < RollTier::Mid.duration_ms());
        assert!(RollTier::Mid.duration_ms() < RollTier::Fat.duration_ms());
    }
}
