//! Hollowmere Manor: a haunted mansion in the western woods of Ashenvale.
//!
//! Four storeys on a stone plinth -- the crypt cellar, the ground floor, the upper floor
//! with the ballroom (boss arena) and the attic -- with a courtyard, a family cemetery and
//! a dead garden around it. Some of its dwellers are phantoms that only the hand lantern
//! shows, and four secret passages open on levers that appear only in lantern light.
//!
//! Every position is a pure function of the "Hollowmere Manor" pad, so the geometry, the
//! levers the game state reveals and the inhabitants always agree.

use crate::engine::mesh::{
    build_broken_statue, build_castle_tower, build_gravestone, build_pillar, build_sarcophagus,
    build_wall_block, push_box_bounds, push_frustum_prism, push_octahedron, push_oriented_box, push_quad,
};
use crate::engine::props_dungeon::{
    build_bone_pile, build_candelabra, build_cauldron, build_coffin, build_gibbet_cage, build_hanging_chains,
    build_lectern, build_ossuary_shelf, build_rug, build_tapestry, build_urn_cluster,
};
use crate::engine::props_mesh::{
    build_backbar_bottle_shelf, build_candle_cluster, build_fence_segment, build_inn_bed, build_oak_barrel,
    build_stone_well, build_street_lantern_post, build_tavern_hearth_fireplace, build_tavern_table, build_wooden_bench,
    build_wooden_chair, build_wooden_crate, build_wooden_stool,
};
use crate::engine::renderer3d::{
    PointLight, Triangle3D, MAT_CARVED_MARBLE, MAT_CLOTH, MAT_EMISSIVE, MAT_FOLIAGE, MAT_GLASS, MAT_METAL,
    MAT_MOSSY_STONE, MAT_POLISHED_METAL, MAT_STONE, MAT_WATER, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use crate::game::armors::{ArmorId, CapeId};
use crate::game::enemies::{Enemy, EnemyArchetype as A};
use crate::game::items::ItemId;
use crate::game::loot::{LootRarity, LootReward as L, WorldChest};
use crate::game::weapons::{SmithingMaterial as M, WeaponId};
use crate::game::world3d::{
    FogGatePoint, Location, PickupReward, ShortcutPoint, ToggleCond, WallAabb, WorldBuilder, ZoneId, MASK_STATIC,
};
use crate::game::world_kit::{self as kit, Ctx, Pad};
use crate::game::world_regions::zone_at;
use glam::{Mat4, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// Pad name (see `open_world::SITE_SPECS`).
pub const MANOR_SITE: &str = "Hollowmere Manor";
/// Save slot of Lady Hollowmere, the Unlit Widow.
pub const MANOR_BOSS_SLOT: usize = 30;
/// The manor's shortcuts are the last ones built: four lantern levers, then the crypt hatch.
pub const FIRST_MANOR_SHORTCUT: usize = 48;
pub const LANTERN_LEVER_COUNT: usize = 4;
pub const MANOR_SHORTCUT_COUNT: usize = LANTERN_LEVER_COUNT + 1;
/// Chests of the manor (appended after every other open-world chest).
pub const MANOR_CHEST_COUNT: usize = 6;
/// Enemy levels of the manor grounds and halls.
pub const MANOR_LEVELS: (u32, u32) = (16, 20);
const BOSS_LEVEL: u32 = 22;
/// How close the hand lantern must shine to show a hidden lever.
pub const LEVER_REVEAL_RANGE: f32 = 6.5;

// Storey heights above the pad.
const H1: f32 = 4.6;
const H2: f32 = 9.6;
const H3: f32 = 14.2;
const EAVES: f32 = 16.8;
const RIDGE: f32 = 22.8;
const SLAB: f32 = 0.85;
// House footprint (interior), relative to the pad centre.
const HX0: f32 = -22.0;
const HX1: f32 = 22.0;
const HZ0: f32 = -24.0;
const HZ1: f32 = 4.0;
/// Outer wall thickness (built outside the footprint).
const T: f32 = 0.6;

const STONE: Rgb = Rgb::new(92, 88, 98);
const PLASTER: Rgb = Rgb::new(118, 106, 100);
const WOOD: Rgb = Rgb::new(74, 52, 38);
const DARK_WOOD: Rgb = Rgb::new(48, 34, 28);
const SLATE: Rgb = Rgb::new(54, 56, 68);
const GHOST: Rgb = Rgb::new(150, 220, 255);
const CANDLE: Rgb = Rgb::new(255, 196, 120);

/// World frame of the manor: local `(x, h, z)` offsets from the pad centre.
#[derive(Debug, Clone, Copy)]
struct Frame {
    cx: f32,
    cz: f32,
    y: f32,
}

impl Frame {
    fn get() -> Self {
        let p = Pad::named(MANOR_SITE);
        Self { cx: p.cx(), cz: p.cz(), y: p.y }
    }
    fn at(&self, x: f32, h: f32, z: f32) -> Vec3 {
        Vec3::new(self.cx + x, self.y + h, self.cz + z)
    }
    fn x(&self, x: f32) -> f32 {
        self.cx + x
    }
    fn z(&self, z: f32) -> f32 {
        self.cz + z
    }
    fn h(&self, h: f32) -> f32 {
        self.y + h
    }
}

// -----------------------------------------------------------------------------
// Lantern levers
// -----------------------------------------------------------------------------

struct LeverDef {
    name: &'static str,
    msg: &'static str,
    x: f32,
    h: f32,
    z: f32,
    /// Yaw turning local `+z` toward the room the lever faces.
    yaw: f32,
}

const LEVERS: [LeverDef; LANTERN_LEVER_COUNT] = [
    LeverDef {
        name: "Library Bookcase",
        msg: "The bookcase grinds aside: a stair falls away into the crypt.",
        x: -10.5,
        h: H1 + 1.25,
        z: -21.02,
        yaw: 0.0,
    },
    LeverDef {
        name: "Widow's Portrait",
        msg: "The portrait swings open on a hidden room.",
        x: -17.02,
        h: H2 + 1.25,
        z: -20.3,
        yaw: FRAC_PI_2,
    },
    LeverDef {
        name: "Nursery Wardrobe",
        msg: "The wardrobe rolls back: a servants' stair climbs to the attic.",
        x: -19.02,
        h: H2 + 1.25,
        z: 1.2,
        yaw: FRAC_PI_2,
    },
    LeverDef {
        name: "Hollowmere Mausoleum",
        msg: "Stone grinds on stone: the mausoleum stands open.",
        x: 27.92,
        h: 1.25,
        z: -24.3,
        yaw: -FRAC_PI_2,
    },
];

/// A secret lever that only shows in the hand lantern's light.
#[derive(Debug, Clone, Copy)]
pub struct LanternLever {
    pub shortcut: usize,
    pub pos: Vec3,
    pub yaw: f32,
}

/// The four lantern levers, in shortcut order.
pub fn lantern_levers() -> &'static [LanternLever; LANTERN_LEVER_COUNT] {
    static S: std::sync::OnceLock<[LanternLever; LANTERN_LEVER_COUNT]> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let f = Frame::get();
        std::array::from_fn(|k| LanternLever {
            shortcut: FIRST_MANOR_SHORTCUT + k,
            pos: f.at(LEVERS[k].x, LEVERS[k].h, LEVERS[k].z),
            yaw: LEVERS[k].yaw,
        })
    })
}

/// Iron lever plate ringed with pale sigils (local: wall at `z = 0`, facing `+z`).
pub fn build_lantern_lever(time: f32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(120);
    let iron = Rgb::new(78, 82, 92);
    let pulse = 0.8 + 0.6 * (time * 2.6).sin().abs();
    push_box_bounds(&mut o, Vec3::new(-0.2, -0.3, -0.02), Vec3::new(0.2, 0.3, 0.06), iron, MAT_METAL, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.045, -0.2, 0.06), Vec3::new(0.045, 0.2, 0.09), Rgb::new(24, 24, 30), MAT_METAL, 0.0);
    for k in 0..10 {
        let a = k as f32 * PI / 5.0 + time * 0.6;
        let c = Vec3::new(a.cos() * 0.3, a.sin() * 0.4, 0.08);
        push_octahedron(&mut o, c, 0.035, 0.035, GHOST, MAT_EMISSIVE, pulse);
    }
    push_oriented_box(&mut o, Vec3::new(0.0, -0.06, 0.08), Vec3::new(0.0, 0.18, 0.34), 0.03, 0.03, iron, MAT_METAL, 0.0);
    push_octahedron(&mut o, Vec3::new(0.0, 0.19, 0.35), 0.06, 0.06, GHOST, MAT_EMISSIVE, pulse + 0.4);
    o
}

// -----------------------------------------------------------------------------
// Small building helpers (local coordinates)
// -----------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn wall(b: &mut WorldBuilder, f: &Frame, x0: f32, x1: f32, h0: f32, h1: f32, z0: f32, z1: f32, col: Rgb, mat: u8) {
    if x1 - x0 < 0.05 || z1 - z0 < 0.05 || h1 - h0 < 0.05 {
        return;
    }
    kit::wall(b, f.x(x0), f.x(x1), f.h(h0), f.h(h1), f.z(z0), f.z(z1), col, mat);
}

/// Wall running along X (band `z0..z1`) with door openings `(from_x, to_x, height)`.
#[allow(clippy::too_many_arguments)]
fn wall_along_x(b: &mut WorldBuilder, f: &Frame, x0: f32, x1: f32, z0: f32, z1: f32, h0: f32, h1: f32, doors: &[(f32, f32, f32)], col: Rgb) {
    let mut x = x0;
    for &(d0, d1, dh) in doors {
        wall(b, f, x, d0, h0, h1, z0, z1, col, MAT_STONE);
        wall(b, f, d0, d1, h0 + dh, h1, z0, z1, col.scale(0.92), MAT_STONE);
        door_frame(b, f, Vec3::new((d0 + d1) * 0.5, h0, (z0 + z1) * 0.5), d1 - d0, dh, z1 - z0, 0.0);
        x = d1;
    }
    wall(b, f, x, x1, h0, h1, z0, z1, col, MAT_STONE);
}

/// Wall running along Z (band `x0..x1`) with door openings `(from_z, to_z, height)`.
#[allow(clippy::too_many_arguments)]
fn wall_along_z(b: &mut WorldBuilder, f: &Frame, z0: f32, z1: f32, x0: f32, x1: f32, h0: f32, h1: f32, doors: &[(f32, f32, f32)], col: Rgb) {
    let mut z = z0;
    for &(d0, d1, dh) in doors {
        wall(b, f, x0, x1, h0, h1, z, d0, col, MAT_STONE);
        wall(b, f, x0, x1, h0 + dh, h1, d0, d1, col.scale(0.92), MAT_STONE);
        door_frame(b, f, Vec3::new((x0 + x1) * 0.5, h0, (d0 + d1) * 0.5), d1 - d0, dh, x1 - x0, FRAC_PI_2);
        z = d1;
    }
    wall(b, f, x0, x1, h0, h1, z, z1, col, MAT_STONE);
}

/// Dark wooden architrave around a doorway (local centre of the opening at floor level).
fn door_frame(b: &mut WorldBuilder, f: &Frame, c: Vec3, w: f32, h: f32, depth: f32, yaw: f32) {
    let mut o = Vec::new();
    let hw = w * 0.5;
    let d = depth * 0.5 + 0.06;
    for s in [-1.0f32, 1.0] {
        push_box_bounds(&mut o, Vec3::new(s * hw - 0.09, 0.0, -d), Vec3::new(s * hw + 0.09, h, d), DARK_WOOD, MAT_WOOD, 0.0);
    }
    push_box_bounds(&mut o, Vec3::new(-hw - 0.12, h - 0.02, -d), Vec3::new(hw + 0.12, h + 0.16, d), DARK_WOOD, MAT_WOOD, 0.0);
    b.push_mesh(o, Mat4::from_translation(f.at(c.x, c.y, c.z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
}

#[allow(clippy::too_many_arguments)]
fn floor(b: &mut WorldBuilder, f: &Frame, x0: f32, x1: f32, z0: f32, z1: f32, h: f32, zone: ZoneId, col: Rgb, mat: u8) {
    b.add_floor_flat(f.x(x0), f.x(x1), f.z(z0), f.z(z1), f.h(h), zone, col, mat, None, None, MASK_STATIC);
}

fn aabb(min: Vec3, max: Vec3) -> WallAabb {
    WallAabb {
        min,
        max,
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: None,
        blocks_camera_only: false,
    }
}

/// Keeps the camera under the slab of the storey above.
fn camera_ceiling(b: &mut WorldBuilder, f: &Frame, x0: f32, x1: f32, z0: f32, z1: f32, h: f32) {
    let mut w = aabb(f.at(x0, h - SLAB, z0), f.at(x1, h, z1));
    w.blocks_camera_only = true;
    b.walls.push(w);
}

/// Mesh with an axis-aligned collider (yaw in quarter turns).
#[allow(clippy::too_many_arguments)]
fn solid(b: &mut WorldBuilder, f: &Frame, tris: Vec<Triangle3D>, x: f32, h: f32, z: f32, yaw: f32, hx: f32, ht: f32, hz: f32) {
    let p = f.at(x, h, z);
    b.push_mesh(tris, Mat4::from_translation(p) * Mat4::from_rotation_y(yaw), MASK_STATIC);
    let (ex, ez) = if yaw.sin().abs() > 0.7 { (hz, hx) } else { (hx, hz) };
    b.walls.push(aabb(p - Vec3::new(ex, 0.0, ez), p + Vec3::new(ex, ht, ez)));
}

/// Decoration without a collider.
fn deco(b: &mut WorldBuilder, f: &Frame, tris: Vec<Triangle3D>, x: f32, h: f32, z: f32, yaw: f32) {
    b.push_mesh(tris, Mat4::from_translation(f.at(x, h, z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
}

fn light(b: &mut WorldBuilder, f: &Frame, x: f32, h: f32, z: f32, col: Rgb, radius: f32, intensity: f32) {
    b.static_lights.push(PointLight::new(f.at(x, h, z), col, radius, intensity));
}

/// A toggled secret door: `mesh` (already placed by `mat`) blocks `min..max` until the
/// shortcut is opened.
fn secret_door(b: &mut WorldBuilder, f: &Frame, sc: usize, mesh: Vec<Triangle3D>, mat: Mat4, min: Vec3, max: Vec3) {
    b.push_toggle_mesh(mesh, mat, ToggleCond::ShortcutLocked(sc));
    let mut w = aabb(f.at(min.x, min.y, min.z), f.at(max.x, max.y, max.z));
    w.blocks_while_shortcut_locked = Some(sc);
    b.walls.push(w);
}

fn chest(b: &mut WorldBuilder, f: &Frame, name: &'static str, x: f32, h: f32, z: f32, yaw: f32, rarity: LootRarity, reward: L, bonus: Option<L>) {
    let pos = f.at(x, h, z);
    b.extra_chests.push(WorldChest { id: 0, zone: zone_at(pos), pos, yaw, name, rarity, reward, bonus_reward: bonus });
}

// -----------------------------------------------------------------------------
// Manor furniture
// -----------------------------------------------------------------------------

/// Bookcase full of tomes (front `+z`, origin at the floor centre).
fn build_bookcase(w: f32, h: f32, d: f32, seed: u32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(220);
    let hw = w * 0.5;
    push_box_bounds(&mut o, Vec3::new(-hw, 0.0, -d * 0.5), Vec3::new(hw, h, -d * 0.5 + 0.06), DARK_WOOD, MAT_WOOD, 0.0);
    for s in [-1.0f32, 1.0] {
        push_box_bounds(&mut o, Vec3::new(s * hw - 0.05, 0.0, -d * 0.5), Vec3::new(s * hw + 0.05, h, d * 0.5), WOOD, MAT_WOOD, 0.0);
    }
    push_box_bounds(&mut o, Vec3::new(-hw - 0.08, h, -d * 0.5 - 0.04), Vec3::new(hw + 0.08, h + 0.12, d * 0.5 + 0.06), WOOD, MAT_WOOD, 0.0);
    let shelves = ((h / 0.5) as usize).clamp(3, 6);
    let pal = [
        Rgb::new(110, 36, 32),
        Rgb::new(40, 60, 92),
        Rgb::new(52, 84, 48),
        Rgb::new(120, 96, 54),
        Rgb::new(70, 40, 70),
        Rgb::new(96, 80, 64),
    ];
    let mut r = seed.wrapping_mul(2_654_435_761) | 1;
    let mut rnd = || {
        r ^= r << 13;
        r ^= r >> 17;
        r ^= r << 5;
        (r % 1000) as f32 / 1000.0
    };
    for s in 0..shelves {
        let y = 0.08 + s as f32 * (h - 0.1) / shelves as f32;
        push_box_bounds(&mut o, Vec3::new(-hw, y - 0.04, -d * 0.5), Vec3::new(hw, y, d * 0.5), WOOD, MAT_WOOD, 0.0);
        let mut x = -hw + 0.08;
        while x < hw - 0.12 {
            let bw = 0.05 + rnd() * 0.07;
            let bh = (h / shelves as f32 - 0.12) * (0.62 + rnd() * 0.3);
            if rnd() > 0.12 {
                let col = pal[(rnd() * pal.len() as f32) as usize % pal.len()];
                push_box_bounds(&mut o, Vec3::new(x, y, -d * 0.4), Vec3::new((x + bw).min(hw - 0.06), y + bh, d * 0.4), col, MAT_CLOTH, 0.0);
            }
            x += bw + 0.008;
        }
    }
    o
}

fn build_grandfather_clock() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(80);
    push_box_bounds(&mut o, Vec3::new(-0.32, 0.0, -0.24), Vec3::new(0.32, 0.3, 0.24), DARK_WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.24, 0.3, -0.2), Vec3::new(0.24, 1.55, 0.2), WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.3, 1.55, -0.23), Vec3::new(0.3, 2.25, 0.23), DARK_WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.34, 2.25, -0.26), Vec3::new(0.34, 2.36, 0.26), WOOD, MAT_WOOD, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 1.9, 0.22), Vec3::new(0.0, 1.9, 0.25), 0.21, 0.21, 14, true, true, Rgb::new(220, 210, 180), MAT_STONE, 0.12);
    push_oriented_box(&mut o, Vec3::new(0.0, 1.9, 0.26), Vec3::new(0.07, 2.04, 0.26), 0.012, 0.01, Rgb::BLACK, MAT_METAL, 0.0);
    push_oriented_box(&mut o, Vec3::new(0.0, 1.9, 0.26), Vec3::new(-0.1, 1.84, 0.26), 0.012, 0.01, Rgb::BLACK, MAT_METAL, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.15, 0.5, 0.2), Vec3::new(0.15, 1.4, 0.21), Rgb::new(40, 50, 60), MAT_GLASS, 0.05);
    push_oriented_box(&mut o, Vec3::new(0.0, 1.38, 0.15), Vec3::new(0.04, 0.72, 0.15), 0.012, 0.012, Rgb::GOLD, MAT_METAL, 0.0);
    push_octahedron(&mut o, Vec3::new(0.04, 0.68, 0.15), 0.09, 0.09, Rgb::GOLD, MAT_POLISHED_METAL, 0.0);
    o
}

fn build_grand_piano() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(160);
    let black = Rgb::new(22, 20, 24);
    push_box_bounds(&mut o, Vec3::new(-0.75, 0.62, -1.0), Vec3::new(0.75, 0.98, 0.85), black, MAT_POLISHED_METAL, 0.0);
    for &(x, z) in &[(-0.62f32, 0.72f32), (0.62, 0.72), (0.0, -0.88)] {
        push_box_bounds(&mut o, Vec3::new(x - 0.06, 0.0, z - 0.06), Vec3::new(x + 0.06, 0.62, z + 0.06), black, MAT_WOOD, 0.0);
    }
    // Propped lid.
    push_quad(
        &mut o,
        Vec3::new(-0.75, 0.98, 0.6),
        Vec3::new(0.75, 0.98, 0.6),
        Vec3::new(0.75, 1.75, -0.95),
        Vec3::new(-0.75, 1.75, -0.95),
        black,
        MAT_POLISHED_METAL,
        0.0,
        true,
    );
    push_oriented_box(&mut o, Vec3::new(0.6, 0.98, -0.2), Vec3::new(0.6, 1.42, -0.3), 0.015, 0.015, Rgb::GOLD, MAT_METAL, 0.0);
    // Keyboard.
    push_box_bounds(&mut o, Vec3::new(-0.72, 0.78, 0.85), Vec3::new(0.72, 0.84, 1.1), Rgb::new(220, 214, 196), MAT_STONE, 0.0);
    for k in 0..20 {
        if k % 7 == 2 || k % 7 == 6 {
            continue;
        }
        let x = -0.68 + k as f32 * 0.07;
        push_box_bounds(&mut o, Vec3::new(x, 0.84, 0.85), Vec3::new(x + 0.035, 0.87, 1.0), black, MAT_WOOD, 0.0);
    }
    push_box_bounds(&mut o, Vec3::new(-0.75, 0.84, 0.82), Vec3::new(0.75, 1.02, 0.86), black, MAT_WOOD, 0.0);
    o
}

fn build_four_poster_bed(blanket: Rgb) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(160);
    push_box_bounds(&mut o, Vec3::new(-1.0, 0.2, -1.15), Vec3::new(1.0, 0.55, 1.15), DARK_WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.94, 0.55, -1.08), Vec3::new(0.94, 0.75, 1.08), Rgb::new(200, 192, 176), MAT_CLOTH, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.96, 0.62, -0.45), Vec3::new(0.96, 0.82, 1.12), blanket, MAT_CLOTH, 0.0);
    for x in [-0.5f32, 0.5] {
        push_box_bounds(&mut o, Vec3::new(x - 0.36, 0.75, -1.02), Vec3::new(x + 0.36, 0.92, -0.7), Rgb::new(226, 220, 206), MAT_CLOTH, 0.0);
    }
    push_box_bounds(&mut o, Vec3::new(-1.0, 0.2, -1.2), Vec3::new(1.0, 1.5, -1.1), WOOD, MAT_WOOD, 0.0);
    for &(x, z) in &[(-1.0f32, -1.15f32), (1.0, -1.15), (-1.0, 1.15), (1.0, 1.15)] {
        push_box_bounds(&mut o, Vec3::new(x - 0.07, 0.0, z - 0.07), Vec3::new(x + 0.07, 2.5, z + 0.07), DARK_WOOD, MAT_WOOD, 0.0);
    }
    push_box_bounds(&mut o, Vec3::new(-1.08, 2.42, -1.22), Vec3::new(1.08, 2.56, 1.22), WOOD, MAT_WOOD, 0.0);
    let drape = blanket.scale(0.7);
    push_quad(&mut o, Vec3::new(-1.06, 2.42, -1.2), Vec3::new(1.06, 2.42, -1.2), Vec3::new(1.06, 2.42, 1.2), Vec3::new(-1.06, 2.42, 1.2), drape, MAT_CLOTH, 0.0, true);
    for &(x, z) in &[(-1.0f32, 1.15f32), (1.0, 1.15)] {
        push_quad(&mut o, Vec3::new(x, 2.42, z - 0.4), Vec3::new(x, 2.42, z + 0.02), Vec3::new(x, 0.6, z + 0.02), Vec3::new(x, 0.9, z - 0.3), drape, MAT_CLOTH, 0.0, true);
    }
    o
}

fn build_wardrobe() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(60);
    push_box_bounds(&mut o, Vec3::new(-0.8, 0.0, -0.35), Vec3::new(0.8, 2.35, 0.35), WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.88, 2.35, -0.4), Vec3::new(0.88, 2.5, 0.42), DARK_WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.015, 0.12, 0.35), Vec3::new(0.015, 2.25, 0.37), DARK_WOOD, MAT_WOOD, 0.0);
    for s in [-1.0f32, 1.0] {
        let (xa, xb) = (s * 0.72, s * 0.08);
        push_box_bounds(&mut o, Vec3::new(xa.min(xb), 0.25, 0.35), Vec3::new(xa.max(xb), 2.1, 0.36), DARK_WOOD.scale(1.2), MAT_WOOD, 0.0);
        push_octahedron(&mut o, Vec3::new(s * 0.12, 1.2, 0.39), 0.035, 0.035, Rgb::GOLD, MAT_METAL, 0.0);
    }
    o
}

/// Gilded portrait (centre at the origin, hung on a wall facing `+z`).
fn build_portrait(w: f32, h: f32, seed: u32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(60);
    let (hw, hh) = (w * 0.5, h * 0.5);
    let gold = Rgb::new(170, 132, 60);
    push_box_bounds(&mut o, Vec3::new(-hw - 0.1, -hh - 0.1, 0.0), Vec3::new(hw + 0.1, hh + 0.1, 0.05), gold, MAT_METAL, 0.0);
    let bg = [Rgb::new(40, 34, 30), Rgb::new(30, 40, 36), Rgb::new(44, 30, 40)][seed as usize % 3];
    push_quad(&mut o, Vec3::new(-hw, -hh, 0.06), Vec3::new(hw, -hh, 0.06), Vec3::new(hw, hh, 0.06), Vec3::new(-hw, hh, 0.06), bg, MAT_CLOTH, 0.0, false);
    let coat = [Rgb::new(30, 26, 34), Rgb::new(90, 30, 34), Rgb::new(40, 50, 80)][(seed as usize / 3) % 3];
    push_quad(
        &mut o,
        Vec3::new(-hw * 0.7, -hh, 0.07),
        Vec3::new(hw * 0.7, -hh, 0.07),
        Vec3::new(hw * 0.35, hh * 0.05, 0.07),
        Vec3::new(-hw * 0.35, hh * 0.05, 0.07),
        coat,
        MAT_CLOTH,
        0.0,
        false,
    );
    // Pale face whose eyes catch the light.
    push_octahedron(&mut o, Vec3::new(0.0, hh * 0.35, 0.08), hw * 0.26, hh * 0.3, Rgb::new(206, 190, 172), MAT_CLOTH, 0.05);
    for s in [-1.0f32, 1.0] {
        push_octahedron(&mut o, Vec3::new(s * hw * 0.1, hh * 0.4, 0.1), 0.025, 0.02, GHOST, MAT_EMISSIVE, if seed % 2 == 0 { 0.9 } else { 0.0 });
    }
    o
}

fn build_long_table(len: f32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(70);
    let hl = len * 0.5;
    push_box_bounds(&mut o, Vec3::new(-hl, 0.72, -0.6), Vec3::new(hl, 0.8, 0.6), DARK_WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-hl + 0.2, 0.8, -0.22), Vec3::new(hl - 0.2, 0.81, 0.22), Rgb::new(110, 26, 32), MAT_CLOTH, 0.0);
    let legs = ((len / 2.0) as usize).max(2);
    for k in 0..=legs {
        let x = -hl + 0.2 + (len - 0.4) * k as f32 / legs as f32;
        for z in [-0.5f32, 0.5] {
            push_box_bounds(&mut o, Vec3::new(x - 0.06, 0.0, z - 0.06), Vec3::new(x + 0.06, 0.72, z + 0.06), WOOD, MAT_WOOD, 0.0);
        }
    }
    // Rotten feast: plates, goblets, a cake gone grey.
    for k in 0..(len as usize) {
        let x = -hl + 0.6 + k as f32;
        for z in [-0.38f32, 0.38] {
            push_frustum_prism(&mut o, Vec3::new(x, 0.81, z), Vec3::new(x, 0.83, z), 0.16, 0.18, 10, true, true, Rgb::new(200, 196, 186), MAT_STONE, 0.0);
            push_frustum_prism(&mut o, Vec3::new(x + 0.22, 0.81, z * 0.7), Vec3::new(x + 0.22, 0.98, z * 0.7), 0.03, 0.05, 6, true, true, Rgb::GOLD, MAT_METAL, 0.0);
        }
    }
    push_frustum_prism(&mut o, Vec3::new(0.0, 0.81, 0.0), Vec3::new(0.0, 1.05, 0.0), 0.3, 0.26, 12, true, true, Rgb::new(150, 146, 140), MAT_CLOTH, 0.0);
    o
}

/// Furniture shrouded in a dust sheet.
fn build_sheeted(w: f32, h: f32, d: f32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(40);
    let sheet = Rgb::new(178, 174, 166);
    push_box_bounds(&mut o, Vec3::new(-w * 0.45, 0.0, -d * 0.45), Vec3::new(w * 0.45, h * 0.9, d * 0.45), sheet.scale(0.92), MAT_CLOTH, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, h * 0.85, 0.0), Vec3::new(0.0, h, 0.0), w.max(d) * 0.6, w.min(d) * 0.3, 4, false, true, sheet, MAT_CLOTH, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, h * 0.4, 0.0), w.max(d) * 0.72, w.max(d) * 0.62, 4, false, false, sheet, MAT_CLOTH, 0.0);
    o
}

fn build_mirror(w: f32, h: f32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(40);
    let hw = w * 0.5;
    let gold = Rgb::new(160, 126, 62);
    push_box_bounds(&mut o, Vec3::new(-hw - 0.12, 0.0, 0.0), Vec3::new(hw + 0.12, h + 0.12, 0.08), gold, MAT_METAL, 0.0);
    push_quad(&mut o, Vec3::new(-hw, 0.1, 0.09), Vec3::new(hw, 0.1, 0.09), Vec3::new(hw, h, 0.09), Vec3::new(-hw, h, 0.09), Rgb::new(170, 186, 196), MAT_POLISHED_METAL, 0.04, false);
    push_oriented_box(&mut o, Vec3::new(-hw * 0.6, h * 0.8, 0.1), Vec3::new(hw * 0.3, h * 0.35, 0.1), 0.01, 0.004, Rgb::new(40, 40, 46), MAT_METAL, 0.0);
    push_oriented_box(&mut o, Vec3::new(hw * 0.3, h * 0.35, 0.1), Vec3::new(hw * 0.5, h * 0.12, 0.1), 0.01, 0.004, Rgb::new(40, 40, 46), MAT_METAL, 0.0);
    o
}

/// Standing suit of armour with a sword planted before it.
fn build_suit_of_armor() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(70);
    let steel = Rgb::new(128, 132, 142);
    push_box_bounds(&mut o, Vec3::new(-0.35, 0.0, -0.3), Vec3::new(0.35, 0.2, 0.3), STONE, MAT_STONE, 0.0);
    for s in [-1.0f32, 1.0] {
        push_frustum_prism(&mut o, Vec3::new(s * 0.12, 0.2, 0.0), Vec3::new(s * 0.12, 1.0, 0.0), 0.08, 0.1, 8, true, true, steel, MAT_POLISHED_METAL, 0.0);
        push_frustum_prism(&mut o, Vec3::new(s * 0.32, 1.05, 0.0), Vec3::new(s * 0.3, 1.6, 0.04), 0.07, 0.09, 8, true, true, steel, MAT_POLISHED_METAL, 0.0);
        push_octahedron(&mut o, Vec3::new(s * 0.3, 1.62, 0.0), 0.15, 0.1, steel, MAT_POLISHED_METAL, 0.0);
    }
    push_frustum_prism(&mut o, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 1.62, 0.0), 0.2, 0.26, 8, true, true, steel, MAT_POLISHED_METAL, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 1.66, 0.0), Vec3::new(0.0, 1.98, 0.0), 0.14, 0.12, 8, true, true, steel, MAT_POLISHED_METAL, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.08, 1.8, 0.11), Vec3::new(0.08, 1.83, 0.14), Rgb::BLACK, MAT_METAL, 0.0);
    push_oriented_box(&mut o, Vec3::new(0.0, 0.2, 0.32), Vec3::new(0.0, 1.25, 0.32), 0.04, 0.008, Rgb::new(170, 176, 186), MAT_POLISHED_METAL, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.16, 1.02, 0.3), Vec3::new(0.16, 1.06, 0.34), Rgb::GOLD, MAT_METAL, 0.0);
    o
}

fn build_crib() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(60);
    push_box_bounds(&mut o, Vec3::new(-0.45, 0.3, -0.7), Vec3::new(0.45, 0.4, 0.7), WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.4, 0.4, -0.65), Vec3::new(0.4, 0.5, 0.65), Rgb::new(190, 180, 196), MAT_CLOTH, 0.0);
    for k in 0..8 {
        let z = -0.65 + k as f32 * 0.186;
        for x in [-0.45f32, 0.45] {
            push_box_bounds(&mut o, Vec3::new(x - 0.02, 0.0, z - 0.02), Vec3::new(x + 0.02, 1.0, z + 0.02), WOOD, MAT_WOOD, 0.0);
        }
    }
    for x in [-0.45f32, 0.45] {
        push_box_bounds(&mut o, Vec3::new(x - 0.03, 0.96, -0.7), Vec3::new(x + 0.03, 1.02, 0.7), WOOD, MAT_WOOD, 0.0);
    }
    o
}

fn build_rocking_horse() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(60);
    let paint = Rgb::new(196, 190, 178);
    for k in 0..6 {
        let a0 = -0.7 + k as f32 * 0.233;
        let a1 = a0 + 0.233;
        for x in [-0.18f32, 0.18] {
            let p0 = Vec3::new(x, 0.55 - 0.55 * a0.cos(), a0.sin() * 0.9);
            let p1 = Vec3::new(x, 0.55 - 0.55 * a1.cos(), a1.sin() * 0.9);
            push_oriented_box(&mut o, p0, p1, 0.03, 0.02, Rgb::new(110, 30, 30), MAT_WOOD, 0.0);
        }
    }
    push_box_bounds(&mut o, Vec3::new(-0.13, 0.5, -0.35), Vec3::new(0.13, 0.75, 0.35), paint, MAT_WOOD, 0.0);
    push_oriented_box(&mut o, Vec3::new(0.0, 0.7, 0.3), Vec3::new(0.0, 1.0, 0.45), 0.08, 0.09, paint, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.08, 0.92, 0.4), Vec3::new(0.08, 1.04, 0.62), paint, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-0.03, 0.8, 0.18), Vec3::new(0.03, 1.06, 0.38), Rgb::new(40, 30, 24), MAT_CLOTH, 0.0);
    for s in [-1.0f32, 1.0] {
        push_oriented_box(&mut o, Vec3::new(s * 0.1, 0.5, 0.25), Vec3::new(s * 0.14, 0.28, 0.25), 0.03, 0.03, paint, MAT_WOOD, 0.0);
        push_oriented_box(&mut o, Vec3::new(s * 0.1, 0.5, -0.25), Vec3::new(s * 0.14, 0.28, -0.25), 0.03, 0.03, paint, MAT_WOOD, 0.0);
        push_octahedron(&mut o, Vec3::new(s * 0.081, 0.99, 0.55), 0.015, 0.015, Rgb::BLACK, MAT_METAL, 0.0);
    }
    o
}

/// A porcelain doll slumped against a wall.
fn build_doll(dress: Rgb) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(40);
    push_frustum_prism(&mut o, Vec3::ZERO, Vec3::new(0.0, 0.28, 0.0), 0.16, 0.07, 8, true, true, dress, MAT_CLOTH, 0.0);
    push_octahedron(&mut o, Vec3::new(0.0, 0.36, 0.0), 0.08, 0.09, Rgb::new(226, 218, 210), MAT_STONE, 0.0);
    push_octahedron(&mut o, Vec3::new(0.0, 0.42, -0.03), 0.09, 0.06, Rgb::new(60, 40, 30), MAT_CLOTH, 0.0);
    for s in [-1.0f32, 1.0] {
        push_octahedron(&mut o, Vec3::new(s * 0.03, 0.37, 0.07), 0.012, 0.012, Rgb::BLACK, MAT_METAL, 0.0);
        push_oriented_box(&mut o, Vec3::new(s * 0.06, 0.04, 0.05), Vec3::new(s * 0.08, 0.04, 0.22), 0.025, 0.025, Rgb::new(226, 218, 210), MAT_STONE, 0.0);
    }
    o
}

/// Leaded window on an outer face (local: face at `z = 0`, looking out along `+z`).
fn build_window(w: f32, h: f32, lit: bool) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(60);
    let hw = w * 0.5;
    let t = 0.14;
    push_box_bounds(&mut o, Vec3::new(-hw - 0.14, -0.14, 0.0), Vec3::new(hw + 0.14, 0.0, t + 0.06), STONE.scale(1.2), MAT_STONE, 0.0);
    push_box_bounds(&mut o, Vec3::new(-hw - 0.14, h, 0.0), Vec3::new(hw + 0.14, h + 0.18, t), STONE.scale(1.2), MAT_STONE, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, h + 0.18, t * 0.5), Vec3::new(0.0, h + 0.55, t * 0.5), hw + 0.1, 0.05, 3, false, false, STONE.scale(1.15), MAT_STONE, 0.0);
    for s in [-1.0f32, 1.0] {
        push_box_bounds(&mut o, Vec3::new(s * hw - 0.1, 0.0, 0.0), Vec3::new(s * hw + 0.1, h, t), STONE.scale(1.2), MAT_STONE, 0.0);
    }
    push_box_bounds(&mut o, Vec3::new(-0.035, 0.0, 0.0), Vec3::new(0.035, h, t * 0.6), DARK_WOOD, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-hw, h * 0.64, 0.0), Vec3::new(hw, h * 0.64 + 0.06, t * 0.6), DARK_WOOD, MAT_WOOD, 0.0);
    let (col, em) = if lit { (CANDLE, 0.85) } else { (Rgb::new(60, 96, 120), 0.22) };
    push_quad(&mut o, Vec3::new(-hw, 0.0, 0.03), Vec3::new(hw, 0.0, 0.03), Vec3::new(hw, h, 0.03), Vec3::new(-hw, h, 0.03), col, MAT_GLASS, em, false);
    o
}

fn build_fountain() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(200);
    let marble = Rgb::new(150, 150, 156);
    push_frustum_prism(&mut o, Vec3::ZERO, Vec3::new(0.0, 0.7, 0.0), 3.3, 3.1, 16, true, false, marble.scale(0.8), MAT_MOSSY_STONE, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 0.7, 0.0), Vec3::new(0.0, 0.8, 0.0), 3.2, 3.2, 16, false, true, marble, MAT_STONE, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 0.6, 0.0), 2.9, 2.9, 16, false, true, Rgb::new(40, 70, 60), MAT_WATER, 0.05);
    push_frustum_prism(&mut o, Vec3::ZERO, Vec3::new(0.0, 2.2, 0.0), 0.4, 0.3, 10, true, true, marble, MAT_STONE, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 2.2, 0.0), Vec3::new(0.0, 2.5, 0.0), 1.2, 1.3, 12, true, true, marble.scale(0.9), MAT_STONE, 0.0);
    o
}

fn build_gazebo() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(160);
    let white = Rgb::new(170, 168, 162);
    push_frustum_prism(&mut o, Vec3::ZERO, Vec3::new(0.0, 0.3, 0.0), 3.6, 3.5, 8, true, true, white.scale(0.8), MAT_MOSSY_STONE, 0.0);
    for k in 0..8 {
        if k == 2 {
            continue; // a fallen column
        }
        let a = k as f32 * PI / 4.0;
        let p = Vec3::new(a.cos() * 3.1, 0.3, a.sin() * 3.1);
        push_frustum_prism(&mut o, p, p + Vec3::Y * 3.2, 0.2, 0.17, 8, true, true, white, MAT_STONE, 0.0);
    }
    let a = 2.0 * PI / 4.0;
    push_oriented_box(&mut o, Vec3::new(a.cos() * 3.6, 0.2, a.sin() * 3.6), Vec3::new(a.cos() * 3.6 + 2.6, 0.2, a.sin() * 3.6 + 1.2), 0.18, 0.18, white, MAT_STONE, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 3.5, 0.0), Vec3::new(0.0, 3.8, 0.0), 3.6, 3.6, 8, true, true, white.scale(0.9), MAT_STONE, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 3.8, 0.0), Vec3::new(0.0, 5.6, 0.0), 3.5, 0.15, 8, true, false, Rgb::new(70, 86, 80), MAT_METAL, 0.0);
    o
}

// -----------------------------------------------------------------------------
// World build
// -----------------------------------------------------------------------------

/// Builds Hollowmere Manor. Must run last in `build_regions`: its shortcuts, tomb, chests
/// and pickups are appended after every other one (save-format order).
pub(crate) fn build_manor(b: &mut WorldBuilder, ctx: &mut Ctx) {
    assert_eq!(ctx.shortcuts.len(), FIRST_MANOR_SHORTCUT, "the manor's shortcuts come last");
    let f = Frame::get();
    let zone = zone_at(f.at(0.0, 0.0, 0.0));

    // Shortcuts first so their indices are fixed: the levers, then the crypt hatch.
    for (k, l) in LEVERS.iter().enumerate() {
        let pos = f.at(l.x, l.h, l.z);
        let index = ctx.shortcuts.len();
        debug_assert_eq!(index, FIRST_MANOR_SHORTCUT + k);
        ctx.shortcuts.push(ShortcutPoint {
            index,
            name: l.name,
            zone,
            unlock_pos: pos,
            locked_side_pos: None,
            locked_side_zone: None,
            gate_pos: pos,
            gate_yaw: l.yaw,
            unlock_message: l.msg,
            lift_endpoints: None,
        });
    }
    let hatch = ctx.door(
        "Crypt Hatch",
        "The crypt hatch swings open onto the cemetery.",
        zone,
        f.at(20.9, 0.05, -2.0),
        (f.at(23.9, 0.0, -2.0), zone),
    );
    assert_eq!(hatch, FIRST_MANOR_SHORTCUT + LANTERN_LEVER_COUNT);

    shell(b, &f, hatch);
    cellar(b, ctx, &f, zone);
    ground_floor(b, ctx, &f, zone);
    upper_floor(b, ctx, &f, zone);
    attic(b, ctx, &f, zone);
    roof(b, &f);
    grounds(b, ctx, &f, zone);

    // The fog gate of the ballroom.
    ctx.fog_gates.push(FogGatePoint {
        boss_idx: MANOR_BOSS_SLOT,
        name: "Hollowmere Ballroom",
        outside_zone: zone,
        arena_zone: ZoneId::BossArena,
        pos: f.at(4.3, H2, -10.0),
        enter_pos: f.at(8.6, H2, -10.0),
    });

    let pad = Pad::named(MANOR_SITE);
    b.locations.push(Location {
        name: "Hollowmere Manor",
        min: Vec3::new(pad.x0, pad.y - 4.0, pad.z0),
        max: Vec3::new(pad.x1, pad.y + 26.0, pad.z1),
        levels: MANOR_LEVELS,
    });
    b.locations.push(Location {
        name: "Hollowmere Crypt",
        min: f.at(HX0, -1.0, HZ0),
        max: f.at(HX1, H1 - SLAB, HZ1),
        levels: (18, 20),
    });
    b.locations.push(Location {
        name: "The Widow's Ballroom",
        min: f.at(6.0, H2 - 0.5, HZ0),
        max: f.at(HX1, EAVES + 4.0, HZ1),
        levels: (BOSS_LEVEL, BOSS_LEVEL + 2),
    });
    b.locations.push(Location {
        name: "Hollowmere Attic",
        min: f.at(HX0, H3 - 0.5, HZ0),
        max: f.at(6.0, RIDGE, HZ1),
        levels: (19, 20),
    });
    b.locations.push(Location {
        name: "Hollowmere Cemetery",
        min: f.at(23.5, -3.0, -33.0),
        max: f.at(38.0, 12.0, 8.0),
        levels: (17, 19),
    });
}

/// Outer walls, windows, front porch and stairs, corner turrets.
fn shell(b: &mut WorldBuilder, f: &Frame, hatch: usize) {
    // South (front) wall: plinth, then the storeys above with the front door.
    wall(b, f, HX0 - T, HX1 + T, 0.0, H1, HZ1, HZ1 + T, STONE, MAT_STONE);
    wall_along_x(b, f, HX0 - T, HX1 + T, HZ1, HZ1 + T, H1, EAVES, &[(-1.8, 1.8, 3.6)], PLASTER);
    // North wall.
    wall(b, f, HX0 - T, HX1 + T, 0.0, H1, HZ0 - T, HZ0, STONE, MAT_STONE);
    wall(b, f, HX0 - T, HX1 + T, H1, EAVES, HZ0 - T, HZ0, PLASTER, MAT_STONE);
    // West wall.
    wall(b, f, HX0 - T, HX0, 0.0, H1, HZ0, HZ1, STONE, MAT_STONE);
    wall(b, f, HX0 - T, HX0, H1, EAVES, HZ0, HZ1, PLASTER, MAT_STONE);
    // East wall: the crypt hatch opens on the cemetery.
    b.add_doorway_wall_x(
        f.x(HX1 + T * 0.5),
        f.z(HZ0),
        f.z(HZ1),
        f.z(-3.2),
        f.z(-0.8),
        f.h(0.0),
        H1,
        2.7,
        T,
        STONE,
        MAT_STONE,
        Some(hatch),
        None,
        None,
    );
    wall(b, f, HX1, HX1 + T, H1, EAVES, HZ0, HZ1, PLASTER, MAT_STONE);
    // String courses between the storeys.
    for h in [H1 - 0.2, H2 - 0.2, H3 - 0.2, EAVES - 0.25] {
        let mut o = Vec::new();
        push_box_bounds(&mut o, f.at(HX0 - T - 0.15, h, HZ0 - T - 0.15), f.at(HX1 + T + 0.15, h + 0.25, HZ0 - T + 0.01), STONE.scale(1.15), MAT_STONE, 0.0);
        push_box_bounds(&mut o, f.at(HX0 - T - 0.15, h, HZ1 + T - 0.01), f.at(HX1 + T + 0.15, h + 0.25, HZ1 + T + 0.15), STONE.scale(1.15), MAT_STONE, 0.0);
        push_box_bounds(&mut o, f.at(HX0 - T - 0.15, h, HZ0 - T), f.at(HX0 - T + 0.01, h + 0.25, HZ1 + T), STONE.scale(1.15), MAT_STONE, 0.0);
        push_box_bounds(&mut o, f.at(HX1 + T - 0.01, h, HZ0 - T), f.at(HX1 + T + 0.15, h + 0.25, HZ1 + T), STONE.scale(1.15), MAT_STONE, 0.0);
        b.push_mesh(o, Mat4::IDENTITY, MASK_STATIC);
    }

    // Windows (decorative, on the outer faces). Lit ones hint that someone is home.
    let mut win = |x: f32, h: f32, z: f32, yaw: f32, tall: bool, lit: bool| {
        let (w, hh) = if tall { (1.5, 4.2) } else { (1.3, 2.2) };
        deco(b, f, build_window(w, hh, lit), x, h, z, yaw);
    };
    for (k, &x) in [-17.0f32, -11.0, 11.0, 17.0].iter().enumerate() {
        win(x, H1 + 1.1, HZ1 + T, 0.0, false, k == 2);
        win(x, H2 + 0.9, HZ1 + T, 0.0, x > 0.0, k == 0);
    }
    win(0.0, H2 + 0.9, HZ1 + T, 0.0, false, true);
    for (k, &x) in [-17.0f32, -11.0, -4.0, 4.0, 11.0, 17.0].iter().enumerate() {
        win(x, H1 + 1.1, HZ0 - T, PI, false, k == 4);
        win(x, H2 + 0.9, HZ0 - T, PI, x > 6.0, false);
    }
    for (k, &z) in [-17.0f32, -5.0].iter().enumerate() {
        win(HX0 - T, H1 + 1.1, z, -FRAC_PI_2, false, false);
        win(HX0 - T, H2 + 0.9, z, -FRAC_PI_2, false, k == 1);
        win(HX1 + T, H1 + 1.1, z, FRAC_PI_2, false, k == 0);
    }
    for &z in &[-19.0f32, -10.0, -1.0] {
        win(HX1 + T, H2 + 0.9, z, FRAC_PI_2, true, false);
    }
    for &x in [-17.0f32, -9.0, 9.0, 17.0].iter() {
        win(x, H3 + 0.6, HZ1 + T, 0.0, false, false);
    }

    // Front porch on the plinth, its roof and the grand stairs down to the courtyard.
    wall(b, f, -4.5, 4.5, 0.0, H1 - SLAB, HZ1 + T, 8.0, STONE, MAT_STONE);
    let zone = zone_at(f.at(0.0, 0.0, 0.0));
    floor(b, f, -4.5, 4.5, HZ1 - 0.1, 8.0, H1, zone, STONE.scale(1.1), MAT_STONE);
    b.add_ramp_z(f.x(-3.0), f.x(3.0), f.z(8.0), f.z(18.0), f.h(H1), f.h(0.0), zone, STONE.scale(1.05), 0.9, false, None);
    for x in [-4.1f32, 4.1] {
        b.add_prop_cyl_collided("ManorPorchColumn", build_pillar(0.28, 3.8, STONE.scale(1.25)), f.at(x, H1, 7.5), 0.0, 0.3, 3.8);
        b.push_mesh(build_street_lantern_post(2.4, GHOST), Mat4::from_translation(f.at(x * 0.9, 0.0, 18.6)), MASK_STATIC);
        light(b, f, x * 0.9, 2.4, 18.6, GHOST, 9.0, 0.9);
    }
    b.add_ceiling_slab(f.x(-4.8), f.x(4.8), f.h(H1 + 3.8), f.h(H1 + 4.2), f.z(HZ1 + T), f.z(8.3), STONE.scale(0.9));
    light(b, f, 0.0, H1 + 3.2, 6.2, CANDLE, 8.0, 1.0);
    deco(b, f, build_tapestry(1.6, 2.2, Rgb::new(40, 30, 50), Rgb::new(120, 100, 60), GHOST), 0.0, H1 + 3.4 + 2.3, HZ1 + T, 0.0);

    // Corner turrets with slate cones.
    // (Standing proud of the facade so they never reach into the rooms.)
    for x in [HX0 + 1.2, HX1 - 1.2] {
        let p = f.at(x, 0.0, HZ1 + T + 2.4);
        b.add_prop_cyl_collided("ManorTurret", build_castle_tower(2.6, EAVES + 3.0, STONE.scale(0.95)), p, 0.0, 2.6, EAVES + 3.0);
        let mut cone = Vec::new();
        push_frustum_prism(&mut cone, Vec3::new(0.0, EAVES + 3.0, 0.0), Vec3::new(0.0, EAVES + 8.5, 0.0), 3.2, 0.05, 10, true, false, SLATE, MAT_STONE, 0.0);
        push_octahedron(&mut cone, Vec3::new(0.0, EAVES + 8.8, 0.0), 0.12, 0.4, Rgb::IRON, MAT_METAL, 0.0);
        b.push_mesh(cone, Mat4::from_translation(p), MASK_STATIC);
    }
}

/// Cellar: wine cellar (west), ossuary passage (centre) and the family crypt (east).
fn cellar(b: &mut WorldBuilder, ctx: &mut Ctx, f: &Frame, zone: ZoneId) {
    let h = H1 - SLAB;
    floor(b, f, HX0, HX1, HZ0, HZ1, 0.04, zone, Rgb::new(70, 68, 72), MAT_STONE);
    camera_ceiling(b, f, HX0, HX1, HZ0, HZ1, H1);
    let cellar_wall = STONE.scale(0.85);
    wall_along_z(b, f, HZ0, HZ1, -6.2, -5.8, 0.0, h, &[(-12.0, -9.0, 2.8)], cellar_wall);
    wall_along_z(b, f, HZ0, HZ1, 5.8, 6.2, 0.0, h, &[(-12.0, -9.0, 2.8)], cellar_wall);
    // Under the hidden library stair (the stair lands at its west end).
    wall(b, f, -20.0, -6.2, 0.0, h, -21.5, -21.1, cellar_wall, MAT_STONE);

    // Wine cellar.
    for (k, z) in [-14.0f32, -12.4, -10.8, -9.2, -3.0, -1.4].iter().enumerate() {
        b.add_prop_cyl_collided("ManorWineBarrel", build_oak_barrel(1.0 + (k % 2) as f32 * 0.1), f.at(-20.6, 0.04, *z), 0.0, 0.5, 1.1);
    }
    for z in [-6.5f32, 2.4] {
        solid(b, f, build_backbar_bottle_shelf(2.4, 2.4), -21.65, 0.04, z, FRAC_PI_2, 1.2, 2.4, 0.3);
    }
    solid(b, f, build_tavern_table(1.6, 1.0), -13.0, 0.04, -6.0, 0.3, 0.9, 0.85, 0.6);
    deco(b, f, build_candle_cluster(4), -13.0, 0.86, -6.0, 0.0);
    solid(b, f, build_wooden_crate(1.0), -10.4, 0.04, 2.6, 0.2, 0.5, 1.0, 0.5);
    solid(b, f, build_wooden_crate(0.9), -12.0, 0.04, 2.8, -0.3, 0.45, 0.9, 0.45);
    light(b, f, -13.0, 2.0, -6.0, CANDLE, 9.0, 1.0);
    light(b, f, -20.0, 2.6, -22.5, GHOST, 6.0, 0.7);

    // Ossuary passage.
    for &(x, z) in &[(-3.4f32, -18.0f32), (3.4, -18.0), (-3.4, -3.0), (3.4, -3.0)] {
        b.add_prop_cyl_collided("ManorCryptPillar", build_pillar(0.45, h, STONE), f.at(x, 0.04, z), 0.0, 0.45, h);
    }
    deco(b, f, build_ossuary_shelf(3.6), 0.0, 1.2, HZ0 + 0.3, 0.0);
    deco(b, f, build_ossuary_shelf(3.6), 0.0, 1.2, HZ1 - 0.3, PI);
    deco(b, f, build_bone_pile(0.9), 2.6, 0.04, -22.0, 0.7);
    deco(b, f, build_urn_cluster(7), -2.8, 0.04, 2.6, 0.0);
    solid(b, f, build_coffin(true), 0.0, 0.04, -14.0, 0.0, 0.5, 0.7, 1.1);
    light(b, f, 0.0, 2.6, -10.5, GHOST, 10.0, 0.9);

    // Family crypt: sarcophagi, ossuary walls, the lantern keeper's coat.
    for &x in &[10.0f32, 14.0, 18.0] {
        for &z in &[-20.0f32, -15.0] {
            solid(b, f, build_sarcophagus(Rgb::new(120, 116, 124)), x, 0.04, z, 0.0, 0.8, 1.1, 1.36);
        }
        solid(b, f, build_sarcophagus(Rgb::new(104, 100, 110)), x, 0.04, -4.5, 0.0, 0.8, 1.1, 1.36);
    }
    for &z in &[-21.0f32, -15.5, -8.0] {
        deco(b, f, build_ossuary_shelf(2.8), HX1 - 0.3, 1.2, z, -FRAC_PI_2);
    }
    for &(x, z) in &[(8.0f32, -23.2f32), (20.5, -12.6), (8.0, 2.8), (12.0, -10.2)] {
        deco(b, f, build_candle_cluster(5), x, 0.04, z, 0.0);
    }
    deco(b, f, build_bone_pile(1.1), 16.0, 0.04, 2.6, 1.9);
    chest(b, f, "Lantern Keeper's Coffer", 20.6, 0.04, -23.0, -FRAC_PI_2, LootRarity::Rare, L::Armor(ArmorId::LanternKeeperCoat), Some(L::Item(ItemId::LumenFlashbang, 3)));
    light(b, f, 14.0, 2.6, -12.0, GHOST, 13.0, 1.0);
    light(b, f, 20.0, 1.2, -22.4, CANDLE, 5.0, 0.8);
    ctx.pickup(b, "Crypt Offering", zone, f.at(14.0, 0.04, -10.2), PickupReward::Item(ItemId::RimeResin, 3));
}

/// Ground floor: grand hall, library, parlour, dining hall and kitchen.
fn ground_floor(b: &mut WorldBuilder, ctx: &mut Ctx, f: &Frame, zone: ZoneId) {
    let top = H2 - SLAB;
    let lever_a = FIRST_MANOR_SHORTCUT;
    floor(b, f, -6.0, 6.0, HZ0, HZ1, H1, zone, Rgb::new(60, 58, 66), MAT_CARVED_MARBLE);
    floor(b, f, HX0, -6.0, -21.5, HZ1, H1, zone, Rgb::new(86, 62, 46), MAT_WOOD);
    floor(b, f, -10.0, -6.0, HZ0, -21.5, H1, zone, Rgb::new(70, 52, 40), MAT_WOOD);
    floor(b, f, 6.0, HX1, HZ0, HZ1, H1, zone, Rgb::new(86, 62, 46), MAT_WOOD);
    camera_ceiling(b, f, HX0, -2.6, HZ0, HZ1, H2);
    camera_ceiling(b, f, 2.6, HX1, HZ0, HZ1, H2);

    // Partitions.
    wall_along_z(b, f, HZ0, HZ1, -6.2, -5.8, H1, top, &[(-18.0, -15.0, 3.0), (-4.0, -1.0, 3.0)], PLASTER);
    wall_along_z(b, f, HZ0, HZ1, 5.8, 6.2, H1, top, &[(-18.0, -15.0, 3.0), (-4.0, -1.0, 3.0)], PLASTER);
    wall_along_x(b, f, HX0, -6.2, -10.2, -9.8, H1, top, &[(-12.0, -9.0, 3.0)], PLASTER);
    wall_along_x(b, f, 6.2, HX1, -10.2, -9.8, H1, top, &[(9.0, 12.0, 3.0)], PLASTER);
    // The library's back wall hides the stair to the crypt behind a bookcase.
    wall(b, f, HX0, -9.2, H1, top, -21.5, -21.1, PLASTER, MAT_STONE);
    wall(b, f, -7.2, -6.2, H1, top, -21.5, -21.1, PLASTER, MAT_STONE);
    wall(b, f, -9.2, -7.2, H1 + 2.6, top, -21.5, -21.1, PLASTER.scale(0.92), MAT_STONE);
    secret_door(
        b,
        f,
        lever_a,
        build_bookcase(2.0, 2.5, 0.45, 99),
        Mat4::from_translation(f.at(-8.2, H1, -21.0)),
        Vec3::new(-9.2, H1, -21.5),
        Vec3::new(-7.2, H1 + 2.6, -20.75),
    );
    b.add_ramp_x(f.x(-20.0), f.x(-10.0), f.z(HZ0), f.z(-21.5), f.h(0.04), f.h(H1), zone, STONE.scale(0.9), 0.0, false);
    floor(b, f, HX0, -20.0, HZ0, -21.5, 0.04, zone, Rgb::new(70, 68, 72), MAT_STONE);
    light(b, f, -15.0, H1 - 0.5, -22.8, GHOST, 6.0, 0.6);

    // Grand staircase up to the gallery (balustrades on both sides) and the closet under
    // its landing.
    b.add_ramp_z(f.x(-2.5), f.x(2.5), f.z(-20.0), f.z(-6.0), f.h(H2), f.h(H1), zone, Rgb::new(70, 50, 40), 1.0, false, None);
    wall(b, f, -2.5, 2.5, H1, top, -20.4, -20.0, PLASTER, MAT_STONE);
    deco(b, f, build_rug(3.0, 9.0, Rgb::new(110, 22, 30), Rgb::new(170, 130, 60)), 0.0, H1 + 0.01, -1.0, 0.0);

    // Grand hall.
    b.add_chandelier(f.at(0.0, H3 - SLAB - 0.1, -13.0), 2.6, CANDLE, 16.0);
    b.add_chandelier(f.at(0.0, top - 0.1, 0.5), 1.2, CANDLE, 11.0);
    for &z in &[-16.0f32, -10.0, -4.0] {
        for x in [-5.2f32, 5.2] {
            let yaw = if x < 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
            if z == -16.0 || z == -4.0 {
                solid(b, f, build_suit_of_armor(), x, H1, z + 1.6 * if z < -10.0 { 1.0 } else { -1.0 }, yaw, 0.35, 2.0, 0.35);
            }
            deco(b, f, build_portrait(1.2, 1.6, (z.abs() as u32) + x.abs() as u32), x - 0.55 * x.signum(), H1 + 2.6, z, yaw);
        }
    }
    solid(b, f, build_grandfather_clock(), -5.4, H1, -10.0 + 2.6, FRAC_PI_2, 0.3, 2.4, 0.25);
    for x in [-4.4f32, 4.4] {
        deco(b, f, build_candelabra(), x, H1, 2.8, 0.0);
        light(b, f, x, H1 + 1.6, 2.8, CANDLE, 6.0, 0.8);
    }

    // Library.
    for (k, &z) in [-19.6f32, -17.2, -13.0, -10.8].iter().enumerate() {
        solid(b, f, build_bookcase(2.2, 3.2, 0.5, k as u32), HX0 + 0.3, H1, z, FRAC_PI_2, 1.1, 3.2, 0.25);
    }
    for (k, &x) in [-20.2f32, -17.8, -15.4, -13.0].iter().enumerate() {
        solid(b, f, build_bookcase(2.2, 3.2, 0.5, 10 + k as u32), x, H1, -20.82, 0.0, 1.1, 3.2, 0.25);
    }
    solid(b, f, build_tavern_table(2.4, 1.2), -14.0, H1, -15.0, 0.0, 1.2, 0.85, 0.6);
    deco(b, f, build_candle_cluster(3), -14.4, H1 + 0.86, -15.0, 0.0);
    deco(b, f, build_lectern(), -9.0, H1, -13.0, -0.6);
    for &(x, z, yaw) in &[(-14.0f32, -16.4f32, 0.0f32), (-14.0, -13.6, PI)] {
        deco(b, f, build_wooden_chair(), x, H1, z, yaw);
    }
    deco(b, f, build_rug(4.0, 3.0, Rgb::new(40, 50, 80), Rgb::new(140, 120, 70)), -14.0, H1 + 0.01, -15.0, 0.0);
    b.add_chandelier(f.at(-14.0, top - 0.1, -15.5), 1.2, CANDLE, 12.0);
    ctx.pickup(b, "Forbidden Folio", zone, f.at(-19.0, H1, -12.0), PickupReward::Item(ItemId::AshenManaPhial, 1));

    // Parlour: hearth, piano, sofas, clock.
    solid(b, f, build_tavern_hearth_fireplace(2.6, 3.8), HX0 + 0.75, H1, -3.0, FRAC_PI_2, 1.5, 3.8, 0.75);
    light(b, f, HX0 + 1.6, H1 + 0.9, -3.0, Rgb::EMBER, 9.0, 1.2);
    solid(b, f, build_grand_piano(), -11.0, H1, -6.5, 0.6, 0.85, 1.6, 0.95);
    solid(b, f, build_wooden_bench(2.2), -17.0, H1, -0.4, PI, 1.1, 0.9, 0.35);
    solid(b, f, build_wooden_bench(2.2), -17.0, H1, -5.6, 0.0, 1.1, 0.9, 0.35);
    deco(b, f, build_rug(3.6, 3.4, Rgb::new(90, 30, 40), Rgb::new(150, 120, 60)), -17.0, H1 + 0.01, -3.0, 0.0);
    deco(b, f, build_wooden_chair(), -13.0, H1, 1.5, 2.4);
    solid(b, f, build_grandfather_clock(), -7.0, H1, 3.4, PI, 0.3, 2.4, 0.25);
    deco(b, f, build_portrait(1.8, 2.4, 4), -14.0, H1 + 2.5, HZ1 - 0.06, PI);
    deco(b, f, build_mirror(1.2, 2.0), -9.5, H1 + 0.8, -9.7, 0.0);
    light(b, f, -11.0, H1 + 2.8, -6.5, GHOST, 7.0, 0.7);

    // Dining hall: the endless banquet.
    solid(b, f, build_long_table(10.0), 14.0, H1, -3.0, 0.0, 5.0, 1.0, 0.6);
    for k in 0..5 {
        let x = 10.0 + k as f32 * 2.0;
        deco(b, f, build_wooden_chair(), x, H1, -4.1, 0.0);
        deco(b, f, build_wooden_chair(), x, H1, -1.9, PI);
    }
    for x in [11.0f32, 17.0] {
        deco(b, f, build_candelabra(), x, H1 + 0.81, -3.0, 0.0);
        light(b, f, x, H1 + 1.8, -3.0, CANDLE, 7.0, 0.9);
    }
    solid(b, f, build_tavern_hearth_fireplace(2.8, 3.8), HX1 - 0.75, H1, -3.0, -FRAC_PI_2, 1.5, 3.8, 0.75);
    light(b, f, HX1 - 1.6, H1 + 0.9, -3.0, Rgb::EMBER, 9.0, 1.2);
    for &x in &[9.0f32, 14.0, 19.0] {
        deco(b, f, build_portrait(1.3, 1.7, x as u32), x, H1 + 2.6, HZ1 - 0.06, PI);
    }
    b.add_chandelier(f.at(14.0, top - 0.1, -3.0), 1.3, CANDLE, 13.0);
    chest(b, f, "Banquet Strongbox", 20.6, H1, 2.6, PI, LootRarity::Uncommon, L::SmithingMat(M::LargeIronShard, 3), Some(L::AshBundle(3200)));

    // Kitchen.
    deco(b, f, build_cauldron(Rgb::new(90, 140, 70)), 18.0, H1, -21.5, 0.0);
    b.add_brazier_collided(f.at(18.0, H1, -18.6), true, Rgb::EMBER, 8.0, 1.0);
    solid(b, f, build_tavern_table(2.4, 1.2), 12.0, H1, -17.0, 0.0, 1.2, 0.85, 0.6);
    deco(b, f, build_hanging_chains(1.6, 4), 12.0, top, -17.0, 0.0);
    for (k, z) in [-22.6f32, -21.0].iter().enumerate() {
        b.add_prop_cyl_collided("ManorKitchenBarrel", build_oak_barrel(0.9), f.at(8.0 + k as f32 * 0.2, H1, *z), 0.0, 0.45, 1.0);
    }
    solid(b, f, build_backbar_bottle_shelf(2.4, 2.2), 14.0, H1, HZ0 + 0.3, 0.0, 1.2, 2.2, 0.3);
    solid(b, f, build_wooden_crate(0.9), 20.8, H1, -12.0, 0.4, 0.45, 0.9, 0.45);
    deco(b, f, build_wooden_stool(), 10.6, H1, -15.6, 0.3);
    light(b, f, 13.0, H1 + 2.6, -17.0, CANDLE, 9.0, 0.8);
}

/// Upper floor: gallery, master bedroom (and its hidden room), nursery (and the hidden
/// servants' stair) and the ballroom (boss arena).
fn upper_floor(b: &mut WorldBuilder, ctx: &mut Ctx, f: &Frame, zone: ZoneId) {
    let top = H3 - SLAB;
    let lever_b = FIRST_MANOR_SHORTCUT + 1;
    let lever_c = FIRST_MANOR_SHORTCUT + 2;
    let boards = Rgb::new(80, 58, 44);
    // Gallery around the stairwell.
    floor(b, f, -6.0, -2.5, HZ0, HZ1, H2, zone, boards, MAT_WOOD);
    floor(b, f, 2.5, 6.0, HZ0, HZ1, H2, zone, boards, MAT_WOOD);
    floor(b, f, -2.5, 2.5, HZ0, -20.0, H2, zone, boards, MAT_WOOD);
    floor(b, f, -2.5, 2.5, -6.0, HZ1, H2, zone, boards, MAT_WOOD);
    for x0 in [-2.9f32, 2.5] {
        b.add_parapet(f.x(x0), f.x(x0 + 0.4), f.h(H2), f.z(-20.0), f.z(-6.0), 1.0, DARK_WOOD);
    }
    b.add_parapet(f.x(-2.5), f.x(2.5), f.h(H2), f.z(-6.0), f.z(-5.6), 1.0, DARK_WOOD);
    floor(b, f, HX0, -6.0, HZ0, HZ1, H2, zone, boards, MAT_WOOD);
    floor(b, f, 6.0, HX1, HZ0, HZ1, H2, ZoneId::BossArena, Rgb::new(70, 66, 80), MAT_CARVED_MARBLE);
    camera_ceiling(b, f, HX0, 6.0, HZ0, HZ1, H3);

    wall_along_z(b, f, HZ0, HZ1, -6.2, -5.8, H2, top, &[(-18.0, -15.0, 3.0), (-4.0, -1.0, 3.0)], PLASTER);
    wall_along_x(b, f, HX0, -6.2, -10.2, -9.8, H2, top, &[(-12.0, -9.0, 3.0)], PLASTER);
    // Hidden room behind the widow's portrait.
    wall(b, f, -17.5, -17.1, H2, top, HZ0, -23.0, PLASTER, MAT_STONE);
    wall(b, f, -17.5, -17.1, H2, top, -21.2, -19.1, PLASTER, MAT_STONE);
    wall(b, f, -17.5, -17.1, H2 + 2.5, top, -23.0, -21.2, PLASTER.scale(0.92), MAT_STONE);
    wall(b, f, HX0, -17.5, H2, top, -19.5, -19.1, PLASTER, MAT_STONE);
    {
        let mut panel = build_wall_block(0.3, 2.5, 1.8, PLASTER.scale(0.9), MAT_STONE);
        let mut pic = build_portrait(1.2, 1.6, 7);
        let m = Mat4::from_translation(Vec3::new(0.18, 1.35, 0.0)) * Mat4::from_rotation_y(FRAC_PI_2);
        crate::engine::mesh::transform_mesh(&mut pic, m);
        panel.extend(pic);
        secret_door(
            b,
            f,
            lever_b,
            panel,
            Mat4::from_translation(f.at(-17.3, H2, -22.1)),
            Vec3::new(-17.5, H2, -23.0),
            Vec3::new(-17.1, H2 + 2.5, -21.2),
        );
    }
    chest(b, f, "Widow's Dowry Chest", -20.6, H2, -22.6, FRAC_PI_2, LootRarity::Rare, L::Weapon(WeaponId::HollowmereRapier), Some(L::SmithingMat(M::BlackIronChunk, 2)));
    deco(b, f, build_candle_cluster(6), -21.4, H2, -20.2, 0.0);
    deco(b, f, build_mirror(0.9, 1.8), -19.8, H2 + 0.4, HZ0 + 0.05, 0.0);
    light(b, f, -19.8, H2 + 1.8, -21.8, GHOST, 5.0, 0.8);

    // Master bedroom.
    solid(b, f, build_four_poster_bed(Rgb::new(90, 20, 36)), -11.0, H2, -21.6, 0.0, 1.1, 2.5, 1.25);
    solid(b, f, build_wardrobe(), -7.2, H2, -23.4, 0.0, 0.85, 2.5, 0.4);
    deco(b, f, build_mirror(1.0, 1.9), -14.8, H2 + 0.3, -10.3, PI);
    deco(b, f, build_rug(3.4, 2.6, Rgb::new(60, 20, 30), Rgb::new(150, 120, 60)), -11.0, H2 + 0.01, -17.6, 0.0);
    deco(b, f, build_candelabra(), -8.0, H2, -19.2, 0.0);
    deco(b, f, build_doll(Rgb::new(120, 30, 40)), -12.2, H2 + 0.8, -20.4, 0.4);
    light(b, f, -8.0, H2 + 1.6, -19.2, CANDLE, 7.0, 0.8);
    deco(b, f, build_portrait(1.6, 2.2, 6), -12.0, H2 + 2.2, HZ0 + 0.06, 0.0);

    // Nursery and the servants' stair behind its wardrobe.
    wall(b, f, -19.5, -19.1, H2, top, -9.8, 2.2, PLASTER, MAT_STONE);
    wall(b, f, -19.5, -19.1, H2, top, 3.8, HZ1, PLASTER, MAT_STONE);
    wall(b, f, -19.5, -19.1, H2 + 2.4, top, 2.2, 3.8, PLASTER.scale(0.92), MAT_STONE);
    secret_door(
        b,
        f,
        lever_c,
        build_wardrobe(),
        Mat4::from_translation(f.at(-18.75, H2, 3.0)) * Mat4::from_rotation_y(FRAC_PI_2),
        Vec3::new(-19.5, H2, 2.2),
        Vec3::new(-18.4, H2 + 2.4, 3.8),
    );
    b.add_ramp_z(f.x(HX0), f.x(-19.5), f.z(-8.0), f.z(2.0), f.h(H3), f.h(H2), zone, Rgb::new(70, 52, 40), 0.0, false, None);
    for &z in &[-6.6f32, -1.4] {
        solid(b, f, build_crib(), -15.6, H2, z, FRAC_PI_2, 0.5, 1.0, 0.75);
    }
    solid(b, f, build_inn_bed(Rgb::new(120, 110, 150)), -9.0, H2, -7.6, 0.0, 0.6, 0.8, 1.1);
    deco(b, f, build_rocking_horse(), -11.5, H2, -2.0, 0.9);
    for (k, &(x, z)) in [(-16.8f32, 3.4f32), (-8.0, 3.4), (-12.6, -9.4)].iter().enumerate() {
        deco(b, f, build_doll([Rgb::new(200, 190, 210), Rgb::new(70, 90, 140), Rgb::new(150, 40, 60)][k]), x, H2, z, PI + k as f32);
    }
    deco(b, f, build_rug(3.0, 3.0, Rgb::new(80, 90, 120), Rgb::new(190, 180, 150)), -12.0, H2 + 0.01, -2.4, 0.3);
    light(b, f, -12.0, H2 + 2.8, -2.0, GHOST, 8.0, 0.7);
    ctx.pickup(b, "Lullaby Music Box", zone, f.at(-9.0, H2, 2.4), PickupReward::Ash(2600));

    // The ballroom: double height under the roof, fog gate from the gallery.
    b.add_doorway_wall_x(
        f.x(6.0),
        f.z(HZ0),
        f.z(HZ1),
        f.z(-11.8),
        f.z(-8.2),
        f.h(H2),
        EAVES - H2,
        3.6,
        0.4,
        PLASTER,
        MAT_STONE,
        None,
        Some(MANOR_BOSS_SLOT),
        None,
    );
    for &z in &[-21.0f32, -15.0, -5.0, 1.0] {
        for x in [7.4f32, HX1 - 1.4] {
            b.add_prop_cyl_collided("ManorBallroomPillar", build_pillar(0.42, EAVES - H2, Rgb::new(150, 146, 156)), f.at(x, H2, z), 0.0, 0.42, EAVES - H2);
        }
    }
    for &z in &[-19.0f32, -10.0, -1.0] {
        b.add_chandelier(f.at(14.0, EAVES + 1.5, z), 4.2, GHOST, 15.0);
    }
    for &z in &[-18.0f32, -10.0, -2.0] {
        deco(b, f, build_mirror(1.4, 3.0), HX1 - 0.08, H2 + 0.4, z, -FRAC_PI_2);
    }
    for &(x, z) in &[(8.6f32, -23.0f32), (19.4, -23.0), (8.6, 3.0), (19.4, 3.0)] {
        deco(b, f, build_candelabra(), x, H2, z, 0.0);
    }
    deco(b, f, build_grand_piano(), 18.6, H2, -22.0, PI + 0.3);
    deco(b, f, build_tapestry(3.0, 4.2, Rgb::new(40, 26, 48), Rgb::new(150, 120, 70), GHOST), 14.0, EAVES - 0.6, HZ0 + 0.02, 0.0);
}

/// Attic: sheeted furniture, old toys and the reward of the servants' stair.
fn attic(b: &mut WorldBuilder, ctx: &mut Ctx, f: &Frame, zone: ZoneId) {
    let planks = Rgb::new(78, 60, 46);
    floor(b, f, -19.5, 6.0, HZ0, HZ1, H3, zone, planks, MAT_WOOD);
    floor(b, f, HX0, -19.5, HZ0, -8.0, H3, zone, planks, MAT_WOOD);
    b.add_parapet(f.x(-19.5), f.x(-19.1), f.h(H3), f.z(-8.0), f.z(HZ1), 1.0, DARK_WOOD);
    // Rafters.
    for k in 0..7 {
        let x = -20.0 + k as f32 * 4.2;
        let mut o = Vec::new();
        push_oriented_box(&mut o, f.at(x, EAVES, HZ0), f.at(x, RIDGE - 0.4, -10.0), 0.12, 0.12, DARK_WOOD, MAT_WOOD, 0.0);
        push_oriented_box(&mut o, f.at(x, EAVES, HZ1), f.at(x, RIDGE - 0.4, -10.0), 0.12, 0.12, DARK_WOOD, MAT_WOOD, 0.0);
        push_box_bounds(&mut o, f.at(x - 0.1, EAVES + 2.4, HZ0 + 2.5), f.at(x + 0.1, EAVES + 2.6, HZ1 - 2.5), DARK_WOOD, MAT_WOOD, 0.0);
        b.push_mesh(o, Mat4::IDENTITY, MASK_STATIC);
    }
    for &(x, z, w, h, d) in &[
        (-14.0f32, -20.0f32, 1.8f32, 1.2f32, 1.0f32),
        (-8.0, -21.5, 1.2, 1.9, 0.8),
        (-2.0, -19.0, 2.2, 0.9, 1.0),
        (2.0, 0.5, 1.4, 1.4, 1.4),
        (-8.0, 1.0, 2.0, 1.0, 0.9),
        (-15.0, -2.0, 1.0, 2.0, 1.0),
    ] {
        solid(b, f, build_sheeted(w, h, d), x, H3, z, 0.0, w * 0.45, h, d * 0.45);
    }
    for (k, &(x, z)) in [(-11.0f32, -12.0f32), (3.6, -14.0), (-4.0, 2.6)].iter().enumerate() {
        solid(b, f, build_wooden_crate(1.0), x, H3, z, k as f32 * 0.5, 0.5, 1.0, 0.5);
    }
    deco(b, f, build_gibbet_cage(), -4.0, EAVES + 1.8, -10.0, 0.3);
    deco(b, f, build_rocking_horse(), 0.0, H3, -6.0, -0.8);
    for (k, &(x, z)) in [(-17.6f32, -23.4f32), (-17.0, -23.5), (4.8, 3.2)].iter().enumerate() {
        deco(b, f, build_doll(Rgb::new(170 - k as u8 * 30, 160, 190)), x, H3, z, k as f32 * 0.7);
    }
    deco(b, f, build_portrait(1.4, 1.9, 5), 5.7, H3 + 1.4, -12.0, -FRAC_PI_2);
    chest(b, f, "Attic Hope Chest", -16.0, H3, -23.0, 0.0, LootRarity::Rare, L::Weapon(WeaponId::PhantomCenser), Some(L::SmithingMat(M::PaleAshSlab, 1)));
    light(b, f, -16.0, H3 + 1.6, -22.0, CANDLE, 6.0, 0.8);
    light(b, f, -6.0, H3 + 2.2, -10.0, GHOST, 12.0, 0.7);
    ctx.pickup(b, "Moth-Eaten Satchel", zone, f.at(1.0, H3, -21.5), PickupReward::Item(ItemId::BloodResin, 3));
}

/// Gabled slate roof over the house, chimneys.
fn roof(b: &mut WorldBuilder, f: &Frame) {
    let mut o = Vec::with_capacity(64);
    let (x0, x1) = (HX0 - T - 0.6, HX1 + T + 0.6);
    let (zn, zs, zm) = (HZ0 - T - 1.0, HZ1 + T + 1.0, (HZ0 + HZ1) * 0.5);
    let e = EAVES - 0.4;
    let (a, b0, c, d) = (f.at(x0, e, zn), f.at(x1, e, zn), f.at(x1, RIDGE, zm), f.at(x0, RIDGE, zm));
    push_quad(&mut o, a, b0, c, d, SLATE, MAT_STONE, 0.0, true);
    let (a, b0, c, d) = (f.at(x1, e, zs), f.at(x0, e, zs), f.at(x0, RIDGE, zm), f.at(x1, RIDGE, zm));
    push_quad(&mut o, a, b0, c, d, SLATE, MAT_STONE, 0.0, true);
    for x in [HX0 - T, HX1 + T] {
        let (a, b0, c) = (f.at(x, EAVES, HZ0 - T), f.at(x, EAVES, HZ1 + T), f.at(x, RIDGE - 0.3, zm));
        push_quad(&mut o, a, b0, c, c, PLASTER.scale(0.9), MAT_STONE, 0.0, true);
    }
    push_oriented_box(&mut o, f.at(x0, RIDGE + 0.05, zm), f.at(x1, RIDGE + 0.05, zm), 0.2, 0.2, SLATE.scale(0.8), MAT_STONE, 0.0);
    for &(x, z) in &[(-15.0f32, -10.0f32), (13.0, -10.0), (-3.0, -16.0)] {
        push_box_bounds(&mut o, f.at(x - 0.8, RIDGE - 3.0, z - 0.7), f.at(x + 0.8, RIDGE + 2.6, z + 0.7), STONE.scale(0.9), MAT_STONE, 0.0);
        push_box_bounds(&mut o, f.at(x - 0.95, RIDGE + 2.6, z - 0.85), f.at(x + 0.95, RIDGE + 2.9, z + 0.85), STONE, MAT_STONE, 0.0);
    }
    b.push_mesh(o, Mat4::IDENTITY, MASK_STATIC);
}

/// Courtyard and gate (with the tomb), the dead garden, the family cemetery and its
/// mausoleum, and the iron fence around the estate.
fn grounds(b: &mut WorldBuilder, ctx: &mut Ctx, f: &Frame, zone: ZoneId) {
    let lever_d = FIRST_MANOR_SHORTCUT + 3;
    // Courtyard.
    b.add_prop_cyl_collided("ManorFountain", build_fountain(), f.at(0.0, 0.0, 24.0), 0.0, 3.3, 2.5);
    b.add_statue_collided(f.at(0.0, 2.5, 24.0), PI, 0.8, Rgb::new(160, 160, 168));
    light(b, f, 0.0, 4.4, 24.0, GHOST, 10.0, 0.9);
    ctx.tomb(b, "Hollowmere Gate", zone, f.at(-9.0, 0.0, 27.0), f.at(-9.0, 0.0, 29.6), 0.0);
    for x in [-4.4f32, 4.4] {
        wall(b, f, x - 0.55, x + 0.55, 0.0, 3.6, 31.0, 32.1, STONE, MAT_STONE);
        deco(b, f, build_street_lantern_post(0.9, GHOST), x, 3.6, 31.55, 0.0);
        light(b, f, x, 4.3, 31.55, GHOST, 9.0, 0.9);
    }
    for &(x, z, s) in &[(-15.0f32, 21.0f32, 4.6f32), (15.0, 27.0, 5.2), (-24.0, 28.0, 4.2), (21.0, 19.0, 4.8)] {
        b.add_dead_tree_collided(f.at(x, -0.1, z), s, x * 0.3);
    }

    // Estate fence (gate gap in the south side).
    let fence = |b: &mut WorldBuilder, xa: f32, za: f32, xb: f32, zb: f32| {
        let len = ((xb - xa).powi(2) + (zb - za).powi(2)).sqrt();
        let n = (len / 3.0).ceil().max(1.0) as usize;
        let yaw = -(zb - za).atan2(xb - xa);
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            deco(b, f, build_fence_segment(len / n as f32, true), xa + (xb - xa) * t, 0.0, za + (zb - za) * t, yaw);
        }
        let (mnx, mxx) = (xa.min(xb) - 0.1, xa.max(xb) + 0.1);
        let (mnz, mxz) = (za.min(zb) - 0.1, za.max(zb) + 0.1);
        b.walls.push(aabb(f.at(mnx, -0.5, mnz), f.at(mxx, 1.6, mxz)));
    };
    fence(b, -37.0, 31.55, -5.0, 31.55);
    fence(b, 5.0, 31.55, 37.0, 31.55);
    fence(b, -37.0, -32.5, 37.0, -32.5);
    fence(b, -37.0, -32.5, -37.0, 31.55);
    fence(b, 37.0, -32.5, 37.0, 31.55);

    // Dead garden.
    deco(b, f, build_gazebo(), -30.0, 0.0, 12.0, 0.0);
    floor(b, f, -32.6, -27.4, 9.4, 14.6, 0.3, zone, Rgb::new(136, 134, 128), MAT_MOSSY_STONE);
    for k in 0..8 {
        if k == 2 {
            continue;
        }
        let a = k as f32 * PI / 4.0;
        let p = f.at(-30.0 + a.cos() * 3.1, 0.0, 12.0 + a.sin() * 3.1);
        b.walls.push(aabb(p - Vec3::new(0.22, 0.0, 0.22), p + Vec3::new(0.22, 3.6, 0.22)));
    }
    b.add_prop_cyl_collided("ManorWell", build_stone_well(), f.at(-30.0, 0.0, -4.0), 0.0, 1.2, 1.4);
    for &(x, z, s) in &[(-31.0f32, -18.0f32, 5.6f32), (-26.0, -27.0, 4.4), (-34.0, 25.0, 4.0)] {
        b.add_dead_tree_collided(f.at(x, -0.1, z), s, z * 0.2);
    }
    let hedge = Rgb::new(40, 54, 38);
    for &(z0, z1) in &[(-22.0f32, -9.0f32), (-6.0, 6.0), (9.0, 20.0)] {
        let mut o = Vec::new();
        push_box_bounds(&mut o, f.at(-24.9, 0.0, z0), f.at(-24.1, 1.4, z1), hedge, MAT_FOLIAGE, 0.0);
        push_box_bounds(&mut o, f.at(-35.9, 0.0, z0), f.at(-35.1, 1.4, z1), hedge.scale(0.9), MAT_FOLIAGE, 0.0);
        b.push_mesh(o, Mat4::IDENTITY, MASK_STATIC);
        b.walls.push(aabb(f.at(-24.9, -0.5, z0), f.at(-24.1, 1.4, z1)));
        b.walls.push(aabb(f.at(-35.9, -0.5, z0), f.at(-35.1, 1.4, z1)));
    }
    b.add_statue_collided(f.at(-27.0, 0.0, 22.0), 0.5, 0.9, Rgb::new(130, 140, 132));
    deco(b, f, build_broken_statue(1.0, Rgb::new(120, 126, 120)), -33.0, 0.0, 1.0, 1.2);
    light(b, f, -30.0, 3.0, 12.0, GHOST, 9.0, 0.7);
    chest(b, f, "Garden Keepsake Box", -30.0, 0.3, 12.0, PI, LootRarity::Uncommon, L::SmithingMat(M::IronShard, 6), Some(L::AshBundle(2200)));

    // Family cemetery.
    let mut rng = kit::Rng::new("Hollowmere graves");
    for gx in 0..5 {
        for gz in 0..9 {
            let x = 25.5 + gx as f32 * 2.5;
            let z = -18.0 + gz as f32 * 3.0;
            if x < 27.0 && (-5.0..=1.0).contains(&z) {
                continue; // the hatch path
            }
            let p = f.at(x + rng.f() * 0.4 - 0.2, 0.0, z);
            let yaw = -FRAC_PI_2 + (rng.f() - 0.5) * 0.35;
            b.push_mesh(build_gravestone(rng.range(4) as u8, 0.9 + rng.f() * 0.3), Mat4::from_translation(p) * Mat4::from_rotation_y(yaw), MASK_STATIC);
            b.walls.push(aabb(p - Vec3::new(0.3, 0.0, 0.45), p + Vec3::new(0.3, 1.2, 0.45)));
        }
    }
    for &(x, z, s) in &[(26.0f32, -30.0f32, 5.0f32), (36.0, -6.0, 4.4), (27.5, 8.2, 4.8)] {
        b.add_dead_tree_collided(f.at(x, -0.1, z), s, x);
    }
    for &z in &[-12.0f32, 3.0] {
        deco(b, f, build_street_lantern_post(2.6, Rgb::new(140, 255, 190)), 24.2, 0.0, z, 0.0);
        light(b, f, 24.2, 2.6, z, Rgb::new(140, 255, 190), 10.0, 0.9);
    }

    // Mausoleum (door on its west face, sealed by the fourth lantern lever).
    let ms = Rgb::new(112, 110, 118);
    let (mx0, mx1, mz0, mz1, mh) = (28.0f32, 34.0f32, -30.0f32, -23.0f32, 4.2f32);
    floor(b, f, mx0, mx1, mz0, mz1, 0.14, zone, ms.scale(0.8), MAT_STONE);
    wall(b, f, mx0, mx0 + 0.5, 0.0, mh, mz0, -27.6, ms, MAT_STONE);
    wall(b, f, mx0, mx0 + 0.5, 0.0, mh, -25.4, mz1, ms, MAT_STONE);
    wall(b, f, mx0, mx0 + 0.5, 3.0, mh, -27.6, -25.4, ms.scale(0.92), MAT_STONE);
    wall(b, f, mx1 - 0.5, mx1, 0.0, mh, mz0, mz1, ms, MAT_STONE);
    wall(b, f, mx0 + 0.5, mx1 - 0.5, 0.0, mh, mz0, mz0 + 0.5, ms, MAT_STONE);
    wall(b, f, mx0 + 0.5, mx1 - 0.5, 0.0, mh, mz1 - 0.5, mz1, ms, MAT_STONE);
    b.add_ceiling_slab(f.x(mx0 - 0.3), f.x(mx1 + 0.3), f.h(mh), f.h(mh + 0.5), f.z(mz0 - 0.3), f.z(mz1 + 0.3), ms.scale(0.85));
    let mut cap = Vec::new();
    push_frustum_prism(&mut cap, f.at(31.0, mh + 0.5, -26.5), f.at(31.0, mh + 3.0, -26.5), 3.2, 0.1, 4, true, false, ms.scale(0.8), MAT_STONE, 0.0);
    b.push_mesh(cap, Mat4::IDENTITY, MASK_STATIC);
    for z in [-28.1f32, -24.9] {
        b.add_prop_cyl_collided("ManorMausoleumColumn", build_pillar(0.22, 3.4, ms.scale(1.2)), f.at(27.6, 0.0, z), 0.0, 0.24, 3.4);
    }
    secret_door(
        b,
        f,
        lever_d,
        build_wall_block(0.45, 3.0, 2.2, ms.scale(0.75), MAT_STONE),
        Mat4::from_translation(f.at(28.25, 0.0, -26.5)),
        Vec3::new(28.0, 0.0, -27.6),
        Vec3::new(28.5, 3.0, -25.4),
    );
    solid(b, f, build_sarcophagus(Rgb::new(150, 146, 156)), 31.4, 0.14, -27.6, FRAC_PI_2, 0.8, 1.1, 1.36);
    deco(b, f, build_candle_cluster(5), 29.0, 0.14, -29.0, 0.0);
    deco(b, f, build_candle_cluster(5), 33.0, 0.14, -29.0, 0.0);
    chest(b, f, "Hollowmere Family Reliquary", 32.8, 0.14, -24.4, -FRAC_PI_2, LootRarity::UltraRare, L::Cape(CapeId::Bloodmoon), Some(L::SmithingMat(M::BlackIronChunk, 3)));
    light(b, f, 31.0, 2.4, -26.5, GHOST, 6.0, 0.8);
}

// -----------------------------------------------------------------------------
// Inhabitants
// -----------------------------------------------------------------------------

/// Pale tint of the phantoms.
pub const PHANTOM_TINT: Rgb = Rgb::new(150, 210, 255);

/// The manor's dwellers: ghouls and hounds anyone can see, phantoms only the lantern
/// shows, and Lady Hollowmere in the ballroom.
pub fn manor_enemies(defeated_bosses: &[bool], out: &mut Vec<Enemy>) {
    let f = Frame::get();
    let zone = zone_at(f.at(0.0, 0.0, 0.0));
    let rot = Rgb::new(150, 140, 120);
    let solid_foe = |id: &str, a: A, x: f32, h: f32, z: f32, lv: u32, name: &str, tint: Rgb, scale: f32, power: f32| {
        Enemy::spawn_scaled(id, a, zone, f.at(x, h, z), lv, false).with_variant(name, tint, scale, power)
    };
    let ghost = |id: &str, a: A, x: f32, h: f32, z: f32, lv: u32, name: &str, scale: f32| {
        Enemy::spawn_scaled(id, a, zone, f.at(x, h, z), lv, false)
            .with_variant(name, PHANTOM_TINT, scale, 0.8)
            .with_phantom()
    };
    // Grounds.
    out.push(solid_foe("Manor_Ghoul0", A::HollowHusk, -8.0, 0.0, 16.0, 16, "Gravetender Ghoul", rot, 1.0, 1.0));
    out.push(solid_foe("Manor_Ghoul1", A::HollowHusk, 9.0, 0.0, 14.0, 16, "Gravetender Ghoul", rot, 1.05, 1.0));
    out.push(solid_foe("Manor_Hound0", A::AshHound, 3.0, 0.0, 28.0, 16, "Manor Hound", Rgb::new(90, 90, 100), 1.0, 1.0));
    out.push(ghost("Manor_Mourner0", A::RootboundWraith, 29.0, 0.0, -12.5, 17, "Weeping Mourner", 1.0));
    out.push(ghost("Manor_Mourner1", A::RootboundWraith, 31.5, 0.0, -1.5, 17, "Weeping Mourner", 1.0));
    out.push(solid_foe("Manor_Warden", A::BlackIronKnight, 30.5, 0.0, -19.5, 18, "Grave Warden", Rgb::new(80, 84, 92), 1.1, 1.3));
    out.push(ghost("Manor_Bride", A::RootboundWraith, -29.5, 0.0, 6.0, 17, "Drowned Bride", 1.05));
    out.push(solid_foe("Manor_Thorn", A::CanopySporeling, -30.0, 0.0, -11.0, 16, "Thorn Ghoul", Rgb::new(90, 110, 80), 1.0, 1.0));
    // Ground floor.
    out.push(ghost("Manor_Butler", A::BlackIronKnight, 0.0, H1, -2.0, 18, "Spectral Butler", 1.0));
    out.push(solid_foe("Manor_Flagellant", A::BloodFlagellant, 4.4, H1, -14.0, 17, "Candle Flagellant", Rgb::new(200, 160, 120), 1.0, 1.0));
    out.push(ghost("Manor_Governess", A::HollowHusk, -14.0, H1, -18.0, 17, "Weeping Governess", 1.0));
    out.push(solid_foe("Manor_Archivist", A::BoneCrossbowman, -19.0, H1, -14.6, 17, "Bone Archivist", Rgb::new(190, 180, 150), 1.0, 1.0));
    out.push(ghost("Manor_Poltergeist", A::CathedralCantor, -14.0, H1, -2.6, 18, "Poltergeist", 0.95));
    out.push(solid_foe("Manor_Glutton0", A::HollowHusk, 11.0, H1, -6.0, 17, "Gorging Ghoul", rot, 1.15, 1.1));
    out.push(solid_foe("Manor_Glutton1", A::HollowHusk, 18.0, H1, 0.6, 17, "Gorging Ghoul", rot, 1.1, 1.1));
    out.push(Enemy::spawn_scaled("Manor_Child0", A::ShadowStalker, zone, f.at(15.0, H1, -7.5), 17, false).with_variant("Hollow Child", Rgb::new(60, 60, 80), 0.75, 0.8));
    out.push(solid_foe("Manor_Cook", A::PlagueAcolyte, 15.0, H1, -18.6, 17, "Plague Cook", Rgb::new(150, 170, 110), 1.05, 1.0));
    out.push(solid_foe("Manor_Hound1", A::AshHound, 9.6, H1, -21.6, 17, "Kitchen Hound", Rgb::new(110, 90, 80), 0.95, 1.0));
    // Upper floor.
    out.push(ghost("Manor_Footman", A::BlackIronKnight, 4.2, H2, 1.0, 18, "Spectral Footman", 1.0));
    out.push(ghost("Manor_Shade", A::RootboundWraith, -12.0, H2, -15.5, 18, "Grieving Shade", 1.0));
    out.push(solid_foe("Manor_Sleeper", A::HollowHusk, -8.6, H2, -18.0, 18, "Bed-Bound Husk", rot, 1.0, 1.1));
    out.push(ghost("Manor_Child1", A::HollowHusk, -12.6, H2, -4.6, 17, "Phantom Child", 0.7));
    out.push(ghost("Manor_Child2", A::HollowHusk, -8.4, H2, 0.6, 17, "Phantom Child", 0.7));
    // Attic.
    out.push(ghost("Manor_AtticWraith", A::RootboundWraith, -8.0, H3, -14.0, 19, "Attic Wraith", 1.05));
    out.push(Enemy::spawn_scaled("Manor_Rafter", A::ShadowStalker, zone, f.at(-1.5, H3, -4.0), 19, false).with_variant("Rafter Stalker", Rgb::new(50, 50, 64), 1.0, 1.1));
    out.push(ghost("Manor_AtticMaid", A::HollowHusk, -16.0, H3, -14.5, 19, "Weeping Maid", 1.0));
    // Crypt.
    out.push(solid_foe("Manor_CellarGhoul", A::HollowHusk, -14.0, 0.04, -12.0, 18, "Cellar Ghoul", rot, 1.0, 1.1));
    out.push(ghost("Manor_Ossuary", A::RootboundWraith, 12.0, 0.04, -12.0, 19, "Ossuary Wraith", 1.0));
    out.push(ghost("Manor_CryptMourner", A::PlagueAcolyte, 16.0, 0.04, -22.0, 19, "Crypt Mourner", 1.0));
    out.push(solid_foe("Manor_CryptKeeper", A::BlackIronKnight, 16.0, 0.04, -1.5, 20, "Crypt Keeper", Rgb::new(70, 70, 86), 1.2, 1.5));

    // The Widow and her two mourning dancers.
    let dead = defeated_bosses.get(MANOR_BOSS_SLOT).copied().unwrap_or(false);
    let mut widow = Enemy::spawn_scaled("Boss_HollowmereManor", A::Syrith, ZoneId::BossArena, f.at(15.0, H2, -10.0), BOSS_LEVEL, dead)
        .with_boss_slot(MANOR_BOSS_SLOT)
        .with_title("Lady Hollowmere, the Unlit Widow")
        .with_boss_level(BOSS_LEVEL);
    widow.variant_tint = Some(Rgb::new(190, 214, 255));
    widow.variant_scale = 1.12;
    out.push(widow);
    if !dead {
        for (k, &(x, z)) in [(10.0f32, -18.0f32), (18.0, -2.0)].iter().enumerate() {
            let mut e = Enemy::spawn_scaled(&format!("Manor_Dancer{k}"), A::RootboundWraith, ZoneId::BossArena, f.at(x, H2, z), 18, false)
                .with_variant("Mourning Dancer", PHANTOM_TINT, 1.0, 0.7)
                .with_phantom();
            e.brain.alerted = false;
            out.push(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::open_world::OpenWorld;

    #[test]
    fn manor_site_is_dry_flat_and_clear_of_other_sites() {
        let pad = Pad::named(MANOR_SITE);
        let w = kit::ow();
        for &(x, z) in &[(pad.x0, pad.z0), (pad.x1, pad.z0), (pad.x0, pad.z1), (pad.x1, pad.z1), (pad.cx(), pad.cz())] {
            assert!(w.water_surface_at(x, z).is_none(), "manor pad under water at {x},{z}");
            assert!((kit::ground(x, z) - pad.y).abs() < 0.6, "manor pad not levelled at {x},{z}");
        }
        let (u, v) = OpenWorld::to_local(pad.cx(), pad.cz());
        let c = glam::Vec2::new(u, v);
        for s in w.sites() {
            if s.name != MANOR_SITE {
                assert!(s.dist(c) > 60.0, "manor too close to {}", s.name);
            }
        }
    }

    #[test]
    fn lantern_levers_sit_inside_the_estate_and_face_their_rooms() {
        let pad = Pad::named(MANOR_SITE);
        for (k, l) in lantern_levers().iter().enumerate() {
            assert_eq!(l.shortcut, FIRST_MANOR_SHORTCUT + k);
            assert!(l.pos.x > pad.x0 && l.pos.x < pad.x1 && l.pos.z > pad.z0 && l.pos.z < pad.z1);
            assert!(l.pos.y > pad.y);
        }
        let mesh = build_lantern_lever(1.0);
        assert!(!mesh.is_empty() && mesh.iter().all(|t| t.v.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn manor_furniture_meshes_are_finite() {
        let meshes = [
            build_bookcase(2.0, 3.0, 0.5, 3),
            build_grandfather_clock(),
            build_grand_piano(),
            build_four_poster_bed(Rgb::BLOOD),
            build_wardrobe(),
            build_portrait(1.2, 1.6, 2),
            build_long_table(8.0),
            build_sheeted(1.5, 1.2, 1.0),
            build_mirror(1.0, 2.0),
            build_suit_of_armor(),
            build_crib(),
            build_rocking_horse(),
            build_doll(Rgb::BLOOD),
            build_window(1.3, 2.2, true),
            build_fountain(),
            build_gazebo(),
        ];
        for (k, m) in meshes.iter().enumerate() {
            assert!(m.len() >= 8, "mesh {k} too small");
            for t in m {
                assert!(t.v.iter().all(|v| v.is_finite()), "mesh {k} has a non-finite vertex");
            }
        }
    }

    /// Straight-leg walk with the real player movement and gravity (see `world_regions`).
    fn walk(world: &crate::game::world3d::World3D, start: Vec3, pts: &[Vec3], unlocked: &[bool], label: &str) -> Vec3 {
        let defeated = [false; crate::game::save::BOSS_COUNT];
        let dt = 1.0f32 / 60.0;
        let mut p = start;
        let mut vel_y = 0.0f32;
        let mut t = 0.0f32;
        for (wi, goal) in pts.iter().enumerate() {
            let mut stuck = 0;
            let mut best = f32::INFINITY;
            loop {
                let to = Vec3::new(goal.x - p.x, 0.0, goal.z - p.z);
                let d = to.length();
                if d < 0.6 {
                    break;
                }
                let step = to / d * (5.0 * dt).min(d);
                let (np, _z, _hit, walked_off) = world.move_actor_player(p, step, 0.4, unlocked, &defeated, &[], t);
                p = np;
                match world.sample_ground_normal_range(p.x, p.y, p.z, -60.0, 0.82, unlocked, &[], Some(t)) {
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
                    None => panic!("{label}: no ground under {p:?} (leg {wi})"),
                }
                t += dt;
                if d < best - 0.02 {
                    best = d;
                    stuck = 0;
                } else {
                    stuck += 1;
                    assert!(stuck < 240, "{label}: stuck at {p:?} heading to leg {wi} {goal:?}");
                }
            }
        }
        p
    }

    #[test]
    fn manor_routes_and_secret_passages_are_walkable() {
        use crate::game::save::SHORTCUT_COUNT;
        let world = crate::game::world3d::World3D::build();
        let f = Frame::get();
        let locked = [false; SHORTCUT_COUNT];
        let open = [true; SHORTCUT_COUNT];
        let at = |x: f32, h: f32, z: f32| f.at(x, h, z);
        // Gate -> front stairs -> hall -> grand staircase -> gallery -> ballroom fog gate.
        let end = walk(
            &world,
            at(0.0, 0.0, 30.0),
            &[at(5.2, 0.0, 28.6), at(5.2, 0.0, 20.0), at(0.0, 0.0, 19.5), at(0.0, H1, 6.0), at(0.0, H1, 0.0), at(0.0, H1, -5.0), at(0.0, H2, -21.0), at(4.2, H2, -21.0), at(4.2, H2, -10.0)],
            &locked,
            "front door to ballroom",
        );
        assert!((end.y - f.h(H2)).abs() < 0.3, "gallery at {end:?}");
        let alive = [false; crate::game::save::BOSS_COUNT];
        assert!(world.point_intersects_solid_wall(at(6.0, H2, -10.0), 0.4, &locked, &alive, &[]), "ballroom fog gate open");
        // Locked: the library bookcase holds.
        assert!(world.point_intersects_solid_wall(at(-8.2, H1, -21.3), 0.4, &locked, &alive, &[]), "bookcase open while locked");
        // Library bookcase -> crypt stair -> wine cellar -> ossuary -> crypt -> hatch -> cemetery.
        let end = walk(
            &world,
            at(0.0, H1, -2.0),
            &[
                at(-4.0, H1, -3.0),
                at(-4.0, H1, -16.5),
                at(-9.0, H1, -16.5),
                at(-8.2, H1, -19.5),
                at(-8.2, H1, -22.7),
                at(-10.6, H1, -22.75),
                at(-21.0, 0.04, -22.75),
                at(-21.0, 0.04, -19.0),
                at(-16.0, 0.04, -10.5),
                at(0.0, 0.04, -10.5),
                at(11.6, 0.04, -10.5),
                at(20.6, 0.04, -2.0),
                at(24.4, 0.0, -2.0),
            ],
            &open,
            "library to cemetery",
        );
        assert!((end.y - f.h(0.0)).abs() < 0.4, "cemetery at {end:?}");
        // Nursery wardrobe -> servants' stair -> attic.
        let end = walk(
            &world,
            at(0.0, H2, -21.0),
            &[at(-4.2, H2, -21.0), at(-4.2, H2, -2.5), at(-10.0, H2, -2.5), at(-17.6, H2, 3.0), at(-20.75, H2, 3.0), at(-20.75, H3, -9.0), at(-15.0, H3, -9.0), at(-15.0, H3, -20.0)],
            &open,
            "servants' stair",
        );
        assert!((end.y - f.h(H3)).abs() < 0.3, "attic at {end:?}");
        // Widow's portrait -> hidden room.
        let end = walk(
            &world,
            at(-4.2, H2, -16.5),
            &[at(-14.0, H2, -16.5), at(-16.0, H2, -22.1), at(-19.2, H2, -22.1)],
            &open,
            "hidden room",
        );
        assert!((end.y - f.h(H2)).abs() < 0.3);
        // Courtyard -> cemetery -> mausoleum.
        let end = walk(
            &world,
            at(0.0, 0.0, 29.0),
            &[at(12.0, 0.0, 12.0), at(24.2, 0.0, 10.0), at(24.2, 0.0, -22.0), at(26.4, 0.0, -26.5), at(29.6, 0.14, -26.5), at(30.0, 0.14, -24.4)],
            &open,
            "mausoleum",
        );
        assert!((end.y - f.h(0.14)).abs() < 0.3);
        // Every chest of the manor stands on a floor, clear of walls.
        let broken = [true; crate::game::save::DESTROYABLE_WALL_COUNT];
        let pad = Pad::named(MANOR_SITE);
        for ch in world.chests.iter().filter(|c| c.pos.x > pad.x0 && c.pos.x < pad.x1 && c.pos.z > pad.z0 && c.pos.z < pad.z1) {
            assert!(!world.point_intersects_solid_wall(ch.pos, 0.45, &open, &alive, &broken), "{} in a wall", ch.name);
        }
    }

    #[test]
    fn manor_has_phantoms_and_plain_foes_and_one_boss() {
        let mut out = Vec::new();
        manor_enemies(&[false; crate::game::save::BOSS_COUNT], &mut out);
        let phantoms = out.iter().filter(|e| e.phantom).count();
        let plain = out.iter().filter(|e| !e.phantom && e.boss_slot.is_none()).count();
        assert!(phantoms >= 8 && plain >= 8, "{phantoms} phantoms, {plain} plain foes");
        assert_eq!(out.iter().filter(|e| e.boss_slot == Some(MANOR_BOSS_SLOT)).count(), 1);
        assert!(out.iter().filter(|e| e.phantom).all(|e| !e.illuminated && !e.targetable));
    }
}
