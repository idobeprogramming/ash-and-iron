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
    PointLight, Renderer3D, Triangle3D, MAT_CARVED_MARBLE, MAT_COBBLE_ROAD, MAT_CRACKED_STONE,
    MAT_GRASS, MAT_ICE, MAT_METAL, MAT_MOSSY_STONE, MAT_RUSTED_IRON, MAT_SCORCHED_STONE,
    MAT_SNOW, MAT_STONE, MAT_VOLCANIC_BASALT, MAT_WET_STONE, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use crate::game::armors::ArmorId;
use crate::game::items::ItemId;
use crate::game::save::{BOSS_COUNT, SHORTCUT_COUNT, TOMB_COUNT};
use crate::game::terrain::{
    CollisionGrid, LavaZone, TerrainPatch, WalkTri, WallCylinder, WallObb,
};
use crate::game::weapons::WeaponId;
use glam::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

// Static BVH geometry visibility mask bits (55-bit GPU-packed u64 mask)
pub const MASK_STATIC: u64 = 1 << 0;
pub const MASK_SHORTCUT_LOCKED_BASE: u64 = 1 << 1;  // bits 1..=23 (up to 23 shortcuts)
pub const MASK_SHORTCUT_OPEN_2: u64 = 1 << 24;      // Lowered 16m Iron Drawbridge
pub const MASK_FOG_GATE_BASE: u64 = 1 << 25;        // bits 25..=31 (up to 7 boss fog gates)
pub const MASK_DESTROY_WALL_BASE: u64 = 1 << 32;    // bits 32..=51 (up to 20 destroyable walls)
pub const MASK_TAVERN_ROOM_BASE: u64 = 1 << 52;     // bits 52..=55 (4 paid tavern inn room doors)
/// Shortcuts / bosses / tavern rooms beyond these get no static mask bit: their gate meshes
/// are drawn as dynamic [`ToggleProp`]s instead.
pub const MASK_SHORTCUT_BITS: usize = 23;
pub const MASK_BOSS_BITS: usize = 7;
pub const MASK_ROOM_BITS: usize = 4;

/// Condition under which a [`ToggleProp`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleCond {
    ShortcutLocked(usize),
    BossAlive(usize),
    RoomLocked(usize),
    WallIntact(usize),
}

impl ToggleCond {
    /// Static RT mask bit for this condition, when one is available.
    pub fn mask_bit(self) -> Option<u64> {
        match self {
            Self::ShortcutLocked(i) if i < MASK_SHORTCUT_BITS => Some(MASK_SHORTCUT_LOCKED_BASE << i),
            Self::BossAlive(i) if i < MASK_BOSS_BITS => Some(MASK_FOG_GATE_BASE << i),
            Self::RoomLocked(i) if i < MASK_ROOM_BITS => Some(MASK_TAVERN_ROOM_BASE << i),
            Self::WallIntact(i) if i < MASK_WALL_BITS => Some(MASK_DESTROY_WALL_BASE << i),
            _ => None,
        }
    }

    pub fn active(self, unlocked_shortcuts: &[bool], defeated_bosses: &[bool], unlocked_rooms: &[bool], destroyed_walls: &[bool]) -> bool {
        let get = |a: &[bool], i: usize| a.get(i).copied().unwrap_or(false);
        match self {
            Self::ShortcutLocked(i) => !get(unlocked_shortcuts, i),
            Self::BossAlive(i) => !get(defeated_bosses, i),
            Self::RoomLocked(i) => !get(unlocked_rooms, i),
            Self::WallIntact(i) => !get(destroyed_walls, i),
        }
    }
}

/// Named area of the open world (town, dungeon, castle, arena): entering it shows a banner.
#[derive(Debug, Clone)]
pub struct Location {
    pub name: &'static str,
    pub min: Vec3,
    pub max: Vec3,
    pub levels: (u32, u32),
}

impl Location {
    #[inline]
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.z >= self.min.z && p.z <= self.max.z && p.y >= self.min.y && p.y <= self.max.y
    }
}

/// Gate / fog / door mesh that appears or vanishes with progression, drawn each frame as
/// dynamic geometry (world-space triangles).
#[derive(Debug, Clone)]
pub struct ToggleProp {
    pub cond: ToggleCond,
    pub center: Vec3,
    pub radius: f32,
    pub tris: Vec<Triangle3D>,
}

// Legacy aliases preserved for existing tests & callers
pub const MASK_SHORTCUT_LOCKED_0: u64 = MASK_SHORTCUT_LOCKED_BASE << 0;
pub const MASK_SHORTCUT_LOCKED_1: u64 = MASK_SHORTCUT_LOCKED_BASE << 1;
pub const MASK_SHORTCUT_LOCKED_2: u64 = MASK_SHORTCUT_LOCKED_BASE << 2;
pub const MASK_SHORTCUT_LOCKED_3: u64 = MASK_SHORTCUT_LOCKED_BASE << 3;
pub const MASK_FOG_GATE_0: u64 = MASK_FOG_GATE_BASE << 0;
pub const MASK_FOG_GATE_1: u64 = MASK_FOG_GATE_BASE << 1;
pub const MASK_FOG_GATE_2: u64 = MASK_FOG_GATE_BASE << 2;
pub const MASK_FOG_GATE_3: u64 = MASK_FOG_GATE_BASE << 3;
pub const MASK_FOG_GATE_4: u64 = MASK_FOG_GATE_BASE << 4;
pub const MASK_FOG_GATE_5: u64 = MASK_FOG_GATE_BASE << 5;

pub const DESTROYABLE_WALL_COUNT: usize = FIRST_OW_WALL + crate::game::world_treasure::SECRET_WALL_COUNT;
/// First illusory-wall index of the open world (beyond the 20 RT mask bits: those walls
/// are dynamic toggle props).
pub const FIRST_OW_WALL: usize = 20;
/// Destroyable walls that own a static RT mask bit.
pub const MASK_WALL_BITS: usize = 20;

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
    AshenvaleTown = 19,
    WhisperingWoods = 20,
    MirewatchHamlet = 21,
    IronhearthCamp = 22,
    RootboundBarrow = 23,
    SunkenAqueduct = 24,
    ClockworkSpire = 25,
    BelfryApex = 26,
    CanopyHollow = 27,
    BlackironMines = 28,
    SunkenCathedral = 29,
    AureliaSanctum = 30,
    AshenUnderdark = 31,
    // Open world (procedural terrain, phase C+)
    PantheonMirror = 32,
    HautcolMonastery = 33,
    PassFort = 34,
    PassFortKeep = 35,
    /// Generic interior of an open-world dungeon / castle (named by location banners).
    OwDungeon = 36,
    /// Generic open-world boss arena (behind a fog gate).
    BossArena = 37,
}

impl ZoneId {
    pub const COUNT: usize = 38;

    /// Zones of the open world (not linked to the legacy hand-built map).
    pub const OPEN_WORLD: [ZoneId; 6] = [
        ZoneId::PantheonMirror,
        ZoneId::HautcolMonastery,
        ZoneId::PassFort,
        ZoneId::PassFortKeep,
        ZoneId::OwDungeon,
        ZoneId::BossArena,
    ];

    pub const fn is_open_world(self) -> bool {
        (self as usize) >= 32
    }

    pub const ALL: [ZoneId; 38] = [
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
        ZoneId::AshenvaleTown,
        ZoneId::WhisperingWoods,
        ZoneId::MirewatchHamlet,
        ZoneId::IronhearthCamp,
        ZoneId::RootboundBarrow,
        ZoneId::SunkenAqueduct,
        ZoneId::ClockworkSpire,
        ZoneId::BelfryApex,
        ZoneId::CanopyHollow,
        ZoneId::BlackironMines,
        ZoneId::SunkenCathedral,
        ZoneId::AureliaSanctum,
        ZoneId::AshenUnderdark,
        ZoneId::PantheonMirror,
        ZoneId::HautcolMonastery,
        ZoneId::PassFort,
        ZoneId::PassFortKeep,
        ZoneId::OwDungeon,
        ZoneId::BossArena,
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
            19 => Some(Self::AshenvaleTown),
            20 => Some(Self::WhisperingWoods),
            21 => Some(Self::MirewatchHamlet),
            22 => Some(Self::IronhearthCamp),
            23 => Some(Self::RootboundBarrow),
            24 => Some(Self::SunkenAqueduct),
            25 => Some(Self::ClockworkSpire),
            26 => Some(Self::BelfryApex),
            27 => Some(Self::CanopyHollow),
            28 => Some(Self::BlackironMines),
            29 => Some(Self::SunkenCathedral),
            30 => Some(Self::AureliaSanctum),
            31 => Some(Self::AshenUnderdark),
            32 => Some(Self::PantheonMirror),
            33 => Some(Self::HautcolMonastery),
            34 => Some(Self::PassFort),
            35 => Some(Self::PassFortKeep),
            36 => Some(Self::OwDungeon),
            37 => Some(Self::BossArena),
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
            "AshenvaleTown" => Some(Self::AshenvaleTown),
            "WhisperingWoods" => Some(Self::WhisperingWoods),
            "MirewatchHamlet" => Some(Self::MirewatchHamlet),
            "IronhearthCamp" => Some(Self::IronhearthCamp),
            "RootboundBarrow" => Some(Self::RootboundBarrow),
            "SunkenAqueduct" => Some(Self::SunkenAqueduct),
            "ClockworkSpire" => Some(Self::ClockworkSpire),
            "BelfryApex" => Some(Self::BelfryApex),
            "CanopyHollow" => Some(Self::CanopyHollow),
            "BlackironMines" => Some(Self::BlackironMines),
            "SunkenCathedral" => Some(Self::SunkenCathedral),
            "AureliaSanctum" => Some(Self::AureliaSanctum),
            "AshenUnderdark" => Some(Self::AshenUnderdark),
            "PantheonMirror" => Some(Self::PantheonMirror),
            "HautcolMonastery" => Some(Self::HautcolMonastery),
            "PassFort" => Some(Self::PassFort),
            "PassFortKeep" => Some(Self::PassFortKeep),
            "OwDungeon" => Some(Self::OwDungeon),
            "BossArena" => Some(Self::BossArena),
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
            Self::AshenvaleTown => "AshenvaleTown",
            Self::WhisperingWoods => "WhisperingWoods",
            Self::MirewatchHamlet => "MirewatchHamlet",
            Self::IronhearthCamp => "IronhearthCamp",
            Self::RootboundBarrow => "RootboundBarrow",
            Self::SunkenAqueduct => "SunkenAqueduct",
            Self::ClockworkSpire => "ClockworkSpire",
            Self::BelfryApex => "BelfryApex",
            Self::CanopyHollow => "CanopyHollow",
            Self::BlackironMines => "BlackironMines",
            Self::SunkenCathedral => "SunkenCathedral",
            Self::AureliaSanctum => "AureliaSanctum",
            Self::AshenUnderdark => "AshenUnderdark",
            Self::PantheonMirror => "PantheonMirror",
            Self::HautcolMonastery => "HautcolMonastery",
            Self::PassFort => "PassFort",
            Self::PassFortKeep => "PassFortKeep",
            Self::OwDungeon => "OwDungeon",
            Self::BossArena => "BossArena",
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
            Self::AshenvaleTown => "ASHENVALE CROSSROADS",
            Self::WhisperingWoods => "WHISPERING WOODS",
            Self::MirewatchHamlet => "MIREWATCH LANDING",
            Self::IronhearthCamp => "IRONHEARTH OUTPOST",
            Self::RootboundBarrow => "ROOTBOUND BARROW",
            Self::SunkenAqueduct => "SUNKEN AQUEDUCT & CISTERNS",
            Self::ClockworkSpire => "CLOCKWORK BELFRY & PENDULUM SPIRE",
            Self::BelfryApex => "BELFRY APEX",
            Self::CanopyHollow => "EMERALD CANOPY HOLLOW",
            Self::BlackironMines => "BLACKIRON MINES",
            Self::SunkenCathedral => "SUNKEN CATHEDRAL OF ST. VAEL",
            Self::AureliaSanctum => "SANCTUM OF THE CHOIR-MATRIARCH",
            Self::AshenUnderdark => "THE ASHEN UNDERDARK",
            Self::PantheonMirror => "PANTHEON OF THE MIRROR",
            Self::HautcolMonastery => "HAUTCOL MONASTERY",
            Self::PassFort => "FORT OF THE PASS",
            Self::PassFortKeep => "THRONE OF THE PASS",
            Self::OwDungeon => "DEPTHS",
            Self::BossArena => "ARENA",
        }
    }

    /// Recommended player Soul Level band `(min_lv, max_lv)` with wide Elden Ring-style progression gaps (Lv 1 -> 120).
    pub const fn recommended_level(self) -> (u32, u32) {
        match self {
            Self::AshenSanctuary => (1, 1),
            Self::TorchProcessional => (1, 2),
            Self::FrostpeakOverlook => (1, 5),
            Self::AshenvaleTown => (2, 6),
            Self::WindsweptGraveyard => (8, 14),
            Self::WhisperingWoods => (12, 18),
            Self::WeepingCatacombs => (14, 20),
            Self::CryptSanctum => (20, 22),
            Self::BlightedHollow => (22, 28),
            Self::SunkenBasin | Self::MirewatchHamlet => (26, 34),
            Self::RustCloister => (38, 46),
            Self::OssuarySpan => (46, 48),
            Self::SunkenVaults => (44, 54),
            Self::GrandViaduct => (56, 64),
            Self::FrostfangAbyss => (62, 72),
            Self::CinderTrench | Self::IronhearthCamp => (68, 78),
            Self::SepulcherNave => (80, 88),
            Self::AltarOfAsh => (90, 92),
            Self::CalderaCastle => (88, 100),
            Self::CalderaThrone => (102, 105),
            Self::AbyssalGaol => (105, 120),
            Self::RootboundBarrow => (10, 16),
            Self::SunkenAqueduct => (18, 26),
            Self::ClockworkSpire => (42, 52),
            Self::BelfryApex => (54, 56),
            Self::CanopyHollow => (48, 58),
            Self::BlackironMines => (58, 68),
            Self::SunkenCathedral => (74, 86),
            Self::AureliaSanctum => (88, 92),
            Self::AshenUnderdark => (100, 120),
            Self::PantheonMirror => (1, 3),
            Self::HautcolMonastery => (3, 8),
            Self::PassFort => (8, 13),
            Self::PassFortKeep => (12, 15),
            Self::OwDungeon | Self::BossArena => (1, 1),
        }
    }

    pub const fn is_outdoor(self) -> bool {
        matches!(
            self,
            Self::AshenSanctuary
                | Self::TorchProcessional
                | Self::FrostpeakOverlook
                | Self::AshenvaleTown
                | Self::WhisperingWoods
                | Self::MirewatchHamlet
                | Self::IronhearthCamp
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
                | Self::BelfryApex
                | Self::PantheonMirror
                | Self::HautcolMonastery
                | Self::PassFort
                | Self::PassFortKeep
        )
    }

    pub const fn is_snowy(self) -> bool {
        matches!(
            self,
            Self::FrostpeakOverlook
                | Self::FrostfangAbyss
                | Self::PantheonMirror
                | Self::HautcolMonastery
                | Self::PassFort
                | Self::PassFortKeep
        )
    }

    pub const fn is_volcanic(self) -> bool {
        matches!(
            self,
            Self::CinderTrench | Self::IronhearthCamp | Self::CalderaCastle | Self::CalderaThrone
        )
    }

    pub const fn base_ambient(self) -> f32 {
        match self {
            Self::AshenSanctuary => 0.34,
            Self::TorchProcessional => 0.28,
            Self::FrostpeakOverlook => 0.36,
            Self::AshenvaleTown => 0.35,
            Self::WhisperingWoods => 0.31,
            Self::MirewatchHamlet => 0.30,
            Self::IronhearthCamp => 0.27,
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
            Self::RootboundBarrow => 0.16,
            Self::SunkenAqueduct => 0.18,
            Self::ClockworkSpire => 0.22,
            Self::BelfryApex => 0.34,
            Self::CanopyHollow => 0.21,
            Self::BlackironMines => 0.17,
            Self::SunkenCathedral => 0.20,
            Self::AureliaSanctum => 0.24,
            Self::AshenUnderdark => 0.19,
            Self::PantheonMirror => 0.38,
            Self::HautcolMonastery => 0.36,
            Self::PassFort | Self::PassFortKeep => 0.33,
            Self::OwDungeon => 0.30,
            Self::BossArena => 0.30,
        }
    }

    pub const fn fog_density(self) -> f32 {
        match self {
            // Balanced long-distance atmospheric haze so distant mountains & castle towers stay visible across zone seams
            Self::AshenSanctuary => 0.0055,
            Self::TorchProcessional => 0.0062,
            Self::FrostpeakOverlook => 0.0045,
            Self::AshenvaleTown => 0.0058,
            Self::WhisperingWoods => 0.0072,
            Self::MirewatchHamlet => 0.0074,
            Self::IronhearthCamp => 0.0082,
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
            Self::BelfryApex => 0.0055,
            Self::RootboundBarrow => 0.016,
            Self::SunkenAqueduct => 0.015,
            Self::ClockworkSpire => 0.011,
            Self::CanopyHollow => 0.013,
            Self::BlackironMines => 0.016,
            Self::SunkenCathedral | Self::AureliaSanctum => 0.012,
            Self::AshenUnderdark => 0.010,
            Self::PantheonMirror => 0.0018,
            Self::HautcolMonastery => 0.0024,
            Self::PassFort | Self::PassFortKeep => 0.0030,
            Self::OwDungeon => 0.0060,
            Self::BossArena => 0.0045,
        }
    }

    pub const fn fog_color(self) -> Rgb {
        match self {
            Self::AshenSanctuary => Rgb::new(14, 18, 28),
            Self::TorchProcessional => Rgb::new(16, 18, 26),
            Self::FrostpeakOverlook | Self::FrostfangAbyss => Rgb::new(18, 23, 35),
            Self::AshenvaleTown => Rgb::new(22, 20, 24),
            Self::WhisperingWoods => Rgb::new(14, 22, 20),
            Self::MirewatchHamlet => Rgb::new(14, 20, 28),
            Self::IronhearthCamp => Rgb::new(26, 16, 14),
            Self::WindsweptGraveyard | Self::GrandViaduct => Rgb::new(14, 17, 25),
            Self::WeepingCatacombs | Self::CryptSanctum | Self::AbyssalGaol => Rgb::new(8, 10, 16),
            Self::BlightedHollow => Rgb::new(11, 15, 16),
            Self::SunkenBasin | Self::SunkenVaults => Rgb::new(12, 17, 26),
            Self::RustCloister | Self::OssuarySpan => Rgb::new(15, 14, 18),
            Self::CinderTrench | Self::CalderaCastle | Self::CalderaThrone => Rgb::new(24, 14, 13),
            Self::SepulcherNave | Self::AltarOfAsh => Rgb::new(12, 15, 23),
            Self::RootboundBarrow => Rgb::new(12, 16, 13),
            Self::SunkenAqueduct => Rgb::new(10, 18, 22),
            Self::ClockworkSpire | Self::BelfryApex => Rgb::new(18, 17, 22),
            Self::CanopyHollow => Rgb::new(10, 22, 18),
            Self::BlackironMines => Rgb::new(20, 14, 12),
            Self::SunkenCathedral | Self::AureliaSanctum => Rgb::new(11, 16, 28),
            Self::AshenUnderdark => Rgb::new(10, 12, 26),
            Self::PantheonMirror | Self::HautcolMonastery => Rgb::new(30, 38, 54),
            Self::PassFort | Self::PassFortKeep => Rgb::new(26, 31, 44),
            Self::OwDungeon => Rgb::new(14, 13, 16),
            Self::BossArena => Rgb::new(24, 18, 22),
        }
    }

    /// Layered volumetric height fog `(base_y, falloff, density, color)` for atmospheric depth.
    pub const fn height_fog(self) -> (f32, f32, f32, Rgb) {
        match self {
            Self::AshenSanctuary => (28.1, 0.45, 0.012, Rgb::new(36, 44, 62)),
            Self::TorchProcessional => (28.0, 0.35, 0.010, Rgb::new(32, 28, 34)),
            Self::FrostpeakOverlook => (14.0, 0.16, 0.016, Rgb::new(42, 52, 74)),
            Self::AshenvaleTown => (12.0, 0.28, 0.016, Rgb::new(42, 36, 38)),
            Self::WhisperingWoods => (12.0, 0.22, 0.022, Rgb::new(26, 44, 36)),
            Self::MirewatchHamlet | Self::SunkenBasin | Self::SunkenVaults => {
                (2.1, 0.22, 0.026, Rgb::new(26, 42, 58))
            }
            Self::WindsweptGraveyard => (12.0, 0.24, 0.022, Rgb::new(32, 38, 52)),
            Self::BlightedHollow => (-2.0, 0.20, 0.024, Rgb::new(22, 38, 34)),
            Self::WeepingCatacombs | Self::CryptSanctum => (2.0, 0.24, 0.018, Rgb::new(18, 22, 34)),
            Self::CinderTrench | Self::IronhearthCamp | Self::CalderaCastle | Self::CalderaThrone => {
                (-16.0, 0.14, 0.024, Rgb::new(72, 28, 18))
            }
            Self::FrostfangAbyss => (10.0, 0.18, 0.018, Rgb::new(36, 52, 78)),
            Self::AbyssalGaol => (-8.0, 0.22, 0.024, Rgb::new(26, 16, 32)),
            Self::RootboundBarrow => (2.0, 0.24, 0.022, Rgb::new(22, 34, 24)),
            Self::SunkenAqueduct => (1.8, 0.26, 0.026, Rgb::new(20, 38, 48)),
            Self::ClockworkSpire | Self::BelfryApex => (16.0, 0.14, 0.012, Rgb::new(34, 30, 42)),
            Self::CanopyHollow => (-12.0, 0.18, 0.024, Rgb::new(20, 46, 36)),
            Self::BlackironMines => (-12.0, 0.20, 0.022, Rgb::new(48, 24, 16)),
            Self::SunkenCathedral | Self::AureliaSanctum => (-10.0, 0.22, 0.024, Rgb::new(22, 34, 62)),
            Self::AshenUnderdark => (-22.0, 0.18, 0.020, Rgb::new(24, 30, 68)),
            _ => (12.0, 0.20, 0.012, Rgb::new(26, 30, 42)),
        }
    }

    pub const fn spawn_pos(self) -> Vec3 {
        match self {
            Self::AshenSanctuary => Vec3::new(0.0, 28.35, 2.0),
            Self::TorchProcessional => Vec3::new(0.0, 28.0, 34.0),
            Self::FrostpeakOverlook => Vec3::new(0.0, 28.0, 100.0),
            Self::AshenvaleTown => Vec3::new(-4.0, 12.0, 146.0),
            Self::WhisperingWoods => Vec3::new(42.0, 12.0, 138.0),
            Self::MirewatchHamlet => Vec3::new(-90.0, 2.35, 149.0),
            Self::IronhearthCamp => Vec3::new(-76.0, -12.0, 82.0),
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
            Self::RootboundBarrow => Vec3::new(102.0, 6.0, 138.0),
            Self::SunkenAqueduct => Vec3::new(-64.0, 2.0, 143.0),
            Self::ClockworkSpire => Vec3::new(-60.0, 14.0, 250.0),
            Self::BelfryApex => Vec3::new(-50.0, 42.0, 279.0),
            Self::CanopyHollow => Vec3::new(70.0, 12.0, 114.0),
            Self::BlackironMines => Vec3::new(-26.0, 12.0, 114.0),
            Self::SunkenCathedral => Vec3::new(-118.0, -10.0, 190.0),
            Self::AureliaSanctum => Vec3::new(-134.0, -10.0, 192.0),
            Self::AshenUnderdark => Vec3::new(0.0, -22.0, 28.0),
            // Open world: see `world_hiemal` (local site coordinates + open world origin).
            Self::PantheonMirror => Vec3::new(6844.0, 265.85, -881.6),
            Self::HautcolMonastery => Vec3::new(6772.0, 150.0, -728.0),
            Self::PassFort => Vec3::new(6915.0, 64.0, -556.0),
            Self::PassFortKeep => Vec3::new(6962.0, 70.0, -521.0),
            Self::OwDungeon | Self::BossArena => Vec3::new(6844.0, 265.85, -881.6),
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
pub struct StairMeta {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub y0: f32,
    pub y1: f32,
    pub axis: RampAxis,
    pub steps: usize,
    pub material: u8,
}

impl StairMeta {
    #[inline]
    pub fn contains_xz(&self, x: f32, z: f32) -> bool {
        x >= self.min_x && x <= self.max_x && z >= self.min_z && z <= self.max_z
    }

    #[inline]
    pub fn visual_height_at(&self, x: f32, z: f32) -> Option<f32> {
        if !self.contains_xz(x, z) {
            return None;
        }
        let t_raw = match self.axis {
            RampAxis::AlongX => ((x - self.min_x) / (self.max_x - self.min_x).max(0.01)).clamp(0.0, 1.0),
            RampAxis::AlongZ => ((z - self.min_z) / (self.max_z - self.min_z).max(0.01)).clamp(0.0, 1.0),
            RampAxis::Flat => return Some(self.y0),
        };
        let (y_lo, y_hi, t_up) = if self.y1 >= self.y0 {
            (self.y0, self.y1, t_raw)
        } else {
            (self.y1, self.y0, 1.0 - t_raw)
        };
        let n = self.steps.max(1);
        let step_y = (y_hi - y_lo) / n as f32;
        let idx = ((t_up * n as f32).floor() as usize).min(n - 1);
        Some(y_lo + (idx as f32) * step_y)
    }

    #[inline]
    pub fn walk_height_at(&self, x: f32, z: f32) -> Option<f32> {
        if !self.contains_xz(x, z) {
            return None;
        }
        match self.axis {
            RampAxis::Flat => Some(self.y0),
            RampAxis::AlongX => {
                let t = ((x - self.min_x) / (self.max_x - self.min_x).max(0.01)).clamp(0.0, 1.0);
                Some(self.y0 + (self.y1 - self.y0) * t)
            }
            RampAxis::AlongZ => {
                let t = ((z - self.min_z) / (self.max_z - self.min_z).max(0.01)).clamp(0.0, 1.0);
                Some(self.y0 + (self.y1 - self.y0) * t)
            }
        }
    }

    #[inline]
    pub fn riser_height(&self) -> f32 {
        (self.y1 - self.y0).abs() / (self.steps.max(1) as f32)
    }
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
    pub material: u8,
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
            material: MAT_STONE,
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
            material: MAT_STONE,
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
            material: MAT_STONE,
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

    #[inline]
    pub fn normal(&self) -> Vec3 {
        match self.axis {
            RampAxis::Flat => Vec3::Y,
            RampAxis::AlongX => {
                let slope = (self.y1 - self.y0) / (self.max_x - self.min_x).max(0.01);
                Vec3::new(-slope, 1.0, 0.0).normalize_or(Vec3::Y)
            }
            RampAxis::AlongZ => {
                let slope = (self.y1 - self.y0) / (self.max_z - self.min_z).max(0.01);
                Vec3::new(0.0, 1.0, -slope).normalize_or(Vec3::Y)
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WallAabb {
    pub min: Vec3,
    pub max: Vec3,
    pub blocks_while_shortcut_locked: Option<usize>,
    pub fog_gate_boss: Option<usize>,
    pub blocks_while_wall_intact: Option<usize>,
    pub blocks_while_tavern_room_locked: Option<usize>,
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
    /// Anything a chest can hold (smithing ore veins, capes, ...).
    Loot(crate::game::loot::LootReward),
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
    /// When > 0 the platform circles `pos_a` at this radius (`speed` in rad/s) instead
    /// of shuttling between `pos_a` and `pos_b`.
    pub orbit_radius: f32,
}

impl MovingPlatform {
    #[inline]
    pub fn pos_at(&self, time: f32) -> Vec3 {
        if self.orbit_radius > 0.0 {
            let a = time * self.speed + self.phase_offset;
            return self.pos_a + Vec3::new(a.cos(), 0.0, a.sin()) * self.orbit_radius;
        }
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
    RollingBoulder,
    FlameSweeper,
    DropCageTrap,
    TripwireArrowVolley,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrumbleState {
    Intact,
    Shaking { timer: f32 },
    Collapsed { respawn: f32 },
}

/// Dynamic crumbling stone/plank floor that shudders when stepped on, collapses into
/// a pit or hidden crypt, and respawns after a cooldown or Iron Spike Tomb rest.
#[derive(Debug, Clone)]
pub struct CrumblingFloor {
    pub id: usize,
    pub zone: ZoneId,
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub surface_y: f32,
    pub collapse_delay: f32,
    pub respawn_delay: f32,
    pub is_wood: bool,
    pub is_secret_drop: bool,
    pub state: CrumbleState,
}

impl CrumblingFloor {
    #[inline]
    pub fn contains_xz(&self, x: f32, z: f32, pad: f32) -> bool {
        x >= self.min_x - pad
            && x <= self.max_x + pad
            && z >= self.min_z - pad
            && z <= self.max_z + pad
    }

    #[inline]
    pub fn is_walkable(&self) -> bool {
        !matches!(self.state, CrumbleState::Collapsed { .. })
    }

    #[inline]
    pub fn center(&self) -> Vec3 {
        Vec3::new(
            (self.min_x + self.max_x) * 0.5,
            self.surface_y,
            (self.min_z + self.max_z) * 0.5,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoleKind {
    Timber = 0,
    IronPipe = 1,
    Vine = 2,
    TemplePillar = 3,
}

/// Vertical pole the player can climb up, orbit around, pole-vault off, or fast-slide down.
#[derive(Debug, Clone)]
pub struct ClimbPole {
    pub id: usize,
    pub zone: ZoneId,
    pub x: f32,
    pub z: f32,
    pub bottom_y: f32,
    pub top_y: f32,
    pub radius: f32,
    pub kind: PoleKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimbKind {
    WoodLadder,
    IronLadder,
    MossyRockWall,
    IvyCastleWall,
    IronChainNet,
}

impl ClimbKind {
    #[inline]
    pub fn is_ladder(self) -> bool {
        matches!(self, Self::WoodLadder | Self::IronLadder)
    }
}

/// Climbable ladder or 2D climbing wall (mossy handholds, ivy castle wall, iron chain-net).
#[derive(Debug, Clone)]
pub struct ClimbSurface {
    pub id: usize,
    pub zone: ZoneId,
    /// Bottom-center position on the wall face.
    pub origin: Vec3,
    /// Unit outward normal (pointing toward the climber).
    pub normal: Vec3,
    pub width: f32,
    pub bottom_y: f32,
    pub top_y: f32,
    pub kind: ClimbKind,
    pub requires_shortcut: Option<usize>,
}

impl ClimbSurface {
    #[inline]
    pub fn right_axis(&self) -> Vec3 {
        Vec3::Y.cross(self.normal).normalize_or_zero()
    }

    #[inline]
    pub fn world_pos(&self, u_offset: f32, y: f32) -> Vec3 {
        let right = self.right_axis();
        let half_w = (self.width * 0.5 - 0.25).max(0.0);
        let u = u_offset.clamp(-half_w, half_w);
        Vec3::new(
            self.origin.x + right.x * u + self.normal.x * 0.52,
            y.clamp(self.bottom_y, self.top_y),
            self.origin.z + right.z * u + self.normal.z * 0.52,
        )
    }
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
pub struct TrapLever {
    pub id: usize,
    pub zone: ZoneId,
    pub pos: Vec3,
    pub yaw: f32,
    pub label: &'static str,
    pub linked_traps: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct StaticChunk {
    pub center: Vec3,
    pub radius: f32,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub mask: u64,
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
    ClimbPole(usize),
    ClimbSurface(usize),
    TrapLever(usize),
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
    /// Progression-gated meshes without a static mask bit (drawn as dynamic geometry).
    pub toggle_props: Vec<ToggleProp>,
    /// Phase E: wind gusts and springboards.
    pub mechanics: Vec<crate::game::mechanics::MechanicZone>,
    /// Phase E: rising and falling water / lava basins.
    pub tides: Vec<crate::game::mechanics::Tide>,
    /// Game clock mirrored for time-varying queries (f32 bits).
    pub clock: std::sync::atomic::AtomicU32,
    /// Named open-world areas (smallest containing one wins).
    pub locations: Vec<Location>,
    /// Procedural open world (terrain heightfield, scatter colliders, water) placed beside
    /// the legacy hand-built world. Physics queries inside its footprint go here.
    pub open_world: Option<std::sync::Arc<crate::game::open_world::OpenWorld>>,
    pub surfaces: Vec<WalkSurface>,
    pub terrains: Vec<TerrainPatch>,
    pub walk_tris: Vec<WalkTri>,
    pub stairs_meta: Vec<StairMeta>,
    pub walls: Vec<WallAabb>,
    pub wall_obbs: Vec<WallObb>,
    pub wall_cyls: Vec<WallCylinder>,
    pub water_zones: Vec<WaterZone>,
    pub lava_zones: Vec<LavaZone>,
    pub collision_grid: CollisionGrid,
    /// Collision grid over the open world footprint (its buildings).
    pub ow_collision_grid: CollisionGrid,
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
    pub trap_levers: Vec<TrapLever>,
    pub crumbling_floors: Vec<CrumblingFloor>,
    pub climb_poles: Vec<ClimbPole>,
    pub climb_surfaces: Vec<ClimbSurface>,
    pub chimney_positions: Vec<Vec3>,
    pub hearth_positions: Vec<Vec3>,
    pub prop_footprints: Vec<(&'static str, Vec3, f32)>,
    pub static_chunks: Vec<StaticChunk>,
    pub static_rt_tris: Vec<RtSourceTri>,
    pub static_lights: Vec<PointLight>,
    pub tomb_lid_close: [f32; TOMB_COUNT],
    pub unlocked_tavern_rooms: [bool; crate::game::save::TAVERN_ROOM_COUNT],
    pub npc_hidden: [bool; crate::game::npcs::NPC_COUNT],
    pub drawbridge_mesh_bounds: Option<(Vec3, Vec3)>,
}

pub(crate) struct WorldBuilder {
    pub(crate) surfaces: Vec<WalkSurface>,
    pub(crate) terrains: Vec<TerrainPatch>,
    pub(crate) walk_tris: Vec<WalkTri>,
    pub(crate) stairs_meta: Vec<StairMeta>,
    pub(crate) walls: Vec<WallAabb>,
    pub(crate) wall_obbs: Vec<WallObb>,
    pub(crate) wall_cyls: Vec<WallCylinder>,
    pub(crate) water_zones: Vec<WaterZone>,
    pub(crate) lava_zones: Vec<LavaZone>,
    pub(crate) crumbling_floors: Vec<CrumblingFloor>,
    pub(crate) climb_poles: Vec<ClimbPole>,
    pub(crate) climb_surfaces: Vec<ClimbSurface>,
    pub(crate) chimney_positions: Vec<Vec3>,
    pub(crate) hearth_positions: Vec<Vec3>,
    pub(crate) prop_footprints: Vec<(&'static str, Vec3, f32)>,
    pub(crate) static_chunks: Vec<StaticChunk>,
    pub(crate) static_rt_tris: Vec<RtSourceTri>,
    pub(crate) static_lights: Vec<PointLight>,
    pub(crate) drawbridge_mesh_bounds: Option<(Vec3, Vec3)>,
    pub(crate) toggle_props: Vec<ToggleProp>,
    pub(crate) locations: Vec<Location>,
    pub(crate) platforms: Vec<MovingPlatform>,
    /// Open-world treasure chests (dungeon treasuries, vaults, caches): appended after
    /// the legacy chests, ids assigned in build order.
    pub(crate) extra_chests: Vec<crate::game::loot::WorldChest>,
    /// Open-world illusory walls (secret vaults), indices from [`FIRST_OW_WALL`].
    pub(crate) extra_walls: Vec<DestroyableWallPoint>,
    /// Dungeon room furniture placed once everything else stands (skipped where it would
    /// overlap another prop): `(prop kind, position, yaw, theme)`.
    pub(crate) pending_furniture: Vec<(u8, Vec3, f32, crate::game::world_kit::Theme)>,
    pub(crate) mechanics: Vec<crate::game::mechanics::MechanicZone>,
    pub(crate) tides: Vec<crate::game::mechanics::Tide>,
}

impl WorldBuilder {
    fn new() -> Self {
        Self {
            surfaces: Vec::with_capacity(220),
            terrains: Vec::with_capacity(8),
            walk_tris: Vec::with_capacity(512),
            stairs_meta: Vec::with_capacity(64),
            walls: Vec::with_capacity(560),
            wall_obbs: Vec::with_capacity(128),
            wall_cyls: Vec::with_capacity(160),
            water_zones: Vec::with_capacity(16),
            lava_zones: Vec::with_capacity(16),
            crumbling_floors: Vec::with_capacity(32),
            climb_poles: Vec::with_capacity(32),
            climb_surfaces: Vec::with_capacity(36),
            chimney_positions: Vec::with_capacity(16),
            hearth_positions: Vec::with_capacity(16),
            prop_footprints: Vec::with_capacity(256),
            static_chunks: Vec::with_capacity(900),
            static_rt_tris: Vec::with_capacity(120_000),
            static_lights: Vec::with_capacity(420),
            drawbridge_mesh_bounds: None,
            toggle_props: Vec::new(),
            locations: Vec::new(),
            platforms: Vec::new(),
            extra_chests: Vec::new(),
            extra_walls: Vec::new(),
            pending_furniture: Vec::new(),
            mechanics: Vec::new(),
            tides: Vec::new(),
        }
    }

    /// Pushes a progression-gated mesh: static with its mask bit when one exists, otherwise
    /// as a dynamic toggle prop.
    pub(crate) fn push_toggle_mesh(&mut self, mut tris: Vec<Triangle3D>, mat: Mat4, cond: ToggleCond) {
        if let Some(bit) = cond.mask_bit() {
            self.push_mesh(tris, mat, bit);
            return;
        }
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
        }
        self.toggle_props.push(ToggleProp {
            cond,
            center: (min + max) * 0.5,
            radius: ((max - min).length() * 0.5).max(1.0),
            tris,
        });
    }

    /// Places a furniture/prop mesh with a rotation-aware solid AABB collider and records
    /// its footprint for automated zero-overlap verification.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_prop_box_collided(
        &mut self,
        label: &'static str,
        tris: Vec<Triangle3D>,
        pos: Vec3,
        yaw: f32,
        half_x: f32,
        height: f32,
        half_z: f32,
    ) {
        self.push_mesh(
            tris,
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        let c = yaw.cos().abs();
        let s = yaw.sin().abs();
        let hx = (half_x * c + half_z * s).max(0.18);
        let hz = (half_x * s + half_z * c).max(0.18);
        self.push_wall_aabb(
            Vec3::new(pos.x - hx, pos.y, pos.z - hz),
            Vec3::new(pos.x + hx, pos.y + height.max(0.5), pos.z + hz),
            None,
            None,
            None,
            false,
        );
        self.prop_footprints.push((label, pos, hx.min(hz).max(0.25)));
    }

    /// Places a cylindrical/trunk prop (tree, barrel, well, torch post, streetlamp, campfire)
    /// with a true cylindrical collider and records its footprint for overlap verification.
    pub(crate) fn add_prop_cyl_collided(
        &mut self,
        label: &'static str,
        tris: Vec<Triangle3D>,
        pos: Vec3,
        yaw: f32,
        radius: f32,
        height: f32,
    ) {
        self.push_mesh(
            tris,
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        let r = radius.max(0.16);
        self.wall_cyls.push(WallCylinder {
            center_xz: Vec2::new(pos.x, pos.z),
            radius: r,
            min_y: pos.y,
            max_y: pos.y + height.max(0.5),
            blocks_camera_only: false,
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
            blocks_while_wall_intact: None,
        });
        self.prop_footprints.push((label, pos, r));
    }

    #[allow(dead_code)]
    pub(crate) fn add_terrain_patch(&mut self, patch: TerrainPatch, skirt_depth: f32) {
        let tris = patch.build_mesh(skirt_depth);
        self.push_mesh(tris, Mat4::IDENTITY, MASK_STATIC);
        self.terrains.push(patch);
    }

    pub(crate) fn terrain_height_at(&self, x: f32, z: f32, default_y: f32) -> f32 {
        self.terrains
            .iter()
            .filter_map(|t| t.sample(x, z).map(|(y, _, _, _)| y))
            .next()
            .unwrap_or(default_y)
    }

    #[allow(dead_code)]
    pub(crate) fn add_walk_tri(&mut self, tri: WalkTri) {
        self.walk_tris.push(tri);
    }

    #[allow(dead_code)]
    pub(crate) fn add_wall_obb(&mut self, obb: WallObb) {
        self.wall_obbs.push(obb);
    }

    #[allow(dead_code)]
    pub(crate) fn add_wall_cyl(&mut self, cyl: WallCylinder) {
        self.wall_cyls.push(cyl);
    }

    #[allow(dead_code)]
    pub(crate) fn add_lava_zone(&mut self, lz: LavaZone) {
        self.lava_zones.push(lz);
    }

    pub(crate) fn push_mesh(&mut self, mut tris: Vec<Triangle3D>, mat: Mat4, mask: u64) {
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
        let radius = ((max - min).length() * 0.5).max(compute_bounding_radius(&tris)).max(1.0);
        self.static_chunks.push(StaticChunk {
            center,
            radius,
            bounds_min: min,
            bounds_max: max,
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
            blocks_while_tavern_room_locked: None,
            blocks_camera_only: camera_only,
        });
    }

    pub(crate) fn add_solid_wall(
        &mut self,
        x0: f32,
        x1: f32,
        y0: f32,
        y1: f32,
        z0: f32,
        z1: f32,
        color: Rgb,
        material: u8,
        mask: u64,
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

    pub(crate) fn add_parapet(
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

    pub(crate) fn add_ceiling_slab(&mut self, x0: f32, x1: f32, y_bot: f32, y_top: f32, z0: f32, z1: f32, color: Rgb) {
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
    pub(crate) fn add_doorway_wall_z(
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
            self.push_toggle_mesh(
                build_iron_gate(dw, door_h, 0.0),
                Mat4::from_translation(Vec3::new(dcx, y_base, z)),
                ToggleCond::ShortcutLocked(sc),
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
            self.push_toggle_mesh(
                build_fog_gate(dw, door_h),
                Mat4::from_translation(Vec3::new(dcx, y_base, z)),
                ToggleCond::BossAlive(bidx),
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
    pub(crate) fn add_doorway_wall_x(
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
            self.push_toggle_mesh(build_iron_gate(dw, door_h, 0.0), rot, ToggleCond::ShortcutLocked(sc));
            self.push_wall_aabb(
                Vec3::new(x - ht, y_base, door_z0),
                Vec3::new(x + ht, y_base + door_h, door_z1),
                Some(sc),
                None,
                None,
                false,
            );
        } else if let Some(bidx) = fog_boss {
            self.push_toggle_mesh(build_fog_gate(dw, door_h), rot, ToggleCond::BossAlive(bidx));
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
    pub(crate) fn add_floor_flat(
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
        mask: u64,
    ) {
        let mut s = WalkSurface::flat(x0, x1, z0, z1, y, zone);
        s.material = material;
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

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_floor(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y: f32,
        color: Rgb,
        material: u8,
        zone: ZoneId,
    ) {
        self.add_floor_flat(x0, x1, z0, z1, y, zone, color, material, None, None, MASK_STATIC);
    }

    #[inline]
    fn infer_stair_material(zone: ZoneId, color: Rgb) -> u8 {
        if color.r > 200 && color.b > 220 {
            MAT_SNOW
        } else if color.b > 210 && color.g > 180 {
            MAT_ICE
        } else if matches!(zone, ZoneId::RustCloister | ZoneId::ClockworkSpire | ZoneId::BelfryApex) {
            MAT_METAL
        } else if matches!(
            zone,
            ZoneId::SunkenBasin
                | ZoneId::SunkenVaults
                | ZoneId::SunkenCathedral
                | ZoneId::SunkenAqueduct
                | ZoneId::AshenSanctuary
                | ZoneId::SepulcherNave
        ) {
            MAT_WET_STONE
        } else {
            MAT_STONE
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_dungeon_ramp_z(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_min_z: f32,
        y_max_z: f32,
        color: Rgb,
        material: u8,
        zone: ZoneId,
    ) {
        self.add_ramp_z_mat(x0, x1, z0, z1, y_min_z, y_max_z, zone, color, material, 0.0, false, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_dungeon_ramp_x(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_min_x: f32,
        y_max_x: f32,
        color: Rgb,
        material: u8,
        zone: ZoneId,
    ) {
        self.add_ramp_x_mat(x0, x1, z0, z1, y_min_x, y_max_x, zone, color, material, 0.0, false);
    }

    /// Exact-aligned sloped staircase/ramp along Z with flush left/right parapet walls.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_ramp_z(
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
        let mat = Self::infer_stair_material(zone, color);
        self.add_ramp_z_mat(
            x0, x1, z0, z1, y_min_z, y_max_z, zone, color, mat, wall_h, enclosed_roof, requires_shortcut,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn add_ramp_z_mat(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_min_z: f32,
        y_max_z: f32,
        zone: ZoneId,
        color: Rgb,
        material: u8,
        wall_h: f32,
        enclosed_roof: bool,
        requires_shortcut: Option<usize>,
    ) {
        let mut s = WalkSurface::ramp_z(x0, x1, z0, z1, y_min_z, y_max_z, zone);
        s.material = material;
        s.requires_shortcut = requires_shortcut;
        self.surfaces.push(s);

        let w = (x1 - x0).abs();
        let len = (z1 - z0).abs();
        let cx = (x0 + x1) * 0.5;
        let dy = y_max_z - y_min_z;
        let steps = ((dy.abs() / 0.24).ceil() as usize).clamp(3, 72);
        self.stairs_meta.push(StairMeta {
            min_x: x0.min(x1),
            max_x: x0.max(x1),
            min_z: z0.min(z1),
            max_z: z0.max(z1),
            y0: y_min_z,
            y1: y_max_z,
            axis: RampAxis::AlongZ,
            steps,
            material,
        });
        if dy >= 0.0 {
            self.push_mesh(
                build_staircase(w, dy.max(0.15), len, steps, color, material),
                Mat4::from_translation(Vec3::new(cx, y_min_z, z0)),
                MASK_STATIC,
            );
        } else {
            let rot = Mat4::from_translation(Vec3::new(cx, y_max_z, z1))
                * Mat4::from_rotation_y(std::f32::consts::PI);
            self.push_mesh(
                build_staircase(w, (-dy).max(0.15), len, steps, color, material),
                rot,
                MASK_STATIC,
            );
        }

        // Left & right guard walls / sloped parapets following the ramp elevation
        let y_lo = y_min_z.min(y_max_z) - 0.5;
        let y_hi = y_min_z.max(y_max_z) + wall_h;
        if wall_h > 0.2 {
            if enclosed_roof {
                self.add_solid_wall(
                    x0 - 0.9, x0, y_lo, y_hi, z0, z1, color.scale(0.88), material, MASK_STATIC, None, None, None,
                );
                self.add_solid_wall(
                    x1, x1 + 0.9, y_lo, y_hi, z0, z1, color.scale(0.88), material, MASK_STATIC, None, None, None,
                );
            } else {
                let segs = ((len / 3.5).ceil() as usize).clamp(3, 10);
                for k in 0..segs {
                    let t0 = k as f32 / segs as f32;
                    let t1 = (k + 1) as f32 / segs as f32;
                    let sz0 = z0 + (z1 - z0) * t0;
                    let sz1 = z0 + (z1 - z0) * t1;
                    let sy0 = y_min_z + (y_max_z - y_min_z) * t0;
                    let sy1 = y_min_z + (y_max_z - y_min_z) * t1;
                    let seg_bot = sy0.min(sy1) - 0.55;
                    let seg_top = sy0.max(sy1) + wall_h;
                    self.add_solid_wall(
                        x0 - 0.85, x0, seg_bot, seg_top, sz0, sz1, color.scale(0.88), material, MASK_STATIC, None, None, None,
                    );
                    self.add_solid_wall(
                        x1, x1 + 0.85, seg_bot, seg_top, sz0, sz1, color.scale(0.88), material, MASK_STATIC, None, None, None,
                    );
                }
            }
        }
        if enclosed_roof {
            self.add_ceiling_slab(x0 - 0.9, x1 + 0.9, y_hi - 0.6, y_hi + 0.6, z0, z1, color.scale(0.72));
        }
    }

    /// Exact-aligned sloped staircase/ramp along X with flush north/south parapet walls.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_ramp_x(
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
        let mat = Self::infer_stair_material(zone, color);
        self.add_ramp_x_mat(x0, x1, z0, z1, y_min_x, y_max_x, zone, color, mat, wall_h, enclosed_roof);
    }

    #[allow(clippy::too_many_arguments)]
    fn add_ramp_x_mat(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_min_x: f32,
        y_max_x: f32,
        zone: ZoneId,
        color: Rgb,
        material: u8,
        wall_h: f32,
        enclosed_roof: bool,
    ) {
        let mut s = WalkSurface::ramp_x(x0, x1, z0, z1, y_min_x, y_max_x, zone);
        s.material = material;
        self.surfaces.push(s);

        let len = (x1 - x0).abs();
        let w = (z1 - z0).abs();
        let cz = (z0 + z1) * 0.5;
        let dy = y_max_x - y_min_x;
        let steps = ((dy.abs() / 0.24).ceil() as usize).clamp(3, 72);
        self.stairs_meta.push(StairMeta {
            min_x: x0.min(x1),
            max_x: x0.max(x1),
            min_z: z0.min(z1),
            max_z: z0.max(z1),
            y0: y_min_x,
            y1: y_max_x,
            axis: RampAxis::AlongX,
            steps,
            material,
        });
        if dy >= 0.0 {
            let rot = Mat4::from_translation(Vec3::new(x0, y_min_x, cz))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
            self.push_mesh(
                build_staircase(w, dy.max(0.15), len, steps, color, material),
                rot,
                MASK_STATIC,
            );
        } else {
            let rot = Mat4::from_translation(Vec3::new(x1, y_max_x, cz))
                * Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            self.push_mesh(
                build_staircase(w, (-dy).max(0.15), len, steps, color, material),
                rot,
                MASK_STATIC,
            );
        }

        let y_lo = y_min_x.min(y_max_x) - 0.5;
        let y_hi = y_min_x.max(y_max_x) + wall_h;
        if wall_h > 0.2 {
            if enclosed_roof {
                self.add_solid_wall(
                    x0, x1, y_lo, y_hi, z0 - 0.9, z0, color.scale(0.88), material, MASK_STATIC, None, None, None,
                );
                self.add_solid_wall(
                    x0, x1, y_lo, y_hi, z1, z1 + 0.9, color.scale(0.88), material, MASK_STATIC, None, None, None,
                );
            } else {
                let segs = ((len / 3.5).ceil() as usize).clamp(3, 10);
                for k in 0..segs {
                    let t0 = k as f32 / segs as f32;
                    let t1 = (k + 1) as f32 / segs as f32;
                    let sx0 = x0 + (x1 - x0) * t0;
                    let sx1 = x0 + (x1 - x0) * t1;
                    let sy0 = y_min_x + (y_max_x - y_min_x) * t0;
                    let sy1 = y_min_x + (y_max_x - y_min_x) * t1;
                    let seg_bot = sy0.min(sy1) - 0.55;
                    let seg_top = sy0.max(sy1) + wall_h;
                    self.add_solid_wall(
                        sx0, sx1, seg_bot, seg_top, z0 - 0.85, z0, color.scale(0.88), material, MASK_STATIC, None, None, None,
                    );
                    self.add_solid_wall(
                        sx0, sx1, seg_bot, seg_top, z1, z1 + 0.85, color.scale(0.88), material, MASK_STATIC, None, None, None,
                    );
                }
            }
        }
        if enclosed_roof {
            self.add_ceiling_slab(x0, x1, y_hi - 0.6, y_hi + 0.6, z0 - 0.9, z1 + 0.9, color.scale(0.72));
        }
    }

    pub(crate) fn add_pillar_collided(&mut self, pos: Vec3, radius: f32, height: f32, color: Rgb) {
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

    pub(crate) fn add_pantheon_column_collided(&mut self, pos: Vec3, radius: f32, height: f32, color: Rgb) {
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

    pub(crate) fn add_brazier_collided(&mut self, pos: Vec3, lit: bool, light_color: Rgb, radius: f32, intensity: f32) {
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

    pub(crate) fn add_tomb_collided(&mut self, pos: Vec3, yaw: f32) {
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

    pub(crate) fn add_dead_tree_collided(&mut self, pos: Vec3, height: f32, yaw: f32) {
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

    pub(crate) fn add_snow_pine_collided(&mut self, pos: Vec3, height: f32, yaw: f32) {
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

    pub(crate) fn add_gravestone_collided(&mut self, pos: Vec3, yaw: f32, scale: f32) {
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

    pub(crate) fn add_bookshelf_collided(&mut self, pos: Vec3, w: f32, h: f32, d: f32) {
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

    pub(crate) fn add_sarcophagus_collided(&mut self, pos: Vec3, yaw: f32, color: Rgb) {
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

    pub(crate) fn add_statue_collided(&mut self, pos: Vec3, yaw: f32, scale: f32, color: Rgb) {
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

    pub(crate) fn add_ballista_collided(&mut self, pos: Vec3, yaw: f32, color: Rgb) {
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

    pub(crate) fn add_hanging_cage(&mut self, ceiling_pos: Vec3, chain_len: f32) {
        self.push_mesh(
            build_hanging_cage(chain_len),
            Mat4::from_translation(ceiling_pos),
            MASK_STATIC,
        );
    }

    pub(crate) fn add_chandelier(&mut self, ceiling_pos: Vec3, chain_len: f32, flame_col: Rgb, radius: f32) {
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

    pub(crate) fn add_ruined_archway(&mut self, pos: Vec3, yaw: f32, span: f32, height: f32, color: Rgb) {
        self.push_mesh(
            build_ruined_archway(span, height, color),
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
    }

    pub(crate) fn add_climb_ladder_or_net(
        &mut self,
        zone: ZoneId,
        origin: Vec3,
        normal: Vec3,
        width: f32,
        bottom_y: f32,
        top_y: f32,
        kind: ClimbKind,
    ) {
        let id = self.climb_surfaces.len();
        let h = (top_y - bottom_y).max(1.5);
        let n = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
        let yaw = n.x.atan2(n.z);
        let mesh = match kind {
            ClimbKind::WoodLadder => crate::engine::props_mesh::build_ladder(h, width, false),
            ClimbKind::IronLadder => crate::engine::props_mesh::build_ladder(h, width, true),
            ClimbKind::MossyRockWall => crate::engine::props_mesh::build_climbable_wall_overlay(width, h, 0),
            ClimbKind::IvyCastleWall => crate::engine::props_mesh::build_climbable_wall_overlay(width, h, 1),
            ClimbKind::IronChainNet => crate::engine::props_mesh::build_climbable_wall_overlay(width, h, 2),
        };
        self.push_mesh(
            mesh,
            Mat4::from_translation(Vec3::new(origin.x, bottom_y, origin.z)) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
        self.climb_surfaces.push(ClimbSurface {
            id,
            zone,
            origin,
            normal: n,
            width,
            bottom_y,
            top_y,
            kind,
            requires_shortcut: None,
        });
    }
}

impl World3D {
    /// Collision grid cell at `(x, z)` (open world grid inside its footprint).
    #[inline]
    fn grid_cell(&self, x: f32, z: f32) -> Option<&crate::game::terrain::GridCell> {
        if self.ow_at(x, z).is_some() {
            self.ow_collision_grid.cell_at(x, z)
        } else {
            self.collision_grid.cell_at(x, z)
        }
    }

    /// The open world if world `(x, z)` lies inside its footprint.
    #[inline]
    pub fn ow_at(&self, x: f32, z: f32) -> Option<&crate::game::open_world::OpenWorld> {
        use crate::game::open_world::OpenWorld;
        self.open_world
            .as_deref()
            .filter(|_| OpenWorld::contains_xz(x, z))
    }

    /// Ray vs open-world terrain heightfield and scatter (trees/rocks) colliders.
    fn ow_raycast(
        ow: &crate::game::open_world::OpenWorld,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
    ) -> Option<f32> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO || max_dist <= 0.0 {
            return None;
        }
        let mut closest = max_dist;
        let mut hit = false;
        // Scatter colliders along the ray (bounded search radius).
        let reach = max_dist.min(96.0);
        let mid = origin + dir * (reach * 0.5);
        let mut cyls = Vec::new();
        ow.colliders_near(mid.x, mid.z, reach * 0.5 + 1.0, &mut cyls);
        for c in &cyls {
            if let Some(t) = c.raycast(origin, dir, closest) {
                closest = t;
                hit = true;
            }
        }
        // Heightfield march with bisection refinement.
        let step = (closest / 96.0).clamp(0.25, 2.0);
        let above = |t: f32| -> Option<f32> {
            let p = origin + dir * t;
            ow.sample(p.x, p.z).map(|s| p.y - s.height)
        };
        let mut t0 = 0.0f32;
        let Some(d0) = above(0.0) else {
            return hit.then_some(closest);
        };
        if d0 < -3.0 {
            // Deep below the terrain (sealed underground dungeons): ignore the surface.
            return hit.then_some(closest);
        }
        if d0 < 0.0 {
            return Some(0.02);
        }
        let mut t = step;
        while t <= closest {
            let Some(d) = above(t) else { break };
            if d < 0.0 {
                let (mut a, mut b) = (t0, t);
                for _ in 0..8 {
                    let m = 0.5 * (a + b);
                    if above(m).map_or(true, |dm| dm < 0.0) {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                return Some(a.max(0.02));
            }
            t0 = t;
            t += step;
        }
        hit.then_some(closest)
    }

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

        // 4 Radial Dry Marble Stepping Causeways slicing through the Reflecting Pool (Leyndell / Raya Lucaria motif!)
        // Slightly above water (Y=28.20 vs water 28.12) while leaving all 4 open pool quadrants wadeable for ripples!
        b.add_floor_flat(-2.2, 2.2, 7.0, 22.8, 28.20, ZoneId::AshenSanctuary, marble.scale(0.96), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-2.2, 2.2, -22.8, -7.0, 28.20, ZoneId::AshenSanctuary, marble.scale(0.96), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(7.0, 22.8, -2.2, 2.2, 28.20, ZoneId::AshenSanctuary, marble.scale(0.96), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-22.8, -7.0, -2.2, 2.2, 28.20, ZoneId::AshenSanctuary, marble.scale(0.96), MAT_WET_STONE, None, None, MASK_STATIC);

        // Grand South Memorial Sanctuary Alcove overlooking the Reflecting Pool & Tomb #0
        b.push_mesh(
            build_gothic_arch(9.5, 10.5, 1.4, marble.scale(0.92)),
            Mat4::from_translation(Vec3::new(0.0, 28.0, -21.2)),
            MASK_STATIC,
        );
        b.add_statue_collided(Vec3::new(0.0, 28.20, -19.2), 0.0, 1.9, marble);
        b.add_brazier_collided(Vec3::new(-4.8, 28.0, -18.5), true, Rgb::PALE_FLAME, 18.0, 1.85);
        b.add_brazier_collided(Vec3::new(4.8, 28.0, -18.5), true, Rgb::PALE_FLAME, 18.0, 1.85);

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
            // Keep North Portal (X:-6..+6, Z>+15), West Lift (X<-15, Z:-3..+3), and East Cloister (X>+15, Z:-5.5..+5.5) clear
            let clear_north = cz > 15.0 && cx.abs() < 6.8;
            let clear_west = cx < -15.0 && cz.abs() < 3.8;
            let clear_east = cx > 15.0 && cz.abs() < 5.5;
            if !clear_north && !clear_west && !clear_east {
                b.add_pantheon_column_collided(Vec3::new(cx, 28.0, cz), 0.85, 13.5, marble);
            }
            let rib_rot = Mat4::from_translation(Vec3::new(0.0, 28.0, 0.0)) * Mat4::from_rotation_y(-a);
            b.push_mesh(
                build_pantheon_dome_rib(21.5, 7.5, 13.5, 21.0, 0.95, marble.scale(0.9)),
                rib_rot,
                MASK_STATIC,
            );
        }

        // Solid Perimeter Pantheon Walls (North Portal X:-6..+6, West Lift Z:-3..+3, East Cloister Portal Z:-5..+5!)
        b.add_solid_wall(-23.8, 23.8, 28.0, 41.5, -23.8, -23.0, marble.scale(0.82), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_x(23.4, -23.8, 23.8, -5.0, 5.0, 28.0, 13.5, 8.2, 0.8, marble.scale(0.82), MAT_STONE, None, None, None);
        b.add_doorway_wall_z(23.4, -23.8, 23.8, -6.0, 6.0, 28.0, 13.5, 8.5, 0.8, marble.scale(0.86), MAT_STONE, None, None, None);
        b.add_doorway_wall_x(-23.4, -23.8, 23.8, -3.0, 3.0, 28.0, 13.5, 5.5, 0.8, marble.scale(0.86), MAT_STONE, Some(3), None, None);

        // NEW: PANTHEON EAST REFLECTING CLOISTER & TRIAL GAUNTLET HALL (X: +23..+54, Z: -36..+20, Y=28.0)
        b.add_floor_flat(23.0, 54.0, -20.0, 20.0, 28.0, ZoneId::AshenSanctuary, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(26.0, 50.0, -36.0, -20.0, 28.0, ZoneId::AshenSanctuary, marble.scale(0.85), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(54.0, 54.8, 28.0, 38.0, -20.8, 20.8, marble.scale(0.80), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(23.0, 54.8, 28.0, 38.0, 20.0, 20.8, marble.scale(0.80), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_z(-20.4, 23.0, 54.8, 34.0, 42.0, 28.0, 10.0, 6.4, 0.8, marble.scale(0.82), MAT_STONE, None, None, None);
        b.add_solid_wall(25.2, 26.0, 28.0, 38.0, -36.8, -20.0, marble.scale(0.80), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(50.0, 50.8, 28.0, 38.0, -36.8, -20.0, marble.scale(0.80), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(25.2, 50.8, 28.0, 38.0, -36.8, -36.0, marble.scale(0.80), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(26.0, 50.0, 37.2, 38.2, -36.0, -20.0, marble.scale(0.7));
        // Walled Gothic Trial Gauntlet Corridor (X: 34.4..41.6) so spikes & sawblades span WALL-TO-WALL (no cheesing around left/right!)
        b.add_solid_wall(33.4, 34.4, 28.0, 37.2, -34.0, -20.4, marble.scale(0.84), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(41.6, 42.6, 28.0, 37.2, -34.0, -20.4, marble.scale(0.84), MAT_STONE, MASK_STATIC, None, None, None);
        // Cloister reflecting pools, sentinel statues & blazing gothic chandeliers
        b.push_mesh(build_water_quad(26.0, 7.0, water_col), Mat4::from_translation(Vec3::new(38.5, 28.12, 14.5)), MASK_STATIC);
        b.push_mesh(build_water_quad(26.0, 7.0, water_col), Mat4::from_translation(Vec3::new(38.5, 28.12, -14.5)), MASK_STATIC);
        b.water_zones.push(WaterZone { min_x: 25.5, max_x: 51.5, min_z: 11.0, max_z: 18.0, surface_y: 28.12, exclude_circle: None });
        b.water_zones.push(WaterZone { min_x: 25.5, max_x: 51.5, min_z: -18.0, max_z: -11.0, surface_y: 28.12, exclude_circle: None });
        for &(sx, sz, yaw) in &[
            (30.0, 8.0, std::f32::consts::PI),
            (46.0, 8.0, std::f32::consts::PI),
            (30.0, -8.0, 0.0),
            (46.0, -8.0, 0.0),
        ] {
            b.add_statue_collided(Vec3::new(sx, 28.0, sz), yaw, 1.35, marble);
        }
        b.add_chandelier(Vec3::new(38.0, 37.2, -28.0), 3.6, Rgb::EMBER, 18.0);
        b.add_ruined_archway(Vec3::new(38.0, 28.0, 0.0), std::f32::consts::FRAC_PI_2, 10.0, 8.5, marble);
        b.add_brazier_collided(Vec3::new(50.0, 28.0, 0.0), true, Rgb::PALE_FLAME, 18.0, 1.8);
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

        // Pantheon Circular Clerestory Drum + Coffered Rotunda Dome + Grounding Cliff Skirt
        let (drum_tris, _) = crate::engine::mesh_curves::build_cylindrical_wall_ring(
            Vec3::new(0.0, 36.5, 0.0),
            20.5,
            22.8,
            5.5,
            24,
            &[],
            marble.scale(0.92),
            MAT_CARVED_MARBLE,
        );
        b.push_mesh(drum_tris, Mat4::IDENTITY, MASK_STATIC);
        b.push_mesh(
            crate::engine::mesh_curves::build_dome_roof(
                Vec3::new(0.0, 41.5, 0.0),
                22.4,
                13.0,
                7.4,
                8,
                24,
                marble.scale(0.88),
                MAT_CARVED_MARBLE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_cliff_skirt(
                &[
                    Vec3::new(8.0, 28.0, 23.0),
                    Vec3::new(23.5, 28.0, 23.5),
                    Vec3::new(54.0, 28.0, 20.0),
                    Vec3::new(54.0, 28.0, -20.0),
                    Vec3::new(50.0, 28.0, -36.0),
                    Vec3::new(26.0, 28.0, -36.0),
                    Vec3::new(23.5, 28.0, -23.5),
                    Vec3::new(-23.5, 28.0, -23.5),
                    Vec3::new(-23.5, 28.0, 23.5),
                    Vec3::new(-8.0, 28.0, 23.0),
                ],
                0.0,
                11,
                marble.scale(0.62),
                MAT_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );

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

        // Summit Cavern Tunnel (Z: 56..88) with enclosed rock walls, vaulted arches, icicles, hanging cages & East Side Ledge!
        b.add_solid_wall(-9.2, -8.0, 28.0, 37.5, 56.0, 88.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_x(8.4, 56.0, 88.0, 66.0, 74.0, 28.0, 9.5, 5.6, 0.9, cave_rock, MAT_STONE, None, None, None);
        b.add_ceiling_slab(-9.2, 9.2, 36.2, 38.2, 56.0, 88.0, cave_rock.scale(0.75));
        // East Cavern Side Crystal Ledge (X: +8..+24, Z: 62..78, Y=28.0)
        b.add_floor_flat(8.0, 24.0, 62.0, 78.0, 28.0, ZoneId::TorchProcessional, cave_rock, MAT_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(8.0, 24.8, 28.0, 36.5, 61.2, 62.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(8.0, 24.8, 28.0, 36.5, 78.0, 78.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_parapet(24.0, 24.8, 28.0, 62.0, 78.8, 1.4, cave_rock);
        b.add_spire_collided(Vec3::new(20.5, 28.0, 66.0), 4.2, 0.95, true);
        b.add_spire_collided(Vec3::new(20.5, 28.0, 74.0), 3.8, 0.85, true);
        b.add_hanging_cage(Vec3::new(-4.5, 36.2, 62.0), 3.2);
        b.add_hanging_cage(Vec3::new(4.5, 36.2, 76.0), 3.6);
        for i in 0..5usize {
            let cz = 59.5 + i as f32 * 6.4;
            b.push_mesh(
                build_cavern_arch_segment(16.0, 6.2, 8.8, 3.6, cave_rock, i >= 3),
                Mat4::from_translation(Vec3::new(0.0, 28.0, cz)),
                MASK_STATIC,
            );
        }
        // Organic curved rock cavern tube framing North & South halves (leaves Z=66..74 east ledge open)
        let south_cav = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(0.0, 28.0, 56.0),
                Vec3::new(-0.8, 28.0, 60.5),
                Vec3::new(0.4, 28.0, 65.0),
            ],
            3,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_cavern_tube(&south_cav, 10.2, 9.6, 8, cave_rock.scale(0.9), MAT_STONE),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        let north_cav = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(0.0, 28.0, 75.0),
                Vec3::new(0.9, 28.0, 81.5),
                Vec3::new(0.0, 28.0, 88.0),
            ],
            3,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_cavern_tube(&north_cav, 10.2, 9.6, 8, cave_rock.scale(0.9), MAT_STONE),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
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
        // West Cliff Wall with SC #6 Basalt Mine Lift Alcove (Z: 96..104) + Open Ramp to HIGH WATCHTOWER PEAK (Z: 106..114)!
        b.add_solid_wall(-32.8, -32.0, 28.0, 35.0, 88.0, 96.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-32.8, -32.0, 28.0, 35.0, 104.0, 106.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-32.8, -32.0, 28.0, 35.0, 114.0, 116.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-32.8, -32.0, 28.0, 35.0, 96.0, 104.0, cave_rock, MAT_STONE, MASK_SHORTCUT_LOCKED_BASE << 6, Some(6), None, None);
        b.add_floor_flat(-40.0, -32.0, 96.0, 104.0, 28.0, ZoneId::FrostpeakOverlook, obsidian, MAT_METAL, Some(6), None, MASK_STATIC);
        b.add_solid_wall(-40.8, -40.0, 28.0, 36.0, 95.2, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-40.8, -32.0, 28.0, 36.0, 95.2, 96.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-40.8, -32.0, 28.0, 36.0, 104.0, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(-36.0, 28.0, 100.0)), MASK_STATIC);

        // NEW: FROSTPEAK WEST HIGH WATCHTOWER PEAK (X: -78..-48, Z: 84..128, Y=34.0) overlooking Volcano Citadel & Valley!
        b.add_ramp_x(-50.0, -32.0, 106.0, 114.0, 34.0, 28.0, ZoneId::FrostpeakOverlook, snow_col, 1.4, false);
        b.add_floor_flat(-78.0, -50.0, 84.0, 128.0, 34.0, ZoneId::FrostpeakOverlook, snow_col, MAT_SNOW, None, None, MASK_STATIC);
        b.add_parapet(-78.8, -78.0, 34.0, 84.0, 128.8, 1.5, cave_rock);
        b.add_parapet(-78.8, -49.2, 34.0, 83.2, 84.0, 1.5, cave_rock);
        b.add_parapet(-78.8, -49.2, 34.0, 128.0, 128.8, 1.5, cave_rock);
        b.add_parapet(-50.0, -49.2, 34.0, 84.0, 106.0, 1.5, cave_rock);
        b.add_parapet(-50.0, -49.2, 34.0, 114.0, 128.8, 1.5, cave_rock);
        b.add_ruined_archway(Vec3::new(-64.0, 34.0, 108.0), 0.0, 11.0, 9.0, cave_rock);
        b.add_statue_collided(Vec3::new(-72.0, 34.0, 94.0), std::f32::consts::FRAC_PI_2, 1.4, marble.scale(0.8));
        b.add_ballista_collided(Vec3::new(-72.0, 34.0, 120.0), std::f32::consts::PI, rust_iron);
        b.add_brazier_collided(Vec3::new(-60.0, 34.0, 92.0), true, glacial_ice, 20.0, 1.9);
        b.add_brazier_collided(Vec3::new(-60.0, 34.0, 122.0), true, Rgb::EMBER, 20.0, 1.9);
        b.add_snow_pine_collided(Vec3::new(-54.0, 34.0, 90.0), 9.2, 0.4);
        b.add_snow_pine_collided(Vec3::new(-73.0, 34.0, 106.0), 8.4, 1.8);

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

        // Dramatic Mountain Ridge Chains, Frostpeak Cliff Skirt, & Frostfang Glacial Divide
        b.push_mesh(
            crate::engine::mesh_curves::build_cliff_skirt(
                &[
                    Vec3::new(-78.0, 34.0, 84.0),
                    Vec3::new(-50.0, 34.0, 84.0),
                    Vec3::new(-32.0, 28.0, 88.0),
                    Vec3::new(32.0, 28.0, 88.0),
                    Vec3::new(32.0, 28.0, 116.0),
                    Vec3::new(-32.0, 28.0, 116.0),
                    Vec3::new(-50.0, 34.0, 128.0),
                    Vec3::new(-78.0, 34.0, 128.0),
                ],
                12.0,
                29,
                cave_rock.scale(0.84),
                MAT_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        let west_ridge = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(-98.0, 44.0, 48.0),
                Vec3::new(-96.0, 62.0, 82.0),
                Vec3::new(-92.0, 56.0, 124.0),
            ],
            4,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_mountain_ridge(&west_ridge, 10.0, 38.0, 41, cave_rock, MAT_STONE),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        let north_glacial_ridge = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(72.0, 28.0, 118.0),
                Vec3::new(98.0, 36.0, 118.5),
                Vec3::new(136.0, 42.0, 117.5),
            ],
            4,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_mountain_ridge(&north_glacial_ridge, 16.0, 16.0, 59, glacial_ice.scale(0.75), MAT_SNOW),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        for &(mx, my, mz, mr, mh) in &[
            (-88.0, 12.0, 44.0, 26.0, 64.0),
            (68.0, 12.0, 56.0, 26.0, 68.0),
            (-42.0, 18.0, 44.0, 24.0, 54.0),
            (48.0, 18.0, 38.0, 22.0, 58.0),
            (0.0, 18.0, -58.0, 34.0, 70.0),
            (-52.0, 10.0, -40.0, 26.0, 56.0),
            (78.0, 10.0, -56.0, 30.0, 66.0),
            (116.0, 8.0, 46.0, 32.0, 72.0),
            (246.0, 4.0, 120.0, 36.0, 82.0),
            (-252.0, 0.0, 194.0, 38.0, 80.0),
            (168.0, 0.0, 326.0, 40.0, 84.0),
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
        // Main: Continuous sculpted rolling TerrainPatch (X: -48..+44, Z: +156..+216)
        // NW Bastion: X: -62..-48, Z: +198..+214, Y = 12.0 (faces SC #2 Iron Drawbridge)
        // =====================================================================
        let mut gy_terrain = TerrainPatch::new_flat(
            -48.0,
            156.0,
            2.0,
            46,
            29,
            12.0,
            ZoneId::WindsweptGraveyard,
            MAT_STONE,
            Rgb::new(82, 84, 92),
        );
        gy_terrain.sculpt_with(|wx, wz, base| {
            base + TerrainPatch::fbm2(wx, wz, 0.045, 3, 101) * 1.45
        });
        gy_terrain.paint_rect(-48.0, -16.0, 160.0, 212.0, None, Some(MAT_GRASS), Some(Rgb::new(66, 76, 54)));
        gy_terrain.paint_rect(12.0, 44.0, 160.0, 212.0, None, Some(MAT_GRASS), Some(Rgb::new(66, 76, 54)));
        // Flatten boundary seams, Mausoleum plinth, & combat/probe landmarks cleanly to 12.0
        gy_terrain.flatten_rect(-48.0, 44.0, 156.0, 160.0, 12.0, 4.0);
        gy_terrain.flatten_rect(-48.0, 44.0, 210.0, 214.0, 12.0, 4.0);
        gy_terrain.flatten_rect(-48.0, -44.0, 174.0, 214.0, 12.0, 4.5);
        gy_terrain.flatten_rect(40.0, 44.0, 170.0, 186.0, 12.0, 4.5);
        gy_terrain.flatten_rect(-44.0, -14.0, 196.0, 214.0, 12.0, 4.5);
        for &(fx, fz, rad) in &[
            (-4.0, 178.0, 4.0),
            (2.0, 186.0, 5.0),
            (5.0, 192.0, 3.5),
            (19.0, 182.0, 4.5),
            (-18.0, 188.0, 3.5),
            (30.0, 204.0, 3.5),
            (-8.0, 184.0, 3.5),
            (26.0, 188.0, 3.5),
            (-32.0, 192.0, 3.5),
            (24.0, 174.0, 3.5),
            (-14.0, 182.0, 4.0),
            (2.0, 173.0, 4.5),
            (-32.0, 178.0, 3.5),
            (14.0, 182.0, 3.5),
        ] {
            gy_terrain.flatten_circle(fx, fz, rad, 12.0, 4.0);
        }
        let main_gy_road = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(0.0, 12.0, 156.0),
                Vec3::new(-5.0, 12.0, 170.0),
                Vec3::new(-2.0, 12.0, 184.0),
                Vec3::new(-22.0, 12.0, 190.0),
                Vec3::new(-48.0, 12.0, 183.0),
            ],
            4,
        );
        gy_terrain.blend_road_spline(&main_gy_road, 2.8, 3.2, MAT_COBBLE_ROAD, Rgb::new(92, 86, 76));
        let east_gy_spur = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(-2.0, 12.0, 184.0),
                Vec3::new(20.0, 12.0, 182.0),
                Vec3::new(44.0, 12.0, 178.0),
            ],
            3,
        );
        gy_terrain.blend_road_spline(&east_gy_spur, 2.4, 2.8, MAT_COBBLE_ROAD, Rgb::new(92, 86, 76));
        let nw_gy_spur = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(-22.0, 12.0, 190.0),
                Vec3::new(-38.0, 12.0, 194.0),
                Vec3::new(-48.0, 12.0, 206.0),
            ],
            3,
        );
        gy_terrain.blend_road_spline(&nw_gy_spur, 2.2, 2.8, MAT_COBBLE_ROAD, Rgb::new(92, 86, 76));
        b.add_terrain_patch(gy_terrain, 12.0);
        b.add_floor_flat(-62.0, -48.0, 198.0, 214.0, 12.0, ZoneId::WindsweptGraveyard, Rgb::new(76, 78, 86), MAT_STONE, None, None, MASK_STATIC);
        // South Cliff retaining walls (open X: -44..-36 for Hidden Crypt Cellar; open X: -30..-18 for Switchback)
        b.add_solid_wall(-48.8, -44.0, 12.0, 29.0, 155.2, 156.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-36.0, -30.0, 12.0, 29.0, 155.2, 156.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        // Open 16m gateway (X:-8..8) south into Ashenvale Crossroads!
        b.add_solid_wall(-18.0, -8.0, 12.0, 29.0, 155.2, 156.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(8.0, 23.2, 12.0, 29.0, 155.2, 156.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        // NEW: GRAVEYARD RUINED CHAPEL ARCHES, RAISED MAUSOLEUM TERRACE & HIDDEN CRYPT CELLAR (X: -48..-32, Z: 132..156, Y=6.0)
        b.add_ramp_z(-44.0, -36.0, 144.0, 156.0, 6.0, 12.0, ZoneId::WindsweptGraveyard, crypt_stone, 4.8, true, None);
        b.add_floor_flat(-48.0, -32.0, 130.0, 144.0, 6.0, ZoneId::WindsweptGraveyard, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(-48.8, -48.0, 6.0, 12.8, 129.2, 144.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-32.0, -31.2, 6.0, 12.8, 129.2, 144.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-48.8, -31.2, 6.0, 12.8, 129.2, 130.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-48.0, -32.0, 12.0, 12.8, 130.0, 144.0, crypt_stone.scale(0.68));
        b.add_sarcophagus_collided(Vec3::new(-44.5, 6.0, 136.0), 0.0, crypt_stone);
        b.add_sarcophagus_collided(Vec3::new(-35.5, 6.0, 136.0), 0.0, crypt_stone);
        b.add_brazier_collided(Vec3::new(-40.0, 6.0, 133.5), true, Rgb::PALE_FLAME, 14.0, 1.6);
        // Ruined Gothic Chapel framing SW Graveyard + Raised Mausoleum Terrace (X: -42..-16, Z: 198..212, Y=15.0)
        b.add_ruined_archway(Vec3::new(-32.0, 12.0, 178.0), 0.0, 9.0, 7.5, Rgb::STONE);
        b.add_ruined_archway(Vec3::new(14.0, 12.0, 182.0), std::f32::consts::FRAC_PI_2, 10.0, 8.0, Rgb::STONE);
        b.add_ramp_x(-16.0, -8.0, 200.0, 208.0, 15.0, 12.0, ZoneId::WindsweptGraveyard, Rgb::STONE, 0.0, false);
        b.add_floor_flat(-42.0, -16.0, 198.0, 212.0, 15.0, ZoneId::WindsweptGraveyard, Rgb::new(78, 80, 88), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_sarcophagus_collided(Vec3::new(-28.0, 15.0, 205.0), std::f32::consts::FRAC_PI_2, Rgb::STONE);
        b.add_statue_collided(Vec3::new(-38.0, 15.0, 206.0), std::f32::consts::FRAC_PI_2, 1.25, Rgb::STONE);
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
        for &(tx, tz, th) in &[(-36.0, 168.0, 7.2), (12.0, 206.0, 7.4), (36.0, 170.0, 6.6)] {
            b.add_dead_tree_collided(Vec3::new(tx, 12.0, tz), th, tx * 0.2);
        }
        b.add_dead_tree_collided(Vec3::new(-34.0, 15.0, 202.0), 6.8, -6.8);

        // West Valley Ramp: WindsweptGraveyard (X=-48, Y=12) -> SunkenBasin (X=-74, Y=2.0), grade 21 deg
        b.add_ramp_x(-74.0, -48.0, 176.0, 190.0, 2.0, 12.0, ZoneId::WindsweptGraveyard, Rgb::STONE, 1.4, false);

        // =====================================================================
        // ZONE 4: SUNKEN BASIN FLOODED RUINS (Open World Lv 8-13)
        // Main: X: -132..-74, Z: +156..+232, Y = 2.0 (Shallow reflective lake 2.12!)
        // Underpass Bay: X: -74..-36, Z: +214..+226, Y = 2.0 (10m under Drawbridge!)
        // =====================================================================
        // Carve Sunken Cathedral stair opening at X: -124..-116, Z: 196..212 (open on North Z=212)
        b.add_floor_flat(-132.0, -124.0, 156.0, 232.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-124.0, -116.0, 156.0, 196.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-124.0, -116.0, 212.0, 232.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-116.0, -74.0, 156.0, 232.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-74.0, -36.0, 214.0, 226.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        // Low 0.9m stone curbs bordering West/East/South edges of the Sunken Cathedral stairwell pit
        b.add_solid_wall(-124.6, -124.0, 2.0, 2.9, 195.4, 212.0, wet_marble, MAT_WET_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-116.0, -115.4, 2.0, 2.9, 195.4, 212.0, wet_marble, MAT_WET_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-124.6, -115.4, 2.0, 2.9, 195.4, 196.0, wet_marble, MAT_WET_STONE, MASK_STATIC, None, None, None);
        // Central Tomb Island (dry dais Y = 2.35)
        b.add_floor_flat(-108.0, -96.0, 188.0, 200.0, 2.35, ZoneId::SunkenBasin, Rgb::STONE, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(-96.0, -94.0, 190.0, 198.0, 2.35, 2.0, ZoneId::SunkenBasin, Rgb::STONE, 0.0, false);
        b.add_ramp_x(-110.0, -108.0, 190.0, 198.0, 2.0, 2.35, ZoneId::SunkenBasin, Rgb::STONE, 0.0, false);
        // Reflective shallow lake water sheet split around Cathedral stairwell cutout
        b.push_mesh(build_water_quad(6.5, 74.0, water_col), Mat4::from_translation(Vec3::new(-128.25, 2.12, 194.0)), MASK_STATIC);
        b.push_mesh(build_water_quad(10.0, 38.0, water_col), Mat4::from_translation(Vec3::new(-120.0, 2.12, 176.0)), MASK_STATIC);
        b.push_mesh(build_water_quad(10.0, 18.0, water_col), Mat4::from_translation(Vec3::new(-120.0, 2.12, 222.0)), MASK_STATIC);
        b.push_mesh(build_water_quad(40.5, 74.0, water_col), Mat4::from_translation(Vec3::new(-94.75, 2.12, 194.0)), MASK_STATIC);
        b.water_zones.push(WaterZone {
            min_x: -131.5,
            max_x: -125.0,
            min_z: 157.0,
            max_z: 231.0,
            surface_y: 2.12,
            exclude_circle: Some((-102.0, 194.0, 6.8)),
        });
        b.water_zones.push(WaterZone {
            min_x: -125.0,
            max_x: -115.0,
            min_z: 157.0,
            max_z: 195.0,
            surface_y: 2.12,
            exclude_circle: Some((-102.0, 194.0, 6.8)),
        });
        b.water_zones.push(WaterZone {
            min_x: -125.0,
            max_x: -115.0,
            min_z: 213.0,
            max_z: 231.0,
            surface_y: 2.12,
            exclude_circle: Some((-102.0, 194.0, 6.8)),
        });
        b.water_zones.push(WaterZone {
            min_x: -115.0,
            max_x: -74.5,
            min_z: 157.0,
            max_z: 231.0,
            surface_y: 2.12,
            exclude_circle: Some((-102.0, 194.0, 6.8)),
        });

        // Sunken Cathedral Stairwell Sinkhole Archway Ruins + Walkable West Suspension Bridge Deck
        b.push_mesh(
            build_gothic_arch(9.5, 6.2, 1.4, wet_marble.scale(0.86)),
            Mat4::from_translation(Vec3::new(-120.0, 2.0, 212.0)),
            MASK_STATIC,
        );
        b.add_ruined_archway(Vec3::new(-120.0, 2.0, 197.0), 0.0, 9.2, 5.2, wet_marble.scale(0.8));
        let bridge_pts = [
            Vec3::new(-140.0, 2.0, 196.0),
            Vec3::new(-134.0, 2.6, 196.0),
            Vec3::new(-128.0, 2.0, 196.0),
        ];
        let (sb_tris, sb_walks) = crate::engine::mesh_curves::build_curved_road(
            &bridge_pts,
            2.6,
            0.0,
            ZoneId::SunkenBasin,
            Rgb::new(98, 72, 46),
            Rgb::DARK_STONE,
            MAT_WOOD,
        );
        b.push_mesh(sb_tris, Mat4::IDENTITY, MASK_STATIC);
        for wt in sb_walks {
            b.add_walk_tri(wt);
        }
        b.push_mesh(
            crate::engine::mesh_curves::build_cliff_skirt(
                &[
                    Vec3::new(-132.0, 2.0, 156.0),
                    Vec3::new(-74.0, 2.0, 156.0),
                    Vec3::new(-74.0, 2.0, 232.0),
                    Vec3::new(-132.0, 2.0, 232.0),
                ],
                -10.0,
                73,
                wet_marble.scale(0.65),
                MAT_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );

        // Sunken Basin Perimeter Cliffs (West Portal Z=186..202 -> Sunken Bell-Tower Island!)
        b.add_doorway_wall_x(-132.4, 156.0, 232.8, 186.0, 202.0, 2.0, 14.0, 8.5, 0.8, cave_rock, MAT_STONE, None, None, None);
        // NEW: SUNKEN BASIN OVERHEAD RUINED AQUEDUCT ARCHES & WEST SUNKEN BELL-TOWER ISLAND (X: -204..-132, Z: 168..224, Y=2.0..8.0)
        b.add_ruined_archway(Vec3::new(-102.0, 2.0, 174.0), 0.0, 28.0, 11.0, wet_marble);
        b.add_ruined_archway(Vec3::new(-102.0, 2.0, 212.0), 0.0, 28.0, 11.0, wet_marble);
        b.add_floor_flat(-164.0, -132.0, 186.0, 202.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(-204.0, -164.0, 168.0, 224.0, 2.0, ZoneId::SunkenBasin, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(-186.0, -170.0, 190.0, 200.0, 8.0, 2.0, ZoneId::SunkenBasin, wet_marble, 1.3, false);
        b.add_floor_flat(-200.0, -186.0, 182.0, 210.0, 8.0, ZoneId::SunkenBasin, marble.scale(0.85), MAT_WET_STONE, None, None, MASK_STATIC);
        b.push_mesh(build_water_quad(38.0, 54.0, water_col), Mat4::from_translation(Vec3::new(-184.0, 2.12, 196.0)), MASK_STATIC);
        b.water_zones.push(WaterZone { min_x: -203.0, max_x: -164.5, min_z: 169.0, max_z: 223.0, surface_y: 2.12, exclude_circle: Some((-193.0, 196.0, 11.0)) });
        b.add_parapet(-204.8, -204.0, 2.0, 168.0, 224.8, 2.0, cave_rock);
        b.add_parapet(-204.8, -163.2, 2.0, 167.2, 168.0, 2.0, cave_rock);
        b.add_parapet(-204.8, -163.2, 2.0, 224.0, 224.8, 2.0, cave_rock);
        b.add_parapet(-164.0, -132.0, 2.0, 185.2, 186.0, 1.4, wet_marble);
        b.add_parapet(-164.0, -132.0, 2.0, 202.0, 202.8, 1.4, wet_marble);
        b.add_ruined_archway(Vec3::new(-193.0, 8.0, 196.0), std::f32::consts::FRAC_PI_2, 12.0, 10.0, wet_marble);
        b.add_statue_collided(Vec3::new(-174.0, 2.0, 176.0), 0.0, 1.4, wet_marble);
        b.add_statue_collided(Vec3::new(-174.0, 2.0, 216.0), std::f32::consts::PI, 1.4, wet_marble);
        b.add_brazier_collided(Vec3::new(-195.0, 8.0, 188.0), true, Rgb::PALE_FLAME, 20.0, 2.0);
        b.add_brazier_collided(Vec3::new(-195.0, 8.0, 204.0), true, Rgb::PALE_FLAME, 20.0, 2.0);
        // South wall of Sunken Basin: doorway X:-114..-102 -> Cinder Trench gorge, and open pier X:-98..-78 -> Mirewatch Landing!
        b.add_solid_wall(-132.8, -114.0, 2.0, 12.0, 155.2, 156.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-102.0, -98.0, 2.0, 12.0, 155.2, 156.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-78.0, -73.2, 2.0, 12.0, 155.2, 156.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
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

        // Upper/Lower boundary walls + crumbling drop well (X: 82..86.2, Z: 190..195.5) into Lower catch shelf + Boss Fog Gate #0 (Z=224, X: 74..82)
        b.add_solid_wall(44.0, 64.0, 12.0, 18.5, 190.0, 190.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_floor_flat(82.0, 86.5, 190.0, 192.5, 12.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(82.0, 88.0, 190.0, 212.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(86.2, 96.8, 12.0, 18.5, 190.0, 190.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(88.0, 88.8, 2.0, 18.5, 190.0, 212.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(44.0, 64.0, 2.0, 9.6, 211.2, 212.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(88.0, 96.8, 2.0, 9.6, 211.2, 212.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        // Open East passage (Z: 215..223) into NEW DEEP OSSUARY LABYRINTH WING!
        b.add_doorway_wall_x(96.4, 212.0, 224.8, 215.0, 223.0, 2.0, 7.6, 5.2, 0.8, crypt_stone, MAT_STONE, None, None, None);
        b.add_doorway_wall_x(43.6, 212.0, 224.8, 216.0, 224.0, 2.0, 7.6, 5.2, 0.8, crypt_stone, MAT_STONE, Some(1), None, None);
        b.add_doorway_wall_z(224.4, 43.2, 96.8, 74.0, 82.0, 2.0, 7.6, 5.0, 0.8, crypt_stone, MAT_STONE, None, Some(0), None);

        // NEW: WEEPING CATACOMBS INTERIOR CRYPT PARTITIONS, SARCOPHAGI & DEEP OSSUARY LABYRINTH (X: +96..+152, Z: +215..+276, Y=2.0..-4.0)
        b.add_sarcophagus_collided(Vec3::new(50.0, 12.0, 165.0), 0.0, crypt_stone);
        b.add_sarcophagus_collided(Vec3::new(62.0, 12.0, 165.0), 0.0, crypt_stone);
        b.add_sarcophagus_collided(Vec3::new(88.0, 12.0, 165.0), 0.0, crypt_stone);
        b.add_hanging_cage(Vec3::new(73.0, 18.0, 174.0), 3.2);
        b.add_hanging_cage(Vec3::new(66.0, 9.2, 218.0), 2.4);
        // Passage slipping cleanly beside SunkenVaults (X: 96..103.2, Z: 215..232, Y=2.0) -> Ossuary Descent -> Ossuary Vault (Y=-4.0)
        b.add_floor_flat(96.0, 103.2, 215.0, 232.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(96.0, 103.2, 2.0, 9.6, 214.2, 215.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(103.2, 104.0, 2.0, 9.6, 224.8, 230.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(96.0, 103.2, 8.8, 9.8, 215.0, 232.0, crypt_stone.scale(0.65));
        b.add_floor_flat(98.0, 122.0, 230.0, 250.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(122.0, 136.0, 234.0, 246.0, 2.0, -4.0, ZoneId::WeepingCatacombs, crypt_stone, 5.0, true);
        b.add_floor_flat(136.0, 152.0, 230.0, 276.0, -4.0, ZoneId::WeepingCatacombs, crypt_stone.scale(0.8), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(98.0, 136.0, 250.0, 276.0, -4.0, ZoneId::WeepingCatacombs, crypt_stone.scale(0.8), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(98.0, 152.0, 9.0, 10.0, 230.0, 276.0, crypt_stone.scale(0.62));
        b.add_solid_wall(97.2, 98.0, -4.0, 9.6, 232.0, 276.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(103.2, 152.8, -4.0, 9.6, 229.2, 230.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(98.0, 122.0, -4.0, 9.6, 249.6, 250.4, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(98.0, 152.8, -4.0, 9.6, 276.0, 276.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Wall #6 on East Ossuary Wall (X=152, Z=256..262) -> Secret Ossuary Reliquary (X: 152..164, Z: 252..266)
        b.add_doorway_wall_x(152.4, 230.0, 276.8, 256.0, 262.0, -4.0, 13.6, 5.0, 0.8, crypt_stone, MAT_STONE, None, None, Some(6));
        b.add_floor_flat(152.0, 164.0, 252.0, 266.0, -4.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, Some(6), MASK_STATIC);
        b.add_solid_wall(164.0, 164.8, -4.0, 5.0, 251.2, 266.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(152.0, 164.8, -4.0, 5.0, 251.2, 252.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(152.0, 164.8, -4.0, 5.0, 266.0, 266.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(152.0, 164.0, 4.4, 5.4, 252.0, 266.0, crypt_stone.scale(0.65));
        for &(sx, sz) in &[(106.0, 264.0), (118.0, 264.0), (144.0, 240.0), (144.0, 270.0)] {
            b.add_sarcophagus_collided(Vec3::new(sx, -4.0, sz), 0.0, crypt_stone);
        }
        b.add_brazier_collided(Vec3::new(104.0, 2.0, 246.0), true, Rgb::EMBER, 16.0, 1.7);
        b.add_brazier_collided(Vec3::new(144.0, -4.0, 256.0), true, Rgb::PALE_FLAME, 18.0, 1.8);
        b.add_brazier_collided(Vec3::new(112.0, -4.0, 270.0), true, Rgb::EMBER, 16.0, 1.7);

        // Subterranean Sluice Tunnel (SC #1: X: -36..+44, Z: 216..224, Y=2.0 -> 10m directly underneath Drawbridge!)
        b.add_floor_flat(-36.0, 44.0, 216.0, 224.0, 2.0, ZoneId::WeepingCatacombs, crypt_stone, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(-36.0, 44.0, 2.0, 8.8, 215.2, 216.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-36.0, 44.0, 2.0, 8.8, 224.0, 224.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-36.0, 44.0, 8.4, 9.4, 215.2, 224.8, crypt_stone.scale(0.65));

        for &(cx, cy, cz) in &[(56.0, 12.0, 172.0), (84.0, 12.0, 174.0), (54.0, 2.0, 218.0), (86.0, 2.0, 218.0)] {
            b.add_pillar_collided(Vec3::new(cx, cy, cz), 0.7, 5.8, crypt_stone);
        }
        for &vx in &[57.0, 83.0] {
            b.push_mesh(
                crate::engine::mesh_curves::build_gothic_vault_bay(
                    Vec3::new(vx, 15.4, 173.0),
                    26.0,
                    34.0,
                    15.4,
                    2.6,
                    crypt_stone.scale(0.86),
                    MAT_STONE,
                ),
                Mat4::IDENTITY,
                MASK_STATIC,
            );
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
        // Carve pit opening (42.5..45.5, 254.5..257.5) under crumbling floor + Y=-2.0 pit + WoodLadder escape!
        b.add_floor_flat(16.0, 42.5, 230.0, 268.0, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(42.5, 45.5, 230.0, 254.5, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(42.5, 45.5, 257.5, 268.0, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(45.5, 56.0, 230.0, 268.0, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(40.0, 48.0, 252.0, 260.0, -2.0, ZoneId::BlightedHollow, Rgb::new(38, 44, 36), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(39.4, 40.0, -2.0, 4.0, 251.4, 260.6, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(48.0, 48.6, -2.0, 4.0, 251.4, 260.6, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(40.0, 48.0, -2.0, 4.0, 251.4, 252.0, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(40.0, 48.0, -2.0, 4.0, 260.0, 260.6, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_climb_ladder_or_net(ZoneId::BlightedHollow, Vec3::new(40.4, -2.0, 256.0), Vec3::X, 1.4, -2.0, 4.0, ClimbKind::WoodLadder);
        b.add_ceiling_slab(16.0, 56.0, 11.2, 12.2, 230.0, 268.0, Rgb::new(40, 46, 38));
        b.add_solid_wall(16.0, 26.0, 4.0, 11.8, 229.2, 230.0, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(38.0, 56.8, 4.0, 11.8, 229.2, 230.0, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(56.0, 56.8, 4.0, 11.8, 230.0, 268.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Wall #1 on North Warren wall (X: 32..38) + Open North-East Descent (X: 46..54) into FESTERING ROOT DEPTHS!
        b.add_solid_wall(15.2, 32.0, 4.0, 11.8, 268.0, 268.8, Rgb::new(54, 62, 50), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(32.0, 38.0, 8.5, 11.8, 268.0, 268.8, Rgb::new(54, 62, 50), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(38.0, 46.0, 4.0, 11.8, 268.0, 268.8, Rgb::new(54, 62, 50), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(46.0, 54.0, 9.0, 11.8, 268.0, 268.8, Rgb::new(54, 62, 50), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(54.0, 56.8, 4.0, 11.8, 268.0, 268.8, Rgb::new(54, 62, 50), MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(
            build_destroyable_wall(6.0, 4.5, 0.8, Rgb::new(54, 62, 50)),
            Mat4::from_translation(Vec3::new(35.0, 4.0, 268.4)),
            MASK_DESTROY_WALL_BASE << 1,
        );
        b.push_wall_aabb(Vec3::new(32.0, 4.0, 268.0), Vec3::new(38.0, 8.5, 268.8), None, None, Some(1), false);
        b.add_floor_flat(28.0, 42.0, 268.0, 278.0, 4.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), MAT_STONE, None, Some(1), MASK_STATIC);
        b.add_solid_wall(27.2, 28.0, 4.0, 11.5, 268.0, 278.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(42.0, 42.8, 4.0, 11.5, 268.0, 278.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(27.2, 42.8, 4.0, 11.5, 278.0, 278.8, Rgb::new(50, 58, 48), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(28.0, 42.0, 11.0, 12.0, 268.0, 278.0, Rgb::new(40, 46, 38));

        // NEW: FESTERING ROOT DEPTHS & VENOM ALCHEMIST LOFT (X: +46..+96, Z: +268..+314, Y=-2.0..5.0)
        b.add_ramp_z(46.0, 54.0, 268.0, 282.0, 4.0, -2.0, ZoneId::BlightedHollow, Rgb::new(48, 56, 46), 4.6, true, None);
        b.add_floor_flat(46.0, 96.0, 282.0, 314.0, -2.0, ZoneId::BlightedHollow, Rgb::new(40, 50, 40), MAT_WET_STONE, None, None, MASK_STATIC);
        // Elevated Venom Alchemist Loft on East side (X: 80..95, Z: 286..310, Y=5.0) reached by ramp + Moving Platform #4
        b.add_ramp_z(82.0, 92.0, 284.0, 296.0, -2.0, 5.0, ZoneId::BlightedHollow, Rgb::new(54, 62, 50), 1.2, false, None);
        b.add_floor_flat(78.0, 95.0, 296.0, 312.0, 5.0, ZoneId::BlightedHollow, Rgb::new(52, 60, 48), MAT_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(46.0, 96.0, 10.6, 11.6, 282.0, 314.0, Rgb::new(32, 40, 32));
        b.add_solid_wall(45.2, 46.0, -2.0, 11.2, 282.0, 314.8, Rgb::new(46, 54, 44), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(54.0, 96.8, -2.0, 11.2, 281.2, 282.0, Rgb::new(46, 54, 44), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(96.0, 96.8, -2.0, 11.2, 282.0, 314.8, Rgb::new(46, 54, 44), MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Wall #7 on North Root Depths Wall (X: 64..70, Z=314) -> Toxic Alchemist Vault (X: 60..74, Z: 314..324)
        b.add_doorway_wall_z(314.4, 45.2, 96.8, 64.0, 70.0, -2.0, 13.0, 5.0, 0.8, Rgb::new(48, 58, 46), MAT_STONE, None, None, Some(7));
        b.add_floor_flat(60.0, 74.0, 314.0, 324.0, -2.0, ZoneId::BlightedHollow, Rgb::new(42, 52, 42), MAT_WET_STONE, None, Some(7), MASK_STATIC);
        b.add_solid_wall(59.2, 60.0, -2.0, 6.0, 314.0, 324.8, Rgb::new(46, 54, 44), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(74.0, 74.8, -2.0, 6.0, 314.0, 324.8, Rgb::new(46, 54, 44), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(59.2, 74.8, -2.0, 6.0, 324.0, 324.8, Rgb::new(46, 54, 44), MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(60.0, 74.0, 5.4, 6.4, 314.0, 324.0, Rgb::new(34, 42, 34));
        b.add_brazier_collided(Vec3::new(66.0, -2.0, 298.0), true, Rgb::new(110, 225, 95), 20.0, 1.8);
        b.add_brazier_collided(Vec3::new(86.0, 5.0, 304.0), true, Rgb::new(110, 225, 95), 18.0, 1.8);
        b.add_hanging_cage(Vec3::new(58.0, 10.6, 294.0), 3.6);
        b.add_hanging_cage(Vec3::new(72.0, 10.6, 304.0), 3.4);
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

        // Carve NW ramp cutout (X: -126..-112, Z: 242..256) out of Rust Cloister Y=12 deck
        b.add_floor_flat(-132.0, -126.0, 242.0, 258.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-126.0, -112.0, 256.0, 258.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-112.0, -68.0, 242.0, 258.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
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

        // Rust Cloister perimeter walls (West Prison Gate X=-132 Z=244..254; East Iron Armory Portal X=-68 Z=252..260!)
        b.add_doorway_wall_x(-132.4, 242.0, 288.8, 244.0, 254.0, 12.0, 9.0, 5.2, 0.8, rust_iron, MAT_STONE, None, None, None);
        b.add_doorway_wall_x(-67.6, 248.0, 288.8, 250.0, 258.0, 12.0, 9.0, 5.4, 0.8, rust_iron, MAT_STONE, None, None, None);
        // NEW: EAST IRON ARMORY ANNEX & UPPER BELFRY CATWALK (X: -68..-44, Z: 248..288, Y=12.0..18.0)
        // Trim west of X=-64 along Z:248..254 for Clockwork Spire connection; carve ramp cutout (X:-56..-46, Z:256..270)
        b.add_floor_flat(-64.0, -44.0, 248.0, 254.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-68.0, -44.0, 254.0, 256.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-68.0, -56.0, 256.0, 270.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-46.0, -44.0, 256.0, 270.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-68.0, -44.0, 270.0, 288.0, 12.0, ZoneId::RustCloister, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_ramp_z(-56.0, -46.0, 256.0, 270.0, 12.0, 18.0, ZoneId::RustCloister, rust_iron, 1.3, false, None);
        b.add_floor_flat(-66.0, -45.0, 270.0, 286.0, 18.0, ZoneId::RustCloister, rust_iron.scale(1.08), MAT_METAL, None, None, MASK_STATIC);
        // Armory east boundary wall with Clockwork Spire doorway opening at Z: 248..256
        b.add_solid_wall(-44.0, -43.2, 12.0, 22.0, 256.0, 288.8, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-48.0, -43.2, 12.0, 22.0, 247.2, 248.0, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-68.0, -43.2, 12.0, 22.0, 288.0, 288.8, rust_iron, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ballista_collided(Vec3::new(-62.0, 18.0, 282.0), std::f32::consts::PI, rust_iron);
        b.add_ballista_collided(Vec3::new(-124.0, 16.0, 282.0), 0.0, rust_iron);
        b.add_brazier_collided(Vec3::new(-54.0, 18.0, 278.0), true, Rgb::EMBER, 18.0, 1.8);
        b.add_ruined_archway(Vec3::new(-98.0, 12.0, 258.0), 0.0, 14.0, 8.5, rust_iron);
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
        // Ground Rust Cloister & Ossuary Span fortresses down into the surrounding valley (Y = 2.0)
        b.push_mesh(
            crate::engine::mesh_curves::build_cliff_skirt(
                &[
                    Vec3::new(-132.0, 12.0, 242.0),
                    Vec3::new(-68.0, 12.0, 230.0),
                    Vec3::new(-48.0, 12.0, 230.0),
                    Vec3::new(-44.0, 12.0, 288.0),
                    Vec3::new(-132.0, 16.0, 288.0),
                ],
                2.0,
                109,
                rust_iron.scale(0.68),
                MAT_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_cliff_skirt(
                &[
                    Vec3::new(-114.0, 16.0, 288.0),
                    Vec3::new(-82.0, 16.0, 288.0),
                    Vec3::new(-82.0, 16.0, 332.0),
                    Vec3::new(-114.0, 16.0, 332.0),
                ],
                2.0,
                113,
                rust_iron.scale(0.64),
                MAT_RUSTED_IRON,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );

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
        // Split around RootboundBarrow stairwell entry (X: 88..98, Z: 135..141)
        b.add_floor_flat(72.0, 88.0, 122.0, 156.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(88.0, 98.0, 122.0, 135.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(88.0, 98.0, 141.0, 156.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        // Carve glacial pit opening (112.4..115.6, 122.4..125.6) under crumbling ice slab + Y=4.0 pocket + IronChainNet escape!
        b.add_floor_flat(98.0, 112.4, 122.0, 156.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(112.4, 115.6, 122.0, 122.4, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(112.4, 115.6, 125.6, 156.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(115.6, 142.0, 122.0, 156.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);
        b.add_floor_flat(110.0, 118.0, 120.0, 128.0, 4.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.75), MAT_ICE, None, None, MASK_STATIC);
        b.add_solid_wall(109.4, 110.0, 4.0, 12.0, 119.4, 128.6, glacial_ice.scale(0.7), MAT_ICE, MASK_STATIC, None, None, None);
        b.add_solid_wall(118.0, 118.6, 4.0, 12.0, 119.4, 128.6, glacial_ice.scale(0.7), MAT_ICE, MASK_STATIC, None, None, None);
        b.add_solid_wall(110.0, 118.0, 4.0, 12.0, 119.4, 120.0, glacial_ice.scale(0.7), MAT_ICE, MASK_STATIC, None, None, None);
        b.add_solid_wall(110.0, 118.0, 4.0, 12.0, 128.0, 128.6, glacial_ice.scale(0.7), MAT_ICE, MASK_STATIC, None, None, None);
        b.add_climb_ladder_or_net(ZoneId::FrostfangAbyss, Vec3::new(110.4, 4.0, 124.0), Vec3::X, 1.8, 4.0, 12.0, ClimbKind::IronChainNet);
        b.add_floor_flat(126.0, 142.0, 96.0, 122.0, 12.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.85), MAT_ICE, None, None, MASK_STATIC);

        b.add_solid_wall(71.2, 72.0, 24.0, 34.0, 82.0, 96.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(71.2, 72.0, 24.0, 34.0, 108.0, 122.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(71.2, 72.0, 12.0, 24.0, 122.0, 156.8, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(71.2, 142.8, 12.0, 34.0, 81.2, 82.0, cave_rock, MAT_STONE, MASK_STATIC, None, None, None);
        // Open East Ice Arch (Z: 126..138) into NEW CRYSTALLINE GLACIER CAVERN!
        b.add_doorway_wall_x(142.4, 82.0, 156.8, 126.0, 138.0, 12.0, 22.0, 8.5, 0.8, cave_rock, MAT_STONE, None, None, None);
        // NEW: FROSTFANG EAST CRYSTALLINE GLACIER CAVERN & FROZEN SPIRE OVERLOOK (X: +142..+204, Z: 84..152, Y=12.0..4.0..18.0)
        b.add_ramp_x(142.0, 162.0, 126.0, 138.0, 12.0, 4.0, ZoneId::FrostfangAbyss, glacial_ice, 1.5, false);
        b.add_floor_flat(162.0, 204.0, 84.0, 152.0, 4.0, ZoneId::FrostfangAbyss, glacial_ice.scale(0.82), MAT_ICE, None, None, MASK_STATIC);
        b.add_ramp_z(178.0, 192.0, 96.0, 118.0, 18.0, 4.0, ZoneId::FrostfangAbyss, glacial_ice, 1.5, false, None);
        b.add_floor_flat(168.0, 200.0, 84.0, 98.0, 18.0, ZoneId::FrostfangAbyss, snow_col, MAT_SNOW, None, None, MASK_STATIC);
        b.add_parapet(204.0, 204.8, 4.0, 84.0, 152.8, 2.2, cave_rock);
        b.add_parapet(162.0, 204.8, 4.0, 83.2, 84.0, 2.2, cave_rock);
        b.add_parapet(162.0, 204.8, 4.0, 152.0, 152.8, 2.2, cave_rock);
        b.add_parapet(161.2, 162.0, 4.0, 84.0, 126.0, 2.2, cave_rock);
        b.add_parapet(161.2, 162.0, 4.0, 138.0, 152.8, 2.2, cave_rock);
        for &(ix, iy, iz, ih) in &[
            (170.0, 4.0, 136.0, 7.2),
            (194.0, 4.0, 140.0, 6.8),
            (172.0, 4.0, 114.0, 6.0),
            (174.0, 18.0, 90.0, 5.5),
            (196.0, 18.0, 90.0, 6.0),
        ] {
            b.add_spire_collided(Vec3::new(ix, iy, iz), ih, 1.25, true);
        }
        b.add_brazier_collided(Vec3::new(184.0, 4.0, 132.0), true, glacial_ice, 22.0, 2.0);
        b.add_brazier_collided(Vec3::new(184.0, 18.0, 92.0), true, Rgb::PALE_FLAME, 22.0, 2.0);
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
        // Split around sunken stairwell (X: 124..132, Z: 178..190)
        b.add_floor_flat(104.0, 124.0, 156.0, 192.0, 12.0, ZoneId::SunkenVaults, wet_marble, MAT_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(124.0, 132.0, 156.0, 178.0, 12.0, ZoneId::SunkenVaults, wet_marble, MAT_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(124.0, 132.0, 190.0, 192.0, 12.0, ZoneId::SunkenVaults, wet_marble, MAT_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(124.0, 144.0, 178.0, 190.0, 12.0, 2.0, ZoneId::SunkenVaults, wet_marble, 1.5, false);
        b.add_floor_flat(104.0, 164.0, 192.0, 224.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(144.0, 164.0, 156.0, 192.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(104.0, 164.0, 19.0, 20.0, 156.0, 224.0, Rgb::new(40, 46, 62));

        // Flooded Arcane Water Sheet inside Drowned Archive
        b.push_mesh(build_water_quad(58.0, 30.0, water_col), Mat4::from_translation(Vec3::new(134.0, 2.12, 208.0)), MASK_STATIC);
        b.water_zones.push(WaterZone { min_x: 105.0, max_x: 163.0, min_z: 193.0, max_z: 223.0, surface_y: 2.12, exclude_circle: None });

        // East Archive Wall: open arch Z: 168..180 into NEW GRAND READING ROTUNDA + Destroyable Wall #2 at Z: 204..210!
        b.add_solid_wall(164.0, 164.8, 2.0, 19.5, 156.0, 168.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(164.0, 164.8, 2.0, 19.5, 180.0, 194.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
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

        // NEW: DROWNED ARCHIVE EAST GRAND READING ROTUNDA & 2ND-FLOOR GALLERY (X: +164..+218, Z: 156..224, Y=2.0 & 9.0)
        b.add_floor_flat(164.0, 218.0, 156.0, 196.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_floor_flat(176.0, 218.0, 196.0, 224.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, None, MASK_STATIC);
        // 2nd-Floor Reading Balcony (Y=9.0) reached by Grand Library Stair
        b.add_ramp_z(194.0, 204.0, 162.0, 176.0, 2.0, 9.0, ZoneId::SunkenVaults, wet_marble, 1.3, false, None);
        b.add_floor_flat(180.0, 216.0, 176.0, 220.0, 9.0, ZoneId::SunkenVaults, marble.scale(0.84), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_ceiling_slab(164.0, 218.0, 18.8, 19.8, 156.0, 224.0, Rgb::new(38, 44, 60));
        b.add_solid_wall(164.0, 218.8, 2.0, 19.2, 155.2, 156.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(164.0, 176.0, 2.0, 19.2, 195.2, 196.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(175.2, 176.0, 2.0, 19.2, 196.0, 224.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(175.2, 218.8, 2.0, 19.2, 224.0, 224.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        // Destroyable Wall #8 on East Rotunda Wall (X=218, Z=184..190, Y=2.0) -> Forbidden Grimoire Vault (X: 218..230, Z: 180..194)
        b.add_doorway_wall_x(218.4, 156.0, 224.8, 184.0, 190.0, 2.0, 17.2, 5.0, 0.8, wet_marble, MAT_STONE, None, None, Some(8));
        b.add_floor_flat(218.0, 230.0, 180.0, 194.0, 2.0, ZoneId::SunkenVaults, wet_marble, MAT_WET_STONE, None, Some(8), MASK_STATIC);
        b.add_solid_wall(230.0, 230.8, 2.0, 10.0, 179.2, 194.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(218.0, 230.8, 2.0, 10.0, 179.2, 180.0, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(218.0, 230.8, 2.0, 10.0, 194.0, 194.8, wet_marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(218.0, 230.0, 9.4, 10.4, 180.0, 194.0, Rgb::new(38, 44, 60));
        b.push_mesh(build_water_quad(38.0, 34.0, water_col), Mat4::from_translation(Vec3::new(196.0, 2.12, 176.0)), MASK_STATIC);
        b.water_zones.push(WaterZone { min_x: 176.0, max_x: 216.0, min_z: 158.0, max_z: 194.0, surface_y: 2.12, exclude_circle: None });
        for &(bx, bz) in &[(182.0, 166.0), (208.0, 166.0), (186.0, 212.0), (206.0, 212.0)] {
            b.add_bookshelf_collided(Vec3::new(bx, 2.0, bz), 3.6, 5.8, 1.1);
        }
        b.add_chandelier(Vec3::new(198.0, 18.8, 196.0), 4.2, Rgb::PALE_FLAME, 26.0);
        b.add_statue_collided(Vec3::new(198.0, 9.0, 214.0), std::f32::consts::PI, 1.35, wet_marble);

        // Tomb #7 (Drowned Archive Tomb) & Arcane Bookshelf Stacks
        b.add_tomb_collided(Vec3::new(114.0, 12.0, 182.0), 0.0);
        for &(bx, bz) in &[(118.0, 204.0), (134.0, 204.0), (150.0, 204.0), (126.0, 216.0), (144.0, 216.0)] {
            b.add_bookshelf_collided(Vec3::new(bx, 2.0, bz), 3.6, 5.8, 1.1);
        }
        b.static_lights.push(PointLight::new(Vec3::new(134.0, 9.0, 208.0), Rgb::new(110, 175, 250), 28.0, 1.9));

        // =====================================================================
        // ZONE 11: OBSIDIAN CINDER TRENCH (Dungeon #6 -- EARLY-ACCESS Lv 20-26!)
        // Basalt Gorge: X: -114..-102, Z: +124..+156 (Y: 2 -> -12)
        // Trench: Continuous sculpted basalt TerrainPatch (X: -148..-84, Z: +68..+124) + real LavaZones!
        // =====================================================================
        b.add_ramp_z(-114.0, -102.0, 124.0, 156.0, -12.0, 2.0, ZoneId::CinderTrench, obsidian, 4.5, false, None);
        let mut ct_terrain = TerrainPatch::new_flat(
            -148.0,
            68.0,
            4.0,
            16,
            14,
            -12.0,
            ZoneId::CinderTrench,
            MAT_VOLCANIC_BASALT,
            obsidian,
        );
        ct_terrain.sculpt_with(|wx, wz, base| base + TerrainPatch::fbm2(wx, wz, 0.055, 3, 303) * 1.25);
        // Carve shallow sunken magma channels on lateral wings clear of west Ravine & east Ironhearth bridges
        for &(lx0, lx1, lz0, lz1) in &[
            (-148.0, -140.0, 68.0, 86.0),
            (-148.0, -140.0, 104.0, 122.0),
            (-92.0, -84.0, 68.0, 75.0),
            (-92.0, -84.0, 106.0, 122.0),
        ] {
            ct_terrain.flatten_rect(lx0, lx1, lz0, lz1, -12.6, 2.0);
            ct_terrain.paint_rect(lx0, lx1, lz0, lz1, None, Some(MAT_SCORCHED_STONE), Some(obsidian.scale(0.85)));
        }
        // Flatten center spine, entrances, bridges, enemies, traps, chest, NPC, & spawn
        ct_terrain.flatten_rect(-138.0, -94.0, 70.0, 124.0, -12.0, 3.5);
        ct_terrain.flatten_rect(-148.0, -136.0, 86.0, 104.0, -12.0, 3.0);
        ct_terrain.flatten_rect(-94.0, -84.0, 75.0, 105.0, -12.0, 3.0);
        ct_terrain.flatten_rect(-148.0, -84.0, 120.0, 124.0, -12.0, 2.5);
        ct_terrain.flatten_rect(-148.0, -84.0, 68.0, 71.0, -12.0, 2.5);
        b.add_terrain_patch(ct_terrain, 8.0);
        // West Wall: open volcanic arch (Z: 88..102) into NEW SMOLDERING FORGE RAVINE (X: -206..-148, Z: 68..126, Y=-12..-6)!
        b.add_doorway_wall_x(-148.4, 68.0, 124.8, 88.0, 102.0, -12.0, 18.0, 7.6, 0.8, obsidian, MAT_STONE, None, None, None);
        b.add_floor_flat(-206.0, -148.0, 68.0, 126.0, -12.0, ZoneId::CinderTrench, obsidian, MAT_STONE, None, None, MASK_STATIC);
        b.add_ramp_x(-192.0, -176.0, 88.0, 100.0, -6.0, -12.0, ZoneId::CinderTrench, obsidian, 1.4, false);
        b.add_floor_flat(-204.0, -192.0, 74.0, 118.0, -6.0, ZoneId::CinderTrench, obsidian.scale(1.1), MAT_METAL, None, None, MASK_STATIC);
        b.add_solid_wall(-206.8, -206.0, -12.0, 6.0, 68.0, 126.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-206.8, -148.0, -12.0, 6.0, 67.2, 68.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-206.8, -148.0, -12.0, 6.0, 126.0, 126.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_magma_sheet(14.0, 54.0), Mat4::from_translation(Vec3::new(-164.0, -12.4, 97.0)), MASK_STATIC);
        b.add_spire_collided(Vec3::new(-174.0, -12.0, 76.0), 7.2, 1.4, false);
        b.add_spire_collided(Vec3::new(-174.0, -12.0, 118.0), 6.8, 1.35, false);
        b.add_brazier_collided(Vec3::new(-196.0, -6.0, 82.0), true, caldera_red, 24.0, 2.2);
        b.add_brazier_collided(Vec3::new(-196.0, -6.0, 110.0), true, caldera_red, 24.0, 2.2);
        b.add_solid_wall(-148.8, -114.0, -12.0, 6.0, 124.0, 124.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-102.0, -83.2, -12.0, 6.0, 124.0, 124.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        // South Exit -> Magma Causeway to ASHCROWN VOLCANO CITADEL (X: -126..-114, Z = 68)
        b.add_doorway_wall_z(67.6, -148.8, -83.2, -126.0, -114.0, -12.0, 12.0, 7.2, 0.8, obsidian, MAT_STONE, None, None, None);
        // East Wall: open gateway Z:76..88 -> Ironhearth Outpost; SC #6 Cage Lift at Z:96..104
        b.add_solid_wall(-84.0, -83.2, -12.0, 0.0, 68.0, 76.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -83.2, -12.0, 0.0, 88.0, 96.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -83.2, -12.0, 0.0, 104.0, 124.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -83.2, -12.0, -6.6, 96.0, 104.0, obsidian, MAT_STONE, MASK_SHORTCUT_LOCKED_BASE << 6, Some(6), None, None);
        b.add_floor_flat(-84.0, -76.0, 96.0, 104.0, -12.0, ZoneId::CinderTrench, obsidian, MAT_METAL, Some(6), None, MASK_STATIC);
        b.add_solid_wall(-76.0, -75.2, -12.0, 0.0, 95.2, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -75.2, -12.0, 0.0, 95.2, 96.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-84.0, -75.2, -12.0, 0.0, 104.0, 104.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(-80.0, -12.0, 100.0)), MASK_STATIC);

        // Glowing Magma Fissure Streams + active Classic-Souls LavaZones clear of walkable walkways
        for &(lx0, lx1, lz0, lz1, ly) in &[
            (-147.0, -141.0, 70.0, 86.0, -12.35),
            (-147.0, -141.0, 104.0, 122.0, -12.35),
            (-91.0, -85.0, 69.0, 75.0, -12.35),
            (-91.0, -85.0, 106.0, 122.0, -12.35),
            (-171.0, -157.0, 70.0, 86.0, -12.25),
            (-171.0, -157.0, 104.0, 124.0, -12.25),
        ] {
            b.push_mesh(
                build_magma_sheet(lx1 - lx0, lz1 - lz0),
                Mat4::from_translation(Vec3::new((lx0 + lx1) * 0.5, ly, (lz0 + lz1) * 0.5)),
                MASK_STATIC,
            );
            b.add_lava_zone(LavaZone {
                min_x: lx0,
                max_x: lx1,
                min_z: lz0,
                max_z: lz1,
                surface_y: ly,
                damage_per_sec: 165.0,
                exclude_circle: None,
            });
        }
        b.add_lava_zone(LavaZone {
            min_x: -250.0,
            max_x: -30.0,
            min_z: -145.0,
            max_z: 66.0,
            surface_y: -19.8,
            damage_per_sec: 185.0,
            exclude_circle: None,
        });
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
        // Colossal Molten Lava Caldera Lake & Encircling Volcanic Crater Rim Ridges!
        b.push_mesh(
            build_magma_disk(118.0, 28),
            Mat4::from_translation(Vec3::new(-140.0, -20.0, -32.0)),
            MASK_STATIC,
        );
        let caldera_west_rim = crate::engine::mesh_curves::catmull_rom_chain(
            &[
                Vec3::new(-248.0, 48.0, 52.0),
                Vec3::new(-258.0, 66.0, -18.0),
                Vec3::new(-228.0, 74.0, -116.0),
                Vec3::new(-142.0, 80.0, -148.0),
                Vec3::new(-48.0, 70.0, -126.0),
                Vec3::new(-24.0, 52.0, -32.0),
            ],
            4,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_mountain_ridge(
                &caldera_west_rim,
                -20.0,
                44.0,
                193,
                obsidian.scale(0.95),
                MAT_VOLCANIC_BASALT,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );

        // Dramatic Obsidian Magma Causeway spanning straight over the Lava Lake (Z: +28..+68, Y: -8..-12)
        // Grounded by submerged masonry bridge piers descending into the lava lake (Y = -20.5)
        b.add_ramp_z(-126.0, -114.0, 28.0, 68.0, -8.0, -12.0, ZoneId::CalderaCastle, obsidian, 1.5, false, None);
        for &pz in &[34.0f32, 46.0, 58.0] {
            let deck_y = -8.0f32 - 4.0f32 * ((pz - 28.0) / 40.0);
            let pier_h = (deck_y - (-20.5f32)).max(2.0);
            b.push_mesh(
                build_pillar(0.95, pier_h, obsidian.scale(0.8)),
                Mat4::from_translation(Vec3::new(-125.0, -20.5, pz)),
                MASK_STATIC,
            );
            b.push_mesh(
                build_pillar(0.95, pier_h, obsidian.scale(0.8)),
                Mat4::from_translation(Vec3::new(-115.0, -20.5, pz)),
                MASK_STATIC,
            );
        }
        // Ground the Volcano Citadel island & Caldera Throne down into the molten caldera lake (Y = -20.5)
        b.push_mesh(
            crate::engine::mesh_curves::build_cliff_skirt(
                &[
                    Vec3::new(-216.0, -8.0, 26.0),
                    Vec3::new(-172.0, -8.0, 28.0),
                    Vec3::new(-108.0, -8.0, 28.0),
                    Vec3::new(-64.0, -8.0, 24.0),
                    Vec3::new(-64.0, 0.0, -34.0),
                    Vec3::new(-122.0, 0.0, -36.0),
                    Vec3::new(-122.0, 0.0, -76.0),
                    Vec3::new(-158.0, 0.0, -76.0),
                    Vec3::new(-158.0, 0.0, -36.0),
                    Vec3::new(-216.0, -8.0, -18.0),
                ],
                -20.5,
                211,
                obsidian.scale(0.82),
                MAT_VOLCANIC_BASALT,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        b.add_brazier_collided(Vec3::new(-124.5, -9.0, 38.0), true, caldera_red, 22.0, 2.2);
        b.add_brazier_collided(Vec3::new(-115.5, -9.0, 38.0), true, caldera_red, 22.0, 2.2);
        b.add_brazier_collided(Vec3::new(-124.5, -11.0, 56.0), true, caldera_red, 22.0, 2.2);
        b.add_brazier_collided(Vec3::new(-115.5, -11.0, 56.0), true, caldera_red, 22.0, 2.2);

        // Volcano Castle Outer Courtyard (Y = -8.0, X: -172..-108, Z: -4..+28) carved around crumbling pit (-121.7..-118.3, 6.0..9.4)
        b.add_floor_flat(-172.0, -121.7, -4.0, 28.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-121.7, -118.3, -4.0, 6.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-121.7, -118.3, 9.4, 28.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-118.3, -108.0, -4.0, 28.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        // Sunken Basalt Pit (-124..-116, 4..12, Y = -14.0) + IronChainNet escape back to Courtyard!
        b.add_floor_flat(-124.0, -116.0, 4.0, 12.0, -14.0, ZoneId::CalderaCastle, obsidian.scale(0.85), MAT_VOLCANIC_BASALT, None, None, MASK_STATIC);
        b.add_solid_wall(-124.6, -124.0, -14.0, -8.0, 3.4, 12.6, obsidian, MAT_VOLCANIC_BASALT, MASK_STATIC, None, None, None);
        b.add_solid_wall(-116.0, -115.4, -14.0, -8.0, 3.4, 12.6, obsidian, MAT_VOLCANIC_BASALT, MASK_STATIC, None, None, None);
        b.add_solid_wall(-124.0, -116.0, -14.0, -8.0, 3.4, 4.0, obsidian, MAT_VOLCANIC_BASALT, MASK_STATIC, None, None, None);
        b.add_solid_wall(-124.0, -116.0, -14.0, -8.0, 12.0, 12.6, obsidian, MAT_VOLCANIC_BASALT, MASK_STATIC, None, None, None);
        b.add_climb_ladder_or_net(ZoneId::CalderaCastle, Vec3::new(-116.4, -14.0, 8.0), -Vec3::X, 2.2, -14.0, -8.0, ClimbKind::IronChainNet);
        // Grand Castle Keep Ascent Stair (X: -148..-132, Z: -18..-4, Y: 0 -> -8)
        b.add_ramp_z(-148.0, -132.0, -18.0, -4.0, 0.0, -8.0, ZoneId::CalderaCastle, obsidian, 1.6, false, None);
        // Inner Castle Keep Hall & Battlements (Y = 0.0, X: -168..-112, Z: -36..-18)
        b.add_floor_flat(-168.0, -112.0, -36.0, -18.0, 0.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);

        // Castle Curtain Walls (North Gatehouse X:-126..-114; West Armory Gate Z:4..14; East Foundry Gate Z:4..14; South Boss Fog #3!)
        b.add_doorway_wall_z(28.4, -172.8, -107.2, -126.0, -114.0, -8.0, 14.0, 7.2, 1.0, obsidian, MAT_STONE, None, None, None);
        b.add_doorway_wall_x(-172.4, -36.8, 28.8, 4.0, 14.0, -8.0, 22.0, 7.2, 1.0, obsidian, MAT_STONE, None, None, None);
        b.add_doorway_wall_x(-107.6, -36.8, 28.8, 4.0, 14.0, -8.0, 22.0, 7.2, 1.0, obsidian, MAT_STONE, None, None, None);

        // NEW: ASHCROWN VOLCANO CITADEL WEST SIEGE RAMPART & ARMORY WING (X: -216..-172, Z: -18..+26, Y=-8.0..+4.0)
        b.add_floor_flat(-216.0, -172.0, -18.0, 26.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        b.add_ramp_z(-210.0, -198.0, -12.0, 12.0, 4.0, -8.0, ZoneId::CalderaCastle, obsidian, 1.6, false, None);
        // Split West Siege lower deck around stair well (X: -210..-198, Z: -12..-6)
        b.add_floor_flat(-214.0, -210.0, -18.0, -6.0, 4.0, ZoneId::CalderaCastle, obsidian.scale(1.1), MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-210.0, -198.0, -18.0, -12.0, 4.0, ZoneId::CalderaCastle, obsidian.scale(1.1), MAT_METAL, None, None, MASK_STATIC);
        b.add_floor_flat(-198.0, -180.0, -18.0, -6.0, 4.0, ZoneId::CalderaCastle, obsidian.scale(1.1), MAT_METAL, None, None, MASK_STATIC);
        b.add_parapet(-216.8, -216.0, -8.0, -18.0, 26.8, 2.2, obsidian);
        b.add_parapet(-216.8, -172.0, -8.0, 26.0, 26.8, 2.2, obsidian);
        b.add_parapet(-216.8, -172.0, -8.0, -18.8, -18.0, 2.2, obsidian);
        b.add_ballista_collided(Vec3::new(-206.0, 4.0, -12.0), std::f32::consts::PI, obsidian);
        b.add_ballista_collided(Vec3::new(-188.0, 4.0, -12.0), std::f32::consts::PI, obsidian);
        b.add_brazier_collided(Vec3::new(-194.0, -8.0, 18.0), true, caldera_red, 24.0, 2.2);
        b.add_brazier_collided(Vec3::new(-196.0, 4.0, -12.0), true, caldera_red, 24.0, 2.2);

        // NEW: ASHCROWN VOLCANO CITADEL EAST FORGEMASTER'S FOUNDRY WING (X: -108..-64, Z: -34..+24, Y=-8.0..0.0) + Destroyable Wall #9!
        b.add_floor_flat(-108.0, -64.0, -4.0, 24.0, -8.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, None, MASK_STATIC);
        b.add_ramp_z(-92.0, -78.0, -18.0, -4.0, 0.0, -8.0, ZoneId::CalderaCastle, obsidian, 1.5, false, None);
        b.add_floor_flat(-108.0, -64.0, -34.0, -18.0, 0.0, ZoneId::CalderaCastle, obsidian.scale(1.06), MAT_METAL, None, None, MASK_STATIC);
        b.add_solid_wall(-108.0, -63.2, -8.0, 12.0, 24.0, 24.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-108.0, -63.2, 0.0, 12.0, -34.8, -34.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        // Parapets bordering the molten lava chasm flanking the East Foundry ramp (Z = -4 and Z = -18)
        b.add_parapet(-108.0, -92.0, -8.0, -4.8, -4.0, 2.2, obsidian);
        b.add_parapet(-78.0, -64.0, -8.0, -4.8, -4.0, 2.2, obsidian);
        b.add_parapet(-108.0, -92.0, 0.0, -18.0, -17.2, 2.2, obsidian);
        b.add_parapet(-78.0, -64.0, 0.0, -18.0, -17.2, 2.2, obsidian);
        // Lower East Foundry Curtain Wall (Y=-8..12) + Upper East Foundry Wall with Destroyable Wall #9 (X=-64, Z=-28..-22, Y=0.0)
        b.add_solid_wall(-64.0, -63.2, -8.0, 12.0, -18.0, 24.8, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_doorway_wall_x(-63.6, -34.8, -18.0, -28.0, -22.0, 0.0, 12.0, 5.2, 0.8, obsidian, MAT_STONE, None, None, Some(9));
        b.add_floor_flat(-64.0, -52.0, -32.0, -18.0, 0.0, ZoneId::CalderaCastle, obsidian, MAT_METAL, None, Some(9), MASK_STATIC);
        b.add_solid_wall(-52.0, -51.2, 0.0, 10.0, -32.8, -17.2, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-64.0, -51.2, 0.0, 10.0, -32.8, -32.0, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-64.0, -51.2, 0.0, 10.0, -18.0, -17.2, obsidian, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-64.0, -52.0, 9.2, 10.2, -32.0, -18.0, obsidian.scale(0.8));
        b.add_brazier_collided(Vec3::new(-86.0, -8.0, 10.0), true, caldera_red, 26.0, 2.3);
        b.add_brazier_collided(Vec3::new(-84.0, 0.0, -26.0), true, caldera_red, 26.0, 2.3);
        b.add_statue_collided(Vec3::new(-72.0, 0.0, -30.0), 0.0, 1.4, obsidian);
        b.add_hanging_cage(Vec3::new(-140.0, 12.0, -22.0), 3.2);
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

        // West Gaol Wall: open portal (Z: 294..304) into NEW EXECUTIONER'S DEEP PIT & HANGING CATWALKS (X: -248..-196, Z: 236..308, Y=-10..+4)!
        b.add_doorway_wall_x(-196.4, 236.0, 308.8, 294.0, 304.0, -4.0, 23.5, 6.2, 0.8, crypt_stone, MAT_STONE, None, None, None);
        b.add_ramp_x(-214.0, -196.0, 294.0, 304.0, -10.0, -4.0, ZoneId::AbyssalGaol, crypt_stone, 4.8, true);
        b.add_floor_flat(-248.0, -196.0, 236.0, 308.0, -10.0, ZoneId::AbyssalGaol, crypt_stone.scale(0.6), MAT_WET_STONE, None, None, MASK_STATIC);
        // Upper Warden's Catwalk (Y=+4.0) overlooking the Executioner's Pit!
        b.add_ramp_z(-242.0, -230.0, 260.0, 284.0, 4.0, -10.0, ZoneId::AbyssalGaol, rust_iron, 1.3, false, None);
        b.add_floor_flat(-246.0, -200.0, 238.0, 260.0, 4.0, ZoneId::AbyssalGaol, rust_iron, MAT_METAL, None, None, MASK_STATIC);
        b.add_ceiling_slab(-248.0, -196.0, 16.0, 17.0, 236.0, 308.0, Rgb::new(22, 22, 30));
        b.add_solid_wall(-248.8, -248.0, -10.0, 16.5, 236.0, 308.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-248.8, -196.0, -10.0, 16.5, 235.2, 236.0, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-248.8, -196.0, -10.0, 16.5, 308.0, 308.8, crypt_stone, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_hanging_cage(Vec3::new(-218.0, 16.0, 276.0), 5.0);
        b.add_hanging_cage(Vec3::new(-228.0, 16.0, 294.0), 5.5);
        b.add_hanging_cage(Vec3::new(-182.0, 19.0, 258.0), 5.2);
        b.add_brazier_collided(Vec3::new(-222.0, -10.0, 286.0), true, Rgb::new(150, 90, 240), 22.0, 2.0);
        b.add_brazier_collided(Vec3::new(-222.0, 4.0, 248.0), true, Rgb::PALE_FLAME, 20.0, 1.9);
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
        // Deep 22m viaduct support piers & spandrel arches anchoring Grand Viaduct & High Bridge down into chasm (Y = -10.0)
        for &(px, pz, top_y) in &[
            (-35.0f32, 232.0f32, 4.8f32),
            (-13.0, 232.0, 4.8),
            (-35.0, 246.0, 9.8),
            (-13.0, 246.0, 9.8),
            (-35.0, 260.0, 11.8),
            (11.0, 260.0, 11.8),
            (-47.0, 241.0, 11.8),
        ] {
            let ph = (top_y - (-10.0f32)).max(2.0);
            b.push_mesh(
                build_pillar(0.95, ph, marble.scale(0.75)),
                Mat4::from_translation(Vec3::new(px, -10.0, pz)),
                MASK_STATIC,
            );
        }
        b.push_mesh(
            build_gothic_arch(24.0, 21.5, 1.8, marble.scale(0.78)),
            Mat4::from_translation(Vec3::new(-24.0, -10.0, 252.0)),
            MASK_STATIC,
        );
        b.push_mesh(
            build_gothic_arch(12.0, 21.5, 1.4, marble.scale(0.78)),
            Mat4::from_translation(Vec3::new(-42.0, -10.0, 241.0)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
            MASK_STATIC,
        );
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
        for &vz in &[276.0, 292.0, 308.0] {
            b.push_mesh(
                crate::engine::mesh_curves::build_gothic_vault_bay(
                    Vec3::new(-12.0, 22.8, vz),
                    48.0,
                    16.0,
                    22.8,
                    4.4,
                    marble.scale(0.88),
                    MAT_CARVED_MARBLE,
                ),
                Mat4::IDENTITY,
                MASK_STATIC,
            );
        }

        // West Nave Wall: Destroyable Apse Wall #5 (Z: 280..286) + Open West Cathedral Chapel Portal (Z: 296..306)!
        b.add_doorway_wall_x(-36.4, 268.0, 294.0, 280.0, 286.0, 12.0, 16.0, 5.0, 0.8, marble, MAT_STONE, None, None, Some(5));
        b.add_doorway_wall_x(-36.4, 294.0, 316.8, 298.0, 306.0, 12.0, 16.0, 6.2, 0.8, marble, MAT_STONE, None, None, None);
        b.add_floor_flat(-46.0, -36.0, 278.0, 288.0, 12.0, ZoneId::SepulcherNave, marble, MAT_WET_STONE, None, Some(5), MASK_STATIC);
        b.add_solid_wall(-46.8, -46.0, 12.0, 20.0, 277.2, 288.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-46.8, -36.0, 12.0, 20.0, 277.2, 278.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-46.8, -36.0, 12.0, 20.0, 288.0, 288.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-46.0, -36.0, 19.2, 20.2, 278.0, 288.0, marble.scale(0.7));
        // NEW: WEST CATHEDRAL CRYPT CHAPEL (X: -66..-36, Z: 294..316, Y=12.0)
        b.add_floor_flat(-66.0, -36.0, 294.0, 316.0, 12.0, ZoneId::SepulcherNave, marble.scale(0.85), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(-66.8, -66.0, 12.0, 24.0, 293.2, 316.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-66.8, -36.0, 12.0, 24.0, 293.2, 294.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(-66.8, -36.0, 12.0, 24.0, 316.0, 316.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(-66.0, -36.0, 23.2, 24.2, 294.0, 316.0, marble.scale(0.68));
        b.add_sarcophagus_collided(Vec3::new(-58.0, 12.0, 305.0), std::f32::consts::FRAC_PI_2, marble);
        b.add_chandelier(Vec3::new(-52.0, 23.2, 305.0), 4.0, Rgb::PALE_FLAME, 22.0);

        // East Nave Wall: SC #3 Lift (Z: 274..280) + Open East Cathedral Chapel Portal (Z: 292..300)!
        b.add_doorway_wall_x(12.4, 268.0, 288.0, 274.0, 280.0, 12.0, 16.0, 5.5, 0.8, marble, MAT_STONE, Some(3), None, None);
        b.add_doorway_wall_x(12.4, 288.0, 316.8, 292.0, 300.0, 12.0, 16.0, 6.2, 0.8, marble, MAT_STONE, None, None, None);
        b.add_floor_flat(12.0, 18.0, 274.0, 280.0, 12.0, ZoneId::SepulcherNave, marble, MAT_METAL, Some(3), None, MASK_STATIC);
        b.add_solid_wall(18.0, 18.8, 12.0, 20.0, 273.2, 280.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(12.0, 18.8, 12.0, 20.0, 273.2, 274.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(12.0, 18.8, 12.0, 20.0, 280.0, 280.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.push_mesh(build_cage_lift(3.2, 4.2), Mat4::from_translation(Vec3::new(15.0, 12.0, 277.0)), MASK_STATIC);
        // NEW: EAST CATHEDRAL RELIQUARY CHAPEL (X: +12..+42, Z: 288..314, Y=12.0)
        b.add_floor_flat(12.0, 42.0, 288.0, 314.0, 12.0, ZoneId::SepulcherNave, marble.scale(0.85), MAT_WET_STONE, None, None, MASK_STATIC);
        b.add_solid_wall(42.0, 42.8, 12.0, 24.0, 287.2, 314.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(12.0, 42.8, 12.0, 24.0, 287.2, 288.0, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_solid_wall(12.0, 42.8, 12.0, 24.0, 314.0, 314.8, marble, MAT_STONE, MASK_STATIC, None, None, None);
        b.add_ceiling_slab(12.0, 42.0, 23.2, 24.2, 288.0, 314.0, marble.scale(0.68));
        b.add_statue_collided(Vec3::new(36.0, 12.0, 301.0), -std::f32::consts::FRAC_PI_2, 1.5, marble);
        b.add_chandelier(Vec3::new(26.0, 23.2, 301.0), 4.0, Rgb::EMBER, 22.0);
        b.add_chandelier(Vec3::new(-12.0, 27.2, 282.0), 5.0, Rgb::PALE_FLAME, 26.0);
        b.add_chandelier(Vec3::new(-12.0, 27.2, 308.0), 4.2, Rgb::PALE_FLAME, 26.0);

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
        let mut tombs = vec![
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
            SpikeTombPoint {
                index: 8,
                name: "Cinder & Tankard Room Tomb",
                zone: ZoneId::AshenvaleTown,
                pos: Vec3::new(15.8, 12.0, 128.0),
                yaw: -std::f32::consts::FRAC_PI_2,
                stand_pos: Vec3::new(13.8, 12.0, 130.6),
            },
            SpikeTombPoint {
                index: 9,
                name: "Drowned Anchor Room Tomb",
                zone: ZoneId::MirewatchHamlet,
                pos: Vec3::new(-82.8, 2.35, 132.4),
                yaw: 0.0,
                stand_pos: Vec3::new(-82.8, 2.35, 134.8),
            },
            SpikeTombPoint {
                index: 10,
                name: "Brimstone Flagon Room Tomb",
                zone: ZoneId::IronhearthCamp,
                pos: Vec3::new(-55.6, -12.0, 75.5),
                yaw: 0.0,
                stand_pos: Vec3::new(-55.6, -12.0, 77.9),
            },
        ];

        // =====================================================================
        // 9 DS1-STYLE PROGRESSIVE SHORTCUTS
        // =====================================================================
        let mut shortcuts = vec![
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

        // =====================================================================
        // 4 BOSS FOG GATES (Syrith, Malakor, Vaelor, Ignis of the Volcano Castle)
        // =====================================================================
        let mut fog_gates = vec![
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

        // =====================================================================
        // 10 DESTROYABLE / ILLUSORY WALLS
        // =====================================================================
        let mut destroyable_walls = vec![
            DestroyableWallPoint { index: 0, zone: ZoneId::WeepingCatacombs, center: Vec3::new(96.4, 14.0, 165.0), radius: 3.4, hint: "Fractured Crypt Masonry" },
            DestroyableWallPoint { index: 1, zone: ZoneId::BlightedHollow, center: Vec3::new(35.0, 6.0, 268.4), radius: 3.4, hint: "Root-Cracked Stone Wall" },
            DestroyableWallPoint { index: 2, zone: ZoneId::SunkenVaults, center: Vec3::new(164.4, 4.0, 207.0), radius: 3.4, hint: "False Archive Bookshelf" },
            DestroyableWallPoint { index: 3, zone: ZoneId::CalderaCastle, center: Vec3::new(-168.4, 2.0, -27.0), radius: 3.4, hint: "Cracked Obsidian Vault Wall" },
            DestroyableWallPoint { index: 4, zone: ZoneId::AbyssalGaol, center: Vec3::new(-181.0, -2.0, 308.4), radius: 3.4, hint: "Hollow Prison Cell Wall" },
            DestroyableWallPoint { index: 5, zone: ZoneId::SepulcherNave, center: Vec3::new(-36.4, 14.0, 283.0), radius: 3.4, hint: "Illusory Cathedral Apse" },
            DestroyableWallPoint { index: 6, zone: ZoneId::WeepingCatacombs, center: Vec3::new(152.4, -2.0, 259.0), radius: 3.4, hint: "Sealed Ossuary Reliquary Wall" },
            DestroyableWallPoint { index: 7, zone: ZoneId::BlightedHollow, center: Vec3::new(67.0, 0.0, 314.4), radius: 3.4, hint: "Blight-Cracked Alchemist Masonry" },
            DestroyableWallPoint { index: 8, zone: ZoneId::SunkenVaults, center: Vec3::new(218.4, 4.0, 187.0), radius: 3.4, hint: "Hidden Forbidden Grimoire Wall" },
            DestroyableWallPoint { index: 9, zone: ZoneId::CalderaCastle, center: Vec3::new(-63.6, 2.0, -25.0), radius: 3.4, hint: "Scorched Foundry Vault Seal" },
        ];

        // =====================================================================
        // 12 MOVING DUNGEON PLATFORMS & 50 CHOREOGRAPHED TRAPS ACROSS ALL 8 TYPES
        // =====================================================================
        let mut moving_platforms = vec![
            MovingPlatform { orbit_radius: 0.0, id: 0, zone: ZoneId::RustCloister, pos_a: Vec3::new(-118.0, 12.2, 264.0), pos_b: Vec3::new(-118.0, 16.0, 264.0), half_extents: Vec3::new(3.0, 0.35, 3.0), speed: 0.85, phase_offset: 0.0, color: rust_iron },
            MovingPlatform { orbit_radius: 0.0, id: 1, zone: ZoneId::FrostfangAbyss, pos_a: Vec3::new(112.0, 12.2, 134.0), pos_b: Vec3::new(128.0, 12.2, 134.0), half_extents: Vec3::new(3.2, 0.35, 3.2), speed: 0.9, phase_offset: 1.1, color: glacial_ice },
            MovingPlatform { orbit_radius: 0.0, id: 2, zone: ZoneId::CalderaCastle, pos_a: Vec3::new(-156.0, -7.8, 12.0), pos_b: Vec3::new(-156.0, 0.0, -14.0), half_extents: Vec3::new(3.4, 0.4, 3.4), speed: 0.75, phase_offset: 2.0, color: obsidian },
            MovingPlatform { orbit_radius: 0.0, id: 3, zone: ZoneId::AbyssalGaol, pos_a: Vec3::new(-182.0, -3.8, 266.0), pos_b: Vec3::new(-182.0, 12.0, 266.0), half_extents: Vec3::new(3.2, 0.4, 3.2), speed: 0.7, phase_offset: 0.5, color: crypt_stone },
            MovingPlatform { orbit_radius: 0.0, id: 4, zone: ZoneId::BlightedHollow, pos_a: Vec3::new(72.0, -1.8, 304.0), pos_b: Vec3::new(72.0, 5.0, 304.0), half_extents: Vec3::new(3.0, 0.35, 3.0), speed: 0.8, phase_offset: 0.4, color: Rgb::new(58, 66, 52) },
            MovingPlatform { orbit_radius: 0.0, id: 5, zone: ZoneId::SunkenVaults, pos_a: Vec3::new(174.0, 2.2, 186.0), pos_b: Vec3::new(174.0, 9.0, 186.0), half_extents: Vec3::new(3.0, 0.35, 3.0), speed: 0.82, phase_offset: 1.4, color: wet_marble },
            MovingPlatform { orbit_radius: 0.0, id: 6, zone: ZoneId::FrostfangAbyss, pos_a: Vec3::new(170.0, 4.2, 124.0), pos_b: Vec3::new(194.0, 4.2, 124.0), half_extents: Vec3::new(3.2, 0.35, 3.2), speed: 0.95, phase_offset: 0.2, color: glacial_ice },
            MovingPlatform { orbit_radius: 0.0, id: 7, zone: ZoneId::FrostfangAbyss, pos_a: Vec3::new(194.0, 4.2, 146.0), pos_b: Vec3::new(170.0, 4.2, 146.0), half_extents: Vec3::new(3.2, 0.35, 3.2), speed: 0.95, phase_offset: 2.2, color: glacial_ice },
            MovingPlatform { orbit_radius: 0.0, id: 8, zone: ZoneId::CinderTrench, pos_a: Vec3::new(-164.0, -11.8, 82.0), pos_b: Vec3::new(-164.0, -11.8, 112.0), half_extents: Vec3::new(3.4, 0.4, 3.4), speed: 0.78, phase_offset: 0.9, color: obsidian },
            MovingPlatform { orbit_radius: 0.0, id: 9, zone: ZoneId::CalderaCastle, pos_a: Vec3::new(-188.0, -7.8, 10.0), pos_b: Vec3::new(-188.0, 4.0, -2.0), half_extents: Vec3::new(3.4, 0.4, 3.4), speed: 0.72, phase_offset: 1.6, color: obsidian },
            MovingPlatform { orbit_radius: 0.0, id: 10, zone: ZoneId::AbyssalGaol, pos_a: Vec3::new(-214.0, -9.8, 266.0), pos_b: Vec3::new(-214.0, 4.0, 266.0), half_extents: Vec3::new(3.2, 0.4, 3.2), speed: 0.74, phase_offset: 0.7, color: rust_iron },
            MovingPlatform { orbit_radius: 0.0, id: 11, zone: ZoneId::SunkenBasin, pos_a: Vec3::new(-156.0, 2.2, 194.0), pos_b: Vec3::new(-138.0, 2.2, 194.0), half_extents: Vec3::new(3.0, 0.35, 3.0), speed: 0.85, phase_offset: 0.0, color: wet_marble },
        ];

        let mut traps = vec![
            // Pantheon East Trial Gauntlet Hall (Early Explorer Trap Trial!)
            // Pantheon East Trial Gauntlet Hall (walled X: 34.4..41.6 so spikes & buzzsaws span wall-to-wall!)
            DungeonTrap { id: 0, kind: TrapKind::FloorSpikes, zone: ZoneId::AshenSanctuary, pos: Vec3::new(38.0, 28.0, -24.0), radius: 3.5, period: 3.4, phase_offset: 0.0, damage: 18.0, axis_z: false },
            DungeonTrap { id: 1, kind: TrapKind::SawbladeTrack, zone: ZoneId::AshenSanctuary, pos: Vec3::new(38.0, 28.0, -28.0), radius: 3.5, period: 3.2, phase_offset: 0.6, damage: 22.0, axis_z: false },
            DungeonTrap { id: 2, kind: TrapKind::DartSlit, zone: ZoneId::AshenSanctuary, pos: Vec3::new(38.0, 28.0, -32.0), radius: 3.2, period: 4.0, phase_offset: 1.2, damage: 18.0, axis_z: false },
            // Torch Cavern East Side Ledge Ambush
            DungeonTrap { id: 3, kind: TrapKind::DartSlit, zone: ZoneId::TorchProcessional, pos: Vec3::new(15.0, 28.0, 70.0), radius: 1.4, period: 3.8, phase_offset: 0.4, damage: 20.0, axis_z: true },
            // Frostpeak High Watchtower Peak Traps
            DungeonTrap { id: 4, kind: TrapKind::FrostGeyser, zone: ZoneId::FrostpeakOverlook, pos: Vec3::new(-58.0, 34.0, 108.0), radius: 1.9, period: 3.2, phase_offset: 0.0, damage: 26.0, axis_z: false },
            DungeonTrap { id: 5, kind: TrapKind::CrushingBlock, zone: ZoneId::FrostpeakOverlook, pos: Vec3::new(-64.0, 34.0, 100.0), radius: 1.8, period: 3.6, phase_offset: 1.0, damage: 36.0, axis_z: false },
            DungeonTrap { id: 6, kind: TrapKind::FrostGeyser, zone: ZoneId::FrostpeakOverlook, pos: Vec3::new(-68.0, 34.0, 114.0), radius: 1.9, period: 3.2, phase_offset: 1.6, damage: 26.0, axis_z: false },
            // Windswept Graveyard Hidden Crypt Cellar
            DungeonTrap { id: 7, kind: TrapKind::FloorSpikes, zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(-40.0, 6.0, 141.0), radius: 1.5, period: 3.2, phase_offset: 0.0, damage: 24.0, axis_z: false },
            DungeonTrap { id: 8, kind: TrapKind::CrushingBlock, zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(-40.0, 6.0, 137.0), radius: 1.7, period: 3.5, phase_offset: 0.8, damage: 34.0, axis_z: false },
            // Weeping Catacombs & Deep Ossuary Labyrinth (Sen's-style underground gauntlet!)
            DungeonTrap { id: 9, kind: TrapKind::FloorSpikes, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(66.0, 12.0, 178.0), radius: 1.5, period: 3.4, phase_offset: 0.0, damage: 28.0, axis_z: false },
            DungeonTrap { id: 10, kind: TrapKind::PendulumBlade, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(73.0, 7.0, 200.0), radius: 2.2, period: 2.8, phase_offset: 0.5, damage: 34.0, axis_z: false },
            DungeonTrap { id: 11, kind: TrapKind::DartSlit, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(50.0, 2.0, 220.0), radius: 1.5, period: 3.8, phase_offset: 1.4, damage: 30.0, axis_z: false },
            DungeonTrap { id: 12, kind: TrapKind::SawbladeTrack, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(10.0, 2.0, 220.0), radius: 3.0, period: 3.4, phase_offset: 0.0, damage: 32.0, axis_z: false },
            DungeonTrap { id: 13, kind: TrapKind::CrushingBlock, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(110.0, 2.0, 240.0), radius: 1.9, period: 3.3, phase_offset: 0.2, damage: 42.0, axis_z: false },
            DungeonTrap { id: 14, kind: TrapKind::PendulumBlade, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(144.0, -4.0, 250.0), radius: 2.2, period: 2.6, phase_offset: 0.7, damage: 40.0, axis_z: false },
            DungeonTrap { id: 15, kind: TrapKind::SawbladeTrack, zone: ZoneId::WeepingCatacombs, pos: Vec3::new(124.0, -4.0, 266.0), radius: 2.6, period: 3.0, phase_offset: 1.1, damage: 36.0, axis_z: true },
            // Blighted Warrens & Festering Root Depths (Toxic Trap Gauntlet!)
            DungeonTrap { id: 16, kind: TrapKind::FloorSpikes, zone: ZoneId::BlightedHollow, pos: Vec3::new(34.0, 4.0, 240.0), radius: 1.6, period: 3.0, phase_offset: 0.8, damage: 34.0, axis_z: false },
            DungeonTrap { id: 17, kind: TrapKind::PoisonVent, zone: ZoneId::BlightedHollow, pos: Vec3::new(56.0, -2.0, 292.0), radius: 2.2, period: 3.6, phase_offset: 0.0, damage: 26.0, axis_z: false },
            DungeonTrap { id: 18, kind: TrapKind::PoisonVent, zone: ZoneId::BlightedHollow, pos: Vec3::new(68.0, -2.0, 304.0), radius: 2.2, period: 3.6, phase_offset: 1.8, damage: 26.0, axis_z: false },
            DungeonTrap { id: 19, kind: TrapKind::SawbladeTrack, zone: ZoneId::BlightedHollow, pos: Vec3::new(64.0, -2.0, 296.0), radius: 2.6, period: 2.9, phase_offset: 0.5, damage: 38.0, axis_z: false },
            DungeonTrap { id: 20, kind: TrapKind::FloorSpikes, zone: ZoneId::BlightedHollow, pos: Vec3::new(86.0, 5.0, 302.0), radius: 1.5, period: 2.8, phase_offset: 1.1, damage: 36.0, axis_z: false },
            // Sunken Basin Bell-Tower Island Causeway
            DungeonTrap { id: 21, kind: TrapKind::FloorSpikes, zone: ZoneId::SunkenBasin, pos: Vec3::new(-148.0, 2.0, 194.0), radius: 1.6, period: 3.1, phase_offset: 0.3, damage: 36.0, axis_z: false },
            DungeonTrap { id: 22, kind: TrapKind::PendulumBlade, zone: ZoneId::SunkenBasin, pos: Vec3::new(-178.0, 5.0, 195.0), radius: 2.2, period: 2.7, phase_offset: 0.0, damage: 42.0, axis_z: true },
            DungeonTrap { id: 23, kind: TrapKind::DartSlit, zone: ZoneId::SunkenBasin, pos: Vec3::new(-192.0, 8.0, 196.0), radius: 1.5, period: 3.5, phase_offset: 0.9, damage: 34.0, axis_z: false },
            // Rust Cloister & Iron Belfry (SEN'S FORTRESS PENDULUM & PISTON GAUNTLET!)
            DungeonTrap { id: 24, kind: TrapKind::PendulumBlade, zone: ZoneId::RustCloister, pos: Vec3::new(-98.0, 12.0, 250.0), radius: 2.2, period: 2.8, phase_offset: 0.0, damage: 46.0, axis_z: false },
            DungeonTrap { id: 25, kind: TrapKind::PendulumBlade, zone: ZoneId::RustCloister, pos: Vec3::new(-98.0, 13.5, 261.0), radius: 2.2, period: 2.8, phase_offset: 0.9, damage: 48.0, axis_z: false },
            DungeonTrap { id: 26, kind: TrapKind::PendulumBlade, zone: ZoneId::RustCloister, pos: Vec3::new(-98.0, 15.0, 268.0), radius: 2.2, period: 2.8, phase_offset: 1.8, damage: 50.0, axis_z: false },
            DungeonTrap { id: 27, kind: TrapKind::CrushingBlock, zone: ZoneId::RustCloister, pos: Vec3::new(-60.0, 12.0, 255.0), radius: 2.0, period: 3.1, phase_offset: 0.4, damage: 54.0, axis_z: false },
            DungeonTrap { id: 28, kind: TrapKind::SawbladeTrack, zone: ZoneId::RustCloister, pos: Vec3::new(-56.0, 18.0, 276.0), radius: 2.4, period: 2.7, phase_offset: 1.0, damage: 46.0, axis_z: false },
            // Drowned Archive Grand Reading Rotunda
            DungeonTrap { id: 29, kind: TrapKind::SawbladeTrack, zone: ZoneId::SunkenVaults, pos: Vec3::new(192.0, 2.0, 182.0), radius: 2.8, period: 2.8, phase_offset: 0.2, damage: 50.0, axis_z: true },
            DungeonTrap { id: 30, kind: TrapKind::DartSlit, zone: ZoneId::SunkenVaults, pos: Vec3::new(198.0, 9.0, 198.0), radius: 1.6, period: 3.4, phase_offset: 0.8, damage: 48.0, axis_z: false },
            DungeonTrap { id: 31, kind: TrapKind::CrushingBlock, zone: ZoneId::SunkenVaults, pos: Vec3::new(198.0, 2.0, 206.0), radius: 2.0, period: 3.2, phase_offset: 1.3, damage: 56.0, axis_z: false },
            // Frostfang Abyss & Crystalline Glacier Cavern
            DungeonTrap { id: 32, kind: TrapKind::FrostGeyser, zone: ZoneId::FrostfangAbyss, pos: Vec3::new(112.0, 12.0, 140.0), radius: 2.2, period: 3.0, phase_offset: 0.0, damage: 56.0, axis_z: false },
            DungeonTrap { id: 33, kind: TrapKind::FrostGeyser, zone: ZoneId::FrostfangAbyss, pos: Vec3::new(178.0, 4.0, 132.0), radius: 2.2, period: 2.9, phase_offset: 1.1, damage: 60.0, axis_z: false },
            DungeonTrap { id: 34, kind: TrapKind::PendulumBlade, zone: ZoneId::FrostfangAbyss, pos: Vec3::new(184.0, 10.0, 108.0), radius: 2.3, period: 2.5, phase_offset: 0.5, damage: 62.0, axis_z: false },
            // Obsidian Cinder Trench & Smoldering Forge Ravine
            DungeonTrap { id: 35, kind: TrapKind::LavaJet, zone: ZoneId::CinderTrench, pos: Vec3::new(-116.0, -12.0, 92.0), radius: 2.4, period: 3.6, phase_offset: 1.2, damage: 64.0, axis_z: false },
            DungeonTrap { id: 36, kind: TrapKind::LavaJet, zone: ZoneId::CinderTrench, pos: Vec3::new(-172.0, -12.0, 96.0), radius: 2.4, period: 3.1, phase_offset: 0.4, damage: 66.0, axis_z: false },
            DungeonTrap { id: 37, kind: TrapKind::CrushingBlock, zone: ZoneId::CinderTrench, pos: Vec3::new(-196.0, -6.0, 96.0), radius: 2.1, period: 3.0, phase_offset: 1.5, damage: 72.0, axis_z: false },
            // Ashcrown Volcano Citadel (Causeway + Courtyard + West Armory + East Foundry!)
            DungeonTrap { id: 38, kind: TrapKind::PendulumBlade, zone: ZoneId::CalderaCastle, pos: Vec3::new(-120.0, -10.0, 46.0), radius: 2.4, period: 2.4, phase_offset: 0.0, damage: 72.0, axis_z: false },
            DungeonTrap { id: 39, kind: TrapKind::LavaJet, zone: ZoneId::CalderaCastle, pos: Vec3::new(-136.0, -8.0, 10.0), radius: 2.4, period: 3.2, phase_offset: 1.8, damage: 70.0, axis_z: false },
            DungeonTrap { id: 40, kind: TrapKind::PendulumBlade, zone: ZoneId::CalderaCastle, pos: Vec3::new(-140.0, 0.0, -26.0), radius: 2.4, period: 2.5, phase_offset: 0.4, damage: 74.0, axis_z: false },
            DungeonTrap { id: 41, kind: TrapKind::CrushingBlock, zone: ZoneId::CalderaCastle, pos: Vec3::new(-194.0, -8.0, 6.0), radius: 2.2, period: 2.9, phase_offset: 0.8, damage: 78.0, axis_z: false },
            DungeonTrap { id: 42, kind: TrapKind::SawbladeTrack, zone: ZoneId::CalderaCastle, pos: Vec3::new(-86.0, -8.0, 8.0), radius: 2.8, period: 2.6, phase_offset: 0.3, damage: 74.0, axis_z: false },
            DungeonTrap { id: 43, kind: TrapKind::LavaJet, zone: ZoneId::CalderaCastle, pos: Vec3::new(-84.0, 0.0, -24.0), radius: 2.4, period: 2.9, phase_offset: 1.2, damage: 76.0, axis_z: false },
            // Abyssal Gaol & Executioner's Deep Pit (Endgame Torture Corridor!)
            DungeonTrap { id: 44, kind: TrapKind::PendulumBlade, zone: ZoneId::AbyssalGaol, pos: Vec3::new(-158.0, -4.0, 300.0), radius: 2.4, period: 2.4, phase_offset: 0.9, damage: 84.0, axis_z: false },
            DungeonTrap { id: 45, kind: TrapKind::CrushingBlock, zone: ZoneId::AbyssalGaol, pos: Vec3::new(-222.0, -10.0, 294.0), radius: 2.2, period: 2.7, phase_offset: 0.2, damage: 88.0, axis_z: false },
            DungeonTrap { id: 46, kind: TrapKind::SawbladeTrack, zone: ZoneId::AbyssalGaol, pos: Vec3::new(-222.0, -10.0, 276.0), radius: 3.0, period: 2.5, phase_offset: 1.1, damage: 84.0, axis_z: false },
            // Grand Viaduct & Sepulcher Nave Cathedral Gauntlet
            DungeonTrap { id: 47, kind: TrapKind::PendulumBlade, zone: ZoneId::GrandViaduct, pos: Vec3::new(-24.0, 7.0, 238.0), radius: 2.3, period: 2.7, phase_offset: 0.3, damage: 56.0, axis_z: false },
            DungeonTrap { id: 48, kind: TrapKind::CrushingBlock, zone: ZoneId::SepulcherNave, pos: Vec3::new(-12.0, 12.0, 286.0), radius: 2.1, period: 3.1, phase_offset: 0.6, damage: 68.0, axis_z: false },
            DungeonTrap { id: 49, kind: TrapKind::SawbladeTrack, zone: ZoneId::SepulcherNave, pos: Vec3::new(26.0, 12.0, 301.0), radius: 2.6, period: 2.6, phase_offset: 0.0, damage: 66.0, axis_z: true },
        ];

        // =====================================================================
        // WORLD PICKUPS (All Base Weapons, 5 Discoverable Armor Sets, Shards & Items)
        // =====================================================================
        let mut pickups = vec![
            WorldPickup { id: 0, code_name: "Pickup_Graveyard_01", label: "Black Iron Shards x3 + Lumen Flashbang x2", zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(-8.0, 12.0, 184.0), reward: PickupReward::ShardsAndFlashbang { shards: 3, flashbangs: 2 } },
            WorldPickup { id: 1, code_name: "Pickup_WatchersSword", label: "Watcher's Sword", zone: ZoneId::FrostpeakOverlook, pos: Vec3::new(14.0, 28.0, 104.0), reward: PickupReward::Weapon(WeaponId::WatchersSword) },
            WorldPickup { id: 2, code_name: "Pickup_BloodlettingDirk", label: "Bloodletting Dirk", zone: ZoneId::BlightedHollow, pos: Vec3::new(42.0, 4.0, 250.0), reward: PickupReward::Weapon(WeaponId::BloodlettingDirk) },
            WorldPickup { id: 3, code_name: "Pickup_CryptSpear", label: "Crypt Spear", zone: ZoneId::WeepingCatacombs, pos: Vec3::new(82.0, 12.0, 178.0), reward: PickupReward::Weapon(WeaponId::CryptSpear) },
            WorldPickup { id: 4, code_name: "Pickup_AshCleaver", label: "Ash Cleaver", zone: ZoneId::SunkenBasin, pos: Vec3::new(-120.0, 2.0, 188.0), reward: PickupReward::Weapon(WeaponId::AshCleaver) },
            WorldPickup { id: 5, code_name: "Pickup_BoneCrossbow", label: "Bone Crossbow", zone: ZoneId::WindsweptGraveyard, pos: Vec3::new(26.0, 12.0, 188.0), reward: PickupReward::Weapon(WeaponId::BoneCrossbow) },
            WorldPickup { id: 6, code_name: "Pickup_OssuaryMaul", label: "Ossuary Maul", zone: ZoneId::RustCloister, pos: Vec3::new(-109.0, 12.0, 250.0), reward: PickupReward::Weapon(WeaponId::OssuaryMaul) },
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

        // Phase 3: Richly dress Pantheon, Summit & all 19 existing zones
        crate::game::world_dressing::dress_existing_zones(&mut b, &mut traps);
        // Phase 4: Build 3 Living Towns/Taverns (with Paid Private Room Tombs) & Whispering Woods!
        crate::game::world_towns::build_living_towns_and_woods(&mut b);
        // Phase 5: Build 7 Interconnected Multi-Level Dungeons, 2 New Boss Arenas & 18-Shortcut Web!
        crate::game::world_dungeons::build_phase5_dungeons(
            &mut b,
            &mut tombs,
            &mut shortcuts,
            &mut fog_gates,
            &mut destroyable_walls,
            &mut moving_platforms,
            &mut traps,
        );
        // Phase C: Mont Hiemal on the open world (Pantheon, Hautcol, Fort of the Pass).
        let open_world = std::sync::Arc::new(crate::game::open_world::OpenWorld::new());
        crate::game::world_hiemal::build_mont_hiemal(
            &mut b,
            &open_world,
            &mut tombs,
            &mut shortcuts,
            &mut fog_gates,
            &mut pickups,
            &mut traps,
        );
        // Phases D-H: Ashenvale, the castles, the rest of the world and the endgame.
        crate::game::world_regions::build_regions(
            &mut b,
            &mut tombs,
            &mut shortcuts,
            &mut fog_gates,
            &mut pickups,
            &mut traps,
        );
        for mut mp in std::mem::take(&mut b.platforms) {
            mp.id = moving_platforms.len();
            moving_platforms.push(mp);
        }
        debug_assert_eq!(tombs.len(), TOMB_COUNT);
        debug_assert_eq!(shortcuts.len(), SHORTCUT_COUNT);
        debug_assert_eq!(fog_gates.len(), BOSS_COUNT);
        destroyable_walls.extend(std::mem::take(&mut b.extra_walls));
        let mut chests = crate::game::loot::build_world_chests();
        for mut ch in std::mem::take(&mut b.extra_chests) {
            ch.id = chests.len();
            chests.push(ch);
        }
        debug_assert_eq!(chests.len(), crate::game::loot::CHEST_COUNT);
        debug_assert_eq!(destroyable_walls.len(), DESTROYABLE_WALL_COUNT);

        // Phase 5 Trap Visual Tells: 1:1 radius danger perimeter rings, blade slots,
        // wall dart embrasures, and warning corpses near dungeon gauntlets.
        for tr in &traps {
            match tr.kind {
                TrapKind::FloorSpikes | TrapKind::CrushingBlock | TrapKind::DropCageTrap => {
                    b.push_mesh(
                        crate::engine::mesh_curves::build_hazard_floor_ring(
                            tr.radius,
                            (tr.radius - 0.14).max(0.25),
                            Rgb::new(178, 52, 36),
                            MAT_RUSTED_IRON,
                            0.0,
                        ),
                        Mat4::from_translation(tr.pos),
                        MASK_STATIC,
                    );
                }
                TrapKind::LavaJet => {
                    b.push_mesh(
                        crate::engine::mesh_curves::build_hazard_floor_ring(
                            tr.radius,
                            (tr.radius - 0.18).max(0.25),
                            Rgb::new(230, 88, 28),
                            MAT_SCORCHED_STONE,
                            0.28,
                        ),
                        Mat4::from_translation(tr.pos),
                        MASK_STATIC,
                    );
                }
                TrapKind::FrostGeyser => {
                    b.push_mesh(
                        crate::engine::mesh_curves::build_hazard_floor_ring(
                            tr.radius,
                            (tr.radius - 0.18).max(0.25),
                            Rgb::new(110, 195, 245),
                            MAT_ICE,
                            0.22,
                        ),
                        Mat4::from_translation(tr.pos),
                        MASK_STATIC,
                    );
                }
                TrapKind::PoisonVent => {
                    b.push_mesh(
                        crate::engine::mesh_curves::build_hazard_floor_ring(
                            tr.radius,
                            (tr.radius - 0.18).max(0.25),
                            Rgb::new(72, 175, 64),
                            MAT_MOSSY_STONE,
                            0.20,
                        ),
                        Mat4::from_translation(tr.pos),
                        MASK_STATIC,
                    );
                }
                TrapKind::FlameSweeper => {
                    b.push_mesh(
                        crate::engine::mesh_curves::build_hazard_floor_ring(
                            tr.radius,
                            (tr.radius - 0.14).max(0.30),
                            Rgb::new(220, 96, 32),
                            MAT_SCORCHED_STONE,
                            0.25,
                        ),
                        Mat4::from_translation(tr.pos),
                        MASK_STATIC,
                    );
                }
                TrapKind::PendulumBlade => {
                    let (sw, sd) = if tr.axis_z { (0.35, 8.4) } else { (8.4, 0.35) };
                    b.push_mesh(
                        crate::engine::props_mesh::build_road_strip(sw, sd, Rgb::new(74, 28, 26)),
                        Mat4::from_translation(tr.pos + Vec3::new(0.0, 0.012, 0.0)),
                        MASK_STATIC,
                    );
                }
                TrapKind::DartSlit => {
                    let ring_r = tr.radius.max(1.35);
                    b.push_mesh(
                        crate::engine::mesh_curves::build_hazard_floor_ring(
                            ring_r,
                            (ring_r - 0.14).max(0.25),
                            Rgb::new(150, 128, 72),
                            MAT_RUSTED_IRON,
                            0.0,
                        ),
                        Mat4::from_translation(tr.pos),
                        MASK_STATIC,
                    );
                    let muzzle = tr.pos
                        + if tr.axis_z {
                            Vec3::new(0.0, 0.0, -5.0)
                        } else {
                            Vec3::new(-5.0, 0.0, 0.0)
                        };
                    let yaw = if tr.axis_z {
                        0.0
                    } else {
                        std::f32::consts::FRAC_PI_2
                    };
                    b.push_mesh(
                        crate::engine::mesh_curves::build_wall_dart_embrasure(Rgb::new(82, 78, 76)),
                        Mat4::from_translation(muzzle) * Mat4::from_rotation_y(yaw),
                        MASK_STATIC,
                    );
                }
                TrapKind::TripwireArrowVolley => {
                    let muzzle = tr.pos
                        + if tr.axis_z {
                            Vec3::new(-4.5, 0.0, 0.0)
                        } else {
                            Vec3::new(0.0, 0.0, -4.5)
                        };
                    let yaw = if tr.axis_z {
                        std::f32::consts::FRAC_PI_2
                    } else {
                        0.0
                    };
                    b.push_mesh(
                        crate::engine::mesh_curves::build_wall_dart_embrasure(Rgb::new(82, 78, 76)),
                        Mat4::from_translation(muzzle) * Mat4::from_rotation_y(yaw),
                        MASK_STATIC,
                    );
                }
                TrapKind::SawbladeTrack | TrapKind::RollingBoulder => {}
            }
        }
        for &(cx, cy, cz, cyaw) in &[
            (35.6, 28.0, -21.8, 0.4),
            (63.5, 12.0, 175.0, -0.5),
            (-102.5, 12.0, 246.0, 0.8),
            (39.5, 4.0, 245.5, -0.3),
            (-152.0, 2.0, 194.0, 1.1),
            (-126.0, -8.0, 11.5, 0.2),
            (-161.5, -4.0, 293.0, -0.9),
        ] {
            b.push_mesh(
                crate::engine::mesh_curves::build_warning_corpse_prop(),
                Mat4::from_translation(Vec3::new(cx, cy, cz)) * Mat4::from_rotation_y(cyaw),
                MASK_STATIC,
            );
        }

        let trap_levers = vec![
            TrapLever {
                id: 0,
                zone: ZoneId::AshenSanctuary,
                pos: Vec3::new(35.8, 28.0, -18.6),
                yaw: std::f32::consts::PI,
                label: "Sanctuary Trial Lever",
                linked_traps: vec![0, 1, 2],
            },
            TrapLever {
                id: 1,
                zone: ZoneId::WeepingCatacombs,
                pos: Vec3::new(60.0, 12.0, 174.0),
                yaw: 0.0,
                label: "Catacombs Upper Crypt Lever",
                linked_traps: vec![9, 10, 56],
            },
            TrapLever {
                id: 2,
                zone: ZoneId::WeepingCatacombs,
                pos: Vec3::new(139.0, -4.0, 246.0),
                yaw: -std::f32::consts::FRAC_PI_2,
                label: "Deep Ossuary Gauntlet Lever",
                linked_traps: vec![14, 15, 50],
            },
            TrapLever {
                id: 3,
                zone: ZoneId::BlightedHollow,
                pos: Vec3::new(24.0, 4.0, 238.0),
                yaw: 0.0,
                label: "Blighted Warrens Valve Lever",
                linked_traps: vec![16, 17, 18, 19, 57],
            },
            TrapLever {
                id: 4,
                zone: ZoneId::RustCloister,
                pos: Vec3::new(-105.0, 12.0, 245.5),
                yaw: 0.0,
                label: "Rust Cloister Pendulum Brake",
                linked_traps: vec![24, 25, 26, 27, 53],
            },
            TrapLever {
                id: 5,
                zone: ZoneId::FrostfangAbyss,
                pos: Vec3::new(129.0, 12.0, 120.0),
                yaw: 0.0,
                label: "Glacial Vault Vent Lever",
                linked_traps: vec![32, 33, 34],
            },
            TrapLever {
                id: 6,
                zone: ZoneId::CalderaCastle,
                pos: Vec3::new(-128.0, -8.0, 22.0),
                yaw: std::f32::consts::PI,
                label: "Volcano Citadel Gate Lever",
                linked_traps: vec![38, 39, 41, 42, 51],
            },
            TrapLever {
                id: 7,
                zone: ZoneId::AbyssalGaol,
                pos: Vec3::new(-166.0, -4.0, 298.0),
                yaw: 0.0,
                label: "Abyssal Gaol Torture Release",
                linked_traps: vec![44, 45, 46, 52],
            },
        ];

        let mut built = Self {
            surfaces: b.surfaces,
            terrains: b.terrains,
            walk_tris: b.walk_tris,
            stairs_meta: b.stairs_meta,
            walls: b.walls,
            wall_obbs: b.wall_obbs,
            wall_cyls: b.wall_cyls,
            water_zones: b.water_zones,
            lava_zones: b.lava_zones,
            collision_grid: CollisionGrid::default(),
            ow_collision_grid: CollisionGrid::with_extent(0.0, 0.0, 1, 1),
            open_world: Some(open_world),
            tombs,
            shortcuts,
            fog_gates,
            pickups,
            chests,
            chest_open_t: vec![0.0; crate::game::loot::CHEST_COUNT],
            npcs: crate::game::npcs::build_world_npcs(),
            destroyable_walls,
            moving_platforms,
            traps,
            trap_levers,
            crumbling_floors: b.crumbling_floors,
            climb_poles: b.climb_poles,
            climb_surfaces: b.climb_surfaces,
            chimney_positions: b.chimney_positions,
            hearth_positions: b.hearth_positions,
            prop_footprints: b.prop_footprints,
            static_chunks: b.static_chunks,
            static_rt_tris: b.static_rt_tris,
            static_lights: b.static_lights,
            tomb_lid_close: [0.0; TOMB_COUNT],
            unlocked_tavern_rooms: [false; crate::game::save::TAVERN_ROOM_COUNT],
            npc_hidden: [false; crate::game::npcs::NPC_COUNT],
            drawbridge_mesh_bounds: b.drawbridge_mesh_bounds,
            toggle_props: b.toggle_props,
            mechanics: b.mechanics,
            tides: b.tides,
            clock: std::sync::atomic::AtomicU32::new(0),
            locations: b.locations,
        };
        built.rebuild_collision_grid();
        built
    }

    pub fn rebuild_collision_grid(&mut self) {
        let walls_xz: Vec<(f32, f32, f32, f32)> = self
            .walls
            .iter()
            .map(|w| (w.min.x, w.max.x, w.min.z, w.max.z))
            .collect();
        let surfaces_xz: Vec<(f32, f32, f32, f32)> = self
            .surfaces
            .iter()
            .map(|s| (s.min_x, s.max_x, s.min_z, s.max_z))
            .collect();
        self.collision_grid = CollisionGrid::build(
            &walls_xz,
            &self.wall_obbs,
            &self.wall_cyls,
            &surfaces_xz,
            &self.walk_tris,
            &self.terrains,
        );
        if self.open_world.is_some() {
            use crate::game::open_world::{OW_ORIGIN_X, OW_ORIGIN_Z, OW_SEA_MARGIN, OW_SIZE};
            let cols = ((OW_SIZE + OW_SEA_MARGIN) / 8.0).ceil() as usize;
            let rows = (OW_SIZE / 8.0).ceil() as usize;
            let grid = CollisionGrid::with_extent(OW_ORIGIN_X - OW_SEA_MARGIN, OW_ORIGIN_Z, cols, rows);
            self.ow_collision_grid = CollisionGrid::build_in(
                grid,
                &walls_xz,
                &self.wall_obbs,
                &self.wall_cyls,
                &surfaces_xz,
                &self.walk_tris,
                &self.terrains,
            );
        }
    }

    pub fn tick_animations(&mut self, _dt: f32, _unlocked_shortcuts: &[bool]) {}

    /// Collects static world torches, braziers, tomb flames, and caldera glows with smooth ~15Hz flicker.
    /// Static lights within reach of `cam_pos` (the open world holds hundreds of them).
    pub fn collect_lights(&self, time: f32, cam_pos: Vec3, out: &mut Vec<PointLight>) {
        let qt = (time * 15.0).floor() / 15.0;
        for (i, l) in self.static_lights.iter().enumerate() {
            let reach = l.radius + 90.0;
            if l.pos.distance_squared(cam_pos) > reach * reach {
                continue;
            }
            let mut pl = *l;
            let flick = 0.94 + 0.06 * ((qt * 6.5 + i as f32 * 1.7).sin());
            pl.intensity *= flick;
            out.push(pl);
        }
    }

    /// Emits dynamic ray-traced colored lights for erupting Lava Jets, Frost Geysers, Poison Vents, and Flame Sweepers.
    pub fn collect_trap_lights(
        &self,
        time: f32,
        cam_pos: Vec3,
        disabled_traps: &[bool],
        out: &mut Vec<PointLight>,
    ) {
        for tr in &self.traps {
            if disabled_traps.get(tr.id).copied().unwrap_or(false) {
                continue;
            }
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
                TrapKind::LavaJet if cycle > 0.80 => {
                    let pulse = 0.7 + 0.3 * (time * 18.0).sin().abs();
                    out.push(PointLight::new(
                        tr.pos + Vec3::new(0.0, 0.45, 0.0),
                        Rgb::new(255, 120, 42),
                        8.0,
                        0.85 * pulse,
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
                TrapKind::FrostGeyser if cycle > 0.80 => {
                    let pulse = 0.7 + 0.3 * (time * 18.0).sin().abs();
                    out.push(PointLight::new(
                        tr.pos + Vec3::new(0.0, 0.45, 0.0),
                        Rgb::new(135, 215, 255),
                        7.0,
                        0.75 * pulse,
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
                TrapKind::PoisonVent if cycle > 0.80 => {
                    let pulse = 0.7 + 0.3 * (time * 16.0).sin().abs();
                    out.push(PointLight::new(
                        tr.pos + Vec3::new(0.0, 0.4, 0.0),
                        Rgb::new(82, 210, 74),
                        6.0,
                        0.65 * pulse,
                    ));
                }
                TrapKind::FlameSweeper => {
                    let ang = time * (std::f32::consts::TAU / tr.period.max(1.2)) + tr.phase_offset;
                    let tip = tr.pos + Vec3::new(ang.cos() * tr.radius * 0.65, 0.65, ang.sin() * tr.radius * 0.65);
                    out.push(PointLight::new(
                        tip,
                        Rgb::new(255, 118, 36),
                        12.0,
                        1.65,
                    ));
                }
                _ => {}
            }
        }
    }

    pub fn submit_static_to_renderer(
        &self,
        renderer: &mut Renderer3D,
        active_mask: u64,
        max_dist: f32,
    ) {
        for chunk in &self.static_chunks {
            if (chunk.mask & active_mask) == 0 {
                continue;
            }
            if !renderer.is_sphere_visible_within(chunk.center, chunk.radius, max_dist) {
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
        disabled_traps: &[bool],
        pulled_levers: &[bool],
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

        // 4. Animated dungeon traps (all 12 trap types with telegraphs & real-time RT shadows!)
        for tr in &self.traps {
            if (tr.pos - cam_pos).length_squared() > 74.0 * 74.0 {
                continue;
            }
            let disabled = disabled_traps.get(tr.id).copied().unwrap_or(false);
            let cycle = if disabled {
                0.75
            } else {
                ((time + tr.phase_offset) / tr.period).fract()
            };
            let rot = if tr.axis_z {
                Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
            } else {
                Mat4::IDENTITY
            };
            let (mesh, mat) = match tr.kind {
                TrapKind::FloorSpikes => {
                    let ext = if disabled {
                        0.0
                    } else if cycle >= 0.06 && cycle < 0.14 {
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
                    let swing = if disabled {
                        0.0
                    } else {
                        (cycle * std::f32::consts::TAU).sin() * 0.92
                    };
                    (
                        build_pendulum_blade(6.8, swing),
                        Mat4::from_translation(tr.pos + Vec3::new(0.0, 0.9, 0.0)) * rot,
                    )
                }
                TrapKind::CrushingBlock => {
                    let drop_t = if disabled {
                        0.0
                    } else if cycle < 0.18 {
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
                    let slide = if disabled {
                        -half_span
                    } else {
                        (cycle * std::f32::consts::TAU).sin() * half_span
                    };
                    let spin = if disabled { 0.0 } else { time * 14.0 };
                    (
                        build_sawblade_trap(slide, spin, half_span * 2.1),
                        Mat4::from_translation(tr.pos) * rot,
                    )
                }
                TrapKind::LavaJet => {
                    let erupt = if disabled {
                        0.0
                    } else if cycle < 0.34 {
                        (1.0 - (cycle / 0.34 - 0.45).abs() * 0.6).clamp(0.55, 1.0)
                    } else if cycle > 0.80 {
                        // Pre-eruption glow telegraph
                        0.18
                    } else {
                        0.0
                    };
                    (build_lava_jet_trap(erupt), Mat4::from_translation(tr.pos))
                }
                TrapKind::FrostGeyser => {
                    let erupt = if disabled {
                        0.0
                    } else if cycle < 0.36 {
                        0.95
                    } else if cycle > 0.80 {
                        0.18
                    } else {
                        0.0
                    };
                    (build_frost_geyser_trap(erupt), Mat4::from_translation(tr.pos))
                }
                TrapKind::PoisonVent => {
                    let erupt = if disabled {
                        0.0
                    } else if cycle < 0.52 {
                        0.7 + 0.3 * (time * 5.0).sin().abs()
                    } else if cycle > 0.80 {
                        0.15
                    } else {
                        0.06
                    };
                    (build_poison_vent_trap(erupt), Mat4::from_translation(tr.pos))
                }
                TrapKind::DartSlit => {
                    let depressed = !disabled && cycle < 0.16;
                    (build_pressure_plate(depressed), Mat4::from_translation(tr.pos))
                }
                TrapKind::RollingBoulder => {
                    let travel = if disabled {
                        -tr.radius
                    } else {
                        ((cycle * 2.0 - 1.0) * tr.radius).clamp(-tr.radius, tr.radius)
                    };
                    let offset = if tr.axis_z {
                        Vec3::new(0.0, 0.0, travel)
                    } else {
                        Vec3::new(travel, 0.0, 0.0)
                    };
                    let mut bpos = tr.pos + offset;
                    if let Some((gy, _, _, _, _, _)) = self.sample_ground_normal_range(
                        bpos.x,
                        tr.pos.y,
                        bpos.z,
                        -(tr.radius * 0.85 + 2.6),
                        tr.radius * 0.85 + 1.5,
                        &[],
                        &[],
                        None,
                    ) {
                        bpos.y = gy;
                    }
                    let spin = if disabled { 0.0 } else { time * 4.2 };
                    let brot = if tr.axis_z {
                        Mat4::from_rotation_x(spin)
                    } else {
                        Mat4::from_rotation_z(-spin)
                    };
                    (
                        crate::engine::props_mesh::build_rolling_boulder(0.85),
                        Mat4::from_translation(bpos) * brot,
                    )
                }
                TrapKind::FlameSweeper => {
                    if disabled {
                        (Vec::new(), Mat4::IDENTITY)
                    } else {
                        let ang = time * (std::f32::consts::TAU / tr.period.max(1.2)) + tr.phase_offset;
                        (
                            crate::engine::props_mesh::build_flame_sweeper(tr.radius, ang),
                            Mat4::from_translation(tr.pos),
                        )
                    }
                }
                TrapKind::DropCageTrap => {
                    let drop_y = if disabled {
                        0.0
                    } else if cycle < 0.25 {
                        0.0
                    } else if cycle < 0.42 {
                        (cycle - 0.25) / 0.17 * 3.2
                    } else if cycle < 0.62 {
                        3.2
                    } else {
                        (1.0 - (cycle - 0.62) / 0.38).clamp(0.0, 1.0) * 3.2
                    };
                    (
                        crate::engine::props_mesh::build_drop_cage_trap(drop_y),
                        Mat4::from_translation(tr.pos),
                    )
                }
                TrapKind::TripwireArrowVolley => {
                    let triggered = !disabled && cycle < 0.22;
                    let trot = if tr.axis_z {
                        Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
                    } else {
                        Mat4::IDENTITY
                    };
                    (
                        crate::engine::props_mesh::build_tripwire_trap(tr.radius * 2.0, triggered),
                        Mat4::from_translation(tr.pos) * trot,
                    )
                }
            };
            if !mesh.is_empty() {
                if submit_cpu_raster {
                    renderer.submit_triangles_transformed(&mesh, mat, None, 0.0);
                }
                rt_scene.push_dynamic_triangles(&mesh, mat, None, 0.0);
            }
        }

        // 4a. Interactable Trap Disable Levers
        for lv in &self.trap_levers {
            if (lv.pos - cam_pos).length_squared() > 74.0 * 74.0 {
                continue;
            }
            let pulled = pulled_levers.get(lv.id).copied().unwrap_or(false);
            let mesh = crate::engine::mesh_curves::build_trap_lever(pulled, Rgb::DARK_STONE);
            let mat = Mat4::from_translation(lv.pos) * Mat4::from_rotation_y(lv.yaw);
            if submit_cpu_raster {
                renderer.submit_triangles_transformed(&mesh, mat, None, 0.0);
            }
            rt_scene.push_dynamic_triangles(&mesh, mat, None, 0.0);
        }

        // 4b. Dynamic Crumbling Floors (fractured MAT_CRACKED_STONE slabs shuddering before collapse)
        for cf in &self.crumbling_floors {
            if !cf.is_walkable() {
                continue;
            }
            let c = cf.center();
            if (c - cam_pos).length_squared() > 85.0 * 85.0 {
                continue;
            }
            let jitter = match cf.state {
                CrumbleState::Shaking { timer } => {
                    let t = (1.0 - timer / cf.collapse_delay.max(0.1)).clamp(0.0, 1.0);
                    let jx = (time * 52.0 + cf.id as f32).sin() * 0.09 * t;
                    let jz = (time * 47.0 - cf.id as f32).cos() * 0.09 * t;
                    Vec3::new(jx, -0.06 * t, jz)
                }
                _ => Vec3::ZERO,
            };
            let slab_col = if cf.is_wood {
                Rgb::new(104, 72, 42)
            } else {
                Rgb::new(98, 94, 88)
            };
            let slab_mat = if cf.is_wood {
                MAT_WOOD
            } else {
                MAT_CRACKED_STONE
            };
            let mesh = crate::engine::mesh_curves::build_cracked_floor_slab(
                cf.max_x - cf.min_x,
                cf.max_z - cf.min_z,
                slab_col,
                slab_mat,
            );
            let mat = Mat4::from_translation(c + jitter);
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

        // 6. Physical 3D Friendly NPCs (skip dead or currently hostile NPCs!)
        for npc in &self.npcs {
            if self.npc_hidden.get(npc.id).copied().unwrap_or(false) {
                continue;
            }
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

    pub fn compute_rt_mask(unlocked_shortcuts: &[bool], defeated_bosses: &[bool]) -> u64 {
        Self::compute_rt_mask_full(unlocked_shortcuts, defeated_bosses, &[])
    }

    pub fn compute_rt_mask_full(
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> u64 {
        Self::compute_rt_mask_with_rooms(unlocked_shortcuts, defeated_bosses, destroyed_walls, &[])
    }

    pub fn compute_rt_mask_with_rooms(
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
        unlocked_tavern_rooms: &[bool],
    ) -> u64 {
        let mut mask = MASK_STATIC;
        for i in 0..SHORTCUT_COUNT.min(MASK_SHORTCUT_BITS) {
            let unlocked = unlocked_shortcuts.get(i).copied().unwrap_or(false);
            if !unlocked {
                mask |= MASK_SHORTCUT_LOCKED_BASE << i;
            } else if i == 2 {
                mask |= MASK_SHORTCUT_OPEN_2;
            }
        }
        for i in 0..BOSS_COUNT.min(MASK_BOSS_BITS) {
            let defeated = defeated_bosses.get(i).copied().unwrap_or(false);
            if !defeated {
                mask |= MASK_FOG_GATE_BASE << i;
            }
        }
        for i in 0..DESTROYABLE_WALL_COUNT.min(MASK_WALL_BITS) {
            let broken = destroyed_walls.get(i).copied().unwrap_or(false);
            if !broken {
                mask |= MASK_DESTROY_WALL_BASE << i;
            }
        }
        for i in 0..crate::game::save::TAVERN_ROOM_COUNT.min(MASK_ROOM_BITS) {
            let unlocked = unlocked_tavern_rooms.get(i).copied().unwrap_or(false);
            if !unlocked {
                mask |= MASK_TAVERN_ROOM_BASE << i;
            }
        }
        mask
    }

    /// Mirrors the game clock for tides and other time-varying queries.
    pub fn set_clock(&self, time: f32) {
        self.clock.store(time.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    #[inline]
    pub fn clock(&self) -> f32 {
        f32::from_bits(self.clock.load(std::sync::atomic::Ordering::Relaxed))
    }

    #[inline]
    pub fn water_height_at(&self, pos: Vec3) -> Option<f32> {
        let t = self.clock();
        for td in self.tides.iter().filter(|t| !t.lava) {
            if let Some(lv) = td.surface_over(pos, t) {
                return Some(lv);
            }
        }
        for wz in &self.water_zones {
            if wz.contains(pos) {
                return Some(wz.surface_y);
            }
        }
        if let Some(ow) = self.ow_at(pos.x, pos.z) {
            // Only at or below the surface: bridges and decks over the water stay dry.
            return match ow.water_surface_at(pos.x, pos.z) {
                Some((level, kind)) if kind != crate::game::open_world::WaterKind::Lava && pos.y <= level + 0.3 => Some(level),
                _ => None,
            };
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

    /// Samples the visual floor/stair tread height near `(x, cur_y, z)` for 2-foot stair/slope IK.
    pub fn visual_ground_height_at(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
    ) -> Option<f32> {
        let mut best_stair: Option<f32> = None;
        for st in &self.stairs_meta {
            if let Some(vy) = st.visual_height_at(x, z) {
                let dy = vy - cur_y;
                if dy <= 0.85 && dy >= -2.6 && best_stair.map_or(true, |b| vy > b) {
                    best_stair = Some(vy);
                }
            }
        }
        if best_stair.is_some() {
            return best_stair;
        }
        self.sample_ground_full(x, cur_y, z, unlocked_shortcuts, destroyed_walls)
            .map(|(y, _)| y)
    }

    /// Queries the highest walkable surface in `y - cur_y in [dy_min, dy_max]` across
    /// `WalkSurface`s, `WalkTri`s, `TerrainPatch`es, moving platforms, and crumbling floors.
    /// Returns `(y, unit_normal, zone, material, is_explicit_stair_or_surface, moving_platform_id)`.
    #[allow(clippy::too_many_arguments)]
    pub fn sample_ground_normal_range(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        dy_min: f32,
        dy_max: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
        time: Option<f32>,
    ) -> Option<(f32, Vec3, ZoneId, u8, bool, Option<usize>)> {
        // (y, normal, zone, mat, is_ramp_or_stair, is_explicit, mp_id)
        let mut best: Option<(f32, Vec3, ZoneId, u8, bool, bool, Option<usize>)> = None;
        let mut consider = |y: f32,
                            norm: Vec3,
                            zone: ZoneId,
                            mat: u8,
                            is_ramp_or_stair: bool,
                            is_explicit: bool,
                            mp_id: Option<usize>| {
            let dy = y - cur_y;
            if dy > dy_max || dy < dy_min {
                return;
            }
            let better = match best {
                None => true,
                Some((by, _, _, _, b_ramp, b_exp, _)) => {
                    if (y - by).abs() <= 0.03 {
                        if is_ramp_or_stair != b_ramp {
                            is_ramp_or_stair
                        } else if is_explicit != b_exp {
                            is_explicit
                        } else {
                            y > by
                        }
                    } else {
                        y > by
                    }
                }
            };
            if better {
                best = Some((y, norm, zone, mat, is_ramp_or_stair, is_explicit, mp_id));
            }
        };

        // Open world terrain (buildings on it come from the grid below).
        if let Some(ow) = self.ow_at(x, z) {
            if let Some(s) = ow.sample(x, z) {
                consider(s.height, s.normal, s.region.zone(), s.material, false, false, None);
            }
        }

        if let Some(cell) = self.grid_cell(x, z) {
            for &si in &cell.surfaces {
                let s = &self.surfaces[si as usize];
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
                    let is_ramp = !matches!(s.axis, RampAxis::Flat);
                    consider(y, s.normal(), s.zone, s.material, is_ramp, true, None);
                }
            }
            for &wi in &cell.walk_tris {
                let wt = &self.walk_tris[wi as usize];
                if let Some(sc) = wt.requires_shortcut {
                    if !unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if let Some(dw) = wt.requires_destroy_wall {
                    if !destroyed_walls.get(dw).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if let Some((y, norm)) = wt.height_at(x, z) {
                    consider(y, norm, wt.zone, wt.material, wt.is_stair, wt.is_stair, None);
                }
            }
            for &ti in &cell.terrains {
                let tp = &self.terrains[ti as usize];
                if let Some((y, norm, zone, mat)) = tp.sample(x, z) {
                    consider(y, norm, zone, mat, false, false, None);
                }
            }
        } else {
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
                    let is_ramp = !matches!(s.axis, RampAxis::Flat);
                    consider(y, s.normal(), s.zone, s.material, is_ramp, true, None);
                }
            }
            for wt in &self.walk_tris {
                if let Some(sc) = wt.requires_shortcut {
                    if !unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if let Some(dw) = wt.requires_destroy_wall {
                    if !destroyed_walls.get(dw).copied().unwrap_or(false) {
                        continue;
                    }
                }
                if let Some((y, norm)) = wt.height_at(x, z) {
                    consider(y, norm, wt.zone, wt.material, wt.is_stair, wt.is_stair, None);
                }
            }
            for tp in &self.terrains {
                if let Some((y, norm, zone, mat)) = tp.sample(x, z) {
                    consider(y, norm, zone, mat, false, false, None);
                }
            }
        }

        if let Some(t) = time {
            for mp in &self.moving_platforms {
                let p = mp.pos_at(t);
                if (x - p.x).abs() <= mp.half_extents.x + 0.2
                    && (z - p.z).abs() <= mp.half_extents.z + 0.2
                {
                    consider(p.y, Vec3::Y, mp.zone, MAT_METAL, false, true, Some(mp.id));
                }
            }
        }
        for cf in &self.crumbling_floors {
            if !cf.is_walkable() {
                continue;
            }
            if cf.contains_xz(x, z, 0.14) {
                consider(cf.surface_y, Vec3::Y, cf.zone, MAT_STONE, false, true, None);
            }
        }
        best.map(|(y, n, z, m, _, exp, mp)| (y, n, z, m, exp, mp))
    }

    /// Samples walkable ground height & zone at `(x, z)` with strict vertical step continuity
    /// (`up <= 0.82m`, `down <= 2.6m`, or nearest fallback when falling/jumping).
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
        self.sample_ground_full_at_time(x, cur_y, z, unlocked_shortcuts, destroyed_walls, None)
    }

    pub fn sample_ground_full_at_time(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
        time: Option<f32>,
    ) -> Option<(f32, ZoneId)> {
        self.sample_ground_normal_range(
            x,
            cur_y,
            z,
            -2.6,
            0.82,
            unlocked_shortcuts,
            destroyed_walls,
            time,
        )
        .map(|(y, _, zone, _, _, _)| (y, zone))
    }

    /// Detects the exact acoustic footstep surface under `pos` (water pools, material slabs, & biome terrains).
    pub fn sample_surface_kind(
        &self,
        pos: Vec3,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
    ) -> crate::engine::audio::SurfaceKind {
        use crate::engine::audio::SurfaceKind;
        if let Some(wy) = self.water_height_at(pos) {
            if pos.y <= wy + 0.35 {
                return SurfaceKind::Water;
            }
        }
        if let Some((_, _, zone, mat, _, _)) = self.sample_ground_normal_range(
            pos.x,
            pos.y,
            pos.z,
            -2.6,
            0.82,
            unlocked_shortcuts,
            destroyed_walls,
            None,
        ) {
            let kind = SurfaceKind::from_material(mat);
            if kind == SurfaceKind::Stone {
                match zone {
                    ZoneId::CanopyHollow => return SurfaceKind::Wood,
                    ZoneId::ClockworkSpire | ZoneId::BelfryApex | ZoneId::RustCloister => {
                        return SurfaceKind::Metal
                    }
                    ZoneId::CalderaThrone | ZoneId::AshenUnderdark => return SurfaceKind::Ash,
                    ZoneId::SunkenAqueduct | ZoneId::SunkenCathedral => {
                        return SurfaceKind::WetStone
                    }
                    ZoneId::RootboundBarrow => return SurfaceKind::Grass,
                    _ => {}
                }
            }
            return kind;
        }
        SurfaceKind::Stone
    }

    #[inline]
    fn pushout_aabb(
        w: &WallAabb,
        x: &mut f32,
        z: &mut f32,
        actor_y0: f32,
        actor_y1: f32,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
        unlocked_tavern_rooms: &[bool],
    ) -> bool {
        if w.blocks_camera_only || actor_y1 <= w.min.y || actor_y0 >= w.max.y {
            return false;
        }
        if let Some(sc) = w.blocks_while_shortcut_locked {
            if unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(bidx) = w.fog_gate_boss {
            if defeated_bosses.get(bidx).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(dw) = w.blocks_while_wall_intact {
            if destroyed_walls.get(dw).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(rid) = w.blocks_while_tavern_room_locked {
            if unlocked_tavern_rooms.get(rid).copied().unwrap_or(false) {
                return false;
            }
        }
        let cx = x.clamp(w.min.x, w.max.x);
        let cz = z.clamp(w.min.z, w.max.z);
        let dx = *x - cx;
        let dz = *z - cz;
        let d2 = dx * dx + dz * dz;
        if d2 >= radius * radius {
            return false;
        }
        if d2 > 1e-8 {
            let d = d2.sqrt();
            let push = (radius - d) + 0.001;
            *x += (dx / d) * push;
            *z += (dz / d) * push;
        } else {
            let dl = (*x - w.min.x).abs();
            let dr = (w.max.x - *x).abs();
            let db = (*z - w.min.z).abs();
            let df = (w.max.z - *z).abs();
            let m = dl.min(dr).min(db).min(df);
            if (m - dl).abs() < 1e-5 {
                *x = w.min.x - radius - 0.002;
            } else if (m - dr).abs() < 1e-5 {
                *x = w.max.x + radius + 0.002;
            } else if (m - db).abs() < 1e-5 {
                *z = w.min.z - radius - 0.002;
            } else {
                *z = w.max.z + radius + 0.002;
            }
        }
        true
    }

    /// Resolves Y-aware 4-iteration circle pushout against active solid AABB, OBB & cylinder walls.
    #[allow(clippy::too_many_arguments)]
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
        let mut ow_hit = false;
        if let Some(ow) = self.ow_at(x, z) {
            let mut cyls = Vec::new();
            ow.colliders_near(x, z, radius + 1.0, &mut cyls);
            for _ in 0..4 {
                let mut pushed_any = false;
                for c in &cyls {
                    if let Some((nx, nz)) = c.pushout_circle(x, y, z, radius) {
                        x = nx;
                        z = nz;
                        ow_hit = true;
                        pushed_any = true;
                    }
                }
                if !pushed_any {
                    break;
                }
            }
        }
        let mut collided = ow_hit;
        let actor_y0 = y + 0.15;
        let actor_y1 = y + 1.75;

        for _ in 0..4 {
            let mut pushed_any = false;
            if radius <= 1.0 {
                if let Some(cell) = self.grid_cell(x, z) {
                    for &wi in &cell.walls {
                        if Self::pushout_aabb(
                            &self.walls[wi as usize],
                            &mut x,
                            &mut z,
                            actor_y0,
                            actor_y1,
                            radius,
                            unlocked_shortcuts,
                            defeated_bosses,
                            destroyed_walls,
                            &self.unlocked_tavern_rooms,
                        ) {
                            collided = true;
                            pushed_any = true;
                        }
                    }
                    for &oi in &cell.wall_obbs {
                        let obb = &self.wall_obbs[oi as usize];
                        if !obb.blocks_camera_only
                            && obb.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls)
                        {
                            if let Some((nx, nz)) = obb.pushout_circle(x, y, z, radius) {
                                x = nx;
                                z = nz;
                                collided = true;
                                pushed_any = true;
                            }
                        }
                    }
                    for &ci in &cell.wall_cyls {
                        let cyl = &self.wall_cyls[ci as usize];
                        if !cyl.blocks_camera_only
                            && cyl.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls)
                        {
                            if let Some((nx, nz)) = cyl.pushout_circle(x, y, z, radius) {
                                x = nx;
                                z = nz;
                                collided = true;
                                pushed_any = true;
                            }
                        }
                    }
                    if !pushed_any {
                        break;
                    }
                    continue;
                }
            }

            for w in &self.walls {
                if Self::pushout_aabb(
                    w,
                    &mut x,
                    &mut z,
                    actor_y0,
                    actor_y1,
                    radius,
                    unlocked_shortcuts,
                    defeated_bosses,
                    destroyed_walls,
                    &self.unlocked_tavern_rooms,
                ) {
                    collided = true;
                    pushed_any = true;
                }
            }
            for obb in &self.wall_obbs {
                if !obb.blocks_camera_only
                    && obb.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls)
                {
                    if let Some((nx, nz)) = obb.pushout_circle(x, y, z, radius) {
                        x = nx;
                        z = nz;
                        collided = true;
                        pushed_any = true;
                    }
                }
            }
            for cyl in &self.wall_cyls {
                if !cyl.blocks_camera_only
                    && cyl.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls)
                {
                    if let Some((nx, nz)) = cyl.pushout_circle(x, y, z, radius) {
                        x = nx;
                        z = nz;
                        collided = true;
                        pushed_any = true;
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
        let (p, z, hit, _) = self.move_actor_core(
            pos,
            delta_xz,
            radius,
            unlocked_shortcuts,
            defeated_bosses,
            destroyed_walls,
            None,
            false,
        );
        (p, z, hit)
    }

    pub fn move_actor_with_platforms(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
        time: f32,
    ) -> (Vec3, ZoneId, bool) {
        let (p, z, hit, _) = self.move_actor_core(
            pos,
            delta_xz,
            radius,
            unlocked_shortcuts,
            defeated_bosses,
            destroyed_walls,
            Some(time),
            false,
        );
        (p, z, hit)
    }

    /// Player grounded movement supporting continuous `0°-48°` hills, `>48°` cliff block + contour
    /// slide, moving platforms, crumbling floors, and free walk-off off cliffs/pits (`walked_off_ledge`).
    #[allow(clippy::too_many_arguments)]
    pub fn move_actor_player(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
        time: f32,
    ) -> (Vec3, ZoneId, bool, bool) {
        self.move_actor_core(
            pos,
            delta_xz,
            radius,
            unlocked_shortcuts,
            defeated_bosses,
            destroyed_walls,
            Some(time),
            true,
        )
    }

    /// Downhill cliff slide velocity on natural terrain steeper than `48°` (`normal.y < 0.669`).
    pub fn slope_slide_delta(
        &self,
        pos: Vec3,
        dt: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
        time: f32,
    ) -> Vec3 {
        if let Some((gy, norm, _, _, is_explicit, _)) = self.sample_ground_normal_range(
            pos.x,
            pos.y,
            pos.z,
            -2.6,
            0.82,
            unlocked_shortcuts,
            destroyed_walls,
            Some(time),
        ) {
            if !is_explicit && (pos.y - gy).abs() <= 0.45 && norm.y < 0.669 {
                let down = Vec3::new(norm.x, 0.0, norm.z).normalize_or_zero();
                return down * (5.5 * dt);
            }
        }
        Vec3::ZERO
    }

    #[allow(clippy::too_many_arguments)]
    fn move_actor_core(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
        time: Option<f32>,
        allow_walk_off: bool,
    ) -> (Vec3, ZoneId, bool, bool) {
        let cur_ground = self.sample_ground_normal_range(
            pos.x,
            pos.y,
            pos.z,
            -2.6,
            0.82,
            unlocked_shortcuts,
            destroyed_walls,
            time,
        );
        let cur_zone = cur_ground.map(|(_, _, z, _, _, _)| z).unwrap_or(ZoneId::AshenSanctuary);

        let mut scaled_delta = Vec3::new(delta_xz.x, 0.0, delta_xz.z);
        if let Some((gy, norm, _, _, is_explicit, _)) = cur_ground {
            if !is_explicit && (pos.y - gy).abs() <= 0.45 && norm.y >= 0.669 && norm.y < 0.819 {
                let up_xz = Vec3::new(-norm.x, 0.0, -norm.z).normalize_or_zero();
                let up_comp = scaled_delta.dot(up_xz);
                if up_comp > 0.0 {
                    let t = ((norm.y - 0.669) / (0.819 - 0.669)).clamp(0.0, 1.0);
                    let mult = 0.65 + 0.35 * t;
                    scaled_delta -= up_xz * (up_comp * (1.0 - mult));
                }
            }
        }

        let move_len = (scaled_delta.x * scaled_delta.x + scaled_delta.z * scaled_delta.z).sqrt();
        if move_len < 1e-6 {
            return (pos, cur_zone, false, false);
        }

        // Sub-step fast moves (rolls, lunges, knockbacks) into <= 0.20m micro-steps -> 0 wall tunneling!
        let steps = ((move_len / 0.20).ceil() as usize).clamp(1, 24);
        let step_dx = scaled_delta.x / steps as f32;
        let step_dz = scaled_delta.z / steps as f32;

        let mut cur = pos;
        let mut zone = cur_zone;
        let mut collided = false;
        let mut walked_off = false;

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

            if let Some((ny, next_n, nz, _, is_explicit, _)) = self.sample_ground_normal_range(
                rx,
                cur.y,
                rz,
                -2.6,
                0.82,
                unlocked_shortcuts,
                destroyed_walls,
                time,
            ) {
                if ny > cur.y + 0.01 && !is_explicit && next_n.y < 0.669 {
                    // > 48° natural cliff: slide smoothly along slope contour instead of scaling sheer cliff
                    collided = true;
                    let tangent = Vec3::new(-next_n.z, 0.0, next_n.x).normalize_or_zero();
                    let slide_proj = step_dx * tangent.x + step_dz * tangent.z;
                    if slide_proj.abs() > 1e-4 {
                        let sx = cur.x + tangent.x * slide_proj;
                        let sz = cur.z + tangent.z * slide_proj;
                        let (srx, srz, shit) = self.resolve_walls_4pass(
                            sx,
                            cur.y,
                            sz,
                            radius,
                            unlocked_shortcuts,
                            defeated_bosses,
                            destroyed_walls,
                        );
                        collided = collided || shit;
                        if (srx - cur.x).powi(2) + (srz - cur.z).powi(2) > 1e-6 {
                            if let Some((sny, sn_next, snz, _, sexp, _)) = self
                                .sample_ground_normal_range(
                                    srx,
                                    cur.y,
                                    srz,
                                    -2.6,
                                    0.82,
                                    unlocked_shortcuts,
                                    destroyed_walls,
                                    time,
                                )
                            {
                                if sny <= cur.y + 0.01 || sexp || sn_next.y >= 0.669 {
                                    cur = Vec3::new(srx, sny, srz);
                                    zone = snz;
                                    continue;
                                }
                            }
                        }
                    }
                    break;
                }
                cur = Vec3::new(rx, ny, rz);
                zone = nz;
            } else if allow_walk_off {
                cur = Vec3::new(rx, cur.y, rz);
                walked_off = true;
                break;
            } else {
                // Smooth axis-separated slide along floor boundaries (keeps AI / legacy actors on ledges)
                let (sx, _, h1) = self.resolve_walls_4pass(
                    cand_x,
                    cur.y,
                    cur.z,
                    radius,
                    unlocked_shortcuts,
                    defeated_bosses,
                    destroyed_walls,
                );
                let (_, sz, h2) = self.resolve_walls_4pass(
                    cur.x,
                    cur.y,
                    cand_z,
                    radius,
                    unlocked_shortcuts,
                    defeated_bosses,
                    destroyed_walls,
                );
                if let Some((ny, _, nz, _, _, _)) = self.sample_ground_normal_range(
                    sx,
                    cur.y,
                    cur.z,
                    -2.6,
                    0.82,
                    unlocked_shortcuts,
                    destroyed_walls,
                    time,
                ) {
                    cur = Vec3::new(sx, ny, cur.z);
                    zone = nz;
                    collided = collided || h1;
                } else if let Some((ny, _, nz, _, _, _)) = self.sample_ground_normal_range(
                    cur.x,
                    cur.y,
                    sz,
                    -2.6,
                    0.82,
                    unlocked_shortcuts,
                    destroyed_walls,
                    time,
                ) {
                    cur = Vec3::new(cur.x, ny, sz);
                    zone = nz;
                    collided = collided || h2;
                } else {
                    collided = true;
                    break;
                }
            }
        }

        (cur, zone, collided, walked_off)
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
    /// Innermost named location containing `pos`.
    pub fn location_at(&self, pos: Vec3) -> Option<usize> {
        if self.ow_at(pos.x, pos.z).is_none() {
            return None;
        }
        let area = |l: &Location| (l.max.x - l.min.x) * (l.max.z - l.min.z);
        self.locations
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains(pos))
            .min_by(|a, b| area(a.1).total_cmp(&area(b.1)))
            .map(|(i, _)| i)
    }

    pub fn ceiling_height_above(&self, pos: Vec3) -> Option<f32> {
        let mut lowest: Option<f32> = None;
        if let Some(cell) = self.grid_cell(pos.x, pos.z) {
            for &wi in &cell.walls {
                let w = &self.walls[wi as usize];
                if !w.blocks_camera_only {
                    continue;
                }
                if pos.x >= w.min.x && pos.x <= w.max.x && pos.z >= w.min.z && pos.z <= w.max.z {
                    if w.min.y >= pos.y + 0.5 && w.min.y <= pos.y + 8.0 {
                        lowest = Some(lowest.map_or(w.min.y, |c| c.min(w.min.y)));
                    }
                }
            }
            for &oi in &cell.wall_obbs {
                if let Some(cy) = self.wall_obbs[oi as usize].ceiling_y_at(pos) {
                    lowest = Some(lowest.map_or(cy, |c| c.min(cy)));
                }
            }
            for &ci in &cell.wall_cyls {
                if let Some(cy) = self.wall_cyls[ci as usize].ceiling_y_at(pos) {
                    lowest = Some(lowest.map_or(cy, |c| c.min(cy)));
                }
            }
        } else {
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
            for obb in &self.wall_obbs {
                if let Some(cy) = obb.ceiling_y_at(pos) {
                    lowest = Some(lowest.map_or(cy, |c| c.min(cy)));
                }
            }
            for cyl in &self.wall_cyls {
                if let Some(cy) = cyl.ceiling_y_at(pos) {
                    lowest = Some(lowest.map_or(cy, |c| c.min(cy)));
                }
            }
        }
        lowest
    }

    /// Queries active molten lava hazard basin underneath `pos`, returning `(surface_y, dps)`.
    pub fn lava_damage_at(&self, pos: Vec3) -> Option<(f32, f32)> {
        let t = self.clock();
        for td in self.tides.iter().filter(|t| t.lava) {
            if let Some(lv) = td.surface_over(pos, t) {
                return Some((lv, td.dps));
            }
        }
        for lz in &self.lava_zones {
            if lz.contains_xz(pos.x, pos.z)
                && pos.y <= lz.surface_y + 0.55
                && pos.y >= lz.surface_y - 4.0
            {
                return Some((lz.surface_y, lz.damage_per_sec));
            }
        }
        self.ow_at(pos.x, pos.z).and_then(|ow| ow.lava_at(pos))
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
        self.sample_ground_normal_range(
            x,
            cur_y,
            z,
            -4.5,
            0.75,
            unlocked_shortcuts,
            destroyed_walls,
            Some(time),
        )
        .map(|(y, _, zone, _, _, mp_id)| (y, zone, mp_id))
    }

    /// Steps crumbling floor timers; returns positions of any floors that just shuddered or collapsed.
    pub fn step_crumbling_floors(
        &mut self,
        dt: f32,
        player_pos: Vec3,
        player_grounded: bool,
    ) -> (Vec<Vec3>, Vec<Vec3>) {
        let mut shudder_fx = Vec::new();
        let mut collapse_fx = Vec::new();
        for cf in &mut self.crumbling_floors {
            let on_slab = player_grounded
                && cf.contains_xz(player_pos.x, player_pos.z, 0.22)
                && (player_pos.y - cf.surface_y).abs() <= 0.35;
            match cf.state {
                CrumbleState::Intact => {
                    if on_slab {
                        cf.state = CrumbleState::Shaking {
                            timer: cf.collapse_delay,
                        };
                        shudder_fx.push(cf.center());
                    }
                }
                CrumbleState::Shaking { mut timer } => {
                    timer -= dt;
                    if timer <= 0.0 {
                        cf.state = CrumbleState::Collapsed {
                            respawn: cf.respawn_delay,
                        };
                        collapse_fx.push(cf.center());
                    } else {
                        cf.state = CrumbleState::Shaking { timer };
                    }
                }
                CrumbleState::Collapsed { mut respawn } => {
                    respawn -= dt;
                    if respawn <= 0.0 {
                        cf.state = CrumbleState::Intact;
                    } else {
                        cf.state = CrumbleState::Collapsed { respawn };
                    }
                }
            }
        }
        (shudder_fx, collapse_fx)
    }

    /// Resets all crumbling floors back to intact (called on Spike Tomb rest / respawn).
    pub fn reset_crumbling_floors(&mut self) {
        for cf in &mut self.crumbling_floors {
            cf.state = CrumbleState::Intact;
        }
    }

    /// Checks whether a walkable ledge sits just ahead of an airborne player within hands-reach
    /// (`[pos.y + 0.40 .. pos.y + 1.95]`), returning `(ledge_top_y, outward_normal, snap_pos, auto_mantle)`.
    pub fn find_grabbable_ledge(
        &self,
        pos: Vec3,
        fwd_xz: Vec3,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
    ) -> Option<(f32, Vec3, Vec3, bool)> {
        let fwd = Vec3::new(fwd_xz.x, 0.0, fwd_xz.z).normalize_or_zero();
        if fwd.length_squared() < 0.25 {
            return None;
        }
        let probe = Vec3::new(pos.x + fwd.x * 0.68, pos.y, pos.z + fwd.z * 0.68);
        let mut best: Option<(f32, Vec3, Vec3, bool)> = None;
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
            if let Some(top_y) = s.height_at(probe.x, probe.z) {
                let dy = top_y - pos.y;
                if (0.40..=1.95).contains(&dy) {
                    // Make sure the player is not already standing inside the same surface horizontally
                    if s.height_at(pos.x, pos.z).map_or(true, |cy| (cy - top_y).abs() > 0.35) {
                        let auto_mantle = dy <= 0.92;
                        let snap = Vec3::new(pos.x, top_y - 1.35, pos.z);
                        let normal = -fwd;
                        if best.map_or(true, |b| top_y > b.0) {
                            best = Some((top_y, normal, snap, auto_mantle));
                        }
                    }
                }
            }
        }
        best
    }

    /// Finds a climbable pole within grab radius of `pos` (for mid-air catch or `[E]` latch).
    pub fn find_nearby_climb_pole(&self, pos: Vec3, max_dist_xz: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for pole in &self.climb_poles {
            if pos.y < pole.bottom_y - 0.8 || pos.y > pole.top_y + 0.8 {
                continue;
            }
            let dx = pos.x - pole.x;
            let dz = pos.z - pole.z;
            let d = (dx * dx + dz * dz).sqrt();
            if d <= max_dist_xz + pole.radius && best.map_or(true, |b| d < b.1) {
                best = Some((pole.id, d));
            }
        }
        best.map(|(id, _)| id)
    }

    /// Finds a climbable ladder or 2D wall surface within grab distance of `pos`.
    pub fn find_nearby_climb_surface(
        &self,
        pos: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool],
    ) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32, f32)> = None;
        for cs in &self.climb_surfaces {
            if let Some(sc) = cs.requires_shortcut {
                if !unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                    continue;
                }
            }
            if pos.y < cs.bottom_y - 0.85 || pos.y > cs.top_y + 0.9 {
                continue;
            }
            let rel = Vec3::new(pos.x - cs.origin.x, 0.0, pos.z - cs.origin.z);
            let along_n = rel.dot(cs.normal);
            if along_n < -0.25 || along_n > max_dist {
                continue;
            }
            let right = cs.right_axis();
            let u = rel.dot(right);
            if u.abs() > cs.width * 0.5 + 0.35 {
                continue;
            }
            let d = along_n.abs();
            if best.map_or(true, |b| d < b.2) {
                best = Some((cs.id, u, d));
            }
        }
        best.map(|(id, u, _)| (id, u))
    }

    /// Raycasts against solid walls + cavern ceilings for camera spring-arm anti-clipping & projectiles.
    pub fn raycast_walls(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool],
    ) -> Option<f32> {
        self.raycast_walls_complete(origin, dir, max_dist, unlocked_shortcuts, &[], &[])
    }

    pub fn raycast_walls_full(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool],
        destroyed_walls: &[bool],
    ) -> Option<f32> {
        self.raycast_walls_complete(
            origin,
            dir,
            max_dist,
            unlocked_shortcuts,
            &[],
            destroyed_walls,
        )
    }

    /// Raycasts against all active AABB, OBB, and cylinder walls & ceilings, honoring
    /// unlocked shortcuts, defeated boss fog gates, destroyed illusory walls, and tavern doors.
    pub fn raycast_walls_complete(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> Option<f32> {
        let ow_t = self
            .ow_at(origin.x, origin.z)
            .and_then(|ow| Self::ow_raycast(ow, origin, dir, max_dist));
        let max_dist = ow_t.unwrap_or(max_dist);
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
            if let Some(rid) = w.blocks_while_tavern_room_locked {
                if self.unlocked_tavern_rooms.get(rid).copied().unwrap_or(false) {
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
        for obb in &self.wall_obbs {
            if !obb.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls) {
                continue;
            }
            if let Some(t) = obb.raycast(origin, dir, closest) {
                closest = t;
                hit = true;
            }
        }
        for cyl in &self.wall_cyls {
            if !cyl.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls) {
                continue;
            }
            if let Some(t) = cyl.raycast(origin, dir, closest) {
                closest = t;
                hit = true;
            }
        }
        if hit { Some(closest) } else { ow_t }
    }

    /// Checks whether a point `(x, y, z)` with `radius` overlaps any active solid AABB, OBB, or cylinder wall.
    pub fn point_intersects_solid_wall(
        &self,
        pos: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> bool {
        if let Some(ow) = self.ow_at(pos.x, pos.z) {
            let mut cyls = Vec::new();
            ow.colliders_near(pos.x, pos.z, radius + 1.0, &mut cyls);
            if cyls.iter().any(|c| c.pushout_circle(pos.x, pos.y, pos.z, radius).is_some()) {
                return true;
            }
        }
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
            if let Some(rid) = w.blocks_while_tavern_room_locked {
                if self.unlocked_tavern_rooms.get(rid).copied().unwrap_or(false) {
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
        let r_eff = (radius - 0.02).max(0.01);
        for obb in &self.wall_obbs {
            if !obb.blocks_camera_only
                && obb.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls)
                && obb.pushout_circle(pos.x, pos.y, pos.z, r_eff).is_some()
            {
                return true;
            }
        }
        for cyl in &self.wall_cyls {
            if !cyl.blocks_camera_only
                && cyl.is_active(unlocked_shortcuts, defeated_bosses, destroyed_walls)
                && cyl.pushout_circle(pos.x, pos.y, pos.z, r_eff).is_some()
            {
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
                ZoneId::AshenvaleTown,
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
                ZoneId::MirewatchHamlet,
                ZoneId::CinderTrench,
                ZoneId::RustCloister,
                ZoneId::GrandViaduct,
                ZoneId::SunkenCathedral,
            ],
            ZoneId::RustCloister => vec![
                ZoneId::SunkenBasin,
                ZoneId::AbyssalGaol,
                ZoneId::GrandViaduct,
                ZoneId::OssuarySpan,
                ZoneId::ClockworkSpire,
            ],
            ZoneId::OssuarySpan => vec![ZoneId::RustCloister],
            ZoneId::SunkenVaults => vec![ZoneId::WeepingCatacombs, ZoneId::FrostfangAbyss],
            ZoneId::FrostfangAbyss => vec![ZoneId::FrostpeakOverlook, ZoneId::SunkenVaults],
            ZoneId::CinderTrench => vec![
                ZoneId::SunkenBasin,
                ZoneId::IronhearthCamp,
                ZoneId::CalderaCastle,
            ],
            ZoneId::CalderaCastle => vec![ZoneId::CinderTrench, ZoneId::CalderaThrone],
            ZoneId::CalderaThrone => vec![ZoneId::CalderaCastle],
            ZoneId::AbyssalGaol => vec![ZoneId::RustCloister],
            ZoneId::PantheonMirror => vec![ZoneId::HautcolMonastery],
            ZoneId::HautcolMonastery => vec![ZoneId::PantheonMirror, ZoneId::PassFort],
            ZoneId::PassFort => vec![ZoneId::HautcolMonastery, ZoneId::PassFortKeep],
            ZoneId::PassFortKeep => vec![ZoneId::PassFort],
            ZoneId::OwDungeon => vec![ZoneId::BossArena],
            ZoneId::BossArena => vec![ZoneId::OwDungeon],
            ZoneId::GrandViaduct => vec![
                ZoneId::SunkenBasin,
                ZoneId::RustCloister,
                ZoneId::SepulcherNave,
            ],
            ZoneId::SepulcherNave => vec![ZoneId::GrandViaduct, ZoneId::AltarOfAsh],
            ZoneId::AltarOfAsh => vec![ZoneId::SepulcherNave],
            ZoneId::AshenvaleTown => vec![ZoneId::WindsweptGraveyard, ZoneId::WhisperingWoods, ZoneId::BlackironMines],
            ZoneId::WhisperingWoods => vec![ZoneId::AshenvaleTown, ZoneId::RootboundBarrow, ZoneId::CanopyHollow],
            ZoneId::MirewatchHamlet => vec![ZoneId::SunkenBasin, ZoneId::SunkenAqueduct],
            ZoneId::IronhearthCamp => vec![ZoneId::CinderTrench, ZoneId::BlackironMines],
            ZoneId::RootboundBarrow => vec![ZoneId::WhisperingWoods],
            ZoneId::SunkenAqueduct => vec![ZoneId::MirewatchHamlet],
            ZoneId::ClockworkSpire => vec![ZoneId::RustCloister, ZoneId::BelfryApex],
            ZoneId::BelfryApex => vec![ZoneId::ClockworkSpire],
            ZoneId::CanopyHollow => vec![ZoneId::WhisperingWoods],
            ZoneId::BlackironMines => vec![ZoneId::AshenvaleTown, ZoneId::IronhearthCamp, ZoneId::AshenUnderdark],
            ZoneId::SunkenCathedral => vec![ZoneId::SunkenBasin, ZoneId::AureliaSanctum],
            ZoneId::AureliaSanctum => vec![ZoneId::SunkenCathedral],
            ZoneId::AshenUnderdark => vec![ZoneId::BlackironMines],
        };

        let link = |out: &mut Vec<ZoneId>, idx: usize, a: ZoneId, b: ZoneId| {
            if unlocked_shortcuts.get(idx).copied().unwrap_or(false) {
                if zone == a && !out.contains(&b) {
                    out.push(b);
                } else if zone == b && !out.contains(&a) {
                    out.push(a);
                }
            }
        };
        link(&mut n, 0, ZoneId::FrostpeakOverlook, ZoneId::WeepingCatacombs);
        link(&mut n, 1, ZoneId::WeepingCatacombs, ZoneId::SunkenBasin);
        link(&mut n, 2, ZoneId::RustCloister, ZoneId::WindsweptGraveyard);
        link(&mut n, 3, ZoneId::SepulcherNave, ZoneId::AshenSanctuary);
        link(&mut n, 4, ZoneId::RustCloister, ZoneId::SunkenBasin);
        link(&mut n, 5, ZoneId::FrostfangAbyss, ZoneId::WeepingCatacombs);
        link(&mut n, 6, ZoneId::CinderTrench, ZoneId::FrostpeakOverlook);
        link(&mut n, 8, ZoneId::BlightedHollow, ZoneId::GrandViaduct);
        link(&mut n, 9, ZoneId::SunkenAqueduct, ZoneId::AshenvaleTown);
        link(&mut n, 10, ZoneId::RootboundBarrow, ZoneId::WindsweptGraveyard);
        link(&mut n, 11, ZoneId::SunkenAqueduct, ZoneId::WeepingCatacombs);
        link(&mut n, 12, ZoneId::CanopyHollow, ZoneId::SunkenVaults);
        link(&mut n, 13, ZoneId::CanopyHollow, ZoneId::FrostfangAbyss);
        link(&mut n, 14, ZoneId::BlackironMines, ZoneId::FrostpeakOverlook);
        link(&mut n, 15, ZoneId::ClockworkSpire, ZoneId::RustCloister);
        link(&mut n, 16, ZoneId::BlackironMines, ZoneId::IronhearthCamp);
        link(&mut n, 17, ZoneId::AshenUnderdark, ZoneId::AshenSanctuary);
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
        assert_eq!(ZoneId::COUNT, 38);
        assert_eq!(world.tombs.len(), TOMB_COUNT);
        assert_eq!(world.shortcuts.len(), SHORTCUT_COUNT);
        assert_eq!(world.fog_gates.len(), BOSS_COUNT);
        assert!(!world.static_rt_tris.is_empty());

        let locked = [false; SHORTCUT_COUNT];
        for z in ZoneId::ALL.into_iter().filter(|z| !z.is_open_world()) {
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
    fn town_taverns_climbing_poles_and_crumbling_floors_are_valid() {
        let mut world = World3D::build();
        assert!(world.climb_poles.len() >= 6, "Expected >= 6 climbable/slideable poles");
        assert!(world.climb_surfaces.len() >= 8, "Expected >= 8 climbable ladders/walls");
        assert!(world.crumbling_floors.len() >= 5, "Expected >= 5 crumbling floors");
        assert!(world.chimney_positions.len() >= 3, "Expected >= 3 town chimneys");
        assert!(world.hearth_positions.len() >= 5, "Expected >= 5 hearths/campfires");

        // Verify crumbling floor lifecycle: Intact -> Shaking -> Collapsed -> Intact
        let cf0 = world.crumbling_floors[0].center();
        let (shudder, collapse) = world.step_crumbling_floors(0.05, cf0, true);
        assert_eq!(shudder.len(), 1);
        assert!(collapse.is_empty());
        assert!(matches!(world.crumbling_floors[0].state, CrumbleState::Shaking { .. }));

        let (_, collapse2) = world.step_crumbling_floors(1.0, cf0, true);
        assert_eq!(collapse2.len(), 1);
        assert!(!world.crumbling_floors[0].is_walkable());

        world.reset_crumbling_floors();
        assert!(world.crumbling_floors[0].is_walkable());
    }

    #[test]
    fn stairs_walk_up_without_jumping_furniture_blocks_and_no_overlapping_props() {
        let world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let bosses = [false; BOSS_COUNT];
        let walls = [false; DESTROYABLE_WALL_COUNT];

        // 1. Walking onto Pantheon central dais stairs (Z=7.2 -> 5.0) climbs smoothly WITHOUT jumping!
        let mut p = Vec3::new(0.0, 28.0, 7.2);
        for _ in 0..24 {
            let (np, _, _) = world.move_actor_full(p, Vec3::new(0.0, 0.0, -0.10), 0.45, &locked, &bosses, &walls);
            p = np;
        }
        assert!(
            (p.y - 28.35).abs() < 0.05,
            "Walking up Pantheon stairs without jumping must climb to dais Y=28.35, got {}",
            p.y
        );

        // 2. Furniture blocks walking (cannot walk through Ashenvale's Stone Well or Tavern Bar Counter!)
        assert!(
            world.point_intersects_solid_wall(Vec3::new(-2.0, 12.0, 143.0), 0.45, &locked, &bosses, &walls),
            "Ashenvale Stone Well must have a solid collider"
        );
        assert!(
            world.point_intersects_solid_wall(Vec3::new(9.5, 12.0, 135.2), 0.45, &locked, &bosses, &walls),
            "Cinder & Tankard Bar Counter must have a solid collider"
        );
        assert!(
            world.point_intersects_solid_wall(Vec3::new(6.2, 12.0, 130.6), 0.45, &locked, &bosses, &walls),
            "Cinder & Tankard Tavern Table must have a solid collider"
        );
        assert!(
            world.point_intersects_solid_wall(Vec3::new(38.0, 12.0, 8.5), 0.45, &locked, &bosses, &walls)
                || world.point_intersects_solid_wall(Vec3::new(38.0, 28.0, 8.5), 0.45, &locked, &bosses, &walls),
            "Cloister Bench must have a solid collider"
        );

        // 3. Zero overlapping props spawned on the same spot!
        for i in 0..world.prop_footprints.len() {
            let (la, pa, ra) = world.prop_footprints[i];
            for j in (i + 1)..world.prop_footprints.len() {
                let (lb, pb, rb) = world.prop_footprints[j];
                if (pa.y - pb.y).abs() > 2.0 {
                    continue;
                }
                let d_xz = Vec3::new(pa.x - pb.x, 0.0, pa.z - pb.z).length();
                let min_sep = (ra + rb) * 0.72;
                assert!(
                    d_xz >= min_sep,
                    "Overlapping props on same spot: {} at {:?} (r={:.2}) vs {} at {:?} (r={:.2}), dist={:.2}",
                    la, pa, ra, lb, pb, rb, d_xz
                );
            }
        }
    }

    #[test]
    fn world_watertight_spawns_tombs_pickups_and_drawbridge_parity() {
        let world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let alive_bosses = [false; BOSS_COUNT];
        let intact_walls = [false; DESTROYABLE_WALL_COUNT];

        // 1. Every Zone spawn_pos sits cleanly on valid ground and never inside any solid wall!
        for z in ZoneId::ALL.into_iter().filter(|z| !z.is_open_world()) {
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

        // 6. All 32 Treasure Chests (including secret illusory-wall vaults!) stand cleanly on walkable floors and never clip inside walls!
        let broken_walls = [true; DESTROYABLE_WALL_COUNT];
        assert_eq!(world.chests.len(), crate::game::loot::CHEST_COUNT);
        for ch in &world.chests {
            let g = world.sample_ground_full(ch.pos.x, ch.pos.y, ch.pos.z, &locked, &broken_walls);
            assert!(g.is_some(), "Chest #{} ({}) at {:?} has no walkable floor!", ch.id, ch.name, ch.pos);
            assert!(
                (g.unwrap().0 - ch.pos.y).abs() <= 0.35,
                "Chest #{} ({}) Y mismatch: chest={} floor={}",
                ch.id, ch.name, ch.pos.y, g.unwrap().0
            );
            assert!(
                !world.point_intersects_solid_wall(ch.pos, 0.45, &locked, &alive_bosses, &broken_walls),
                "Chest #{} ({}) at {:?} clips inside a solid wall!",
                ch.id, ch.name, ch.pos
            );
        }

        // 7. All 8 Smoke-Spawning Dark Spirit Invaders stand cleanly on walkable ground and never clip inside walls!
        assert_eq!(crate::game::enemies::INVADER_TRIGGERS.len(), crate::game::enemies::INVADER_COUNT);
        for inv in crate::game::enemies::INVADER_TRIGGERS {
            let g = world.sample_ground_full(inv.spawn_pos.x, inv.spawn_pos.y, inv.spawn_pos.z, &locked, &intact_walls);
            assert!(g.is_some(), "Invader #{} ({}) at {:?} has no walkable floor!", inv.index, inv.name, inv.spawn_pos);
            assert!(
                (g.unwrap().0 - inv.spawn_pos.y).abs() <= 0.35,
                "Invader #{} ({}) Y mismatch: inv={} floor={}",
                inv.index, inv.name, inv.spawn_pos.y, g.unwrap().0
            );
            assert!(
                !world.point_intersects_solid_wall(inv.spawn_pos, 0.45, &locked, &alive_bosses, &intact_walls),
                "Invader #{} ({}) at {:?} clips inside a solid wall!",
                inv.index, inv.name, inv.spawn_pos
            );
        }

        // 8. All 5 Physical 3D NPCs stand cleanly on walkable ground and never clip inside walls!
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
        let n_surf = world.surfaces.len();
        let n_terr = world.terrains.len();
        let n_wt = world.walk_tris.len();
        let total = n_surf + n_terr + n_wt;
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); total];

        // Surface <-> Surface edges
        for i in 0..n_surf {
            let a = world.surfaces[i];
            for j in (i + 1)..n_surf {
                let b = world.surfaces[j];
                let x_touch = a.min_x <= b.max_x + 0.25 && b.min_x <= a.max_x + 0.25;
                let z_touch = a.min_z <= b.max_z + 0.25 && b.min_z <= a.max_z + 0.25;
                if !x_touch || !z_touch {
                    continue;
                }
                let ox0 = a.min_x.max(b.min_x);
                let ox1 = a.max_x.min(b.max_x);
                let oz0 = a.min_z.max(b.min_z);
                let oz1 = a.max_z.min(b.max_z);
                let xs = [ox0, (ox0 + ox1) * 0.5, ox1];
                let zs = [oz0, (oz0 + oz1) * 0.5, oz1];
                let mut connected = false;
                'probe: for &sx in &xs {
                    for &sz in &zs {
                        let ax = sx.clamp(a.min_x, a.max_x);
                        let az = sz.clamp(a.min_z, a.max_z);
                        let bx = sx.clamp(b.min_x, b.max_x);
                        let bz = sz.clamp(b.min_z, b.max_z);
                        if let (Some(ya), Some(yb)) = (a.height_at(ax, az), b.height_at(bx, bz)) {
                            if (ya - yb).abs() <= 0.65 {
                                connected = true;
                                break 'probe;
                            }
                        }
                    }
                }
                if connected {
                    adj[i].push(j);
                    adj[j].push(i);
                }
            }
        }

        // Surface <-> Terrain edges
        for i in 0..n_surf {
            let a = world.surfaces[i];
            for ti in 0..n_terr {
                let t = &world.terrains[ti];
                if a.min_x > t.max_x() + 0.35
                    || a.max_x < t.min_x() - 0.35
                    || a.min_z > t.max_z() + 0.35
                    || a.max_z < t.min_z() - 0.35
                {
                    continue;
                }
                let ox0 = a.min_x.max(t.min_x());
                let ox1 = a.max_x.min(t.max_x());
                let oz0 = a.min_z.max(t.min_z());
                let oz1 = a.max_z.min(t.max_z());
                let mut connected = false;
                'tprobe: for kx in 0..=4 {
                    let sx = ox0 + (ox1 - ox0) * (kx as f32 / 4.0);
                    for kz in 0..=4 {
                        let sz = oz0 + (oz1 - oz0) * (kz as f32 / 4.0);
                        let ax = sx.clamp(a.min_x, a.max_x);
                        let az = sz.clamp(a.min_z, a.max_z);
                        let tx = sx.clamp(t.min_x() + 0.05, t.max_x() - 0.05);
                        let tz = sz.clamp(t.min_z() + 0.05, t.max_z() - 0.05);
                        if let (Some(ya), Some((yt, _, _, _))) = (a.height_at(ax, az), t.sample(tx, tz)) {
                            if (ya - yt).abs() <= 0.65 {
                                connected = true;
                                break 'tprobe;
                            }
                        }
                    }
                }
                if connected {
                    let tn = n_surf + ti;
                    adj[i].push(tn);
                    adj[tn].push(i);
                }
            }
        }

        // WalkTri <-> WalkTri and WalkTri <-> Surface/Terrain edges
        for wi in 0..n_wt {
            let wt = &world.walk_tris[wi];
            let wn = n_surf + n_terr + wi;
            let pts = [wt.v0, wt.v1, wt.v2];
            for wj in (wi + 1)..n_wt {
                let b = &world.walk_tris[wj];
                if wt.min_x > b.max_x + 0.25
                    || wt.max_x < b.min_x - 0.25
                    || wt.min_z > b.max_z + 0.25
                    || wt.max_z < b.min_z - 0.25
                {
                    continue;
                }
                if pts.iter().any(|p| {
                    b.height_at(p.x.clamp(b.min_x, b.max_x), p.z.clamp(b.min_z, b.max_z))
                        .map_or(false, |(yb, _)| (yb - p.y).abs() <= 0.65)
                }) {
                    let wjn = n_surf + n_terr + wj;
                    adj[wn].push(wjn);
                    adj[wjn].push(wn);
                }
            }
            for (si, s) in world.surfaces.iter().enumerate() {
                if s.min_x > wt.max_x + 0.25
                    || s.max_x < wt.min_x - 0.25
                    || s.min_z > wt.max_z + 0.25
                    || s.max_z < wt.min_z - 0.25
                {
                    continue;
                }
                if pts.iter().any(|p| {
                    s.height_at(p.x.clamp(s.min_x, s.max_x), p.z.clamp(s.min_z, s.max_z))
                        .map_or(false, |ys| (ys - p.y).abs() <= 0.65)
                }) {
                    adj[wn].push(si);
                    adj[si].push(wn);
                }
            }
        }

        let mut visited_node = vec![false; total];
        let mut visited_zones = [false; ZoneId::COUNT];
        let mut q = VecDeque::new();
        visited_node[0] = true;
        visited_zones[world.surfaces[0].zone.index()] = true;
        q.push_back(0usize);
        while let Some(u) = q.pop_front() {
            for &v in &adj[u] {
                if !visited_node[v] {
                    visited_node[v] = true;
                    if v < n_surf {
                        visited_zones[world.surfaces[v].zone.index()] = true;
                    } else if v < n_surf + n_terr {
                        for &z in &world.terrains[v - n_surf].zones {
                            visited_zones[z.index()] = true;
                        }
                    } else {
                        visited_zones[world.walk_tris[v - n_surf - n_terr].zone.index()] = true;
                    }
                    q.push_back(v);
                }
            }
        }
        for z in ZoneId::ALL.into_iter().filter(|z| !z.is_open_world()) {
            assert!(
                visited_zones[z.index()],
                "Zone {:?} is NOT physically connected via continuous ground edges from Pantheon!",
                z
            );
        }

        // Verify all 18 expanded multi-tier wings & secret sub-areas are physically reachable too!
        let expanded_wing_probes: &[(&str, Vec3)] = &[
            ("Pantheon East Trial Hall", Vec3::new(38.0, 28.0, -28.0)),
            ("Torch Cavern East Ledge", Vec3::new(16.0, 28.0, 70.0)),
            ("Frostpeak West Watchtower Peak", Vec3::new(-64.0, 34.0, 108.0)),
            ("Graveyard Hidden Crypt Cellar", Vec3::new(-40.0, 6.0, 138.0)),
            ("Graveyard Mausoleum Terrace", Vec3::new(-28.0, 15.0, 205.0)),
            ("Sunken Basin Bell-Tower Island", Vec3::new(-193.0, 8.0, 196.0)),
            ("Catacombs Deep Ossuary Vault", Vec3::new(124.0, -4.0, 264.0)),
            ("Blighted Festering Root Depths", Vec3::new(66.0, -2.0, 298.0)),
            ("Blighted Venom Alchemist Loft", Vec3::new(86.0, 5.0, 304.0)),
            ("Rust Cloister East Belfry Catwalk", Vec3::new(-56.0, 18.0, 278.0)),
            ("Frostfang Glacier Spire Overlook", Vec3::new(184.0, 18.0, 92.0)),
            ("Drowned Archive Reading Gallery", Vec3::new(198.0, 9.0, 200.0)),
            ("Cinder Trench Smoldering Ravine", Vec3::new(-196.0, -6.0, 96.0)),
            ("Volcano Citadel West Siege Armory", Vec3::new(-196.0, 4.0, -12.0)),
            ("Volcano Citadel East Foundry Wing", Vec3::new(-84.0, 0.0, -24.0)),
            ("Abyssal Gaol Executioner Deep Pit", Vec3::new(-222.0, -10.0, 286.0)),
            ("Sepulcher East Reliquary Chapel", Vec3::new(26.0, 12.0, 301.0)),
            ("Sepulcher West Crypt Chapel", Vec3::new(-52.0, 12.0, 305.0)),
        ];
        for &(name, pos) in expanded_wing_probes {
            let matching_surf = world
                .surfaces
                .iter()
                .enumerate()
                .find(|(_, s)| {
                    s.height_at(pos.x, pos.z)
                        .map(|y| (y - pos.y).abs() <= 0.65)
                        .unwrap_or(false)
                })
                .map(|(idx, _)| idx);
            let matching_terr = world
                .terrains
                .iter()
                .enumerate()
                .find(|(_, t)| {
                    t.sample(pos.x, pos.z)
                        .map(|(y, _, _, _)| (y - pos.y).abs() <= 0.65)
                        .unwrap_or(false)
                })
                .map(|(ti, _)| n_surf + ti);
            let idx = matching_surf.or(matching_terr).unwrap_or_else(|| {
                panic!("Expanded wing '{}' at {:?} has no WalkSurface or TerrainPatch!", name, pos)
            });
            assert!(
                visited_node[idx],
                "Expanded wing '{}' at {:?} (node #{}) is NOT physically reachable from Pantheon!",
                name, pos, idx
            );
        }
    }

    #[test]
    fn expanded_traps_walls_and_platforms_are_valid_and_watertight() {
        let world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let alive_bosses = [false; BOSS_COUNT];
        let intact_walls = [false; DESTROYABLE_WALL_COUNT];

        assert_eq!(world.destroyable_walls.len(), DESTROYABLE_WALL_COUNT);
        for (i, dw) in world.destroyable_walls.iter().enumerate() {
            assert_eq!(dw.index, i, "Destroyable wall index must be sequential");
            assert!(!dw.hint.is_empty() && dw.hint.is_ascii());
        }

        assert!(world.moving_platforms.len() >= 14);
        for (i, mp) in world.moving_platforms.iter().enumerate() {
            assert_eq!(mp.id, i);
            assert!(mp.speed > 0.0);
        }

        assert!(world.traps.len() >= 54);
        let mut kind_counts = [0usize; 12];
        for (i, tr) in world.traps.iter().enumerate() {
            assert_eq!(tr.id, i);
            let kidx = match tr.kind {
                TrapKind::FloorSpikes => 0,
                TrapKind::PendulumBlade => 1,
                TrapKind::LavaJet => 2,
                TrapKind::DartSlit => 3,
                TrapKind::CrushingBlock => 4,
                TrapKind::FrostGeyser => 5,
                TrapKind::SawbladeTrack => 6,
                TrapKind::PoisonVent => 7,
                TrapKind::RollingBoulder => 8,
                TrapKind::FlameSweeper => 9,
                TrapKind::DropCageTrap => 10,
                TrapKind::TripwireArrowVolley => 11,
            };
            kind_counts[kidx] += 1;
            let g = world.sample_ground_full(tr.pos.x, tr.pos.y, tr.pos.z, &locked, &intact_walls);
            assert!(
                g.is_some(),
                "Trap #{} ({:?}) at {:?} has no walkable floor underneath!",
                tr.id, tr.kind, tr.pos
            );
            assert!(
                (g.unwrap().0 - tr.pos.y).abs() <= 1.25,
                "Trap #{} ({:?}) Y mismatch: trap={} floor={}",
                tr.id, tr.kind, tr.pos.y, g.unwrap().0
            );
            assert!(
                !world.point_intersects_solid_wall(tr.pos, 0.35, &locked, &alive_bosses, &intact_walls),
                "Trap #{} ({:?}) at {:?} clips inside a solid wall!",
                tr.id, tr.kind, tr.pos
            );
        }
        for (k, &cnt) in kind_counts.iter().enumerate() {
            assert!(cnt >= 2, "TrapKind variant #{} should appear at least twice, got {}", k, cnt);
        }
    }

    #[test]
    fn phase5_pillars_have_normal_radii_and_all_shortcuts_linked() {
        let world = World3D::build();
        for &(label, pos, rad) in &world.prop_footprints {
            assert!(
                rad <= 4.0,
                "Prop '{}' at {:?} has oversized radius {} (possible swapped height/radius)",
                label, pos, rad
            );
        }
        let all_unlocked = [true; SHORTCUT_COUNT];
        // Verify Phase 5 shortcuts create 1-hop graph links
        assert!(World3D::zone_neighbors(ZoneId::AshenUnderdark, &all_unlocked).contains(&ZoneId::AshenSanctuary));
        assert!(World3D::zone_neighbors(ZoneId::AshenvaleTown, &all_unlocked).contains(&ZoneId::SunkenAqueduct));
        assert!(World3D::zone_neighbors(ZoneId::ClockworkSpire, &all_unlocked).contains(&ZoneId::RustCloister));
        assert!(World3D::zone_neighbors(ZoneId::BlackironMines, &all_unlocked).contains(&ZoneId::IronhearthCamp));
    }

    #[test]
    fn stairs_zero_clip_and_realistic_risers() {
        let world = World3D::build();
        assert!(!world.stairs_meta.is_empty(), "Expected staircase metadata to be populated");
        let unlocked = [true; SHORTCUT_COUNT];
        let broken = [true; DESTROYABLE_WALL_COUNT];
        for (idx, st) in world.stairs_meta.iter().enumerate() {
            let riser = (st.y1 - st.y0).abs() / st.steps.max(1) as f32;
            assert!(
                riser <= 0.26,
                "Stair #{idx} ({:?}..{:?}, y0={}, y1={}, steps={}) has oversized riser {riser:.3}m",
                (st.min_x, st.max_x),
                (st.min_z, st.max_z),
                st.y0,
                st.y1,
                st.steps
            );
            let cx = (st.min_x + st.max_x) * 0.5;
            let cz = (st.min_z + st.max_z) * 0.5;
            for k in 1..20 {
                let t = k as f32 / 20.0;
                let (x, z) = match st.axis {
                    RampAxis::AlongX => (st.min_x + (st.max_x - st.min_x) * t, cz),
                    RampAxis::AlongZ => (cx, st.min_z + (st.max_z - st.min_z) * t),
                    RampAxis::Flat => (cx, cz),
                };
                let walk_y = st.walk_height_at(x, z).expect("walk_height_at on stair");
                let vis_y = st.visual_height_at(x, z).expect("visual_height_at on stair");
                assert!(
                    walk_y >= vis_y - 0.005,
                    "Stair #{idx} walk plane ({walk_y:.3}) dips below visual tread ({vis_y:.3}) at t={t:.2}!"
                );
                if (0.10..=0.90).contains(&t) {
                    for (sidx, surf) in world.surfaces.iter().enumerate() {
                        if surf.axis == RampAxis::Flat
                            && x >= surf.min_x
                            && x <= surf.max_x
                            && z >= surf.min_z
                            && z <= surf.max_z
                        {
                            let dy_above = surf.y0 - walk_y;
                            assert!(
                                !(dy_above > 0.08 && dy_above <= 0.80),
                                "Flat surface #{sidx} (y={}, {:?}) overlaps Stair #{idx} interior at ({x:.1}, {walk_y:.2}, {z:.1})!",
                                surf.y0,
                                surf.zone
                            );
                        }
                    }
                    let sampled = world
                        .sample_ground_full(x, walk_y, z, &unlocked, &broken)
                        .expect("ground on stair");
                    assert!(
                        (sampled.0 - walk_y).abs() <= 0.25,
                        "Stair #{idx} sample_ground_full hijacked at ({x:.1}, {walk_y:.2}, {z:.1}) -> y={:.2}",
                        sampled.0
                    );
                }
            }
        }
    }

    #[test]
    fn terrain_slope_walking_walk_off_and_bvh_camera_anti_clip() {
        use crate::engine::raytracer::{RtScene, RtSourceTri};
        use crate::engine::renderer3d::{MAT_FOG_GATE, MAT_GRASS, MAT_STONE};
        use crate::game::camera::Camera3D;

        let mut world = World3D::build();
        // Build an isolated test island TerrainPatch at (800..840, -50..50) outside the main world:
        // gentle 15° ramp up to z=0, then sheer 60° cliff down from z=0..8, plus open edge past x=838!
        let mut tp = TerrainPatch::new_flat(
            800.0,
            -40.0,
            2.0,
            20,
            20,
            0.0,
            ZoneId::WindsweptGraveyard,
            MAT_GRASS,
            Rgb::new(60, 90, 50),
        );
        tp.sculpt_with(|_wx, wz, _| {
            if wz < -10.0 {
                // Smooth ~16° uphill toward wz = -10 (tan(16°) ~= 0.28)
                ((wz + 40.0) * 0.28).max(0.0)
            } else if wz < -6.0 {
                // Steep ~60° cliff drop on Z = -10..-6 (tan(60°) ~= 1.73 -> rising +6.9m)
                8.4 + (wz + 10.0) * 1.8
            } else {
                15.6
            }
        });
        let patch_tris = tp.build_mesh(0.0);
        world.terrains.push(tp);
        world.rebuild_collision_grid();

        let unlocked = [true; SHORTCUT_COUNT];
        let defeated = [false; BOSS_COUNT];
        let broken = [true; DESTROYABLE_WALL_COUNT];

        // 1. Walking uphill along 16° continuous terrain slope without stairs
        let mut p = Vec3::new(820.0, 0.0, -40.0);
        let (p0, _, _) = (p, ZoneId::WindsweptGraveyard, false);
        let mut hit_cliff = false;
        for _ in 0..90 {
            let (np, _, h, off) = world.move_actor_player(
                p,
                Vec3::new(0.0, 0.0, 0.45),
                0.48,
                &unlocked,
                &defeated,
                &broken,
                0.0,
            );
            assert!(!off, "Should stay grounded on gentle slope");
            p = np;
            if h && p.z > -12.0 {
                hit_cliff = true;
                break;
            }
        }
        assert!(p.y > p0.y + 4.0, "Should walk smoothly uphill on 16° terrain (y={:.2})", p.y);
        assert!(hit_cliff, "Should block scaling the >48° cliff face at z={:.2}", p.z);

        // 2. Walking off an un-walled plateau edge yields walked_off_ledge = true
        let (_, _, _, walked_off) = world.move_actor_player(
            Vec3::new(839.5, 15.6, -2.0),
            Vec3::new(2.0, 0.0, 0.0),
            0.48,
            &unlocked,
            &defeated,
            &broken,
            0.0,
        );
        assert!(walked_off, "Player must freely walk off cliffs/pits into gravity");

        // 3. RtScene::raycast_static_solid hits curved solid tris while ignoring MAT_FOG_GATE & MAT_WATER
        let mut rt_tris: Vec<RtSourceTri> = patch_tris
            .iter()
            .map(|&tri| RtSourceTri { tri, mask: MASK_STATIC })
            .collect();
        rt_tris.push(RtSourceTri {
            tri: Triangle3D {
                v: [Vec3::new(818.0, 0.0, -35.0), Vec3::new(822.0, 0.0, -35.0), Vec3::new(820.0, 5.0, -35.0)],
                color: Rgb::GOLD,
                material: MAT_FOG_GATE,
                emissive: 1.0,
                double_sided: true,
            },
            mask: MASK_STATIC,
        });
        let curved_wall = WallObb::new(Vec3::new(820.0, 4.0, -34.0), Vec3::new(4.0, 3.0, 0.4), 0.25, false);
        // Also emit BVH triangles behind player for the angled wall
        rt_tris.push(RtSourceTri {
            tri: Triangle3D {
                v: [Vec3::new(816.0, 0.0, -33.6), Vec3::new(824.0, 0.0, -33.6), Vec3::new(820.0, 6.0, -33.6)],
                color: Rgb::STONE,
                material: MAT_STONE,
                emissive: 0.0,
                double_sided: true,
            },
            mask: MASK_STATIC,
        });
        let _ = curved_wall;
        let rt = RtScene::build_static(&rt_tris);
        assert!(
            rt.raycast_static_solid(Vec3::new(820.0, 2.0, -36.0), Vec3::Z, 1.5, MASK_STATIC).is_none(),
            "MAT_FOG_GATE must not block raycast_static_solid"
        );
        assert!(
            rt.raycast_static_solid(Vec3::new(820.0, 2.0, -36.0), Vec3::Z, 4.0, MASK_STATIC).is_some(),
            "Solid BVH wall triangle must block raycast_static_solid"
        );

        // 4. Camera3D::update_with_rt pulls in for BVH walls (no clipping!) & clears downhill slopes
        let mut cam = Camera3D::default();
        cam.yaw = 0.0; // looking +Z -> arm extends -Z into the wall at Z=-33.6 when player is at Z=-32.5
        cam.pitch = 0.08;
        let player_on_slope = Vec3::new(820.0, 2.5, -32.2);
        cam.update_with_rt(
            0.016,
            Vec2::ZERO,
            player_on_slope,
            None,
            &world,
            &unlocked,
            &defeated,
            &broken,
            Some(&rt),
            MASK_STATIC,
            1.0,
        );
        assert!(
            cam.pos.z > -33.6,
            "BVH whisker probe must keep camera in front of Z=-33.6 wall! cam.pos.z={:.2}",
            cam.pos.z
        );
        let (gy_cam, _, _, _) = world.terrains.last().unwrap().sample(cam.pos.x, cam.pos.z).unwrap();
        assert!(
            cam.pos.y >= gy_cam + 0.35,
            "Camera must never clip below terrain slope ({:.2} >= {:.2} + 0.35)",
            cam.pos.y,
            gy_cam
        );
    }

    #[test]
    fn trap_levers_and_crumble_pit_escapes_are_valid() {
        let mut world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let alive_bosses = [false; BOSS_COUNT];
        let intact_walls = [false; DESTROYABLE_WALL_COUNT];

        assert_eq!(world.trap_levers.len(), 8);
        for lv in &world.trap_levers {
            let g = world.sample_ground_full(lv.pos.x, lv.pos.y, lv.pos.z, &locked, &intact_walls);
            assert!(
                g.is_some() && (g.unwrap().0 - lv.pos.y).abs() <= 0.20,
                "TrapLever #{} '{}' at {:?} has no solid floor underneath (got {:?})",
                lv.id,
                lv.label,
                lv.pos,
                g
            );
            assert!(
                !world.point_intersects_solid_wall(lv.pos, 0.45, &locked, &alive_bosses, &intact_walls),
                "TrapLever #{} '{}' at {:?} clips inside a solid wall!",
                lv.id,
                lv.label,
                lv.pos
            );
            assert!(!lv.linked_traps.is_empty());
            for &tid in &lv.linked_traps {
                assert!(tid < world.traps.len(), "TrapLever #{} links invalid trap {}", lv.id, tid);
            }
        }

        // Collapse every crumbling floor and confirm there is ALWAYS solid catch ground underneath
        // AND for sunken enclosed pits, a reachable climb surface leading back up.
        for cf in &mut world.crumbling_floors {
            cf.state = CrumbleState::Collapsed { respawn: 8.0 };
        }
        for (idx, cf) in world.crumbling_floors.iter().enumerate() {
            let c = cf.center();
            let below = world.sample_ground_normal_range(
                c.x,
                cf.surface_y,
                c.z,
                -18.0,
                -0.6,
                &locked,
                &intact_walls,
                None,
            );
            assert!(
                below.is_some(),
                "CrumblingFloor #{} ({:?}) at {:?} drops into bottomless void!",
                idx,
                cf.zone,
                c
            );
            let catch_y = below.unwrap().0;
            assert!(
                cf.surface_y - catch_y <= 15.0,
                "CrumblingFloor #{} drop height {:.2}m is too lethal",
                idx,
                cf.surface_y - catch_y
            );
        }
    }

    #[test]
    fn all_6_boss_arenas_have_perimeter_containment() {
        let world = World3D::build();
        let locked = [false; SHORTCUT_COUNT];
        let alive_bosses = [false; BOSS_COUNT];
        let intact = [false; DESTROYABLE_WALL_COUNT];

        let boundary_probes: &[(&str, Vec3)] = &[
            ("CryptSanctum_W", Vec3::new(61.6, 2.0, 240.0)),
            ("CryptSanctum_E", Vec3::new(96.4, 2.0, 240.0)),
            ("CryptSanctum_N", Vec3::new(80.0, 2.0, 258.4)),
            ("OssuarySpan_W", Vec3::new(-114.4, 16.0, 310.0)),
            ("OssuarySpan_E", Vec3::new(-81.6, 16.0, 310.0)),
            ("OssuarySpan_N", Vec3::new(-98.0, 16.0, 332.4)),
            ("AltarOfAsh_W", Vec3::new(-30.4, 16.0, 336.0)),
            ("AltarOfAsh_E", Vec3::new(6.4, 16.0, 336.0)),
            ("AltarOfAsh_N", Vec3::new(-12.0, 16.0, 356.4)),
            ("CalderaThrone_W", Vec3::new(-158.4, 0.0, -56.0)),
            ("CalderaThrone_E", Vec3::new(-121.6, 0.0, -56.0)),
            ("CalderaThrone_S", Vec3::new(-140.0, 0.0, -76.4)),
            ("BelfryApex_W", Vec3::new(-66.4, 42.0, 290.0)),
            ("BelfryApex_E", Vec3::new(-33.6, 42.0, 290.0)),
            ("BelfryApex_N", Vec3::new(-50.0, 42.0, 306.4)),
            ("AureliaSanctum_W", Vec3::new(-164.4, -10.0, 192.0)),
            ("AureliaSanctum_S", Vec3::new(-146.0, -10.0, 173.6)),
            ("AureliaSanctum_N", Vec3::new(-146.0, -10.0, 210.4)),
        ];
        for &(label, pos) in boundary_probes {
            assert!(
                world.point_intersects_solid_wall(pos, 0.45, &locked, &alive_bosses, &intact),
                "Boss arena boundary '{}' at {:?} must block exit/fall-off!",
                label,
                pos
            );
        }
    }
}

#[cfg(test)]
mod open_world_walk_tests {
    use super::*;
    use crate::game::save::{BOSS_COUNT, SHORTCUT_COUNT};

    /// Phase B acceptance: walk on foot from the Pantheon summit down the pilgrim path,
    /// along the king's road and the south road to the Ashcrown caldera rim, using the
    /// real player movement (slopes, scatter colliders, walk-off + gravity).
    #[test]
    fn walk_from_pantheon_to_volcano_on_terrain() {
        let world = World3D::build();
        let ow = world.open_world.clone().expect("open world");
        let route = ow.main_route();
        // Post-progression traversal: the fort's portcullis is raised and Syrith is dead.
        let unlocked = [true; SHORTCUT_COUNT];
        let defeated = [true; BOSS_COUNT];
        let mut p = route[0];
        let dt = 1.0 / 60.0;
        let speed = 6.0f32;
        let mut vel_y = 0.0f32;
        let mut t = 0.0f32;
        let mut walked = 0.0f32;
        for (wi, &goal) in route.iter().enumerate().skip(1) {
            let mut stuck = 0;
            let mut best = f32::INFINITY;
            loop {
                let to = Vec3::new(goal.x - p.x, 0.0, goal.z - p.z);
                let d = to.length();
                if d < 2.0 {
                    break;
                }
                let step = to / d * (speed * dt).min(d);
                let (np, _zone, _hit, walked_off) =
                    world.move_actor_player(p, step, 0.4, &unlocked, &defeated, &[], t);
                walked += Vec2::new(np.x - p.x, np.z - p.z).length();
                p = np;
                // Gravity when airborne.
                let g = world.sample_ground_normal_range(p.x, p.y, p.z, -60.0, 0.82, &unlocked, &[], Some(t));
                match g {
                    Some((gy, ..)) if p.y - gy <= 0.05 && !walked_off => {
                        p.y = gy;
                        vel_y = 0.0;
                    }
                    Some((gy, ..)) => {
                        vel_y -= 22.0 * dt;
                        p.y = (p.y + vel_y * dt).max(gy);
                        if p.y <= gy {
                            vel_y = 0.0;
                        }
                    }
                    None => panic!("no ground under {p:?} (waypoint {wi})"),
                }
                assert!(world.lava_damage_at(p).is_none(), "route crosses lava at {p:?}");
                t += dt;
                if d < best - 0.05 {
                    best = d;
                    stuck = 0;
                } else {
                    stuck += 1;
                    assert!(stuck < 600, "stuck at {p:?} heading to waypoint {wi} {goal:?}");
                }
            }
        }
        let end = *route.last().unwrap();
        assert!(Vec2::new(p.x - end.x, p.z - end.z).length() < 2.5);
        assert!(walked > 2000.0, "route length {walked}");
        eprintln!("walked {walked:.0} m in {t:.0} s of game time");
    }
}
