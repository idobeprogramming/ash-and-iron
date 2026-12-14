//! Weapon categories, 31 weapons (Straight Swords, Greatswords, Daggers, Polearms,
//! Great Hammers, Whips, Light-to-Heavy Ranged Bows & Crossbows, and 6 Bloodborne-style
//! Transforming Trick Weapons), Weapon Arts on every weapon, +0..+5 Tempering, and
//! stat/resin damage calculations for Ash & Iron.

use crate::engine::terminal::Rgb;
use crate::game::items::{
    ResinBuff, RESIN_BLEED_BUILDUP, RESIN_BLOOD_DAMAGE_BONUS, RESIN_ELEMENT_DAMAGE_BONUS,
    RESIN_ELEMENT_STATUS_BUILDUP,
};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const WEAPON_COUNT: usize = 44;
/// Weapons of the hand-written table; the rest are unique variants (see [`unique_weapon`]).
const CORE_WEAPON_COUNT: usize = 31;
pub const BASE_WEAPON_COUNT: usize = 12;
/// Highest reinforcement of a regular weapon (Elden Ring: `+25`).
pub const MAX_TEMPER_LEVEL: u8 = 25;
/// Highest reinforcement of a somber weapon (uniques, boss weapons) and of shields.
pub const MAX_SOMBER_LEVEL: u8 = 10;
/// Weight of attribute scaling in attack rating (Elden Ring-strong stat investment).
const SCALING_WEIGHT: f32 = 0.9;

const GREATSWORD_ARC_RAD: f32 = 165.0 * PI / 180.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeaponCategory {
    StraightSword,
    Greatsword,
    Dagger,
    Polearm,
    GreatHammer,
    ArcaneCrossbow,
    Whip,
    RangedBow,
}

impl WeaponCategory {
    pub const fn label(self) -> &'static str {
        match self {
            WeaponCategory::StraightSword => "Straight Sword",
            WeaponCategory::Greatsword => "Greatsword",
            WeaponCategory::Dagger => "Dagger",
            WeaponCategory::Polearm => "Polearm",
            WeaponCategory::GreatHammer => "Great Hammer",
            WeaponCategory::ArcaneCrossbow => "Arcane / Crossbow",
            WeaponCategory::Whip => "Whip",
            WeaponCategory::RangedBow => "Bow / Greatbow",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageType {
    Slash,
    Thrust,
    Strike,
    Arcane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementKind {
    Physical,
    Fire,
    Frost,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatusKind {
    Bleed,
    Burn,
    Frost,
    Blind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ScalingGrade {
    None,
    E,
    D,
    C,
    B,
    A,
    S,
}

impl ScalingGrade {
    #[inline]
    pub const fn multiplier(self) -> f32 {
        match self {
            ScalingGrade::None => 0.0,
            ScalingGrade::E => 0.25,
            ScalingGrade::D => 0.45,
            ScalingGrade::C => 0.70,
            ScalingGrade::B => 0.95,
            ScalingGrade::A => 1.25,
            ScalingGrade::S => 1.60,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            ScalingGrade::None => "-",
            ScalingGrade::E => "E",
            ScalingGrade::D => "D",
            ScalingGrade::C => "C",
            ScalingGrade::B => "B",
            ScalingGrade::A => "A",
            ScalingGrade::S => "S",
        }
    }

    #[inline]
    pub const fn boost(self, steps: u8) -> Self {
        let mut cur = self;
        let mut rem = steps;
        while rem > 0 {
            cur = match cur {
                ScalingGrade::None => ScalingGrade::D,
                ScalingGrade::E => ScalingGrade::D,
                ScalingGrade::D => ScalingGrade::C,
                ScalingGrade::C => ScalingGrade::B,
                ScalingGrade::B => ScalingGrade::A,
                ScalingGrade::A | ScalingGrade::S => ScalingGrade::S,
            };
            rem -= 1;
        }
        cur
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum WeaponInfusion {
    #[default]
    Standard = 0,
    Heavy = 1,
    Keen = 2,
    Pale = 3,
    Flame = 4,
    Blood = 5,
}

impl WeaponInfusion {
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::Heavy,
        Self::Keen,
        Self::Pale,
        Self::Flame,
        Self::Blood,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Heavy => "Heavy (STR)",
            Self::Keen => "Keen (DEX)",
            Self::Pale => "Pale (INT/Frost)",
            Self::Flame => "Flame (FTH/Fire)",
            Self::Blood => "Blood (LCK/Bleed)",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Standard => Self::Heavy,
            Self::Heavy => Self::Keen,
            Self::Keen => Self::Pale,
            Self::Pale => Self::Flame,
            Self::Flame => Self::Blood,
            Self::Blood => Self::Standard,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmithingMaterial {
    IronShard,
    LargeIronShard,
    BlackIronChunk,
    PaleAshSlab,
}

impl SmithingMaterial {
    pub const fn label(self) -> &'static str {
        match self {
            Self::IronShard => "Iron Shards",
            Self::LargeIronShard => "Large Shards",
            Self::BlackIronChunk => "Iron Chunks",
            Self::PaleAshSlab => "Pale Ash Slab",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum WeaponId {
    // Original Straight Swords (0..=1)
    #[default]
    ForgottenBlade = 0,
    WatchersSword = 1,
    // Original Greatswords (2..=3)
    RustedClaymore = 2,
    AshCleaver = 3,
    // Original Daggers (4..=5)
    BloodlettingDirk = 4,
    ExecutionersFangs = 5,
    // Original Polearms (6..=7)
    CryptSpear = 6,
    PenitentsScythe = 7,
    // Original Great Hammers (8..=9)
    OssuaryMaul = 8,
    SepulcherBreaker = 9,
    // Original Arcane / Crossbows (10..=11)
    CursedCenser = 10,
    BoneCrossbow = 11,
    // Original Unique Boss Weapons (12..=14; #14 is also Trick Weapon #1!)
    UmbralStiletto = 12,
    OssuaryGreathammer = 13,
    GreatswordOfThePaleFlame = 14,
    // Expanded Daggers (15..=17)
    ParryingMisericorde = 15,
    GlacialIcepick = 16,
    ObsidianKris = 17,
    // Dedicated Whips (18..=20)
    ThornedBloodWhip = 18,
    CinderFlameWhip = 19,
    PaleAbyssalLash = 20,
    // Light-to-Heavy Ranged Weapons (21..=25)
    HuntersShortbow = 21,
    RepeatingCrossbow = 22,
    FrostpeakLongbow = 23,
    BlackIronGreatbow = 24,
    VolcanicSiegeArbalest = 25,
    // Bloodborne-Style Transforming Trick Weapons (26..=30; #29 is Boss #3 Ignis drop!)
    SawCleaver = 26,
    TombstoneHammer = 27,
    BurialScythe = 28,
    CalderaTwinEdge = 29,
    ThreadedIronCane = 30,
    // Unique weapons of the open world (31..=36): legend drops and secret vaults.
    StormcallerGlaive = 31,
    EmberwyrmFang = 32,
    MirewitchKris = 33,
    DrownedKingsAnchor = 34,
    SunpiercerLongbow = 35,
    GallowsropeLash = 36,
    // Haunted manor, danger zones and the Crownguard (37..=43).
    WidowsCandleblade = 37,
    NightfallKatana = 38,
    GravewardenHalberd = 39,
    ColossusCleaver = 40,
    StormbreakerAxe = 41,
    HollowmereRapier = 42,
    PhantomCenser = 43,
}

impl WeaponId {
    pub const COUNT: usize = WEAPON_COUNT;

    pub const ALL: [WeaponId; WEAPON_COUNT] = [
        WeaponId::ForgottenBlade,
        WeaponId::WatchersSword,
        WeaponId::RustedClaymore,
        WeaponId::AshCleaver,
        WeaponId::BloodlettingDirk,
        WeaponId::ExecutionersFangs,
        WeaponId::CryptSpear,
        WeaponId::PenitentsScythe,
        WeaponId::OssuaryMaul,
        WeaponId::SepulcherBreaker,
        WeaponId::CursedCenser,
        WeaponId::BoneCrossbow,
        WeaponId::UmbralStiletto,
        WeaponId::OssuaryGreathammer,
        WeaponId::GreatswordOfThePaleFlame,
        WeaponId::ParryingMisericorde,
        WeaponId::GlacialIcepick,
        WeaponId::ObsidianKris,
        WeaponId::ThornedBloodWhip,
        WeaponId::CinderFlameWhip,
        WeaponId::PaleAbyssalLash,
        WeaponId::HuntersShortbow,
        WeaponId::RepeatingCrossbow,
        WeaponId::FrostpeakLongbow,
        WeaponId::BlackIronGreatbow,
        WeaponId::VolcanicSiegeArbalest,
        WeaponId::SawCleaver,
        WeaponId::TombstoneHammer,
        WeaponId::BurialScythe,
        WeaponId::CalderaTwinEdge,
        WeaponId::ThreadedIronCane,
        WeaponId::StormcallerGlaive,
        WeaponId::EmberwyrmFang,
        WeaponId::MirewitchKris,
        WeaponId::DrownedKingsAnchor,
        WeaponId::SunpiercerLongbow,
        WeaponId::GallowsropeLash,
        WeaponId::WidowsCandleblade,
        WeaponId::NightfallKatana,
        WeaponId::GravewardenHalberd,
        WeaponId::ColossusCleaver,
        WeaponId::StormbreakerAxe,
        WeaponId::HollowmereRapier,
        WeaponId::PhantomCenser,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < WEAPON_COUNT {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    #[inline]
    pub const fn is_boss_weapon(self) -> bool {
        matches!(
            self,
            WeaponId::UmbralStiletto
                | WeaponId::OssuaryGreathammer
                | WeaponId::GreatswordOfThePaleFlame
                | WeaponId::CalderaTwinEdge
        )
    }

    /// One-of-a-kind weapons won from the open world's legends and secret vaults.
    #[inline]
    pub const fn is_unique(self) -> bool {
        self.index() >= CORE_WEAPON_COUNT
    }

    /// Hand-written weapon whose mesh and moveset this one builds on.
    #[inline]
    pub const fn base_weapon(self) -> WeaponId {
        match self {
            WeaponId::StormcallerGlaive => WeaponId::CryptSpear,
            WeaponId::EmberwyrmFang => WeaponId::RustedClaymore,
            WeaponId::MirewitchKris => WeaponId::BloodlettingDirk,
            WeaponId::DrownedKingsAnchor => WeaponId::OssuaryMaul,
            WeaponId::SunpiercerLongbow => WeaponId::FrostpeakLongbow,
            WeaponId::GallowsropeLash => WeaponId::ThornedBloodWhip,
            WeaponId::WidowsCandleblade | WeaponId::NightfallKatana => WeaponId::WatchersSword,
            WeaponId::GravewardenHalberd => WeaponId::CryptSpear,
            WeaponId::ColossusCleaver => WeaponId::AshCleaver,
            WeaponId::StormbreakerAxe => WeaponId::OssuaryMaul,
            WeaponId::HollowmereRapier => WeaponId::ParryingMisericorde,
            WeaponId::PhantomCenser => WeaponId::CursedCenser,
            w => w,
        }
    }

    /// Somber weapons (uniques and boss weapons) reinforce to `+10` with rarer materials;
    /// regular ones go to `+25`. Both reach the same damage at their cap.
    #[inline]
    pub const fn is_somber(self) -> bool {
        self.is_unique()
            || matches!(
                self,
                WeaponId::UmbralStiletto
                    | WeaponId::OssuaryGreathammer
                    | WeaponId::GreatswordOfThePaleFlame
                    | WeaponId::CalderaTwinEdge
                    | WeaponId::TombstoneHammer
                    | WeaponId::BurialScythe
            )
    }

    /// Reinforcement cap of this weapon.
    #[inline]
    pub const fn max_temper(self) -> u8 {
        if self.is_somber() {
            MAX_SOMBER_LEVEL
        } else {
            MAX_TEMPER_LEVEL
        }
    }

    #[inline]
    pub fn is_trick_weapon(self) -> bool {
        self.stats().trick_form.is_some()
    }

    #[inline]
    pub fn stats(self) -> &'static WeaponStats {
        &WEAPON_TABLE[self.index()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeaponArtKind {
    ShadowstepLunge,
    EarthshatterSlam,
    PaleIgnitionWave,
    QuickstepFlurry,
    BloodSlash,
    LionsClaw,
    WhipTempest,
    PiercingVolley,
    VolcanicEruption,
    FrostReap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponArtSpec {
    pub kind: WeaponArtKind,
    pub name: &'static str,
    pub description: &'static str,
    pub stamina_cost: f32,
    pub fp_cost: f32,
    pub damage_multiplier: f32,
    pub poise_damage: f32,
    pub range: f32,
    pub aoe_radius: f32,
    pub lunge_distance: f32,
    pub iframe_duration_sec: f32,
    pub status_effect: Option<(StatusKind, f32)>,
    pub element: ElementKind,
    pub shockwave: bool,
    pub flash_light_radius: f32,
    pub flash_light_duration_sec: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WeaponAnimStyle {
    #[default]
    StraightSword,
    GreatswordSweep,
    DaggerFlurry,
    PolearmThrust,
    PolearmReap,
    GreatHammerSlam,
    ArcaneCenser,
    CrossbowAim,
    WhipLash,
    BowDraw,
    TwinbladeFlurry,
}

/// Alternate transformed combat profile for Bloodborne-style Trick Weapons (`T` key).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrickFormSpec {
    pub transformed_name: &'static str,
    pub anim_style: WeaponAnimStyle,
    pub damage_type: DamageType,
    pub element: ElementKind,
    pub range: f32,
    pub swing_arc_rad: f32,
    pub damage_mult: f32,
    pub poise_mult: f32,
    pub stamina_mult: f32,
    pub windup_mult: f32,
    pub emits_light: bool,
    pub light_radius: f32,
    pub light_color: Rgb,
    pub trail_color: Rgb,
}

/// Blocking with the weapon itself (guarding without a shield, or while two-handing).
/// Weapons block worse than shields: lower absorption and a higher stamina cost per hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponGuardStats {
    /// Fraction of physical damage absorbed while guarding.
    pub phys_block: f32,
    /// Fraction of elemental / dark damage absorbed while guarding.
    pub elem_block: f32,
    /// Multiplier on the stamina a blocked hit costs (shields: 0.45 - 1.15).
    pub guard_stamina_mult: f32,
}

impl WeaponGuardStats {
    /// Two-handed guard: both hands brace the weapon (better absorption and stability).
    pub fn two_handed(self) -> Self {
        Self {
            phys_block: (self.phys_block + 0.12).min(0.85),
            elem_block: (self.elem_block + 0.06).min(0.70),
            guard_stamina_mult: (self.guard_stamina_mult * 0.80).max(0.70),
        }
    }

    /// Bare fists.
    pub const UNARMED: Self = Self { phys_block: 0.12, elem_block: 0.05, guard_stamina_mult: 2.0 };
}

impl WeaponId {
    /// Per-weapon blocking stats when the weapon itself is used to guard.
    pub const fn guard_stats(self) -> WeaponGuardStats {
        let (phys_block, elem_block, guard_stamina_mult) = match self {
            // Straight swords: solid all-round parrying blades.
            WeaponId::ForgottenBlade => (0.46, 0.22, 1.45),
            WeaponId::WatchersSword => (0.50, 0.26, 1.40),
            WeaponId::SawCleaver => (0.44, 0.20, 1.50),
            WeaponId::TombstoneHammer => (0.56, 0.24, 1.30),
            WeaponId::BurialScythe => (0.40, 0.20, 1.50),
            // Greatswords: broad blades, the best weapon guards.
            WeaponId::RustedClaymore => (0.60, 0.30, 1.25),
            WeaponId::AshCleaver => (0.64, 0.28, 1.20),
            WeaponId::GreatswordOfThePaleFlame => (0.62, 0.40, 1.20),
            WeaponId::CalderaTwinEdge => (0.55, 0.36, 1.30),
            // Daggers: deflect more than block.
            WeaponId::BloodlettingDirk => (0.28, 0.12, 1.75),
            WeaponId::ExecutionersFangs => (0.30, 0.12, 1.70),
            WeaponId::UmbralStiletto => (0.26, 0.14, 1.80),
            WeaponId::ParryingMisericorde => (0.36, 0.16, 1.55),
            WeaponId::GlacialIcepick => (0.27, 0.20, 1.75),
            WeaponId::ObsidianKris => (0.28, 0.18, 1.75),
            // Polearms: long hafts held across the body.
            WeaponId::CryptSpear => (0.48, 0.22, 1.40),
            WeaponId::PenitentsScythe => (0.42, 0.24, 1.45),
            // Great hammers: heavy hafts soak hits but drain stamina.
            WeaponId::OssuaryMaul => (0.62, 0.28, 1.25),
            WeaponId::SepulcherBreaker => (0.64, 0.30, 1.22),
            WeaponId::OssuaryGreathammer => (0.66, 0.30, 1.20),
            // Catalyst-weapons & whips: poor guards.
            WeaponId::CursedCenser => (0.30, 0.38, 1.60),
            WeaponId::ThornedBloodWhip => (0.18, 0.10, 1.90),
            WeaponId::CinderFlameWhip => (0.18, 0.16, 1.90),
            WeaponId::PaleAbyssalLash => (0.20, 0.18, 1.85),
            WeaponId::ThreadedIronCane => (0.34, 0.16, 1.60),
            // Bows & crossbows: the frame barely stops a blow.
            WeaponId::HuntersShortbow => (0.20, 0.08, 1.90),
            WeaponId::FrostpeakLongbow => (0.22, 0.10, 1.85),
            WeaponId::BlackIronGreatbow => (0.32, 0.12, 1.70),
            WeaponId::BoneCrossbow => (0.26, 0.12, 1.75),
            WeaponId::RepeatingCrossbow => (0.26, 0.12, 1.75),
            WeaponId::VolcanicSiegeArbalest => (0.40, 0.20, 1.55),
            // Uniques: a touch sturdier than their base weapons.
            WeaponId::StormcallerGlaive => (0.50, 0.34, 1.36),
            WeaponId::EmberwyrmFang => (0.62, 0.38, 1.22),
            WeaponId::MirewitchKris => (0.30, 0.20, 1.70),
            WeaponId::DrownedKingsAnchor => (0.66, 0.34, 1.20),
            WeaponId::SunpiercerLongbow => (0.24, 0.16, 1.80),
            WeaponId::GallowsropeLash => (0.20, 0.12, 1.85),
            WeaponId::WidowsCandleblade => (0.50, 0.36, 1.38),
            WeaponId::NightfallKatana => (0.46, 0.24, 1.42),
            WeaponId::GravewardenHalberd => (0.52, 0.26, 1.36),
            WeaponId::ColossusCleaver => (0.72, 0.34, 1.12),
            WeaponId::StormbreakerAxe => (0.62, 0.36, 1.24),
            WeaponId::HollowmereRapier => (0.34, 0.18, 1.58),
            WeaponId::PhantomCenser => (0.30, 0.42, 1.58),
        };
        WeaponGuardStats { phys_block, elem_block, guard_stamina_mult }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponStats {
    pub id: WeaponId,
    pub category: WeaponCategory,
    pub name: &'static str,
    pub lore: &'static str,
    pub weight: f32,
    pub anim_style: WeaponAnimStyle,
    pub damage_type: DamageType,
    pub element: ElementKind,
    pub base_damage: f32,
    pub str_scaling: ScalingGrade,
    pub dex_scaling: ScalingGrade,
    pub arc_scaling: ScalingGrade,
    pub req_str: u32,
    pub req_dex: u32,
    pub req_int: u32,
    pub req_fth: u32,
    pub stamina_cost: f32,
    pub heavy_stamina_cost: f32,
    pub heavy_damage_mult: f32,
    pub range: f32,
    pub swing_arc_rad: f32,
    pub windup_sec: f32,
    pub active_sec: f32,
    pub recovery_sec: f32,
    pub poise_damage: f32,
    pub armor_crack_mult: f32,
    pub hyper_armor: bool,
    pub bleed_buildup: f32,
    pub innate_status: Option<(StatusKind, f32)>,
    pub crit_multiplier: f32,
    pub sweet_spot_tip_mult: f32,
    pub is_ranged: bool,
    pub projectile_speed: f32,
    pub burst_count: u8,
    pub explosive_radius: f32,
    pub shockwave_radius: f32,
    pub emits_light: bool,
    pub light_radius: f32,
    pub light_color: Rgb,
    pub trail_color: Rgb,
    pub weapon_art: Option<WeaponArtSpec>,
    pub trick_form: Option<TrickFormSpec>,
}

impl WeaponStats {
    #[inline]
    pub fn active_anim_style(&self, transformed: bool) -> WeaponAnimStyle {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.anim_style;
            }
        }
        self.anim_style
    }

    #[inline]
    pub fn active_name(&self, transformed: bool) -> &'static str {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.transformed_name;
            }
        }
        self.name
    }

    #[inline]
    pub fn active_damage_type(&self, transformed: bool) -> DamageType {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.damage_type;
            }
        }
        self.damage_type
    }

    #[inline]
    pub fn active_element(&self, transformed: bool) -> ElementKind {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.element;
            }
        }
        self.element
    }

    #[inline]
    pub fn active_range(&self, transformed: bool) -> f32 {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.range;
            }
        }
        self.range
    }

    #[inline]
    pub fn active_swing_arc(&self, transformed: bool) -> f32 {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.swing_arc_rad;
            }
        }
        self.swing_arc_rad
    }

    #[inline]
    pub fn active_emits_light(&self, transformed: bool) -> Option<(Rgb, f32)> {
        if transformed {
            if let Some(tf) = self.trick_form {
                if tf.emits_light {
                    return Some((tf.light_color, tf.light_radius));
                }
            }
        }
        if self.emits_light {
            Some((self.light_color, self.light_radius))
        } else {
            None
        }
    }

    #[inline]
    pub fn active_trail_color(&self, transformed: bool) -> Rgb {
        if transformed {
            if let Some(tf) = self.trick_form {
                return tf.trail_color;
            }
        }
        self.trail_color
    }
}

const ART_QUICKSTEP_FLURRY: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::QuickstepFlurry,
    name: "Quickstep Flurry",
    description: "Dash forward with brief invulnerability and unleash a rapid lunging riposte.",
    stamina_cost: 22.0,
    fp_cost: 12.0,
    damage_multiplier: 1.55,
    poise_damage: 24.0,
    range: 3.1,
    aoe_radius: 0.0,
    lunge_distance: 3.2,
    iframe_duration_sec: 0.28,
    status_effect: None,
    element: ElementKind::Physical,
    shockwave: false,
    flash_light_radius: 0.0,
    flash_light_duration_sec: 0.0,
};

const ART_BLOOD_SLASH: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::BloodSlash,
    name: "Blood Slash",
    description: "Carve a wide crimson crescent wave that inflicts heavy Bleed buildup across foes.",
    stamina_cost: 26.0,
    fp_cost: 14.0,
    damage_multiplier: 1.70,
    poise_damage: 34.0,
    range: 4.2,
    aoe_radius: 2.2,
    lunge_distance: 1.6,
    iframe_duration_sec: 0.0,
    status_effect: Some((StatusKind::Bleed, 55.0)),
    element: ElementKind::Physical,
    shockwave: true,
    flash_light_radius: 0.0,
    flash_light_duration_sec: 0.0,
};

const ART_LIONS_CLAW: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::LionsClaw,
    name: "Lion's Claw",
    description: "Leap into an unstoppable downward cleaving somersault that shatters enemy poise.",
    stamina_cost: 32.0,
    fp_cost: 15.0,
    damage_multiplier: 1.85,
    poise_damage: 62.0,
    range: 3.6,
    aoe_radius: 2.0,
    lunge_distance: 2.8,
    iframe_duration_sec: 0.0,
    status_effect: None,
    element: ElementKind::Physical,
    shockwave: true,
    flash_light_radius: 0.0,
    flash_light_duration_sec: 0.0,
};

const ART_WHIP_TEMPEST: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::WhipTempest,
    name: "Whip Tempest",
    description: "Spin a 360-degree cyclone of crackling iron lashes that shreds surrounding enemies.",
    stamina_cost: 28.0,
    fp_cost: 14.0,
    damage_multiplier: 1.65,
    poise_damage: 30.0,
    range: 4.5,
    aoe_radius: 4.5,
    lunge_distance: 0.6,
    iframe_duration_sec: 0.0,
    status_effect: Some((StatusKind::Bleed, 42.0)),
    element: ElementKind::Physical,
    shockwave: true,
    flash_light_radius: 0.0,
    flash_light_duration_sec: 0.0,
};

const ART_PIERCING_VOLLEY: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::PiercingVolley,
    name: "Piercing Volley",
    description: "Loose a high-velocity fan of 3 armor-piercing bolts that stagger distant foes.",
    stamina_cost: 24.0,
    fp_cost: 12.0,
    damage_multiplier: 1.45,
    poise_damage: 32.0,
    range: 24.0,
    aoe_radius: 0.0,
    lunge_distance: 0.0,
    iframe_duration_sec: 0.0,
    status_effect: None,
    element: ElementKind::Physical,
    shockwave: false,
    flash_light_radius: 0.0,
    flash_light_duration_sec: 0.0,
};

const ART_VOLCANIC_ERUPTION: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::VolcanicEruption,
    name: "Volcanic Eruption",
    description: "Ignite the ground in a blazing caldera shockwave, scorching foes and casting firelight.",
    stamina_cost: 34.0,
    fp_cost: 18.0,
    damage_multiplier: 1.95,
    poise_damage: 54.0,
    range: 4.8,
    aoe_radius: 4.2,
    lunge_distance: 1.2,
    iframe_duration_sec: 0.0,
    status_effect: Some((StatusKind::Burn, 60.0)),
    element: ElementKind::Fire,
    shockwave: true,
    flash_light_radius: 9.0,
    flash_light_duration_sec: 2.5,
};

const ART_FROST_REAP: WeaponArtSpec = WeaponArtSpec {
    kind: WeaponArtKind::FrostReap,
    name: "Frost Reap",
    description: "Unleash a freezing glacial wave that chills flesh and shatters frostbitten defenses.",
    stamina_cost: 28.0,
    fp_cost: 15.0,
    damage_multiplier: 1.75,
    poise_damage: 38.0,
    range: 4.8,
    aoe_radius: 3.0,
    lunge_distance: 1.5,
    iframe_duration_sec: 0.0,
    status_effect: Some((StatusKind::Frost, 60.0)),
    element: ElementKind::Frost,
    shockwave: true,
    flash_light_radius: 6.5,
    flash_light_duration_sec: 1.5,
};

const CORE_TABLE: [WeaponStats; CORE_WEAPON_COUNT] = [
    // 0: Forgotten Blade (Straight Sword)
    WeaponStats {
        id: WeaponId::ForgottenBlade,
        category: WeaponCategory::StraightSword,
        name: "Forgotten Blade",
        lore: "Pitted iron arming sword drawn from an unmarked ash-grave. Balanced and dependable in desperate skirmishes.",
        weight: 4.5,
        anim_style: WeaponAnimStyle::StraightSword,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 38.0,
        str_scaling: ScalingGrade::C,
        dex_scaling: ScalingGrade::C,
        arc_scaling: ScalingGrade::None,
        req_str: 8,
        req_dex: 8,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 16.0,
        heavy_stamina_cost: 28.0,
        heavy_damage_mult: 1.45,
        range: 2.15,
        swing_arc_rad: 1.95,
        windup_sec: 0.14,
        active_sec: 0.12,
        recovery_sec: 0.22,
        poise_damage: 18.0,
        armor_crack_mult: 1.0,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.5,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: Some(ART_QUICKSTEP_FLURRY),
        trick_form: None,
    },
    // 1: Watcher's Sword (Straight Sword)
    WeaponStats {
        id: WeaponId::WatchersSword,
        category: WeaponCategory::StraightSword,
        name: "Watcher's Sword",
        lore: "Narrow tempered blade once carried by tower sentinels guarding the Sunken Basin causeway. Built for crisp lunging thrusts.",
        weight: 5.0,
        anim_style: WeaponAnimStyle::StraightSword,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 41.0,
        str_scaling: ScalingGrade::D,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::None,
        req_str: 9,
        req_dex: 12,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 15.0,
        heavy_stamina_cost: 26.0,
        heavy_damage_mult: 1.50,
        range: 2.25,
        swing_arc_rad: 1.75,
        windup_sec: 0.13,
        active_sec: 0.12,
        recovery_sec: 0.20,
        poise_damage: 17.0,
        armor_crack_mult: 1.0,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.6,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: Some(ART_QUICKSTEP_FLURRY),
        trick_form: None,
    },
    // 2: Rusted Claymore (Greatsword)
    WeaponStats {
        id: WeaponId::RustedClaymore,
        category: WeaponCategory::Greatsword,
        name: "Rusted Claymore",
        lore: "Two-handed crypt-warden greatsword stained with centuries of damp rust. Its sweeping 165 deg arcs cleave through crowds with poise.",
        weight: 12.0,
        anim_style: WeaponAnimStyle::GreatswordSweep,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 64.0,
        str_scaling: ScalingGrade::B,
        dex_scaling: ScalingGrade::D,
        arc_scaling: ScalingGrade::None,
        req_str: 11,
        req_dex: 10,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 28.0,
        heavy_stamina_cost: 44.0,
        heavy_damage_mult: 1.55,
        range: 2.65,
        swing_arc_rad: GREATSWORD_ARC_RAD,
        windup_sec: 0.28,
        active_sec: 0.16,
        recovery_sec: 0.34,
        poise_damage: 42.0,
        armor_crack_mult: 1.35,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.4,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::RUST,
        weapon_art: Some(ART_LIONS_CLAW),
        trick_form: None,
    },
    // 3: Ash Cleaver (Greatsword)
    WeaponStats {
        id: WeaponId::AshCleaver,
        category: WeaponCategory::Greatsword,
        name: "Ash Cleaver",
        lore: "Slab-forged execution slab quenched in kiln soot. Blunt weight turns wide swings into armor-cracking strikes.",
        weight: 13.5,
        anim_style: WeaponAnimStyle::GreatswordSweep,
        damage_type: DamageType::Strike,
        element: ElementKind::Physical,
        base_damage: 68.0,
        str_scaling: ScalingGrade::A,
        dex_scaling: ScalingGrade::E,
        arc_scaling: ScalingGrade::None,
        req_str: 15,
        req_dex: 9,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 30.0,
        heavy_stamina_cost: 48.0,
        heavy_damage_mult: 1.60,
        range: 2.55,
        swing_arc_rad: GREATSWORD_ARC_RAD,
        windup_sec: 0.30,
        active_sec: 0.16,
        recovery_sec: 0.36,
        poise_damage: 48.0,
        armor_crack_mult: 1.50,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.35,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: Some(ART_BLOOD_SLASH),
        trick_form: None,
    },
    // 4: Bloodletting Dirk (Dagger)
    WeaponStats {
        id: WeaponId::BloodlettingDirk,
        category: WeaponCategory::Dagger,
        name: "Bloodletting Dirk",
        lore: "Fluted ritual knife grooved to drain arterial blood. Lightning-fast combos stack Bleed and punish staggered foes.",
        weight: 2.0,
        anim_style: WeaponAnimStyle::DaggerFlurry,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 26.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::None,
        req_str: 6,
        req_dex: 11,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 9.0,
        heavy_stamina_cost: 17.0,
        heavy_damage_mult: 1.45,
        range: 1.45,
        swing_arc_rad: 1.25,
        windup_sec: 0.08,
        active_sec: 0.09,
        recovery_sec: 0.14,
        poise_damage: 9.0,
        armor_crack_mult: 0.80,
        hyper_armor: false,
        bleed_buildup: 24.0,
        innate_status: Some((StatusKind::Bleed, 24.0)),
        crit_multiplier: 2.2,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::BLOOD,
        weapon_art: Some(ART_BLOOD_SLASH),
        trick_form: None,
    },
    // 5: Executioner's Fangs (Dagger)
    WeaponStats {
        id: WeaponId::ExecutionersFangs,
        category: WeaponCategory::Dagger,
        name: "Executioner's Fangs",
        lore: "Paired hook-bladed daggers used by dungeon torturers. Devastating on ripostes and blindside backstabs.",
        weight: 2.5,
        anim_style: WeaponAnimStyle::DaggerFlurry,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 29.0,
        str_scaling: ScalingGrade::D,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::None,
        req_str: 8,
        req_dex: 13,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 10.0,
        heavy_stamina_cost: 19.0,
        heavy_damage_mult: 1.50,
        range: 1.55,
        swing_arc_rad: 1.35,
        windup_sec: 0.09,
        active_sec: 0.09,
        recovery_sec: 0.15,
        poise_damage: 11.0,
        armor_crack_mult: 0.85,
        hyper_armor: false,
        bleed_buildup: 20.0,
        innate_status: Some((StatusKind::Bleed, 20.0)),
        crit_multiplier: 2.3,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::DARK_BLOOD,
        weapon_art: Some(ART_QUICKSTEP_FLURRY),
        trick_form: None,
    },
    // 6: Crypt Spear (Polearm)
    WeaponStats {
        id: WeaponId::CryptSpear,
        category: WeaponCategory::Polearm,
        name: "Crypt Spear",
        lore: "Long ashwood shaft tipped with a needle-forged bodkin head. Keeps horrors at bay and deals bonus damage at full tip reach.",
        weight: 8.0,
        anim_style: WeaponAnimStyle::PolearmThrust,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 46.0,
        str_scaling: ScalingGrade::D,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::None,
        req_str: 10,
        req_dex: 12,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 20.0,
        heavy_stamina_cost: 34.0,
        heavy_damage_mult: 1.50,
        range: 4.35,
        swing_arc_rad: 0.68,
        windup_sec: 0.17,
        active_sec: 0.12,
        recovery_sec: 0.26,
        poise_damage: 24.0,
        armor_crack_mult: 1.05,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.55,
        sweet_spot_tip_mult: 1.28,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: Some(ART_LIONS_CLAW),
        trick_form: None,
    },
    // 7: Penitent's Scythe (Polearm)
    WeaponStats {
        id: WeaponId::PenitentsScythe,
        category: WeaponCategory::Polearm,
        name: "Penitent's Scythe",
        lore: "Hooked reaping polearm carried by flagellant gravekeepers. Wide crescent sweeps catch targets at the sweet-spot edge.",
        weight: 8.8,
        anim_style: WeaponAnimStyle::PolearmReap,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 49.0,
        str_scaling: ScalingGrade::D,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::E,
        req_str: 10,
        req_dex: 14,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 22.0,
        heavy_stamina_cost: 36.0,
        heavy_damage_mult: 1.55,
        range: 3.95,
        swing_arc_rad: 2.35,
        windup_sec: 0.21,
        active_sec: 0.14,
        recovery_sec: 0.28,
        poise_damage: 26.0,
        armor_crack_mult: 1.10,
        hyper_armor: false,
        bleed_buildup: 16.0,
        innate_status: Some((StatusKind::Bleed, 16.0)),
        crit_multiplier: 1.5,
        sweet_spot_tip_mult: 1.20,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: Some(ART_BLOOD_SLASH),
        trick_form: None,
    },
    // 8: Ossuary Maul (Great Hammer)
    WeaponStats {
        id: WeaponId::OssuaryMaul,
        category: WeaponCategory::GreatHammer,
        name: "Ossuary Maul",
        lore: "Cast-iron bell-crusher bound in bone wire. Heavy impacts send a shockwave through flagstones, shattering shields and bone armor.",
        weight: 17.5,
        anim_style: WeaponAnimStyle::GreatHammerSlam,
        damage_type: DamageType::Strike,
        element: ElementKind::Physical,
        base_damage: 74.0,
        str_scaling: ScalingGrade::A,
        dex_scaling: ScalingGrade::None,
        arc_scaling: ScalingGrade::None,
        req_str: 16,
        req_dex: 0,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 34.0,
        heavy_stamina_cost: 52.0,
        heavy_damage_mult: 1.65,
        range: 2.40,
        swing_arc_rad: 2.45,
        windup_sec: 0.36,
        active_sec: 0.18,
        recovery_sec: 0.42,
        poise_damage: 64.0,
        armor_crack_mult: 1.75,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.35,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 2.4,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::STONE,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::EarthshatterSlam,
            name: "Crushing Quake",
            description: "Drive the iron maul into stone to send a poise-shattering shockwave through nearby foes.",
            stamina_cost: 36.0,
            fp_cost: 14.0,
            damage_multiplier: 1.80,
            poise_damage: 80.0,
            range: 3.0,
            aoe_radius: 3.8,
            lunge_distance: 1.0,
            iframe_duration_sec: 0.0,
            status_effect: None,
            element: ElementKind::Physical,
            shockwave: true,
            flash_light_radius: 0.0,
            flash_light_duration_sec: 0.0,
        }),
        trick_form: None,
    },
    // 9: Sepulcher Breaker (Great Hammer)
    WeaponStats {
        id: WeaponId::SepulcherBreaker,
        category: WeaponCategory::GreatHammer,
        name: "Sepulcher Breaker",
        lore: "Colossal siege sledge forged to crack sealed sarcophagi. Slow to wind up, yet capable of flattening Black Iron Knights in a single slam.",
        weight: 19.0,
        anim_style: WeaponAnimStyle::GreatHammerSlam,
        damage_type: DamageType::Strike,
        element: ElementKind::Physical,
        base_damage: 80.0,
        str_scaling: ScalingGrade::S,
        dex_scaling: ScalingGrade::None,
        arc_scaling: ScalingGrade::None,
        req_str: 20,
        req_dex: 0,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 38.0,
        heavy_stamina_cost: 58.0,
        heavy_damage_mult: 1.70,
        range: 2.50,
        swing_arc_rad: 2.55,
        windup_sec: 0.40,
        active_sec: 0.19,
        recovery_sec: 0.46,
        poise_damage: 74.0,
        armor_crack_mult: 1.90,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.35,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 2.8,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::EarthshatterSlam,
            name: "Sepulcher Sundering",
            description: "Bring down the colossal sledge to crush shields and erupt a wide stone shockwave.",
            stamina_cost: 40.0,
            fp_cost: 16.0,
            damage_multiplier: 1.95,
            poise_damage: 90.0,
            range: 3.2,
            aoe_radius: 4.2,
            lunge_distance: 1.1,
            iframe_duration_sec: 0.0,
            status_effect: None,
            element: ElementKind::Physical,
            shockwave: true,
            flash_light_radius: 0.0,
            flash_light_duration_sec: 0.0,
        }),
        trick_form: None,
    },
    // 10: Cursed Censer (Arcane / Crossbow)
    WeaponStats {
        id: WeaponId::CursedCenser,
        category: WeaponCategory::ArcaneCrossbow,
        name: "Cursed Censer",
        lore: "Chained brass thurible burning with pale arcane coals. Projects luminous spirit orbs across darkened halls, scaling strongly with Arcane.",
        weight: 4.5,
        anim_style: WeaponAnimStyle::ArcaneCenser,
        damage_type: DamageType::Arcane,
        element: ElementKind::Light,
        base_damage: 42.0,
        str_scaling: ScalingGrade::None,
        dex_scaling: ScalingGrade::E,
        arc_scaling: ScalingGrade::A,
        req_str: 6,
        req_dex: 8,
        req_int: 12,
        req_fth: 0,
        stamina_cost: 18.0,
        heavy_stamina_cost: 30.0,
        heavy_damage_mult: 1.45,
        range: 14.0,
        swing_arc_rad: 0.45,
        windup_sec: 0.19,
        active_sec: 0.10,
        recovery_sec: 0.26,
        poise_damage: 16.0,
        armor_crack_mult: 1.0,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.3,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 18.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 5.5,
        light_color: Rgb::UMBRAL,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::PaleIgnitionWave,
            name: "Spectral Flare",
            description: "Swing the censer to unleash a blinding radiant wave that illuminates darkness.",
            stamina_cost: 26.0,
            fp_cost: 15.0,
            damage_multiplier: 1.65,
            poise_damage: 34.0,
            range: 9.0,
            aoe_radius: 2.2,
            lunge_distance: 0.5,
            iframe_duration_sec: 0.0,
            status_effect: Some((StatusKind::Blind, 40.0)),
            element: ElementKind::Light,
            shockwave: true,
            flash_light_radius: 8.5,
            flash_light_duration_sec: 3.0,
        }),
        trick_form: None,
    },
    // 11: Bone Crossbow (Arcane / Crossbow)
    WeaponStats {
        id: WeaponId::BoneCrossbow,
        category: WeaponCategory::ArcaneCrossbow,
        name: "Bone Crossbow",
        lore: "Rib-laminated arbalest strung with desiccated sinew. Fires high-velocity iron bolts at long range to snipe sentries.",
        weight: 5.5,
        anim_style: WeaponAnimStyle::CrossbowAim,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 44.0,
        str_scaling: ScalingGrade::None,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::C,
        req_str: 8,
        req_dex: 12,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 17.0,
        heavy_stamina_cost: 28.0,
        heavy_damage_mult: 1.40,
        range: 18.0,
        swing_arc_rad: 0.25,
        windup_sec: 0.16,
        active_sec: 0.08,
        recovery_sec: 0.30,
        poise_damage: 18.0,
        armor_crack_mult: 1.05,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.35,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 26.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::GOLD,
        weapon_art: Some(ART_PIERCING_VOLLEY),
        trick_form: None,
    },
    // 12: Umbral Stiletto (Boss Weapon - Syrith)
    WeaponStats {
        id: WeaponId::UmbralStiletto,
        category: WeaponCategory::Dagger,
        name: "Umbral Stiletto",
        lore: "Shadow-glass stiletto torn from Syrith, Matron of the Weeping Crypt. Drinks light and opens arteries in a blink.",
        weight: 2.2,
        anim_style: WeaponAnimStyle::DaggerFlurry,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 36.0,
        str_scaling: ScalingGrade::None,
        dex_scaling: ScalingGrade::S,
        arc_scaling: ScalingGrade::B,
        req_str: 6,
        req_dex: 15,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 9.0,
        heavy_stamina_cost: 18.0,
        heavy_damage_mult: 1.55,
        range: 1.65,
        swing_arc_rad: 1.30,
        windup_sec: 0.08,
        active_sec: 0.09,
        recovery_sec: 0.13,
        poise_damage: 12.0,
        armor_crack_mult: 0.90,
        hyper_armor: false,
        bleed_buildup: 32.0,
        innate_status: Some((StatusKind::Bleed, 32.0)),
        crit_multiplier: 2.4,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::UMBRAL,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::ShadowstepLunge,
            name: "Shadowstep Lunge",
            description: "Slip into shadow with brief invulnerability and drive a deep thrust that inflicts massive Bleed.",
            stamina_cost: 28.0,
            fp_cost: 15.0,
            damage_multiplier: 1.75,
            poise_damage: 22.0,
            range: 4.5,
            aoe_radius: 0.0,
            lunge_distance: 4.2,
            iframe_duration_sec: 0.35,
            status_effect: Some((StatusKind::Bleed, 65.0)),
            element: ElementKind::Physical,
            shockwave: false,
            flash_light_radius: 0.0,
            flash_light_duration_sec: 0.0,
        }),
        trick_form: None,
    },
    // 13: Ossuary Greathammer (Boss Weapon - Malakor)
    WeaponStats {
        id: WeaponId::OssuaryGreathammer,
        category: WeaponCategory::GreatHammer,
        name: "Ossuary Greathammer",
        lore: "Molten-core reliquary hammer wrested from Malakor, the Iron Ossuary. Radiates kiln heat and crushes guarded armor into cinders.",
        weight: 21.0,
        anim_style: WeaponAnimStyle::GreatHammerSlam,
        damage_type: DamageType::Strike,
        element: ElementKind::Fire,
        base_damage: 86.0,
        str_scaling: ScalingGrade::S,
        dex_scaling: ScalingGrade::None,
        arc_scaling: ScalingGrade::D,
        req_str: 22,
        req_dex: 0,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 36.0,
        heavy_stamina_cost: 56.0,
        heavy_damage_mult: 1.75,
        range: 2.60,
        swing_arc_rad: 2.60,
        windup_sec: 0.37,
        active_sec: 0.18,
        recovery_sec: 0.42,
        poise_damage: 82.0,
        armor_crack_mult: 2.0,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: Some((StatusKind::Burn, 24.0)),
        crit_multiplier: 1.4,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 3.2,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::EMBER,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::EarthshatterSlam,
            name: "Earthshatter Slam",
            description: "Bring the furnace hammer down to erupt a fiery shockwave that breaks poise and shatters shields.",
            stamina_cost: 42.0,
            fp_cost: 18.0,
            damage_multiplier: 2.10,
            poise_damage: 95.0,
            range: 3.0,
            aoe_radius: 4.5,
            lunge_distance: 1.2,
            iframe_duration_sec: 0.0,
            status_effect: Some((StatusKind::Burn, 45.0)),
            element: ElementKind::Fire,
            shockwave: true,
            flash_light_radius: 4.5,
            flash_light_duration_sec: 0.8,
        }),
        trick_form: None,
    },
    // 14: Greatsword of the Pale Flame (Boss Weapon - Vaelor & Trick Weapon #1!)
    WeaponStats {
        id: WeaponId::GreatswordOfThePaleFlame,
        category: WeaponCategory::Greatsword,
        name: "Greatsword of the Pale Flame",
        lore: "Sacred relic blade of Vaelor, Keeper of the Extinguished Flame. Transforms into an ignited radiant broadblade that banishes darkness.",
        weight: 14.5,
        anim_style: WeaponAnimStyle::GreatswordSweep,
        damage_type: DamageType::Slash,
        element: ElementKind::Fire,
        base_damage: 76.0,
        str_scaling: ScalingGrade::B,
        dex_scaling: ScalingGrade::C,
        arc_scaling: ScalingGrade::B,
        req_str: 16,
        req_dex: 12,
        req_int: 14,
        req_fth: 12,
        stamina_cost: 29.0,
        heavy_stamina_cost: 46.0,
        heavy_damage_mult: 1.65,
        range: 2.75,
        swing_arc_rad: GREATSWORD_ARC_RAD,
        windup_sec: 0.26,
        active_sec: 0.16,
        recovery_sec: 0.32,
        poise_damage: 50.0,
        armor_crack_mult: 1.55,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: Some((StatusKind::Burn, 22.0)),
        crit_multiplier: 1.5,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 8.5,
        light_color: Rgb::PALE_FLAME,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::PaleIgnitionWave,
            name: "Pale Ignition Wave",
            description: "Sweep a roaring crescent of pale flame forward, igniting foes and banishing darkness.",
            stamina_cost: 36.0,
            fp_cost: 18.0,
            damage_multiplier: 1.85,
            poise_damage: 48.0,
            range: 10.0,
            aoe_radius: 2.2,
            lunge_distance: 1.0,
            iframe_duration_sec: 0.0,
            status_effect: Some((StatusKind::Burn, 55.0)),
            element: ElementKind::Fire,
            shockwave: true,
            flash_light_radius: 10.0,
            flash_light_duration_sec: 4.0,
        }),
        trick_form: Some(TrickFormSpec {
            transformed_name: "Ignited Pale Broadblade",
            anim_style: WeaponAnimStyle::GreatswordSweep,
            damage_type: DamageType::Arcane,
            element: ElementKind::Light,
            range: 3.25,
            swing_arc_rad: 2.95,
            damage_mult: 1.18,
            poise_mult: 1.25,
            stamina_mult: 1.15,
            windup_mult: 1.05,
            emits_light: true,
            light_radius: 14.5,
            light_color: Rgb::PALE_FLAME,
            trail_color: Rgb::FLASH_WHITE,
        }),
    },
    // 15: Parrying Misericorde (Expanded Dagger)
    WeaponStats {
        id: WeaponId::ParryingMisericorde,
        category: WeaponCategory::Dagger,
        name: "Parrying Misericorde",
        lore: "Slender mercy-dagger balanced for duelists. Unmatched 2.6x critical multiplier turns ripostes and backstabs into executions.",
        weight: 1.8,
        anim_style: WeaponAnimStyle::DaggerFlurry,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 25.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::S,
        arc_scaling: ScalingGrade::None,
        req_str: 6,
        req_dex: 14,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 8.5,
        heavy_stamina_cost: 15.0,
        heavy_damage_mult: 1.50,
        range: 1.55,
        swing_arc_rad: 1.15,
        windup_sec: 0.075,
        active_sec: 0.085,
        recovery_sec: 0.13,
        poise_damage: 8.0,
        armor_crack_mult: 0.85,
        hyper_armor: false,
        bleed_buildup: 14.0,
        innate_status: Some((StatusKind::Bleed, 14.0)),
        crit_multiplier: 2.6,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::WHITE,
        weapon_art: Some(ART_QUICKSTEP_FLURRY),
        trick_form: None,
    },
    // 16: Glacial Icepick (Expanded Dagger - Frost)
    WeaponStats {
        id: WeaponId::GlacialIcepick,
        category: WeaponCategory::Dagger,
        name: "Glacial Icepick",
        lore: "Crystalline stiletto carved from Frostpeak summit rime. Rapid jabs coat targets in brittle permafrost.",
        weight: 2.1,
        anim_style: WeaponAnimStyle::DaggerFlurry,
        damage_type: DamageType::Thrust,
        element: ElementKind::Frost,
        base_damage: 31.0,
        str_scaling: ScalingGrade::None,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::C,
        req_str: 6,
        req_dex: 13,
        req_int: 10,
        req_fth: 0,
        stamina_cost: 9.0,
        heavy_stamina_cost: 17.0,
        heavy_damage_mult: 1.50,
        range: 1.50,
        swing_arc_rad: 1.25,
        windup_sec: 0.08,
        active_sec: 0.09,
        recovery_sec: 0.14,
        poise_damage: 10.0,
        armor_crack_mult: 0.90,
        hyper_armor: false,
        bleed_buildup: 12.0,
        innate_status: Some((StatusKind::Frost, 30.0)),
        crit_multiplier: 2.25,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 4.0,
        light_color: Rgb::PALE_FLAME,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: Some(ART_FROST_REAP),
        trick_form: None,
    },
    // 17: Obsidian Kris (Expanded Dagger - Fire)
    WeaponStats {
        id: WeaponId::ObsidianKris,
        category: WeaponCategory::Dagger,
        name: "Obsidian Kris",
        lore: "Wavy volcanic-glass ritual knife forged inside Ashcrown Caldera. Burns flesh with every serrated puncture.",
        weight: 2.3,
        anim_style: WeaponAnimStyle::DaggerFlurry,
        damage_type: DamageType::Slash,
        element: ElementKind::Fire,
        base_damage: 34.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::B,
        req_str: 7,
        req_dex: 14,
        req_int: 0,
        req_fth: 12,
        stamina_cost: 9.5,
        heavy_stamina_cost: 18.0,
        heavy_damage_mult: 1.55,
        range: 1.58,
        swing_arc_rad: 1.32,
        windup_sec: 0.085,
        active_sec: 0.09,
        recovery_sec: 0.14,
        poise_damage: 12.0,
        armor_crack_mult: 0.95,
        hyper_armor: false,
        bleed_buildup: 22.0,
        innate_status: Some((StatusKind::Burn, 30.0)),
        crit_multiplier: 2.35,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 4.5,
        light_color: Rgb::EMBER,
        trail_color: Rgb::EMBER,
        weapon_art: Some(ART_VOLCANIC_ERUPTION),
        trick_form: None,
    },
    // 18: Thorned Blood Whip (Whip)
    WeaponStats {
        id: WeaponId::ThornedBloodWhip,
        category: WeaponCategory::Whip,
        name: "Thorned Blood Whip",
        lore: "Braided iron scourge studded with barbed briars. Sweeps wide 3.85m arcs that cannot be parried and rapidly inflict Bleed.",
        weight: 3.2,
        anim_style: WeaponAnimStyle::WhipLash,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 40.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::C,
        req_str: 8,
        req_dex: 14,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 18.0,
        heavy_stamina_cost: 30.0,
        heavy_damage_mult: 1.50,
        range: 3.85,
        swing_arc_rad: 2.55,
        windup_sec: 0.18,
        active_sec: 0.15,
        recovery_sec: 0.24,
        poise_damage: 20.0,
        armor_crack_mult: 0.90,
        hyper_armor: false,
        bleed_buildup: 32.0,
        innate_status: Some((StatusKind::Bleed, 32.0)),
        crit_multiplier: 1.25,
        sweet_spot_tip_mult: 1.25,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::BLOOD,
        weapon_art: Some(ART_WHIP_TEMPEST),
        trick_form: None,
    },
    // 19: Cinder Flame Whip (Whip - Fire & RT Light)
    WeaponStats {
        id: WeaponId::CinderFlameWhip,
        category: WeaponCategory::Whip,
        name: "Cinder Flame Whip",
        lore: "Linked brazier-chain drenched in ever-burning caldera oil. Ignites foes at long whip reach and bathes crypts in warm firelight.",
        weight: 3.6,
        anim_style: WeaponAnimStyle::WhipLash,
        damage_type: DamageType::Slash,
        element: ElementKind::Fire,
        base_damage: 46.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::B,
        req_str: 8,
        req_dex: 14,
        req_int: 0,
        req_fth: 12,
        stamina_cost: 20.0,
        heavy_stamina_cost: 32.0,
        heavy_damage_mult: 1.55,
        range: 3.95,
        swing_arc_rad: 2.65,
        windup_sec: 0.19,
        active_sec: 0.15,
        recovery_sec: 0.25,
        poise_damage: 24.0,
        armor_crack_mult: 1.05,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: Some((StatusKind::Burn, 34.0)),
        crit_multiplier: 1.25,
        sweet_spot_tip_mult: 1.25,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 7.5,
        light_color: Rgb::EMBER,
        trail_color: Rgb::EMBER,
        weapon_art: Some(ART_VOLCANIC_ERUPTION),
        trick_form: None,
    },
    // 20: Pale Abyssal Lash (Whip - Frost / Arcane)
    WeaponStats {
        id: WeaponId::PaleAbyssalLash,
        category: WeaponCategory::Whip,
        name: "Pale Abyssal Lash",
        lore: "Segmented silver spine-whip etched with Frostpeak runes. Cracks with freezing shockwaves at 4.10m tip range.",
        weight: 3.4,
        anim_style: WeaponAnimStyle::WhipLash,
        damage_type: DamageType::Arcane,
        element: ElementKind::Frost,
        base_damage: 45.0,
        str_scaling: ScalingGrade::None,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::A,
        req_str: 7,
        req_dex: 14,
        req_int: 14,
        req_fth: 0,
        stamina_cost: 19.0,
        heavy_stamina_cost: 31.0,
        heavy_damage_mult: 1.55,
        range: 4.10,
        swing_arc_rad: 2.65,
        windup_sec: 0.18,
        active_sec: 0.15,
        recovery_sec: 0.24,
        poise_damage: 22.0,
        armor_crack_mult: 1.0,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: Some((StatusKind::Frost, 32.0)),
        crit_multiplier: 1.30,
        sweet_spot_tip_mult: 1.25,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 6.0,
        light_color: Rgb::PALE_FLAME,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: Some(ART_FROST_REAP),
        trick_form: None,
    },
    // 21: Hunter's Shortbow (Light Ranged)
    WeaponStats {
        id: WeaponId::HuntersShortbow,
        category: WeaponCategory::RangedBow,
        name: "Hunter's Shortbow",
        lore: "Supple horn-composite scout bow. Rapid low-stamina draws allow nimble skirmishing while kiting dungeon patrols.",
        weight: 2.8,
        anim_style: WeaponAnimStyle::BowDraw,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 34.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::None,
        req_str: 7,
        req_dex: 12,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 12.0,
        heavy_stamina_cost: 22.0,
        heavy_damage_mult: 1.45,
        range: 20.0,
        swing_arc_rad: 0.25,
        windup_sec: 0.11,
        active_sec: 0.08,
        recovery_sec: 0.18,
        poise_damage: 12.0,
        armor_crack_mult: 0.95,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.40,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 28.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: Some(ART_PIERCING_VOLLEY),
        trick_form: None,
    },
    // 22: Repeating Crossbow (Light-Mid Ranged - 3-Bolt Burst!)
    WeaponStats {
        id: WeaponId::RepeatingCrossbow,
        category: WeaponCategory::ArcaneCrossbow,
        name: "Repeating Crossbow",
        lore: "Clockwork magazine arbalest salvaged from the Bell-Tower armory. Unleashes a rapid 3-bolt fan burst on every pull.",
        weight: 4.8,
        anim_style: WeaponAnimStyle::CrossbowAim,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 24.0, // x3 burst = 72 total potential!
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::D,
        req_str: 9,
        req_dex: 13,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 19.0,
        heavy_stamina_cost: 30.0,
        heavy_damage_mult: 1.35,
        range: 17.0,
        swing_arc_rad: 0.35,
        windup_sec: 0.14,
        active_sec: 0.09,
        recovery_sec: 0.28,
        poise_damage: 11.0,
        armor_crack_mult: 1.0,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.30,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 25.0,
        burst_count: 3,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::GOLD,
        weapon_art: Some(ART_PIERCING_VOLLEY),
        trick_form: None,
    },
    // 23: Frostpeak Longbow (Medium Ranged Sniper)
    WeaponStats {
        id: WeaponId::FrostpeakLongbow,
        category: WeaponCategory::RangedBow,
        name: "Frostpeak Longbow",
        lore: "Six-foot white-yew mountain longbow strung with glacier sinew. Fires razor-fast Frost arrows across snowy ravines.",
        weight: 6.4,
        anim_style: WeaponAnimStyle::BowDraw,
        damage_type: DamageType::Thrust,
        element: ElementKind::Frost,
        base_damage: 54.0,
        str_scaling: ScalingGrade::D,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::D,
        req_str: 11,
        req_dex: 15,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 22.0,
        heavy_stamina_cost: 36.0,
        heavy_damage_mult: 1.60,
        range: 28.0,
        swing_arc_rad: 0.20,
        windup_sec: 0.20,
        active_sec: 0.10,
        recovery_sec: 0.28,
        poise_damage: 24.0,
        armor_crack_mult: 1.15,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: Some((StatusKind::Frost, 28.0)),
        crit_multiplier: 1.55,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 34.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: Some(ART_FROST_REAP),
        trick_form: None,
    },
    // 24: Black Iron Greatbow (Heavy Ranged)
    WeaponStats {
        id: WeaponId::BlackIronGreatbow,
        category: WeaponCategory::RangedBow,
        name: "Black Iron Greatbow",
        lore: "Towering steel siege bow anchored into the earth on full draw. Launches heavy iron spears that stagger even armored knights.",
        weight: 14.5,
        anim_style: WeaponAnimStyle::BowDraw,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 78.0,
        str_scaling: ScalingGrade::A,
        dex_scaling: ScalingGrade::C,
        arc_scaling: ScalingGrade::None,
        req_str: 18,
        req_dex: 14,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 34.0,
        heavy_stamina_cost: 52.0,
        heavy_damage_mult: 1.75,
        range: 34.0,
        swing_arc_rad: 0.20,
        windup_sec: 0.36,
        active_sec: 0.12,
        recovery_sec: 0.44,
        poise_damage: 68.0,
        armor_crack_mult: 1.70,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.50,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 38.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: Some(ART_PIERCING_VOLLEY),
        trick_form: None,
    },
    // 25: Volcanic Siege Arbalest (Ultra-Heavy Explosive Ranged!)
    WeaponStats {
        id: WeaponId::VolcanicSiegeArbalest,
        category: WeaponCategory::ArcaneCrossbow,
        name: "Volcanic Siege Arbalest",
        lore: "Obsidian-cranked fortress ballista carried by Caldera bombardiers. Fires explosive magma bolts that leave blazing fire patches.",
        weight: 16.5,
        anim_style: WeaponAnimStyle::CrossbowAim,
        damage_type: DamageType::Strike,
        element: ElementKind::Fire,
        base_damage: 86.0,
        str_scaling: ScalingGrade::A,
        dex_scaling: ScalingGrade::D,
        arc_scaling: ScalingGrade::C,
        req_str: 20,
        req_dex: 12,
        req_int: 0,
        req_fth: 10,
        stamina_cost: 38.0,
        heavy_stamina_cost: 56.0,
        heavy_damage_mult: 1.75,
        range: 30.0,
        swing_arc_rad: 0.25,
        windup_sec: 0.38,
        active_sec: 0.12,
        recovery_sec: 0.48,
        poise_damage: 74.0,
        armor_crack_mult: 1.85,
        hyper_armor: true,
        bleed_buildup: 0.0,
        innate_status: Some((StatusKind::Burn, 48.0)),
        crit_multiplier: 1.35,
        sweet_spot_tip_mult: 1.0,
        is_ranged: true,
        projectile_speed: 30.0,
        burst_count: 1,
        explosive_radius: 3.4,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 6.0,
        light_color: Rgb::EMBER,
        trail_color: Rgb::EMBER,
        weapon_art: Some(ART_VOLCANIC_ERUPTION),
        trick_form: None,
    },
    // 26: Saw Cleaver (Trick Weapon #2 - Saw Hunter Starting Weapon!)
    WeaponStats {
        id: WeaponId::SawCleaver,
        category: WeaponCategory::StraightSword,
        name: "Saw Cleaver",
        lore: "Hinged beast-hunter Trick Weapon. Folded, its serrated teeth shred foes fast; snapped open (`T`), it extends into a brutal long-reach pole-cleaver.",
        weight: 6.2,
        anim_style: WeaponAnimStyle::StraightSword,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 44.0,
        str_scaling: ScalingGrade::C,
        dex_scaling: ScalingGrade::B,
        arc_scaling: ScalingGrade::None,
        req_str: 10,
        req_dex: 12,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 16.0,
        heavy_stamina_cost: 28.0,
        heavy_damage_mult: 1.50,
        range: 2.20,
        swing_arc_rad: 2.05,
        windup_sec: 0.13,
        active_sec: 0.12,
        recovery_sec: 0.21,
        poise_damage: 22.0,
        armor_crack_mult: 1.10,
        hyper_armor: false,
        bleed_buildup: 22.0,
        innate_status: Some((StatusKind::Bleed, 22.0)),
        crit_multiplier: 1.65,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::BLOOD,
        weapon_art: Some(ART_BLOOD_SLASH),
        trick_form: Some(TrickFormSpec {
            transformed_name: "Extended Pole-Saw",
            anim_style: WeaponAnimStyle::PolearmReap,
            damage_type: DamageType::Slash,
            element: ElementKind::Physical,
            range: 3.35,
            swing_arc_rad: 2.65,
            damage_mult: 1.22,
            poise_mult: 1.45,
            stamina_mult: 1.25,
            windup_mult: 1.25,
            emits_light: false,
            light_radius: 0.0,
            light_color: Rgb::BLACK,
            trail_color: Rgb::RUST,
        }),
    },
    // 27: Tombstone Hammer (Trick Weapon #3 - Silver Sword <-> Colossal Stone Kirkhammer!)
    WeaponStats {
        id: WeaponId::TombstoneHammer,
        category: WeaponCategory::StraightSword,
        name: "Tombstone Hammer",
        lore: "Church inquisitor Trick Weapon. Wield the swift silver broadsword, or slam it into its carved headstone scabbard (`T`) to form a colossal Great Hammer.",
        weight: 11.5,
        anim_style: WeaponAnimStyle::StraightSword,
        damage_type: DamageType::Slash,
        element: ElementKind::Physical,
        base_damage: 48.0,
        str_scaling: ScalingGrade::A,
        dex_scaling: ScalingGrade::D,
        arc_scaling: ScalingGrade::None,
        req_str: 15,
        req_dex: 10,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 17.0,
        heavy_stamina_cost: 30.0,
        heavy_damage_mult: 1.50,
        range: 2.25,
        swing_arc_rad: 1.95,
        windup_sec: 0.14,
        active_sec: 0.12,
        recovery_sec: 0.22,
        poise_damage: 24.0,
        armor_crack_mult: 1.20,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.50,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 2.4,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::WHITE,
        weapon_art: Some(WeaponArtSpec {
            kind: WeaponArtKind::EarthshatterSlam,
            name: "Headstone Crush",
            description: "Slam the massive monolith block down with hyper-armor to flatten foes in a shockwave.",
            stamina_cost: 38.0,
            fp_cost: 16.0,
            damage_multiplier: 2.00,
            poise_damage: 88.0,
            range: 3.1,
            aoe_radius: 4.0,
            lunge_distance: 1.2,
            iframe_duration_sec: 0.0,
            status_effect: None,
            element: ElementKind::Physical,
            shockwave: true,
            flash_light_radius: 0.0,
            flash_light_duration_sec: 0.0,
        }),
        trick_form: Some(TrickFormSpec {
            transformed_name: "Monolith Kirkhammer",
            anim_style: WeaponAnimStyle::GreatHammerSlam,
            damage_type: DamageType::Strike,
            element: ElementKind::Physical,
            range: 2.65,
            swing_arc_rad: 2.60,
            damage_mult: 1.58,
            poise_mult: 2.80,
            stamina_mult: 1.65,
            windup_mult: 1.95,
            emits_light: false,
            light_radius: 0.0,
            light_color: Rgb::BLACK,
            trail_color: Rgb::STONE,
        }),
    },
    // 28: Burial Scythe (Trick Weapon #4 - Curved Saber <-> Frost-Edged Reaping Scythe!)
    WeaponStats {
        id: WeaponId::BurialScythe,
        category: WeaponCategory::Polearm,
        name: "Burial Scythe",
        lore: "Siderite Trick Weapon of the first tomb-warden. Detaches into an agile curved saber or locks onto its pole-haft (`T`) as a frost-edged reaping scythe.",
        weight: 8.4,
        anim_style: WeaponAnimStyle::StraightSword,
        damage_type: DamageType::Slash,
        element: ElementKind::Frost,
        base_damage: 54.0,
        str_scaling: ScalingGrade::D,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::C,
        req_str: 10,
        req_dex: 16,
        req_int: 10,
        req_fth: 0,
        stamina_cost: 17.0,
        heavy_stamina_cost: 30.0,
        heavy_damage_mult: 1.55,
        range: 2.30,
        swing_arc_rad: 2.15,
        windup_sec: 0.14,
        active_sec: 0.12,
        recovery_sec: 0.21,
        poise_damage: 24.0,
        armor_crack_mult: 1.10,
        hyper_armor: false,
        bleed_buildup: 14.0,
        innate_status: Some((StatusKind::Frost, 26.0)),
        crit_multiplier: 1.65,
        sweet_spot_tip_mult: 1.25,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: Some(ART_FROST_REAP),
        trick_form: Some(TrickFormSpec {
            transformed_name: "Siderite Reaping Scythe",
            anim_style: WeaponAnimStyle::PolearmReap,
            damage_type: DamageType::Slash,
            element: ElementKind::Frost,
            range: 4.15,
            swing_arc_rad: 2.80,
            damage_mult: 1.26,
            poise_mult: 1.45,
            stamina_mult: 1.25,
            windup_mult: 1.35,
            emits_light: true,
            light_radius: 6.5,
            light_color: Rgb::PALE_FLAME,
            trail_color: Rgb::PALE_FLAME,
        }),
    },
    // 29: Caldera Twin-Edge (Boss #3 Ignis Drop & Trick Weapon #5!)
    WeaponStats {
        id: WeaponId::CalderaTwinEdge,
        category: WeaponCategory::Greatsword,
        name: "Caldera Twin-Edge",
        lore: "Molten volcanic greatsword-katana forged by Lord Ignis of Ashcrown Volcano. Splits (`T`) into dual blazing twinblades that ignite the air.",
        weight: 10.5,
        anim_style: WeaponAnimStyle::GreatswordSweep,
        damage_type: DamageType::Slash,
        element: ElementKind::Fire,
        base_damage: 74.0,
        str_scaling: ScalingGrade::B,
        dex_scaling: ScalingGrade::A,
        arc_scaling: ScalingGrade::C,
        req_str: 15,
        req_dex: 18,
        req_int: 0,
        req_fth: 14,
        stamina_cost: 24.0,
        heavy_stamina_cost: 40.0,
        heavy_damage_mult: 1.65,
        range: 2.70,
        swing_arc_rad: GREATSWORD_ARC_RAD,
        windup_sec: 0.22,
        active_sec: 0.15,
        recovery_sec: 0.28,
        poise_damage: 44.0,
        armor_crack_mult: 1.50,
        hyper_armor: true,
        bleed_buildup: 18.0,
        innate_status: Some((StatusKind::Burn, 34.0)),
        crit_multiplier: 1.60,
        sweet_spot_tip_mult: 1.0,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: true,
        light_radius: 8.5,
        light_color: Rgb::EMBER,
        trail_color: Rgb::EMBER,
        weapon_art: Some(ART_VOLCANIC_ERUPTION),
        trick_form: Some(TrickFormSpec {
            transformed_name: "Blazing Caldera Twinblades",
            anim_style: WeaponAnimStyle::TwinbladeFlurry,
            damage_type: DamageType::Slash,
            element: ElementKind::Fire,
            range: 2.45,
            swing_arc_rad: 2.90,
            damage_mult: 1.15,
            poise_mult: 0.90,
            stamina_mult: 0.78,
            windup_mult: 0.62,
            emits_light: true,
            light_radius: 13.0,
            light_color: Rgb::EMBER,
            trail_color: Rgb::GOLD,
        }),
    },
    // 30: Threaded Iron Cane (Trick Weapon #6 - Thrusting Cane-Sword <-> Whipping Iron Chain!)
    WeaponStats {
        id: WeaponId::ThreadedIronCane,
        category: WeaponCategory::Whip,
        name: "Threaded Iron Cane",
        lore: "Refined scholar's steel walking-cane built with hidden spring joints. Snaps (`T`) from a swift thrusting sword-cane into a razor iron whip.",
        weight: 4.0,
        anim_style: WeaponAnimStyle::StraightSword,
        damage_type: DamageType::Thrust,
        element: ElementKind::Physical,
        base_damage: 42.0,
        str_scaling: ScalingGrade::E,
        dex_scaling: ScalingGrade::S,
        arc_scaling: ScalingGrade::D,
        req_str: 8,
        req_dex: 15,
        req_int: 0,
        req_fth: 0,
        stamina_cost: 14.0,
        heavy_stamina_cost: 24.0,
        heavy_damage_mult: 1.48,
        range: 2.15,
        swing_arc_rad: 1.65,
        windup_sec: 0.12,
        active_sec: 0.11,
        recovery_sec: 0.19,
        poise_damage: 16.0,
        armor_crack_mult: 1.0,
        hyper_armor: false,
        bleed_buildup: 20.0,
        innate_status: Some((StatusKind::Bleed, 20.0)),
        crit_multiplier: 1.75,
        sweet_spot_tip_mult: 1.25,
        is_ranged: false,
        projectile_speed: 0.0,
        burst_count: 1,
        explosive_radius: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: Some(ART_WHIP_TEMPEST),
        trick_form: Some(TrickFormSpec {
            transformed_name: "Uncoiled Chain-Whip",
            anim_style: WeaponAnimStyle::WhipLash,
            damage_type: DamageType::Slash,
            element: ElementKind::Physical,
            range: 4.05,
            swing_arc_rad: 2.75,
            damage_mult: 1.14,
            poise_mult: 1.30,
            stamina_mult: 1.22,
            windup_mult: 1.35,
            emits_light: false,
            light_radius: 0.0,
            light_color: Rgb::BLACK,
            trail_color: Rgb::BLOOD,
        }),
    },
];

/// Builds a unique weapon on top of a hand-written one.
#[allow(clippy::too_many_arguments)]
const fn unique_weapon(
    base: WeaponId,
    id: WeaponId,
    name: &'static str,
    lore: &'static str,
    element: ElementKind,
    damage_mult: f32,
    status: Option<(StatusKind, f32)>,
    light: Option<Rgb>,
    trail: Rgb,
) -> WeaponStats {
    let b = CORE_TABLE[base as usize];
    let (emits_light, light_radius, light_color) = match light {
        Some(c) => (true, 8.0, c),
        None => (b.emits_light, b.light_radius, b.light_color),
    };
    let bleed_buildup = match status {
        Some((StatusKind::Bleed, v)) => v,
        _ => b.bleed_buildup,
    };
    WeaponStats {
        id,
        name,
        lore,
        element,
        base_damage: b.base_damage * damage_mult,
        innate_status: match status {
            Some(st) => Some(st),
            None => b.innate_status,
        },
        bleed_buildup,
        emits_light,
        light_radius,
        light_color,
        trail_color: trail,
        poise_damage: b.poise_damage * 1.15,
        crit_multiplier: b.crit_multiplier + 0.1,
        ..b
    }
}

const WEAPON_TABLE: [WeaponStats; WEAPON_COUNT] = {
    let mut t = [CORE_TABLE[0]; WEAPON_COUNT];
    let mut i = 0;
    while i < CORE_WEAPON_COUNT {
        t[i] = CORE_TABLE[i];
        i += 1;
    }
    t[31] = unique_weapon(
        WeaponId::CryptSpear,
        WeaponId::StormcallerGlaive,
        "Stormcaller Glaive",
        "Long glaive of the Storm Herald, who walks the tundra only when thunder rolls. The blade still hums with the last lightning that struck it.",
        ElementKind::Light,
        1.32,
        Some((StatusKind::Blind, 18.0)),
        Some(Rgb::new(150, 200, 255)),
        Rgb::new(170, 220, 255),
    );
    t[32] = unique_weapon(
        WeaponId::RustedClaymore,
        WeaponId::EmberwyrmFang,
        "Emberwyrm Fang",
        "Greatsword ground from the fang of Cindermaw, the ash-wyrm knight of the Wastes. Its edge never cools.",
        ElementKind::Fire,
        1.38,
        Some((StatusKind::Burn, 22.0)),
        Some(Rgb::EMBER),
        Rgb::EMBER,
    );
    t[33] = unique_weapon(
        WeaponId::BloodlettingDirk,
        WeaponId::MirewitchKris,
        "Mirewitch's Kris",
        "Wavy kris the Mire Witch stirred her brews with. Rime blooms wherever it draws blood.",
        ElementKind::Frost,
        1.35,
        Some((StatusKind::Frost, 26.0)),
        None,
        Rgb::new(150, 230, 200),
    );
    t[34] = unique_weapon(
        WeaponId::OssuaryMaul,
        WeaponId::DrownedKingsAnchor,
        "Drowned King's Anchor",
        "The rusted anchor the Drowned King dragged up from the sea floor. Brine still pours from its flukes.",
        ElementKind::Frost,
        1.34,
        Some((StatusKind::Frost, 20.0)),
        None,
        Rgb::new(90, 170, 200),
    );
    t[35] = unique_weapon(
        WeaponId::FrostpeakLongbow,
        WeaponId::SunpiercerLongbow,
        "Sunpiercer Longbow",
        "Gilded longbow sealed in a forgotten vault. Its arrows trail daylight even at midnight.",
        ElementKind::Light,
        1.3,
        None,
        Some(Rgb::GOLD),
        Rgb::GOLD,
    );
    t[37] = unique_weapon(
        WeaponId::WatchersSword,
        WeaponId::WidowsCandleblade,
        "Widow's Candleblade",
        "Black-steel sword of the Unlit Widow of Hollowmere. Three funeral candles burn on its guard and never gutter.",
        ElementKind::Light,
        1.34,
        Some((StatusKind::Blind, 22.0)),
        Some(Rgb::new(255, 214, 140)),
        Rgb::new(255, 220, 160),
    );
    t[38] = unique_weapon(
        WeaponId::WatchersSword,
        WeaponId::NightfallKatana,
        "Nightfall Katana",
        "A single-edged blade from a land beyond the sea, carried into the Scorched Hollow by a duelist who never came back out.",
        ElementKind::Physical,
        1.30,
        Some((StatusKind::Bleed, 36.0)),
        None,
        Rgb::new(200, 60, 80),
    );
    t[38].dex_scaling = ScalingGrade::A;
    t[38].str_scaling = ScalingGrade::D;
    t[38].req_dex = 18;
    t[39] = unique_weapon(
        WeaponId::CryptSpear,
        WeaponId::GravewardenHalberd,
        "Gravewarden Halberd",
        "Axe, spike and hook on a long ash haft: the halberd of the wardens who guarded Hollowmere's family graves.",
        ElementKind::Physical,
        1.32,
        None,
        None,
        Rgb::new(200, 200, 210),
    );
    t[39].str_scaling = ScalingGrade::B;
    t[39].dex_scaling = ScalingGrade::C;
    t[39].req_str = 16;
    t[40] = unique_weapon(
        WeaponId::AshCleaver,
        WeaponId::ColossusCleaver,
        "Colossus Cleaver",
        "A slab of iron too large to be called a sword, ripped from the hand of a giant of the Ashen Wastes.",
        ElementKind::Physical,
        1.46,
        None,
        None,
        Rgb::new(220, 160, 110),
    );
    t[40].str_scaling = ScalingGrade::S;
    t[40].req_str = 30;
    t[40].weight = 22.0;
    t[41] = unique_weapon(
        WeaponId::OssuaryMaul,
        WeaponId::StormbreakerAxe,
        "Stormbreaker Greataxe",
        "Crescent greataxe of the tundra wardens. Lightning answers every swing it makes in the rain.",
        ElementKind::Light,
        1.36,
        Some((StatusKind::Blind, 16.0)),
        Some(Rgb::new(150, 200, 255)),
        Rgb::new(170, 215, 255),
    );
    t[41].req_str = 20;
    t[42] = unique_weapon(
        WeaponId::ParryingMisericorde,
        WeaponId::HollowmereRapier,
        "Hollowmere Rapier",
        "Duelling rapier of the young lord of Hollowmere, its swept hilt cold to the touch. Ghosts flinch from its point.",
        ElementKind::Frost,
        1.36,
        Some((StatusKind::Frost, 24.0)),
        None,
        Rgb::new(170, 230, 255),
    );
    t[42].req_dex = 16;
    t[43] = unique_weapon(
        WeaponId::CursedCenser,
        WeaponId::PhantomCenser,
        "Phantom Censer",
        "Thurible of the manor chapel. The incense it swings is the breath of the dead, and it chills whatever it touches.",
        ElementKind::Frost,
        1.32,
        Some((StatusKind::Frost, 26.0)),
        Some(Rgb::new(130, 220, 255)),
        Rgb::new(150, 225, 255),
    );
    t[36] = unique_weapon(
        WeaponId::ThornedBloodWhip,
        WeaponId::GallowsropeLash,
        "Gallowsrope Lash",
        "The noose of the Gallows Knight, braided with barbed wire. It tightens on its own.",
        ElementKind::Physical,
        1.3,
        Some((StatusKind::Bleed, 34.0)),
        None,
        Rgb::BLOOD,
    );
    t
};

/// Damage multiplier of a somber / shield reinforcement level `0..=10` (`1.00` to `2.50`).
#[inline]
pub fn temper_damage_multiplier(level: u8) -> f32 {
    1.0 + 0.15 * (level.min(MAX_SOMBER_LEVEL) as f32)
}

/// Damage multiplier of `weapon` at reinforcement `level` (`x2.5` at its cap, `+25` or `+10`).
#[inline]
pub fn weapon_temper_multiplier(weapon: WeaponId, level: u8) -> f32 {
    if weapon.is_somber() {
        temper_damage_multiplier(level)
    } else {
        1.0 + 0.06 * (level.min(MAX_TEMPER_LEVEL) as f32)
    }
}

/// Reinforcement also sharpens attribute scaling (up to `+35%` at the cap).
#[inline]
pub fn temper_scaling_boost(weapon: WeaponId, level: u8) -> f32 {
    let max = weapon.max_temper().max(1) as f32;
    1.0 + 0.35 * (level.min(weapon.max_temper()) as f32 / max)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemperCost {
    pub shards: u32,
    pub ash: u32,
    pub material: SmithingMaterial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperError {
    MaxLevelReached,
    InsufficientShards,
    InsufficientAsh,
}

/// Somber / shield track (`+0..+10`): one material tier every few levels, a Pale Ash Slab
/// for the last step.
pub const fn temper_cost(current_level: u8) -> Option<TemperCost> {
    let (shards, material) = match current_level {
        0 => (2, SmithingMaterial::IronShard),
        1 => (3, SmithingMaterial::IronShard),
        2 => (1, SmithingMaterial::LargeIronShard),
        3 => (2, SmithingMaterial::LargeIronShard),
        4 => (3, SmithingMaterial::LargeIronShard),
        5 => (1, SmithingMaterial::BlackIronChunk),
        6 => (2, SmithingMaterial::BlackIronChunk),
        7 => (3, SmithingMaterial::BlackIronChunk),
        8 => (4, SmithingMaterial::BlackIronChunk),
        9 => (1, SmithingMaterial::PaleAshSlab),
        _ => return None,
    };
    Some(TemperCost { shards, ash: 300 + 400 * current_level as u32, material })
}

/// Regular track (`+0..+25`): Iron Shards to +6, Large Shards to +12, Black Iron Chunks to
/// +24, then a Pale Ash Slab.
pub const fn regular_temper_cost(current_level: u8) -> Option<TemperCost> {
    if current_level >= MAX_TEMPER_LEVEL {
        return None;
    }
    let c = current_level as u32;
    let ash = 80 + 70 * c + 6 * c * c;
    if current_level == MAX_TEMPER_LEVEL - 1 {
        return Some(TemperCost { shards: 1, ash, material: SmithingMaterial::PaleAshSlab });
    }
    let tier = c / 6;
    let step = (c % 6) as usize;
    const LOW: [u32; 6] = [1, 1, 2, 2, 3, 4];
    const HIGH: [u32; 6] = [3, 3, 4, 4, 5, 6];
    let (shards, material) = match tier {
        0 => (LOW[step], SmithingMaterial::IronShard),
        1 => (LOW[step], SmithingMaterial::LargeIronShard),
        2 => (LOW[step], SmithingMaterial::BlackIronChunk),
        _ => (HIGH[step], SmithingMaterial::BlackIronChunk),
    };
    Some(TemperCost { shards, ash, material })
}

/// Next reinforcement cost of `weapon` from `current_level`.
pub const fn weapon_temper_cost(weapon: WeaponId, current_level: u8) -> Option<TemperCost> {
    if weapon.is_somber() {
        temper_cost(current_level)
    } else {
        regular_temper_cost(current_level)
    }
}

/// Attempts to temper `weapon` by +1 level using a single shard pool (legacy / unit test helper).
pub fn apply_temper(
    temper_levels: &mut [u8; WEAPON_COUNT],
    weapon: WeaponId,
    shards: &mut u32,
    ash: &mut u32,
) -> Result<u8, TemperError> {
    let idx = weapon.index();
    let current = temper_levels[idx];
    let cost = match weapon_temper_cost(weapon, current) {
        Some(c) if current < weapon.max_temper() => c,
        _ => return Err(TemperError::MaxLevelReached),
    };
    if *shards < cost.shards {
        return Err(TemperError::InsufficientShards);
    }
    if *ash < cost.ash {
        return Err(TemperError::InsufficientAsh);
    }
    *shards -= cost.shards;
    *ash -= cost.ash;
    let next_level = current + 1;
    temper_levels[idx] = next_level;
    Ok(next_level)
}

/// Which reinforcement track an upgrade follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperTrack {
    /// `+0..+25`.
    Regular,
    /// `+0..+10` (somber weapons and shields).
    Somber,
}

impl TemperTrack {
    pub const fn of(weapon: WeaponId) -> Self {
        if weapon.is_somber() {
            TemperTrack::Somber
        } else {
            TemperTrack::Regular
        }
    }

    pub const fn max(self) -> u8 {
        match self {
            TemperTrack::Regular => MAX_TEMPER_LEVEL,
            TemperTrack::Somber => MAX_SOMBER_LEVEL,
        }
    }

    pub const fn cost(self, current: u8) -> Option<TemperCost> {
        match self {
            TemperTrack::Regular => regular_temper_cost(current),
            TemperTrack::Somber => temper_cost(current),
        }
    }
}

/// Full 4-material smithing helper for both Weapons (`+25` / somber `+10`) and Shields.
#[allow(clippy::too_many_arguments)]
pub fn apply_temper_tiered(
    levels: &mut [u8],
    idx: usize,
    track: TemperTrack,
    iron_shards: &mut u32,
    large_shards: &mut u32,
    chunks: &mut u32,
    slabs: &mut u32,
    ash: &mut u32,
) -> Result<u8, TemperError> {
    let current = *levels.get(idx).unwrap_or(&track.max());
    let cost = match track.cost(current) {
        Some(c) if current < track.max() => c,
        _ => return Err(TemperError::MaxLevelReached),
    };
    let mat_pool = match cost.material {
        SmithingMaterial::IronShard => iron_shards,
        SmithingMaterial::LargeIronShard => large_shards,
        SmithingMaterial::BlackIronChunk => chunks,
        SmithingMaterial::PaleAshSlab => slabs,
    };
    if *mat_pool < cost.shards {
        return Err(TemperError::InsufficientShards);
    }
    if *ash < cost.ash {
        return Err(TemperError::InsufficientAsh);
    }
    *mat_pool -= cost.shards;
    *ash -= cost.ash;
    let next_level = current + 1;
    levels[idx] = next_level;
    Ok(next_level)
}

/// Attribute scaling curve with Elden Ring's soft caps (20, 55, 80): `0.0..=1.0`.
#[inline]
pub fn stat_curve(stat: u32) -> f32 {
    let s = stat.min(99) as f32;
    if s <= 20.0 {
        0.35 * s / 20.0
    } else if s <= 55.0 {
        0.35 + 0.50 * (s - 20.0) / 35.0
    } else if s <= 80.0 {
        0.85 + 0.10 * (s - 55.0) / 25.0
    } else {
        0.95 + 0.05 * (s - 80.0) / 19.0
    }
}

/// Whether the given attributes meet `weapon`'s requirements (unmet: -40% damage and no
/// scaling from the missing attribute).
#[inline]
pub fn meets_requirements(weapon: WeaponId, str_stat: u32, dex: u32, int_stat: u32, fth_stat: u32) -> bool {
    let st = weapon.stats();
    str_stat >= st.req_str && dex >= st.req_dex && int_stat >= st.req_int && fth_stat >= st.req_fth
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageBreakdown {
    pub physical: f32,
    pub elemental: f32,
    pub total: f32,
    pub active_element: ElementKind,
    pub applied_status: Option<(StatusKind, f32)>,
}

pub fn compute_weapon_damage(
    weapon: WeaponId,
    temper_level: u8,
    str_stat: u32,
    dex: u32,
    arc: u32,
    resin: Option<&ResinBuff>,
) -> DamageBreakdown {
    compute_weapon_damage_infused(
        weapon,
        temper_level,
        WeaponInfusion::Standard,
        str_stat,
        dex,
        99,
        99,
        arc,
        resin,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compute_weapon_damage_infused(
    weapon: WeaponId,
    temper_level: u8,
    infusion: WeaponInfusion,
    str_stat: u32,
    dex: u32,
    int_stat: u32,
    fth_stat: u32,
    arc: u32,
    resin: Option<&ResinBuff>,
) -> DamageBreakdown {
    let stats = weapon.stats();
    let base_mult = match infusion {
        WeaponInfusion::Standard => 1.0,
        WeaponInfusion::Heavy | WeaponInfusion::Keen => 0.94,
        WeaponInfusion::Pale | WeaponInfusion::Flame => 0.92,
        WeaponInfusion::Blood => 0.90,
    };
    let tempered_base = stats.base_damage * base_mult * weapon_temper_multiplier(weapon, temper_level);
    let (str_g, dex_g, arc_g, int_mult, fth_mult) = match infusion {
        WeaponInfusion::Standard => (stats.str_scaling, stats.dex_scaling, stats.arc_scaling, 0.0, 0.0),
        WeaponInfusion::Heavy => (stats.str_scaling.boost(2), ScalingGrade::E, stats.arc_scaling, 0.0, 0.0),
        WeaponInfusion::Keen => (ScalingGrade::E, stats.dex_scaling.boost(2), stats.arc_scaling, 0.0, 0.0),
        WeaponInfusion::Pale => (stats.str_scaling, stats.dex_scaling, stats.arc_scaling, 1.25, 0.0),
        WeaponInfusion::Flame => (stats.str_scaling, stats.dex_scaling, stats.arc_scaling, 0.0, 1.25),
        WeaponInfusion::Blood => (stats.str_scaling, stats.dex_scaling, stats.arc_scaling.boost(2), 0.0, 0.0),
    };
    // Elden Ring rules: an unmet requirement costs 40% of the attack and the missing
    // attribute stops scaling; reinforcement sharpens scaling.
    let str_ok = str_stat >= stats.req_str;
    let dex_ok = dex >= stats.req_dex;
    let int_ok = int_stat >= stats.req_int;
    let fth_ok = fth_stat >= stats.req_fth;
    let term = |ok: bool, m: f32, v: u32| if ok { m * stat_curve(v) } else { 0.0 };
    let scaling_sum = term(str_ok, str_g.multiplier(), str_stat)
        + term(dex_ok, dex_g.multiplier(), dex)
        + arc_g.multiplier() * stat_curve(arc)
        + term(int_ok, int_mult, int_stat)
        + term(fth_ok, fth_mult, fth_stat);
    let penalty = if str_ok && dex_ok && int_ok && fth_ok { 1.0 } else { 0.6 };
    let boost = temper_scaling_boost(weapon, temper_level);
    let raw = tempered_base * penalty * (1.0 + SCALING_WEIGHT * scaling_sum * boost);

    let mut active_element = match infusion {
        WeaponInfusion::Pale => ElementKind::Frost,
        WeaponInfusion::Flame => ElementKind::Fire,
        _ => stats.element,
    };
    let (mut physical, mut elemental) = if active_element == ElementKind::Physical {
        (raw, 0.0)
    } else {
        (raw * 0.58, raw * 0.42)
    };

    let mut applied_status = match infusion {
        WeaponInfusion::Pale => Some((StatusKind::Frost, 30.0)),
        WeaponInfusion::Flame => Some((StatusKind::Burn, 32.0)),
        WeaponInfusion::Blood => Some((StatusKind::Bleed, stats.bleed_buildup + 32.0)),
        _ => stats.innate_status,
    };

    if let Some(buff) = resin {
        if buff.is_active() {
            if buff.element == ElementKind::Physical {
                physical += RESIN_BLOOD_DAMAGE_BONUS;
                applied_status = Some((StatusKind::Bleed, stats.bleed_buildup + RESIN_BLEED_BUILDUP));
            } else {
                elemental += tempered_base * 0.22 + RESIN_ELEMENT_DAMAGE_BONUS;
                active_element = buff.element;
                applied_status = Some((buff.status, RESIN_ELEMENT_STATUS_BUILDUP));
            }
        }
    }

    DamageBreakdown {
        physical,
        elemental,
        total: physical + elemental,
        active_element,
        applied_status,
    }
}

#[inline]
pub fn effective_damage(
    weapon: WeaponId,
    temper_level: u8,
    str_stat: u32,
    dex: u32,
    arc: u32,
    resin: Option<&ResinBuff>,
) -> f32 {
    compute_weapon_damage(weapon, temper_level, str_stat, dex, arc, resin).total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::items::ItemId;
    use std::collections::HashSet;

    #[test]
    fn weapon_id_index_roundtrip_and_category_coverage() {
        assert_eq!(WeaponId::ALL.len(), WEAPON_COUNT);
        let mut categories = HashSet::new();
        let mut trick_count = 0usize;
        let mut boss_count = 0usize;

        for (expected_idx, &id) in WeaponId::ALL.iter().enumerate() {
            assert_eq!(id.index(), expected_idx);
            assert_eq!(WeaponId::from_index(expected_idx), Some(id));
            let stats = id.stats();
            assert_eq!(stats.id, id);
            assert!(
                stats.weapon_art.is_some(),
                "Every weapon must have a Weapon Art: {:?}",
                id
            );
            if id.is_trick_weapon() {
                trick_count += 1;
            }
            if id.is_boss_weapon() {
                boss_count += 1;
            }
            categories.insert(stats.category);
        }

        assert_eq!(WeaponId::from_index(WEAPON_COUNT), None);
        assert_eq!(WeaponId::from_index(999), None);
        assert_eq!(categories.len(), 8);
        assert_eq!(trick_count, 6);
        assert_eq!(boss_count, 4);
    }

    #[test]
    fn daggers_have_high_crit_and_bleed() {
        for &dagger in &[
            WeaponId::BloodlettingDirk,
            WeaponId::ExecutionersFangs,
            WeaponId::UmbralStiletto,
            WeaponId::ParryingMisericorde,
            WeaponId::GlacialIcepick,
            WeaponId::ObsidianKris,
        ] {
            let stats = dagger.stats();
            assert_eq!(stats.category, WeaponCategory::Dagger);
            assert!(stats.crit_multiplier >= 2.2);
            assert!(stats.bleed_buildup > 0.0);
        }
    }

    #[test]
    fn ranged_weapons_span_light_to_heavy() {
        let shortbow = WeaponId::HuntersShortbow.stats();
        let repeater = WeaponId::RepeatingCrossbow.stats();
        let longbow = WeaponId::FrostpeakLongbow.stats();
        let greatbow = WeaponId::BlackIronGreatbow.stats();
        let siege = WeaponId::VolcanicSiegeArbalest.stats();
        assert!(shortbow.is_ranged && repeater.is_ranged && longbow.is_ranged && greatbow.is_ranged && siege.is_ranged);
        assert!(shortbow.weight < repeater.weight);
        assert!(repeater.weight < longbow.weight);
        assert!(longbow.weight < greatbow.weight);
        assert!(greatbow.weight < siege.weight);
        assert_eq!(repeater.burst_count, 3);
        assert!(siege.explosive_radius > 2.0);
    }

    #[test]
    fn greatswords_and_greathammers_identity() {
        for &id in &WeaponId::ALL {
            let stats = id.stats();
            if stats.category == WeaponCategory::Greatsword {
                assert!(stats.hyper_armor);
                assert!(stats.swing_arc_rad >= 160.0_f32.to_radians());
            } else if stats.category == WeaponCategory::GreatHammer {
                assert_eq!(stats.damage_type, DamageType::Strike);
                assert!(stats.hyper_armor);
                assert!(stats.shockwave_radius > 0.0);
            }
        }
    }

    #[test]
    fn boss_weapons_have_arts_and_pale_flame_light() {
        let umbral = WeaponId::UmbralStiletto.stats();
        assert_eq!(
            umbral.weapon_art.expect("UmbralStiletto art").kind,
            WeaponArtKind::ShadowstepLunge
        );

        let hammer = WeaponId::OssuaryGreathammer.stats();
        assert_eq!(
            hammer.weapon_art.expect("OssuaryGreathammer art").kind,
            WeaponArtKind::EarthshatterSlam
        );

        let pale = WeaponId::GreatswordOfThePaleFlame.stats();
        assert_eq!(
            pale.weapon_art.expect("PaleFlame art").kind,
            WeaponArtKind::PaleIgnitionWave
        );
        assert!(pale.emits_light);
        assert!(pale.light_radius > 0.0);
        assert!(pale.trick_form.is_some());

        let caldera = WeaponId::CalderaTwinEdge.stats();
        assert!(caldera.trick_form.is_some());
        assert!(caldera.emits_light);
    }

    #[test]
    fn tempering_clamps_bounds_and_handles_errors() {
        assert!((temper_damage_multiplier(99) - temper_damage_multiplier(MAX_SOMBER_LEVEL)).abs() < 1e-6);
        assert_eq!(temper_cost(MAX_SOMBER_LEVEL), None);
        assert_eq!(regular_temper_cost(MAX_TEMPER_LEVEL), None);
        assert_eq!(regular_temper_cost(MAX_TEMPER_LEVEL + 1), None);
        // Both tracks reach the same damage at their cap.
        let reg = weapon_temper_multiplier(WeaponId::ForgottenBlade, MAX_TEMPER_LEVEL);
        let som = weapon_temper_multiplier(WeaponId::StormcallerGlaive, MAX_SOMBER_LEVEL);
        assert!((reg - som).abs() < 1e-5 && reg > 2.4);
        assert_eq!(WeaponId::ForgottenBlade.max_temper(), 25);
        assert_eq!(WeaponId::UmbralStiletto.max_temper(), 10);

        let mut levels = [0u8; WEAPON_COUNT];
        let mut shards = 0u32;
        let mut ash = 500u32;

        assert_eq!(
            apply_temper(&mut levels, WeaponId::ForgottenBlade, &mut shards, &mut ash),
            Err(TemperError::InsufficientShards)
        );
        assert_eq!(shards, 0);
        assert_eq!(ash, 500);
        assert_eq!(levels[WeaponId::ForgottenBlade.index()], 0);

        shards = 10;
        ash = 50;
        assert_eq!(
            apply_temper(&mut levels, WeaponId::ForgottenBlade, &mut shards, &mut ash),
            Err(TemperError::InsufficientAsh)
        );
        assert_eq!(shards, 10);
        assert_eq!(ash, 50);
        assert_eq!(levels[WeaponId::ForgottenBlade.index()], 0);

        // Full +0 -> +25 tiered smithing progression (Iron -> Large -> Chunk -> Pale Ash Slab!)
        let mut iron = 13u32;
        let mut large = 13u32;
        let mut chunks = 38u32;
        let mut slabs = 2u32;
        ash = 200_000;
        for expected in 1..=MAX_TEMPER_LEVEL {
            let res = apply_temper_tiered(
                &mut levels,
                WeaponId::ForgottenBlade.index(),
                TemperTrack::Regular,
                &mut iron,
                &mut large,
                &mut chunks,
                &mut slabs,
                &mut ash,
            );
            assert_eq!(res, Ok(expected));
        }
        assert_eq!(levels[WeaponId::ForgottenBlade.index()], MAX_TEMPER_LEVEL);
        assert_eq!((iron, large, chunks, slabs), (0, 0, 0, 1));
        // Somber track: +10 with the same four materials.
        let (mut i2, mut l2, mut c2, mut s2, mut a2) = (5u32, 6u32, 10u32, 1u32, 50_000u32);
        for expected in 1..=MAX_SOMBER_LEVEL {
            let res = apply_temper_tiered(&mut levels, WeaponId::UmbralStiletto.index(), TemperTrack::Somber, &mut i2, &mut l2, &mut c2, &mut s2, &mut a2);
            assert_eq!(res, Ok(expected));
        }
        assert_eq!((i2, l2, c2, s2), (0, 0, 0, 0));

        // Infusions meaningfully shift elemental / status / scaling profiles!
        let heavy = compute_weapon_damage_infused(
            WeaponId::ForgottenBlade, 5, WeaponInfusion::Heavy, 40, 10, 10, 10, 10, None,
        );
        let std_d = compute_weapon_damage_infused(
            WeaponId::ForgottenBlade, 5, WeaponInfusion::Standard, 40, 10, 10, 10, 10, None,
        );
        assert!(heavy.total > std_d.total);
        let flame = compute_weapon_damage_infused(
            WeaponId::ForgottenBlade, 5, WeaponInfusion::Flame, 10, 10, 10, 40, 10, None,
        );
        assert_eq!(flame.active_element, ElementKind::Fire);
        assert!(flame.elemental > 20.0);
        let blood = compute_weapon_damage_infused(
            WeaponId::ForgottenBlade, 5, WeaponInfusion::Blood, 10, 10, 10, 10, 40, None,
        );
        assert_eq!(blood.applied_status.map(|(s, _)| s), Some(StatusKind::Bleed));

        let shards_before = shards;
        let ash_before = ash;
        assert_eq!(
            apply_temper(&mut levels, WeaponId::ForgottenBlade, &mut shards, &mut ash),
            Err(TemperError::MaxLevelReached)
        );
        assert_eq!(shards, shards_before);
        assert_eq!(ash, ash_before);
    }

    #[test]
    fn damage_calc_zero_stats_scaling_and_resins() {
        // Unmet requirements: -40% and no scaling.
        let base_zero = compute_weapon_damage(WeaponId::ForgottenBlade, 0, 0, 0, 0, None);
        assert!(base_zero.total.is_finite());
        assert!((base_zero.total - WeaponId::ForgottenBlade.stats().base_damage * 0.6).abs() < 1e-4);
        let wielded = compute_weapon_damage(WeaponId::ForgottenBlade, 0, 8, 8, 0, None);
        assert!(wielded.total > WeaponId::ForgottenBlade.stats().base_damage);
        // Strength investment pays off far more than before (Elden Ring scaling).
        let lo = effective_damage(WeaponId::SepulcherBreaker, 0, 20, 10, 10, None);
        let hi = effective_damage(WeaponId::SepulcherBreaker, 0, 80, 10, 10, None);
        assert!(hi > lo * 1.5, "{lo} -> {hi}");

        let scaled = effective_damage(WeaponId::ForgottenBlade, 0, 30, 30, 10, None);
        let tempered = effective_damage(WeaponId::ForgottenBlade, 3, 30, 30, 10, None);
        assert!(scaled > base_zero.total);
        assert!(tempered > scaled);

        let blood = ResinBuff::from_item(ItemId::BloodResin).unwrap();
        let with_blood = compute_weapon_damage(WeaponId::ForgottenBlade, 0, 15, 15, 10, Some(&blood));
        assert_eq!(with_blood.active_element, ElementKind::Physical);
        assert_eq!(
            with_blood.applied_status,
            Some((StatusKind::Bleed, RESIN_BLEED_BUILDUP))
        );
        assert!(with_blood.physical > effective_damage(WeaponId::ForgottenBlade, 0, 15, 15, 10, None));

        let cinder = ResinBuff::from_item(ItemId::CinderResin).unwrap();
        let with_cinder =
            compute_weapon_damage(WeaponId::ForgottenBlade, 0, 15, 15, 10, Some(&cinder));
        assert_eq!(with_cinder.active_element, ElementKind::Fire);
        assert_eq!(
            with_cinder.applied_status,
            Some((StatusKind::Burn, RESIN_ELEMENT_STATUS_BUILDUP))
        );
        assert!(with_cinder.elemental > 0.0);

        let rime = ResinBuff::from_item(ItemId::RimeResin).unwrap();
        let with_rime = compute_weapon_damage(WeaponId::ForgottenBlade, 0, 15, 15, 10, Some(&rime));
        assert_eq!(with_rime.active_element, ElementKind::Frost);
        assert_eq!(
            with_rime.applied_status,
            Some((StatusKind::Frost, RESIN_ELEMENT_STATUS_BUILDUP))
        );
        assert!(with_rime.elemental > 0.0);

        let expired = ResinBuff {
            element: ElementKind::Fire,
            status: StatusKind::Burn,
            remaining_sec: 0.0,
        };
        let with_expired =
            compute_weapon_damage(WeaponId::ForgottenBlade, 0, 15, 15, 10, Some(&expired));
        let without = compute_weapon_damage(WeaponId::ForgottenBlade, 0, 15, 15, 10, None);
        assert!((with_expired.total - without.total).abs() < 1e-5);
        assert_eq!(with_expired.applied_status, without.applied_status);
    }

    #[test]
    fn all_weapon_strings_are_non_empty_ascii() {
        for &id in &WeaponId::ALL {
            let stats = id.stats();
            assert!(!stats.name.is_empty());
            assert!(stats.name.is_ascii());
            assert!(!stats.lore.is_empty());
            assert!(stats.lore.is_ascii());
            assert!(!stats.category.label().is_empty());
            assert!(stats.category.label().is_ascii());
            if let Some(art) = stats.weapon_art {
                assert!(!art.name.is_empty());
                assert!(art.name.is_ascii());
                assert!(!art.description.is_empty());
                assert!(art.description.is_ascii());
            }
            if let Some(tf) = stats.trick_form {
                assert!(!tf.transformed_name.is_empty());
                assert!(tf.transformed_name.is_ascii());
            }
        }
    }

    #[test]
    fn all_weapons_have_distinct_weights_and_category_hierarchy() {
        for &id in &WeaponId::ALL {
            let st = id.stats();
            assert!(st.weight > 1.0 && st.weight < 25.0, "{:?} weight {}", id, st.weight);
        }
        assert!(WeaponId::BloodlettingDirk.stats().weight < WeaponId::ForgottenBlade.stats().weight);
        assert!(WeaponId::ForgottenBlade.stats().weight < WeaponId::CryptSpear.stats().weight);
        assert!(WeaponId::CryptSpear.stats().weight < WeaponId::RustedClaymore.stats().weight);
        assert!(WeaponId::RustedClaymore.stats().weight < WeaponId::OssuaryMaul.stats().weight);
        assert!(WeaponId::OssuaryMaul.stats().weight < WeaponId::OssuaryGreathammer.stats().weight);
    }
}
