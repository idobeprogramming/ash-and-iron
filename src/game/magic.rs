//! Full Ray-Traced Magic System: 12 Chargeable Spells across 3 Schools
//! (Sorceries [INT], Pyromancies [INT+FTH], and Ash Miracles [FTH]),
//! dynamic RT spell lighting, FP costs, catalyst bonuses, and attunement.

use crate::engine::terminal::Rgb;
use crate::game::weapons::{stat_curve, DamageType, ElementKind, StatusKind};
use serde::{Deserialize, Serialize};

pub const SPELL_COUNT: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpellSchool {
    Sorcery,
    Pyromancy,
    Miracle,
}

impl SpellSchool {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sorcery => "Sorcery",
            Self::Pyromancy => "Pyromancy",
            Self::Miracle => "Ash Miracle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpellDelivery {
    Projectile,
    BurstFan3,
    ExplosiveOrb,
    MeleeSweep,
    GroundWave,
    RadialBlast,
    SelfHeal,
    SelfBuff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum SpellId {
    // Sorceries (0..=3, INT)
    #[default]
    PaleSoulBolt = 0,
    SoulGreatsword = 1,
    CometSpear = 2,
    HomingCrystalOrbs = 3,
    // Pyromancies (4..=7, INT+FTH)
    VolcanicFireball = 4,
    FlameCombustion = 5,
    ChaosLavaSurge = 6,
    FlameWhip = 7,
    // Ash Miracles (8..=11, FTH)
    SacredHeal = 8,
    LightningSpear = 9,
    IronFleshVow = 10,
    WrathOfAsh = 11,
}

impl SpellId {
    pub const ALL: [Self; SPELL_COUNT] = [
        Self::PaleSoulBolt,
        Self::SoulGreatsword,
        Self::CometSpear,
        Self::HomingCrystalOrbs,
        Self::VolcanicFireball,
        Self::FlameCombustion,
        Self::ChaosLavaSurge,
        Self::FlameWhip,
        Self::SacredHeal,
        Self::LightningSpear,
        Self::IronFleshVow,
        Self::WrathOfAsh,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < SPELL_COUNT {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    #[inline]
    pub const fn stats(self) -> &'static SpellStats {
        &SPELL_TABLE[self.index()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpellStats {
    pub id: SpellId,
    pub school: SpellSchool,
    pub delivery: SpellDelivery,
    pub name: &'static str,
    pub lore: &'static str,
    pub fp_cost: f32,
    pub stamina_cost: f32,
    pub req_int: u32,
    pub req_fth: u32,
    pub base_power: f32,
    pub poise_damage: f32,
    pub range: f32,
    pub projectile_speed: f32,
    pub cast_ms: u32,
    pub max_charge_ms: u32,
    pub damage_type: DamageType,
    pub element: ElementKind,
    pub status: Option<(StatusKind, f32)>,
    pub light_color: Rgb,
    pub light_radius: f32,
}

const SPELL_TABLE: [SpellStats; SPELL_COUNT] = [
    // 0: Pale Soul Bolt (Sorcery)
    SpellStats {
        id: SpellId::PaleSoulBolt,
        school: SpellSchool::Sorcery,
        delivery: SpellDelivery::Projectile,
        name: "Pale Soul Bolt",
        lore: "Swift lance of starlit ash-soul. Hold to overcharge into a brighter, high-impact ray-traced bolt.",
        fp_cost: 10.0,
        stamina_cost: 12.0,
        req_int: 10,
        req_fth: 0,
        base_power: 46.0,
        poise_damage: 18.0,
        range: 24.0,
        projectile_speed: 24.0,
        cast_ms: 210,
        max_charge_ms: 750,
        damage_type: DamageType::Arcane,
        element: ElementKind::Frost,
        status: Some((StatusKind::Frost, 18.0)),
        light_color: Rgb::PALE_FLAME,
        light_radius: 9.0,
    },
    // 1: Soul Greatsword (Sorcery)
    SpellStats {
        id: SpellId::SoulGreatsword,
        school: SpellSchool::Sorcery,
        delivery: SpellDelivery::MeleeSweep,
        name: "Soul Greatsword",
        lore: "Conjure a colossal 4m crescent blade of solidified starlight that cleaves cleanly through stone walls and crowds.",
        fp_cost: 18.0,
        stamina_cost: 22.0,
        req_int: 14,
        req_fth: 0,
        base_power: 76.0,
        poise_damage: 44.0,
        range: 4.3,
        projectile_speed: 0.0,
        cast_ms: 260,
        max_charge_ms: 820,
        damage_type: DamageType::Arcane,
        element: ElementKind::Light,
        status: None,
        light_color: Rgb::PALE_FLAME,
        light_radius: 12.0,
    },
    // 2: Comet Spear (Sorcery)
    SpellStats {
        id: SpellId::CometSpear,
        school: SpellSchool::Sorcery,
        delivery: SpellDelivery::Projectile,
        name: "Comet Spear",
        lore: "High-archive starlight javelin fired at blistering speed. Shatters guards and lights entire corridors as it streaks past.",
        fp_cost: 24.0,
        stamina_cost: 20.0,
        req_int: 18,
        req_fth: 0,
        base_power: 96.0,
        poise_damage: 48.0,
        range: 30.0,
        projectile_speed: 34.0,
        cast_ms: 280,
        max_charge_ms: 900,
        damage_type: DamageType::Arcane,
        element: ElementKind::Light,
        status: Some((StatusKind::Frost, 28.0)),
        light_color: Rgb::FLASH_WHITE,
        light_radius: 13.0,
    },
    // 3: Homing Crystal Orbs (Sorcery)
    SpellStats {
        id: SpellId::HomingCrystalOrbs,
        school: SpellSchool::Sorcery,
        delivery: SpellDelivery::BurstFan3,
        name: "Homing Crystal Orbs",
        lore: "Unleash a 3-orb volley of crystalline soul sparks that fan forward to catch agile phantoms.",
        fp_cost: 20.0,
        stamina_cost: 18.0,
        req_int: 13,
        req_fth: 0,
        base_power: 36.0, // x3 orbs!
        poise_damage: 16.0,
        range: 20.0,
        projectile_speed: 20.0,
        cast_ms: 240,
        max_charge_ms: 780,
        damage_type: DamageType::Arcane,
        element: ElementKind::Frost,
        status: Some((StatusKind::Frost, 20.0)),
        light_color: Rgb::PALE_FLAME,
        light_radius: 10.0,
    },
    // 4: Volcanic Fireball (Pyromancy)
    SpellStats {
        id: SpellId::VolcanicFireball,
        school: SpellSchool::Pyromancy,
        delivery: SpellDelivery::ExplosiveOrb,
        name: "Volcanic Fireball",
        lore: "Hurl a blazing sphere of caldera magma that detonates on impact, scorching foes and leaving a burning fire patch.",
        fp_cost: 14.0,
        stamina_cost: 16.0,
        req_int: 9,
        req_fth: 11,
        base_power: 68.0,
        poise_damage: 34.0,
        range: 20.0,
        projectile_speed: 17.0,
        cast_ms: 230,
        max_charge_ms: 820,
        damage_type: DamageType::Arcane,
        element: ElementKind::Fire,
        status: Some((StatusKind::Burn, 48.0)),
        light_color: Rgb::EMBER,
        light_radius: 13.0,
    },
    // 5: Flame Combustion (Pyromancy)
    SpellStats {
        id: SpellId::FlameCombustion,
        school: SpellSchool::Pyromancy,
        delivery: SpellDelivery::MeleeSweep,
        name: "Flame Combustion",
        lore: "Snap an instantaneous roaring detonation from the palm to break close-range pressure and crack iron armor.",
        fp_cost: 12.0,
        stamina_cost: 14.0,
        req_int: 8,
        req_fth: 10,
        base_power: 62.0,
        poise_damage: 38.0,
        range: 2.8,
        projectile_speed: 0.0,
        cast_ms: 140,
        max_charge_ms: 600,
        damage_type: DamageType::Arcane,
        element: ElementKind::Fire,
        status: Some((StatusKind::Burn, 42.0)),
        light_color: Rgb::EMBER,
        light_radius: 10.0,
    },
    // 6: Chaos Lava Surge (Pyromancy)
    SpellStats {
        id: SpellId::ChaosLavaSurge,
        school: SpellSchool::Pyromancy,
        delivery: SpellDelivery::GroundWave,
        name: "Chaos Lava Surge",
        lore: "Forbidden Ashcrown volcano incantation. Sends a roaring wave of molten lava forward that leaves blazing craters.",
        fp_cost: 26.0,
        stamina_cost: 24.0,
        req_int: 14,
        req_fth: 16,
        base_power: 104.0,
        poise_damage: 58.0,
        range: 12.0,
        projectile_speed: 14.0,
        cast_ms: 300,
        max_charge_ms: 920,
        damage_type: DamageType::Arcane,
        element: ElementKind::Fire,
        status: Some((StatusKind::Burn, 65.0)),
        light_color: Rgb::EMBER,
        light_radius: 15.0,
    },
    // 7: Flame Whip (Pyromancy)
    SpellStats {
        id: SpellId::FlameWhip,
        school: SpellSchool::Pyromancy,
        delivery: SpellDelivery::MeleeSweep,
        name: "Flame Whip",
        lore: "Lash a 4.4m ribbon of roaring cinder flame in a wide frontal sweep that ignites entire packs.",
        fp_cost: 18.0,
        stamina_cost: 20.0,
        req_int: 10,
        req_fth: 13,
        base_power: 72.0,
        poise_damage: 32.0,
        range: 4.4,
        projectile_speed: 0.0,
        cast_ms: 210,
        max_charge_ms: 780,
        damage_type: DamageType::Slash,
        element: ElementKind::Fire,
        status: Some((StatusKind::Burn, 50.0)),
        light_color: Rgb::EMBER,
        light_radius: 11.0,
    },
    // 8: Sacred Heal (Ash Miracle)
    SpellStats {
        id: SpellId::SacredHeal,
        school: SpellSchool::Miracle,
        delivery: SpellDelivery::SelfHeal,
        name: "Sacred Heal",
        lore: "Templar ash-prayer that knits wounds in golden light, restoring vitality and purging arterial Bleed.",
        fp_cost: 20.0,
        stamina_cost: 18.0,
        req_int: 0,
        req_fth: 12,
        base_power: 75.0,
        poise_damage: 0.0,
        range: 0.0,
        projectile_speed: 0.0,
        cast_ms: 340,
        max_charge_ms: 850,
        damage_type: DamageType::Arcane,
        element: ElementKind::Light,
        status: None,
        light_color: Rgb::GOLD,
        light_radius: 11.0,
    },
    // 9: Lightning Spear (Ash Miracle)
    SpellStats {
        id: SpellId::LightningSpear,
        school: SpellSchool::Miracle,
        delivery: SpellDelivery::Projectile,
        name: "Lightning Spear",
        lore: "Hurl a blinding bolt of golden sunlight. Deals bonus shock damage against water-soaked or iron-armored foes.",
        fp_cost: 18.0,
        stamina_cost: 16.0,
        req_int: 0,
        req_fth: 14,
        base_power: 78.0,
        poise_damage: 42.0,
        range: 28.0,
        projectile_speed: 36.0,
        cast_ms: 220,
        max_charge_ms: 800,
        damage_type: DamageType::Thrust,
        element: ElementKind::Light,
        status: Some((StatusKind::Blind, 35.0)),
        light_color: Rgb::GOLD,
        light_radius: 14.0,
    },
    // 10: Iron Flesh Vow (Ash Miracle)
    SpellStats {
        id: SpellId::IronFleshVow,
        school: SpellSchool::Miracle,
        delivery: SpellDelivery::SelfBuff,
        name: "Iron Flesh Vow",
        lore: "Bind an oath of iron for 30 seconds, reducing incoming damage by 25% and reinforcing stagger Poise.",
        fp_cost: 22.0,
        stamina_cost: 16.0,
        req_int: 0,
        req_fth: 14,
        base_power: 30.0, // seconds duration
        poise_damage: 0.0,
        range: 0.0,
        projectile_speed: 0.0,
        cast_ms: 280,
        max_charge_ms: 700,
        damage_type: DamageType::Arcane,
        element: ElementKind::Light,
        status: None,
        light_color: Rgb::GOLD,
        light_radius: 9.0,
    },
    // 11: Wrath of Ash (Ash Miracle)
    SpellStats {
        id: SpellId::WrathOfAsh,
        school: SpellSchool::Miracle,
        delivery: SpellDelivery::RadialBlast,
        name: "Wrath of Ash",
        lore: "Detonate a blinding 360-degree shockwave of golden ash light that exposes shadow creatures and crushes enemy poise.",
        fp_cost: 26.0,
        stamina_cost: 24.0,
        req_int: 0,
        req_fth: 18,
        base_power: 92.0,
        poise_damage: 72.0,
        range: 5.5,
        projectile_speed: 0.0,
        cast_ms: 240,
        max_charge_ms: 850,
        damage_type: DamageType::Strike,
        element: ElementKind::Light,
        status: Some((StatusKind::Blind, 50.0)),
        light_color: Rgb::FLASH_WHITE,
        light_radius: 18.0,
    },
];

/// Computes final spell power/healing scaling with INT/FTH, equipped Catalyst (`1.25x`),
/// and Hold-to-Charge (`1.0x..1.65x`).
pub fn compute_spell_power(
    spell: SpellId,
    int_stat: u32,
    fth_stat: u32,
    has_catalyst: bool,
    charge_ratio_pct: u8,
) -> f32 {
    let st = spell.stats();
    let scaling = match st.school {
        SpellSchool::Sorcery => stat_curve(int_stat) * 1.15,
        SpellSchool::Pyromancy => (stat_curve(int_stat) + stat_curve(fth_stat)) * 0.65,
        SpellSchool::Miracle => stat_curve(fth_stat) * 1.15,
    };
    let cat_mult = if has_catalyst { 1.25 } else { 1.0 };
    let charge_mult = 1.0 + 0.65 * (charge_ratio_pct.min(100) as f32 / 100.0);
    st.base_power * (1.0 + 0.60 * scaling) * cat_mult * charge_mult
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_twelve_spells_are_valid_ascii_and_scale_with_stats_and_charge() {
        assert_eq!(SpellId::ALL.len(), SPELL_COUNT);
        for (i, &sid) in SpellId::ALL.iter().enumerate() {
            assert_eq!(sid.index(), i);
            assert_eq!(SpellId::from_index(i), Some(sid));
            let st = sid.stats();
            assert!(st.name.is_ascii() && !st.name.is_empty());
            assert!(st.lore.is_ascii() && !st.lore.is_empty());
            assert!(st.fp_cost > 0.0);
            let p_low = compute_spell_power(sid, 10, 10, false, 0);
            let p_high = compute_spell_power(sid, 35, 35, true, 100);
            assert!(p_high > p_low * 2.0, "Spell {:?} must scale strongly with stats, catalyst, and charge", sid);
        }
    }
}
