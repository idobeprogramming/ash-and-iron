//! 7 Attackable Shields (with STR-scaled Shield Bash/Slam damage, Bleed/Fire
//! effects, parry windows, and block mitigation), 2 Spell Catalysts, and the
//! symmetrical `HandEquipment` enum for independent Left & Right hand combat.

use crate::engine::terminal::Rgb;
use crate::game::weapons::{
    stat_curve, temper_damage_multiplier, DamageType, ElementKind, StatusKind, WeaponId,
};
use serde::{Deserialize, Serialize};

pub const SHIELD_COUNT: usize = 7;
pub const CATALYST_COUNT: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum ShieldId {
    TatteredBuckler = 0,
    AshwoodRoundShield = 1,
    #[default]
    IronKiteShield = 2,
    SpikedBoneShield = 3,
    SilverCrestShield = 4,
    TowerGreatshield = 5,
    ObsidianCalderaGreatshield = 6,
}

impl ShieldId {
    pub const ALL: [Self; SHIELD_COUNT] = [
        Self::TatteredBuckler,
        Self::AshwoodRoundShield,
        Self::IronKiteShield,
        Self::SpikedBoneShield,
        Self::SilverCrestShield,
        Self::TowerGreatshield,
        Self::ObsidianCalderaGreatshield,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < SHIELD_COUNT {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    #[inline]
    pub const fn stats(self) -> &'static ShieldStats {
        &SHIELD_TABLE[self.index()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShieldStats {
    pub id: ShieldId,
    pub name: &'static str,
    pub lore: &'static str,
    pub weight: f32,
    pub phys_block: f32,
    pub elem_block: f32,
    pub guard_stamina_mult: f32,
    pub parry_window_ms: u32,
    pub bash_damage: f32,
    pub bash_poise: f32,
    pub bash_stamina: f32,
    pub bash_damage_type: DamageType,
    pub bash_element: ElementKind,
    pub bash_status: Option<(StatusKind, f32)>,
    pub bash_shockwave_radius: f32,
    pub is_greatshield: bool,
    pub emits_light: bool,
    pub light_color: Rgb,
    pub light_radius: f32,
}

const SHIELD_TABLE: [ShieldStats; SHIELD_COUNT] = [
    // 0: Tattered Buckler
    ShieldStats {
        id: ShieldId::TatteredBuckler,
        name: "Tattered Buckler",
        lore: "Small iron-rimmed dueling buckler. Modest block, yet grants a generous 300ms parry window and crisp jab bash.",
        weight: 2.2,
        phys_block: 0.68,
        elem_block: 0.45,
        guard_stamina_mult: 1.15,
        parry_window_ms: 300,
        bash_damage: 20.0,
        bash_poise: 18.0,
        bash_stamina: 14.0,
        bash_damage_type: DamageType::Strike,
        bash_element: ElementKind::Physical,
        bash_status: None,
        bash_shockwave_radius: 0.0,
        is_greatshield: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
    },
    // 1: Ashwood Round Shield
    ShieldStats {
        id: ShieldId::AshwoodRoundShield,
        name: "Ashwood Round Shield",
        lore: "Light charred-oak bossed shield favored by summit scouts. Dependable all-around guard and fast shield bash.",
        weight: 3.5,
        phys_block: 0.78,
        elem_block: 0.58,
        guard_stamina_mult: 1.0,
        parry_window_ms: 250,
        bash_damage: 26.0,
        bash_poise: 24.0,
        bash_stamina: 16.0,
        bash_damage_type: DamageType::Strike,
        bash_element: ElementKind::Physical,
        bash_status: None,
        bash_shockwave_radius: 0.0,
        is_greatshield: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
    },
    // 2: Iron Kite Shield
    ShieldStats {
        id: ShieldId::IronKiteShield,
        name: "Iron Kite Shield",
        lore: "Heater-forged infantry shield scarred by crypt sieges. Absorbs 90% of physical blows and bashes with solid steel weight.",
        weight: 5.5,
        phys_block: 0.90,
        elem_block: 0.65,
        guard_stamina_mult: 0.85,
        parry_window_ms: 220,
        bash_damage: 34.0,
        bash_poise: 32.0,
        bash_stamina: 20.0,
        bash_damage_type: DamageType::Strike,
        bash_element: ElementKind::Physical,
        bash_status: None,
        bash_shockwave_radius: 0.0,
        is_greatshield: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
    },
    // 3: Spiked Bone Shield
    ShieldStats {
        id: ShieldId::SpikedBoneShield,
        name: "Spiked Bone Shield",
        lore: "Barbed catacomb targe studded with sharpened femur spikes. Shield Bash impales enemies for heavy Bleed buildup.",
        weight: 4.8,
        phys_block: 0.84,
        elem_block: 0.55,
        guard_stamina_mult: 0.92,
        parry_window_ms: 230,
        bash_damage: 42.0,
        bash_poise: 34.0,
        bash_stamina: 20.0,
        bash_damage_type: DamageType::Thrust,
        bash_element: ElementKind::Physical,
        bash_status: Some((StatusKind::Bleed, 38.0)),
        bash_shockwave_radius: 0.0,
        is_greatshield: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
    },
    // 4: Silver Crest Shield
    ShieldStats {
        id: ShieldId::SilverCrestShield,
        name: "Silver Crest Shield",
        lore: "Mirror-polished silver ward forged for royal duelists. Reflects ray-traced light and blunts arcane & frost magic.",
        weight: 5.2,
        phys_block: 0.88,
        elem_block: 0.86,
        guard_stamina_mult: 0.82,
        parry_window_ms: 240,
        bash_damage: 36.0,
        bash_poise: 32.0,
        bash_stamina: 19.0,
        bash_damage_type: DamageType::Strike,
        bash_element: ElementKind::Light,
        bash_status: None,
        bash_shockwave_radius: 0.0,
        is_greatshield: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
    },
    // 5: Tower Greatshield
    ShieldStats {
        id: ShieldId::TowerGreatshield,
        name: "Tower Greatshield",
        lore: "Slab-thick fortress door of riveted black iron. Nearly impervious to physical strikes; its Shield Slam sends out a crushing shockwave.",
        weight: 13.5,
        phys_block: 0.98,
        elem_block: 0.72,
        guard_stamina_mult: 0.48,
        parry_window_ms: 140,
        bash_damage: 58.0,
        bash_poise: 64.0,
        bash_stamina: 30.0,
        bash_damage_type: DamageType::Strike,
        bash_element: ElementKind::Physical,
        bash_status: None,
        bash_shockwave_radius: 2.6,
        is_greatshield: true,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
    },
    // 6: Obsidian Caldera Greatshield
    ShieldStats {
        id: ShieldId::ObsidianCalderaGreatshield,
        name: "Obsidian Caldera Greatshield",
        lore: "Volcanic monolith shield veined with living magma. Blocks inferno flames and erupts a fiery shockwave on Shield Slam.",
        weight: 15.0,
        phys_block: 0.96,
        elem_block: 0.92,
        guard_stamina_mult: 0.45,
        parry_window_ms: 140,
        bash_damage: 66.0,
        bash_poise: 70.0,
        bash_stamina: 32.0,
        bash_damage_type: DamageType::Strike,
        bash_element: ElementKind::Fire,
        bash_status: Some((StatusKind::Burn, 44.0)),
        bash_shockwave_radius: 3.1,
        is_greatshield: true,
        emits_light: true,
        light_color: Rgb::EMBER,
        light_radius: 7.5,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum CatalystId {
    #[default]
    PaleGlintStaff = 0,
    EmberAshTalisman = 1,
}

impl CatalystId {
    pub const ALL: [Self; CATALYST_COUNT] = [Self::PaleGlintStaff, Self::EmberAshTalisman];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PaleGlintStaff => "Pale Glint Staff",
            Self::EmberAshTalisman => "Ember Ash Talisman",
        }
    }

    #[inline]
    pub const fn weight(self) -> f32 {
        match self {
            Self::PaleGlintStaff => 2.5,
            Self::EmberAshTalisman => 1.0,
        }
    }

    #[inline]
    pub const fn spell_power_mult(self) -> f32 {
        1.25
    }
}

/// Symmetrical equipment slot usable in either the Left Hand or Right Hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandEquipment {
    Weapon(WeaponId),
    Shield(ShieldId),
    Catalyst(CatalystId),
    Empty,
}

impl Default for HandEquipment {
    fn default() -> Self {
        Self::Shield(ShieldId::IronKiteShield)
    }
}

impl HandEquipment {
    pub fn weight(self) -> f32 {
        match self {
            Self::Weapon(w) => w.stats().weight,
            Self::Shield(s) => s.stats().weight,
            Self::Catalyst(c) => c.weight(),
            Self::Empty => 0.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Weapon(w) => w.stats().name,
            Self::Shield(s) => s.stats().name,
            Self::Catalyst(c) => c.name(),
            Self::Empty => "Bare Fist",
        }
    }
}

/// Computes STR-scaled Shield Bash / Greatshield Slam damage and poise.
pub fn compute_shield_bash(
    shield: ShieldId,
    temper_level: u8,
    str_stat: u32,
) -> (f32, f32, DamageType, ElementKind, Option<(StatusKind, f32)>) {
    let s = shield.stats();
    let mult = temper_damage_multiplier(temper_level) * (1.0 + 0.55 * stat_curve(str_stat));
    (
        s.bash_damage * mult,
        s.bash_poise * (1.0 + 0.15 * stat_curve(str_stat)),
        s.bash_damage_type,
        s.bash_element,
        s.bash_status,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_seven_shields_are_valid_ascii_and_deal_scaled_bash_damage() {
        assert_eq!(ShieldId::ALL.len(), SHIELD_COUNT);
        for (i, &sid) in ShieldId::ALL.iter().enumerate() {
            assert_eq!(sid.index(), i);
            assert_eq!(ShieldId::from_index(i), Some(sid));
            let st = sid.stats();
            assert!(st.name.is_ascii() && !st.name.is_empty());
            assert!(st.lore.is_ascii() && !st.lore.is_empty());
            assert!(st.phys_block > 0.5 && st.phys_block <= 1.0);
            let (dmg_low, poise_low, _, _, _) = compute_shield_bash(sid, 0, 10);
            let (dmg_high, _, _, _, _) = compute_shield_bash(sid, 3, 35);
            assert!(dmg_low >= 18.0 && poise_low >= 15.0);
            assert!(dmg_high > dmg_low * 1.3);
        }
        assert_eq!(
            ShieldId::SpikedBoneShield.stats().bash_status.map(|(s, _)| s),
            Some(StatusKind::Bleed)
        );
        assert!(ShieldId::ObsidianCalderaGreatshield.stats().emits_light);
    }
}
