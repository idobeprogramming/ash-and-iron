//! Bestiary (6 standard 3D enemies) and 3 challenging two-phase Bosses with
//! distinct exploitable weaknesses and guaranteed unique Boss Weapon drops.

use crate::engine::mesh::{ActorPose, BossMeshKind, EnemyMeshKind};
use crate::engine::terminal::Rgb;
use crate::game::enemy_ai::EnemyBrain;
use crate::game::weapons::{DamageType, ElementKind, StatusKind, WeaponId};
use crate::game::world3d::ZoneId;
use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyArchetype {
    HollowHusk,
    AshHound,
    BoneCrossbowman,
    BloodFlagellant,
    BlackIronKnight,
    ShadowStalker,
    RootboundWraith,
    PlagueAcolyte,
    ClockworkSentinel,
    CanopySporeling,
    ForgeGolem,
    FrostRevenant,
    CathedralCantor,
    AbyssalStarborn,
    Syrith,
    Malakor,
    Vaelor,
    Ignis,
    Ferrum,
    Aurelia,
}

impl EnemyArchetype {
    pub const fn code_name(self) -> &'static str {
        match self {
            Self::HollowHusk => "HollowHusk",
            Self::AshHound => "AshHound",
            Self::BoneCrossbowman => "BoneCrossbowman",
            Self::BloodFlagellant => "BloodFlagellant",
            Self::BlackIronKnight => "BlackIronKnight",
            Self::ShadowStalker => "ShadowStalker",
            Self::RootboundWraith => "RootboundWraith",
            Self::PlagueAcolyte => "PlagueAcolyte",
            Self::ClockworkSentinel => "ClockworkSentinel",
            Self::CanopySporeling => "CanopySporeling",
            Self::ForgeGolem => "ForgeGolem",
            Self::FrostRevenant => "FrostRevenant",
            Self::CathedralCantor => "CathedralCantor",
            Self::AbyssalStarborn => "AbyssalStarborn",
            Self::Syrith => "Syrith",
            Self::Malakor => "Malakor",
            Self::Vaelor => "Vaelor",
            Self::Ignis => "Ignis",
            Self::Ferrum => "Ferrum",
            Self::Aurelia => "Aurelia",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::HollowHusk => "Hollow Husk",
            Self::AshHound => "Ash Hound",
            Self::BoneCrossbowman => "Bone Crossbowman",
            Self::BloodFlagellant => "Blood Flagellant",
            Self::BlackIronKnight => "Black Iron Knight",
            Self::ShadowStalker => "Shadow Stalker",
            Self::RootboundWraith => "Rootbound Wraith",
            Self::PlagueAcolyte => "Plague Acolyte",
            Self::ClockworkSentinel => "Clockwork Sentinel",
            Self::CanopySporeling => "Canopy Sporeling",
            Self::ForgeGolem => "Forge Golem",
            Self::FrostRevenant => "Frost Revenant",
            Self::CathedralCantor => "Cathedral Cantor",
            Self::AbyssalStarborn => "Abyssal Starborn",
            Self::Syrith => "Syrith, Matron of the Weeping Crypt",
            Self::Malakor => "Malakor, the Iron Ossuary",
            Self::Vaelor => "Vaelor, Keeper of the Extinguished Flame",
            Self::Ignis => "Ignis, Sovereign of the Ashcrown Caldera",
            Self::Ferrum => "Arch-Automaton Ferrum, Belfry Warden",
            Self::Aurelia => "Choir-Matriarch Aurelia of St. Vael",
        }
    }

    pub const fn boss_index(self) -> Option<usize> {
        match self {
            Self::Syrith => Some(0),
            Self::Malakor => Some(1),
            Self::Vaelor => Some(2),
            Self::Ignis => Some(3),
            Self::Ferrum => Some(4),
            Self::Aurelia => Some(5),
            _ => None,
        }
    }

    /// Stable `0..=19` vocal synthesizer profile index for this monster/boss archetype.
    pub const fn audio_id(self) -> u8 {
        match self {
            Self::HollowHusk => 0,
            Self::AshHound => 1,
            Self::BoneCrossbowman => 2,
            Self::BloodFlagellant => 3,
            Self::BlackIronKnight => 4,
            Self::ShadowStalker => 5,
            Self::RootboundWraith => 6,
            Self::PlagueAcolyte => 7,
            Self::ClockworkSentinel => 8,
            Self::CanopySporeling => 9,
            Self::ForgeGolem => 10,
            Self::FrostRevenant => 11,
            Self::CathedralCantor => 12,
            Self::AbyssalStarborn => 13,
            Self::Syrith => 14,
            Self::Malakor => 15,
            Self::Vaelor => 16,
            Self::Ignis => 17,
            Self::Ferrum => 18,
            Self::Aurelia => 19,
        }
    }

    pub const fn boss_weapon_drop(self) -> Option<WeaponId> {
        match self {
            Self::Syrith => Some(WeaponId::UmbralStiletto),
            Self::Malakor => Some(WeaponId::OssuaryGreathammer),
            Self::Vaelor => Some(WeaponId::GreatswordOfThePaleFlame),
            Self::Ignis => Some(WeaponId::CalderaTwinEdge),
            Self::Ferrum => Some(WeaponId::TombstoneHammer),
            Self::Aurelia => Some(WeaponId::BurialScythe),
            _ => None,
        }
    }

    pub const fn is_boss(self) -> bool {
        self.boss_index().is_some()
    }

    pub const fn enemy_mesh_kind(self) -> Option<EnemyMeshKind> {
        match self {
            Self::HollowHusk => Some(EnemyMeshKind::HollowHusk),
            Self::AshHound => Some(EnemyMeshKind::AshHound),
            Self::BoneCrossbowman => Some(EnemyMeshKind::BoneCrossbowman),
            Self::BloodFlagellant => Some(EnemyMeshKind::BloodFlagellant),
            Self::BlackIronKnight => Some(EnemyMeshKind::BlackIronKnight),
            Self::ShadowStalker => Some(EnemyMeshKind::ShadowStalker),
            Self::RootboundWraith => Some(EnemyMeshKind::RootboundWraith),
            Self::PlagueAcolyte => Some(EnemyMeshKind::PlagueAcolyte),
            Self::ClockworkSentinel => Some(EnemyMeshKind::ClockworkSentinel),
            Self::CanopySporeling => Some(EnemyMeshKind::CanopySporeling),
            Self::ForgeGolem => Some(EnemyMeshKind::ForgeGolem),
            Self::FrostRevenant => Some(EnemyMeshKind::FrostRevenant),
            Self::CathedralCantor => Some(EnemyMeshKind::CathedralCantor),
            Self::AbyssalStarborn => Some(EnemyMeshKind::AbyssalStarborn),
            _ => None,
        }
    }

    pub const fn boss_mesh_kind(self) -> Option<BossMeshKind> {
        match self {
            Self::Syrith => Some(BossMeshKind::Syrith),
            Self::Malakor => Some(BossMeshKind::Malakor),
            Self::Vaelor => Some(BossMeshKind::Vaelor),
            Self::Ignis => Some(BossMeshKind::Ignis),
            Self::Ferrum => Some(BossMeshKind::Ferrum),
            Self::Aurelia => Some(BossMeshKind::Aurelia),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyAttackKind {
    Melee,
    Horizontal,
    Slam,
    Bolt,
    DarknessCast,
}

impl EnemyAttackKind {
    pub fn from_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "horizontal" => Self::Horizontal,
            "slam" => Self::Slam,
            "bolt" => Self::Bolt,
            "darkness_cast" => Self::DarknessCast,
            _ => Self::Melee,
        }
    }

    pub const fn is_parryable(self) -> bool {
        matches!(self, Self::Melee | Self::Horizontal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyAiState {
    Idle,
    Chase,
    Windup {
        kind: EnemyAttackKind,
        remaining_ms: u32,
        total_ms: u32,
    },
    Recover {
        remaining_ms: u32,
    },
    Staggered {
        remaining_ms: u32,
        parried: bool,
    },
    /// Backstep / combat roll away from an incoming swing.
    Dodge {
        remaining_ms: u32,
        total_ms: u32,
    },
    /// Leashed: walking back to the spawn point.
    Returning,
}

#[derive(Debug, Clone)]
pub struct Enemy {
    pub id: String,
    pub archetype: EnemyArchetype,
    /// Save slot in `defeated_bosses` (an archetype may be fought in several arenas).
    pub boss_slot: Option<usize>,
    /// Proper name shown on the boss bar (overrides the archetype's name).
    pub title: Option<&'static str>,
    pub zone: ZoneId,
    pub level: u32,
    pub spawn_pos: Vec3,
    pub pos: Vec3,
    pub yaw: f32,
    pub walk_phase: f32,

    // Health & poise
    pub hp: f32,
    pub max_hp: f32,
    pub poise: f32,
    pub max_poise: f32,
    pub alive: bool,
    pub ash_reward: u32,

    // Visibility, lighting & tactical states
    pub illuminated: bool,
    pub illuminated_timer: f32,
    pub blinded: bool,
    pub blind_timer: f32,
    pub targetable: bool,
    pub guarding: bool,
    pub armor_cracked: bool,
    pub armor_integrity: f32,
    pub phase: u8,

    // Status buildups & active statuses
    pub bleed_buildup: f32,
    pub burn_timer: f32,
    pub frost_timer: f32,
    pub active_statuses: Vec<StatusKind>,

    // AI & combat timers
    pub ai_state: EnemyAiState,
    pub attack_cooldown: f32,
    pub hit_flash_timer: f32,
    pub aggro_range: f32,
    pub attack_range: f32,
    pub move_speed: f32,
    pub base_damage: f32,
    pub collision_radius: f32,
    pub attack_seq: u32,
    pub invader_idx: Option<usize>,
    pub invader_heals_left: u8,
    /// Open-world Legend index (see `world_legends::LEGENDS`).
    pub legend_idx: Option<usize>,
    pub source_npc_id: Option<usize>,
    pub custom_display_name: Option<String>,
    /// Themed variant look (dungeon rosters, overworld camps): colour tint and body scale.
    pub variant_tint: Option<crate::engine::terminal::Rgb>,
    pub variant_scale: f32,
    /// Phantom: unseen, untouchable and untargetable until the hand lantern (or a
    /// flashbang) shines on it.
    pub phantom: bool,
    /// Seconds since death (drives the topple-and-dissolve animation; saturates at
    /// [`DEATH_ANIM_SECS`]).
    pub death_timer: f32,

    /// Tactical AI memory, movesets & telegraph state (see `enemy_ai`).
    pub brain: EnemyBrain,
}

#[derive(Debug, Clone, Copy)]
pub struct InvaderTrigger {
    pub index: usize,
    pub name: &'static str,
    pub zone: ZoneId,
    pub spawn_pos: Vec3,
    pub level: u32,
    pub archetype: EnemyArchetype,
}

pub const INVADER_COUNT: usize = 14;

/// Length of the death animation: foes topple (bosses sink to their knees), then crumble
/// to embers and sink away.
pub const DEATH_ANIM_SECS: f32 = 1.9;

pub const INVADER_TRIGGERS: [InvaderTrigger; INVADER_COUNT] = [
    InvaderTrigger {
        index: 0,
        name: "Bloodfinger Vex",
        zone: ZoneId::BlightedHollow,
        spawn_pos: Vec3::new(36.0, 4.0, 250.0),
        level: 26,
        archetype: EnemyArchetype::BloodFlagellant,
    },
    InvaderTrigger {
        index: 1,
        name: "Pale Inquisitor Sol",
        zone: ZoneId::SunkenVaults,
        spawn_pos: Vec3::new(134.0, 2.0, 208.0),
        level: 48,
        archetype: EnemyArchetype::BlackIronKnight,
    },
    InvaderTrigger {
        index: 2,
        name: "Froststalker Nyx",
        zone: ZoneId::FrostfangAbyss,
        spawn_pos: Vec3::new(112.0, 12.0, 138.0),
        level: 66,
        archetype: EnemyArchetype::ShadowStalker,
    },
    InvaderTrigger {
        index: 3,
        name: "Ashen Executioner Morvath",
        zone: ZoneId::CalderaCastle,
        spawn_pos: Vec3::new(-140.0, 0.0, -24.0),
        level: 96,
        archetype: EnemyArchetype::BlackIronKnight,
    },
    InvaderTrigger {
        index: 4,
        name: "Warden-Slayer Krix",
        zone: ZoneId::AbyssalGaol,
        spawn_pos: Vec3::new(-166.0, -4.0, 298.0),
        level: 114,
        archetype: EnemyArchetype::BloodFlagellant,
    },
    InvaderTrigger {
        index: 5,
        name: "Rime-Bound Huntsman Vorik",
        zone: ZoneId::FrostpeakOverlook,
        spawn_pos: Vec3::new(-64.0, 34.0, 112.0),
        level: 10,
        archetype: EnemyArchetype::BloodFlagellant,
    },
    InvaderTrigger {
        index: 6,
        name: "Sunken Bell-Keeper Orin",
        zone: ZoneId::SunkenBasin,
        spawn_pos: Vec3::new(-191.0, 8.0, 196.0),
        level: 32,
        archetype: EnemyArchetype::BlackIronKnight,
    },
    InvaderTrigger {
        index: 7,
        name: "Pale Cathedral Heretic Lyra",
        zone: ZoneId::SepulcherNave,
        spawn_pos: Vec3::new(28.0, 12.0, 301.0),
        level: 85,
        archetype: EnemyArchetype::ShadowStalker,
    },
    InvaderTrigger {
        index: 8,
        name: "Barrow-Lurker Thorn",
        zone: ZoneId::RootboundBarrow,
        spawn_pos: Vec3::new(112.0, 2.0, 144.0),
        level: 15,
        archetype: EnemyArchetype::ShadowStalker,
    },
    InvaderTrigger {
        index: 9,
        name: "Cistern Butcher Merek",
        zone: ZoneId::SunkenAqueduct,
        spawn_pos: Vec3::new(-40.0, 2.0, 141.0),
        level: 24,
        archetype: EnemyArchetype::BloodFlagellant,
    },
    InvaderTrigger {
        index: 10,
        name: "Clockwork Saboteur Vane",
        zone: ZoneId::ClockworkSpire,
        spawn_pos: Vec3::new(-41.0, 30.0, 250.0),
        level: 50,
        archetype: EnemyArchetype::BlackIronKnight,
    },
    InvaderTrigger {
        index: 11,
        name: "Canopy Stalker Sylva",
        zone: ZoneId::CanopyHollow,
        spawn_pos: Vec3::new(70.0, -14.0, 108.0),
        level: 56,
        archetype: EnemyArchetype::ShadowStalker,
    },
    InvaderTrigger {
        index: 12,
        name: "Smelter Reaver Durn",
        zone: ZoneId::BlackironMines,
        spawn_pos: Vec3::new(-28.0, -12.0, 102.0),
        level: 66,
        archetype: EnemyArchetype::BlackIronKnight,
    },
    InvaderTrigger {
        index: 13,
        name: "Star-Eater Malis",
        zone: ZoneId::AshenUnderdark,
        spawn_pos: Vec3::new(0.0, -22.0, 2.0),
        level: 118,
        archetype: EnemyArchetype::BlackIronKnight,
    },
];

impl Enemy {
    pub fn spawn(
        id: &str,
        archetype: EnemyArchetype,
        zone: ZoneId,
        pos: Vec3,
        already_defeated: bool,
    ) -> Self {
        let (min_lv, max_lv) = zone.recommended_level();
        let default_lv = (min_lv + max_lv) / 2;
        Self::spawn_scaled(id, archetype, zone, pos, default_lv.max(1), already_defeated)
    }

    /// Re-binds a boss to another `defeated_bosses` slot (same archetype, new arena).
    pub fn with_boss_slot(mut self, slot: usize) -> Self {
        self.boss_slot = Some(slot);
        self
    }

    /// Turns this enemy into a phantom only lantern light reveals.
    pub fn with_phantom(mut self) -> Self {
        self.phantom = true;
        self.illuminated = false;
        self.illuminated_timer = 0.0;
        self.targetable = false;
        self
    }

    /// Hidden from sight and blades: an unlit Shadow Stalker or phantom.
    #[inline]
    pub fn is_concealed(&self) -> bool {
        (self.archetype == EnemyArchetype::ShadowStalker || self.phantom) && !self.illuminated
    }

    pub fn with_title(mut self, title: &'static str) -> Self {
        self.title = Some(title);
        self
    }

    /// Rescales a re-used boss archetype for an open-world arena of `level`
    /// (hp, damage, poise and bounty grow with the level gap to the archetype's home).
    pub fn with_boss_level(mut self, level: u32) -> Self {
        let home = match self.archetype {
            EnemyArchetype::Syrith => 12.0,
            EnemyArchetype::Malakor => 18.0,
            EnemyArchetype::Vaelor => 24.0,
            EnemyArchetype::Ferrum => 28.0,
            EnemyArchetype::Aurelia => 34.0,
            EnemyArchetype::Ignis => 36.0,
            _ => level as f32,
        };
        // Elden-Ring-style: a boss's health and damage follow its arena level, its bounty
        // is worth several level-ups for the player that arena is meant for.
        let k = (1.0 + (level as f32 - home) * 0.06).clamp(0.45, 2.6);
        let lv = level.max(1);
        self.level = lv;
        self.max_hp = (self.max_hp * crate::game::balance::boss_hp_mult(lv)).round();
        if self.alive {
            self.hp = self.max_hp;
        }
        self.max_poise = (self.max_poise * k.sqrt()).round();
        self.poise = self.max_poise;
        self.base_damage *= crate::game::balance::boss_damage_mult(lv);
        self.ash_reward = crate::game::balance::boss_bounty(lv);
        self.brain.last_hp = self.hp;
        self
    }

    /// Themed variant: unique name, tint, size, and a small stat multiplier.
    pub fn with_variant(mut self, name: &str, tint: crate::engine::terminal::Rgb, scale: f32, power: f32) -> Self {
        self.custom_display_name = Some(name.to_string());
        self.variant_tint = Some(tint);
        self.variant_scale = scale;
        self.max_hp = (self.max_hp * power).round();
        if self.alive {
            self.hp = self.max_hp;
        }
        self.base_damage *= power.sqrt();
        self.ash_reward = (self.ash_reward as f32 * power).round() as u32;
        self.collision_radius *= scale;
        self.brain.last_hp = self.hp;
        self
    }

    /// Name for the HUD (boss title, else the archetype's name).
    pub fn display_name(&self) -> &'static str {
        self.title.unwrap_or(self.archetype.display_name())
    }

    pub fn spawn_scaled(
        id: &str,
        archetype: EnemyArchetype,
        zone: ZoneId,
        pos: Vec3,
        level: u32,
        already_defeated: bool,
    ) -> Self {
        let lv = level.max(1);
        let (base_hp, base_poise, base_ash, aggro, range, speed, base_dmg, radius, init_illum, init_guard) =
            match archetype {
                EnemyArchetype::HollowHusk => (82.0, 24.0, 80, 12.0, 2.2, 2.6, 22.0, 0.55, true, false),
                EnemyArchetype::AshHound => (50.0, 20.0, 90, 14.0, 2.1, 4.4, 20.0, 0.50, true, false),
                EnemyArchetype::BoneCrossbowman => (55.0, 20.0, 100, 18.0, 14.0, 2.0, 24.0, 0.50, true, false),
                EnemyArchetype::BloodFlagellant => (85.0, 35.0, 130, 13.0, 2.3, 3.6, 24.0, 0.55, true, false),
                EnemyArchetype::BlackIronKnight => (150.0, 80.0, 260, 14.0, 2.6, 2.4, 34.0, 0.72, true, true),
                EnemyArchetype::ShadowStalker => (90.0, 25.0, 180, 13.0, 2.3, 4.1, 28.0, 0.55, false, false),
                EnemyArchetype::RootboundWraith => (105.0, 38.0, 190, 15.0, 2.8, 3.8, 28.0, 0.58, true, false),
                EnemyArchetype::PlagueAcolyte => (96.0, 32.0, 185, 16.0, 2.6, 3.3, 27.0, 0.56, true, false),
                EnemyArchetype::ClockworkSentinel => (175.0, 95.0, 310, 14.0, 2.8, 2.3, 38.0, 0.78, true, true),
                EnemyArchetype::CanopySporeling => (160.0, 85.0, 270, 13.0, 2.4, 2.6, 36.0, 0.74, true, false),
                EnemyArchetype::ForgeGolem => (220.0, 120.0, 380, 15.0, 3.0, 2.1, 46.0, 0.88, true, false),
                EnemyArchetype::FrostRevenant => (135.0, 48.0, 300, 16.0, 2.7, 4.0, 36.0, 0.62, true, false),
                EnemyArchetype::CathedralCantor => (115.0, 36.0, 290, 20.0, 14.5, 2.5, 34.0, 0.58, true, false),
                EnemyArchetype::AbyssalStarborn => (165.0, 62.0, 440, 18.0, 2.7, 4.3, 44.0, 0.65, true, false),
                EnemyArchetype::Syrith => (420.0, 70.0, 1200, 22.0, 2.9, 4.2, 34.0, 0.75, false, false),
                EnemyArchetype::Malakor => (520.0, 120.0, 1800, 24.0, 3.4, 2.5, 44.0, 1.05, true, false),
                EnemyArchetype::Vaelor => (740.0, 100.0, 3000, 26.0, 3.3, 3.8, 36.0, 0.90, true, false),
                EnemyArchetype::Ignis => (1250.0, 160.0, 6500, 28.0, 3.8, 3.4, 62.0, 1.15, true, false),
                EnemyArchetype::Ferrum => (860.0, 150.0, 4200, 26.0, 3.6, 2.9, 52.0, 1.10, true, false),
                EnemyArchetype::Aurelia => (1080.0, 115.0, 5600, 28.0, 3.5, 4.1, 58.0, 0.92, true, false),
            };

        // Progressive Souls-like difficulty scaling for open-world dungeons (Lv 1..42):
        // High-level early-access dungeons (Frostfang Lv 20, Cinder Lv 24, Volcano Castle Lv 34, Gaol Lv 38)
        // hit brutally hard against under-leveled players while granting massive Ash bounties!
        let d = (lv.saturating_sub(1)) as f32;
        let (hp_mult, dmg_mult, poise_mult, ash_mult) = if archetype.is_boss() {
            (1.0, 1.0, 1.0, 1.0)
        } else {
            (
                crate::game::balance::enemy_hp_mult(lv),
                crate::game::balance::enemy_damage_mult(lv),
                1.0 + 0.035 * d,
                crate::game::balance::enemy_ash_mult(lv),
            )
        };
        let max_hp = (base_hp * hp_mult).round();
        let max_poise = (base_poise * poise_mult).round();
        let dmg = base_dmg * dmg_mult;
        let ash_reward = ((base_ash as f32) * ash_mult).round() as u32;

        let targetable = archetype != EnemyArchetype::ShadowStalker || init_illum;

        Self {
            id: id.to_string(),
            archetype,
            boss_slot: archetype.boss_index(),
            title: None,
            zone,
            level: lv,
            spawn_pos: pos,
            pos,
            yaw: std::f32::consts::PI,
            walk_phase: 0.0,
            hp: if already_defeated { 0.0 } else { max_hp },
            max_hp,
            poise: max_poise,
            max_poise,
            alive: !already_defeated,
            ash_reward,
            illuminated: init_illum,
            illuminated_timer: 0.0,
            blinded: false,
            blind_timer: 0.0,
            targetable,
            guarding: init_guard,
            armor_cracked: false,
            armor_integrity: 100.0,
            phase: 1,
            bleed_buildup: 0.0,
            burn_timer: 0.0,
            frost_timer: 0.0,
            active_statuses: Vec::new(),
            ai_state: EnemyAiState::Idle,
            attack_cooldown: 0.6,
            hit_flash_timer: 0.0,
            aggro_range: aggro,
            attack_range: range,
            move_speed: speed,
            base_damage: dmg,
            collision_radius: radius,
            attack_seq: 0,
            invader_idx: None,
            invader_heals_left: 0,
            legend_idx: None,
            source_npc_id: None,
            custom_display_name: None,
            variant_tint: None,
            variant_scale: 1.0,
            phantom: false,
            death_timer: if already_defeated { DEATH_ANIM_SECS } else { 0.0 },
            brain: EnemyBrain::new(id, pos, max_hp),
        }
    }

    /// Spawns a crimson Dark Spirit Invading NPC emerging from smoke!
    pub fn spawn_invader(trig: InvaderTrigger) -> Self {
        let mut e = Self::spawn_scaled(
            &format!("Invader_{}", trig.index),
            trig.archetype,
            trig.zone,
            trig.spawn_pos,
            trig.level,
            false,
        );
        e.max_hp = (e.max_hp * 1.45).round();
        e.hp = e.max_hp;
        e.ash_reward = e.ash_reward.saturating_mul(3);
        e.illuminated = true;
        e.targetable = true;
        e.aggro_range = 24.0;
        e.invader_idx = Some(trig.index);
        e.invader_heals_left = 1;
        e.custom_display_name = Some(format!("Dark Spirit {}", trig.name));
        e.brain.last_hp = e.hp;
        // Dark Spirits arrive hunting: no sneaking past an invader.
        e.brain.alerted = true;
        e
    }

    /// Spawns a provoked friendly NPC as a permanent-death hostile combatant!
    pub fn spawn_hostile_npc(npc: &crate::game::npcs::NpcDef) -> Self {
        let archetype = match npc.role_style {
            1 | 3 | 5 => EnemyArchetype::BlackIronKnight,
            2 | 6 => EnemyArchetype::BloodFlagellant,
            4 | 8 => EnemyArchetype::ShadowStalker,
            _ => EnemyArchetype::HollowHusk,
        };
        let lv = npc.combat_level.max(4);
        let mut e = Self::spawn_scaled(
            &format!("HostileNpc_{}", npc.id),
            archetype,
            npc.zone,
            npc.pos,
            lv,
            false,
        );
        e.max_hp = (e.max_hp * 1.35).round();
        e.hp = e.max_hp;
        e.ash_reward = 350 + lv * 45;
        e.illuminated = true;
        e.targetable = true;
        e.aggro_range = 28.0;
        e.source_npc_id = Some(npc.id);
        e.invader_heals_left = 1;
        e.custom_display_name = Some(format!("{} ({})", npc.name, npc.title));
        e.brain.last_hp = e.hp;
        e.brain.alerted = true;
        e
    }

    pub fn respawn_standard(&mut self) {
        if self.archetype.is_boss() || self.source_npc_id.is_some() || self.legend_idx.is_some() {
            return;
        }
        self.alive = true;
        self.death_timer = 0.0;
        self.pos = self.spawn_pos;
        self.hp = self.max_hp;
        self.poise = self.max_poise;
        self.bleed_buildup = 0.0;
        self.burn_timer = 0.0;
        self.frost_timer = 0.0;
        self.blinded = false;
        self.blind_timer = 0.0;
        self.illuminated = self.archetype != EnemyArchetype::ShadowStalker && !self.phantom;
        self.illuminated_timer = 0.0;
        self.targetable = self.illuminated;
        self.guarding = self.archetype == EnemyArchetype::BlackIronKnight;
        self.active_statuses.clear();
        self.ai_state = EnemyAiState::Idle;
        self.attack_cooldown = 0.6;
        self.brain.reset_combat(self.max_hp);
        self.yaw = self.brain.home_yaw;
    }

    pub fn reset_boss_after_player_death(&mut self) {
        if !self.archetype.is_boss() || !self.alive {
            return;
        }
        self.pos = self.spawn_pos;
        self.hp = self.max_hp;
        self.poise = self.max_poise;
        self.phase = 1;
        self.armor_cracked = false;
        self.armor_integrity = 100.0;
        self.illuminated = self.archetype != EnemyArchetype::Syrith;
        self.illuminated_timer = 0.0;
        self.blinded = false;
        self.blind_timer = 0.0;
        self.bleed_buildup = 0.0;
        self.burn_timer = 0.0;
        self.frost_timer = 0.0;
        self.active_statuses.clear();
        self.ai_state = EnemyAiState::Idle;
        self.attack_cooldown = 0.8;
        self.brain.reset_combat(self.max_hp);
        self.yaw = self.brain.home_yaw;
    }

    #[inline]
    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()).normalize_or_zero()
    }

    #[inline]
    pub fn is_staggered(&self) -> bool {
        matches!(self.ai_state, EnemyAiState::Staggered { .. })
    }

    #[inline]
    pub fn is_parried(&self) -> bool {
        matches!(self.ai_state, EnemyAiState::Staggered { parried: true, .. })
    }

    #[inline]
    pub fn active_windup_kind(&self) -> Option<EnemyAttackKind> {
        match self.ai_state {
            EnemyAiState::Windup { kind, .. } => Some(kind),
            _ => None,
        }
    }

    pub fn add_status_tag(&mut self, status: StatusKind) {
        if !self.active_statuses.contains(&status) {
            self.active_statuses.push(status);
        }
    }

    /// Computes tactical weakness/resistance multiplier for an incoming attack.
    pub fn weakness_multiplier(
        &self,
        dmg_type: DamageType,
        element: ElementKind,
        is_heavy: bool,
    ) -> f32 {
        let mut mult = 1.0f32;
        match self.archetype {
            EnemyArchetype::Syrith => {
                if self.illuminated {
                    mult *= crate::game::items::FLASHBANG_SYRITH_DAMAGE_MULT; // 1.35x when lit by Flashbang
                }
                if dmg_type == DamageType::Thrust {
                    mult *= 1.20;
                }
            }
            EnemyArchetype::Malakor => {
                if element == ElementKind::Fire {
                    mult *= 1.35;
                }
                if self.armor_cracked {
                    mult *= 1.45;
                } else if dmg_type == DamageType::Strike || is_heavy {
                    mult *= 1.20;
                } else {
                    mult *= 0.70;
                }
            }
            EnemyArchetype::Vaelor => {
                if element == ElementKind::Frost {
                    mult *= 1.25;
                }
                if dmg_type == DamageType::Strike {
                    mult *= 1.15;
                }
            }
            EnemyArchetype::BlackIronKnight | EnemyArchetype::ClockworkSentinel => {
                if dmg_type == DamageType::Strike || is_heavy {
                    mult *= 1.35;
                } else if self.guarding {
                    mult *= 0.55;
                }
            }
            EnemyArchetype::RootboundWraith | EnemyArchetype::CanopySporeling => {
                if element == ElementKind::Fire {
                    mult *= 1.42;
                }
            }
            EnemyArchetype::PlagueAcolyte => {
                if element == ElementKind::Fire {
                    mult *= 1.35;
                }
            }
            EnemyArchetype::ForgeGolem => {
                if element == ElementKind::Fire {
                    mult *= 0.55;
                } else if element == ElementKind::Frost || dmg_type == DamageType::Strike {
                    mult *= 1.38;
                }
            }
            EnemyArchetype::FrostRevenant => {
                if element == ElementKind::Frost {
                    mult *= 0.55;
                } else if element == ElementKind::Fire {
                    mult *= 1.45;
                }
            }
            EnemyArchetype::CathedralCantor => {
                if dmg_type == DamageType::Slash {
                    mult *= 1.28;
                }
            }
            EnemyArchetype::AbyssalStarborn => {
                if element == ElementKind::Fire || dmg_type == DamageType::Strike {
                    mult *= 1.22;
                }
            }
            _ => {}
        }
        if self.frost_timer > 0.0 {
            mult *= 1.15;
        }
        mult
    }

    pub fn build_pose(&self) -> ActorPose {
        let mut pose = ActorPose {
            walk_phase: self.walk_phase,
            guard: self.guarding,
            hit_flash: self.hit_flash_timer > 0.0,
            phase2: self.phase >= 2,
            has_shield: self.archetype == EnemyArchetype::BlackIronKnight,
            ..Default::default()
        };

        if self.burn_timer > 0.0 {
            pose.resin_color = Some(Rgb::EMBER);
        } else if self.frost_timer > 0.0 {
            pose.resin_color = Some(Rgb::PALE_FLAME);
        }
        // Windup / hold / follow-through, dodge rolls, perilous crimson glow, frenzy.
        crate::game::enemy_ai::decorate_pose(self, &mut pose);
        pose
    }

    /// Legacy fixed attack rotation (kept for tooling / scripted fixtures).
    /// The live AI picks moves from `enemy_ai::moveset` with weighted, situational selection.
    pub fn choose_attack(&mut self) -> (EnemyAttackKind, u32) {
        self.attack_seq = self.attack_seq.wrapping_add(1);
        match self.archetype {
            EnemyArchetype::BoneCrossbowman => (EnemyAttackKind::Bolt, 540),
            EnemyArchetype::Syrith => {
                if self.phase >= 2 && self.attack_seq % 2 == 0 {
                    (EnemyAttackKind::Horizontal, 380)
                } else {
                    (EnemyAttackKind::Melee, 440)
                }
            }
            EnemyArchetype::Malakor => {
                if self.phase >= 2 && self.attack_seq % 2 == 0 {
                    (EnemyAttackKind::Slam, 680)
                } else if self.attack_seq % 3 == 0 {
                    (EnemyAttackKind::Slam, 740)
                } else {
                    (EnemyAttackKind::Horizontal, 580)
                }
            }
            EnemyArchetype::Vaelor => {
                if self.phase >= 2 && self.attack_seq % 3 == 0 {
                    (EnemyAttackKind::DarknessCast, 720)
                } else if self.attack_seq % 2 == 0 {
                    (EnemyAttackKind::Horizontal, 440)
                } else {
                    (EnemyAttackKind::Slam, 580)
                }
            }
            EnemyArchetype::BlackIronKnight => {
                if self.attack_seq % 2 == 0 {
                    (EnemyAttackKind::Horizontal, 520)
                } else {
                    (EnemyAttackKind::Melee, 480)
                }
            }
            _ => (EnemyAttackKind::Melee, 460),
        }
    }
}

/// Spawns enemies & 4 two-phase Bosses scaled to each zone's difficulty level across the 19-zone open world.
pub fn spawn_world_enemies(defeated_bosses: &[bool]) -> Vec<Enemy> {
    let mut all = legacy_world_enemies(defeated_bosses);
    all.extend(crate::game::world_hiemal::hiemal_enemies(defeated_bosses));
    crate::game::world_regions::region_enemies(defeated_bosses, &mut all);
    all
}

fn legacy_world_enemies(defeated_bosses: &[bool]) -> Vec<Enemy> {
    let boss_dead = |i: usize| defeated_bosses.get(i).copied().unwrap_or(false);
    vec![
        // Frostpeak Summit Overlook (Lv 1-5)
        Enemy::spawn_scaled("FrostHusk_01", EnemyArchetype::HollowHusk, ZoneId::FrostpeakOverlook, Vec3::new(10.0, 28.0, 108.0), 2, false),
        // Open World #1: Windswept Graveyard & Foothills (Lv 8-14)
        Enemy::spawn_scaled("HollowHusk_01", EnemyArchetype::HollowHusk, ZoneId::WindsweptGraveyard, Vec3::new(-4.0, 12.0, 174.0), 8, false),
        Enemy::spawn_scaled("HollowHusk_02", EnemyArchetype::HollowHusk, ZoneId::WindsweptGraveyard, Vec3::new(18.0, 12.0, 178.0), 10, false),
        Enemy::spawn_scaled("AshHound_01", EnemyArchetype::AshHound, ZoneId::WindsweptGraveyard, Vec3::new(-18.0, 12.0, 188.0), 9, false),
        Enemy::spawn_scaled("BoneCrossbowman_01", EnemyArchetype::BoneCrossbowman, ZoneId::WindsweptGraveyard, Vec3::new(5.0, 12.0, 192.0), 11, false),
        Enemy::spawn_scaled("AshHound_02", EnemyArchetype::AshHound, ZoneId::WindsweptGraveyard, Vec3::new(30.0, 12.0, 204.0), 13, false),
        // Dungeon #1: Weeping Catacombs (Lv 14-20)
        Enemy::spawn_scaled("HollowHusk_Cat01", EnemyArchetype::HollowHusk, ZoneId::WeepingCatacombs, Vec3::new(58.0, 12.0, 178.0), 14, false),
        Enemy::spawn_scaled("BloodFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::WeepingCatacombs, Vec3::new(72.0, 12.0, 172.0), 16, false),
        Enemy::spawn_scaled("ShadowStalker_01", EnemyArchetype::ShadowStalker, ZoneId::WeepingCatacombs, Vec3::new(66.0, 2.0, 218.0), 18, false),
        Enemy::spawn_scaled("BloodFlagellant_Cat02", EnemyArchetype::BloodFlagellant, ZoneId::WeepingCatacombs, Vec3::new(89.5, 2.0, 218.0), 19, false),
        // Dungeon #2: The Blighted Warrens (Lv 22-28)
        Enemy::spawn_scaled("PlagueAcolyte_War01", EnemyArchetype::PlagueAcolyte, ZoneId::BlightedHollow, Vec3::new(26.0, 4.0, 240.0), 22, false),
        Enemy::spawn_scaled("PlagueAcolyte_War02", EnemyArchetype::PlagueAcolyte, ZoneId::BlightedHollow, Vec3::new(42.0, 4.0, 244.0), 25, false),
        Enemy::spawn_scaled("ShadowStalker_War01", EnemyArchetype::ShadowStalker, ZoneId::BlightedHollow, Vec3::new(32.0, 4.0, 258.0), 27, false),
        // Open World #2: Sunken Basin Flooded Ruins (Lv 26-34)
        Enemy::spawn_scaled("HollowHusk_Bas01", EnemyArchetype::HollowHusk, ZoneId::SunkenBasin, Vec3::new(-86.0, 2.0, 184.0), 26, false),
        Enemy::spawn_scaled("AshHound_Bas01", EnemyArchetype::AshHound, ZoneId::SunkenBasin, Vec3::new(-118.0, 2.0, 191.0), 29, false),
        Enemy::spawn_scaled("BlackIronKnight_Bas01", EnemyArchetype::BlackIronKnight, ZoneId::SunkenBasin, Vec3::new(-102.0, 2.0, 222.0), 33, false),
        // Dungeon #3: Rust Cloister & Iron Belfry (Lv 38-46)
        Enemy::spawn_scaled("BlackIronKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::RustCloister, Vec3::new(-98.0, 12.0, 252.0), 39, false),
        Enemy::spawn_scaled("BoneCrossbowman_Clo01", EnemyArchetype::BoneCrossbowman, ZoneId::RustCloister, Vec3::new(-78.0, 12.0, 248.0), 40, false),
        Enemy::spawn_scaled("BloodFlagellant_Clo01", EnemyArchetype::BloodFlagellant, ZoneId::RustCloister, Vec3::new(-112.0, 16.0, 278.0), 43, false),
        Enemy::spawn_scaled("ClockworkSentinel_Clo02", EnemyArchetype::ClockworkSentinel, ZoneId::RustCloister, Vec3::new(-84.0, 16.0, 280.0), 45, false),
        // Dungeon #4: Drowned Archive (Lv 44-54)
        Enemy::spawn_scaled("ShadowStalker_Arc01", EnemyArchetype::ShadowStalker, ZoneId::SunkenVaults, Vec3::new(124.0, 2.0, 200.0), 45, false),
        Enemy::spawn_scaled("CathedralCantor_Arc01", EnemyArchetype::CathedralCantor, ZoneId::SunkenVaults, Vec3::new(146.0, 2.0, 212.0), 48, false),
        Enemy::spawn_scaled("BlackIronKnight_Arc01", EnemyArchetype::BlackIronKnight, ZoneId::SunkenVaults, Vec3::new(152.0, 2.0, 178.0), 52, false),
        // Open World #3: Grand Viaduct (Lv 56-64)
        Enemy::spawn_scaled("BlackIronKnight_Via01", EnemyArchetype::BlackIronKnight, ZoneId::GrandViaduct, Vec3::new(-24.0, 12.0, 258.0), 58, false),
        Enemy::spawn_scaled("CathedralCantor_Via01", EnemyArchetype::CathedralCantor, ZoneId::GrandViaduct, Vec3::new(2.0, 12.0, 260.0), 61, false),
        // Dungeon #5: FROSTFANG ABYSS (EARLY-ACCESS HIGH-LEVEL Lv 62-72!)
        Enemy::spawn_scaled("FrostRevenant_01", EnemyArchetype::FrostRevenant, ZoneId::FrostfangAbyss, Vec3::new(94.0, 24.0, 102.0), 63, false),
        Enemy::spawn_scaled("FrostRevenant_02", EnemyArchetype::FrostRevenant, ZoneId::FrostfangAbyss, Vec3::new(132.0, 12.0, 114.0), 66, false),
        Enemy::spawn_scaled("FrostFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::FrostfangAbyss, Vec3::new(108.0, 12.0, 140.0), 69, false),
        Enemy::spawn_scaled("FrostRevenant_03", EnemyArchetype::FrostRevenant, ZoneId::FrostfangAbyss, Vec3::new(84.0, 12.0, 144.0), 72, false),
        // Dungeon #6: OBSIDIAN CINDER TRENCH (Lv 68-78!)
        Enemy::spawn_scaled("CinderFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::CinderTrench, Vec3::new(-118.0, -12.0, 106.0), 69, false),
        Enemy::spawn_scaled("ForgeGolem_Cin01", EnemyArchetype::ForgeGolem, ZoneId::CinderTrench, Vec3::new(-106.0, -12.0, 86.0), 73, false),
        Enemy::spawn_scaled("CinderStalker_01", EnemyArchetype::ShadowStalker, ZoneId::CinderTrench, Vec3::new(-132.0, -12.0, 82.0), 76, false),
        // Dungeon #7: Sepulcher Nave (Endgame Cathedral Lv 80-88)
        Enemy::spawn_scaled("SepulcherKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::SepulcherNave, Vec3::new(-12.0, 12.0, 282.0), 81, false),
        Enemy::spawn_scaled("CathedralCantor_Sep01", EnemyArchetype::CathedralCantor, ZoneId::SepulcherNave, Vec3::new(-28.0, 12.0, 288.0), 84, false),
        Enemy::spawn_scaled("SepulcherKnight_02", EnemyArchetype::BlackIronKnight, ZoneId::SepulcherNave, Vec3::new(-12.0, 16.0, 310.0), 87, false),
        // Dungeon #8: ASHCROWN VOLCANO CITADEL (Lv 88-100!)
        Enemy::spawn_scaled("ForgeGolem_Cal01", EnemyArchetype::ForgeGolem, ZoneId::CalderaCastle, Vec3::new(-138.0, -8.0, 14.0), 90, false),
        Enemy::spawn_scaled("CalderaFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::CalderaCastle, Vec3::new(-156.0, -8.0, 6.0), 93, false),
        Enemy::spawn_scaled("ForgeGolem_Cal02", EnemyArchetype::ForgeGolem, ZoneId::CalderaCastle, Vec3::new(-140.0, 0.0, -24.0), 97, false),
        Enemy::spawn_scaled("CalderaCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::CalderaCastle, Vec3::new(-120.0, 0.0, -28.0), 99, false),
        // Dungeon #9: THE ABYSSAL GAOL (Ultra-Endgame Prison Lv 105-120!)
        Enemy::spawn_scaled("GaolWarden_01", EnemyArchetype::BlackIronKnight, ZoneId::AbyssalGaol, Vec3::new(-152.0, 12.0, 256.0), 107, false),
        Enemy::spawn_scaled("AbyssalStarborn_Gaol01", EnemyArchetype::AbyssalStarborn, ZoneId::AbyssalGaol, Vec3::new(-178.0, -4.0, 284.0), 112, false),
        Enemy::spawn_scaled("GaolWarden_02", EnemyArchetype::BlackIronKnight, ZoneId::AbyssalGaol, Vec3::new(-162.0, -4.0, 300.0), 118, false),
        // =====================================================================
        // EXPANDED MULTI-TIER WINGS, CATWALKS, CELLARS & LABYRINTH GARRISONS (+40 Enemies!)
        // =====================================================================
        Enemy::spawn_scaled("CavernLedgeHusk_01", EnemyArchetype::HollowHusk, ZoneId::TorchProcessional, Vec3::new(17.0, 28.0, 72.0), 2, false),
        Enemy::spawn_scaled("WatchtowerHound_01", EnemyArchetype::AshHound, ZoneId::FrostpeakOverlook, Vec3::new(-56.0, 34.0, 112.0), 5, false),
        Enemy::spawn_scaled("WatchtowerCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::FrostpeakOverlook, Vec3::new(-68.0, 34.0, 122.0), 7, false),
        Enemy::spawn_scaled("WatchtowerKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::FrostpeakOverlook, Vec3::new(-66.0, 34.0, 96.0), 9, false),
        Enemy::spawn_scaled("CellarHusk_01", EnemyArchetype::HollowHusk, ZoneId::WindsweptGraveyard, Vec3::new(-40.0, 6.0, 138.0), 11, false),
        Enemy::spawn_scaled("CellarFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::WindsweptGraveyard, Vec3::new(-37.0, 6.0, 133.0), 13, false),
        Enemy::spawn_scaled("TerraceCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::WindsweptGraveyard, Vec3::new(-22.0, 15.0, 204.0), 12, false),
        Enemy::spawn_scaled("OssuaryHusk_01", EnemyArchetype::HollowHusk, ZoneId::WeepingCatacombs, Vec3::new(112.0, 2.0, 238.0), 16, false),
        Enemy::spawn_scaled("OssuaryCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::WeepingCatacombs, Vec3::new(142.0, -4.0, 246.0), 18, false),
        Enemy::spawn_scaled("OssuaryStalker_01", EnemyArchetype::ShadowStalker, ZoneId::WeepingCatacombs, Vec3::new(144.0, -4.0, 262.0), 19, false),
        Enemy::spawn_scaled("OssuaryKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::WeepingCatacombs, Vec3::new(114.0, -4.0, 258.0), 20, false),
        Enemy::spawn_scaled("RootHound_01", EnemyArchetype::AshHound, ZoneId::BlightedHollow, Vec3::new(56.0, -2.0, 298.0), 24, false),
        Enemy::spawn_scaled("RootFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::BlightedHollow, Vec3::new(70.0, -2.0, 290.0), 26, false),
        Enemy::spawn_scaled("RootStalker_01", EnemyArchetype::ShadowStalker, ZoneId::BlightedHollow, Vec3::new(66.0, -2.0, 308.0), 28, false),
        Enemy::spawn_scaled("LoftCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::BlightedHollow, Vec3::new(86.0, 5.0, 308.0), 27, false),
        Enemy::spawn_scaled("BellIslandHound_01", EnemyArchetype::AshHound, ZoneId::SunkenBasin, Vec3::new(-170.0, 2.0, 186.0), 30, false),
        Enemy::spawn_scaled("BellIslandCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::SunkenBasin, Vec3::new(-170.0, 2.0, 206.0), 32, false),
        Enemy::spawn_scaled("BellTowerKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::SunkenBasin, Vec3::new(-190.0, 8.0, 202.0), 35, false),
        Enemy::spawn_scaled("ArmoryFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::RustCloister, Vec3::new(-60.0, 12.0, 262.0), 42, false),
        Enemy::spawn_scaled("ArmoryKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::RustCloister, Vec3::new(-60.0, 12.0, 276.0), 44, false),
        Enemy::spawn_scaled("BelfryCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::RustCloister, Vec3::new(-52.0, 18.0, 282.0), 46, false),
        Enemy::spawn_scaled("RotundaStalker_01", EnemyArchetype::ShadowStalker, ZoneId::SunkenVaults, Vec3::new(186.0, 2.0, 178.0), 49, false),
        Enemy::spawn_scaled("RotundaKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::SunkenVaults, Vec3::new(208.0, 2.0, 188.0), 52, false),
        Enemy::spawn_scaled("GalleryCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::SunkenVaults, Vec3::new(192.0, 9.0, 194.0), 50, false),
        Enemy::spawn_scaled("GalleryKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::SunkenVaults, Vec3::new(204.0, 9.0, 206.0), 54, false),
        Enemy::spawn_scaled("GlacierFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::FrostfangAbyss, Vec3::new(178.0, 4.0, 138.0), 66, false),
        Enemy::spawn_scaled("GlacierStalker_01", EnemyArchetype::ShadowStalker, ZoneId::FrostfangAbyss, Vec3::new(190.0, 4.0, 118.0), 69, false),
        Enemy::spawn_scaled("GlacierKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::FrostfangAbyss, Vec3::new(184.0, 18.0, 88.0), 72, false),
        Enemy::spawn_scaled("RavineFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::CinderTrench, Vec3::new(-182.0, -12.0, 94.0), 72, false),
        Enemy::spawn_scaled("RavineKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::CinderTrench, Vec3::new(-196.0, -6.0, 92.0), 76, false),
        Enemy::spawn_scaled("RavineCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::CinderTrench, Vec3::new(-198.0, -6.0, 104.0), 75, false),
        Enemy::spawn_scaled("SiegeCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::CalderaCastle, Vec3::new(-196.0, 4.0, -14.0), 94, false),
        Enemy::spawn_scaled("SiegeKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::CalderaCastle, Vec3::new(-194.0, -8.0, 10.0), 96, false),
        Enemy::spawn_scaled("FoundryFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::CalderaCastle, Vec3::new(-86.0, -8.0, 14.0), 95, false),
        Enemy::spawn_scaled("FoundryKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::CalderaCastle, Vec3::new(-84.0, 0.0, -28.0), 100, false),
        Enemy::spawn_scaled("DeepPitStalker_01", EnemyArchetype::ShadowStalker, ZoneId::AbyssalGaol, Vec3::new(-228.0, -10.0, 282.0), 114, false),
        Enemy::spawn_scaled("DeepPitKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::AbyssalGaol, Vec3::new(-234.0, -10.0, 298.0), 120, false),
        Enemy::spawn_scaled("WardenCatwalkCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::AbyssalGaol, Vec3::new(-214.0, 4.0, 250.0), 116, false),
        Enemy::spawn_scaled("WestChapelKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::SepulcherNave, Vec3::new(-50.0, 12.0, 305.0), 86, false),
        Enemy::spawn_scaled("EastChapelFlagellant_01", EnemyArchetype::BloodFlagellant, ZoneId::SepulcherNave, Vec3::new(22.0, 12.0, 296.0), 86, false),
        // Boss #0: Syrith, Matron of the Weeping Crypt (Lv 20)
        Enemy::spawn_scaled("Syrith", EnemyArchetype::Syrith, ZoneId::CryptSanctum, Vec3::new(78.0, 2.0, 244.0), 20, boss_dead(0)),
        // Boss #1: Malakor, the Iron Ossuary (Lv 46)
        Enemy::spawn_scaled("Malakor", EnemyArchetype::Malakor, ZoneId::OssuarySpan, Vec3::new(-98.0, 16.0, 314.0), 46, boss_dead(1)),
        // Boss #2: Vaelor, Keeper of the Extinguished Flame (Lv 90)
        Enemy::spawn_scaled("Vaelor", EnemyArchetype::Vaelor, ZoneId::AltarOfAsh, Vec3::new(-12.0, 16.0, 340.0), 90, boss_dead(2)),
        // Boss #3: Ignis, Sovereign of the Ashcrown Caldera (Volcano Castle Boss, Lv 104!)
        Enemy::spawn_scaled("Ignis", EnemyArchetype::Ignis, ZoneId::CalderaThrone, Vec3::new(-140.0, 0.0, -60.0), 104, boss_dead(3)),
        // Phase 5 Dungeon Garrisons (Themed Signature Enemies across Whispering Woods & 7 New Dungeons!)
        // Whispering Woods (Lv 12-18)
        Enemy::spawn_scaled("WoodsWraith_01", EnemyArchetype::RootboundWraith, ZoneId::WhisperingWoods, Vec3::new(56.0, 12.0, 138.0), 13, false),
        Enemy::spawn_scaled("WoodsSporeling_01", EnemyArchetype::CanopySporeling, ZoneId::WhisperingWoods, Vec3::new(64.0, 12.0, 138.0), 16, false),
        // Dungeon #10: Rootbound Barrow (Lv 10-16)
        Enemy::spawn_scaled("BarrowWraith_01", EnemyArchetype::RootboundWraith, ZoneId::RootboundBarrow, Vec3::new(106.0, 6.0, 138.0), 11, false),
        Enemy::spawn_scaled("BarrowSporeling_01", EnemyArchetype::CanopySporeling, ZoneId::RootboundBarrow, Vec3::new(120.0, 6.0, 138.0), 13, false),
        Enemy::spawn_scaled("BarrowWraith_02", EnemyArchetype::RootboundWraith, ZoneId::RootboundBarrow, Vec3::new(112.0, 2.0, 138.0), 15, false),
        // Dungeon #11: Sunken Aqueduct & Cisterns (Lv 18-26)
        Enemy::spawn_scaled("AqueductAcolyte_01", EnemyArchetype::PlagueAcolyte, ZoneId::SunkenAqueduct, Vec3::new(-52.0, 2.0, 141.0), 19, false),
        Enemy::spawn_scaled("AqueductAcolyte_02", EnemyArchetype::PlagueAcolyte, ZoneId::SunkenAqueduct, Vec3::new(-14.0, 2.0, 141.0), 22, false),
        Enemy::spawn_scaled("AqueductCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::SunkenAqueduct, Vec3::new(8.0, 2.0, 138.0), 24, false),
        // Dungeon #12: Clockwork Belfry & Pendulum Spire (Lv 42-52)
        Enemy::spawn_scaled("ClockworkSentinel_01", EnemyArchetype::ClockworkSentinel, ZoneId::ClockworkSpire, Vec3::new(-46.0, 14.0, 252.0), 44, false),
        Enemy::spawn_scaled("ClockworkCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::ClockworkSpire, Vec3::new(-50.0, 22.0, 265.0), 46, false),
        Enemy::spawn_scaled("ClockworkSentinel_02", EnemyArchetype::ClockworkSentinel, ZoneId::ClockworkSpire, Vec3::new(-50.0, 30.0, 244.0), 50, false),
        // Dungeon #13: Emerald Canopy Hollow (Lv 48-58)
        Enemy::spawn_scaled("CanopyWraith_01", EnemyArchetype::RootboundWraith, ZoneId::CanopyHollow, Vec3::new(66.0, 4.0, 90.0), 50, false),
        Enemy::spawn_scaled("CanopySporeling_01", EnemyArchetype::CanopySporeling, ZoneId::CanopyHollow, Vec3::new(68.0, -4.0, 110.0), 54, false),
        Enemy::spawn_scaled("CanopySporeling_02", EnemyArchetype::CanopySporeling, ZoneId::CanopyHollow, Vec3::new(74.0, -14.0, 96.0), 57, false),
        // Dungeon #14: Blackiron Mines (Lv 58-68)
        Enemy::spawn_scaled("MineGolem_01", EnemyArchetype::ForgeGolem, ZoneId::BlackironMines, Vec3::new(-32.0, 12.0, 112.0), 60, false),
        Enemy::spawn_scaled("MineCrossbow_01", EnemyArchetype::BoneCrossbowman, ZoneId::BlackironMines, Vec3::new(-34.0, 2.0, 88.0), 63, false),
        Enemy::spawn_scaled("MineGolem_02", EnemyArchetype::ForgeGolem, ZoneId::BlackironMines, Vec3::new(-28.0, -12.0, 110.0), 67, false),
        // Dungeon #15: Sunken Cathedral of St. Vael (Lv 74-86)
        Enemy::spawn_scaled("CathedralCantor_01", EnemyArchetype::CathedralCantor, ZoneId::SunkenCathedral, Vec3::new(-106.0, -10.0, 182.0), 76, false),
        Enemy::spawn_scaled("CathedralCantor_02", EnemyArchetype::CathedralCantor, ZoneId::SunkenCathedral, Vec3::new(-94.0, -4.0, 191.0), 80, false),
        Enemy::spawn_scaled("CathedralKnight_01", EnemyArchetype::BlackIronKnight, ZoneId::SunkenCathedral, Vec3::new(-90.0, -10.0, 202.0), 84, false),
        // Dungeon #16: The Ashen Underdark (Lv 100-120)
        Enemy::spawn_scaled("UnderdarkStarborn_01", EnemyArchetype::AbyssalStarborn, ZoneId::AshenUnderdark, Vec3::new(-4.0, -22.0, 29.0), 106, false),
        Enemy::spawn_scaled("UnderdarkStarborn_02", EnemyArchetype::AbyssalStarborn, ZoneId::AshenUnderdark, Vec3::new(4.0, -22.0, 29.0), 112, false),
        Enemy::spawn_scaled("UnderdarkStarborn_03", EnemyArchetype::AbyssalStarborn, ZoneId::AshenUnderdark, Vec3::new(0.0, -22.0, 34.0), 118, false),
        // Boss #4: Arch-Automaton Ferrum (Belfry Apex, Lv 55!)
        Enemy::spawn_scaled("Ferrum", EnemyArchetype::Ferrum, ZoneId::BelfryApex, Vec3::new(-50.0, 42.0, 294.0), 55, boss_dead(4)),
        // Boss #5: Choir-Matriarch Aurelia (Aurelia Sanctum, Lv 90!)
        Enemy::spawn_scaled("Aurelia", EnemyArchetype::Aurelia, ZoneId::AureliaSanctum, Vec3::new(-148.0, -10.0, 192.0), 90, boss_dead(5)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bosses_have_distinct_weaknesses_and_unique_weapon_drops() {
        let mut syrith = Enemy::spawn("Syrith", EnemyArchetype::Syrith, ZoneId::CryptSanctum, Vec3::ZERO, false);
        assert_eq!(syrith.archetype.boss_weapon_drop(), Some(WeaponId::UmbralStiletto));
        let dark_mult = syrith.weakness_multiplier(DamageType::Slash, ElementKind::Physical, false);
        syrith.illuminated = true;
        let lit_mult = syrith.weakness_multiplier(DamageType::Slash, ElementKind::Physical, false);
        assert!(lit_mult > dark_mult * 1.3);

        let mut malakor = Enemy::spawn("Malakor", EnemyArchetype::Malakor, ZoneId::OssuarySpan, Vec3::ZERO, false);
        assert_eq!(malakor.archetype.boss_weapon_drop(), Some(WeaponId::OssuaryGreathammer));
        let intact = malakor.weakness_multiplier(DamageType::Slash, ElementKind::Physical, false);
        malakor.armor_cracked = true;
        let cracked = malakor.weakness_multiplier(DamageType::Slash, ElementKind::Physical, false);
        assert!(cracked > intact * 2.0);

        let vaelor = Enemy::spawn("Vaelor", EnemyArchetype::Vaelor, ZoneId::AltarOfAsh, Vec3::ZERO, false);
        assert_eq!(vaelor.archetype.boss_weapon_drop(), Some(WeaponId::GreatswordOfThePaleFlame));
        assert!(vaelor.weakness_multiplier(DamageType::Strike, ElementKind::Frost, false) > 1.3);
    }

    #[test]
    fn high_level_dungeon_difficulty_scaling_is_brutally_lethal_at_level_1() {
        let early = Enemy::spawn_scaled("early", EnemyArchetype::BlackIronKnight, ZoneId::WindsweptGraveyard, Vec3::ZERO, 2, false);
        let frost = Enemy::spawn_scaled("frost", EnemyArchetype::BlackIronKnight, ZoneId::FrostfangAbyss, Vec3::ZERO, 22, false);
        let volcano = Enemy::spawn_scaled("volcano", EnemyArchetype::BlackIronKnight, ZoneId::CalderaCastle, Vec3::ZERO, 35, false);
        assert!(frost.max_hp > early.max_hp * 3.0);
        assert!(frost.base_damage > early.base_damage * 2.2);
        assert!(volcano.base_damage > 110.0, "Lv 35 Volcano Castle knight should 1-shot an unarmored Lv 1 player");
        assert!(volcano.ash_reward > early.ash_reward * 8);
    }
}
