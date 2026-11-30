//! Weapon categories, 12 base weapons, 3 unique Boss weapons with Weapon Arts,
//! +0..+5 Tempering, and stat/resin damage calculations for Ash & Iron.

use crate::engine::terminal::Rgb;
use crate::game::items::{
    ResinBuff, RESIN_BLEED_BUILDUP, RESIN_BLOOD_DAMAGE_BONUS, RESIN_ELEMENT_DAMAGE_BONUS,
    RESIN_ELEMENT_STATUS_BUILDUP,
};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const WEAPON_COUNT: usize = 15;
pub const BASE_WEAPON_COUNT: usize = 12;
pub const MAX_TEMPER_LEVEL: u8 = 5;

const GREATSWORD_ARC_RAD: f32 = 165.0 * PI / 180.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeaponCategory {
    StraightSword,
    Greatsword,
    Dagger,
    Polearm,
    GreatHammer,
    ArcaneCrossbow,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum WeaponId {
    // Straight Swords (0..=1)
    #[default]
    ForgottenBlade = 0,
    WatchersSword = 1,
    // Greatswords (2..=3)
    RustedClaymore = 2,
    AshCleaver = 3,
    // Daggers (4..=5)
    BloodlettingDirk = 4,
    ExecutionersFangs = 5,
    // Polearms (6..=7)
    CryptSpear = 6,
    PenitentsScythe = 7,
    // Great Hammers (8..=9)
    OssuaryMaul = 8,
    SepulcherBreaker = 9,
    // Arcane / Crossbows (10..=11)
    CursedCenser = 10,
    BoneCrossbow = 11,
    // Unique Boss Weapons (12..=14)
    UmbralStiletto = 12,
    OssuaryGreathammer = 13,
    GreatswordOfThePaleFlame = 14,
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
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(WeaponId::ForgottenBlade),
            1 => Some(WeaponId::WatchersSword),
            2 => Some(WeaponId::RustedClaymore),
            3 => Some(WeaponId::AshCleaver),
            4 => Some(WeaponId::BloodlettingDirk),
            5 => Some(WeaponId::ExecutionersFangs),
            6 => Some(WeaponId::CryptSpear),
            7 => Some(WeaponId::PenitentsScythe),
            8 => Some(WeaponId::OssuaryMaul),
            9 => Some(WeaponId::SepulcherBreaker),
            10 => Some(WeaponId::CursedCenser),
            11 => Some(WeaponId::BoneCrossbow),
            12 => Some(WeaponId::UmbralStiletto),
            13 => Some(WeaponId::OssuaryGreathammer),
            14 => Some(WeaponId::GreatswordOfThePaleFlame),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_boss_weapon(self) -> bool {
        self.index() >= BASE_WEAPON_COUNT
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
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponArtSpec {
    pub kind: WeaponArtKind,
    pub name: &'static str,
    pub description: &'static str,
    pub stamina_cost: f32,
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
    pub shockwave_radius: f32,
    pub emits_light: bool,
    pub light_radius: f32,
    pub light_color: Rgb,
    pub trail_color: Rgb,
    pub weapon_art: Option<WeaponArtSpec>,
}

const WEAPON_TABLE: [WeaponStats; WEAPON_COUNT] = [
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::RUST,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::BLOOD,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::DARK_BLOOD,
        weapon_art: None,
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
        stamina_cost: 20.0,
        heavy_stamina_cost: 34.0,
        heavy_damage_mult: 1.50,
        range: 3.35,
        swing_arc_rad: 0.78,
        windup_sec: 0.17,
        active_sec: 0.12,
        recovery_sec: 0.26,
        poise_damage: 24.0,
        armor_crack_mult: 1.05,
        hyper_armor: false,
        bleed_buildup: 0.0,
        innate_status: None,
        crit_multiplier: 1.55,
        sweet_spot_tip_mult: 1.20,
        is_ranged: false,
        projectile_speed: 0.0,
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: None,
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
        stamina_cost: 22.0,
        heavy_stamina_cost: 36.0,
        heavy_damage_mult: 1.55,
        range: 3.15,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::ASH,
        weapon_art: None,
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
        shockwave_radius: 2.4,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::STONE,
        weapon_art: None,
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
        shockwave_radius: 2.8,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::IRON,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::PALE_FLAME,
        weapon_art: None,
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
        shockwave_radius: 0.0,
        emits_light: false,
        light_radius: 0.0,
        light_color: Rgb::BLACK,
        trail_color: Rgb::GOLD,
        weapon_art: None,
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
    },
    // 14: Greatsword of the Pale Flame (Boss Weapon - Vaelor)
    WeaponStats {
        id: WeaponId::GreatswordOfThePaleFlame,
        category: WeaponCategory::Greatsword,
        name: "Greatsword of the Pale Flame",
        lore: "Sacred relic blade of Vaelor, Keeper of the Extinguished Flame. Burns with cold azure fire that illuminates even the deepest abyss.",
        weight: 14.5,
        anim_style: WeaponAnimStyle::GreatswordSweep,
        damage_type: DamageType::Slash,
        element: ElementKind::Fire,
        base_damage: 76.0,
        str_scaling: ScalingGrade::B,
        dex_scaling: ScalingGrade::C,
        arc_scaling: ScalingGrade::B,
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
    },
];

/// Returns the damage multiplier for temper level `0..=5` (`1.00` to `1.60`).
#[inline]
pub fn temper_damage_multiplier(level: u8) -> f32 {
    1.0 + 0.12 * (level.min(MAX_TEMPER_LEVEL) as f32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemperCost {
    pub shards: u32,
    pub ash: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperError {
    MaxLevelReached,
    InsufficientShards,
    InsufficientAsh,
}

pub const fn temper_cost(current_level: u8) -> Option<TemperCost> {
    match current_level {
        0 => Some(TemperCost { shards: 1, ash: 100 }),
        1 => Some(TemperCost { shards: 1, ash: 200 }),
        2 => Some(TemperCost { shards: 1, ash: 300 }),
        3 => Some(TemperCost { shards: 1, ash: 400 }),
        4 => Some(TemperCost { shards: 1, ash: 500 }),
        _ => None,
    }
}

/// Attempts to temper `weapon` by +1 level, deducting `shards` and `ash` only on success.
pub fn apply_temper(
    temper_levels: &mut [u8; WEAPON_COUNT],
    weapon: WeaponId,
    shards: &mut u32,
    ash: &mut u32,
) -> Result<u8, TemperError> {
    let idx = weapon.index();
    let current = temper_levels[idx];
    let cost = match temper_cost(current) {
        Some(c) if current < MAX_TEMPER_LEVEL => c,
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

#[inline]
pub fn stat_curve(stat: u32) -> f32 {
    if stat == 0 {
        0.0
    } else if stat <= 20 {
        (stat as f32 / 20.0) * 0.45
    } else if stat <= 40 {
        0.45 + ((stat - 20) as f32 / 20.0) * 0.40
    } else {
        0.85 + ((stat.min(99) - 40) as f32 / 59.0) * 0.25
    }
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
    let stats = weapon.stats();
    let tempered_base = stats.base_damage * temper_damage_multiplier(temper_level);
    let scaling_sum = stats.str_scaling.multiplier() * stat_curve(str_stat)
        + stats.dex_scaling.multiplier() * stat_curve(dex)
        + stats.arc_scaling.multiplier() * stat_curve(arc);
    let raw = tempered_base * (1.0 + 0.45 * scaling_sum);

    let (mut physical, mut elemental) = if stats.element == ElementKind::Physical {
        (raw, 0.0)
    } else {
        (raw * 0.65, raw * 0.35)
    };

    let mut active_element = stats.element;
    let mut applied_status = stats.innate_status;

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

        for (expected_idx, &id) in WeaponId::ALL.iter().enumerate() {
            assert_eq!(id.index(), expected_idx);
            assert_eq!(WeaponId::from_index(expected_idx), Some(id));
            if expected_idx < BASE_WEAPON_COUNT {
                assert!(!id.is_boss_weapon());
            } else {
                assert!(id.is_boss_weapon());
            }
            let stats = id.stats();
            assert_eq!(stats.id, id);
            categories.insert(stats.category);
        }

        assert_eq!(WeaponId::from_index(WEAPON_COUNT), None);
        assert_eq!(WeaponId::from_index(999), None);
        assert_eq!(categories.len(), 6);
    }

    #[test]
    fn daggers_have_high_crit_and_bleed() {
        for &dagger in &[
            WeaponId::BloodlettingDirk,
            WeaponId::ExecutionersFangs,
            WeaponId::UmbralStiletto,
        ] {
            let stats = dagger.stats();
            assert_eq!(stats.category, WeaponCategory::Dagger);
            assert!(stats.crit_multiplier >= 2.2);
            assert!(stats.bleed_buildup > 0.0);
        }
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
    }

    #[test]
    fn tempering_clamps_bounds_and_handles_errors() {
        assert!((temper_damage_multiplier(99) - temper_damage_multiplier(5)).abs() < 1e-6);
        assert_eq!(temper_cost(5), None);
        assert_eq!(temper_cost(6), None);

        let mut levels = [0u8; WEAPON_COUNT];
        let mut shards = 0u32;
        let mut ash = 500u32;

        // Insufficient shards must not mutate shards, ash, or levels
        assert_eq!(
            apply_temper(&mut levels, WeaponId::ForgottenBlade, &mut shards, &mut ash),
            Err(TemperError::InsufficientShards)
        );
        assert_eq!(shards, 0);
        assert_eq!(ash, 500);
        assert_eq!(levels[WeaponId::ForgottenBlade.index()], 0);

        // Insufficient ash must not mutate shards, ash, or levels
        shards = 10;
        ash = 50;
        assert_eq!(
            apply_temper(&mut levels, WeaponId::ForgottenBlade, &mut shards, &mut ash),
            Err(TemperError::InsufficientAsh)
        );
        assert_eq!(shards, 10);
        assert_eq!(ash, 50);
        assert_eq!(levels[WeaponId::ForgottenBlade.index()], 0);

        // Full +0 -> +5 upgrade progression
        shards = 50;
        ash = 5000;
        for expected in 1..=MAX_TEMPER_LEVEL {
            let res = apply_temper(&mut levels, WeaponId::ForgottenBlade, &mut shards, &mut ash);
            assert_eq!(res, Ok(expected));
        }
        assert_eq!(levels[WeaponId::ForgottenBlade.index()], MAX_TEMPER_LEVEL);

        // Max level reached must not mutate balances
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
        let base_zero = compute_weapon_damage(WeaponId::ForgottenBlade, 0, 0, 0, 0, None);
        assert!(base_zero.total.is_finite());
        assert!((base_zero.total - WeaponId::ForgottenBlade.stats().base_damage).abs() < 1e-4);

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

        // Expired resin (0.0s) must have zero effect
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
