//! Seamless, watertight 19-zone open 3D world for Ash & Iron.
//!
//! Spans a continuous 440m x 490m x 105m coordinate space with zero loading screens:
//! - Opening sequence: Pantheon of the Reflecting Pool (shallow RT mirror water with walking waves)
//!   -> Alley of Torches & Summit Cavern -> Frostpeak Snowy Mountain Peaks Overlook.
//! - Open-world valleys & bridges: Windswept Graveyard, Sunken Basin (reflective lake), Grand Viaduct.
//! - 9 varying-level dungeons (including early-access lethal dungeons Frostfang Abyss, Obsidian
//!   Cinder Trench, Ashcrown Volcano Citadel in the middle of a glowing lava caldera, and Abyssal Gaol).
//! - 4 Boss Arenas (Syrith, Malakor, Vaelor, and Ignis the Caldera Sovereign), 8 Iron Spike Tombs,
//!   and 9 physical DS1-style looping shortcuts.

use crate::engine::mesh::{
    build_arcane_bookshelf, build_ballista, build_brazier, build_broken_statue, build_cage_lift,
    build_castle_tower, build_cavern_arch_segment, build_chandelier, build_crushing_block,
    build_dead_tree, build_destroyable_wall, build_drawbridge, build_fog_gate,
    build_frost_geyser_trap, build_gothic_arch, build_gravestone, build_hanging_cage,
    build_ice_crystal_cluster, build_iron_gate, build_lava_jet_trap, build_loot_drop_orb,
    build_loot_pedestal, build_magma_disk, build_magma_sheet, build_moving_platform,
    build_npc_mesh, build_obsidian_spire, build_pantheon_column, build_pantheon_dome_rib,
    build_pendulum_blade, build_pillar, build_poison_vent_trap, build_pressure_plate,
    build_prison_bars, build_ruined_archway, build_sarcophagus, build_sawblade_trap,
    build_snow_peak, build_snow_pine, build_spike_tomb_base, build_spike_tomb_lid,
    build_spike_trap, build_staircase, build_stone_parapet, build_treasure_chest, build_wall_block,
    build_water_disk_ring, build_water_quad, compute_bounding_radius, transform_mesh,
};
use crate::engine::raytracer::{RtScene, RtSourceTri};
use crate::engine::renderer3d::{
    PointLight, Renderer3D, Triangle3D, MAT_ICE, MAT_METAL, MAT_SNOW, MAT_STONE, MAT_WET_STONE,
};
use crate::engine::terminal::Rgb;
use crate::game::armors::ArmorId;
use crate::game::items::ItemId;
use crate::game::save::{BOSS_COUNT, SHORTCUT_COUNT, TOMB_COUNT};
use crate::game::weapons::WeaponId;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

// Static BVH geometry visibility mask bits (32-bit mask)
pub const MASK_STATIC: u32 = 1 << 0;
pub const MASK_SHORTCUT_LOCKED_BASE: u32 = 1 << 1; // bits 1..=9 (9 shortcuts)
pub const MASK_SHORTCUT_OPEN_2: u32 = 1 << 10;     // Lowered 16m Iron Drawbridge
pub const MASK_FOG_GATE_BASE: u32 = 1 << 11;       // bits 11..=14 (4 boss fog gates)
pub const MASK_DESTROY_WALL_BASE: u32 = 1 << 15;   // bits 15..=20 (6 destroyable walls)

// Legacy aliases preserved for existing tests & callers
pub const MASK_SHORTCUT_LOCKED_0: u32 = MASK_SHORTCUT_LOCKED_BASE << 0;
pub const MASK_SHORTCUT_LOCKED_1: u32 = MASK_SHORTCUT_LOCKED_BASE << 1;
pub const MASK_SHORTCUT_LOCKED_2: u32 = MASK_SHORTCUT_LOCKED_BASE << 2;
pub const MASK_SHORTCUT_LOCKED_3: u32 = MASK_SHORTCUT_LOCKED_BASE << 3;
pub const MASK_FOG_GATE_0: u32 = MASK_FOG_GATE_BASE << 0;
pub const MASK_FOG_GATE_1: u32 = MASK_FOG_GATE_BASE << 1;
pub const MASK_FOG_GATE_2: u32 = MASK_FOG_GATE_BASE << 2;
pub const MASK_FOG_GATE_3: u32 = MASK_FOG_GATE_BASE << 3;

pub const DESTROYABLE_WALL_COUNT: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(usize)]
pub enum ZoneId {
    AshenSanctuary = 0,
    WindsweptGraveyard = 1,
    WeepingCatacombs = 2,
    CryptSanctum = 3,
    SunkenBasin = 4,
    RustCloister = 5,
    OssuarySpan = 6,
    SepulcherNave = 7,
    AltarOfAsh = 8,
    TorchProcessional = 9,
    FrostpeakOverlook = 10,
    BlightedHollow = 11,
    SunkenVaults = 12,
    FrostfangAbyss = 13,
    CinderTrench = 14,
    GrandViaduct = 15,
    CalderaCastle = 16,
    AbyssalGaol = 17,
    CalderaThrone = 18,
}

impl ZoneId {
    pub const COUNT: usize = 19;

    pub const ALL: [ZoneId; 19] = [
        ZoneId::AshenSanctuary,
        ZoneId::WindsweptGraveyard,
        ZoneId::WeepingCatacombs,
        ZoneId::CryptSanctum,
        ZoneId::SunkenBasin,
        ZoneId::RustCloister,
        ZoneId::OssuarySpan,
        ZoneId::SepulcherNave,
        ZoneId::AltarOfAsh,
        ZoneId::TorchProcessional,
        ZoneId::FrostpeakOverlook,
        ZoneId::BlightedHollow,
        ZoneId::SunkenVaults,
        ZoneId::FrostfangAbyss,
        ZoneId::CinderTrench,
        ZoneId::GrandViaduct,
        ZoneId::CalderaCastle,
        ZoneId::AbyssalGaol,
        ZoneId::CalderaThrone,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::AshenSanctuary),
            1 => Some(Self::WindsweptGraveyard),
            2 => Some(Self::WeepingCatacombs),
            3 => Some(Self::CryptSanctum),
            4 => Some(Self::SunkenBasin),
            5 => Some(Self::RustCloister),
            6 => Some(Self::OssuarySpan),
            7 => Some(Self::SepulcherNave),
            8 => Some(Self::AltarOfAsh),
            9 => Some(Self::TorchProcessional),
            10 => Some(Self::FrostpeakOverlook),
            11 => Some(Self::BlightedHollow),
            12 => Some(Self::SunkenVaults),
            13 => Some(Self::FrostfangAbyss),
            14 => Some(Self::CinderTrench),
            15 => Some(Self::GrandViaduct),
            16 => Some(Self::CalderaCastle),
            17 => Some(Self::AbyssalGaol),
            18 => Some(Self::CalderaThrone),
            _ => None,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "AshenSanctuary" => Some(Self::AshenSanctuary),
            "WindsweptGraveyard" => Some(Self::WindsweptGraveyard),
            "WeepingCatacombs" => Some(Self::WeepingCatacombs),
            "CryptSanctum" => Some(Self::CryptSanctum),
            "SunkenBasin" => Some(Self::SunkenBasin),
            "RustCloister" => Some(Self::RustCloister),
            "OssuarySpan" => Some(Self::OssuarySpan),
            "SepulcherNave" => Some(Self::SepulcherNave),
            "AltarOfAsh" => Some(Self::AltarOfAsh),
            "TorchProcessional" => Some(Self::TorchProcessional),
            "FrostpeakOverlook" => Some(Self::FrostpeakOverlook),
            "BlightedHollow" => Some(Self::BlightedHollow),
            "SunkenVaults" => Some(Self::SunkenVaults),
            "FrostfangAbyss" => Some(Self::FrostfangAbyss),
            "CinderTrench" => Some(Self::CinderTrench),
            "GrandViaduct" => Some(Self::GrandViaduct),
            "CalderaCastle" => Some(Self::CalderaCastle),
            "AbyssalGaol" => Some(Self::AbyssalGaol),
            "CalderaThrone" => Some(Self::CalderaThrone),
            _ => None,
        }
    }

    pub const fn code_name(self) -> &'static str {
        match self {
            Self::AshenSanctuary => "AshenSanctuary",
            Self::WindsweptGraveyard => "WindsweptGraveyard",
            Self::WeepingCatacombs => "WeepingCatacombs",
            Self::CryptSanctum => "CryptSanctum",
            Self::SunkenBasin => "SunkenBasin",
            Self::RustCloister => "RustCloister",
            Self::OssuarySpan => "OssuarySpan",
            Self::SepulcherNave => "SepulcherNave",
            Self::AltarOfAsh => "AltarOfAsh",
            Self::TorchProcessional => "TorchProcessional",
            Self::FrostpeakOverlook => "FrostpeakOverlook",
            Self::BlightedHollow => "BlightedHollow",
            Self::SunkenVaults => "SunkenVaults",
            Self::FrostfangAbyss => "FrostfangAbyss",
            Self::CinderTrench => "CinderTrench",
            Self::GrandViaduct => "GrandViaduct",
            Self::CalderaCastle => "CalderaCastle",
            Self::AbyssalGaol => "AbyssalGaol",
            Self::CalderaThrone => "CalderaThrone",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::AshenSanctuary => "PANTHEON OF THE REFLECTING POOL",
            Self::TorchProcessional => "ALLEY OF TORCHES & SUMMIT CAVERN",
            Self::FrostpeakOverlook => "FROSTPEAK SUMMIT",
            Self::WindsweptGraveyard => "WINDSWEPT GRAVEYARD",
            Self::WeepingCatacombs => "WEEPING CATACOMBS",
            Self::CryptSanctum => "CRYPT SANCTUM",
            Self::BlightedHollow => "THE BLIGHTED WARRENS",
            Self::SunkenBasin => "SUNKEN BASIN",
            Self::RustCloister => "RUST CLOISTER & IRON BELFRY",
            Self::OssuarySpan => "OSSUARY SPAN",
            Self::SunkenVaults => "DROWNED ARCHIVE",
            Self::FrostfangAbyss => "FROSTFANG ABYSS",
            Self::CinderTrench => "OBSIDIAN CINDER TRENCH",
            Self::GrandViaduct => "VIADUCT OF THE PALE CROWN",
            Self::SepulcherNave => "SEPULCHER NAVE",
            Self::AltarOfAsh => "ALTAR OF ASH",
            Self::CalderaCastle => "ASHCROWN VOLCANO CITADEL",
            Self::AbyssalGaol => "THE ABYSSAL GAOL",
            Self::CalderaThrone => "CALDERA THRONE",
        }
    }

    /// Recommended player Soul Level band `(min_lv, max_lv)` for HUD danger indicators & enemy scaling.
    pub const fn recommended_level(self) -> (u32, u32) {
        match self {
            Self::AshenSanctuary | Self::TorchProcessional => (1, 1),
            Self::FrostpeakOverlook => (1, 3),
            Self::WindsweptGraveyard => (1, 5),
            Self::WeepingCatacombs => (4, 8),
            Self::CryptSanctum => (7, 9),
            Self::BlightedHollow => (6, 11),
            Self::SunkenBasin => (8, 13),
            Self::RustCloister => (11, 16),
            Self::OssuarySpan => (15, 17),
            Self::SunkenVaults => (14, 20),
            Self::GrandViaduct => (16, 20),
            Self::FrostfangAbyss => (18, 24),
            Self::CinderTrench => (20, 26),
            Self::SepulcherNave => (22, 28),
            Self::AltarOfAsh => (25, 30),
            Self::CalderaCastle => (28, 38),
            Self::CalderaThrone => (35, 40),
            Self::AbyssalGaol => (34, 42),
        }
    }

    pub const fn is_outdoor(self) -> bool {
        matches!(
            self,
            Self::AshenSanctuary
                | Self::TorchProcessional
                | Self::FrostpeakOverlook
                | Self::WindsweptGraveyard
                | Self::SunkenBasin
                | Self::RustCloister
                | Self::OssuarySpan
                | Self::FrostfangAbyss
                | Self::CinderTrench
                | Self::GrandViaduct
                | Self::AltarOfAsh
                | Self::CalderaCastle
                | Self::CalderaThrone
        )
    }

    pub const fn is_snowy(self) -> bool {
        matches!(self, Self::FrostpeakOverlook | Self::FrostfangAbyss)
    }

    pub const fn is_volcanic(self) -> bool {
        matches!(self, Self::CinderTrench | Self::CalderaCastle | Self::CalderaThrone)
    }

    pub const fn base_ambient(self) -> f32 {
        match self {
            Self::AshenSanctuary => 0.34,
            Self::TorchProcessional => 0.28,
            Self::FrostpeakOverlook => 0.36,
            Self::WindsweptGraveyard => 0.30,
            Self::WeepingCatacombs => 0.14,
            Self::CryptSanctum => 0.12,
            Self::BlightedHollow => 0.17,
            Self::SunkenBasin => 0.29,
            Self::RustCloister => 0.24,
            Self::OssuarySpan => 0.25,
            Self::SunkenVaults => 0.19,
            Self::FrostfangAbyss => 0.26,
            Self::CinderTrench => 0.24,
            Self::GrandViaduct => 0.28,
            Self::SepulcherNave => 0.20,
            Self::AltarOfAsh => 0.24,
            Self::CalderaCastle => 0.28,
            Self::AbyssalGaol => 0.13,
            Self::CalderaThrone => 0.29,
        }
    }

    pub const fn fog_density(self) -> f32 {
        match self {
            // Balanced long-distance atmospheric haze so distant mountains & castle towers stay visible across zone seams
            Self::AshenSanctuary => 0.0055,
            Self::TorchProcessional => 0.0062,
            Self::FrostpeakOverlook => 0.0045,
            Self::WindsweptGraveyard => 0.0065,
            Self::SunkenBasin => 0.0072,
            Self::GrandViaduct => 0.0065,
            Self::OssuarySpan => 0.0080,
            Self::CalderaCastle | Self::CalderaThrone => 0.0055,
            Self::AltarOfAsh => 0.0085,
            Self::FrostfangAbyss => 0.0075,
            Self::CinderTrench => 0.0090,
            Self::RustCloister => 0.0095,
            // Moody enclosed roofed dungeons (never an opaque wall swallowing open doorways)
            Self::SepulcherNave => 0.014,
            Self::SunkenVaults => 0.015,
            Self::BlightedHollow => 0.017,
            Self::WeepingCatacombs => 0.020,
            Self::AbyssalGaol => 0.020,
            Self::CryptSanctum => 0.024,
        }
    }

    pub const fn fog_color(self) -> Rgb {
        match self {
            Self::AshenSanctuary => Rgb::new(14, 18, 28),
            Self::TorchProcessional => Rgb::new(16, 18, 26),
            Self::FrostpeakOverlook | Self::FrostfangAbyss => Rgb::new(18, 23, 35),
            Self::WindsweptGraveyard | Self::GrandViaduct => Rgb::new(14, 17, 25),
            Self::WeepingCatacombs | Self::CryptSanctum | Self::AbyssalGaol => Rgb::new(8, 10, 16),
            Self::BlightedHollow => Rgb::new(11, 15, 16),
            Self::SunkenBasin | Self::SunkenVaults => Rgb::new(12, 17, 26),
            Self::RustCloister | Self::OssuarySpan => Rgb::new(15, 14, 18),
            Self::CinderTrench | Self::CalderaCastle | Self::CalderaThrone => Rgb::new(24, 14, 13),
            Self::SepulcherNave | Self::AltarOfAsh => Rgb::new(12, 15, 23),
        }
    }

    pub const fn spawn_pos(self) -> Vec3 {
        match self {
            Self::AshenSanctuary => Vec3::new(0.0, 28.35, 2.0),
            Self::TorchProcessional => Vec3::new(0.0, 28.0, 34.0),
            Self::FrostpeakOverlook => Vec3::new(0.0, 28.0, 100.0),
            Self::WindsweptGraveyard => Vec3::new(-4.0, 12.0, 178.0),
            Self::WeepingCatacombs => Vec3::new(62.0, 12.0, 178.0),
            Self::CryptSanctum => Vec3::new(78.0, 2.0, 234.0),
            Self::BlightedHollow => Vec3::new(32.0, 4.0, 236.0),
            Self::SunkenBasin => Vec3::new(-98.0, 2.35, 194.0),
            Self::RustCloister => Vec3::new(-98.0, 12.0, 248.0),
            Self::OssuarySpan => Vec3::new(-98.0, 16.0, 302.0),
            Self::SunkenVaults => Vec3::new(118.0, 12.0, 182.0),
            Self::FrostfangAbyss => Vec3::new(86.0, 24.0, 102.0),
            Self::CinderTrench => Vec3::new(-114.0, -12.0, 98.0),
            Self::GrandViaduct => Vec3::new(-12.0, 12.0, 261.5),
            Self::SepulcherNave => Vec3::new(-12.0, 12.0, 282.0),
            Self::AltarOfAsh => Vec3::new(-12.0, 16.0, 330.0),
            Self::CalderaCastle => Vec3::new(-120.0, -8.0, 14.0),
            Self::AbyssalGaol => Vec3::new(-156.0, 12.0, 252.0),
            Self::CalderaThrone => Vec3::new(-140.0, 0.0, -48.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RampAxis {
    Flat,
    AlongX,
    AlongZ,
}

#[derive(Debug, Clone, Copy)]
pub struct WalkSurface {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub y0: f32,
    pub y1: f32,
    pub axis: RampAxis,
    pub zone: ZoneId,
    pub requires_shortcut: Option<usize>,
    pub requires_destroy_wall: Option<usize>,
}

impl WalkSurface {
    pub fn flat(min_x: f32, max_x: f32, min_z: f32, max_z: f32, y: f32, zone: ZoneId) -> Self {
        Self {
            min_x,
            max_x,
            min_z,
            max_z,
            y0: y,
            y1: y,
            axis: RampAxis::Flat,
            zone,
            requires_shortcut: None,
            requires_destroy_wall: None,
        }
    }

    pub fn ramp_z(
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        y_min_z: f32,
        y_max_z: f32,
        zone: ZoneId,
    ) -> Self {
        Self {
            min_x,
            max_x,
            min_z,
            max_z,
            y0: y_min_z,
            y1: y_max_z,
            axis: RampAxis::AlongZ,
            zone,
            requires_shortcut: None,
            requires_destroy_wall: None,
        }
    }

    pub fn ramp_x(
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        y_min_x: f32,
        y_max_x: f32,
        zone: ZoneId,
    ) -> Self {
        Self {
            min_x,
            max_x,
            min_z,
            max_z,
            y0: y_min_x,
            y1: y_max_x,
            axis: RampAxis::AlongX,
            zone,
            requires_shortcut: None,
            requires_destroy_wall: None,
        }
    }

    #[inline]
    pub fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        if x < self.min_x || x > self.max_x || z < self.min_z || z > self.max_z {
            return None;
        }
        let y = match self.axis {
            RampAxis::Flat => self.y0,
            RampAxis::AlongX => {
                let t = ((x - self.min_x) / (self.max_x - self.min_x).max(0.01)).clamp(0.0, 1.0);
                self.y0 + (self.y1 - self.y0) * t
            }
            RampAxis::AlongZ => {
                let t = ((z - self.min_z) / (self.max_z - self.min_z).max(0.01)).clamp(0.0, 1.0);
                self.y0 + (self.y1 - self.y0) * t
            }
        };
        Some(y)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WallAabb {
    pub min: Vec3,
    pub max: Vec3,
    pub blocks_while_shortcut_locked: Option<usize>,
    pub fog_gate_boss: Option<usize>,
    pub blocks_while_wall_intact: Option<usize>,
    pub blocks_camera_only: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct WaterZone {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub surface_y: f32,
    /// Optional exclusion circle `(cx, cz, inner_r)` for central islands/dais inside a pool.
    pub exclude_circle: Option<(f32, f32, f32)>,
}

impl WaterZone {
    #[inline]
    pub fn contains(&self, pos: Vec3) -> bool {
        if pos.x < self.min_x
            || pos.x > self.max_x
            || pos.z < self.min_z
            || pos.z > self.max_z
            || (pos.y - self.surface_y).abs() > 1.35
        {
            return false;
        }
        if let Some((cx, cz, r)) = self.exclude_circle {
            let dx = pos.x - cx;
            let dz = pos.z - cz;
            if dx * dx + dz * dz < r * r {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct SpikeTombPoint {
    pub index: usize,
    pub name: &'static str,
    pub zone: ZoneId,
    pub pos: Vec3,
    pub yaw: f32,
    pub stand_pos: Vec3,
}

#[derive(Debug, Clone)]
pub struct ShortcutPoint {
    pub index: usize,
    pub name: &'static str,
    pub zone: ZoneId,
    pub unlock_pos: Vec3,
    pub locked_side_pos: Option<Vec3>,
    pub locked_side_zone: Option<ZoneId>,
    pub gate_pos: Vec3,
    pub gate_yaw: f32,
    pub unlock_message: &'static str,
    /// For vertical Iron Cage Lifts: `(pos_a, zone_a, pos_b, zone_b)` usable once unlocked.
    pub lift_endpoints: Option<(Vec3, ZoneId, Vec3, ZoneId)>,
}

#[derive(Debug, Clone)]
pub struct FogGatePoint {
    pub boss_idx: usize,
    pub name: &'static str,
    pub outside_zone: ZoneId,
    pub arena_zone: ZoneId,
    pub pos: Vec3,
    pub enter_pos: Vec3,
}

#[derive(Debug, Clone)]
pub enum PickupReward {
    Weapon(WeaponId),
    Armor(ArmorId),
    Item(ItemId, u16),
    ShardsAndFlashbang { shards: u32, flashbangs: u16 },
    Ash(u32),
}

#[derive(Debug, Clone)]
pub struct WorldPickup {
    pub id: u32,
    pub code_name: &'static str,
    pub label: &'static str,
    pub zone: ZoneId,
    pub pos: Vec3,
    pub reward: PickupReward,
}

#[derive(Debug, Clone)]
pub struct DestroyableWallPoint {
    pub index: usize,
    pub zone: ZoneId,
    pub center: Vec3,
    pub radius: f32,
    pub hint: &'static str,
}

#[derive(Debug, Clone)]
pub struct MovingPlatform {
    pub id: usize,
    pub zone: ZoneId,
    pub pos_a: Vec3,
    pub pos_b: Vec3,
    pub half_extents: Vec3,
    pub speed: f32,
    pub phase_offset: f32,
    pub color: Rgb,
}

impl MovingPlatform {
    #[inline]
    pub fn pos_at(&self, time: f32) -> Vec3 {
        let s = (time * self.speed + self.phase_offset).sin() * 0.5 + 0.5;
        self.pos_a.lerp(self.pos_b, s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapKind {
    FloorSpikes,
    PendulumBlade,
    LavaJet,
    DartSlit,
    CrushingBlock,
    FrostGeyser,
    SawbladeTrack,
    PoisonVent,
}

#[derive(Debug, Clone)]
pub struct DungeonTrap {
    pub id: usize,
    pub kind: TrapKind,
    pub zone: ZoneId,
    pub pos: Vec3,
    pub radius: f32,
    pub period: f32,
    pub phase_offset: f32,
    pub damage: f32,
    /// When true, PendulumBlade / SawbladeTrack oscillates along world Z instead of X.
    pub axis_z: bool,
}

#[derive(Debug, Clone)]
pub struct StaticChunk {
    pub center: Vec3,
    pub radius: f32,
    pub mask: u32,
    pub tris: Vec<Triangle3D>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InteractableKind {
    SpikeTomb(usize),
    ShortcutUnlock(usize),
    ShortcutLockedSide(usize),
    LiftRide(usize, bool), // (shortcut_idx, going_to_b)
    FogGate(usize),
    Pickup(u32),
    Chest(usize),
    LootDrop(usize),
    Npc(usize),
    Bloodstain,
}

#[derive(Debug, Clone)]
pub struct InteractablePrompt {
    pub kind: InteractableKind,
    pub label: String,
    pub world_pos: Vec3,
    pub distance: f32,
}

pub struct World3D {
    pub surfaces: Vec<WalkSurface>,
    pub walls: Vec<WallAabb>,
    pub water_zones: Vec<WaterZone>,
    pub tombs: Vec<SpikeTombPoint>,
    pub shortcuts: Vec<ShortcutPoint>,
    pub fog_gates: Vec<FogGatePoint>,
    pub pickups: Vec<WorldPickup>,
    pub chests: Vec<crate::game::loot::WorldChest>,
    pub chest_open_t: Vec<f32>,
    pub npcs: Vec<crate::game::npcs::NpcDef>,
    pub destroyable_walls: Vec<DestroyableWallPoint>,
    pub moving_platforms: Vec<MovingPlatform>,
    pub traps: Vec<DungeonTrap>,
    pub static_chunks: Vec<StaticChunk>,
    pub static_rt_tris: Vec<RtSourceTri>,
    pub static_lights: Vec<PointLight>,
    pub tomb_lid_close: [f32; TOMB_COUNT],
    pub drawbridge_mesh_bounds: Option<(Vec3, Vec3)>,
}

struct WorldBuilder {
    surfaces: Vec<WalkSurface>,
    walls: Vec<WallAabb>,
    water_zones: Vec<WaterZone>,
    static_chunks: Vec<StaticChunk>,
    static_rt_tris: Vec<RtSourceTri>,
    static_lights: Vec<PointLight>,
    drawbridge_mesh_bounds: Option<(Vec3, Vec3)>,
}

impl WorldBuilder {
    fn new() -> Self {
        Self {
            surfaces: Vec::with_capacity(140),
            walls: Vec::with_capacity(380),
            water_zones: Vec::with_capacity(12),
            static_chunks: Vec::with_capacity(420),
            static_rt_tris: Vec::with_capacity(36000),
            static_lights: Vec::with_capacity(220),
            drawbridge_mesh_bounds: None,
        }
    }

    fn push_mesh(&mut self, mut tris: Vec<Triangle3D>, mat: Mat4, mask: u32) {
        if tris.is_empty() {
            return;
        }
        transform_mesh(&mut tris, mat);
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for t in &tris {
            for v in t.v {
                min = min.min(v);
                max = max.max(v);
            }
            self.static_rt_tris.push(RtSourceTri { tri: *t, mask });
        }
        let center = (min + max) * 0.5;
        let radius = compute_bounding_radius(&tris).max(1.0);
        self.static_chunks.push(StaticChunk {
            center,
            radius,
            mask,
            tris,
        });
    }

    fn push_wall_aabb(
        &mut self,
        min: Vec3,
        max: Vec3,
        blocks_shortcut: Option<usize>,
        fog_boss: Option<usize>,
        destroy_wall: Option<usize>,
        camera_only: bool,
    ) {
        self.walls.push(WallAabb {
            min,
            max,
            blocks_while_shortcut_locked: blocks_shortcut,
            fog_gate_boss: fog_boss,
            blocks_while_wall_intact: destroy_wall,
            blocks_camera_only: camera_only,
        });
    }

    fn add_solid_wall(
        &mut self,
        x0: f32,
        x1: f32,
        y0: f32,
        y1: f32,
        z0: f32,
        z1: f32,
        color: Rgb,
        material: u8,
        mask: u32,
        blocks_shortcut: Option<usize>,
        fog_boss: Option<usize>,
        destroy_wall: Option<usize>,
    ) {
        let w = (x1 - x0).abs().max(0.2);
        let h = (y1 - y0).abs().max(0.2);
        let d = (z1 - z0).abs().max(0.2);
        let cx = (x0 + x1) * 0.5;
        let cz = (z0 + z1) * 0.5;
        let mesh = if destroy_wall.is_some() {
            build_destroyable_wall(w, h, d, color)
        } else {
            build_wall_block(w, h, d, color, material)
        };
        self.push_mesh(mesh, Mat4::from_translation(Vec3::new(cx, y0, cz)), mask);
        self.push_wall_aabb(
            Vec3::new(x0.min(x1), y0, z0.min(z1)),
            Vec3::new(x0.max(x1), y1, z0.max(z1)),
            blocks_shortcut,
            fog_boss,
            destroy_wall,
            false,
        );
    }

    fn add_parapet(
        &mut self,
        x0: f32,
        x1: f32,
        y_base: f32,
        z0: f32,
        z1: f32,
        height: f32,
        color: Rgb,
    ) {
        let w = (x1 - x0).abs().max(0.35);
        let d = (z1 - z0).abs().max(0.35);
        let cx = (x0 + x1) * 0.5;
        let cz = (z0 + z1) * 0.5;
        self.push_mesh(
            build_stone_parapet(w, d, height, color),
            Mat4::from_translation(Vec3::new(cx, y_base, cz)),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(x0.min(x1), y_base, z0.min(z1)),
            Vec3::new(x0.max(x1), y_base + height + 1.2, z0.max(z1)),
            None,
            None,
            None,
            false,
        );
    }

    fn add_ceiling_slab(&mut self, x0: f32, x1: f32, y_bot: f32, y_top: f32, z0: f32, z1: f32, color: Rgb) {
        let w = (x1 - x0).abs().max(0.5);
        let h = (y_top - y_bot).abs().max(0.4);
        let d = (z1 - z0).abs().max(0.5);
        let cx = (x0 + x1) * 0.5;
        let cz = (z0 + z1) * 0.5;
        self.push_mesh(
            build_wall_block(w, h, d, color, MAT_STONE),
            Mat4::from_translation(Vec3::new(cx, y_bot, cz)),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(x0.min(x1), y_bot, z0.min(z1)),
            Vec3::new(x0.max(x1), y_top, z0.max(z1)),
            None,
            None,
            None,
            true,
        );
    }

    /// Wall spanning along X at fixed `z` with an EXACT `[door_x0, door_x1]` opening + lintel.
    /// Guarantees 0.00m side gaps between flanking jambs and any sealed gate / fog gate / breakable wall.
    #[allow(clippy::too_many_arguments)]
    fn add_doorway_wall_z(
        &mut self,
        z: f32,
        x0: f32,
        x1: f32,
        door_x0: f32,
        door_x1: f32,
        y_base: f32,
        wall_h: f32,
        door_h: f32,
        thick: f32,
        color: Rgb,
        material: u8,
        sealed_shortcut: Option<usize>,
        fog_boss: Option<usize>,
        destroy_wall: Option<usize>,
    ) {
        let ht = thick * 0.5;
        if door_x0 > x0 + 0.1 {
            self.add_solid_wall(
                x0,
                door_x0,
                y_base,
                y_base + wall_h,
                z - ht,
                z + ht,
                color,
                material,
                MASK_STATIC,
                None,
                None,
                None,
            );
        }
        if x1 > door_x1 + 0.1 {
            self.add_solid_wall(
                door_x1,
                x1,
                y_base,
                y_base + wall_h,
                z - ht,
                z + ht,
                color,
                material,
                MASK_STATIC,
                None,
                None,
                None,
            );
        }
        // Overhead lintel (camera-blocking)
        if wall_h > door_h + 0.3 {
            self.add_ceiling_slab(
                door_x0,
                door_x1,
                y_base + door_h,
                y_base + wall_h,
                z - ht,
                z + ht,
                color.scale(0.92),
            );
        }
        let dw = (door_x1 - door_x0).max(0.5);
        let dcx = (door_x0 + door_x1) * 0.5;
        if let Some(sc) = sealed_shortcut {
            let mask = MASK_SHORTCUT_LOCKED_BASE << sc;
            self.push_mesh(
                build_iron_gate(dw, door_h, 0.0),
                Mat4::from_translation(Vec3::new(dcx, y_base, z)),
                mask,
            );
            self.push_wall_aabb(
                Vec3::new(door_x0, y_base, z - ht),
                Vec3::new(door_x1, y_base + door_h, z + ht),
                Some(sc),
                None,
                None,
                false,
            );
        } else if let Some(bidx) = fog_boss {
            let mask = MASK_FOG_GATE_BASE << bidx;
            self.push_mesh(
                build_fog_gate(dw, door_h),
                Mat4::from_translation(Vec3::new(dcx, y_base, z)),
                mask,
            );
            self.push_wall_aabb(
                Vec3::new(door_x0, y_base, z - ht),
                Vec3::new(door_x1, y_base + door_h, z + ht),
                None,
                Some(bidx),
                None,
                false,
            );
        } else if let Some(dw_idx) = destroy_wall {
            let mask = MASK_DESTROY_WALL_BASE << dw_idx;
            self.add_solid_wall(
                door_x0,
                door_x1,
                y_base,
                y_base + door_h,
                z - ht,
                z + ht,
                color,
                material,
                mask,
                None,
                None,
                Some(dw_idx),
            );
        }
    }

    /// Wall spanning along Z at fixed `x` with an EXACT `[door_z0, door_z1]` opening + lintel.
    #[allow(clippy::too_many_arguments)]
    fn add_doorway_wall_x(
        &mut self,
        x: f32,
        z0: f32,
        z1: f32,
        door_z0: f32,
        door_z1: f32,
        y_base: f32,
        wall_h: f32,
        door_h: f32,
        thick: f32,
        color: Rgb,
        material: u8,
        sealed_shortcut: Option<usize>,
        fog_boss: Option<usize>,
        destroy_wall: Option<usize>,
    ) {
        let ht = thick * 0.5;
        if door_z0 > z0 + 0.1 {
            self.add_solid_wall(
                x - ht,
                x + ht,
                y_base,
                y_base + wall_h,
                z0,
                door_z0,
                color,
                material,
                MASK_STATIC,
                None,
                None,
                None,
            );
        }
        if z1 > door_z1 + 0.1 {
            self.add_solid_wall(
                x - ht,
                x + ht,
                y_base,
                y_base + wall_h,
                door_z1,
                z1,
                color,
                material,
                MASK_STATIC,
                None,
                None,
                None,
            );
        }
        if wall_h > door_h + 0.3 {
            self.add_ceiling_slab(
                x - ht,
                x + ht,
                y_base + door_h,
                y_base + wall_h,
                door_z0,
                door_z1,
                color.scale(0.92),
            );
        }
        let dw = (door_z1 - door_z0).max(0.5);
        let dcz = (door_z0 + door_z1) * 0.5;
        let rot = Mat4::from_translation(Vec3::new(x, y_base, dcz))
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        if let Some(sc) = sealed_shortcut {
            let mask = MASK_SHORTCUT_LOCKED_BASE << sc;
            self.push_mesh(build_iron_gate(dw, door_h, 0.0), rot, mask);
            self.push_wall_aabb(
                Vec3::new(x - ht, y_base, door_z0),
                Vec3::new(x + ht, y_base + door_h, door_z1),
                Some(sc),
                None,
                None,
                false,
            );
        } else if let Some(bidx) = fog_boss {
            let mask = MASK_FOG_GATE_BASE << bidx;
            self.push_mesh(build_fog_gate(dw, door_h), rot, mask);
            self.push_wall_aabb(
                Vec3::new(x - ht, y_base, door_z0),
                Vec3::new(x + ht, y_base + door_h, door_z1),
                None,
                Some(bidx),
                None,
                false,
            );
        } else if let Some(dw_idx) = destroy_wall {
            let mask = MASK_DESTROY_WALL_BASE << dw_idx;
            self.add_solid_wall(
                x - ht,
                x + ht,
                y_base,
                y_base + door_h,
                door_z0,
                door_z1,
                color,
                material,
                mask,
                None,
                None,
                Some(dw_idx),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_floor_flat(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y: f32,
        zone: ZoneId,
        color: Rgb,
        material: u8,
        requires_shortcut: Option<usize>,
        requires_destroy_wall: Option<usize>,
        mask: u32,
    ) {
        let mut s = WalkSurface::flat(x0, x1, z0, z1, y, zone);
        s.requires_shortcut = requires_shortcut;
        s.requires_destroy_wall = requires_destroy_wall;
        self.surfaces.push(s);

        let w = (x1 - x0).abs().max(0.5);
        let d = (z1 - z0).abs().max(0.5);
        let cx = (x0 + x1) * 0.5;
        let cz = (z0 + z1) * 0.5;
        let slab_h = 0.85;
        self.push_mesh(
            build_wall_block(w, slab_h, d, color, material),
            Mat4::from_translation(Vec3::new(cx, y - slab_h, cz)),
            mask,
        );
    }

    /// Exact-aligned sloped staircase/ramp along Z with flush left/right parapet walls.
    #[allow(clippy::too_many_arguments)]
    fn add_ramp_z(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_min_z: f32,
        y_max_z: f32,
        zone: ZoneId,
        color: Rgb,
        wall_h: f32,
        enclosed_roof: bool,
        requires_shortcut: Option<usize>,
    ) {
        let mut s = WalkSurface::ramp_z(x0, x1, z0, z1, y_min_z, y_max_z, zone);
        s.requires_shortcut = requires_shortcut;
        self.surfaces.push(s);

        let w = (x1 - x0).abs();
        let len = (z1 - z0).abs();
        let cx = (x0 + x1) * 0.5;
        let dy = y_max_z - y_min_z;
        let steps = ((len / 1.4).round() as usize).clamp(4, 24);
        if dy >= 0.0 {
            self.push_mesh(
                build_staircase(w, dy.max(0.15), len, steps, color),
                Mat4::from_translation(Vec3::new(cx, y_min_z, z0)),
                MASK_STATIC,
            );
        } else {
            let rot = Mat4::from_translation(Vec3::new(cx, y_max_z, z1))
                * Mat4::from_rotation_y(std::f32::consts::PI);
            self.push_mesh(
                build_staircase(w, (-dy).max(0.15), len, steps, color),
                rot,
                MASK_STATIC,
            );
        }

        // Left & right guard walls / parapets spanning full vertical extent of the ramp
        let y_lo = y_min_z.min(y_max_z) - 0.5;
        let y_hi = y_min_z.max(y_max_z) + wall_h;
        if wall_h > 0.2 {
            self.add_solid_wall(
                x0 - 0.9,
                x0,
                y_lo,
                y_hi,
                z0,
                z1,
                color.scale(0.88),
                MAT_STONE,
                MASK_STATIC,
                None,
                None,
                None,
            );
            self.add_solid_wall(
                x1,
                x1 + 0.9,
                y_lo,
                y_hi,
                z0,
                z1,
                color.scale(0.88),
                MAT_STONE,
                MASK_STATIC,
                None,
                None,
                None,
            );
        }
        if enclosed_roof {
            self.add_ceiling_slab(x0 - 0.9, x1 + 0.9, y_hi - 0.6, y_hi + 0.6, z0, z1, color.scale(0.72));
        }
    }

    /// Exact-aligned sloped staircase/ramp along X with flush north/south parapet walls.
    #[allow(clippy::too_many_arguments)]
    fn add_ramp_x(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_min_x: f32,
        y_max_x: f32,
        zone: ZoneId,
        color: Rgb,
        wall_h: f32,
        enclosed_roof: bool,
    ) {
        self.surfaces
            .push(WalkSurface::ramp_x(x0, x1, z0, z1, y_min_x, y_max_x, zone));

        let len = (x1 - x0).abs();
        let w = (z1 - z0).abs();
        let cz = (z0 + z1) * 0.5;
        let dy = y_max_x - y_min_x;
        let steps = ((len / 1.4).round() as usize).clamp(4, 24);
        if dy >= 0.0 {
            let rot = Mat4::from_translation(Vec3::new(x0, y_min_x, cz))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
            self.push_mesh(
                build_staircase(w, dy.max(0.15), len, steps, color),
                rot,
                MASK_STATIC,
            );
        } else {
            let rot = Mat4::from_translation(Vec3::new(x1, y_max_x, cz))
                * Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            self.push_mesh(
                build_staircase(w, (-dy).max(0.15), len, steps, color),
                rot,
                MASK_STATIC,
            );
        }

        let y_lo = y_min_x.min(y_max_x) - 0.5;
        let y_hi = y_min_x.max(y_max_x) + wall_h;
        if wall_h > 0.2 {
            self.add_solid_wall(
                x0,
                x1,
                y_lo,
                y_hi,
                z0 - 0.9,
                z0,
                color.scale(0.88),
                MAT_STONE,
                MASK_STATIC,
                None,
                None,
                None,
            );
            self.add_solid_wall(
                x0,
                x1,
                y_lo,
                y_hi,
                z1,
                z1 + 0.9,
                color.scale(0.88),
                MAT_STONE,
                MASK_STATIC,
                None,
                None,
                None,
            );
        }
        if enclosed_roof {
            self.add_ceiling_slab(x0, x1, y_hi - 0.6, y_hi + 0.6, z0 - 0.9, z1 + 0.9, color.scale(0.72));
        }
    }

    fn add_pillar_collided(&mut self, pos: Vec3, radius: f32, height: f32, color: Rgb) {
        self.push_mesh(
            build_pillar(radius, height, color),
            Mat4::from_translation(pos),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(pos.x - radius, pos.y, pos.z - radius),
            Vec3::new(pos.x + radius, pos.y + height, pos.z + radius),
            None,
            None,
            None,
            false,
        );
    }

    fn add_pantheon_column_collided(&mut self, pos: Vec3, radius: f32, height: f32, color: Rgb) {
        self.push_mesh(
            build_pantheon_column(height, radius, color),
            Mat4::from_translation(pos),
            MASK_STATIC,
        );
        let cr = radius * 1.15;
        self.push_wall_aabb(
            Vec3::new(pos.x - cr, pos.y, pos.z - cr),
            Vec3::new(pos.x + cr, pos.y + height, pos.z + cr),
            None,
            None,
            None,
            false,
        );
    }

    fn add_brazier_collided(&mut self, pos: Vec3, lit: bool, light_color: Rgb, radius: f32, intensity: f32) {
        self.push_mesh(
            build_brazier(lit),
            Mat4::from_translation(pos),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(pos.x - 0.52, pos.y, pos.z - 0.52),
            Vec3::new(pos.x + 0.52, pos.y + 1.45, pos.z + 0.52),
            None,
            None,
            None,
            false,
        );
        if lit {
            self.static_lights.push(PointLight::new(
                pos + Vec3::new(0.0, 1.85, 0.0),
                light_color,
                radius,
                intensity,
            ));
        }
    }

    fn add_tomb_collided(&mut self, pos: Vec3, yaw: f32) {
        let mat = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw);
        self.push_mesh(build_spike_tomb_base(), mat, MASK_STATIC);
        // Tight collider around the sarcophagus plinth (1.8 x 1.2 x 2.8)
        let (hx, hz) = if yaw.sin().abs() > 0.7 {
            (1.45, 0.95)
        } else {
            (0.95, 1.45)
        };
        self.push_wall_aabb(
            Vec3::new(pos.x - hx, pos.y, pos.z - hz),
            Vec3::new(pos.x + hx, pos.y + 1.35, pos.z + hz),
            None,
            None,
            None,
            false,
        );
        self.static_lights.push(PointLight::new(
            pos + Vec3::new(0.0, 2.2, 0.0),
            Rgb::EMBER,
            16.0,
            1.75,
        ));
    }

    fn add_dead_tree_collided(&mut self, pos: Vec3, height: f32, yaw: f32) {
        self.push_mesh(
            build_dead_tree(height),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(pos.x - 0.45, pos.y, pos.z - 0.45),
            Vec3::new(pos.x + 0.45, pos.y + height * 0.8, pos.z + 0.45),
            None,
            None,
            None,
            false,
        );
    }

    fn add_snow_pine_collided(&mut self, pos: Vec3, height: f32, yaw: f32) {
        self.push_mesh(
            build_snow_pine(height),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(pos.x - 0.55, pos.y, pos.z - 0.55),
            Vec3::new(pos.x + 0.55, pos.y + height * 0.85, pos.z + 0.55),
            None,
            None,
            None,
            false,
        );
    }

    fn add_gravestone_collided(&mut self, pos: Vec3, yaw: f32, scale: f32) {
        let variant = ((pos.x.abs() as usize) % 3) as u8;
        self.push_mesh(
            build_gravestone(variant, scale),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        let r = 0.42 * scale.clamp(0.7, 1.5);
        self.push_wall_aabb(
            Vec3::new(pos.x - r, pos.y, pos.z - r),
            Vec3::new(pos.x + r, pos.y + 1.5 * scale, pos.z + r),
            None,
            None,
            None,
            false,
        );
    }

    fn add_bookshelf_collided(&mut self, pos: Vec3, w: f32, h: f32, d: f32) {
        self.push_mesh(
            build_arcane_bookshelf(w, h, d),
            Mat4::from_translation(pos),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(pos.x - w * 0.5, pos.y, pos.z - d * 0.5),
            Vec3::new(pos.x + w * 0.5, pos.y + h, pos.z + d * 0.5),
            None,
            None,
            None,
            false,
        );
    }

    fn add_spire_collided(&mut self, pos: Vec3, height: f32, radius: f32, ice: bool) {
        let mesh = if ice {
            build_ice_crystal_cluster(height, radius)
        } else {
            build_obsidian_spire(height, radius)
        };
        self.push_mesh(mesh, Mat4::from_translation(pos), MASK_STATIC);
        let cr = radius * 0.85;
        self.push_wall_aabb(
            Vec3::new(pos.x - cr, pos.y, pos.z - cr),
            Vec3::new(pos.x + cr, pos.y + height, pos.z + cr),
            None,
            None,
            None,
            false,
        );
    }

    fn add_sarcophagus_collided(&mut self, pos: Vec3, yaw: f32, color: Rgb) {
        self.push_mesh(
            build_sarcophagus(color),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        let (hx, hz) = if yaw.sin().abs() > 0.7 {
            (1.38, 0.80)
        } else {
            (0.80, 1.38)
        };
        self.push_wall_aabb(
            Vec3::new(pos.x - hx, pos.y, pos.z - hz),
            Vec3::new(pos.x + hx, pos.y + 1.25, pos.z + hz),
            None,
            None,
            None,
            false,
        );
    }

    fn add_statue_collided(&mut self, pos: Vec3, yaw: f32, scale: f32, color: Rgb) {
        self.push_mesh(
            build_broken_statue(scale, color),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        let r = 0.85 * scale.clamp(0.6, 3.0);
        self.push_wall_aabb(
            Vec3::new(pos.x - r, pos.y, pos.z - r),
            Vec3::new(pos.x + r, pos.y + 3.4 * scale, pos.z + r),
            None,
            None,
            None,
            false,
        );
    }

    fn add_ballista_collided(&mut self, pos: Vec3, yaw: f32, color: Rgb) {
        self.push_mesh(
            build_ballista(color),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        self.push_wall_aabb(
            Vec3::new(pos.x - 0.9, pos.y, pos.z - 0.9),
            Vec3::new(pos.x + 0.9, pos.y + 1.5, pos.z + 0.9),
            None,
            None,
            None,
            false,
        );
    }

    fn add_hanging_cage(&mut self, ceiling_pos: Vec3, chain_len: f32) {
        self.push_mesh(
            build_hanging_cage(chain_len),
            Mat4::from_translation(ceiling_pos),
            MASK_STATIC,
        );
    }

    fn add_chandelier(&mut self, ceiling_pos: Vec3, chain_len: f32, flame_col: Rgb, radius: f32) {
        self.push_mesh(
            build_chandelier(chain_len, flame_col),
            Mat4::from_translation(ceiling_pos),
            MASK_STATIC,
        );
        self.static_lights.push(PointLight::new(
            ceiling_pos - Vec3::new(0.0, chain_len - 0.25, 0.0),
            flame_col,
            radius,
            1.75,
        ));
    }

    fn add_ruined_archway(&mut self, pos: Vec3, yaw: f32, span: f32, height: f32, color: Rgb) {
        self.push_mesh(
            build_ruined_archway(span, height, color),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
    }
}

impl World3D {
    pub fn build() -> Self {
        let mut b = WorldBuilder::new();

        let marble = Rgb::new(148, 154, 168);
        let wet_marble = Rgb::new(82, 92, 108);
        let snow_col = Rgb::new(222, 232, 245);
        let cave_rock = Rgb::new(66, 68, 78);
        let water_col = Rgb::new(28, 48, 72);
        let crypt_stone = Rgb::new(62, 64, 74);
        let rust_iron = Rgb::new(88, 66, 58);
        let obsidian = Rgb::new(42, 34, 42);
        let caldera_red = Rgb::new(255, 118, 42);
        let glacial_ice = Rgb::new(150, 198, 238);

        // =====================================================================
        // ZONE 0: PANTHEON OF THE REFLECTING POOL (AshenSanctuary)
        // Center (0, 28.0, 0), footprint X: -23..+23, Z: -23..+23
        // Central Dais: X: -5.5..+5.5, Z: -5.5..+5.5, Y = 28.35
        // Surrounding shallow reflective water pool: Y = 28.12 (bed 28.00)
        // =====================================================================
        b.add_floor_flat(
            -23.0,
            23.0,
            -23.0,
            23.0,
            28.0,
            ZoneId::AshenSanctuary,
            wet_marble,
            MAT_WET_STONE,
            None,
            None,
            MASK_STATIC,
        );
        b.add_floor_flat(
            -5.5,
            5.5,
            -5.5,
            5.5,
            28.35,
            ZoneId::AshenSanctuary,
            marble,
            MAT_WET_STONE,
            None,
            None,
            MASK_STATIC,
        );
        // Smooth radial step slopes off the central dais into the reflecting pool
        b.add_ramp_z(-4.5, 4.5, 5.5, 7.0, 28.35, 28.0, ZoneId::AshenSanctuary, marble, 0.0, false, None);
        b.add_ramp_z(-4.5, 4.5, -7.0, -5.5, 28.0, 28.35, ZoneId::AshenSanctuary, marble, 0.0, false, None);
        b.add_ramp_x(5.5, 7.0, -4.5, 4.5, 28.35, 28.0, ZoneId::AshenSanctuary, marble, 0.0, false);
        b.add_ramp_x(-7.0, -5.5, -4.5, 4.5, 28.0, 28.35, ZoneId::AshenSanctuary, marble, 0.0, false);

        // Shallow reflective Pantheon water pool (waves & upside-down reflections!)
        b.push_mesh(
            build_water_disk_ring(6.3, 22.8, 24, water_col),
            Mat4::from_translation(Vec3::new(0.0, 28.12, 0.0)),
            MASK_STATIC,
        );
        b.water_zones.push(WaterZone {
            min_x: -22.8,
            max_x: 22.8,
            min_z: -22.8,
            max_z: 22.8,
            surface_y: 28.12,
            exclude_circle: Some((0.0, 0.0, 6.2)),
        });

        // 16 Fluted Pantheon Columns + Vaulted Dome Ribs curving to open Sky Oculus (Y=48m)
        for i in 0..16usize {
            let a = std::f32::consts::TAU * (i as f32) / 16.0;
            let cx = a.cos() * 19.5;
            let cz = a.sin() * 19.5;
            // Keep North Portal corridor (X:-6..+6, Z>+15) and West Lift (X<-15, Z:-3..+3) clear
            let clear_north = cz > 15.0 && cx.abs() < 6.8;
            let clear_west = cx < -15.0 && cz.abs() < 3.8;
            if !clear_north && !clear_west {
                b.add_pantheon_column_collided(Vec3::new(cx, 28.0, cz), 0.85, 13.5, marble);
            }
            let rib_rot = Mat4::from_translation(Vec3::new(0.0, 28.0, 0.0)) * Mat4::from_rotation_y(-a);
            b.push_mesh(
                build_pantheon_dome_rib(21.5, 7.5, 13.5, 21.0, 0.95, marble.scale(0.9)),
                rib_rot,
                MASK_STATIC,
            );
        }

        // Solid Perimeter Pantheon Walls (0.00m flush seals, North Portal X:-6..+6, West Lift Z:-3..+3)
        b.add_solid_wall(-23.8, 23.8, 28.0, 41.5, -23.8, -23.0, marble.scale(0.82), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(23.0, 23.8, 28.0, 41.5, -23.8, 23.8, marble.scale(0.82), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_z(23.4, -23.8, 23.8, -6.0, 6.0, 28.0, 13.5, 8.5, 0.8, marble.scale(0.86), MAT_STONE, None, None, None);
        b.add_doorway_wall_x(-23.4, -23.8, 23.8, -3.0, 3.0, 28.0, 13.5, 5.5, 0.8, marble.scale(0.86), MAT_STONE, Some(3), None, None);
        // West Cage Lift Alcove (SC #3 top landing)
        b.add_floor_flat(-29.0, -23.0, -3.0, 3.0, 28.0, ZoneId::AshenSanctuary, marble, MAT_METAL, Some(3), None, MASK_STATIC);
        b.add_solid_wall(-29.8, -29.0, 28.0, 36.0, -3.8, 3.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-29.8, -23.0, 28.0, 36.0, -3.8, -3.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-29.8, -23.0, 28.0, 36.0, 3.0, 3.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(-26.0, 28.0, 0.0)), MASK_STATIC);

        // Pantheon Braziers & Tomb #0 on Central Dais
        b.add_tomb_collided(Vec3::new(0.0, 28.35, -3.5), 0.0);
        for &(bx, bz) in &[(-4.6, 4.6), (4.6, 4.6), (-4.6, -4.6), (4.6, -4.6), (-12.5, 12.5), (12.5, 12.5)] {
            b.add_brazier_collided(Vec3::new(bx, 28.0, bz), true, Rgb::EMBER, 18.0, 1.9);
        }
        b.static_lights.push(PointLight::new(Vec3::new(0.0, 44.0, 0.0), Rgb::new(155, 178, 225), 38.0, 1.35));

        // =====================================================================
        // ZONE 1: ALLEY OF TORCHES & SUMMIT CAVERN (TorchProcessional)
        // X: -8..+8, Z: +23..+88, Y = 28.0
        // Z: 23..56 = Open Torch-Lit Alley flanked by reflective water channels
        // Z: 56..88 = Vaulted Rocky Mountain Cavern exiting onto Snowy Peaks!
        // =====================================================================
        b.add_floor_flat(-8.0, 8.0, 23.0, 56.0, 28.0, ZoneId::TorchProcessional, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-8.0, 8.0, 56.0, 88.0, 28.0, ZoneId::TorchProcessional, cave_rock, MAT_STONE, None, None, MASK_STATIC);
        // Side water channels mirroring the 12 blazing torches
        b.push_mesh(build_water_quad(3.1, 32.0, water_col), Mat4::from_translation(Vec3::new(-6.35, 28.12, 39.5)), MASK_STATIC);
        b.push_mesh(build_water_quad(3.1, 32.0, water_col), Mat4::from_translation(Vec3::new(6.35, 28.12, 39.5)), MASK_STATIC);
        b.water_zones.push(WaterZone { min_x: -7.9, max_x: -4.8, min_z: 23.5, max_z: 55.5, surface_y: 28.12, exclude_circle: None });
        b.water_zones.push(WaterZone { min_x: 4.8, max_x: 7.9, min_z: 23.5, max_z: 55.5, surface_y: 28.12, exclude_circle: None });

        // Alley colonnade perimeter walls (Z: 23..56)
        b.add_solid_wall(-8.9, -8.0, 28.0, 35.5, 23.0, 56.0, marble.scale(0.76), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(8.0, 8.9, 28.0, 35.5, 23.0, 56.0, marble.scale(0.76), MAT_STONE, MASK_STATIC, None, None, None);
        // 6 Pairs of Blazing Torches / Braziers along the Alley of Torches!
        for i in 0..6usize {
            let tz = 26.5 + i as f32 * 5.2;
            b.add_brazier_collided(Vec3::new(-4.35, 28.0, tz), true, Rgb::EMBER, 15.0, 1.85);
            b.add_brazier_collided(Vec3::new(4.35, 28.0, tz), true, Rgb::EMBER, 15.0, 1.85);
        }
        // Grand Gothic Arch into the Summit Mountain Cavern at Z = 56
        b.push_mesh(build_gothic_arch(14.0, 9.0, 1.6, cave_rock), Mat4::from_translation(Vec3::new(0.0, 28.0, 56.0)), MASK_STATIC);

        // Summit Cavern Tunnel (Z: 56..88) with enclosed rock walls, vaulted arches, icicles & ceiling
        b.add_solid_wall(-9.2, -8.0, 28.0, 37.5, 56.0, 88.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(8.0, 9.2, 28.0, 37.5, 56.0, 88.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-9.2, 9.2, 36.2, 38.2, 56.0, 88.0, cave_rock.scale(0.75));
        for i in 0..5usize {
            let cz = 59.5 + i as f32 * 6.4;
            b.push_mesh(
                build_cavern_arch_segment(16.0, 6.2, 8.8, 3.6, cave_rock, i >= 3),
                Mat4::from_translation(Vec3::new(0.0, 28.0, cz)),
                MASK_STATIC,
            );
        }
        b.add_brazier_collided(Vec3::new(-5.8, 28.0, 64.0), true, Rgb::EMBER, 14.0, 1.45);
        b.add_brazier_collided(Vec3::new(5.8, 28.0, 74.0), true, Rgb::EMBER, 14.0, 1.45);
        // Cold blue alpine daylight pouring into the cavern exit mouth at Z = 88!
        b.static_lights.push(PointLight::new(Vec3::new(0.0, 33.0, 88.0), Rgb::new(175, 205, 250), 26.0, 1.8));

        // =====================================================================
        // ZONE 2: FROSTPEAK SUMMIT OVERLOOK (FrostpeakOverlook)
        // Plaza X: -32..+32, Z: +88..+116, Y = 28.0 (Snowy Mountain Peaks!)
        // =====================================================================
        b.add_floor_flat(-32.0, 32.0, 88.0, 116.0, 28.0, ZoneId::FrostpeakOverlook, snow_col, MAT_SNOW, None, None, MASK_STATIC);
        // South mountain cliffs flanking the Cavern Mouth (Z = 88)
        b.add_solid_wall(-32.8, -8.0, 28.0, 44.0, 87.0, 88.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(8.0, 32.8, 28.0, 44.0, 87.0, 88.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        // West Cliff Wall with SC #6 Basalt Mine Lift Alcove (Z: 96..104)
        b.add_doorway_wall_x(-32.4, 88.0, 116.0, 96.0, 104.0, 28.0, 7.0, 5.2, 0.8, cave_rock, MAT_STONE, Some(6), None, None);
        b.add_floor_flat(-40.0, -32.0, 96.0, 104.0, 28.0, ZoneId::FrostpeakOverlook, obsidian, MAT_METAL, Some(6), None, MASK_STATIC);
        b.add_solid_wall(-40.8, -40.0, 28.0, 36.0, 95.2, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-40.8, -32.0, 28.0, 36.0, 95.2, 96.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-40.8, -32.0, 28.0, 36.0, 104.0, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(-36.0, 28.0, 100.0)), MASK_STATIC);

        // East Summit Edge with Open Glacial Ridge Exit (Z: 96..108 -> Frostfang Abyss Lv 18-24!)
        b.add_parapet(32.0, 32.8, 28.0, 88.0, 96.0, 1.4, cave_rock);
        b.add_parapet(32.0, 32.8, 28.0, 108.0, 116.0, 1.4, cave_rock);

        // North Scenic Parapet overlooking the entire 280m Open World below!
        // Open West Switchback at X: -30..-18; Locked SC #0 Mountain Tunnel at X: +24..+30
        b.add_parapet(-32.8, -30.0, 28.0, 116.0, 116.8, 1.4, cave_rock);
        b.add_parapet(-18.0, 24.0, 28.0, 116.0, 116.8, 1.25, cave_rock);
        b.add_doorway_wall_z(116.4, 24.0, 32.8, 24.0, 30.0, 28.0, 6.2, 4.8, 0.8, cave_rock, MAT_STONE, Some(0), None, None);

        // Tomb #1 (Frostpeak Watch Tomb) & Alpine Summit Landmarks
        b.add_tomb_collided(Vec3::new(-8.0, 28.0, 96.0), 0.0);
        b.add_brazier_collided(Vec3::new(-16.0, 28.0, 112.0), true, Rgb::EMBER, 18.0, 1.8);
        b.add_brazier_collided(Vec3::new(16.0, 28.0, 112.0), true, Rgb::EMBER, 18.0, 1.8);
        b.add_brazier_collided(Vec3::new(29.0, 28.0, 97.0), true, glacial_ice, 16.0, 1.7);
        for &(px, pz, ph) in &[(-26.0, 93.0, 8.5), (-22.0, 108.0, 7.2), (18.0, 93.0, 9.0), (24.0, 111.0, 7.6)] {
            b.add_snow_pine_collided(Vec3::new(px, 28.0, pz), ph, px * 0.3);
        }

        // Dramatic Towering Snowy Mountain Peaks Ring framing the Cavern & Horizon!
        for &(mx, my, mz, mr, mh) in &[
            (-58.0, 12.0, 72.0, 26.0, 62.0),
            (54.0, 12.0, 66.0, 28.0, 68.0),
            (-42.0, 18.0, 44.0, 24.0, 54.0),
            (44.0, 18.0, 40.0, 24.0, 58.0),
            (0.0, 18.0, -54.0, 34.0, 70.0),
            (-48.0, 10.0, -34.0, 26.0, 56.0),
            (46.0, 10.0, -36.0, 28.0, 60.0),
            (116.0, 8.0, 46.0, 32.0, 72.0),
            (168.0, 4.0, 124.0, 34.0, 76.0),
            (-182.0, 0.0, 186.0, 36.0, 74.0),
            (132.0, 0.0, 272.0, 38.0, 80.0),
            (-16.0, 6.0, 396.0, 44.0, 86.0),
        ] {
            b.push_mesh(
                build_snow_peak(mr, mh, 0.42),
                Mat4::from_translation(Vec3::new(mx, my, mz)),
                MASK_STATIC,
            );
        }

        // West Snowy Switchback Descent (Frostpeak Y=28 -> WindsweptGraveyard Y=12, grade 21.8 deg)
        b.add_ramp_z(-30.0, -18.0, 116.0, 156.0, 28.0, 12.0, ZoneId::FrostpeakOverlook, snow_col.scale(0.85), 1.4, false, None);
        // East Glacial Ice Ridge (Frostpeak Y=28 -> FrostfangAbyss Y=24, OPEN AT LV 1!)
        b.add_ramp_x(32.0, 72.0, 96.0, 108.0, 28.0, 24.0, ZoneId::FrostpeakOverlook, glacial_ice, 1.35, false);
        // SC #0 Mountain Tunnel Stair (Frostpeak SE Y=28 -> WeepingCatacombs Y=12)
        b.add_ramp_z(24.0, 30.0, 116.0, 156.0, 28.0, 12.0, ZoneId::WeepingCatacombs, crypt_stone, 5.2, true, None);
        // Connecting short east gallery from SC #0 bottom (X: 24..30, Z: 156) into WeepingCatacombs (X: 44, Z: 156..164)
        b.add_floor_flat(24.0, 44.0, 156.0, 164.0, 12.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(23.2, 24.0, 12.0, 17.2, 156.0, 164.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(24.0, 44.0, 12.0, 17.2, 164.0, 164.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(30.0, 44.0, 12.0, 17.2, 155.2, 156.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(24.0, 44.0, 16.8, 17.8, 156.0, 164.0, crypt_stone.scale(0.75));

        // =====================================================================
        // ZONE 3: WINDSWEPT GRAVEYARD & ASHEN FOOTHILLS (Open World Lv 1-5)
        // Main: X: -48..+44, Z: +156..+214, Y = 12.0
        // NW Bastion: X: -62..-48, Z: +198..+214, Y = 12.0 (faces SC #2 Iron Drawbridge)
        // =====================================================================
        b.add_floor_flat(-48.0, 44.0, 156.0, 214.0, 12.0, ZoneId::WindsweptGraveyard, Rgb::new(82, 84, 92), MAT_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-62.0, -48.0, 198.0, 214.0, 12.0, ZoneId::WindsweptGraveyard, Rgb::new(76, 78, 86), MAT_STONE, None, None, MASK_STATIC);
        // South Cliff retaining walls (open X: -30..-18 for Switchback; wall sealed around SC #0 spur Z=156..164 at X=23.2..44)
        b.add_solid_wall(-48.8, -30.0, 12.0, 29.0, 155.2, 156.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-18.0, 23.2, 12.0, 29.0, 155.2, 156.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        // West Cliff & Parapets (open Z: 176..190 for Sunken Basin Ramp, Z: 198..214 joins NW Bastion)
        b.add_parapet(-48.8, -48.0, 12.0, 156.0, 176.0, 1.4, Rgb::STONE);
        b.add_parapet(-48.8, -48.0, 12.0, 190.0, 198.0, 1.4, Rgb::STONE);
        b.add_parapet(-62.8, -48.0, 12.0, 197.2, 198.0, 1.4, Rgb::STONE);
        b.add_parapet(-62.8, -62.0, 12.0, 198.0, 214.8, 1.4, Rgb::STONE);
        // North Cliff & Chasm Parapets (open X: -60..-52 for SC #2 Drawbridge; open X: +26..+38 for BlightedHollow)
        b.add_parapet(-62.0, -60.0, 12.0, 214.0, 214.8, 1.4, Rgb::STONE);
        b.add_parapet(-52.0, 26.0, 12.0, 214.0, 214.8, 1.4, Rgb::STONE);
        b.add_parapet(38.0, 44.8, 12.0, 214.0, 214.8, 1.4, Rgb::STONE);
        // East Cemetery Wall (open Z: 172..184 into WeepingCatacombs)
        b.add_doorway_wall_x(44.4, 164.0, 214.8, 172.0, 184.0, 12.0, 6.5, 5.2, 0.8, crypt_stone, MAT_STONE, None, None, None);

        // Graveyard Props (all auto-collided!)
        b.add_pillar_collided(Vec3::new(2.0, 12.0, 186.0), 0.75, 5.2, Rgb::STONE);
        b.add_pillar_collided(Vec3::new(-16.0, 12.0, 194.0), 0.75, 5.2, Rgb::STONE);
        b.add_brazier_collided(Vec3::new(-12.0, 12.0, 174.0), true, Rgb::EMBER, 18.0, 1.8);
        b.add_brazier_collided(Vec3::new(24.0, 12.0, 182.0), true, Rgb::EMBER, 18.0, 1.8);
        b.add_brazier_collided(Vec3::new(-54.0, 12.0, 206.0), true, Rgb::EMBER, 16.0, 1.6);
        for &(gx, gz, sc) in &[
            (-28.0, 172.0, 1.1), (-20.0, 184.0, 1.0), (10.0, 170.0, 1.2),
            (18.0, 196.0, 1.1), (-6.0, 202.0, 1.25), (34.0, 196.0, 1.0),
        ] {
            b.add_gravestone_collided(Vec3::new(gx, 12.0, gz), gx * 0.15, sc);
        }
        for &(tx, tz, th) in &[(-36.0, 168.0, 7.2), (-34.0, 202.0, 6.8), (12.0, 206.0, 7.4), (36.0, 170.0, 6.6)] {
            b.add_dead_tree_collided(Vec3::new(tx, 12.0, tz), th, tx * 0.2);
        }

        // West Valley Ramp: WindsweptGraveyard (X=-48, Y=12) -> SunkenBasin (X=-74, Y=2.0), grade 21 deg
        b.add_ramp_x(-74.0, -48.0, 176.0, 190.0, 2.0, 12.0, ZoneId::WindsweptGraveyard, Rgb::STONE, 1.4, false);

        // =====================================================================
        // ZONE 4: SUNKEN BASIN FLOODED RUINS (Open World Lv 8-13)
        // Main: X: -132..-74, Z: +156..+232, Y = 2.0 (Shallow reflective lake 2.12!)
        // Underpass Bay: X: -74..-36, Z: +214..+226, Y = 2.0 (10m under Drawbridge!)
        // =====================================================================
        b.add_floor_flat(-132.0, -74.0, 156.0, 232.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-74.0, -36.0, 214.0, 226.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        // Central Tomb Island (dry dais Y = 2.35)
        b.add_floor_flat(-108.0, -96.0, 188.0, 200.0, 2.35, ZoneId::SunkenBasin, Rgb::STONE, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(-96.0, -94.0, 190.0, 198.0, 2.35, 2.0, ZoneId::SunkenBasin, Rgb::STONE, 0.0, false);
        b.add_ramp_x(-110.0, -108.0, 190.0, 198.0, 2.0, 2.35, ZoneId::SunkenBasin, Rgb::STONE, 0.0, false);
        // Reflective shallow lake water sheet across Sunken Basin
        b.push_mesh(build_water_quad(57.0, 74.0, water_col), Mat4::from_translation(Vec3::new(-103.0, 2.12, 194.0)), MASK_STATIC);
        b.water_zones.push(WaterZone {
            min_x: -131.5,
            max_x: -74.5,
            min_z: 157.0,
            max_z: 231.0,
            surface_y: 2.12,
            exclude_circle: Some((-102.0, 194.0, 6.8)),
        });

        // Sunken Basin Perimeter Cliffs (0.00m openings: East Ramp Z=176..190, South Gorge X=-114..-102,
        // NW Rust Ramp X=-126..-112, Aqueduct SC #4 X=-74..-68, Underpass East Bay Z=214..226)
        b.add_solid_wall(-132.8, -132.0, 2.0, 16.0, 156.0, 232.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_z(155.6, -132.8, -73.2, -114.0, -102.0, 2.0, 12.0, 7.5, 0.8, obsidian, MAT_STONE, None, None, None);
        b.add_solid_wall(-74.0, -73.2, 2.0, 13.0, 156.0, 176.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-74.0, -73.2, 2.0, 13.0, 190.0, 214.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-74.0, -73.2, 2.0, 13.0, 226.0, 232.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-132.8, -126.0, 2.0, 13.0, 232.0, 232.8, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-112.0, -74.0, 2.0, 13.0, 232.0, 232.8, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        // Underpass Bay bounds (open North at X:-36..-12 Z=224 -> Viaduct; open East at X=-36 Z=216..224 -> SC #1 Sluice)
        b.add_solid_wall(-74.0, -36.0, 2.0, 10.5, 213.2, 214.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-74.0, -68.0, 2.0, 10.5, 226.0, 226.8, rust_iron, MAT_STONE, MASK_STATIC, Some(4), None, None);
        b.add_solid_wall(-68.0, -36.0, 2.0, 10.5, 226.0, 226.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);

        // Tomb #2 (Sunken Basin Island Tomb) & Ruined Aqueduct Pillars
        b.add_tomb_collided(Vec3::new(-102.0, 2.35, 194.0), std::f32::consts::FRAC_PI_2);
        for &(px, pz) in &[(-118.0, 174.0), (-88.0, 174.0), (-118.0, 212.0), (-88.0, 212.0)] {
            b.add_pillar_collided(Vec3::new(px, 2.0, pz), 0.9, 8.5, wet_marble);
        }
        b.add_brazier_collided(Vec3::new(-96.0, 2.35, 190.0), true, Rgb::EMBER, 18.0, 1.8);
        b.add_brazier_collided(Vec3::new(-108.0, 2.0, 162.0), true, caldera_red, 18.0, 1.9);

        // =====================================================================
        // ZONE 6: WEEPING CATACOMBS (Dungeon #1 Lv 4-8) + ZONE 15: CRYPT SANCTUM (Boss #0 Syrith)
        // Catacombs: X: +44..+96, Z: +156..+224 (Upper Y=12 -> Stair -> Lower Y=2)
        // CryptSanctum: X: +62..+96, Z: +224..+258, Y=2.0
        // =====================================================================
        b.add_floor_flat(44.0, 96.0, 156.0, 190.0, 12.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_STONE, None, None, MASK_STATIC);
        b.add_ramp_z(64.0, 82.0, 190.0, 212.0, 12.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, 5.0, true, None);
        b.add_floor_flat(44.0, 96.0, 212.0, 224.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(44.0, 96.0, 18.0, 19.0, 156.0, 190.0, crypt_stone.scale(0.68));
        b.add_ceiling_slab(44.0, 96.0, 9.2, 10.2, 212.0, 224.0, crypt_stone.scale(0.68));

        // Catacombs South wall (open X: 72..80 for SC #5 Frostfang Vault Gate; open X: 44..44 for SC #0 gallery)
        b.add_doorway_wall_z(155.6, 44.0, 96.8, 72.0, 80.0, 12.0, 6.5, 4.8, 0.8, glacial_ice.scale(0.6), MAT_STONE, Some(5), None, None);
        // Catacombs East wall (open Z: 178..188 into SunkenVaults; Destroyable Wall #0 at Z: 162..168 hiding secret vault!)
        b.add_doorway_wall_x(96.4, 156.0, 174.0, 162.0, 168.0, 12.0, 6.5, 4.5, 0.8, crypt_stone, MAT_STONE, None, None, Some(0));
        b.add_doorway_wall_x(96.4, 174.0, 190.8, 178.0, 188.0, 12.0, 6.5, 5.0, 0.8, crypt_stone, MAT_STONE, None, None, None);
        // Secret room behind Destroyable Wall #0 (X: 96..104, Z: 158..172, Y=12)
        b.add_floor_flat(96.0, 104.0, 158.0, 172.0, 12.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_STONE, None, Some(0), MASK_STATIC);
        b.add_solid_wall(104.0, 104.8, 12.0, 18.5, 157.2, 172.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(96.0, 104.8, 12.0, 18.5, 157.2, 158.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(96.0, 104.8, 12.0, 18.5, 172.0, 172.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(96.0, 104.8, 17.8, 18.8, 158.0, 172.0, crypt_stone.scale(0.68));

        // Upper/Lower boundary walls + Boss Fog Gate #0 (Z=224, X: 74..82)
        b.add_solid_wall(44.0, 64.0, 12.0, 18.5, 190.0, 190.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(82.0, 96.8, 12.0, 18.5, 190.0, 190.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(44.0, 64.0, 2.0, 9.6, 211.2, 212.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(82.0, 96.8, 2.0, 9.6, 211.2, 212.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(96.0, 96.8, 2.0, 9.6, 212.0, 224.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_x(43.6, 212.0, 224.8, 216.0, 224.0, 2.0, 7.6, 5.2, 0.8, crypt_stone, MAT_STONE, Some(1), None, None);
        b.add_doorway_wall_z(224.4, 43.2, 96.8, 74.0, 82.0, 2.0, 7.6, 5.0, 0.8, crypt_stone, MAT_STONE, None, Some(0), None);

        // Subterranean Sluice Tunnel (SC #1: X: -36..+44, Z: 216..224, Y=2.0 -> 10m directly underneath Drawbridge!)
        b.add_floor_flat(-36.0, 44.0, 216.0, 224.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(-36.0, 44.0, 2.0, 8.8, 215.2, 216.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-36.0, 44.0, 2.0, 8.8, 224.0, 224.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-36.0, 44.0, 8.4, 9.4, 215.2, 224.8, crypt_stone.scale(0.65));

        for &(cx, cy, cz) in &[(56.0, 12.0, 172.0), (84.0, 12.0, 174.0), (54.0, 2.0, 218.0), (86.0, 2.0, 218.0)] {
            b.add_pillar_collided(Vec3::new(cx, cy, cz), 0.7, 5.8, crypt_stone);
        }
        b.add_brazier_collided(Vec3::new(50.0, 12.0, 178.0), true, Rgb::EMBER, 14.0, 1.5);
        b.add_brazier_collided(Vec3::new(78.0, 2.0, 216.0), true, Rgb::PALE_FLAME, 15.0, 1.5);

        // ZONE 15: CRYPT SANCTUM (Boss #0: Syrith) X: +62..+96, Z: +224..+258, Y=2.0
        b.add_floor_flat(62.0, 96.0, 224.0, 258.0, 2.0, ZoneId::CryptSanctum, crypt_stone.scale(0.8), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(61.2, 62.0, 2.0, 11.0, 224.0, 258.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(96.0, 96.8, 2.0, 11.0, 224.0, 258.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(61.2, 96.8, 2.0, 11.0, 258.0, 258.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(61.2, 96.8, 10.6, 11.6, 224.0, 258.8, crypt_stone.scale(0.55));
        for &(px, pz) in &[(70.0, 236.0), (88.0, 236.0), (70.0, 248.0), (88.0, 248.0)] {
            b.add_pillar_collided(Vec3::new(px, 2.0, pz), 0.8, 8.5, crypt_stone);
        }

        // =====================================================================
        // ZONE 7: THE BLIGHTED WARRENS (Dungeon #2 Lv 6-11)
        // X: +16..+56, Z: +214..+268 (nested cleanly between Viaduct & CryptSanctum!)
        // =====================================================================
        b.add_ramp_z(26.0, 38.0, 214.0, 230.0, 12.0, 4.0, ZoneId::BlightedHollow, Rgb::new(56, 64, 52), 4.5, true, None);
        b.add_floor_flat(16.0, 56.0, 230.0, 268.0, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(16.0, 56.0, 11.2, 12.2, 230.0, 268.0, Rgb::new(40, 46, 38));
        b.add_solid_wall(16.0, 26.0, 4.0, 11.8, 229.2, 230.0, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(38.0, 56.8, 4.0, 11.8, 229.2, 230.0, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(56.0, 56.8, 4.0, 11.8, 230.0, 268.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Wall #1 on North Warren wall hiding secret chamber (Z: 268..276)
        b.add_doorway_wall_z(268.4, 15.2, 56.8, 32.0, 38.0, 4.0, 7.8, 4.5, 0.8, Rgb::new(54, 62, 50), MAT_STONE, None, None, Some(1));
        b.add_floor_flat(28.0, 42.0, 268.0, 278.0, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_STONE, None, Some(1), MASK_STATIC);
        b.add_solid_wall(27.2, 28.0, 4.0, 11.5, 268.0, 278.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(42.0, 42.8, 4.0, 11.5, 268.0, 278.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(27.2, 42.8, 4.0, 11.5, 278.0, 278.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(28.0, 42.0, 11.0, 12.0, 268.0, 278.0, Rgb::new(40, 46, 38));
        // West Stairway up to SC #8 Warren Well Gate into GrandViaduct (X: 12..16, Z: 254..262, Y: 4 -> 12)
        b.add_solid_wall(15.2, 16.0, 4.0, 11.8, 230.0, 254.0, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(15.2, 16.0, 4.0, 11.8, 262.0, 268.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ramp_x(12.0, 28.0, 254.0, 262.0, 12.0, 4.0, ZoneId::BlightedHollow, Rgb::new(58, 64, 54), 5.0, true);
        b.add_brazier_collided(Vec3::new(36.0, 4.0, 246.0), true, Rgb::new(140, 225, 110), 16.0, 1.6);

        // =====================================================================
        // ZONE 8: RUST CLOISTER & IRON BELFRY (Dungeon #3 Lv 11-16)
        // + ZONE 16: OSSUARY SPAN (Boss #1 Malakor)
        // Main: X: -132..-68, Z: +232..+288; Gatehouse: X: -68..-48, Z: +230..+248
        // =====================================================================
        // NW Cliff Ramp from SunkenBasin (Z: 232..256, Y: 2 -> 12)
        b.add_ramp_z(-126.0, -112.0, 232.0, 256.0, 2.0, 12.0, ZoneId::RustCloister, rust_iron, 1.5, false, None);
        // SC #4 Cloister Aqueduct Stair (X: -74..-68, Z: 226..242, Y: 2 -> 12)
        b.add_ramp_z(-74.0, -68.0, 226.0, 242.0, 2.0, 12.0, ZoneId::RustCloister, rust_iron, 4.2, false, None);

        b.add_floor_flat(-132.0, -68.0, 242.0, 258.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-68.0, -48.0, 230.0, 248.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_ramp_z(-106.0, -90.0, 258.0, 272.0, 12.0, 16.0, ZoneId::RustCloister, rust_iron, 1.6, false, None);
        b.add_floor_flat(-132.0, -68.0, 272.0, 288.0, 16.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);

        // EXACT 16.0m IRON DRAWBRIDGE (SC #2: X: -60..-52, Z: +214.0..+230.0, Y = 12.0)!
        // Visual build_drawbridge mesh spans Z = 214.0..230.0 matching WalkSurface 1:1!
        let mut db_surf = WalkSurface::flat(-60.0, -52.0, 214.0, 230.0, 12.0, ZoneId::RustCloister);
        db_surf.requires_shortcut = Some(2);
        b.surfaces.push(db_surf);
        let db_open_mesh = build_drawbridge(8.0, 16.0, 1.0);
        // build_drawbridge with open_t = 1.0 extends along +Z from 0..+16; pivot at (-56, 12, 230) rotated PI -> extends 230..214!
        let db_mat = Mat4::from_translation(Vec3::new(-56.0, 12.0, 230.0))
            * Mat4::from_rotation_y(std::f32::consts::PI);
        b.push_mesh(db_open_mesh, db_mat, MASK_SHORTCUT_OPEN_2);
        b.drawbridge_mesh_bounds = Some((Vec3::new(-60.0, 11.6, 214.0), Vec3::new(-52.0, 12.2, 230.0)));
        b.push_mesh(build_drawbridge(8.0, 16.0, 0.0), db_mat, MASK_SHORTCUT_LOCKED_BASE << 2);
        // Flush side parapets on the drawbridge span + gatehouse seal while locked
        b.push_wall_aabb(Vec3::new(-60.0, 12.0, 229.6), Vec3::new(-52.0, 17.5, 230.4), Some(2), None, None, false);

        // Rust Cloister perimeter walls (West Prison Gate X=-132 Z=244..254 -> AbyssalGaol; East High Bridge X=-48 Z=236..246 -> Viaduct)
        b.add_doorway_wall_x(-132.4, 242.0, 288.8, 244.0, 254.0, 12.0, 9.0, 5.2, 0.8, rust_iron, MAT_STONE, None, None, None);
        b.add_solid_wall(-68.0, -67.2, 12.0, 21.0, 248.0, 288.8, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_x(-47.6, 230.0, 248.8, 236.0, 246.0, 12.0, 6.5, 5.0, 0.8, rust_iron, MAT_STONE, None, None, None);
        b.add_solid_wall(-68.0, -60.0, 12.0, 18.0, 229.2, 230.0, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-52.0, -47.6, 12.0, 18.0, 229.2, 230.0, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_z(288.4, -132.8, -67.2, -104.0, -92.0, 16.0, 8.0, 5.6, 0.8, rust_iron, MAT_STONE, None, Some(1), None);

        // Tomb #3 (Belfry Rampart Tomb)
        b.add_tomb_collided(Vec3::new(-98.0, 16.0, 276.0), 0.0);
        b.add_brazier_collided(Vec3::new(-86.0, 16.0, 280.0), true, Rgb::EMBER, 18.0, 1.9);
        b.add_brazier_collided(Vec3::new(-110.0, 16.0, 280.0), true, Rgb::EMBER, 18.0, 1.9);
        b.add_brazier_collided(Vec3::new(-58.0, 12.0, 238.0), true, Rgb::EMBER, 16.0, 1.7);

        // High Bridge connecting Rust Cloister Gatehouse (X=-48) -> GrandViaduct (X=-36, Z=236..246, Y=12)
        b.add_floor_flat(-48.0, -36.0, 236.0, 246.0, 12.0, ZoneId::GrandViaduct, Rgb::STONE, MAT_STONE, None, None, MASK_STATIC);
        b.add_parapet(-48.0, -36.0, 12.0, 235.2, 236.0, 1.4, Rgb::STONE);
        b.add_parapet(-48.0, -36.0, 12.0, 246.0, 246.8, 1.4, Rgb::STONE);

        // ZONE 16: OSSUARY SPAN (Boss #1 Malakor) X: -114..-82, Z: +288..+332, Y=16.0
        b.add_floor_flat(-114.0, -82.0, 288.0, 332.0, 16.0, ZoneId::OssuarySpan, rust_iron.scale(0.9), MAT_METAL, None, None, MASK_STATIC);
        b.add_parapet(-114.8, -114.0, 16.0, 288.0, 332.8, 1.6, rust_iron);
        b.add_parapet(-82.0, -81.2, 16.0, 288.0, 332.8, 1.6, rust_iron);
        b.add_parapet(-114.8, -81.2, 16.0, 332.0, 332.8, 2.2, rust_iron);
        for &(px, pz) in &[(-108.0, 302.0), (-88.0, 302.0), (-108.0, 320.0), (-88.0, 320.0)] {
            b.add_pillar_collided(Vec3::new(px, 16.0, pz), 0.9, 8.0, rust_iron);
        }

        // =====================================================================
        // ZONE 10: FROSTFANG ABYSS (Dungeon #5 -- EARLY-ACCESS Lv 18-24 Glacial Chasm!)
        // X: +72..+142, Z: +82..+156 (Rim Y=24 -> Ice Stair -> Lower Vault Y=12)
        // =====================================================================
        b.add_floor_flat(72.0, 102.0, 82.0, 122.0, 24.0, ZoneId::FrostfangAbyss, glacial_ice, MAT_ICE, None, None, MASK_STATIC);
        b.add_ramp_x(102.0, 126.0, 96.0, 112.0, 24.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice, 1.6, false);
        b.add_floor_flat(72.0, 142.0, 122.0, 156.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(126.0, 142.0, 96.0, 122.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);

        b.add_solid_wall(71.2, 72.0, 24.0, 34.0, 82.0, 96.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(71.2, 72.0, 24.0, 34.0, 108.0, 122.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(71.2, 72.0, 12.0, 24.0, 122.0, 156.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(71.2, 142.8, 12.0, 34.0, 81.2, 82.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(142.0, 142.8, 12.0, 34.0, 82.0, 156.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(72.0, 102.0, 12.0, 25.5, 121.2, 122.0, glacial_ice.scale(0.6), MAT_STONE, MASK_STATIC, None, None, None);
        // South Frostfang wall: open X: 72..80 (SC #5 to Catacombs) + open X: 112..124 (East shaft into SunkenVaults!)
        b.add_solid_wall(80.0, 112.0, 12.0, 22.0, 156.0, 156.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(124.0, 142.8, 12.0, 22.0, 156.0, 156.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);

        // Tomb #4 (Frostfang Rim Tomb) & Reflective Ice Crystals
        b.add_tomb_collided(Vec3::new(82.0, 24.0, 102.0), std::f32::consts::FRAC_PI_2);
        for &(ix, iy, iz, ih) in &[(94.0, 24.0, 90.0, 5.5), (94.0, 24.0, 114.0, 4.8), (134.0, 12.0, 136.0, 6.2), (96.0, 12.0, 142.0, 5.4)] {
            b.add_spire_collided(Vec3::new(ix, iy, iz), ih, 1.1, true);
        }
        b.add_brazier_collided(Vec3::new(118.0, 12.0, 138.0), true, Rgb::PALE_FLAME, 20.0, 2.0);

        // =====================================================================
        // ZONE 9: DROWNED ARCHIVE (Dungeon #4 -- Arcane Water Dungeon Lv 14-20)
        // X: +104..+164, Z: +156..+224 (Upper Y=12 -> Stair -> Flooded Archive Y=2)
        // =====================================================================
        b.add_floor_flat(96.0, 124.0, 178.0, 188.0, 12.0, ZoneId::SunkenVaults, wet_marble, MAT_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(104.0, 132.0, 156.0, 192.0, 12.0, ZoneId::SunkenVaults, wet_marble, MAT_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(124.0, 144.0, 178.0, 190.0, 12.0, 2.0, ZoneId::SunkenVaults, wet_marble, 1.5, false);
        b.add_floor_flat(104.0, 164.0, 192.0, 224.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(144.0, 164.0, 156.0, 192.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(104.0, 164.0, 19.0, 20.0, 156.0, 224.0, Rgb::new(40, 46, 62));

        // Flooded Arcane Water Sheet inside Drowned Archive
        b.push_mesh(build_water_quad(58.0, 30.0, water_col), Mat4::from_translation(Vec3::new(134.0, 2.12, 208.0)), MASK_STATIC);
        b.water_zones.push(WaterZone { min_x: 105.0, max_x: 163.0, min_z: 193.0, max_z: 223.0, surface_y: 2.12, exclude_circle: None });

        b.add_solid_wall(164.0, 164.8, 2.0, 19.5, 156.0, 224.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(104.0, 164.8, 2.0, 19.5, 224.0, 224.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(103.2, 104.0, 2.0, 19.5, 188.0, 224.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(103.2, 104.0, 12.0, 19.5, 156.0, 178.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Bookshelf Wall #2 on East Archive wall (Z: 204..210 -> secret Tidal Water Cape room!)
        b.add_doorway_wall_x(164.4, 194.0, 224.0, 204.0, 210.0, 2.0, 8.0, 4.6, 0.8, Rgb::new(56, 48, 66), MAT_STONE, None, None, Some(2));
        b.add_floor_flat(164.0, 174.0, 200.0, 214.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, Some(2), MASK_STATIC);
        b.add_solid_wall(174.0, 174.8, 2.0, 10.0, 199.2, 214.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(164.0, 174.8, 2.0, 10.0, 199.2, 200.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(164.0, 174.8, 2.0, 10.0, 214.0, 214.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(164.0, 174.8, 9.5, 10.5, 200.0, 214.0, wet_marble.scale(0.7));

        // Tomb #7 (Drowned Archive Tomb) & Arcane Bookshelf Stacks
        b.add_tomb_collided(Vec3::new(114.0, 12.0, 182.0), 0.0);
        for &(bx, bz) in &[(118.0, 204.0), (134.0, 204.0), (150.0, 204.0), (126.0, 216.0), (144.0, 216.0)] {
            b.add_bookshelf_collided(Vec3::new(bx, 2.0, bz), 3.6, 5.8, 1.1);
        }
        b.static_lights.push(PointLight::new(Vec3::new(134.0, 9.0, 208.0), Rgb::new(110, 175, 250), 28.0, 1.9));

        // =====================================================================
        // ZONE 11: OBSIDIAN CINDER TRENCH (Dungeon #6 -- EARLY-ACCESS Lv 20-26!)
        // Basalt Gorge: X: -114..-102, Z: +124..+156 (Y: 2 -> -12)
        // Trench: X: -148..-84, Z: +68..+124, Y = -12.0
        // =====================================================================
        b.add_ramp_z(-114.0, -102.0, 124.0, 156.0, -12.0, 2.0, ZoneId::CinderTrench, obsidian, 4.5, false, None);
        b.add_floor_flat(-148.0, -84.0, 68.0, 124.0, -12.0, ZoneId::CinderTrench, obsidian, MAT_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(-148.8, -148.0, -12.0, 6.0, 68.0, 124.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-148.8, -114.0, -12.0, 6.0, 124.0, 124.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-102.0, -83.2, -12.0, 6.0, 124.0, 124.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        // South Exit -> Magma Causeway to ASHCROWN VOLCANO CITADEL (X: -126..-114, Z = 68)
        b.add_doorway_wall_z(67.6, -148.8, -83.2, -126.0, -114.0, -12.0, 12.0, 7.2, 0.8, obsidian, MAT_STONE, None, None, None);
        // East Wall -> SC #6 Basalt Mine Cage Lift up to Frostpeak Overlook (Z: 96..104)
        b.add_doorway_wall_x(-83.6, 68.0, 124.8, 96.0, 104.0, -12.0, 12.0, 5.4, 0.8, obsidian, MAT_STONE, Some(6), None, None);
        b.add_floor_flat(-84.0, -76.0, 96.0, 104.0, -12.0, ZoneId::CinderTrench, obsidian, MAT_METAL, Some(6), None, MASK_STATIC);
        b.add_solid_wall(-76.0, -75.2, -12.0, 0.0, 95.2, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -75.2, -12.0, 0.0, 95.2, 96.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -75.2, -12.0, 0.0, 104.0, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(-80.0, -12.0, 100.0)), MASK_STATIC);

        // Glowing Magma Fissure Streams recessed along Cinder Trench sides
        b.push_mesh(build_magma_sheet(6.0, 52.0), Mat4::from_translation(Vec3::new(-144.0, -12.5, 96.0)), MASK_STATIC);
        b.push_mesh(build_magma_sheet(6.0, 52.0), Mat4::from_translation(Vec3::new(-88.0, -12.5, 96.0)), MASK_STATIC);
        for &(sx, sz) in &[(-132.0, 86.0), (-98.0, 84.0), (-130.0, 110.0), (-98.0, 112.0)] {
            b.add_spire_collided(Vec3::new(sx, -12.0, sz), 6.4, 1.35, false);
        }
        b.static_lights.push(PointLight::new(Vec3::new(-116.0, -5.0, 96.0), caldera_red, 36.0, 2.2));

        // =====================================================================
        // ZONE 13: ASHCROWN VOLCANO CITADEL (BIG CASTLE IN THE MIDDLE OF A VOLCANO! Lv 28-38)
        // + ZONE 18: CALDERA THRONE (Boss #3: Ignis, Sovereign of the Caldera, Lv 38)
        // Glowing Caldera Lava Lake: R = 88m centered (-140, -20.0, -32)
        // Volcano Castle Island: X: -172..-108, Z: -36..+28 (Courtyard Y=-8, Keep Y=0, Spire Y=+44m!)
        // =====================================================================
        // Colossal Molten Lava Caldera Lake & Encircling Volcanic Crater Rim Peaks!
        b.push_mesh(
            build_magma_disk(88.0, 24),
            Mat4::from_translation(Vec3::new(-140.0, -20.0, -32.0)),
            MASK_STATIC,
        );
        for i in 0..12usize {
            let a = std::f32::consts::TAU * (i as f32) / 12.0;
            // Leave north approach gap clear around Cinder Trench bridge
            if a.sin() > 0.72 && a.cos().abs() < 0.55 {
                continue;
            }
            let vx = -140.0 + a.cos() * 94.0;
            let vz = -32.0 + a.sin() * 94.0;
            b.push_mesh(
                build_snow_peak(32.0, 74.0, 0.92),
                Mat4::from_translation(Vec3::new(vx, -20.0, vz)),
                MASK_STATIC,
            );
        }

        // Dramatic Obsidian Magma Causeway spanning straight over the Lava Lake (Z: +28..+68, Y: -8..-12)
        b.add_ramp_z(-126.0, -114.0, 28.0, 68.0, -8.0, -12.0, ZoneId::CalderaCastle, obsidian, 1.5, false, None);
        b.add_brazier_collided(Vec3::new(-124.5, -9.0, 38.0), true, caldera_red, 22.0, 2.2);
        b.add_brazier_collided(Vec3::new(-115.5, -9.0, 38.0), true, caldera_red, 22.0, 2.2);
        b.add_brazier_collided(Vec3::new(-124.5, -11.0, 56.0), true, caldera_red, 22.0, 2.2);
        b.add_brazier_collided(Vec3::new(-115.5, -11.0, 56.0), true, caldera_red, 22.0, 2.2);

        // Volcano Castle Outer Courtyard (Y = -8.0, X: -172..-108, Z: -4..+28)
        b.add_floor_flat(-172.0, -108.0, -4.0, 28.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        // Grand Castle Keep Ascent Stair (X: -148..-132, Z: -18..-4, Y: 0 -> -8)
        b.add_ramp_z(-148.0, -132.0, -18.0, -4.0, 0.0, -8.0, ZoneId::CalderaCastle, obsidian, 1.6, false, None);
        // Inner Castle Keep Hall & Battlements (Y = 0.0, X: -168..-112, Z: -36..-18)
        b.add_floor_flat(-168.0, -112.0, -36.0, -18.0, 0.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);

        // Castle Curtain Walls (North Gatehouse X:-126..-114; South Boss Fog Gate #3 X:-146..-134; SC #7 Inner Gate!)
        b.add_doorway_wall_z(28.4, -172.8, -107.2, -126.0, -114.0, -8.0, 14.0, 7.2, 1.0, obsidian, MAT_STONE, None, None, None);
        b.add_solid_wall(-172.8, -172.0, -8.0, 14.0, -36.8, 28.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-108.0, -107.2, -8.0, 14.0, -36.8, 28.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        // Inner Keep Divider Wall with SC #7 Side Gate (X: -120..-114, Z=-4) & Central Grand Stair Opening
        b.add_solid_wall(-172.0, -148.0, -8.0, 8.0, -4.5, -3.5, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_z(-4.0, -132.0, -108.0, -122.0, -114.0, -8.0, 12.0, 5.2, 0.9, obsidian, MAT_STONE, Some(7), None, None);
        // Destroyable Vault Wall #3 on West Inner Keep Wall (X=-168, Z=-30..-24 -> Molten Magma Cape chamber!)
        b.add_doorway_wall_x(-168.4, -36.0, -18.0, -30.0, -24.0, 0.0, 9.0, 4.8, 0.8, obsidian, MAT_STONE, None, None, Some(3));
        b.add_floor_flat(-178.0, -168.0, -32.0, -22.0, 0.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, Some(3), MASK_STATIC);
        b.add_solid_wall(-178.8, -178.0, 0.0, 9.0, -32.8, -21.2, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-178.8, -168.0, 0.0, 9.0, -32.8, -32.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-178.8, -168.0, 0.0, 9.0, -22.0, -21.2, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        // Boss Fog Gate #3 into CalderaThrone (Z=-36, X:-146..-134, Y=0.0)
        b.add_doorway_wall_z(-36.4, -172.8, -107.2, -146.0, -134.0, 0.0, 14.0, 6.4, 1.0, obsidian, MAT_STONE, None, Some(3), None);

        // 4 Towering Corner Watchtowers + Central Volcano Citadel Crown Spire (visible from Frostpeak!)
        for &(tx, tz, th) in &[
            (-172.0, 28.0, 32.0),
            (-108.0, 28.0, 32.0),
            (-172.0, -36.0, 38.0),
            (-108.0, -36.0, 38.0),
        ] {
            b.push_mesh(
                build_castle_tower(5.0, th, obsidian),
                Mat4::from_translation(Vec3::new(tx, -8.0, tz)),
                MASK_STATIC,
            );
        }
        // Colossal Central Obsidian Spire rising to Y = +46m with blazing beacon crown!
        b.push_mesh(
            build_castle_tower(7.5, 46.0, obsidian.scale(1.1)),
            Mat4::from_translation(Vec3::new(-140.0, 0.0, -78.0)),
            MASK_STATIC,
        );
        b.static_lights.push(PointLight::new(Vec3::new(-140.0, 28.0, -10.0), caldera_red, 68.0, 2.8));
        b.static_lights.push(PointLight::new(Vec3::new(-140.0, 6.0, 10.0), caldera_red, 42.0, 2.4));
        // Tomb #6 (Caldera Causeway Tomb) inside Castle Outer Gate
        b.add_tomb_collided(Vec3::new(-120.0, -8.0, 22.0), 0.0);

        // ZONE 18: CALDERA THRONE (Boss #3: Ignis, Sovereign of the Caldera) X: -158..-122, Z: -76..-36, Y=0.0
        b.add_floor_flat(-158.0, -122.0, -76.0, -36.0, 0.0, ZoneId::CalderaThrone, obsidian, MAT_METAL, None, None, MASK_STATIC);
        b.add_parapet(-158.8, -158.0, 0.0, -76.8, -36.0, 2.2, obsidian);
        b.add_parapet(-122.0, -121.2, 0.0, -76.8, -36.0, 2.2, obsidian);
        b.add_parapet(-158.8, -121.2, 0.0, -76.8, -76.0, 3.0, obsidian);
        for &(bx, bz) in &[(-152.0, -44.0), (-128.0, -44.0), (-152.0, -68.0), (-128.0, -68.0)] {
            b.add_brazier_collided(Vec3::new(bx, 0.0, bz), true, caldera_red, 26.0, 2.4);
        }

        // =====================================================================
        // ZONE 14: THE ABYSSAL GAOL (Dungeon #9 -- Ultra-Endgame Prison Lv 34-42!)
        // X: -196..-132, Z: +236..+308 (Upper Tier Y=12 -> Stair -> Deep Cells Y=-4)
        // =====================================================================
        b.add_floor_flat(-168.0, -132.0, 236.0, 268.0, 12.0, ZoneId::AbyssalGaol, crypt_stone.scale(0.75), MAT_METAL, None, None, MASK_STATIC);
        b.add_ramp_z(-166.0, -152.0, 268.0, 294.0, 12.0, -4.0, ZoneId::AbyssalGaol, crypt_stone, 5.2, true, None);
        b.add_floor_flat(-196.0, -132.0, 294.0, 308.0, -4.0, ZoneId::AbyssalGaol, crypt_stone.scale(0.65), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-196.0, -168.0, 236.0, 294.0, -4.0, ZoneId::AbyssalGaol, crypt_stone.scale(0.65), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(-196.0, -132.0, 19.0, 20.0, 236.0, 308.0, Rgb::new(26, 26, 34));

        b.add_solid_wall(-196.8, -196.0, -4.0, 19.5, 236.0, 308.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-196.8, -132.0, -4.0, 19.5, 235.2, 236.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-132.0, -131.2, -4.0, 12.0, 236.0, 308.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Secret Cell Wall #4 on North Gaol Wall (Z=308, X:-184..-178 -> OBLIVION BLACK-HOLE CAPE!)
        b.add_doorway_wall_z(308.4, -196.8, -131.2, -184.0, -178.0, -4.0, 10.0, 4.8, 0.8, crypt_stone, MAT_STONE, None, None, Some(4));
        b.add_floor_flat(-188.0, -174.0, 308.0, 318.0, -4.0, ZoneId::AbyssalGaol, Rgb::new(22, 16, 30), MAT_WET_STONE, None, Some(4), MASK_STATIC);
        b.add_solid_wall(-188.8, -188.0, -4.0, 6.0, 308.0, 318.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-174.0, -173.2, -4.0, 6.0, 308.0, 318.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-188.8, -173.2, -4.0, 6.0, 318.0, 318.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-188.0, -174.0, 5.2, 6.2, 308.0, 318.0, Rgb::new(20, 14, 28));

        // Decorative Prison Cell Bars lining the Gaol gallery
        for i in 0..4usize {
            let gz = 244.0 + i as f32 * 12.0;
            b.push_mesh(
                build_prison_bars(4.0, 4.4),
                Mat4::from_translation(Vec3::new(-193.5, -4.0, gz)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
                MASK_STATIC,
            );
        }
        b.add_brazier_collided(Vec3::new(-146.0, 12.0, 250.0), true, Rgb::PALE_FLAME, 18.0, 1.7);
        b.add_brazier_collided(Vec3::new(-180.0, -4.0, 298.0), true, Rgb::new(150, 90, 240), 20.0, 1.9);

        // =====================================================================
        // ZONE 5: GRAND VIADUCT (Open High Approach Lv 16-20)
        // + ZONE 12: SEPULCHER NAVE (Endgame Cathedral Lv 22-28)
        // + ZONE 17: ALTAR OF ASH (Boss #2 Vaelor Lv 28)
        // =====================================================================
        b.add_ramp_z(-36.0, -12.0, 224.0, 252.0, 2.0, 12.0, ZoneId::GrandViaduct, marble.scale(0.86), 1.4, false, None);
        b.add_floor_flat(-36.0, 12.0, 252.0, 268.0, 12.0, ZoneId::GrandViaduct, marble.scale(0.9), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_parapet(-36.8, -36.0, 12.0, 246.0, 268.8, 1.5, marble);
        b.add_parapet(-12.0, 12.8, 12.0, 251.2, 252.0, 1.5, marble);
        // East Viaduct wall with SC #8 Warren Well Gate (Z: 254..262)
        b.add_doorway_wall_x(12.4, 252.0, 268.8, 254.0, 262.0, 12.0, 6.5, 4.8, 0.8, marble, MAT_STONE, Some(8), None, None);
        // Tomb #5 (Viaduct Gate Tomb)
        b.add_tomb_collided(Vec3::new(-12.0, 12.0, 258.0), 0.0);
        b.add_brazier_collided(Vec3::new(-22.0, 12.0, 264.0), true, Rgb::PALE_FLAME, 18.0, 1.9);
        b.add_brazier_collided(Vec3::new(-2.0, 12.0, 264.0), true, Rgb::PALE_FLAME, 18.0, 1.9);

        // ZONE 12: SEPULCHER NAVE (X: -36..+12, Z: +268..+316, Y: 12 -> 16)
        b.add_doorway_wall_z(268.4, -36.8, 12.8, -20.0, -4.0, 12.0, 16.0, 7.5, 0.8, marble, MAT_STONE, None, None, None);
        b.add_floor_flat(-36.0, 12.0, 268.0, 294.0, 12.0, ZoneId::SepulcherNave, marble.scale(0.85), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ramp_z(-24.0, 0.0, 294.0, 306.0, 12.0, 16.0, ZoneId::SepulcherNave, marble, 1.4, false, None);
        b.add_floor_flat(-36.0, 12.0, 306.0, 316.0, 16.0, ZoneId::SepulcherNave, marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(-36.8, 12.8, 27.2, 28.4, 268.0, 316.0, marble.scale(0.65));

        // West Nave Wall with Destroyable Apse Wall #5 (Z: 280..286 -> RADIANT LIGHT CAPE!)
        b.add_doorway_wall_x(-36.4, 268.0, 316.8, 280.0, 286.0, 12.0, 16.0, 5.0, 0.8, marble, MAT_STONE, None, None, Some(5));
        b.add_floor_flat(-46.0, -36.0, 278.0, 288.0, 12.0, ZoneId::SepulcherNave, marble, MAT_WET_STONE, None, Some(5), MASK_STATIC);
        b.add_solid_wall(-46.8, -46.0, 12.0, 20.0, 277.2, 288.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-46.8, -36.0, 12.0, 20.0, 277.2, 278.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-46.8, -36.0, 12.0, 20.0, 288.0, 288.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-46.0, -36.0, 19.2, 20.2, 278.0, 288.0, marble.scale(0.7));

        // East Nave Wall with SC #3 Grand Mountain Cage Lift back to Pantheon!
        b.add_doorway_wall_x(12.4, 268.0, 316.8, 274.0, 280.0, 12.0, 16.0, 5.5, 0.8, marble, MAT_STONE, Some(3), None, None);
        b.add_floor_flat(12.0, 18.0, 274.0, 280.0, 12.0, ZoneId::SepulcherNave, marble, MAT_METAL, Some(3), None, MASK_STATIC);
        b.add_solid_wall(18.0, 18.8, 12.0, 20.0, 273.2, 280.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(12.0, 18.8, 12.0, 20.0, 273.2, 274.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(12.0, 18.8, 12.0, 20.0, 280.0, 280.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(15.0, 12.0, 277.0)), MASK_STATIC);

        b.add_doorway_wall_z(316.4, -36.8, 12.8, -18.0, -6.0, 16.0, 12.0, 6.2, 0.8, marble, MAT_STONE, None, Some(2), None);
        for &(cx, cz) in &[(-26.0, 276.0), (2.0, 276.0), (-26.0, 288.0), (2.0, 288.0)] {
            b.add_pantheon_column_collided(Vec3::new(cx, 12.0, cz), 0.9, 15.0, marble);
        }

        // ZONE 17: ALTAR OF ASH (Boss #2 Vaelor) X: -30..+6, Z: +316..+356, Y=16.0
        b.add_floor_flat(-30.0, 6.0, 316.0, 356.0, 16.0, ZoneId::AltarOfAsh, marble.scale(0.82), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_parapet(-30.8, -30.0, 16.0, 316.0, 356.8, 1.8, marble);
        b.add_parapet(6.0, 6.8, 16.0, 316.0, 356.8, 1.8, marble);
        b.add_parapet(-30.8, 6.8, 16.0, 356.0, 356.8, 2.4, marble);
        for &(bx, bz) in &[(-24.0, 326.0), (0.0, 326.0), (-24.0, 346.0), (0.0, 346.0)] {
            b.add_brazier_collided(Vec3::new(bx, 16.0, bz), true, Rgb::PALE_FLAME, 22.0, 2.1);
        }

        // =====================================================================
        // 8 IRON SPIKE TOMBS
        // =====================================================================
        let tombs = vec![
            SpikeTombPoint {
                index: 0,
                name: "Pantheon Reflecting Tomb",
                zone: ZoneId::AshenSanctuary,
                pos: Vec3::new(0.0, 28.35, -3.5),
                yaw: 0.0,
                stand_pos: Vec3::new(0.0, 28.35, -0.8),
            },
            SpikeTombPoint {
                index: 1,
                name: "Frostpeak Watch Tomb",
                zone: ZoneId::FrostpeakOverlook,
                pos: Vec3::new(-8.0, 28.0, 96.0),
                yaw: 0.0,
                stand_pos: Vec3::new(-8.0, 28.0, 98.8),
            },
            SpikeTombPoint {
                index: 2,
                name: "Sunken Basin Island Tomb",
                zone: ZoneId::SunkenBasin,
                pos: Vec3::new(-102.0, 2.35, 194.0),
                yaw: std::f32::consts::FRAC_PI_2,
                stand_pos: Vec3::new(-99.2, 2.35, 194.0),
            },
            SpikeTombPoint {
                index: 3,
                name: "Belfry Rampart Tomb",
                zone: ZoneId::RustCloister,
                pos: Vec3::new(-98.0, 16.0, 276.0),
                yaw: 0.0,
                stand_pos: Vec3::new(-98.0, 16.0, 278.8),
            },
            SpikeTombPoint {
                index: 4,
                name: "Frostfang Rim Tomb",
                zone: ZoneId::FrostfangAbyss,
                pos: Vec3::new(82.0, 24.0, 102.0),
                yaw: std::f32::consts::FRAC_PI_2,
                stand_pos: Vec3::new(84.8, 24.0, 102.0),
            },
            SpikeTombPoint {
                index: 5,
                name: "Viaduct Gate Tomb",
                zone: ZoneId::GrandViaduct,
                pos: Vec3::new(-12.0, 12.0, 258.0),
                yaw: 0.0,
                stand_pos: Vec3::new(-12.0, 12.0, 260.8),
            },
            SpikeTombPoint {
                index: 6,
                name: "Caldera Causeway Tomb",
                zone: ZoneId::CalderaCastle,
                pos: Vec3::new(-120.0, -8.0, 22.0),
                yaw: 0.0,
                stand_pos: Vec3::new(-120.0, -8.0, 19.2),
            },
            SpikeTombPoint {
                index: 7,
                name: "Drowned Archive Tomb",
                zone: ZoneId::SunkenVaults,
                pos: Vec3::new(114.0, 12.0, 182.0),
                yaw: 0.0,
                stand_pos: Vec3::new(114.0, 12.0, 184.8),
            },
        ];
        debug_assert_eq!(tombs.len(), TOMB_COUNT);

        // =====================================================================
        // 9 DS1-STYLE PROGRESSIVE SHORTCUTS
        // =====================================================================
        let shortcuts = vec![
            ShortcutPoint {
                index: 0,
                name: "Catacombs Mountain Gate",
                zone: ZoneId::WeepingCatacombs,
                unlock_pos: Vec3::new(27.0, 27.6, 118.2),
                locked_side_pos: Some(Vec3::new(27.0, 28.0, 114.5)),
                locked_side_zone: Some(ZoneId::FrostpeakOverlook),
                gate_pos: Vec3::new(27.0, 28.0, 116.4),
                gate_yaw: 0.0,
                unlock_message: "Catacombs Mountain Gate unlatched - Frostpeak Summit linked!",
                lift_endpoints: None,
            },
            ShortcutPoint {
                index: 1,
                name: "Catacombs Sluice Portcullis",
                zone: ZoneId::WeepingCatacombs,
                unlock_pos: Vec3::new(46.2, 2.0, 220.0),
                locked_side_pos: Some(Vec3::new(41.5, 2.0, 220.0)),
                locked_side_zone: Some(ZoneId::SunkenBasin),
                gate_pos: Vec3::new(43.6, 2.0, 220.0),
                gate_yaw: std::f32::consts::FRAC_PI_2,
                unlock_message: "Sluice Portcullis raised - subterranean culvert to Sunken Basin open!",
                lift_endpoints: None,
            },
            ShortcutPoint {
                index: 2,
                name: "Great Iron Drawbridge",
                zone: ZoneId::RustCloister,
                unlock_pos: Vec3::new(-56.0, 12.0, 232.0),
                locked_side_pos: Some(Vec3::new(-56.0, 12.0, 212.2)),
                locked_side_zone: Some(ZoneId::WindsweptGraveyard),
                gate_pos: Vec3::new(-56.0, 12.0, 230.0),
                gate_yaw: 0.0,
                unlock_message: "Great Iron Drawbridge lowered across the chasm to Windswept Graveyard!",
                lift_endpoints: None,
            },
            ShortcutPoint {
                index: 3,
                name: "Grand Mountain Cage Lift",
                zone: ZoneId::SepulcherNave,
                unlock_pos: Vec3::new(10.0, 12.0, 277.0),
                locked_side_pos: Some(Vec3::new(-21.2, 28.0, 0.0)),
                locked_side_zone: Some(ZoneId::AshenSanctuary),
                gate_pos: Vec3::new(12.4, 12.0, 277.0),
                gate_yaw: std::f32::consts::FRAC_PI_2,
                unlock_message: "Grand Mountain Cage Lift unlocked - 1-hop return to Pantheon!",
                lift_endpoints: Some((
                    Vec3::new(15.0, 12.0, 277.0),
                    ZoneId::SepulcherNave,
                    Vec3::new(-25.5, 28.0, 0.0),
                    ZoneId::AshenSanctuary,
                )),
            },
            ShortcutPoint {
                index: 4,
                name: "Cloister Aqueduct Gate",
                zone: ZoneId::RustCloister,
                unlock_pos: Vec3::new(-71.0, 3.0, 228.0),
                locked_side_pos: Some(Vec3::new(-71.0, 2.0, 224.2)),
                locked_side_zone: Some(ZoneId::SunkenBasin),
                gate_pos: Vec3::new(-71.0, 2.0, 226.4),
                gate_yaw: 0.0,
                unlock_message: "Cloister Aqueduct Gate opened back to Sunken Basin!",
                lift_endpoints: None,
            },
            ShortcutPoint {
                index: 5,
                name: "Glacial Vault Gate",
                zone: ZoneId::FrostfangAbyss,
                unlock_pos: Vec3::new(76.0, 12.0, 154.0),
                locked_side_pos: Some(Vec3::new(76.0, 12.0, 158.0)),
                locked_side_zone: Some(ZoneId::WeepingCatacombs),
                gate_pos: Vec3::new(76.0, 12.0, 155.6),
                gate_yaw: 0.0,
                unlock_message: "Glacial Vault Gate unsealed - Frostfang Abyss linked to Weeping Catacombs!",
                lift_endpoints: None,
            },
            ShortcutPoint {
                index: 6,
                name: "Basalt Mine Cage Lift",
                zone: ZoneId::CinderTrench,
                unlock_pos: Vec3::new(-86.0, -12.0, 100.0),
                locked_side_pos: Some(Vec3::new(-30.0, 28.0, 100.0)),
                locked_side_zone: Some(ZoneId::FrostpeakOverlook),
                gate_pos: Vec3::new(-83.6, -12.0, 100.0),
                gate_yaw: std::f32::consts::FRAC_PI_2,
                unlock_message: "Basalt Mine Cage Lift active - direct shaft to Frostpeak Summit!",
                lift_endpoints: Some((
                    Vec3::new(-80.0, -12.0, 100.0),
                    ZoneId::CinderTrench,
                    Vec3::new(-36.0, 28.0, 100.0),
                    ZoneId::FrostpeakOverlook,
                )),
            },
            ShortcutPoint {
                index: 7,
                name: "Volcano Citadel Inner Gate",
                zone: ZoneId::CalderaCastle,
                unlock_pos: Vec3::new(-118.0, -8.0, -6.0),
                locked_side_pos: Some(Vec3::new(-118.0, -8.0, -2.0)),
                locked_side_zone: Some(ZoneId::CalderaCastle),
                gate_pos: Vec3::new(-118.0, -8.0, -4.0),
                gate_yaw: 0.0,
                unlock_message: "Volcano Citadel Inner Gate unbarred - direct route to Keep!",
                lift_endpoints: None,
            },
            ShortcutPoint {
                index: 8,
                name: "Warren Well Gate",
                zone: ZoneId::BlightedHollow,
                unlock_pos: Vec3::new(14.5, 10.8, 258.0),
                locked_side_pos: Some(Vec3::new(10.2, 12.0, 258.0)),
                locked_side_zone: Some(ZoneId::GrandViaduct),
                gate_pos: Vec3::new(12.4, 12.0, 258.0),
                gate_yaw: std::f32::consts::FRAC_PI_2,
                unlock_message: "Warren Well Gate unbolted - Blighted Warrens linked to Grand Viaduct!",
                lift_endpoints: None,
            },
        ];
        debug_assert_eq!(shortcuts.len(), SHORTCUT_COUNT);

        // =====================================================================
        // 4 BOSS FOG GATES (Syrith, Malakor, Vaelor, Ignis of the Volcano Castle)
        // =====================================================================
        let fog_gates = vec![
            FogGatePoint {
                boss_idx: 0,
                name: "Crypt Sanctum Fog Gate",
                outside_zone: ZoneId::WeepingCatacombs,
                arena_zone: ZoneId::CryptSanctum,
                pos: Vec3::new(78.0, 2.0, 222.4),
                enter_pos: Vec3::new(78.0, 2.0, 227.5),
            },
            FogGatePoint {
                boss_idx: 1,
                name: "Ossuary Span Fog Gate",
                outside_zone: ZoneId::RustCloister,
                arena_zone: ZoneId::OssuarySpan,
                pos: Vec3::new(-98.0, 16.0, 286.2),
                enter_pos: Vec3::new(-98.0, 16.0, 291.5),
            },
            FogGatePoint {
                boss_idx: 2,
                name: "Altar of Ash Fog Gate",
                outside_zone: ZoneId::SepulcherNave,
                arena_zone: ZoneId::AltarOfAsh,
                pos: Vec3::new(-12.0, 16.0, 314.2),
                enter_pos: Vec3::new(-12.0, 16.0, 319.5),
            },
            FogGatePoint {
                boss_idx: 3,
                name: "Caldera Throne Fog Gate",
                outside_zone: ZoneId::CalderaCastle,
                arena_zone: ZoneId::CalderaThrone,
                pos: Vec3::new(-140.0, 0.0, -34.2),
                enter_pos: Vec3::new(-140.0, 0.0, -39.5),
            },
        ];
        debug_assert_eq!(fog_gates.len(), BOSS_COUNT);

        // =====================================================================
        // 6 DESTROYABLE / ILLUSORY WALLS
        // =====================================================================
        let destroyable_walls = vec![
            DestroyableWallPoint {
                index: 0,
                zone: ZoneId::WeepingCatacombs,
                center: Vec3::new(96.4, 14.0, 165.0),
                radius: 3.4,
                hint: "Fractured Crypt Masonry",
            },
            DestroyableWallPoint {
                index: 1,
                zone: ZoneId::BlightedHollow,
                center: Vec3::new(35.0, 6.0, 268.4),
                radius: 3.4,
                hint: "Root-Cracked Stone Wall",
            },
            DestroyableWallPoint {
                index: 2,
                zone: ZoneId::SunkenVaults,
                center: Vec3::new(164.4, 4.0, 207.0),
                radius: 3.4,
                hint: "False Archive Bookshelf",
            },
            DestroyableWallPoint {
                index: 3,
                zone: ZoneId::CalderaCastle,
                center: Vec3::new(-168.4, 2.0, -27.0),
                radius: 3.4,
                hint: "Cracked Obsidian Vault Wall",
            },
            DestroyableWallPoint {
                index: 4,
                zone: ZoneId::AbyssalGaol,
                center: Vec3::new(-181.0, -2.0, 308.4),
                radius: 3.4,
                hint: "Hollow Prison Cell Wall",
            },
            DestroyableWallPoint {
                index: 5,
                zone: ZoneId::SepulcherNave,
                center: Vec3::new(-36.4, 14.0, 283.0),
                radius: 3.4,
                hint: "Illusory Cathedral Apse",
            },
        ];

        // =====================================================================
        // MOVING DUNGEON PLATFORMS & TRAPS (Driven live in Commit #5!)
        // =====================================================================
        let moving_platforms = vec![
            MovingPlatform {
                id: 0,
                zone: ZoneId::RustCloister,
                pos_a: Vec3::new(-118.0, 12.2, 264.0),
                pos_b: Vec3::new(-118.0, 16.0, 264.0),
                half_extents: Vec3::new(3.0, 0.35, 3.0),
                speed: 0.85,
                phase_offset: 0.0,
                color: rust_iron,
            },
            MovingPlatform {
                id: 1,
                zone: ZoneId::FrostfangAbyss,
                pos_a: Vec3::new(112.0, 12.2, 134.0),
                pos_b: Vec3::new(128.0, 12.2, 134.0),
                half_extents: Vec3::new(3.2, 0.35, 3.2),
                speed: 0.9,
                phase_offset: 1.1,
                color: glacial_ice,
            },
            MovingPlatform {
                id: 2,
                zone: ZoneId::CalderaCastle,
                pos_a: Vec3::new(-156.0, -7.8, 12.0),
                pos_b: Vec3::new(-156.0, 0.0, -14.0),
                half_extents: Vec3::new(3.4, 0.4, 3.4),
                speed: 0.75,
                phase_offset: 2.0,
                color: obsidian,
            },
            MovingPlatform {
                id: 3,
                zone: ZoneId::AbyssalGaol,
                pos_a: Vec3::new(-182.0, -3.8, 266.0),
                pos_b: Vec3::new(-182.0, 12.0, 266.0),
                half_extents: Vec3::new(3.2, 0.4, 3.2),
                speed: 0.7,
                phase_offset: 0.5,
                color: crypt_stone,
            },
        ];

        let traps = vec![
            DungeonTrap { id: 0, kind: TrapKind::FloorSpikes, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(66.0, 12.0, 178.0), radius: 1.5, period: 3.4, phase_offset: 0.0, damage: 28.0, axis_z: false },
            DungeonTrap { id: 1, kind: TrapKind::FloorSpikes, zone: ZoneId::BlightedHollow, pos: Vec3::new(34.0, 4.0, 240.0), radius: 1.6, period: 3.0, phase_offset: 0.8, damage: 34.0, axis_z: false },
            DungeonTrap { id: 2, kind: TrapKind::PendulumBlade, zone: ZoneId::RustCloister, pos: Vec3::new(-98.0, 12.0, 250.0), radius: 2.2, period: 2.8, phase_offset: 0.0, damage: 46.0, axis_z: false },
            DungeonTrap { id: 3, kind: TrapKind::LavaJet, zone: ZoneId::CinderTrench, pos: Vec3::new(-116.0, -12.0, 92.0), radius: 2.4, period: 3.6, phase_offset: 1.2, damage: 64.0, axis_z: false },
            DungeonTrap { id: 4, kind: TrapKind::PendulumBlade, zone: ZoneId::CalderaCastle, pos: Vec3::new(-140.0, 0.0, -26.0), radius: 2.4, period: 2.5, phase_offset: 0.4, damage: 74.0, axis_z: false },
            DungeonTrap { id: 5, kind: TrapKind::LavaJet, zone: ZoneId::CalderaCastle, pos: Vec3::new(-136.0, -8.0, 10.0), radius: 2.4, period: 3.2, phase_offset: 1.8, damage: 70.0, axis_z: false },
            DungeonTrap { id: 6, kind: TrapKind::PendulumBlade, zone: ZoneId::AbyssalGaol, pos: Vec3::new(-158.0, -4.0, 300.0), radius: 2.4, period: 2.4, phase_offset: 0.9, damage: 84.0, axis_z: false },
            DungeonTrap { id: 7, kind: TrapKind::DartSlit, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(72.0, 2.0, 218.0), radius: 1.8, period: 3.8, phase_offset: 1.4, damage: 30.0, axis_z: false },
        ];

        // =====================================================================
        // WORLD PICKUPS (All Base Weapons, 5 Discoverable Armor Sets, Shards & Items)
        // =====================================================================
        let pickups = vec![
            WorldPickup { id: 0, code_name: "Pickup_Graveyard_01", label: "Black Iron Shards x3 + Lumen Flashbang x2", zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(-8.0, 12.0, 184.0), reward: PickupReward::ShardsAndFlashbang { shards: 3, flashbangs: 2 } },
            WorldPickup { id: 1, code_name: "Pickup_WatchersSword", label: "Watcher's Sword", zone: ZoneId::FrostpeakOverlook, pos: Vec3::new(14.0, 28.0, 104.0), reward: PickupReward::Weapon(WeaponId::WatchersSword) },
            WorldPickup { id: 2, code_name: "Pickup_BloodlettingDirk", label: "Bloodletting Dirk", zone: ZoneId::BlightedHollow, pos: Vec3::new(42.0, 4.0, 250.0), reward: PickupReward::Weapon(WeaponId::BloodlettingDirk) },
            WorldPickup { id: 3, code_name: "Pickup_CryptSpear", label: "Crypt Spear", zone: ZoneId::WeepingCatacombs, pos: Vec3::new(82.0, 12.0, 178.0), reward: PickupReward::Weapon(WeaponId::CryptSpear) },
            WorldPickup { id: 4, code_name: "Pickup_AshCleaver", label: "Ash Cleaver", zone: ZoneId::SunkenBasin, pos: Vec3::new(-120.0, 2.0, 188.0), reward: PickupReward::Weapon(WeaponId::AshCleaver) },
            WorldPickup { id: 5, code_name: "Pickup_BoneCrossbow", label: "Bone Crossbow", zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(26.0, 12.0, 188.0), reward: PickupReward::Weapon(WeaponId::BoneCrossbow) },
            WorldPickup { id: 6, code_name: "Pickup_OssuaryMaul", label: "Ossuary Maul", zone: ZoneId::RustCloister, pos: Vec3::new(-118.0, 12.0, 250.0), reward: PickupReward::Weapon(WeaponId::OssuaryMaul) },
            WorldPickup { id: 7, code_name: "Pickup_ExecutionersFangs", label: "Executioner's Fangs", zone: ZoneId::FrostfangAbyss, pos: Vec3::new(134.0, 12.0, 144.0), reward: PickupReward::Weapon(WeaponId::ExecutionersFangs) },
            WorldPickup { id: 8, code_name: "Pickup_PenitentsScythe", label: "Penitent's Scythe", zone: ZoneId::CinderTrench, pos: Vec3::new(-136.0, -12.0, 96.0), reward: PickupReward::Weapon(WeaponId::PenitentsScythe) },
            WorldPickup { id: 9, code_name: "Pickup_CursedCenser", label: "Cursed Censer", zone: ZoneId::SunkenVaults, pos: Vec3::new(134.0, 2.0, 212.0), reward: PickupReward::Weapon(WeaponId::CursedCenser) },
            WorldPickup { id: 10, code_name: "Pickup_SepulcherBreaker", label: "Sepulcher Breaker", zone: ZoneId::SepulcherNave, pos: Vec3::new(-24.0, 12.0, 282.0), reward: PickupReward::Weapon(WeaponId::SepulcherBreaker) },
            WorldPickup { id: 11, code_name: "Pickup_Catacombs_Flashbang", label: "Lumen Flashbang x2", zone: ZoneId::WeepingCatacombs, pos: Vec3::new(60.0, 2.0, 218.0), reward: PickupReward::Item(ItemId::LumenFlashbang, 2) },
            WorldPickup { id: 12, code_name: "Pickup_Basin_Shards", label: "Black Iron Shards x5 + Flashbang", zone: ZoneId::SunkenBasin, pos: Vec3::new(-84.0, 2.0, 216.0), reward: PickupReward::ShardsAndFlashbang { shards: 5, flashbangs: 1 } },
            // 5 Discoverable World Armor Sets (Starter starts ONLY with TatteredShroud!)
            WorldPickup { id: 13, code_name: "Pickup_Armor_AshenKnightPlate", label: "Ashen Knight Plate", zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(-32.0, 12.0, 192.0), reward: PickupReward::Armor(ArmorId::AshenKnightPlate) },
            WorldPickup { id: 14, code_name: "Pickup_Armor_WeepingCryptRobes", label: "Weeping Crypt Robes", zone: ZoneId::WeepingCatacombs, pos: Vec3::new(84.0, 2.0, 216.0), reward: PickupReward::Armor(ArmorId::WeepingCryptRobes) },
            WorldPickup { id: 15, code_name: "Pickup_Armor_RustedSentinelMail", label: "Rusted Sentinel Mail", zone: ZoneId::FrostfangAbyss, pos: Vec3::new(92.0, 12.0, 146.0), reward: PickupReward::Armor(ArmorId::RustedSentinelMail) },
            WorldPickup { id: 16, code_name: "Pickup_Armor_BlackIronJuggernaut", label: "Black Iron Juggernaut", zone: ZoneId::RustCloister, pos: Vec3::new(-84.0, 16.0, 278.0), reward: PickupReward::Armor(ArmorId::BlackIronJuggernaut) },
            WorldPickup { id: 17, code_name: "Pickup_Armor_SepulcherLordRegalia", label: "Sepulcher Lord Regalia", zone: ZoneId::CalderaCastle, pos: Vec3::new(-146.0, 0.0, -28.0), reward: PickupReward::Armor(ArmorId::SepulcherLordRegalia) },
        ];
        for p in &pickups {
            b.push_mesh(
                build_loot_pedestal(false),
                Mat4::from_translation(p.pos),
                MASK_STATIC,
            );
        }

        Self {
            surfaces: b.surfaces,
            walls: b.walls,
            water_zones: b.water_zones,
            tombs,
            shortcuts,
            fog_gates,
            pickups,
            chests: crate::game::loot::build_world_chests(),
            chest_open_t: vec![0.0; crate::game::loot::CHEST_COUNT],
            npcs: crate::game::npcs::build_world_npcs(),
            destroyable_walls,
            moving_platforms,
            traps,
            static_chunks: b.static_chunks,
            static_rt_tris: b.static_rt_tris,
            static_lights: b.static_lights,
            tomb_lid_close: [0.0; TOMB_COUNT],
            drawbridge_mesh_bounds: b.drawbridge_mesh_bounds,
        }
    }

    pub fn tick_animations(&mut self, _dt: f32, _unlocked_shortcuts: &[bool]) {}

    /// Collects static world torches, braziers, tomb flames, and caldera glows with smooth ~15Hz flicker.
    pub fn collect_lights(&self, time: f32, out: &mut Vec<PointLight>) {
        let qt = (time * 15.0).floor() / 15.0;
        for (i, l) in self.static_lights.iter().enumerate() {
            let mut pl = *l;
            let flick = 0.94 + 0.06 * ((qt * 6.5 + i as f32 * 1.7).sin());
            pl.intensity *= flick;
            out.push(pl);
        }
    }

    /// Emits dynamic ray-traced colored lights for erupting Lava Jets, Frost Geysers, and Poison Vents.
    pub fn collect_trap_lights(&self, time: f32, cam_pos: Vec3, out: &mut Vec<PointLight>) {
        for tr in &self.traps {
            if (tr.pos - cam_pos).length_squared() > 64.0 * 64.0 {
                continue;
            }
            let cycle = ((time + tr.phase_offset) / tr.period).fract();
            match tr.kind {
                TrapKind::LavaJet if cycle < 0.34 => {
                    out.push(PointLight::new(
                        tr.pos + Vec3::new(0.0, 1.8, 0.0),
                        Rgb::new(255, 110, 32),
                        16.0,
                        2.1,
                    ));
                }
                TrapKind::FrostGeyser if cycle < 0.36 => {
                    out.push(PointLight::new(
                        tr.pos + Vec3::new(0.0, 1.8, 0.0),
                        Rgb::new(135, 215, 255),
                        14.0,
                        1.85,
                    ));
                }
                TrapKind::PoisonVent if cycle < 0.52 => {
                    out.push(PointLight::new(
                        tr.pos + Vec3::new(0.0, 1.2, 0.0),
                        Rgb::new(82, 210, 74),
                        10.0,
                        1.35,
                    ));
                }
                _ => {}
            }
        }
    }

    pub fn submit_static_to_renderer(&self, renderer: &mut Renderer3D, active_mask: u32) {
        for chunk in &self.static_chunks {
            if (chunk.mask & active_mask) == 0 {
                continue;
            }
            renderer.submit_triangles(&chunk.tris);
        }
    }

    pub fn submit_dynamic_world(
        &self,
        renderer: &mut Renderer3D,
        rt_scene: &mut RtScene,
        collected_pickups: &[u32],
        cam_pos: Vec3,
        submit_cpu_raster: bool,
        time: f32,
    ) {
        // 1. Animated Iron Spike Tomb lids
        for tomb in &self.tombs {
            if (tomb.pos - cam_pos).length_squared() > 78.0 * 78.0 {
                continue;
            }
            let close_t = self.tomb_lid_close[tomb.index];
            let lid = build_spike_tomb_lid(close_t);
            let mat = Mat4::from_translation(tomb.pos) * Mat4::from_rotation_y(tomb.yaw);
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&lid, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&lid, mat, None, 0.0);
        }

        // 2. Uncollected pickup glowing loot orbs
        for p in &self.pickups {
            if collected_pickups.contains(&p.id) {
                continue;
            }
            if (p.pos - cam_pos).length_squared() > 68.0 * 68.0 {
                continue;
            }
            let col = match p.reward {
                PickupReward::Weapon(_) => Rgb::GOLD,
                PickupReward::Armor(_) => Rgb::new(175, 130, 245),
                _ => Rgb::PALE_FLAME,
            };
            let orb = build_loot_drop_orb(col, time * 2.8 + p.id as f32);
            let mat = Mat4::from_translation(p.pos + Vec3::new(0.0, 0.45, 0.0));
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&orb, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&orb, mat, None, 0.0);
        }

        // 3. Moving dungeon platforms (dynamic BVH -> real moving RT shadows & reflections!)
        for mp in &self.moving_platforms {
            let ppos = mp.pos_at(time);
            if (ppos - cam_pos).length_squared() > 82.0 * 82.0 {
                continue;
            }
            let mesh = build_moving_platform(
                mp.half_extents.x * 2.0,
                mp.half_extents.z * 2.0,
                mp.half_extents.y * 2.0,
                mp.color,
            );
            let mat = Mat4::from_translation(ppos);
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&mesh, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&mesh, mat, None, 0.0);
        }

        // 4. Animated dungeon traps (all 8 trap types with telegraphs & real-time RT shadows!)
        for tr in &self.traps {
            if (tr.pos - cam_pos).length_squared() > 74.0 * 74.0 {
                continue;
            }
            let cycle = ((time + tr.phase_offset) / tr.period).fract();
            let rot = if tr.axis_z {
                Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
            } else {
                Mat4::IDENTITY
            };
            let (mesh, mat) = match tr.kind {
                TrapKind::FloorSpikes => {
                    let ext = if cycle >= 0.06 && cycle < 0.14 {
                        // Telegraph warning: razor tips glint just above grate
                        0.18
                    } else if cycle >= 0.14 && cycle <= 0.54 {
                        1.0
                    } else if cycle > 0.54 && cycle < 0.68 {
                        1.0 - ((cycle - 0.54) / 0.14)
                    } else {
                        0.0
                    };
                    (build_spike_trap(ext), Mat4::from_translation(tr.pos))
                }
                TrapKind::PendulumBlade => {
                    let swing = (cycle * std::f32::consts::TAU).sin() * 0.92;
                    (
                        build_pendulum_blade(6.8, swing),
                        Mat4::from_translation(tr.pos + Vec3::new(0.0, 0.9, 0.0)) * rot,
                    )
                }
                TrapKind::CrushingBlock => {
                    let drop_t = if cycle < 0.18 {
                        // Shudder telegraph at top
                        (cycle * 40.0).sin().abs() * 0.08
                    } else if cycle < 0.25 {
                        // Fast slam down
                        ((cycle - 0.18) / 0.07).clamp(0.0, 1.0)
                    } else if cycle < 0.48 {
                        1.0
                    } else {
                        // Slow winch raise back up
                        (1.0 - (cycle - 0.48) / 0.52).clamp(0.0, 1.0)
                    };
                    (
                        build_crushing_block(drop_t, tr.radius.clamp(1.2, 2.8)),
                        Mat4::from_translation(tr.pos),
                    )
                }
                TrapKind::SawbladeTrack => {
                    let half_span = (tr.radius * 2.2).clamp(2.6, 7.5);
                    let slide = (cycle * std::f32::consts::TAU).sin() * half_span;
                    let spin = time * 14.0;
                    (
                        build_sawblade_trap(slide, spin, half_span * 2.1),
                        Mat4::from_translation(tr.pos) * rot,
                    )
                }
                TrapKind::LavaJet => {
                    let erupt = if cycle < 0.34 {
                        (1.0 - (cycle / 0.34 - 0.45).abs() * 0.6).clamp(0.55, 1.0)
                    } else if cycle > 0.84 {
                        // Pre-eruption glow telegraph
                        0.15
                    } else {
                        0.0
                    };
                    (build_lava_jet_trap(erupt), Mat4::from_translation(tr.pos))
                }
                TrapKind::FrostGeyser => {
                    let erupt = if cycle < 0.36 {
                        0.95
                    } else if cycle > 0.85 {
                        0.16
                    } else {
                        0.0
                    };
                    (build_frost_geyser_trap(erupt), Mat4::from_translation(tr.pos))
                }
                TrapKind::PoisonVent => {
                    let erupt = if cycle < 0.52 {
                        0.7 + 0.3 * (time * 5.0).sin().abs()
                    } else {
                        0.12
                    };
                    (build_poison_vent_trap(erupt), Mat4::from_translation(tr.pos))
                }
                TrapKind::DartSlit => {
                    let depressed = cycle < 0.16;
                    (build_pressure_plate(depressed), Mat4::from_translation(tr.pos))
                }
            };
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&mesh, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&mesh, mat, None, 0.0);
        }
        // 5. Physical 3D Treasure Chests (22 across all 19 zones with animated opening lids!)
        for ch in &self.chests {
            if (ch.pos - cam_pos).length_squared() > 75.0 * 75.0 {
                continue;
            }
            let open_t = self.chest_open_t.get(ch.id).copied().unwrap_or(0.0);
            let rare_gold = matches!(
                ch.rarity,
                crate::game::loot::LootRarity::Rare | crate::game::loot::LootRarity::UltraRare
            );
            let mesh = build_treasure_chest(open_t, rare_gold);
            let mat = Mat4::from_translation(ch.pos) * Mat4::from_rotation_y(ch.yaw);
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&mesh, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&mesh, mat, None, 0.0);
        }

        // 6. Physical 3D Friendly NPCs (Veyra, Doran, Selen, Kael, Marrow!)
        for npc in &self.npcs {
            if (npc.pos - cam_pos).length_squared() > 78.0 * 78.0 {
                continue;
            }
            let mesh = build_npc_mesh(npc.cloak_color, npc.role_style, time + npc.id as f32);
            let mat = Mat4::from_translation(npc.pos) * Mat4::from_rotation_y(npc.yaw);
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&mesh, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&mesh, mat, None, 0.0);
        }
    }

    pub fn build_rt_scene(&self) -> RtScene {
        RtScene::build_static(&self.static_rt_tris)
    }

    pub fn compute_rt_mask(unlocked_shortcuts: &[bool], defeated_bosses: &[bool]) -> u32 {
        Self::compute_rt_mask_full(unlocked_shortcuts, defeated_bosses, &[])
    }

    pub fn compute_rt_mask_full(
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> u32 {
        let mut mask = MASK_STATIC;
        for i in 0..SHORTCUT_COUNT {
            let unlocked = unlocked_shortcuts.get(i).copied().unwrap_or(false);
            if !unlocked {
                mask |= MASK_SHORTCUT_LOCKED_BASE << i;
            } else if i == 2 {
                mask |= MASK_SHORTCUT_OPEN_2;
            }
        }
        for i in 0..BOSS_COUNT {
            let defeated = defeated_bosses.get(i).copied().unwrap_or(false);
            if !defeated {
                mask |= MASK_FOG_GATE_BASE << i;
            }
        }
        for i in 0..DESTROYABLE_WALL_COUNT {
            let broken = destroyed_walls.get(i).copied().unwrap_or(false);
            if !broken {
                mask |= MASK_DESTROY_WALL_BASE << i;
            }
        }
        mask
    }

    #[inline]
    pub fn water_height_at(&self, pos: Vec3) -> Option<f32> {
        for wz in &self.water_zones {
            if wz.contains(pos) {
                return Some(wz.surface_y);
            }
        }
        None
    }

    pub fn submit_visible_static(
        &self,
        renderer: &mut Renderer3D,
        cam_pos: Vec3,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) {
        let active_mask =
            Self::compute_rt_mask_full(unlocked_shortcuts, defeated_bosses, destroyed_walls);
        let max_dist = 275.0f32;
        for chunk in &self.static_chunks {
            if (chunk.mask & active_mask) == 0 {
                continue;
            }
            let dist = (chunk.center - cam_pos).length();
            if dist - chunk.radius > max_dist {
                continue;
            }
            renderer.submit_triangles(&chunk.tris);
        }
    }

    /// Samples walkable ground height & zone at `(x, z)` with strict vertical step continuity
    /// (`up <= 0.65m`, `down <= 1.25m`, or nearest fallback when falling/jumping).
    pub fn sample_ground(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        unlocked_shortcuts: &[bool],
    ) -> Option<(f32, ZoneId)> {
        self.sample_ground_full(x, cur_y, z, unlocked_shortcuts, &[])
    }

    pub fn sample_ground_full(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
    ) -> Option<(f32, ZoneId)> {
        let mut best: Option<(f32, ZoneId, f32)> = None;
        for s in &self.surfaces {
            if let Some(sc) = s.requires_shortcut {
                if !unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(dw) = s.requires_destroy_wall {
                if !destroyed_walls.get(dw).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(y) = s.height_at(x, z) {
                let dy = y - cur_y;
                // Strict step-up limit prevents snapping up onto high walls or ceilings
                if dy > 0.72 || dy < -2.6 {
                    continue;
                }
                let score = dy.abs();
                if best.map_or(true, |b| score < b.2) {
                    best = Some((y, s.zone, score));
                }
            }
        }
        best.map(|(y, z, _)| (y, z))
    }

    /// Resolves Y-aware 4-iteration circle-vs-AABB pushout against active solid walls.
    fn resolve_walls_4pass(
        &self,
        mut x: f32,
        y: f32,
        mut z: f32,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> (f32, f32, bool) {
        let mut collided = false;
        let actor_y0 = y + 0.15;
        let actor_y1 = y + 1.75;

        for _ in 0..4 {
            let mut pushed_any = false;
            for w in &self.walls {
                if w.blocks_camera_only {
                    continue;
                }
                if actor_y1 <= w.min.y || actor_y0 >= w.max.y {
                    continue;
                }
                if let Some(sc) = w.blocks_while_shortcut_locked {
                    if unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if let Some(bidx) = w.fog_gate_boss {
                    if defeated_bosses.get(bidx).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if let Some(dw) = w.blocks_while_wall_intact {
                    if destroyed_walls.get(dw).copied().unwrap_or(false) {
                        continue;
                    }
                }

                let cx = x.clamp(w.min.x, w.max.x);
                let cz = z.clamp(w.min.z, w.max.z);
                let dx = x - cx;
                let dz = z - cz;
                let d2 = dx * dx + dz * dz;
                if d2 < radius * radius {
                    collided = true;
                    pushed_any = true;
                    if d2 > 1e-8 {
                        let d = d2.sqrt();
                        let push = (radius - d) + 0.001;
                        x += (dx / d) * push;
                        z += (dz / d) * push;
                    } else {
                        // Deep center inside AABB: push out along minimum penetration axis
                        let dl = (x - w.min.x).abs();
                        let dr = (w.max.x - x).abs();
                        let db = (z - w.min.z).abs();
                        let df = (w.max.z - z).abs();
                        let m = dl.min(dr).min(db).min(df);
                        if (m - dl).abs() < 1e-5 {
                            x = w.min.x - radius - 0.002;
                        } else if (m - dr).abs() < 1e-5 {
                            x = w.max.x + radius + 0.002;
                        } else if (m - db).abs() < 1e-5 {
                            z = w.min.z - radius - 0.002;
                        } else {
                            z = w.max.z + radius + 0.002;
                        }
                    }
                }
            }
            if !pushed_any {
                break;
            }
        }
        (x, z, collided)
    }

    /// Swept sub-stepped 4-pass zero-clip actor movement across walkable surfaces & Y-aware walls.
    pub fn move_actor(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
    ) -> (Vec3, ZoneId, bool) {
        self.move_actor_full(pos, delta_xz, radius, unlocked_shortcuts, defeated_bosses, &[])
    }

    pub fn move_actor_full(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> (Vec3, ZoneId, bool) {
        let cur_zone = self
            .sample_ground_full(pos.x, pos.y, pos.z, unlocked_shortcuts, destroyed_walls)
            .map(|(_, z)| z)
            .unwrap_or(ZoneId::AshenSanctuary);

        let move_len = (delta_xz.x * delta_xz.x + delta_xz.z * delta_xz.z).sqrt();
        if move_len < 1e-6 {
            return (pos, cur_zone, false);
        }

        // Sub-step fast moves (rolls, lunges, knockbacks) into <= 0.20m micro-steps -> 0 wall tunneling!
        let steps = ((move_len / 0.20).ceil() as usize).clamp(1, 24);
        let step_dx = delta_xz.x / steps as f32;
        let step_dz = delta_xz.z / steps as f32;

        let mut cur = pos;
        let mut zone = cur_zone;
        let mut collided = false;

        for _ in 0..steps {
            let cand_x = cur.x + step_dx;
            let cand_z = cur.z + step_dz;
            let (rx, rz, hit) = self.resolve_walls_4pass(
                cand_x,
                cur.y,
                cand_z,
                radius,
                unlocked_shortcuts,
                defeated_bosses,
                destroyed_walls,
            );
            if hit {
                collided = true;
            }

            if let Some((ny, nz)) =
                self.sample_ground_full(rx, cur.y, rz, unlocked_shortcuts, destroyed_walls)
            {
                cur = Vec3::new(rx, ny, rz);
                zone = nz;
            } else {
                // Smooth axis-separated slide along floor boundaries
                let (sx, _, h1) = self.resolve_walls_4pass(
                    cand_x,
                    cur.y,
                    cur.z,
                    radius,
                    unlocked_shortcuts,
                    defeated_bosses,
                    destroyed_walls,
                );
                let ( _, sz, h2) = self.resolve_walls_4pass(
                    cur.x,
                    cur.y,
                    cand_z,
                    radius,
                    unlocked_shortcuts,
                    defeated_bosses,
                    destroyed_walls,
                );
                if let Some((ny, nz)) =
                    self.sample_ground_full(sx, cur.y, cur.z, unlocked_shortcuts, destroyed_walls)
                {
                    cur = Vec3::new(sx, ny, cur.z);
                    zone = nz;
                    collided = collided || h1;
                } else if let Some((ny, nz)) =
                    self.sample_ground_full(cur.x, cur.y, sz, unlocked_shortcuts, destroyed_walls)
                {
                    cur = Vec3::new(cur.x, ny, sz);
                    zone = nz;
                    collided = collided || h2;
                } else {
                    collided = true;
                    break;
                }
            }
        }

        (cur, zone, collided)
    }

    /// Airborne swept horizontal movement + ceiling clamp (preserves Y so players can jump across
    /// gaps, over floor spike traps, and onto moving platforms without snapping to ground).
    pub fn move_actor_airborne(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> (Vec3, bool) {
        let move_len = (delta_xz.x * delta_xz.x + delta_xz.z * delta_xz.z).sqrt();
        if move_len < 1e-6 {
            return (pos, false);
        }
        let steps = ((move_len / 0.20).ceil() as usize).clamp(1, 16);
        let step_dx = delta_xz.x / steps as f32;
        let step_dz = delta_xz.z / steps as f32;
        let mut x = pos.x;
        let mut z = pos.z;
        let mut collided = false;
        for _ in 0..steps {
            let (rx, rz, hit) = self.resolve_walls_4pass(
                x + step_dx,
                pos.y,
                z + step_dz,
                radius,
                unlocked_shortcuts,
                defeated_bosses,
                destroyed_walls,
            );
            x = rx;
            z = rz;
            collided = collided || hit;
        }
        (Vec3::new(x, pos.y, z), collided)
    }

    /// Returns ceiling Y if a cavern/dungeon roof sits right above `pos` (prevents jumping through ceilings).
    pub fn ceiling_height_above(&self, pos: Vec3) -> Option<f32> {
        let mut lowest: Option<f32> = None;
        for w in &self.walls {
            if !w.blocks_camera_only {
                continue;
            }
            if pos.x >= w.min.x && pos.x <= w.max.x && pos.z >= w.min.z && pos.z <= w.max.z {
                if w.min.y >= pos.y + 0.5 && w.min.y <= pos.y + 8.0 {
                    lowest = Some(lowest.map_or(w.min.y, |c| c.min(w.min.y)));
                }
            }
        }
        lowest
    }

    /// Queries the highest walkable floor directly beneath `pos` (including moving platforms at `time`).
    pub fn sample_ground_with_platforms(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
        time: f32,
    ) -> Option<(f32, ZoneId, Option<usize>)> {
        let mut best: Option<(f32, ZoneId, Option<usize>)> = None;
        for s in &self.surfaces {
            if let Some(sc) = s.requires_shortcut {
                if !unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(dw) = s.requires_destroy_wall {
                if !destroyed_walls.get(dw).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(y) = s.height_at(x, z) {
                if y <= cur_y + 0.72 && y >= cur_y - 4.5 {
                    if best.map_or(true, |b| y > b.0) {
                        best = Some((y, s.zone, None));
                    }
                }
            }
        }
        for mp in &self.moving_platforms {
            let p = mp.pos_at(time);
            if (x - p.x).abs() <= mp.half_extents.x + 0.2
                && (z - p.z).abs() <= mp.half_extents.z + 0.2
            {
                let top_y = p.y;
                if top_y <= cur_y + 0.75 && top_y >= cur_y - 3.5 {
                    if best.map_or(true, |b| top_y > b.0) {
                        best = Some((top_y, mp.zone, Some(mp.id)));
                    }
                }
            }
        }
        best
    }

    /// Raycasts against solid walls + cavern ceilings for camera spring-arm anti-clipping & projectiles.
    pub fn raycast_walls(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool],
    ) -> Option<f32> {
        self.raycast_walls_full(origin, dir, max_dist, unlocked_shortcuts, &[])
    }

    pub fn raycast_walls_full(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
    ) -> Option<f32> {
        let inv = Vec3::new(
            if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { f32::INFINITY },
            if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { f32::INFINITY },
            if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { f32::INFINITY },
        );
        let mut closest = max_dist;
        let mut hit = false;

        for w in &self.walls {
            if let Some(sc) = w.blocks_while_shortcut_locked {
                if unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(dw) = w.blocks_while_wall_intact {
                if destroyed_walls.get(dw).copied().unwrap_or(false) {
                    continue;
                }
            }
            let t1 = (w.min - origin) * inv;
            let t2 = (w.max - origin) * inv;
            let tmin = t1.min(t2);
            let tmax = t1.max(t2);
            let enter = tmin.x.max(tmin.y).max(tmin.z);
            let exit = tmax.x.min(tmax.y).min(tmax.z);
            if exit >= enter.max(0.02) && enter < closest {
                closest = enter.max(0.02);
                hit = true;
            }
        }
        if hit { Some(closest) } else { None }
    }

    /// Checks whether a point `(x, y, z)` with `radius` overlaps any active solid wall AABB.
    pub fn point_intersects_solid_wall(
        &self,
        pos: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> bool {
        let ay0 = pos.y + 0.15;
        let ay1 = pos.y + 1.75;
        for w in &self.walls {
            if w.blocks_camera_only {
                continue;
            }
            if ay1 <= w.min.y || ay0 >= w.max.y {
                continue;
            }
            if let Some(sc) = w.blocks_while_shortcut_locked {
                if unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(bidx) = w.fog_gate_boss {
                if defeated_bosses.get(bidx).copied().unwrap_or(false) {
                    continue;
                }
            }
            if let Some(dw) = w.blocks_while_wall_intact {
                if destroyed_walls.get(dw).copied().unwrap_or(false) {
                    continue;
                }
            }
            let cx = pos.x.clamp(w.min.x, w.max.x);
            let cz = pos.z.clamp(w.min.z, w.max.z);
            let dx = pos.x - cx;
            let dz = pos.z - cz;
            if dx * dx + dz * dz < (radius - 0.02).max(0.01).powi(2) {
                return true;
            }
        }
        false
    }

    /// Seamless 19-zone open-world adjacency graph (dynamically adds edges as shortcuts unlock).
    pub fn zone_neighbors(zone: ZoneId, unlocked_shortcuts: &[bool]) -> Vec<ZoneId> {
        let mut n = match zone {
            ZoneId::AshenSanctuary => vec![ZoneId::TorchProcessional],
            ZoneId::TorchProcessional => vec![ZoneId::AshenSanctuary, ZoneId::FrostpeakOverlook],
            ZoneId::FrostpeakOverlook => vec![
                ZoneId::TorchProcessional,
                ZoneId::WindsweptGraveyard,
                ZoneId::FrostfangAbyss,
            ],
            ZoneId::WindsweptGraveyard => vec![
                ZoneId::FrostpeakOverlook,
                ZoneId::WeepingCatacombs,
                ZoneId::BlightedHollow,
                ZoneId::SunkenBasin,
            ],
            ZoneId::WeepingCatacombs => vec![
                ZoneId::WindsweptGraveyard,
                ZoneId::SunkenVaults,
                ZoneId::CryptSanctum,
            ],
            ZoneId::CryptSanctum => vec![ZoneId::WeepingCatacombs],
            ZoneId::BlightedHollow => vec![ZoneId::WindsweptGraveyard],
            ZoneId::SunkenBasin => vec![
                ZoneId::WindsweptGraveyard,
                ZoneId::CinderTrench,
                ZoneId::RustCloister,
                ZoneId::GrandViaduct,
            ],
            ZoneId::RustCloister => vec![
                ZoneId::SunkenBasin,
                ZoneId::AbyssalGaol,
                ZoneId::GrandViaduct,
                ZoneId::OssuarySpan,
            ],
            ZoneId::OssuarySpan => vec![ZoneId::RustCloister],
            ZoneId::SunkenVaults => vec![ZoneId::WeepingCatacombs, ZoneId::FrostfangAbyss],
            ZoneId::FrostfangAbyss => vec![ZoneId::FrostpeakOverlook, ZoneId::SunkenVaults],
            ZoneId::CinderTrench => vec![ZoneId::SunkenBasin, ZoneId::CalderaCastle],
            ZoneId::CalderaCastle => vec![ZoneId::CinderTrench, ZoneId::CalderaThrone],
            ZoneId::CalderaThrone => vec![ZoneId::CalderaCastle],
            ZoneId::AbyssalGaol => vec![ZoneId::RustCloister],
            ZoneId::GrandViaduct => vec![
                ZoneId::SunkenBasin,
                ZoneId::RustCloister,
                ZoneId::SepulcherNave,
            ],
            ZoneId::SepulcherNave => vec![ZoneId::GrandViaduct, ZoneId::AltarOfAsh],
            ZoneId::AltarOfAsh => vec![ZoneId::SepulcherNave],
        };

        let sc = |idx: usize| unlocked_shortcuts.get(idx).copied().unwrap_or(false);
        if sc(0) {
            if zone == ZoneId::FrostpeakOverlook { n.push(ZoneId::WeepingCatacombs); }
            else if zone == ZoneId::WeepingCatacombs { n.push(ZoneId::FrostpeakOverlook); }
        }
        if sc(1) {
            if zone == ZoneId::WeepingCatacombs { n.push(ZoneId::SunkenBasin); }
            else if zone == ZoneId::SunkenBasin { n.push(ZoneId::WeepingCatacombs); }
        }
        if sc(2) {
            if zone == ZoneId::RustCloister { n.push(ZoneId::WindsweptGraveyard); }
            else if zone == ZoneId::WindsweptGraveyard { n.push(ZoneId::RustCloister); }
        }
        if sc(3) {
            if zone == ZoneId::SepulcherNave { n.push(ZoneId::AshenSanctuary); }
            else if zone == ZoneId::AshenSanctuary { n.push(ZoneId::SepulcherNave); }
        }
        if sc(5) {
            if zone == ZoneId::FrostfangAbyss { n.push(ZoneId::WeepingCatacombs); }
            else if zone == ZoneId::WeepingCatacombs { n.push(ZoneId::FrostfangAbyss); }
        }
        if sc(6) {
            if zone == ZoneId::CinderTrench { n.push(ZoneId::FrostpeakOverlook); }
            else if zone == ZoneId::FrostpeakOverlook { n.push(ZoneId::CinderTrench); }
        }
        if sc(8) {
            if zone == ZoneId::BlightedHollow { n.push(ZoneId::GrandViaduct); }
            else if zone == ZoneId::GrandViaduct { n.push(ZoneId::BlightedHollow); }
        }
        n
    }

    pub fn shortest_zone_path(
        from: ZoneId,
        to: ZoneId,
        unlocked_shortcuts: &[bool],
    ) -> Option<Vec<ZoneId>> {
        if from == to {
            return Some(vec![from]);
        }
        let mut q = VecDeque::new();
        let mut visited = [false; ZoneId::COUNT];
        visited[from.index()] = true;
        q.push_back(vec![from]);

        while let Some(path) = q.pop_front() {
            let cur = *path.last().unwrap();
            for nxt in Self::zone_neighbors(cur, unlocked_shortcuts) {
                if !visited[nxt.index()] {
                    visited[nxt.index()] = true;
                    let mut next_path = path.clone();
                    next_path.push(nxt);
                    if nxt == to {
                        return Some(next_path);
                    }
                    q.push_back(next_path);
                }
            }
        }
        None
    }

    pub fn find_nearest_interactable(
        &self,
        player_pos: Vec3,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        collected_pickups: &[u32],
        bloodstain_pos: Option<Vec3>,
    ) -> Option<InteractablePrompt> {
        let mut best: Option<InteractablePrompt> = None;
        let max_range = 3.8f32;

        let mut consider = |kind: InteractableKind, label: String, world_pos: Vec3| {
            let d = player_pos.distance(world_pos);
            if d <= max_range && best.as_ref().map_or(true, |b| d < b.distance) {
                best = Some(InteractablePrompt {
                    kind,
                    label,
                    world_pos,
                    distance: d,
                });
            }
        };

        for tomb in &self.tombs {
            consider(
                InteractableKind::SpikeTomb(tomb.index),
                format!("Enter {}", tomb.name),
                tomb.pos,
            );
        }

        if let Some(bs_pos) = bloodstain_pos {
            consider(
                InteractableKind::Bloodstain,
                "Recover Bloodstain".to_string(),
                bs_pos,
            );
        }

        for sc in &self.shortcuts {
            let unlocked = unlocked_shortcuts.get(sc.index).copied().unwrap_or(false);
            if !unlocked {
                consider(
                    InteractableKind::ShortcutUnlock(sc.index),
                    format!("Activate {}", sc.name),
                    sc.unlock_pos,
                );
                if let Some(lpos) = sc.locked_side_pos {
                    consider(
                        InteractableKind::ShortcutLockedSide(sc.index),
                        format!("Open {}", sc.name),
                        lpos,
                    );
                }
            } else if let Some((pa, _, pb, zb)) = sc.lift_endpoints {
                consider(
                    InteractableKind::LiftRide(sc.index, true),
                    format!("Ride {} to {}", sc.name, zb.display_name()),
                    pa,
                );
                let (_, za, _, _) = sc.lift_endpoints.unwrap();
                consider(
                    InteractableKind::LiftRide(sc.index, false),
                    format!("Ride {} to {}", sc.name, za.display_name()),
                    pb,
                );
            }
        }

        for fg in &self.fog_gates {
            let defeated = defeated_bosses.get(fg.boss_idx).copied().unwrap_or(false);
            let label = if defeated {
                format!("Enter {}", fg.arena_zone.display_name())
            } else {
                format!("Traverse {}", fg.name)
            };
            consider(InteractableKind::FogGate(fg.boss_idx), label, fg.pos);
        }

        for p in &self.pickups {
            if !collected_pickups.contains(&p.id) {
                consider(
                    InteractableKind::Pickup(p.id),
                    format!("Take {}", p.label),
                    p.pos,
                );
            }
        }

        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_has_19_zones_8_tombs_9_shortcuts_4_bosses_and_all_zones_connected() {
        let world = World3D::build();
        assert_eq!(ZoneId::COUNT, 19);
        assert_eq!(world.tombs.len(), TOMB_COUNT);
        assert_eq!(world.shortcuts.len(), SHORTCUT_COUNT);
        assert_eq!(world.fog_gates.len(), BOSS_COUNT);
        assert!(!world.static_rt_tris.is_empty());

        let locked = [false; SHORTCUT_COUNT];
        for z in ZoneId::ALL {
            let path = World3D::shortest_zone_path(ZoneId::AshenSanctuary, z, &locked);
            assert!(path.is_some(), "Zone {:?} must be reachable seamlessly", z);
        }

        // Unlocking Shortcut 3 (Grand Mountain Cage Lift) creates a 1-hop return from SepulcherNave -> Pantheon!
        let before = World3D::shortest_zone_path(ZoneId::SepulcherNave, ZoneId::AshenSanctuary, &locked)
            .unwrap()
            .len();
        let mut sc3 = [false; SHORTCUT_COUNT];
        sc3[3] = true;
        let after = World3D::shortest_zone_path(ZoneId::SepulcherNave, ZoneId::AshenSanctuary, &sc3)
            .unwrap()
            .len();
        assert!(after < before);
        assert_eq!(after, 2);
    }

    #[test]
    fn world_watertight_spawns_tombs_pickups_and_drawbridge_parity() {
        let world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let alive_bosses = [false; BOSS_COUNT];
        let intact_walls = [false; DESTROYABLE_WALL_COUNT];

        // 1. Every Zone spawn_pos sits cleanly on valid ground and never inside any solid wall!
        for z in ZoneId::ALL {
            let p = z.spawn_pos();
            let g = world.sample_ground_full(p.x, p.y, p.z, &locked, &intact_walls);
            assert!(g.is_some(), "Zone {:?} spawn {:?} has no walkable floor!", z, p);
            assert!(
                (g.unwrap().0 - p.y).abs() <= 0.35,
                "Zone {:?} spawn Y mismatch: spawn={} floor={}",
                z, p.y, g.unwrap().0
            );
            assert!(
                !world.point_intersects_solid_wall(p, 0.45, &locked, &alive_bosses, &intact_walls),
                "Zone {:?} spawn {:?} clips inside a solid wall!",
                z, p
            );
        }

        // 2. Every Tomb stand_pos sits on walkable ground and clear of solid walls!
        for t in &world.tombs {
            let g = world.sample_ground_full(t.stand_pos.x, t.stand_pos.y, t.stand_pos.z, &locked, &intact_walls);
            assert!(g.is_some(), "Tomb {} stand_pos has no floor!", t.name);
            assert!(
                !world.point_intersects_solid_wall(t.stand_pos, 0.45, &locked, &alive_bosses, &intact_walls),
                "Tomb {} stand_pos clips inside a wall!",
                t.name
            );
        }

        // 3. Drawbridge visual mesh matches its WalkSurface bounds 1:1 (zero floating bridge!)
        let (dmin, dmax) = world.drawbridge_mesh_bounds.expect("drawbridge bounds");
        let db_surf = world
            .surfaces
            .iter()
            .find(|s| s.requires_shortcut == Some(2))
            .expect("drawbridge surface");
        assert!((dmin.x - db_surf.min_x).abs() <= 0.05);
        assert!((dmax.x - db_surf.max_x).abs() <= 0.05);
        assert!((dmin.z - db_surf.min_z).abs() <= 0.05);
        assert!((dmax.z - db_surf.max_z).abs() <= 0.05);

        // 4. Pantheon reflecting pool has water around the central dais, NOT on the dais
        assert!(world.water_height_at(Vec3::new(0.0, 28.35, 0.0)).is_none());
        assert!(world.water_height_at(Vec3::new(10.0, 28.0, 0.0)).is_some());

        // 5. Every single world pickup and spawned enemy stands cleanly on walkable ground!
        for p in &world.pickups {
            let g = world.sample_ground_full(p.pos.x, p.pos.y, p.pos.z, &locked, &intact_walls);
            assert!(g.is_some(), "Pickup {} at {:?} has no walkable floor!", p.code_name, p.pos);
        }
        let enemies = crate::game::enemies::spawn_world_enemies(&alive_bosses);
        for e in &enemies {
            let g = world.sample_ground_full(e.pos.x, e.pos.y, e.pos.z, &locked, &intact_walls);
            assert!(g.is_some(), "Enemy {} at {:?} has no walkable floor!", e.id, e.pos);
            assert!(
                !world.point_intersects_solid_wall(e.pos, 0.40, &locked, &alive_bosses, &intact_walls),
                "Enemy {} at {:?} clips inside a solid wall!",
                e.id, e.pos
            );
        }

        // 6. All 22 Treasure Chests stand cleanly on walkable floors and never clip inside walls!
        assert_eq!(world.chests.len(), crate::game::loot::CHEST_COUNT);
        for ch in &world.chests {
            let g = world.sample_ground_full(ch.pos.x, ch.pos.y, ch.pos.z, &locked, &intact_walls);
            assert!(g.is_some(), "Chest #{} ({}) at {:?} has no walkable floor!", ch.id, ch.name, ch.pos);
            assert!(
                (g.unwrap().0 - ch.pos.y).abs() <= 0.35,
                "Chest #{} ({}) Y mismatch: chest={} floor={}",
                ch.id, ch.name, ch.pos.y, g.unwrap().0
            );
            assert!(
                !world.point_intersects_solid_wall(ch.pos, 0.45, &locked, &alive_bosses, &intact_walls),
                "Chest #{} ({}) at {:?} clips inside a solid wall!",
                ch.id, ch.name, ch.pos
            );
        }

        // 7. All 5 Physical 3D NPCs stand cleanly on walkable ground and never clip inside walls!
        assert_eq!(world.npcs.len(), crate::game::npcs::NPC_COUNT);
        for npc in &world.npcs {
            let g = world.sample_ground_full(npc.pos.x, npc.pos.y, npc.pos.z, &locked, &intact_walls);
            assert!(g.is_some(), "NPC {} at {:?} has no walkable floor!", npc.name, npc.pos);
            assert!(
                (g.unwrap().0 - npc.pos.y).abs() <= 0.35,
                "NPC {} Y mismatch: npc={} floor={}",
                npc.name, npc.pos.y, g.unwrap().0
            );
            assert!(
                !world.point_intersects_solid_wall(npc.pos, 0.45, &locked, &alive_bosses, &intact_walls),
                "NPC {} at {:?} clips inside a solid wall!",
                npc.name, npc.pos
            );
        }
    }

    #[test]
    fn move_actor_zero_corner_clip_roll_tunneling_and_locked_door_sealing() {
        let world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let alive_bosses = [false; BOSS_COUNT];
        let intact_walls = [false; DESTROYABLE_WALL_COUNT];

        // Stress test: 60 fast dodge-roll lunges directly into Pantheon south wall & Torch Alley walls
        let mut p = Vec3::new(0.0, 28.0, -20.0);
        for _ in 0..30 {
            let (np, _, _) = world.move_actor_full(p, Vec3::new(0.0, 0.0, -2.5), 0.48, &locked, &alive_bosses, &intact_walls);
            assert!(np.z >= -23.0 + 0.45, "Tunneled through Pantheon south wall! z={}", np.z);
            p = np;
        }

        // Stress test: 20 offsets trying to walk/roll across locked SC #0 gate (X:24..30, Z:116.4)
        for i in 0..20 {
            let tx = 24.1 + (i as f32 / 19.0) * 5.8;
            let start = Vec3::new(tx, 28.0, 114.5);
            let (np, _, _) = world.move_actor_full(start, Vec3::new(0.0, 0.0, 4.0), 0.48, &locked, &alive_bosses, &intact_walls);
            assert!(np.z < 116.2, "Bypassed locked SC #0 gate at x={}! np={:?}", tx, np);
        }
    }

    #[test]
    fn rt_mask_toggles_shortcuts_and_fog_gates_cleanly() {
        let locked_mask = World3D::compute_rt_mask(&[false; SHORTCUT_COUNT], &[false; BOSS_COUNT]);
        assert_ne!(locked_mask & MASK_SHORTCUT_LOCKED_0, 0);
        assert_ne!(locked_mask & MASK_FOG_GATE_0, 0);
        assert_eq!(locked_mask & MASK_SHORTCUT_OPEN_2, 0);

        let open_mask = World3D::compute_rt_mask(&[true; SHORTCUT_COUNT], &[true; BOSS_COUNT]);
        assert_eq!(open_mask & MASK_SHORTCUT_LOCKED_0, 0);
        assert_eq!(open_mask & MASK_FOG_GATE_0, 0);
        assert_ne!(open_mask & MASK_SHORTCUT_OPEN_2, 0);
    }

    #[test]
    fn world_physical_surface_edge_connectivity_reaches_all_19_zones() {
        let world = World3D::build();
        let n = world.surfaces.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for i in 0..n {
            let a = world.surfaces[i];
            for j in (i + 1)..n {
                let b = world.surfaces[j];
                // Check 2D XZ contact or overlap within 0.25m tolerance
                let x_touch = a.min_x <= b.max_x + 0.25 && b.min_x <= a.max_x + 0.25;
                let z_touch = a.min_z <= b.max_z + 0.25 && b.min_z <= a.max_z + 0.25;
                if !x_touch || !z_touch {
                    continue;
                }
                // Sample shared overlap/contact midpoint and verify height continuity <= 0.65m
                let sx = (a.min_x.max(b.min_x) + a.max_x.min(b.max_x)) * 0.5;
                let sz = (a.min_z.max(b.min_z) + a.max_z.min(b.max_z)) * 0.5;
                let ax = sx.clamp(a.min_x, a.max_x);
                let az = sz.clamp(a.min_z, a.max_z);
                let bx = sx.clamp(b.min_x, b.max_x);
                let bz = sz.clamp(b.min_z, b.max_z);
                if let (Some(ya), Some(yb)) = (a.height_at(ax, az), b.height_at(bx, bz)) {
                    if (ya - yb).abs() <= 0.65 {
                        adj[i].push(j);
                        adj[j].push(i);
                    }
                }
            }
        }

        let mut visited_surf = vec![false; n];
        let mut visited_zones = [false; ZoneId::COUNT];
        let mut q = VecDeque::new();
        visited_surf[0] = true;
        visited_zones[world.surfaces[0].zone.index()] = true;
        q.push_back(0usize);
        while let Some(u) = q.pop_front() {
            for &v in &adj[u] {
                if !visited_surf[v] {
                    visited_surf[v] = true;
                    visited_zones[world.surfaces[v].zone.index()] = true;
                    q.push_back(v);
                }
            }
        }
        for z in ZoneId::ALL {
            assert!(
                visited_zones[z.index()],
                "Zone {:?} is NOT physically connected via continuous WalkSurface edges from Pantheon!",
                z
            );
        }
    }
}
