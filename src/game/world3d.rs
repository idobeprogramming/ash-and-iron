//! Single continuous Dark Souls 1-style interconnected 3D world for Ash & Iron.
//!
//! All 9 zones (3 open outdoor areas, 3 dungeons, 3 boss arenas) live in one
//! seamless 3D coordinate space with zero loading screens, strictly 2 Iron Spike
//! Tombs, and 4 progressive physical shortcuts.

use crate::engine::mesh::{
    build_brazier, build_cage_lift, build_dead_tree, build_drawbridge, build_fog_gate,
    build_gothic_arch, build_gravestone, build_iron_gate, build_loot_pedestal, build_pillar,
    build_spike_tomb_base, build_spike_tomb_lid, build_staircase, build_wall_block,
    compute_bounding_radius, transform_mesh,
};
use crate::engine::raytracer::{RtScene, RtSourceTri};
use crate::engine::renderer3d::{
    PointLight, Renderer3D, Triangle3D, MAT_ICE, MAT_METAL, MAT_STONE, MAT_WET_STONE,
};
use crate::engine::terminal::Rgb;
use crate::game::armors::ArmorId;
use crate::game::items::ItemId;
use crate::game::weapons::WeaponId;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const MASK_STATIC: u32 = 1 << 0;
pub const MASK_SHORTCUT_LOCKED_0: u32 = 1 << 1;
pub const MASK_SHORTCUT_LOCKED_1: u32 = 1 << 2;
pub const MASK_SHORTCUT_LOCKED_2: u32 = 1 << 3;
pub const MASK_SHORTCUT_OPEN_2: u32 = 1 << 4;
pub const MASK_SHORTCUT_LOCKED_3: u32 = 1 << 5;
pub const MASK_FOG_GATE_0: u32 = 1 << 6;
pub const MASK_FOG_GATE_1: u32 = 1 << 7;
pub const MASK_FOG_GATE_2: u32 = 1 << 8;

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
}

impl ZoneId {
    pub const COUNT: usize = 9;

    pub const ALL: [ZoneId; 9] = [
        ZoneId::AshenSanctuary,
        ZoneId::WindsweptGraveyard,
        ZoneId::WeepingCatacombs,
        ZoneId::CryptSanctum,
        ZoneId::SunkenBasin,
        ZoneId::RustCloister,
        ZoneId::OssuarySpan,
        ZoneId::SepulcherNave,
        ZoneId::AltarOfAsh,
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
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::AshenSanctuary => "ASHEN SANCTUARY",
            Self::WindsweptGraveyard => "WINDSWEPT GRAVEYARD",
            Self::WeepingCatacombs => "WEEPING CATACOMBS",
            Self::CryptSanctum => "CRYPT SANCTUM",
            Self::SunkenBasin => "SUNKEN BASIN",
            Self::RustCloister => "RUST CLOISTER",
            Self::OssuarySpan => "OSSUARY SPAN",
            Self::SepulcherNave => "SEPULCHER NAVE",
            Self::AltarOfAsh => "ALTAR OF ASH",
        }
    }

    pub const fn is_outdoor(self) -> bool {
        matches!(
            self,
            Self::AshenSanctuary
                | Self::WindsweptGraveyard
                | Self::SunkenBasin
                | Self::OssuarySpan
        )
    }

    pub const fn base_ambient(self) -> f32 {
        match self {
            Self::AshenSanctuary => 0.42,
            Self::WindsweptGraveyard => 0.36,
            Self::WeepingCatacombs => 0.05,
            Self::CryptSanctum => 0.04,
            Self::SunkenBasin => 0.34,
            Self::RustCloister => 0.14,
            Self::OssuarySpan => 0.18,
            Self::SepulcherNave => 0.12,
            Self::AltarOfAsh => 0.10,
        }
    }

    pub const fn fog_density(self) -> f32 {
        match self {
            Self::AshenSanctuary => 0.024,
            Self::WindsweptGraveyard => 0.030,
            Self::WeepingCatacombs => 0.068,
            Self::CryptSanctum => 0.075,
            Self::SunkenBasin => 0.032,
            Self::RustCloister => 0.044,
            Self::OssuarySpan => 0.036,
            Self::SepulcherNave => 0.042,
            Self::AltarOfAsh => 0.040,
        }
    }

    pub const fn fog_color(self) -> Rgb {
        match self {
            Self::AshenSanctuary | Self::WindsweptGraveyard => Rgb::new(11, 12, 18),
            Self::WeepingCatacombs | Self::CryptSanctum => Rgb::new(4, 4, 8),
            Self::SunkenBasin => Rgb::new(10, 14, 18),
            Self::RustCloister | Self::OssuarySpan => Rgb::new(14, 10, 10),
            Self::SepulcherNave | Self::AltarOfAsh => Rgb::new(8, 12, 16),
        }
    }

    pub const fn spawn_pos(self) -> Vec3 {
        match self {
            Self::AshenSanctuary => Vec3::new(0.0, 0.0, 0.0),
            Self::WindsweptGraveyard => Vec3::new(0.0, 1.5, 35.0),
            Self::WeepingCatacombs => Vec3::new(12.0, -6.0, 72.0),
            Self::CryptSanctum => Vec3::new(12.0, -9.0, 105.0),
            Self::SunkenBasin => Vec3::new(-28.0, -4.0, 68.0),
            Self::RustCloister => Vec3::new(-32.0, 8.0, 96.0),
            Self::OssuarySpan => Vec3::new(-32.0, 12.0, 130.0),
            Self::SepulcherNave => Vec3::new(-10.0, 3.0, 118.0),
            Self::AltarOfAsh => Vec3::new(-10.0, 5.0, 155.0),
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
    /// Optional shortcut index required for this surface to be active (e.g. lowered drawbridge).
    pub requires_shortcut: Option<usize>,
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
    /// If Some(idx), wall is solid ONLY while shortcut `idx` is still locked.
    pub blocks_while_shortcut_locked: Option<usize>,
    /// If Some(boss_idx), fog gate blocks walk-through until entered/defeated.
    pub fog_gate_boss: Option<usize>,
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
pub struct StaticChunk {
    pub center: Vec3,
    pub radius: f32,
    pub mask: u32,
    pub tris: Vec<Triangle3D>,
}

#[derive(Debug, Clone)]
pub struct BrazierLight {
    pub pos: Vec3,
    pub color: Rgb,
    pub radius: f32,
    pub intensity: f32,
    pub phase: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InteractableKind {
    SpikeTomb(usize),
    ShortcutUnlock(usize),
    ShortcutLockedSide(usize),
    FogGate(usize),
    Pickup(u32),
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
    pub tombs: [SpikeTombPoint; 2],
    pub shortcuts: [ShortcutPoint; 4],
    pub fog_gates: [FogGatePoint; 3],
    pub pickups: Vec<WorldPickup>,
    pub braziers: Vec<BrazierLight>,
    pub chunks: Vec<StaticChunk>,
    pub static_rt_tris: Vec<RtSourceTri>,
    /// Animated shortcut state (0.0 = closed/raised, 1.0 = open/lowered).
    pub shortcut_anim: [f32; 4],
    /// Animated Spike Tomb lid closure (0.0 = wide open, 1.0 = slammed shut).
    pub tomb_lid_close: [f32; 2],
    /// Pillars for line-of-sight / bolt occlusion landmarks.
    pub pillars: Vec<(ZoneId, Vec3, f32)>,
}

struct WorldBuilder {
    surfaces: Vec<WalkSurface>,
    walls: Vec<WallAabb>,
    braziers: Vec<BrazierLight>,
    chunks: Vec<StaticChunk>,
    static_rt_tris: Vec<RtSourceTri>,
    pillars: Vec<(ZoneId, Vec3, f32)>,
}

impl WorldBuilder {
    fn new() -> Self {
        Self {
            surfaces: Vec::new(),
            walls: Vec::new(),
            braziers: Vec::new(),
            chunks: Vec::new(),
            static_rt_tris: Vec::new(),
            pillars: Vec::new(),
        }
    }

    fn push_chunk(&mut self, tris: Vec<Triangle3D>, mask: u32) {
        if tris.is_empty() {
            return;
        }
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for t in &tris {
            for v in t.v {
                bmin = bmin.min(v);
                bmax = bmax.max(v);
            }
            self.static_rt_tris.push(RtSourceTri { tri: *t, mask });
        }
        let center = (bmin + bmax) * 0.5;
        let radius = compute_bounding_radius(&tris).max(1.0);
        self.chunks.push(StaticChunk {
            center,
            radius,
            mask,
            tris,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn add_floor_slab(
        &mut self,
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        y: f32,
        color: Rgb,
        mat: u8,
        zone: ZoneId,
        req_sc: Option<usize>,
        mask: u32,
    ) {
        let mut surf = WalkSurface::flat(min_x, max_x, min_z, max_z, y, zone);
        surf.requires_shortcut = req_sc;
        self.surfaces.push(surf);
        let w = (max_x - min_x).max(0.5);
        let d = (max_z - min_z).max(0.5);
        let mut tris = build_wall_block(w, 0.5, d, color, mat);
        transform_mesh(
            &mut tris,
            Mat4::from_translation(Vec3::new((min_x + max_x) * 0.5, y - 0.5, (min_z + max_z) * 0.5)),
        );
        self.push_chunk(tris, mask);
    }

    #[allow(clippy::too_many_arguments)]
    fn add_wall(
        &mut self,
        cx: f32,
        base_y: f32,
        cz: f32,
        w: f32,
        h: f32,
        d: f32,
        color: Rgb,
        mat: u8,
        sc_lock: Option<usize>,
        mask: u32,
    ) {
        self.walls.push(WallAabb {
            min: Vec3::new(cx - w * 0.5, base_y, cz - d * 0.5),
            max: Vec3::new(cx + w * 0.5, base_y + h, cz + d * 0.5),
            blocks_while_shortcut_locked: sc_lock,
            fog_gate_boss: None,
        });
        let mut tris = build_wall_block(w, h, d, color, mat);
        transform_mesh(&mut tris, Mat4::from_translation(Vec3::new(cx, base_y, cz)));
        self.push_chunk(tris, mask);
    }

    fn add_pillar_prop(&mut self, zone: ZoneId, pos: Vec3, radius: f32, height: f32, color: Rgb) {
        self.pillars.push((zone, pos, radius));
        self.walls.push(WallAabb {
            min: Vec3::new(pos.x - radius, pos.y, pos.z - radius),
            max: Vec3::new(pos.x + radius, pos.y + height, pos.z + radius),
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
        });
        let mut tris = build_pillar(radius, height, color);
        transform_mesh(&mut tris, Mat4::from_translation(pos));
        self.push_chunk(tris, MASK_STATIC);
    }

    fn add_brazier_prop(&mut self, pos: Vec3, color: Rgb, radius: f32, intensity: f32, phase: f32) {
        let mut tris = build_brazier(true);
        transform_mesh(&mut tris, Mat4::from_translation(pos));
        self.push_chunk(tris, MASK_STATIC);
        self.braziers.push(BrazierLight {
            pos: pos + Vec3::new(0.0, 1.35, 0.0),
            color,
            radius,
            intensity,
            phase,
        });
    }

    fn add_arch_prop(&mut self, pos: Vec3, yaw: f32, w: f32, h: f32, d: f32, color: Rgb) {
        let mut tris = build_gothic_arch(w, h, d, color);
        transform_mesh(
            &mut tris,
            Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
        );
        self.push_chunk(tris, MASK_STATIC);
    }

    #[allow(clippy::too_many_arguments)]
    fn add_ramp_z(
        &mut self,
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        y_min: f32,
        y_max: f32,
        zone: ZoneId,
        color: Rgb,
    ) {
        self.surfaces
            .push(WalkSurface::ramp_z(min_x, max_x, min_z, max_z, y_min, y_max, zone));
        let w = (max_x - min_x).max(1.0);
        let d = (max_z - min_z).max(1.0);
        let h = (y_max - y_min).abs().max(0.4);
        let steps = ((h * 3.0).round() as usize).clamp(4, 24);
        let mut tris = build_staircase(w, h, d, steps, color);
        let cx = (min_x + max_x) * 0.5;
        if y_max >= y_min {
            transform_mesh(&mut tris, Mat4::from_translation(Vec3::new(cx, y_min, min_z)));
        } else {
            transform_mesh(
                &mut tris,
                Mat4::from_translation(Vec3::new(cx, y_max, max_z))
                    * Mat4::from_rotation_y(std::f32::consts::PI),
            );
        }
        self.push_chunk(tris, MASK_STATIC);
    }

    #[allow(clippy::too_many_arguments)]
    fn add_ramp_x(
        &mut self,
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        y_min_x: f32,
        y_max_x: f32,
        zone: ZoneId,
        color: Rgb,
    ) {
        self.surfaces
            .push(WalkSurface::ramp_x(min_x, max_x, min_z, max_z, y_min_x, y_max_x, zone));
        let d = (max_x - min_x).max(1.0);
        let w = (max_z - min_z).max(1.0);
        let h = (y_max_x - y_min_x).abs().max(0.4);
        let steps = ((h * 3.0).round() as usize).clamp(4, 24);
        let mut tris = build_staircase(w, h, d, steps, color);
        let cz = (min_z + max_z) * 0.5;
        if y_max_x >= y_min_x {
            transform_mesh(
                &mut tris,
                Mat4::from_translation(Vec3::new(min_x, y_min_x, cz))
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
            );
        } else {
            transform_mesh(
                &mut tris,
                Mat4::from_translation(Vec3::new(max_x, y_max_x, cz))
                    * Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            );
        }
        self.push_chunk(tris, MASK_STATIC);
    }
}

impl World3D {
    pub fn build() -> Self {
        let mut b = WorldBuilder::new();

        // ====================================================================
        // 1. OPEN AREA #1: ASHEN SANCTUARY (Central Hub, Y = 0.0)
        // ====================================================================
        b.add_floor_slab(-15.0, 15.0, -14.0, 16.0, 0.0, Rgb::STONE, MAT_STONE, ZoneId::AshenSanctuary, None, MASK_STATIC);
        b.add_floor_slab(-4.5, 4.5, -2.0, 8.5, 0.03, Rgb::new(72, 78, 92), MAT_WET_STONE, ZoneId::AshenSanctuary, None, MASK_STATIC);

        b.add_wall(0.0, 0.0, -14.2, 30.0, 1.8, 0.9, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(-15.2, 0.0, 1.0, 0.9, 1.8, 30.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(15.2, 0.0, -6.5, 0.9, 2.2, 15.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(15.2, 0.0, 11.5, 0.9, 2.2, 9.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(-10.5, 0.0, 16.0, 9.5, 2.4, 0.9, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(10.5, 0.0, 16.0, 9.5, 2.4, 0.9, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);

        b.add_arch_prop(Vec3::new(0.0, 0.0, 15.8), 0.0, 8.5, 6.2, 1.4, Rgb::STONE);
        b.add_pillar_prop(ZoneId::AshenSanctuary, Vec3::new(-8.0, 0.0, -6.0), 0.65, 5.2, Rgb::STONE);
        b.add_pillar_prop(ZoneId::AshenSanctuary, Vec3::new(8.0, 0.0, -6.0), 0.65, 5.2, Rgb::STONE);
        b.add_pillar_prop(ZoneId::AshenSanctuary, Vec3::new(-8.0, 0.0, 8.0), 0.65, 5.2, Rgb::STONE);
        b.add_pillar_prop(ZoneId::AshenSanctuary, Vec3::new(8.0, 0.0, 8.0), 0.65, 5.2, Rgb::STONE);
        b.add_brazier_prop(Vec3::new(-3.2, 0.0, 2.0), Rgb::EMBER, 15.0, 2.2, 0.0);
        b.add_brazier_prop(Vec3::new(3.2, 0.0, 2.0), Rgb::EMBER, 15.0, 2.2, 1.7);
        b.add_brazier_prop(Vec3::new(-4.5, 0.0, 14.2), Rgb::EMBER, 13.0, 1.8, 3.1);
        b.add_brazier_prop(Vec3::new(4.5, 0.0, 14.2), Rgb::EMBER, 13.0, 1.8, 4.4);

        {
            let mut base = build_spike_tomb_base();
            transform_mesh(
                &mut base,
                Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0))
                    * Mat4::from_rotation_y(std::f32::consts::PI),
            );
            b.push_chunk(base, MASK_STATIC);
        }

        // ====================================================================
        // 2. OPEN AREA #2: WINDSWEPT GRAVEYARD (Y = 0.0 -> 1.5, Z = 16..56)
        // ====================================================================
        b.add_ramp_z(-5.5, 5.5, 16.0, 22.0, 0.0, 1.5, ZoneId::WindsweptGraveyard, Rgb::STONE);
        b.add_floor_slab(-15.0, 15.0, 22.0, 56.0, 1.5, Rgb::new(68, 72, 78), MAT_STONE, ZoneId::WindsweptGraveyard, None, MASK_STATIC);
        b.add_wall(-15.2, 1.5, 30.0, 0.9, 1.6, 16.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(15.2, 1.5, 39.0, 0.9, 1.6, 34.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(-8.0, 1.5, 56.2, 14.0, 1.8, 0.9, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);

        for (i, &(gx, gz, yaw)) in [
            (-9.0f32, 27.0f32, 0.2f32),
            (-6.0, 32.0, -0.3),
            (7.5, 29.0, 0.4),
            (10.0, 36.0, -0.15),
            (-10.5, 43.0, 0.25),
            (4.5, 44.0, -0.4),
            (-3.0, 49.0, 0.1),
        ]
        .iter()
        .enumerate()
        {
            let mut g = build_gravestone((i % 3) as u8, 1.15);
            transform_mesh(
                &mut g,
                Mat4::from_translation(Vec3::new(gx, 1.5, gz)) * Mat4::from_rotation_y(yaw),
            );
            b.push_chunk(g, MASK_STATIC);
        }
        for &(tx, tz, sc) in &[(-11.5f32, 25.0f32, 1.25f32), (11.5, 48.0, 1.35)] {
            let mut tree = build_dead_tree(sc);
            transform_mesh(&mut tree, Mat4::from_translation(Vec3::new(tx, 1.5, tz)));
            b.push_chunk(tree, MASK_STATIC);
        }
        b.add_pillar_prop(ZoneId::WindsweptGraveyard, Vec3::new(2.0, 1.5, 41.0), 0.75, 4.2, Rgb::STONE);
        b.add_brazier_prop(Vec3::new(-4.0, 1.5, 34.0), Rgb::EMBER, 13.0, 1.7, 0.9);

        b.add_ramp_z(6.0, 15.0, 56.0, 66.0, 1.5, -6.0, ZoneId::WeepingCatacombs, Rgb::DARK_STONE);
        b.add_ramp_x(-24.0, -14.5, 44.0, 54.0, -4.0, 1.5, ZoneId::SunkenBasin, Rgb::STONE);

        // ====================================================================
        // 3. DUNGEON #1: WEEPING CATACOMBS (Pitch-Dark, Y = -6.0, Z = 66..96)
        // ====================================================================
        b.add_floor_slab(2.0, 24.0, 66.0, 96.0, -6.0, Rgb::DARK_STONE, MAT_WET_STONE, ZoneId::WeepingCatacombs, None, MASK_STATIC);
        {
            let mut ceil = build_wall_block(24.0, 0.8, 32.0, Rgb::new(36, 38, 46), MAT_STONE);
            transform_mesh(&mut ceil, Mat4::from_translation(Vec3::new(13.0, -0.4, 81.0)));
            b.push_chunk(ceil, MASK_STATIC);
        }
        b.add_wall(24.2, -6.0, 81.0, 1.0, 6.0, 31.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(1.8, -6.0, 85.0, 1.0, 6.0, 22.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(5.5, -6.0, 96.0, 7.5, 6.0, 1.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(20.5, -6.0, 96.0, 7.5, 6.0, 1.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);

        for &(px, pz) in &[
            (7.5f32, 74.0f32),
            (17.5, 74.0),
            (7.5, 84.0),
            (17.5, 84.0),
            (12.5, 90.0),
        ] {
            b.add_pillar_prop(ZoneId::WeepingCatacombs, Vec3::new(px, -6.0, pz), 0.7, 5.6, Rgb::DARK_STONE);
        }
        b.add_brazier_prop(Vec3::new(12.0, -6.0, 69.0), Rgb::new(190, 96, 42), 7.5, 0.9, 2.3);

        b.add_ramp_z(16.0, 22.0, 6.0, 66.0, 0.0, -6.0, ZoneId::WeepingCatacombs, Rgb::DARK_STONE);
        b.add_wall(15.2, 0.0, 4.0, 0.8, 3.6, 4.0, Rgb::IRON, MAT_METAL, Some(0), MASK_SHORTCUT_LOCKED_0);

        b.add_ramp_x(-14.0, 2.5, 66.0, 74.0, -4.0, -6.0, ZoneId::WeepingCatacombs, Rgb::DARK_STONE);
        b.add_wall(1.8, -6.0, 70.0, 0.8, 4.0, 6.5, Rgb::IRON, MAT_METAL, Some(1), MASK_SHORTCUT_LOCKED_1);

        // ====================================================================
        // 4. BOSS ARENA #1: CRYPT SANCTUM -- SYRITH (Pitch-Dark, Y = -9.0, Z = 96..126)
        // ====================================================================
        b.add_ramp_z(9.0, 16.0, 96.0, 102.0, -6.0, -9.0, ZoneId::CryptSanctum, Rgb::DARK_STONE);
        b.add_floor_slab(0.0, 26.0, 102.0, 126.0, -9.0, Rgb::new(42, 44, 56), MAT_WET_STONE, ZoneId::CryptSanctum, None, MASK_STATIC);
        {
            let mut ceil = build_wall_block(27.0, 0.8, 26.0, Rgb::new(26, 26, 36), MAT_STONE);
            transform_mesh(&mut ceil, Mat4::from_translation(Vec3::new(13.0, -1.6, 114.0)));
            b.push_chunk(ceil, MASK_STATIC);
        }
        b.add_wall(-0.2, -9.0, 114.0, 1.0, 7.6, 25.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(26.2, -9.0, 114.0, 1.0, 7.6, 25.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(13.0, -9.0, 126.2, 27.0, 7.6, 1.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        for &(px, pz) in &[
            (6.0f32, 108.0f32),
            (19.0, 108.0),
            (6.0, 119.0),
            (19.0, 119.0),
        ] {
            b.add_pillar_prop(ZoneId::CryptSanctum, Vec3::new(px, -9.0, pz), 0.75, 7.2, Rgb::DARK_STONE);
        }
        {
            let mut fg = build_fog_gate(6.8, 4.6);
            transform_mesh(&mut fg, Mat4::from_translation(Vec3::new(12.5, -6.0, 96.0)));
            b.push_chunk(fg, MASK_FOG_GATE_0);
            b.walls.push(WallAabb {
                min: Vec3::new(8.5, -9.5, 95.6),
                max: Vec3::new(16.5, -1.0, 96.4),
                blocks_while_shortcut_locked: None,
                fog_gate_boss: Some(0),
            });
        }

        // ====================================================================
        // 5. OPEN AREA #3: SUNKEN BASIN (Mid-World Hub, Spike Tomb #2, Y = -4.0)
        // ====================================================================
        b.add_floor_slab(-42.0, -14.0, 50.0, 82.0, -4.0, Rgb::new(66, 76, 86), MAT_WET_STONE, ZoneId::SunkenBasin, None, MASK_STATIC);
        b.add_wall(-42.2, -4.0, 66.0, 1.0, 2.2, 32.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(-28.0, -4.0, 49.8, 28.0, 2.2, 1.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_arch_prop(Vec3::new(-28.0, -4.0, 81.5), 0.0, 9.0, 6.8, 1.5, Rgb::STONE);
        b.add_pillar_prop(ZoneId::SunkenBasin, Vec3::new(-35.0, -4.0, 60.0), 0.75, 6.0, Rgb::STONE);
        b.add_pillar_prop(ZoneId::SunkenBasin, Vec3::new(-21.0, -4.0, 60.0), 0.75, 6.0, Rgb::STONE);
        b.add_brazier_prop(Vec3::new(-31.5, -4.0, 66.0), Rgb::EMBER, 15.0, 2.1, 0.5);
        b.add_brazier_prop(Vec3::new(-24.5, -4.0, 66.0), Rgb::EMBER, 15.0, 2.1, 2.4);

        {
            let mut base = build_spike_tomb_base();
            transform_mesh(
                &mut base,
                Mat4::from_translation(Vec3::new(-28.0, -4.0, 66.0)),
            );
            b.push_chunk(base, MASK_STATIC);
        }

        // ====================================================================
        // 6. DUNGEON #2: RUST CLOISTER & BELFRY (Y = +8.0, Z = 88..118)
        // ====================================================================
        b.add_ramp_z(-36.0, -28.0, 81.5, 92.0, -4.0, 8.0, ZoneId::RustCloister, Rgb::RUST);
        b.add_floor_slab(-44.0, -20.0, 92.0, 118.0, 8.0, Rgb::new(82, 68, 64), MAT_STONE, ZoneId::RustCloister, None, MASK_STATIC);
        b.add_floor_slab(-38.0, -26.0, 98.0, 112.0, 8.03, Rgb::new(78, 72, 74), MAT_WET_STONE, ZoneId::RustCloister, None, MASK_STATIC);
        b.add_wall(-44.2, 8.0, 105.0, 1.0, 5.2, 26.0, Rgb::RUST, MAT_STONE, None, MASK_STATIC);
        b.add_wall(-19.8, 8.0, 108.0, 1.0, 5.2, 20.0, Rgb::RUST, MAT_STONE, None, MASK_STATIC);
        for &(px, pz) in &[
            (-38.0f32, 98.0f32),
            (-26.0, 98.0),
            (-38.0, 108.0),
            (-26.0, 108.0),
        ] {
            b.add_pillar_prop(ZoneId::RustCloister, Vec3::new(px, 8.0, pz), 0.7, 6.2, Rgb::RUST);
        }
        b.add_arch_prop(Vec3::new(-32.0, 8.0, 104.0), 0.0, 11.0, 7.0, 1.4, Rgb::RUST);
        b.add_brazier_prop(Vec3::new(-36.0, 8.0, 94.0), Rgb::EMBER, 14.0, 2.0, 1.1);
        b.add_brazier_prop(Vec3::new(-28.0, 8.0, 114.0), Rgb::EMBER, 14.0, 2.0, 3.8);

        {
            let mut bridge_surf = WalkSurface::ramp_z(-22.0, -14.0, 40.0, 94.0, 1.5, 8.0, ZoneId::RustCloister);
            bridge_surf.requires_shortcut = Some(2);
            b.surfaces.push(bridge_surf);
            let mut lowered = build_drawbridge(6.5, 16.0, 1.0);
            transform_mesh(
                &mut lowered,
                Mat4::from_translation(Vec3::new(-18.0, 8.0, 92.0))
                    * Mat4::from_rotation_y(std::f32::consts::PI),
            );
            b.push_chunk(lowered, MASK_SHORTCUT_OPEN_2);

            let mut raised = build_drawbridge(6.5, 10.0, 0.0);
            transform_mesh(
                &mut raised,
                Mat4::from_translation(Vec3::new(-18.0, 8.0, 92.0))
                    * Mat4::from_rotation_y(std::f32::consts::PI),
            );
            b.push_chunk(raised, MASK_SHORTCUT_LOCKED_2);
            b.walls.push(WallAabb {
                min: Vec3::new(-22.0, 7.5, 91.5),
                max: Vec3::new(-14.0, 14.0, 92.8),
                blocks_while_shortcut_locked: Some(2),
                fog_gate_boss: None,
            });
        }

        // ====================================================================
        // 7. BOSS ARENA #2: OSSUARY SPAN -- MALAKOR (Elevated Iron Bridge, Y = +12.0)
        // ====================================================================
        b.add_ramp_z(-36.5, -27.5, 118.0, 124.0, 8.0, 12.0, ZoneId::OssuarySpan, Rgb::IRON);
        b.add_floor_slab(-39.0, -25.0, 124.0, 152.0, 12.0, Rgb::IRON, MAT_METAL, ZoneId::OssuarySpan, None, MASK_STATIC);
        b.add_wall(-39.3, 12.0, 138.0, 0.7, 1.7, 28.0, Rgb::IRON, MAT_METAL, None, MASK_STATIC);
        b.add_wall(-24.7, 12.0, 138.0, 0.7, 1.7, 28.0, Rgb::IRON, MAT_METAL, None, MASK_STATIC);
        b.add_wall(-32.0, 12.0, 152.3, 15.0, 3.0, 0.9, Rgb::IRON, MAT_METAL, None, MASK_STATIC);
        b.add_arch_prop(Vec3::new(-32.0, 12.0, 132.0), 0.0, 13.0, 8.0, 1.2, Rgb::IRON);
        b.add_arch_prop(Vec3::new(-32.0, 12.0, 144.0), 0.0, 13.0, 8.0, 1.2, Rgb::IRON);
        b.add_brazier_prop(Vec3::new(-37.2, 12.0, 128.0), Rgb::EMBER, 16.0, 2.3, 0.3);
        b.add_brazier_prop(Vec3::new(-26.8, 12.0, 128.0), Rgb::EMBER, 16.0, 2.3, 1.9);
        b.add_brazier_prop(Vec3::new(-37.2, 12.0, 146.0), Rgb::EMBER, 16.0, 2.3, 3.3);
        b.add_brazier_prop(Vec3::new(-26.8, 12.0, 146.0), Rgb::EMBER, 16.0, 2.3, 4.9);
        {
            let mut fg = build_fog_gate(8.5, 5.2);
            transform_mesh(&mut fg, Mat4::from_translation(Vec3::new(-32.0, 8.0, 118.0)));
            b.push_chunk(fg, MASK_FOG_GATE_1);
            b.walls.push(WallAabb {
                min: Vec3::new(-37.0, 7.5, 117.6),
                max: Vec3::new(-27.0, 14.0, 118.4),
                blocks_while_shortcut_locked: None,
                fog_gate_boss: Some(1),
            });
        }

        // ====================================================================
        // 8. DUNGEON #3: SEPULCHER NAVE (Cathedral Hall, Y = +3.0, Z = 104..140)
        // ====================================================================
        b.add_ramp_z(-15.0, -5.0, 78.0, 104.0, -4.0, 3.0, ZoneId::SepulcherNave, Rgb::STONE);
        b.add_floor_slab(-22.0, 2.0, 104.0, 140.0, 3.0, Rgb::new(80, 88, 102), MAT_ICE, ZoneId::SepulcherNave, None, MASK_STATIC);
        b.add_wall(-22.2, 3.0, 122.0, 1.0, 8.5, 36.0, Rgb::STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(2.2, 3.0, 122.0, 1.0, 8.5, 36.0, Rgb::STONE, MAT_STONE, None, MASK_STATIC);
        for &(px, pz) in &[
            (-16.5f32, 112.0f32),
            (-3.5, 112.0),
            (-16.5, 124.0),
            (-3.5, 124.0),
            (-16.5, 134.0),
            (-3.5, 134.0),
        ] {
            b.add_pillar_prop(ZoneId::SepulcherNave, Vec3::new(px, 3.0, pz), 0.85, 8.5, Rgb::STONE);
        }
        b.add_arch_prop(Vec3::new(-10.0, 3.0, 112.0), 0.0, 14.0, 9.0, 1.4, Rgb::STONE);
        b.add_arch_prop(Vec3::new(-10.0, 3.0, 126.0), 0.0, 14.0, 9.0, 1.4, Rgb::STONE);
        b.add_brazier_prop(Vec3::new(-14.5, 3.0, 116.0), Rgb::PALE_FLAME, 15.0, 1.9, 0.7);
        b.add_brazier_prop(Vec3::new(-5.5, 3.0, 116.0), Rgb::PALE_FLAME, 15.0, 1.9, 2.6);
        b.add_brazier_prop(Vec3::new(-14.5, 3.0, 132.0), Rgb::PALE_FLAME, 15.0, 1.9, 4.1);
        b.add_brazier_prop(Vec3::new(-5.5, 3.0, 132.0), Rgb::PALE_FLAME, 15.0, 1.9, 5.2);

        {
            let mut lift = build_cage_lift(2.6, 3.0);
            transform_mesh(&mut lift, Mat4::from_translation(Vec3::new(-4.0, 3.0, 106.5)));
            b.push_chunk(lift, MASK_STATIC);
            b.add_wall(-4.0, 3.0, 105.0, 3.2, 3.4, 0.7, Rgb::IRON, MAT_METAL, Some(3), MASK_SHORTCUT_LOCKED_3);
        }

        // ====================================================================
        // 9. BOSS ARENA #3: ALTAR OF ASH -- VAELOR (Y = +5.0, Z = 140..178)
        // ====================================================================
        b.add_ramp_z(-15.0, -5.0, 140.0, 146.0, 3.0, 5.0, ZoneId::AltarOfAsh, Rgb::STONE);
        b.add_floor_slab(-25.0, 5.0, 146.0, 178.0, 5.0, Rgb::new(72, 76, 88), MAT_WET_STONE, ZoneId::AltarOfAsh, None, MASK_STATIC);
        b.add_wall(-25.2, 5.0, 162.0, 1.0, 9.5, 32.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(5.2, 5.0, 162.0, 1.0, 9.5, 32.0, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_wall(-10.0, 5.0, 178.2, 31.0, 10.0, 1.2, Rgb::DARK_STONE, MAT_STONE, None, MASK_STATIC);
        b.add_arch_prop(Vec3::new(-10.0, 5.0, 156.0), 0.0, 18.0, 10.5, 1.5, Rgb::STONE);
        b.add_arch_prop(Vec3::new(-10.0, 5.0, 170.0), 0.0, 18.0, 10.5, 1.5, Rgb::STONE);
        for &(px, pz) in &[
            (-18.5f32, 154.0f32),
            (-1.5, 154.0),
            (-18.5, 168.0),
            (-1.5, 168.0),
        ] {
            b.add_pillar_prop(ZoneId::AltarOfAsh, Vec3::new(px, 5.0, pz), 0.9, 9.5, Rgb::STONE);
        }
        b.add_brazier_prop(Vec3::new(-16.0, 5.0, 150.0), Rgb::PALE_FLAME, 18.0, 2.4, 0.2);
        b.add_brazier_prop(Vec3::new(-4.0, 5.0, 150.0), Rgb::PALE_FLAME, 18.0, 2.4, 1.8);
        b.add_brazier_prop(Vec3::new(-16.0, 5.0, 172.0), Rgb::EMBER, 18.0, 2.4, 3.0);
        b.add_brazier_prop(Vec3::new(-4.0, 5.0, 172.0), Rgb::EMBER, 18.0, 2.4, 4.6);
        {
            let mut fg = build_fog_gate(9.5, 6.2);
            transform_mesh(&mut fg, Mat4::from_translation(Vec3::new(-10.0, 3.0, 140.0)));
            b.push_chunk(fg, MASK_FOG_GATE_2);
            b.walls.push(WallAabb {
                min: Vec3::new(-15.5, 2.5, 139.6),
                max: Vec3::new(-4.5, 10.0, 140.4),
                blocks_while_shortcut_locked: None,
                fog_gate_boss: Some(2),
            });
        }

        // ====================================================================
        // STRICTLY 2 IRON SPIKE TOMBS IN THE ENTIRE INTERCONNECTED WORLD
        // ====================================================================
        let tombs = [
            SpikeTombPoint {
                index: 0,
                name: "Sanctuary Spike Tomb",
                zone: ZoneId::AshenSanctuary,
                pos: Vec3::new(0.0, 0.0, 2.0),
                yaw: std::f32::consts::PI,
                stand_pos: Vec3::new(0.0, 0.0, 0.0),
            },
            SpikeTombPoint {
                index: 1,
                name: "Sunken Basin Spike Tomb",
                zone: ZoneId::SunkenBasin,
                pos: Vec3::new(-28.0, -4.0, 66.0),
                yaw: 0.0,
                stand_pos: Vec3::new(-28.0, -4.0, 68.5),
            },
        ];

        // ====================================================================
        // 4 PROGRESSIVE DS1-STYLE SHORTCUTS
        // ====================================================================
        let shortcuts = [
            ShortcutPoint {
                index: 0,
                name: "One-Way Iron Door",
                zone: ZoneId::WeepingCatacombs,
                unlock_pos: Vec3::new(18.0, -6.0, 67.5),
                locked_side_pos: Some(Vec3::new(13.8, 0.0, 4.0)),
                locked_side_zone: Some(ZoneId::AshenSanctuary),
                gate_pos: Vec3::new(15.2, 0.0, 4.0),
                gate_yaw: std::f32::consts::FRAC_PI_2,
                unlock_message: "One-Way Iron Door unlocked",
            },
            ShortcutPoint {
                index: 1,
                name: "Portcullis Lever",
                zone: ZoneId::WeepingCatacombs,
                unlock_pos: Vec3::new(3.5, -6.0, 70.0),
                locked_side_pos: None,
                locked_side_zone: None,
                gate_pos: Vec3::new(1.8, -6.0, 70.0),
                gate_yaw: std::f32::consts::FRAC_PI_2,
                unlock_message: "Portcullis Lever pulled",
            },
            ShortcutPoint {
                index: 2,
                name: "Iron Drawbridge",
                zone: ZoneId::RustCloister,
                unlock_pos: Vec3::new(-21.5, 8.0, 93.5),
                locked_side_pos: None,
                locked_side_zone: None,
                gate_pos: Vec3::new(-18.0, 8.0, 92.0),
                gate_yaw: 0.0,
                unlock_message: "Iron Drawbridge lowered",
            },
            ShortcutPoint {
                index: 3,
                name: "Sanctuary Cage Lift",
                zone: ZoneId::SepulcherNave,
                unlock_pos: Vec3::new(-4.0, 3.0, 108.5),
                locked_side_pos: Some(Vec3::new(-10.0, 0.0, 13.5)),
                locked_side_zone: Some(ZoneId::AshenSanctuary),
                gate_pos: Vec3::new(-4.0, 3.0, 105.0),
                gate_yaw: 0.0,
                unlock_message: "Sanctuary Cage Lift activated",
            },
        ];

        let fog_gates = [
            FogGatePoint {
                boss_idx: 0,
                name: "Crypt Sanctum Fog Gate",
                outside_zone: ZoneId::WeepingCatacombs,
                arena_zone: ZoneId::CryptSanctum,
                pos: Vec3::new(12.5, -6.0, 95.0),
                enter_pos: ZoneId::CryptSanctum.spawn_pos(),
            },
            FogGatePoint {
                boss_idx: 1,
                name: "Ossuary Span Fog Gate",
                outside_zone: ZoneId::RustCloister,
                arena_zone: ZoneId::OssuarySpan,
                pos: Vec3::new(-32.0, 8.0, 117.0),
                enter_pos: ZoneId::OssuarySpan.spawn_pos(),
            },
            FogGatePoint {
                boss_idx: 2,
                name: "Altar of Ash Fog Gate",
                outside_zone: ZoneId::SepulcherNave,
                arena_zone: ZoneId::AltarOfAsh,
                pos: Vec3::new(-10.0, 3.0, 139.0),
                enter_pos: ZoneId::AltarOfAsh.spawn_pos(),
            },
        ];

        // ====================================================================
        // WORLD PICKUPS (All 6 weapon categories + Shards + Flashbangs + Resins)
        // ====================================================================
        let pickups = vec![
            WorldPickup {
                id: 1,
                code_name: "Pickup_Graveyard_01",
                label: "Black Iron Shards x2 & Lumen Flashbang",
                zone: ZoneId::WindsweptGraveyard,
                pos: Vec3::new(-6.0, 1.5, 36.0),
                reward: PickupReward::ShardsAndFlashbang {
                    shards: 2,
                    flashbangs: 1,
                },
            },
            WorldPickup {
                id: 2,
                code_name: "Pickup_Sanctuary_Claymore",
                label: "Rusted Claymore",
                zone: ZoneId::AshenSanctuary,
                pos: Vec3::new(-8.5, 0.0, -3.0),
                reward: PickupReward::Weapon(WeaponId::RustedClaymore),
            },
            WorldPickup {
                id: 3,
                code_name: "Pickup_Graveyard_Spear",
                label: "Crypt Spear",
                zone: ZoneId::WindsweptGraveyard,
                pos: Vec3::new(9.5, 1.5, 45.0),
                reward: PickupReward::Weapon(WeaponId::CryptSpear),
            },
            WorldPickup {
                id: 4,
                code_name: "Pickup_Catacombs_Fangs",
                label: "Executioner's Fangs",
                zone: ZoneId::WeepingCatacombs,
                pos: Vec3::new(20.0, -6.0, 82.0),
                reward: PickupReward::Weapon(WeaponId::ExecutionersFangs),
            },
            WorldPickup {
                id: 5,
                code_name: "Pickup_Catacombs_Crossbow",
                label: "Bone Crossbow",
                zone: ZoneId::WeepingCatacombs,
                pos: Vec3::new(5.5, -6.0, 88.0),
                reward: PickupReward::Weapon(WeaponId::BoneCrossbow),
            },
            WorldPickup {
                id: 6,
                code_name: "Pickup_Basin_Maul",
                label: "Ossuary Maul",
                zone: ZoneId::SunkenBasin,
                pos: Vec3::new(-37.0, -4.0, 74.0),
                reward: PickupReward::Weapon(WeaponId::OssuaryMaul),
            },
            WorldPickup {
                id: 7,
                code_name: "Pickup_Cloister_Censer",
                label: "Cursed Censer",
                zone: ZoneId::RustCloister,
                pos: Vec3::new(-23.0, 8.0, 104.0),
                reward: PickupReward::Weapon(WeaponId::CursedCenser),
            },
            WorldPickup {
                id: 8,
                code_name: "Pickup_Cloister_Scythe",
                label: "Penitent's Scythe",
                zone: ZoneId::RustCloister,
                pos: Vec3::new(-40.0, 8.0, 112.0),
                reward: PickupReward::Weapon(WeaponId::PenitentsScythe),
            },
            WorldPickup {
                id: 9,
                code_name: "Pickup_Nave_AshCleaver",
                label: "Ash Cleaver",
                zone: ZoneId::SepulcherNave,
                pos: Vec3::new(-18.0, 3.0, 128.0),
                reward: PickupReward::Weapon(WeaponId::AshCleaver),
            },
            WorldPickup {
                id: 10,
                code_name: "Pickup_Nave_WatchersSword",
                label: "Watcher's Sword",
                zone: ZoneId::SepulcherNave,
                pos: Vec3::new(-2.0, 3.0, 128.0),
                reward: PickupReward::Weapon(WeaponId::WatchersSword),
            },
            WorldPickup {
                id: 11,
                code_name: "Pickup_Basin_Breaker",
                label: "Sepulcher Breaker",
                zone: ZoneId::SunkenBasin,
                pos: Vec3::new(-18.0, -4.0, 56.0),
                reward: PickupReward::Weapon(WeaponId::SepulcherBreaker),
            },
            WorldPickup {
                id: 12,
                code_name: "Pickup_Catacombs_Flashbangs",
                label: "Lumen Flashbang x2",
                zone: ZoneId::WeepingCatacombs,
                pos: Vec3::new(12.5, -6.0, 79.0),
                reward: PickupReward::Item(ItemId::LumenFlashbang, 2),
            },
            // Discoverable Armor Sets across the interconnected world
            WorldPickup {
                id: 13,
                code_name: "Pickup_Graveyard_AshenPlate",
                label: "Ashen Knight Plate",
                zone: ZoneId::WindsweptGraveyard,
                pos: Vec3::new(-9.0, 1.5, 44.0),
                reward: PickupReward::Armor(ArmorId::AshenKnightPlate),
            },
            WorldPickup {
                id: 14,
                code_name: "Pickup_Catacombs_CryptRobes",
                label: "Weeping Crypt Robes",
                zone: ZoneId::WeepingCatacombs,
                pos: Vec3::new(19.5, -6.0, 74.0),
                reward: PickupReward::Armor(ArmorId::WeepingCryptRobes),
            },
            WorldPickup {
                id: 15,
                code_name: "Pickup_Basin_SentinelMail",
                label: "Rusted Sentinel Mail",
                zone: ZoneId::SunkenBasin,
                pos: Vec3::new(-21.0, -4.0, 76.0),
                reward: PickupReward::Armor(ArmorId::RustedSentinelMail),
            },
            WorldPickup {
                id: 16,
                code_name: "Pickup_Cloister_JuggernautArmor",
                label: "Black Iron Juggernaut",
                zone: ZoneId::RustCloister,
                pos: Vec3::new(-39.5, 8.0, 101.0),
                reward: PickupReward::Armor(ArmorId::BlackIronJuggernaut),
            },
            WorldPickup {
                id: 17,
                code_name: "Pickup_Nave_LordRegalia",
                label: "Sepulcher Lord Regalia",
                zone: ZoneId::SepulcherNave,
                pos: Vec3::new(-16.5, 3.0, 118.0),
                reward: PickupReward::Armor(ArmorId::SepulcherLordRegalia),
            },
        ];

        // Add stone loot pedestals for pickups
        for p in &pickups {
            let mut ped = build_loot_pedestal(false);
            transform_mesh(&mut ped, Mat4::from_translation(p.pos));
            b.push_chunk(ped, MASK_STATIC);
        }

        Self {
            surfaces: b.surfaces,
            walls: b.walls,
            tombs,
            shortcuts,
            fog_gates,
            pickups,
            braziers: b.braziers,
            chunks: b.chunks,
            static_rt_tris: b.static_rt_tris,
            shortcut_anim: [0.0; 4],
            tomb_lid_close: [0.0; 2],
            pillars: b.pillars,
        }
    }

    pub fn build_rt_scene(&self) -> RtScene {
        RtScene::build_static(&self.static_rt_tris)
    }

    pub fn compute_rt_mask(unlocked_shortcuts: &[bool; 4], defeated_bosses: &[bool; 3]) -> u32 {
        let mut mask = MASK_STATIC;
        if !unlocked_shortcuts[0] {
            mask |= MASK_SHORTCUT_LOCKED_0;
        }
        if !unlocked_shortcuts[1] {
            mask |= MASK_SHORTCUT_LOCKED_1;
        }
        if unlocked_shortcuts[2] {
            mask |= MASK_SHORTCUT_OPEN_2;
        } else {
            mask |= MASK_SHORTCUT_LOCKED_2;
        }
        if !unlocked_shortcuts[3] {
            mask |= MASK_SHORTCUT_LOCKED_3;
        }
        if !defeated_bosses[0] {
            mask |= MASK_FOG_GATE_0;
        }
        if !defeated_bosses[1] {
            mask |= MASK_FOG_GATE_1;
        }
        if !defeated_bosses[2] {
            mask |= MASK_FOG_GATE_2;
        }
        mask
    }

    pub fn tick_animations(&mut self, dt: f32, unlocked_shortcuts: &[bool; 4]) {
        for i in 0..4 {
            let target = if unlocked_shortcuts[i] { 1.0 } else { 0.0 };
            let diff = target - self.shortcut_anim[i];
            self.shortcut_anim[i] += diff.clamp(-dt * 1.4, dt * 1.4);
        }
    }

    /// Submits frustum-culled static geometry chunks to the software rasterizer.
    pub fn submit_static_to_renderer(&self, renderer: &mut Renderer3D, active_mask: u32) {
        for chunk in &self.chunks {
            if (chunk.mask & active_mask) == 0 {
                continue;
            }
            if renderer.is_sphere_visible(chunk.center, chunk.radius) {
                renderer.submit_triangles(&chunk.tris);
            }
        }
    }

    /// Submits animated dynamic world meshes (Spike Tomb lids, shortcut iron gates, uncollected loot orbs).
    /// Distance-culls distant dynamic meshes before inserting into the RT dynamic BVH.
    pub fn submit_dynamic_world(
        &self,
        renderer: &mut Renderer3D,
        rt_scene: &mut RtScene,
        collected_pickups: &[u32],
        focus_pos: Vec3,
        submit_cpu_raster: bool,
        time: f32,
    ) {
        const RT_DYNAMIC_CULL_DIST_SQ: f32 = 48.0 * 48.0;

        // Animated Spike Tomb lids (slams shut with crimson spikes during ritual)
        for tomb in &self.tombs {
            let visible = renderer.is_sphere_visible(tomb.pos + Vec3::Y, 3.0);
            let in_rt_range = (tomb.pos - focus_pos).length_squared() <= RT_DYNAMIC_CULL_DIST_SQ;
            if !visible && !in_rt_range {
                continue;
            }
            let close_t = self.tomb_lid_close[tomb.index];
            let lid = build_spike_tomb_lid(close_t);
            let mat = Mat4::from_translation(tomb.pos) * Mat4::from_rotation_y(tomb.yaw);
            if submit_cpu_raster && visible {
                renderer.submit_triangles_transformed(&lid, mat, None, 0.0);
            }
            if in_rt_range {
                rt_scene.push_dynamic_triangles(&lid, mat, None, 0.0);
            }
        }

        // Animated Iron Gates for shortcuts 0 and 1
        for idx in [0usize, 1usize] {
            let sc = &self.shortcuts[idx];
            let visible = renderer.is_sphere_visible(sc.gate_pos + Vec3::new(0.0, 1.8, 0.0), 3.5);
            let in_rt_range = (sc.gate_pos - focus_pos).length_squared() <= RT_DYNAMIC_CULL_DIST_SQ;
            if !visible && !in_rt_range {
                continue;
            }
            let gate = build_iron_gate(3.6, 3.8, self.shortcut_anim[idx]);
            let mat = Mat4::from_translation(sc.gate_pos) * Mat4::from_rotation_y(sc.gate_yaw);
            if submit_cpu_raster && visible {
                renderer.submit_triangles_transformed(&gate, mat, None, 0.0);
            }
            if in_rt_range {
                rt_scene.push_dynamic_triangles(&gate, mat, None, 0.0);
            }
        }

        // Glowing orbs above uncollected loot pickups
        let bob = (time * 2.5).sin() * 0.14;
        for pickup in &self.pickups {
            if collected_pickups.contains(&pickup.id) {
                continue;
            }
            let visible = renderer.is_sphere_visible(pickup.pos + Vec3::Y, 2.0);
            let in_rt_range = (pickup.pos - focus_pos).length_squared() <= RT_DYNAMIC_CULL_DIST_SQ;
            if !visible && !in_rt_range {
                continue;
            }
            let orb = build_loot_pedestal(true);
            let mat = Mat4::from_translation(pickup.pos + Vec3::new(0.0, bob * 0.25, 0.0));
            if submit_cpu_raster && visible {
                renderer.submit_triangles_transformed(&orb, mat, None, 0.2);
            }
            if in_rt_range {
                rt_scene.push_dynamic_triangles(&orb, mat, None, 0.2);
            }
        }
    }

    pub fn collect_lights(&self, time: f32, out: &mut Vec<PointLight>) {
        // Quantize firelight flicker to ~15 Hz so torchlight feels organic without
        // invalidating TerminalBuffer cell diffs every high-FPS frame.
        let q_time = (time * 15.0).floor() * (1.0 / 15.0);
        for b in &self.braziers {
            let flicker = 0.89 + 0.10 * (q_time * 6.5 + b.phase).sin()
                + 0.05 * (q_time * 13.3 + b.phase * 1.7).cos();
            out.push(PointLight::new(
                b.pos,
                b.color,
                b.radius,
                b.intensity * flicker,
            ));
        }
        // Subtle crimson-ember ritual glow inside both Iron Spike Tombs
        for tomb in &self.tombs {
            let pulse = 0.86 + 0.14 * (q_time * 3.1 + tomb.index as f32).sin();
            out.push(PointLight::new(
                tomb.pos + Vec3::new(0.0, 1.3, 0.0),
                Rgb::BLOOD.lerp(Rgb::EMBER, 0.45),
                9.5,
                1.35 * pulse,
            ));
        }
    }

    /// Queries walkable ground height and zone at `(x, z)` nearest to `cur_y`.
    pub fn sample_ground(
        &self,
        x: f32,
        cur_y: f32,
        z: f32,
        unlocked_shortcuts: &[bool; 4],
    ) -> Option<(f32, ZoneId)> {
        let mut best: Option<(f32, f32, ZoneId)> = None;
        for s in &self.surfaces {
            if let Some(sc) = s.requires_shortcut {
                if !unlocked_shortcuts[sc] {
                    continue;
                }
            }
            if let Some(y) = s.height_at(x, z) {
                let dy = (y - cur_y).abs();
                if dy <= 2.2 {
                    if best.map_or(true, |(best_dy, _, _)| dy < best_dy) {
                        best = Some((dy, y, s.zone));
                    }
                }
            }
        }
        best.map(|(_, y, z_id)| (y, z_id))
    }

    /// Moves a cylindrical actor `(pos, radius)` smoothly with wall sliding and ledge clamping.
    pub fn move_actor(
        &self,
        pos: Vec3,
        delta_xz: Vec3,
        radius: f32,
        unlocked_shortcuts: &[bool; 4],
        defeated_bosses: &[bool; 3],
    ) -> (Vec3, ZoneId, bool) {
        let mut next = Vec3::new(pos.x + delta_xz.x, pos.y, pos.z + delta_xz.z);
        let mut hit_wall = false;

        // Horizontal circle-vs-AABB resolution against active walls
        for w in &self.walls {
            if let Some(sc) = w.blocks_while_shortcut_locked {
                if unlocked_shortcuts[sc] {
                    continue;
                }
            }
            if let Some(bidx) = w.fog_gate_boss {
                if defeated_bosses[bidx] {
                    continue;
                }
            }
            if next.y + 1.75 < w.min.y || next.y + 0.25 > w.max.y {
                continue;
            }
            let cx = next.x.clamp(w.min.x, w.max.x);
            let cz = next.z.clamp(w.min.z, w.max.z);
            let dx = next.x - cx;
            let dz = next.z - cz;
            let dist_sq = dx * dx + dz * dz;
            if dist_sq < radius * radius {
                hit_wall = true;
                if dist_sq > 1e-6 {
                    let dist = dist_sq.sqrt();
                    let push = radius - dist;
                    next.x += (dx / dist) * push;
                    next.z += (dz / dist) * push;
                } else {
                    // Center inside AABB: push out along shallowest axis
                    let px = (next.x - w.min.x).min(w.max.x - next.x);
                    let pz = (next.z - w.min.z).min(w.max.z - next.z);
                    if px < pz {
                        next.x = if next.x < (w.min.x + w.max.x) * 0.5 {
                            w.min.x - radius
                        } else {
                            w.max.x + radius
                        };
                    } else {
                        next.z = if next.z < (w.min.z + w.max.z) * 0.5 {
                            w.min.z - radius
                        } else {
                            w.max.z + radius
                        };
                    }
                }
            }
        }

        // Verify walkable surface support (prevents falling out of bounds off ledges)
        if let Some((ground_y, zone)) = self.sample_ground(next.x, pos.y, next.z, unlocked_shortcuts) {
            next.y = ground_y;
            return (next, zone, hit_wall);
        }

        // Slide along X only or Z only along cliff/bridge edges
        if let Some((gy, zone)) = self.sample_ground(next.x, pos.y, pos.z, unlocked_shortcuts) {
            return (Vec3::new(next.x, gy, pos.z), zone, true);
        }
        if let Some((gy, zone)) = self.sample_ground(pos.x, pos.y, next.z, unlocked_shortcuts) {
            return (Vec3::new(pos.x, gy, next.z), zone, true);
        }

        let cur_zone = self.zone_at(pos, unlocked_shortcuts);
        (pos, cur_zone, true)
    }

    pub fn zone_at(&self, pos: Vec3, unlocked_shortcuts: &[bool; 4]) -> ZoneId {
        if let Some((_, z)) = self.sample_ground(pos.x, pos.y, pos.z, unlocked_shortcuts) {
            return z;
        }
        // Nearest zone fallback
        ZoneId::ALL
            .into_iter()
            .min_by(|a, b| {
                let da = a.spawn_pos().distance_squared(pos);
                let db = b.spawn_pos().distance_squared(pos);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(ZoneId::AshenSanctuary)
    }

    /// Raycasts against solid active wall AABBs for camera spring-arm anti-clipping and projectile occlusion.
    pub fn raycast_walls(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        unlocked_shortcuts: &[bool; 4],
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
                if unlocked_shortcuts[sc] {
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

    /// DS1 interconnected zone adjacency graph (dynamically adds edges as shortcuts unlock).
    pub fn zone_neighbors(zone: ZoneId, unlocked_shortcuts: &[bool; 4]) -> Vec<ZoneId> {
        let mut n = match zone {
            ZoneId::AshenSanctuary => vec![ZoneId::WindsweptGraveyard],
            ZoneId::WindsweptGraveyard => vec![
                ZoneId::AshenSanctuary,
                ZoneId::WeepingCatacombs,
                ZoneId::SunkenBasin,
            ],
            ZoneId::WeepingCatacombs => vec![ZoneId::WindsweptGraveyard, ZoneId::CryptSanctum],
            ZoneId::CryptSanctum => vec![ZoneId::WeepingCatacombs],
            ZoneId::SunkenBasin => vec![
                ZoneId::WindsweptGraveyard,
                ZoneId::RustCloister,
                ZoneId::SepulcherNave,
            ],
            ZoneId::RustCloister => vec![ZoneId::SunkenBasin, ZoneId::OssuarySpan],
            ZoneId::OssuarySpan => vec![ZoneId::RustCloister],
            ZoneId::SepulcherNave => vec![ZoneId::SunkenBasin, ZoneId::AltarOfAsh],
            ZoneId::AltarOfAsh => vec![ZoneId::SepulcherNave],
        };

        if unlocked_shortcuts[0] {
            if zone == ZoneId::AshenSanctuary {
                n.push(ZoneId::WeepingCatacombs);
            } else if zone == ZoneId::WeepingCatacombs {
                n.push(ZoneId::AshenSanctuary);
            }
        }
        if unlocked_shortcuts[1] {
            if zone == ZoneId::WeepingCatacombs {
                n.push(ZoneId::SunkenBasin);
            } else if zone == ZoneId::SunkenBasin {
                n.push(ZoneId::WeepingCatacombs);
            }
        }
        if unlocked_shortcuts[2] {
            if zone == ZoneId::RustCloister {
                n.push(ZoneId::WindsweptGraveyard);
            } else if zone == ZoneId::WindsweptGraveyard {
                n.push(ZoneId::RustCloister);
            }
        }
        if unlocked_shortcuts[3] {
            if zone == ZoneId::SepulcherNave {
                n.push(ZoneId::AshenSanctuary);
            } else if zone == ZoneId::AshenSanctuary {
                n.push(ZoneId::SepulcherNave);
            }
        }
        n
    }

    /// Shortest path across the seamless world graph respecting unlocked shortcuts.
    pub fn shortest_zone_path(
        from: ZoneId,
        to: ZoneId,
        unlocked_shortcuts: &[bool; 4],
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

    /// Finds the closest valid interactable near `player_pos`.
    pub fn find_nearest_interactable(
        &self,
        player_pos: Vec3,
        unlocked_shortcuts: &[bool; 4],
        defeated_bosses: &[bool; 3],
        collected_pickups: &[u32],
        bloodstain_pos: Option<Vec3>,
    ) -> Option<InteractablePrompt> {
        let mut best: Option<InteractablePrompt> = None;
        let max_range = 3.6f32;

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

        // 1. Iron Spike Tombs
        for tomb in &self.tombs {
            consider(
                InteractableKind::SpikeTomb(tomb.index),
                format!("Enter {}", tomb.name),
                tomb.pos,
            );
        }

        // 2. Bloodstain
        if let Some(bs_pos) = bloodstain_pos {
            consider(
                InteractableKind::Bloodstain,
                "Recover Bloodstain".to_string(),
                bs_pos,
            );
        }

        // 3. Shortcuts (unlock side or locked hub side)
        for sc in &self.shortcuts {
            if !unlocked_shortcuts[sc.index] {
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
            }
        }

        // 4. Boss Fog Gates (always traversable via Interact even after boss defeat)
        for fg in &self.fog_gates {
            let label = if defeated_bosses[fg.boss_idx] {
                format!("Enter {}", fg.arena_zone.display_name())
            } else {
                format!("Traverse {}", fg.name)
            };
            consider(InteractableKind::FogGate(fg.boss_idx), label, fg.pos);
        }

        // 5. Pickups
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
    fn world_has_strictly_two_tombs_four_shortcuts_and_all_zones_connected() {
        let world = World3D::build();
        assert_eq!(world.tombs.len(), 2);
        assert_eq!(world.shortcuts.len(), 4);
        assert_eq!(world.fog_gates.len(), 3);
        assert!(!world.static_rt_tris.is_empty());

        let locked = [false; 4];
        for z in ZoneId::ALL {
            let path = World3D::shortest_zone_path(ZoneId::AshenSanctuary, z, &locked);
            assert!(path.is_some(), "Zone {:?} must be reachable seamlessly", z);
        }

        // Unlocking Shortcut 4 (Sanctuary Cage Lift) gives a 1-hop return from SepulcherNave -> AshenSanctuary
        let before = World3D::shortest_zone_path(ZoneId::SepulcherNave, ZoneId::AshenSanctuary, &locked)
            .unwrap()
            .len();
        let after = World3D::shortest_zone_path(
            ZoneId::SepulcherNave,
            ZoneId::AshenSanctuary,
            &[false, false, false, true],
        )
        .unwrap()
        .len();
        assert!(after < before);
        assert_eq!(after, 2);
    }

    #[test]
    fn rt_mask_toggles_shortcuts_and_fog_gates_cleanly() {
        let locked_mask = World3D::compute_rt_mask(&[false; 4], &[false; 3]);
        assert_ne!(locked_mask & MASK_SHORTCUT_LOCKED_0, 0);
        assert_ne!(locked_mask & MASK_FOG_GATE_0, 0);
        assert_eq!(locked_mask & MASK_SHORTCUT_OPEN_2, 0);

        let open_mask = World3D::compute_rt_mask(&[true; 4], &[true; 3]);
        assert_eq!(open_mask & MASK_SHORTCUT_LOCKED_0, 0);
        assert_eq!(open_mask & MASK_FOG_GATE_0, 0);
        assert_ne!(open_mask & MASK_SHORTCUT_OPEN_2, 0);
    }
}
