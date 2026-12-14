//! Procedural 3D art, nature, fire, bridge, climbing, town architecture, and
//! tavern/bar furniture mesh library for Ash & Iron.

use crate::engine::mesh::{
    push_box as push_box_half, push_box_bounds, push_frustum_prism as mesh_push_frustum_prism, push_octahedron,
    push_oriented_box, push_quad,
};
use crate::engine::renderer3d::{
    Triangle3D, MAT_CLOTH, MAT_DIRT_PATH, MAT_EMISSIVE, MAT_FOLIAGE, MAT_GLASS, MAT_GRASS,
    MAT_LAVA, MAT_METAL, MAT_SNOW, MAT_STONE, MAT_WET_STONE, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use glam::Vec3;
use std::f32::consts::TAU;

/// Box centred on `center` with FULL `size` (every builder of this library gives whole
/// widths, heights and depths; `mesh::push_box` takes half extents).
#[inline]
fn push_box(out: &mut Vec<Triangle3D>, center: Vec3, size: Vec3, color: Rgb, material: u8, emissive: f32) {
    push_box_half(out, center, size * 0.5, color, material, emissive);
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn push_frustum_prism(
    out: &mut Vec<Triangle3D>,
    p0: Vec3,
    p1: Vec3,
    r0: f32,
    r1: f32,
    sides: usize,
    color: Rgb,
    material: u8,
    emissive: f32,
    cap_bot: bool,
    cap_top: bool,
) {
    mesh_push_frustum_prism(out, p0, p1, r0, r1, sides, cap_bot, cap_top, color, material, emissive);
}

// ============================================================================
// 1. Trees, Nature & Terrain Art
// ============================================================================

/// Lush gnarled ancient oak tree with roots, branching limbs & layered canopy.
pub fn build_ancient_oak_tree(scale: f32, leaf_col: Rgb, seed: u32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(96);
    let s = scale.clamp(0.6, 2.5);
    let bark = Rgb::new(72, 52, 36);
    let dark_bark = Rgb::new(52, 38, 26);

    // Flared root buttresses
    for i in 0..4 {
        let ang = (i as f32) * (TAU / 4.0) + (seed as f32) * 0.45;
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        push_oriented_box(
            &mut tris,
            dir * (0.28 * s) + Vec3::new(0.0, 0.85 * s, 0.0),
            dir * (0.95 * s) + Vec3::new(0.0, 0.02, 0.0),
            0.22 * s,
            0.28 * s,
            dark_bark,
            MAT_WOOD,
            0.0,
        );
    }

    // Tapered trunk
    let trunk_h = 3.6 * s;
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, trunk_h, 0.0),
        0.48 * s,
        0.28 * s,
        6,
        bark,
        MAT_WOOD,
        0.0,
        true,
        true,
    );

    // 4 angled limbs + layered foliage clusters
    let leaf_hi = Rgb::new(
        leaf_col.r.saturating_add(18),
        leaf_col.g.saturating_add(24),
        leaf_col.b.saturating_add(10),
    );
    let leaf_lo = Rgb::new(
        leaf_col.r.saturating_sub(18),
        leaf_col.g.saturating_sub(16),
        leaf_col.b.saturating_sub(10),
    );

    for i in 0..4 {
        let ang = (i as f32) * (TAU / 4.0) + 0.35 + (seed as f32) * 0.7;
        let reach = (1.65 + (i % 2) as f32 * 0.35) * s;
        let tip = Vec3::new(ang.cos() * reach, trunk_h + (1.3 + (i % 2) as f32 * 0.4) * s, ang.sin() * reach);
        push_oriented_box(
            &mut tris,
            Vec3::new(0.0, trunk_h * 0.82, 0.0),
            tip,
            0.18 * s,
            0.18 * s,
            bark,
            MAT_WOOD,
            0.0,
        );
        let col = if i % 2 == 0 { leaf_col } else { leaf_lo };
        push_octahedron(&mut tris, tip, 1.55 * s, 1.15 * s, col, MAT_FOLIAGE, 0.0);
    }
    // Crown canopy
    push_octahedron(
        &mut tris,
        Vec3::new(0.0, trunk_h + 2.2 * s, 0.0),
        2.1 * s,
        1.55 * s,
        leaf_hi,
        MAT_FOLIAGE,
        0.0,
    );
    tris
}

/// Lakeside weeping willow with curved trunk and cascading foliage curtains.
pub fn build_weeping_willow_tree(scale: f32, leaf_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(88);
    let s = scale.clamp(0.7, 2.2);
    let bark = Rgb::new(62, 50, 38);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.35 * s, 3.4 * s, 0.2 * s),
        0.44 * s,
        0.26 * s,
        6,
        bark,
        MAT_WOOD,
        0.0,
        true,
        true,
    );
    let crown = Vec3::new(0.35 * s, 4.4 * s, 0.2 * s);
    push_octahedron(&mut tris, crown, 2.2 * s, 1.3 * s, leaf_col, MAT_FOLIAGE, 0.0);

    // Draping willow frond curtains (double-sided quads)
    for i in 0..8 {
        let ang = (i as f32) * (TAU / 8.0);
        let r = 1.85 * s;
        let p_top = crown + Vec3::new(ang.cos() * r, 0.1 * s, ang.sin() * r);
        let tang = Vec3::new(-ang.sin(), 0.0, ang.cos()) * (0.42 * s);
        let drop = (2.6 + (i % 3) as f32 * 0.35) * s;
        let a = p_top - tang;
        let b = p_top + tang;
        let c = p_top + tang * 0.55 - Vec3::new(0.0, drop, 0.0);
        let d = p_top - tang * 0.55 - Vec3::new(0.0, drop, 0.0);
        push_quad(&mut tris, a, b, c, d, leaf_col, MAT_FOLIAGE, 0.0, true);
    }
    tris
}

/// Multi-tiered lush or snow-dusted alpine conifer pine.
pub fn build_lush_pine_tree(scale: f32, snow_cap: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(72);
    let s = scale.clamp(0.6, 2.6);
    let bark = Rgb::new(64, 46, 32);
    let needle = if snow_cap {
        Rgb::new(38, 66, 54)
    } else {
        Rgb::new(36, 78, 44)
    };
    let tip_col = if snow_cap {
        Rgb::new(210, 224, 240)
    } else {
        Rgb::new(48, 96, 52)
    };
    let tip_mat = if snow_cap { MAT_SNOW } else { MAT_FOLIAGE };

    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, 2.0 * s, 0.0),
        0.28 * s,
        0.18 * s,
        5,
        bark,
        MAT_WOOD,
        0.0,
        true,
        true,
    );

    let tiers = [
        (1.4 * s, 3.6 * s, 1.85 * s, needle, MAT_FOLIAGE),
        (2.8 * s, 5.0 * s, 1.45 * s, needle, MAT_FOLIAGE),
        (4.1 * s, 6.2 * s, 1.05 * s, tip_col, tip_mat),
        (5.3 * s, 7.2 * s, 0.62 * s, tip_col, tip_mat),
    ];
    for (y0, y1, r, col, mat) in tiers {
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, y0, 0.0),
            Vec3::new(0.0, y1, 0.0),
            r,
            0.0,
            6,
            col,
            mat,
            0.0,
            true,
            false,
        );
    }
    tris
}

/// Charred volcanic ash tree with twisted limbs & glowing ember knots.
pub fn build_charred_ash_tree(scale: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(52);
    let s = scale.clamp(0.7, 2.2);
    let char_col = Rgb::new(34, 30, 32);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.15 * s, 3.4 * s, -0.1 * s),
        0.38 * s,
        0.16 * s,
        5,
        char_col,
        MAT_WOOD,
        0.0,
        true,
        true,
    );
    for i in 0..3 {
        let ang = (i as f32) * (TAU / 3.0) + 0.5;
        let tip = Vec3::new(ang.cos() * 1.5 * s, (4.2 + i as f32 * 0.45) * s, ang.sin() * 1.5 * s);
        push_oriented_box(
            &mut tris,
            Vec3::new(0.1 * s, 2.7 * s, -0.05 * s),
            tip,
            0.13 * s,
            0.13 * s,
            char_col,
            MAT_WOOD,
            0.0,
        );
        push_octahedron(&mut tris, tip, 0.16 * s, 0.18 * s, Rgb::EMBER, MAT_EMISSIVE, 1.15);
    }
    tris
}

/// Non-colliding crossed grass tuft cluster (lightweight ~10–14 tris).
pub fn build_grass_tuft_cluster(spread: f32, height: f32, col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(14);
    let sp = spread.max(0.25);
    let h = height.max(0.25);
    let blades = [
        (0.0f32, 0.0f32, 0.0f32, 1.0f32),
        (sp * 0.45, sp * 0.25, 1.05, 0.85),
        (-sp * 0.42, sp * 0.30, 2.15, 0.90),
        (sp * 0.15, -sp * 0.45, 0.52, 0.78),
        (-sp * 0.35, -sp * 0.28, 1.68, 0.82),
    ];
    for (ox, oz, ang, hs) in blades {
        let bh = h * hs;
        let dx = ang.cos() * (0.22 * sp);
        let dz = ang.sin() * (0.22 * sp);
        let p0 = Vec3::new(ox - dx, 0.0, oz - dz);
        let p1 = Vec3::new(ox + dx, 0.0, oz + dz);
        let tip = Vec3::new(ox + dz * 0.35, bh, oz - dx * 0.35);
        tris.push(Triangle3D {
            v: [p0, p1, tip],
            color: col,
            emissive: 0.0,
            material: MAT_GRASS,
            double_sided: true,
        });
    }
    tris
}

/// Tall lakeside marsh reeds & cattails.
pub fn build_tall_reeds(height: f32, col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(20);
    let h = height.max(0.8);
    let head = Rgb::new(94, 58, 36);
    for i in 0..5 {
        let ang = (i as f32) * (TAU / 5.0);
        let r = 0.22 + (i % 2) as f32 * 0.14;
        let base = Vec3::new(ang.cos() * r, 0.0, ang.sin() * r);
        let top = base + Vec3::new(ang.cos() * 0.12, h * (0.85 + (i % 3) as f32 * 0.1), ang.sin() * 0.12);
        push_oriented_box(&mut tris, base, top, 0.045, 0.045, col, MAT_GRASS, 0.0);
        if i % 2 == 0 {
            push_box(&mut tris, top - Vec3::new(0.0, 0.18, 0.0), Vec3::new(0.09, 0.24, 0.09), head, MAT_WOOD, 0.0);
        }
    }
    tris
}

/// Woodland fern bush / low shrub.
pub fn build_fern_bush(scale: f32, col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(16);
    let s = scale.clamp(0.4, 2.0);
    for i in 0..6 {
        let ang = (i as f32) * (TAU / 6.0);
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let side = Vec3::new(-ang.sin(), 0.0, ang.cos()) * (0.24 * s);
        let p0 = Vec3::new(0.0, 0.05, 0.0) - side * 0.4;
        let p1 = Vec3::new(0.0, 0.05, 0.0) + side * 0.4;
        let tip = dir * (0.95 * s) + Vec3::new(0.0, 0.55 * s, 0.0);
        tris.push(Triangle3D {
            v: [p0, p1, tip],
            color: col,
            emissive: 0.0,
            material: MAT_FOLIAGE,
            double_sided: true,
        });
    }
    tris
}

/// Small meadow wildflower patch.
pub fn build_wildflower_patch(col_a: Rgb, col_b: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(16);
    let pts = [
        (0.0, 0.0, col_a),
        (0.35, 0.22, col_b),
        (-0.30, 0.28, col_a),
        (0.18, -0.34, col_b),
    ];
    for (x, z, c) in pts {
        push_octahedron(&mut tris, Vec3::new(x, 0.28, z), 0.11, 0.09, c, MAT_FOLIAGE, 0.15);
    }
    tris
}

/// Faceted mossy boulder.
pub fn build_mossy_boulder(rx: f32, ry: f32, rz: f32, stone_col: Rgb, moss_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(28);
    push_box(
        &mut tris,
        Vec3::new(0.0, ry * 0.45, 0.0),
        Vec3::new(rx * 1.6, ry * 0.9, rz * 1.6),
        stone_col,
        MAT_STONE,
        0.0,
    );
    push_octahedron(
        &mut tris,
        Vec3::new(0.0, ry * 0.92, 0.0),
        rx.max(rz) * 0.78,
        ry * 0.36,
        moss_col,
        MAT_GRASS,
        0.0,
    );
    tris
}

/// Fallen woodland log with mossy top.
pub fn build_fallen_log(len: f32, radius: f32, moss_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let bark = Rgb::new(66, 48, 34);
    let hl = len * 0.5;
    push_frustum_prism(
        &mut tris,
        Vec3::new(-hl, radius, 0.0),
        Vec3::new(hl, radius * 0.92, 0.0),
        radius,
        radius * 0.85,
        6,
        bark,
        MAT_WOOD,
        0.0,
        true,
        true,
    );
    push_box(
        &mut tris,
        Vec3::new(0.0, radius * 1.85, 0.0),
        Vec3::new(len * 0.65, radius * 0.22, radius * 0.9),
        moss_col,
        MAT_GRASS,
        0.0,
    );
    tris
}

/// Jagged stepped cliff outcrop to break up flat vertical walls.
pub fn build_cliff_outcrop(w: f32, h: f32, d: f32, rock_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(40);
    let dark = Rgb::new(
        rock_col.r.saturating_sub(14),
        rock_col.g.saturating_sub(14),
        rock_col.b.saturating_sub(12),
    );
    push_box(&mut tris, Vec3::new(0.0, h * 0.32, 0.0), Vec3::new(w, h * 0.64, d), rock_col, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(w * 0.14, h * 0.72, -d * 0.08), Vec3::new(w * 0.68, h * 0.56, d * 0.72), dark, MAT_STONE, 0.0);
    push_frustum_prism(
        &mut tris,
        Vec3::new(-w * 0.18, h * 0.52, d * 0.1),
        Vec3::new(-w * 0.14, h * 1.05, d * 0.05),
        w.min(d) * 0.36,
        w.min(d) * 0.12,
        5,
        rock_col,
        MAT_STONE,
        0.0,
        false,
        true,
    );
    tris
}

// ============================================================================
// 2. Fires, Torches & Lighting Art
// ============================================================================

/// Wrought-iron wall torch sconce with glowing flame tip (extends in +Z).
pub fn build_wall_torch_sconce(iron_col: Rgb, flame_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let wood = Rgb::new(82, 54, 34);
    push_box(&mut tris, Vec3::new(0.0, 0.0, 0.04), Vec3::new(0.18, 0.36, 0.08), iron_col, MAT_METAL, 0.0);
    push_oriented_box(
        &mut tris,
        Vec3::new(0.0, -0.05, 0.06),
        Vec3::new(0.0, 0.52, 0.42),
        0.08,
        0.08,
        wood,
        MAT_WOOD,
        0.0,
    );
    push_octahedron(&mut tris, Vec3::new(0.0, 0.68, 0.45), 0.14, 0.24, flame_col, MAT_EMISSIVE, 1.45);
    tris
}

/// Tall standing iron road/courtyard torch.
pub fn build_standing_iron_torch(height: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(36);
    let iron = Rgb::new(56, 58, 66);
    let h = height.max(1.4);
    push_frustum_prism(&mut tris, Vec3::ZERO, Vec3::new(0.0, 0.18, 0.0), 0.34, 0.16, 6, iron, MAT_METAL, 0.0, true, true);
    push_frustum_prism(&mut tris, Vec3::new(0.0, 0.18, 0.0), Vec3::new(0.0, h, 0.0), 0.07, 0.06, 5, iron, MAT_METAL, 0.0, false, true);
    push_frustum_prism(&mut tris, Vec3::new(0.0, h - 0.12, 0.0), Vec3::new(0.0, h + 0.18, 0.0), 0.12, 0.26, 6, iron, MAT_METAL, 0.0, true, false);
    push_octahedron(&mut tris, Vec3::new(0.0, h + 0.34, 0.0), 0.20, 0.34, Rgb::EMBER, MAT_EMISSIVE, 1.5);
    tris
}

/// Town streetlamp post with curved iron arm and warm glowing lantern.
pub fn build_street_lantern_post(height: f32, glass_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(44);
    let iron = Rgb::new(48, 52, 58);
    let h = height.max(2.6);
    push_box(&mut tris, Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.38, 0.4, 0.38), iron, MAT_METAL, 0.0);
    push_frustum_prism(&mut tris, Vec3::new(0.0, 0.4, 0.0), Vec3::new(0.0, h, 0.0), 0.09, 0.065, 6, iron, MAT_METAL, 0.0, false, true);
    push_oriented_box(&mut tris, Vec3::new(0.0, h - 0.15, 0.0), Vec3::new(0.0, h + 0.18, 0.72), 0.07, 0.07, iron, MAT_METAL, 0.0);
    // Hanging warm glass lantern
    push_box(&mut tris, Vec3::new(0.0, h - 0.12, 0.72), Vec3::new(0.34, 0.08, 0.34), iron, MAT_METAL, 0.0);
    push_box(&mut tris, Vec3::new(0.0, h - 0.34, 0.72), Vec3::new(0.26, 0.36, 0.26), glass_col, MAT_GLASS, 1.35);
    push_box(&mut tris, Vec3::new(0.0, h - 0.55, 0.72), Vec3::new(0.30, 0.07, 0.30), iron, MAT_METAL, 0.0);
    tris
}

/// Stone-ringed wilderness/camp campfire with crossed logs & blazing core.
pub fn build_campfire(scale: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);
    let s = scale.clamp(0.6, 2.0);
    let stone = Rgb::new(98, 96, 94);
    let log = Rgb::new(62, 42, 28);
    for i in 0..8 {
        let ang = (i as f32) * (TAU / 8.0);
        let p = Vec3::new(ang.cos() * 0.78 * s, 0.12 * s, ang.sin() * 0.78 * s);
        push_box(&mut tris, p, Vec3::new(0.26 * s, 0.24 * s, 0.26 * s), stone, MAT_STONE, 0.0);
    }
    for i in 0..3 {
        let ang = (i as f32) * (TAU / 3.0);
        let d = Vec3::new(ang.cos(), 0.0, ang.sin());
        push_oriented_box(
            &mut tris,
            d * (0.62 * s) + Vec3::new(0.0, 0.08 * s, 0.0),
            -d * (0.28 * s) + Vec3::new(0.0, 0.44 * s, 0.0),
            0.13 * s,
            0.13 * s,
            log,
            MAT_WOOD,
            0.0,
        );
    }
    push_octahedron(&mut tris, Vec3::new(0.0, 0.45 * s, 0.0), 0.36 * s, 0.52 * s, Rgb::EMBER, MAT_EMISSIVE, 1.6);
    push_octahedron(&mut tris, Vec3::new(0.0, 0.65 * s, 0.0), 0.20 * s, 0.36 * s, Rgb::GOLD, MAT_EMISSIVE, 1.8);
    tris
}

/// Tavern stone hearth fireplace with mantle, roaring fire, and chimney breast.
pub fn build_tavern_hearth_fireplace(width: f32, height: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(68);
    let w = width.max(2.4);
    let h = height.max(3.6);
    let stone = Rgb::new(104, 98, 92);
    let dark = Rgb::new(52, 48, 46);
    let timber = Rgb::new(76, 48, 28);

    // Hearth base slab + back + left/right cheeks
    push_box(&mut tris, Vec3::new(0.0, 0.12, 0.0), Vec3::new(w + 0.4, 0.24, 1.35), stone, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 1.1, -0.48), Vec3::new(w, 2.0, 0.36), dark, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(-w * 0.40, 1.1, 0.05), Vec3::new(w * 0.22, 2.0, 1.1), stone, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(w * 0.40, 1.1, 0.05), Vec3::new(w * 0.22, 2.0, 1.1), stone, MAT_STONE, 0.0);
    // Timber mantlepiece + tapering chimney breast
    push_box(&mut tris, Vec3::new(0.0, 2.18, 0.18), Vec3::new(w + 0.5, 0.24, 1.25), timber, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 2.3 + (h - 2.3) * 0.5, -0.15), Vec3::new(w * 0.72, h - 2.3, 0.85), stone, MAT_STONE, 0.0);
    // Logs + roaring hearth flame
    push_box(&mut tris, Vec3::new(0.0, 0.34, -0.05), Vec3::new(w * 0.45, 0.18, 0.36), Rgb::new(56, 36, 22), MAT_WOOD, 0.0);
    push_octahedron(&mut tris, Vec3::new(0.0, 0.72, -0.02), w * 0.26, 0.58, Rgb::EMBER, MAT_EMISSIVE, 1.7);
    push_octahedron(&mut tris, Vec3::new(0.0, 0.88, 0.02), w * 0.14, 0.38, Rgb::GOLD, MAT_EMISSIVE, 1.9);
    tris
}

/// Chain-suspended tavern/dungeon hanging lantern (extends down from origin).
pub fn build_hanging_lantern(chain_len: f32, glass_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(28);
    let iron = Rgb::new(52, 54, 60);
    let cl = chain_len.max(0.4);
    push_box(&mut tris, Vec3::new(0.0, -cl * 0.5, 0.0), Vec3::new(0.05, cl, 0.05), iron, MAT_METAL, 0.0);
    push_box(&mut tris, Vec3::new(0.0, -cl - 0.06, 0.0), Vec3::new(0.32, 0.08, 0.32), iron, MAT_METAL, 0.0);
    push_box(&mut tris, Vec3::new(0.0, -cl - 0.28, 0.0), Vec3::new(0.24, 0.36, 0.24), glass_col, MAT_GLASS, 1.35);
    push_box(&mut tris, Vec3::new(0.0, -cl - 0.48, 0.0), Vec3::new(0.28, 0.07, 0.28), iron, MAT_METAL, 0.0);
    tris
}

/// Grand town-square / siege beacon bonfire pyre.
pub fn build_bonfire_pyre(scale: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(56);
    let s = scale.clamp(0.7, 2.2);
    let stone = Rgb::new(88, 86, 90);
    push_frustum_prism(&mut tris, Vec3::ZERO, Vec3::new(0.0, 0.55 * s, 0.0), 1.35 * s, 1.15 * s, 8, stone, MAT_STONE, 0.0, true, true);
    push_frustum_prism(&mut tris, Vec3::new(0.0, 0.55 * s, 0.0), Vec3::new(0.0, 1.35 * s, 0.0), 0.85 * s, 0.25 * s, 6, Rgb::new(52, 36, 24), MAT_WOOD, 0.0, false, true);
    push_octahedron(&mut tris, Vec3::new(0.0, 1.45 * s, 0.0), 0.62 * s, 0.98 * s, Rgb::EMBER, MAT_EMISSIVE, 1.8);
    push_octahedron(&mut tris, Vec3::new(0.0, 1.75 * s, 0.0), 0.34 * s, 0.62 * s, Rgb::GOLD, MAT_EMISSIVE, 2.0);
    tris
}

/// Clustered wax candles with tiny glowing wicks for tables, bars & altars.
pub fn build_candle_cluster(count: usize) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(count * 14);
    let wax = Rgb::new(225, 214, 188);
    let n = count.clamp(1, 5);
    for i in 0..n {
        let ang = (i as f32) * (TAU / n as f32);
        let r = if n == 1 { 0.0 } else { 0.11 };
        let h = 0.18 + (i % 3) as f32 * 0.08;
        let x = ang.cos() * r;
        let z = ang.sin() * r;
        push_box(&mut tris, Vec3::new(x, h * 0.5, z), Vec3::new(0.06, h, 0.06), wax, MAT_STONE, 0.0);
        push_octahedron(&mut tris, Vec3::new(x, h + 0.06, z), 0.04, 0.07, Rgb::GOLD, MAT_EMISSIVE, 1.6);
    }
    tris
}

// ============================================================================
// 3. Town Architecture, Bridges & Climbing Art
// ============================================================================

/// Roof, gable, timber trim, chimney, porch & glowing mullioned windows for an
/// enterable medieval house or tavern (walls & doorway are placed with exact
/// colliding slabs by `WorldBuilder::add_enterable_building`).
pub fn build_pitched_roof_and_details(
    w: f32,
    d: f32,
    wall_h: f32,
    roof_h: f32,
    roof_col: Rgb,
    timber_col: Rgb,
    has_chimney: bool,
    has_tavern_sign: bool,
) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(96);
    let hw = w * 0.5 + 0.55;
    let hd = d * 0.5 + 0.55;
    let eave_y = wall_h;
    let ridge_y = wall_h + roof_h;

    // Two sloped roof planes (ridge along X)
    let fl = Vec3::new(-hw, eave_y, hd);
    let fr = Vec3::new(hw, eave_y, hd);
    let bl = Vec3::new(-hw, eave_y, -hd);
    let br = Vec3::new(hw, eave_y, -hd);
    let rl = Vec3::new(-hw, ridge_y, 0.0);
    let rr = Vec3::new(hw, ridge_y, 0.0);

    push_quad(&mut tris, fl, fr, rr, rl, roof_col, MAT_WOOD, 0.0, true);
    push_quad(&mut tris, br, bl, rl, rr, roof_col, MAT_WOOD, 0.0, true);

    // Gable end triangles (left & right)
    tris.push(Triangle3D {
        v: [Vec3::new(-w * 0.5, eave_y, -d * 0.5), Vec3::new(-w * 0.5, eave_y, d * 0.5), Vec3::new(-w * 0.5, ridge_y, 0.0)],
        color: timber_col,
        emissive: 0.0,
        material: MAT_WOOD,
        double_sided: true,
    });
    tris.push(Triangle3D {
        v: [Vec3::new(w * 0.5, eave_y, d * 0.5), Vec3::new(w * 0.5, eave_y, -d * 0.5), Vec3::new(w * 0.5, ridge_y, 0.0)],
        color: timber_col,
        emissive: 0.0,
        material: MAT_WOOD,
        double_sided: true,
    });

    // Corner half-timber framing beams
    for sx in [-1.0f32, 1.0] {
        for sz in [-1.0f32, 1.0] {
            push_box(
                &mut tris,
                Vec3::new(sx * (w * 0.5 + 0.04), wall_h * 0.5, sz * (d * 0.5 + 0.04)),
                Vec3::new(0.28, wall_h, 0.28),
                timber_col,
                MAT_WOOD,
                0.0,
            );
        }
    }
    // Horizontal eaves beam
    push_box(&mut tris, Vec3::new(0.0, eave_y - 0.14, d * 0.5 + 0.06), Vec3::new(w + 0.3, 0.24, 0.22), timber_col, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, eave_y - 0.14, -d * 0.5 - 0.06), Vec3::new(w + 0.3, 0.24, 0.22), timber_col, MAT_WOOD, 0.0);

    // Glowing amber mullioned windows on front/sides
    let win_col = Rgb::new(245, 182, 82);
    for sx in [-1.0f32, 1.0] {
        let wx = sx * (w * 0.30);
        push_box(&mut tris, Vec3::new(wx, 2.25, d * 0.5 + 0.08), Vec3::new(1.25, 1.35, 0.10), win_col, MAT_GLASS, 1.05);
        push_box(&mut tris, Vec3::new(wx, 2.25, d * 0.5 + 0.14), Vec3::new(1.38, 0.10, 0.08), timber_col, MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(wx, 2.25, d * 0.5 + 0.14), Vec3::new(0.10, 1.45, 0.08), timber_col, MAT_WOOD, 0.0);
    }

    if has_chimney {
        push_box(
            &mut tris,
            Vec3::new(w * 0.28, ridge_y + 0.45, -d * 0.24),
            Vec3::new(1.15, roof_h + 2.2, 1.15),
            Rgb::new(92, 88, 86),
            MAT_STONE,
            0.0,
        );
    }

    if has_tavern_sign {
        let iron = Rgb::new(48, 50, 56);
        // Hanging iron bracket + wooden tavern sign over front porch (+Z)
        push_box(&mut tris, Vec3::new(2.2, 3.65, d * 0.5 + 0.75), Vec3::new(0.10, 0.10, 1.5), iron, MAT_METAL, 0.0);
        push_box(&mut tris, Vec3::new(2.2, 3.15, d * 0.5 + 1.15), Vec3::new(0.12, 0.85, 1.15), Rgb::new(138, 86, 44), MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(2.2, 3.15, d * 0.5 + 1.15), Vec3::new(0.16, 0.34, 0.34), Rgb::GOLD, MAT_EMISSIVE, 0.9);
    }

    tris
}

/// Open-air blacksmith smithy pavilion with glowing furnace, anvil & trough.
pub fn build_blacksmith_smithy() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(84);
    let timber = Rgb::new(72, 48, 30);
    let roof = Rgb::new(58, 54, 60);
    let stone = Rgb::new(96, 92, 90);
    let iron = Rgb::new(66, 70, 78);

    // 4 timber posts + sloped canopy roof
    for sx in [-2.6f32, 2.6] {
        for sz in [-2.2f32, 2.2] {
            push_box(&mut tris, Vec3::new(sx, 1.75, sz), Vec3::new(0.28, 3.5, 0.28), timber, MAT_WOOD, 0.0);
        }
    }
    push_quad(
        &mut tris,
        Vec3::new(-3.2, 3.4, 2.7),
        Vec3::new(3.2, 3.4, 2.7),
        Vec3::new(3.2, 4.1, -2.7),
        Vec3::new(-3.2, 4.1, -2.7),
        roof,
        MAT_WOOD,
        0.0,
        true,
    );
    // Stone forge furnace + glowing coals
    push_box(&mut tris, Vec3::new(-1.4, 0.95, -1.2), Vec3::new(2.0, 1.9, 1.6), stone, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(-1.4, 2.9, -1.4), Vec3::new(1.1, 2.4, 1.1), stone, MAT_STONE, 0.0);
    push_octahedron(&mut tris, Vec3::new(-1.4, 1.35, -0.55), 0.45, 0.35, Rgb::EMBER, MAT_EMISSIVE, 1.65);
    // Heavy iron anvil on oak stump
    push_frustum_prism(&mut tris, Vec3::new(1.1, 0.0, 0.4), Vec3::new(1.1, 0.65, 0.4), 0.38, 0.34, 6, timber, MAT_WOOD, 0.0, true, true);
    push_box(&mut tris, Vec3::new(1.1, 0.86, 0.4), Vec3::new(0.88, 0.34, 0.42), iron, MAT_METAL, 0.0);
    // Water quenching trough
    push_box(&mut tris, Vec3::new(1.6, 0.38, -1.2), Vec3::new(1.2, 0.72, 0.68), timber, MAT_WOOD, 0.0);
    tris
}

/// Medieval market stall with striped cloth awning & counter.
pub fn build_market_stall(awning_a: Rgb, awning_b: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(56);
    let wood = Rgb::new(96, 66, 40);
    // Counter & corner posts
    push_box(&mut tris, Vec3::new(0.0, 0.52, 0.55), Vec3::new(3.2, 1.04, 0.85), wood, MAT_WOOD, 0.0);
    for sx in [-1.5f32, 1.5] {
        push_box(&mut tris, Vec3::new(sx, 1.35, 0.9), Vec3::new(0.14, 2.7, 0.14), wood, MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(sx, 1.18, -0.9), Vec3::new(0.14, 2.36, 0.14), wood, MAT_WOOD, 0.0);
    }
    // 4 alternating cloth awning stripes
    for i in 0..4 {
        let x0 = -1.7 + i as f32 * 0.85;
        let x1 = x0 + 0.85;
        let col = if i % 2 == 0 { awning_a } else { awning_b };
        push_quad(
            &mut tris,
            Vec3::new(x0, 2.68, 1.15),
            Vec3::new(x1, 2.68, 1.15),
            Vec3::new(x1, 2.32, -1.15),
            Vec3::new(x0, 2.32, -1.15),
            col,
            MAT_CLOTH,
            0.0,
            true,
        );
    }
    tris
}

/// Octagonal town stone well with timber roofed hoist.
pub fn build_stone_well() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);
    let stone = Rgb::new(112, 110, 114);
    let wood = Rgb::new(78, 54, 34);
    push_frustum_prism(&mut tris, Vec3::ZERO, Vec3::new(0.0, 1.05, 0.0), 1.35, 1.28, 8, stone, MAT_STONE, 0.0, true, true);
    push_box(&mut tris, Vec3::new(-1.15, 1.85, 0.0), Vec3::new(0.18, 2.2, 0.18), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(1.15, 1.85, 0.0), Vec3::new(0.18, 2.2, 0.18), wood, MAT_WOOD, 0.0);
    push_quad(&mut tris, Vec3::new(-1.45, 2.75, 0.95), Vec3::new(1.45, 2.75, 0.95), Vec3::new(1.45, 3.45, 0.0), Vec3::new(-1.45, 3.45, 0.0), wood, MAT_WOOD, 0.0, true);
    push_quad(&mut tris, Vec3::new(1.45, 2.75, -0.95), Vec3::new(-1.45, 2.75, -0.95), Vec3::new(-1.45, 3.45, 0.0), Vec3::new(1.45, 3.45, 0.0), wood, MAT_WOOD, 0.0, true);
    tris
}

/// Wooden merchant cargo cart (also usable as a rooftop parkour step!).
pub fn build_wooden_cart() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(56);
    let wood = Rgb::new(98, 68, 42);
    let dark = Rgb::new(62, 44, 28);
    // Cargo bed
    push_box(&mut tris, Vec3::new(0.0, 0.85, 0.0), Vec3::new(1.85, 0.22, 2.9), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(-0.88, 1.22, 0.0), Vec3::new(0.12, 0.65, 2.9), dark, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.88, 1.22, 0.0), Vec3::new(0.12, 0.65, 2.9), dark, MAT_WOOD, 0.0);
    // 2 wheels
    for sx in [-1.05f32, 1.05] {
        push_box(&mut tris, Vec3::new(sx, 0.58, 0.0), Vec3::new(0.14, 1.16, 1.16), dark, MAT_WOOD, 0.0);
    }
    // Pull shafts
    push_box(&mut tris, Vec3::new(-0.55, 0.72, 2.0), Vec3::new(0.10, 0.10, 1.4), dark, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.55, 0.72, 2.0), Vec3::new(0.10, 0.10, 1.4), dark, MAT_WOOD, 0.0);
    tris
}

/// Multi-arch stone masonry bridge with piers & parapets (spans along Z).
pub fn build_stone_arch_bridge(len: f32, width: f32, arch_count: usize, stone_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(80);
    let hl = len * 0.5;
    let hw = width * 0.5;
    let dark = Rgb::new(stone_col.r.saturating_sub(18), stone_col.g.saturating_sub(18), stone_col.b.saturating_sub(14));
    // Deck + side parapets
    push_box(&mut tris, Vec3::new(0.0, -0.35, 0.0), Vec3::new(width, 0.70, len), stone_col, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(-hw + 0.25, 0.52, 0.0), Vec3::new(0.45, 1.05, len), dark, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(hw - 0.25, 0.52, 0.0), Vec3::new(0.45, 1.05, len), dark, MAT_STONE, 0.0);
    // Support piers
    let piers = arch_count.max(1) + 1;
    for i in 0..piers {
        let z = -hl + (i as f32 / (piers - 1).max(1) as f32) * len;
        push_box(&mut tris, Vec3::new(0.0, -3.6, z), Vec3::new(width * 0.92, 6.2, 1.15), dark, MAT_STONE, 0.0);
    }
    tris
}

/// Swaying timber & rope suspension bridge with optional missing-plank jump gaps (spans along Z).
pub fn build_suspension_bridge(len: f32, width: f32, missing_plank_mask: u32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(110);
    let hl = len * 0.5;
    let hw = width * 0.5;
    let wood = Rgb::new(108, 76, 46);
    let rope = Rgb::new(142, 122, 86);
    let plank_count = ((len / 0.85).round() as usize).clamp(4, 24);
    let step = len / plank_count as f32;

    for i in 0..plank_count {
        if i < 32 && ((missing_plank_mask >> i) & 1) != 0 {
            continue;
        }
        let z = -hl + (i as f32 + 0.5) * step;
        push_box(&mut tris, Vec3::new(0.0, -0.09, z), Vec3::new(width, 0.18, step * 0.82), wood, MAT_WOOD, 0.0);
    }
    // End anchor posts & side rope rails
    for sx in [-hw, hw] {
        push_box(&mut tris, Vec3::new(sx, 0.85, -hl), Vec3::new(0.24, 1.8, 0.24), wood, MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(sx, 0.85, hl), Vec3::new(0.24, 1.8, 0.24), wood, MAT_WOOD, 0.0);
        push_oriented_box(&mut tris, Vec3::new(sx, 1.25, -hl), Vec3::new(sx, 0.95, 0.0), 0.07, 0.07, rope, MAT_CLOTH, 0.0);
        push_oriented_box(&mut tris, Vec3::new(sx, 0.95, 0.0), Vec3::new(sx, 1.25, hl), 0.07, 0.07, rope, MAT_CLOTH, 0.0);
    }
    tris
}

/// Narrow high-altitude stone or riveted iron balance beam (spans along Z).
pub fn build_balance_beam(len: f32, width: f32, is_iron: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(18);
    let (col, mat) = if is_iron {
        (Rgb::new(72, 76, 84), MAT_METAL)
    } else {
        (Rgb::new(112, 108, 114), MAT_STONE)
    };
    push_box(&mut tris, Vec3::new(0.0, -0.22, 0.0), Vec3::new(width.max(0.9), 0.44, len), col, mat, 0.0);
    tris
}

/// Fractured crumbling stone/timber floor slab (rendered dynamically so it shudders & drops!).
pub fn build_crumbling_slab(w: f32, d: f32, crack_level: f32, is_wood: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let (base_col, mat) = if is_wood {
        (Rgb::new(98, 66, 38), MAT_WOOD)
    } else {
        (Rgb::new(118, 112, 106), MAT_STONE)
    };
    let crack_col = if crack_level > 0.2 {
        Rgb::new(235, 132, 64)
    } else {
        Rgb::new(38, 34, 32)
    };
    let em = if crack_level > 0.2 { 0.85 * crack_level } else { 0.0 };
    push_box(&mut tris, Vec3::new(0.0, -0.18, 0.0), Vec3::new(w, 0.36, d), base_col, mat, 0.0);
    // Crossed fault-line cracks visible on top surface
    push_box(&mut tris, Vec3::new(0.0, 0.02, 0.0), Vec3::new(w * 0.82, 0.04, 0.14), crack_col, MAT_STONE, em);
    push_box(&mut tris, Vec3::new(0.0, 0.02, 0.0), Vec3::new(0.14, 0.04, d * 0.82), crack_col, MAT_STONE, em);
    tris
}

/// Climbable & fast-slideable vertical pole (`0=Timber, 1=IronPipe, 2=Vine, 3=TemplePillar`).
pub fn build_climb_pole(height: f32, radius: f32, kind: u8) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(48);
    let h = height.max(2.0);
    let r = radius.clamp(0.12, 0.32);
    let (col, mat, band_col) = match kind {
        1 => (Rgb::new(82, 88, 98), MAT_METAL, Rgb::new(148, 112, 62)),
        2 => (Rgb::new(52, 108, 54), MAT_FOLIAGE, Rgb::new(86, 148, 72)),
        3 => (Rgb::new(148, 144, 152), MAT_WET_STONE, Rgb::GOLD),
        _ => (Rgb::new(112, 76, 44), MAT_WOOD, Rgb::new(72, 74, 80)),
    };
    push_frustum_prism(&mut tris, Vec3::ZERO, Vec3::new(0.0, h, 0.0), r, r, 6, col, mat, 0.0, true, true);
    // Tactile grip rings every 1.4m so poles are unmistakable in ASCII
    let bands = ((h / 1.4) as usize).max(1);
    for i in 1..bands {
        let y = i as f32 * 1.4;
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, y - 0.07, 0.0),
            Vec3::new(0.0, y + 0.07, 0.0),
            r * 1.28,
            r * 1.28,
            6,
            band_col,
            MAT_METAL,
            0.0,
            true,
            true,
        );
    }
    tris
}

/// Wooden or iron ladder with side rails and rungs (faces +Z).
pub fn build_ladder(height: f32, width: f32, is_iron: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(72);
    let h = height.max(1.5);
    let hw = (width * 0.5).max(0.35);
    let (col, mat) = if is_iron {
        (Rgb::new(84, 90, 100), MAT_METAL)
    } else {
        (Rgb::new(116, 82, 48), MAT_WOOD)
    };
    push_box(&mut tris, Vec3::new(-hw, h * 0.5, 0.0), Vec3::new(0.10, h, 0.10), col, mat, 0.0);
    push_box(&mut tris, Vec3::new(hw, h * 0.5, 0.0), Vec3::new(0.10, h, 0.10), col, mat, 0.0);
    let rungs = ((h / 0.52) as usize).max(2);
    for i in 0..rungs {
        let y = 0.32 + i as f32 * 0.52;
        if y >= h - 0.15 {
            break;
        }
        push_box(&mut tris, Vec3::new(0.0, y, 0.02), Vec3::new(hw * 2.0, 0.07, 0.07), col, mat, 0.0);
    }
    tris
}

/// Climbable wall overlay art (`0=MossyRockHandholds, 1=IvyCastleWall, 2=IronChainNet`).
pub fn build_climbable_wall_overlay(w: f32, h: f32, kind: u8) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);
    let cols = ((w / 1.1) as usize).clamp(2, 6);
    let rows = ((h / 0.95) as usize).clamp(2, 10);
    match kind {
        1 => {
            // Cascading emerald castle ivy vines
            let ivy = Rgb::new(48, 118, 56);
            for c in 0..cols {
                let x = -w * 0.42 + (c as f32 / (cols - 1).max(1) as f32) * (w * 0.84);
                push_box(&mut tris, Vec3::new(x, h * 0.5, 0.06), Vec3::new(0.24, h * 0.96, 0.12), ivy, MAT_FOLIAGE, 0.0);
                for r in 0..rows {
                    let y = 0.45 + r as f32 * (h / rows as f32);
                    push_box(&mut tris, Vec3::new(x + 0.18, y, 0.10), Vec3::new(0.42, 0.18, 0.10), Rgb::new(64, 138, 68), MAT_FOLIAGE, 0.0);
                }
            }
        }
        2 => {
            // Heavy criss-cross dungeon iron chain-net
            let iron = Rgb::new(92, 96, 108);
            for c in 0..cols {
                let x = -w * 0.45 + (c as f32 / (cols - 1).max(1) as f32) * (w * 0.90);
                push_box(&mut tris, Vec3::new(x, h * 0.5, 0.08), Vec3::new(0.08, h, 0.08), iron, MAT_METAL, 0.0);
            }
            for r in 0..rows {
                let y = 0.4 + r as f32 * (h / rows as f32);
                push_box(&mut tris, Vec3::new(0.0, y, 0.08), Vec3::new(w * 0.94, 0.08, 0.08), iron, MAT_METAL, 0.0);
            }
        }
        _ => {
            // Pale-chalk / mossy rock climbing handholds
            let chalk = Rgb::new(178, 184, 174);
            for r in 0..rows {
                let y = 0.45 + r as f32 * (h / rows as f32);
                for c in 0..cols {
                    let stagger = if r % 2 == 0 { 0.0 } else { 0.28 };
                    let x = -w * 0.40 + (c as f32 / (cols - 1).max(1) as f32) * (w * 0.72) + stagger;
                    push_box(&mut tris, Vec3::new(x, y, 0.10), Vec3::new(0.46, 0.16, 0.22), chalk, MAT_STONE, 0.0);
                }
            }
        }
    }
    tris
}

/// Rustic wooden split-rail or wrought-iron fence segment (spans along X).
pub fn build_fence_segment(len: f32, is_iron: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let hl = len * 0.5;
    if is_iron {
        let iron = Rgb::new(48, 52, 58);
        push_box(&mut tris, Vec3::new(0.0, 0.22, 0.0), Vec3::new(len, 0.08, 0.08), iron, MAT_METAL, 0.0);
        push_box(&mut tris, Vec3::new(0.0, 1.15, 0.0), Vec3::new(len, 0.08, 0.08), iron, MAT_METAL, 0.0);
        let bars = ((len / 0.55) as usize).clamp(2, 10);
        for i in 0..bars {
            let x = -hl + (i as f32 / (bars - 1).max(1) as f32) * len;
            push_box(&mut tris, Vec3::new(x, 0.72, 0.0), Vec3::new(0.07, 1.44, 0.07), iron, MAT_METAL, 0.0);
        }
    } else {
        let wood = Rgb::new(92, 64, 40);
        push_box(&mut tris, Vec3::new(-hl + 0.1, 0.58, 0.0), Vec3::new(0.16, 1.16, 0.16), wood, MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(hl - 0.1, 0.58, 0.0), Vec3::new(0.16, 1.16, 0.16), wood, MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(0.0, 0.45, 0.0), Vec3::new(len, 0.11, 0.09), wood, MAT_WOOD, 0.0);
        push_box(&mut tris, Vec3::new(0.0, 0.92, 0.0), Vec3::new(len, 0.11, 0.09), wood, MAT_WOOD, 0.0);
    }
    tris
}

/// Crossroads wooden directional signpost.
pub fn build_signpost() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(28);
    let wood = Rgb::new(96, 68, 42);
    let board = Rgb::new(124, 92, 58);
    push_box(&mut tris, Vec3::new(0.0, 1.35, 0.0), Vec3::new(0.18, 2.7, 0.18), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.45, 2.32, 0.0), Vec3::new(1.05, 0.24, 0.07), board, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(-0.42, 1.98, 0.0), Vec3::new(0.95, 0.24, 0.07), board, MAT_WOOD, 0.0);
    tris
}

/// Tall heraldic cloth banner/tapestry (hangs down from origin along -Y).
pub fn build_hanging_banner(w: f32, h: f32, cloth_col: Rgb, trim_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(18);
    let hw = w * 0.5;
    push_box(&mut tris, Vec3::new(0.0, 0.0, 0.0), Vec3::new(w + 0.35, 0.10, 0.10), Rgb::new(68, 64, 58), MAT_METAL, 0.0);
    push_quad(
        &mut tris,
        Vec3::new(-hw, -0.05, 0.0),
        Vec3::new(hw, -0.05, 0.0),
        Vec3::new(hw * 0.85, -h, 0.0),
        Vec3::new(-hw * 0.85, -h, 0.0),
        cloth_col,
        MAT_CLOTH,
        0.0,
        true,
    );
    push_box(&mut tris, Vec3::new(0.0, -h * 0.42, 0.02), Vec3::new(w * 0.28, h * 0.22, 0.03), trim_col, MAT_CLOTH, 0.15);
    tris
}

// ============================================================================
// 4. Tavern, Bar & Building Interior Furniture
// ============================================================================

/// L-shaped oak tavern bar counter with brass footrail, tapped ale kegs & mugs.
pub fn build_tavern_bar_counter(len: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);
    let oak = Rgb::new(98, 62, 34);
    let top = Rgb::new(124, 82, 46);
    let brass = Rgb::new(186, 152, 72);
    let l = len.max(3.6);

    // Main front counter + polished bar top + brass footrail
    push_box(&mut tris, Vec3::new(0.0, 0.52, 0.0), Vec3::new(l, 1.04, 0.85), oak, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 1.08, 0.05), Vec3::new(l + 0.24, 0.12, 1.08), top, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 0.20, 0.56), Vec3::new(l, 0.07, 0.07), brass, MAT_METAL, 0.0);
    // Side L-return
    push_box(&mut tris, Vec3::new(l * 0.5 - 0.42, 0.52, -1.1), Vec3::new(0.84, 1.04, 1.8), oak, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(l * 0.5 - 0.42, 1.08, -1.1), Vec3::new(1.04, 0.12, 1.9), top, MAT_WOOD, 0.0);
    // Tapped ale kegs & pewter tankards on top
    push_frustum_prism(&mut tris, Vec3::new(-l * 0.30, 1.14, -0.05), Vec3::new(-l * 0.30, 1.72, -0.05), 0.26, 0.24, 6, oak, MAT_WOOD, 0.0, true, true);
    for mx in [-0.4f32, 0.3, 0.85] {
        push_box(&mut tris, Vec3::new(mx, 1.24, 0.18), Vec3::new(0.12, 0.20, 0.12), brass, MAT_METAL, 0.0);
    }
    tris
}

/// Back-bar bottle & cask wall shelf behind the barkeep.
pub fn build_backbar_bottle_shelf(w: f32, h: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(56);
    let wood = Rgb::new(76, 48, 28);
    push_box(&mut tris, Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, 0.42), wood, MAT_WOOD, 0.0);
    let bottle_cols = [Rgb::new(190, 140, 62), Rgb::new(72, 156, 86), Rgb::new(178, 62, 62)];
    for row in 0..3 {
        let y = 0.65 + row as f32 * 0.68;
        push_box(&mut tris, Vec3::new(0.0, y, 0.24), Vec3::new(w - 0.2, 0.08, 0.36), Rgb::new(108, 72, 42), MAT_WOOD, 0.0);
        for bi in 0..4 {
            let x = -w * 0.36 + bi as f32 * (w * 0.24);
            let col = bottle_cols[(row + bi) % bottle_cols.len()];
            push_box(&mut tris, Vec3::new(x, y + 0.18, 0.26), Vec3::new(0.11, 0.28, 0.11), col, MAT_GLASS, 0.35);
        }
    }
    tris
}

/// Sturdy oak tavern table topped with mugs & candle.
pub fn build_tavern_table(w: f32, d: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(40);
    let wood = Rgb::new(104, 68, 38);
    let dark = Rgb::new(74, 48, 28);
    push_box(&mut tris, Vec3::new(0.0, 0.82, 0.0), Vec3::new(w, 0.12, d), wood, MAT_WOOD, 0.0);
    for sx in [-1.0f32, 1.0] {
        for sz in [-1.0f32, 1.0] {
            push_box(&mut tris, Vec3::new(sx * (w * 0.40), 0.40, sz * (d * 0.40)), Vec3::new(0.12, 0.80, 0.12), dark, MAT_WOOD, 0.0);
        }
    }
    // Tankards + center candle
    push_box(&mut tris, Vec3::new(-w * 0.24, 0.98, 0.12), Vec3::new(0.11, 0.18, 0.11), Rgb::new(168, 146, 98), MAT_METAL, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 0.98, 0.0), Vec3::new(0.07, 0.20, 0.07), Rgb::new(230, 218, 190), MAT_STONE, 0.0);
    push_octahedron(&mut tris, Vec3::new(0.0, 1.14, 0.0), 0.05, 0.08, Rgb::GOLD, MAT_EMISSIVE, 1.6);
    tris
}

/// High barstool.
pub fn build_wooden_stool() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(28);
    let wood = Rgb::new(98, 66, 38);
    push_box(&mut tris, Vec3::new(0.0, 0.68, 0.0), Vec3::new(0.42, 0.08, 0.42), wood, MAT_WOOD, 0.0);
    for sx in [-0.14f32, 0.14] {
        for sz in [-0.14f32, 0.14] {
            push_box(&mut tris, Vec3::new(sx, 0.34, sz), Vec3::new(0.07, 0.68, 0.07), wood, MAT_WOOD, 0.0);
        }
    }
    tris
}

/// Tavern wooden chair (faces +Z).
pub fn build_wooden_chair() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let wood = Rgb::new(94, 62, 36);
    push_box(&mut tris, Vec3::new(0.0, 0.48, 0.0), Vec3::new(0.50, 0.08, 0.48), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 0.84, -0.21), Vec3::new(0.48, 0.68, 0.08), wood, MAT_WOOD, 0.0);
    for sx in [-0.19f32, 0.19] {
        for sz in [-0.19f32, 0.19] {
            push_box(&mut tris, Vec3::new(sx, 0.24, sz), Vec3::new(0.07, 0.48, 0.07), wood, MAT_WOOD, 0.0);
        }
    }
    tris
}

/// Chapel pew / long wooden tavern bench.
pub fn build_wooden_bench(len: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(28);
    let wood = Rgb::new(88, 58, 34);
    push_box(&mut tris, Vec3::new(0.0, 0.46, 0.0), Vec3::new(len, 0.10, 0.52), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(-len * 0.42, 0.23, 0.0), Vec3::new(0.14, 0.46, 0.46), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(len * 0.42, 0.23, 0.0), Vec3::new(0.14, 0.46, 0.46), wood, MAT_WOOD, 0.0);
    tris
}

/// Iron-banded oak barrel.
pub fn build_oak_barrel(scale: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let s = scale.clamp(0.6, 1.8);
    push_frustum_prism(&mut tris, Vec3::ZERO, Vec3::new(0.0, 0.95 * s, 0.0), 0.36 * s, 0.34 * s, 6, Rgb::new(104, 68, 38), MAT_WOOD, 0.0, true, true);
    push_frustum_prism(&mut tris, Vec3::new(0.0, 0.22 * s, 0.0), Vec3::new(0.0, 0.30 * s, 0.0), 0.39 * s, 0.39 * s, 6, Rgb::new(56, 58, 64), MAT_METAL, 0.0, false, false);
    push_frustum_prism(&mut tris, Vec3::new(0.0, 0.68 * s, 0.0), Vec3::new(0.0, 0.76 * s, 0.0), 0.38 * s, 0.38 * s, 6, Rgb::new(56, 58, 64), MAT_METAL, 0.0, false, false);
    tris
}

/// Cargo wooden crate.
pub fn build_wooden_crate(scale: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(18);
    let s = scale.clamp(0.5, 2.0);
    push_box(&mut tris, Vec3::new(0.0, 0.45 * s, 0.0), Vec3::new(0.9 * s, 0.9 * s, 0.9 * s), Rgb::new(112, 80, 48), MAT_WOOD, 0.0);
    tris
}

/// Inn bedroom timber bed with cloth blanket & pillow.
pub fn build_inn_bed(blanket_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(40);
    let wood = Rgb::new(84, 54, 32);
    push_box(&mut tris, Vec3::new(0.0, 0.34, 0.0), Vec3::new(1.35, 0.28, 2.25), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 0.78, -1.06), Vec3::new(1.38, 1.05, 0.14), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 0.56, 0.15), Vec3::new(1.24, 0.22, 1.75), blanket_col, MAT_CLOTH, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 0.62, -0.78), Vec3::new(0.95, 0.18, 0.42), Rgb::new(212, 206, 194), MAT_CLOTH, 0.0);
    tris
}

/// Armory / smithy wooden weapon rack holding blades.
pub fn build_weapon_rack() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(36);
    let wood = Rgb::new(82, 56, 34);
    let steel = Rgb::new(164, 172, 184);
    push_box(&mut tris, Vec3::new(0.0, 0.12, 0.0), Vec3::new(1.65, 0.22, 0.55), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(-0.74, 0.95, 0.0), Vec3::new(0.12, 1.75, 0.14), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.74, 0.95, 0.0), Vec3::new(0.12, 1.75, 0.14), wood, MAT_WOOD, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 1.35, 0.0), Vec3::new(1.55, 0.12, 0.12), wood, MAT_WOOD, 0.0);
    for x in [-0.42f32, 0.0, 0.42] {
        push_box(&mut tris, Vec3::new(x, 1.02, 0.08), Vec3::new(0.08, 1.45, 0.04), steel, MAT_METAL, 0.0);
    }
    tris
}

/// Draped chapel stone altar with candles.
pub fn build_stone_altar(cloth_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(42);
    push_box(&mut tris, Vec3::new(0.0, 0.52, 0.0), Vec3::new(2.4, 1.04, 1.1), Rgb::new(118, 116, 122), MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(0.0, 1.06, 0.06), Vec3::new(1.4, 0.14, 1.18), cloth_col, MAT_CLOTH, 0.0);
    for sx in [-0.85f32, 0.85] {
        push_box(&mut tris, Vec3::new(sx, 1.22, 0.0), Vec3::new(0.08, 0.30, 0.08), Rgb::new(230, 218, 192), MAT_STONE, 0.0);
        push_octahedron(&mut tris, Vec3::new(sx, 1.42, 0.0), 0.06, 0.10, Rgb::GOLD, MAT_EMISSIVE, 1.6);
    }
    tris
}

/// Fallen masonry rubble pile for ruins & catacombs.
pub fn build_rubble_pile(scale: f32, stone_col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let s = scale.clamp(0.5, 2.2);
    push_box(&mut tris, Vec3::new(0.0, 0.22 * s, 0.0), Vec3::new(1.1 * s, 0.44 * s, 0.9 * s), stone_col, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(0.45 * s, 0.16 * s, 0.32 * s), Vec3::new(0.65 * s, 0.32 * s, 0.58 * s), stone_col, MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(-0.35 * s, 0.34 * s, -0.18 * s), Vec3::new(0.55 * s, 0.36 * s, 0.52 * s), stone_col, MAT_STONE, 0.0);
    tris
}

/// Packed cobblestone / dirt road strip (non-colliding surface accent).
pub fn build_road_strip(w: f32, d: f32, col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(4);
    let hw = w * 0.5;
    let hd = d * 0.5;
    push_quad(
        &mut tris,
        Vec3::new(-hw, 0.025, hd),
        Vec3::new(hw, 0.025, hd),
        Vec3::new(hw, 0.025, -hd),
        Vec3::new(-hw, 0.025, -hd),
        col,
        MAT_DIRT_PATH,
        0.0,
        false,
    );
    tris
}

// ============================================================================
// 5. New Trap Meshes (Rolling Boulder, Flame Sweeper, Drop Cage, Tripwire)
// ============================================================================

/// Heavy Sen's-Fortress-style rolling stone boulder.
pub fn build_rolling_boulder(radius: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(24);
    let r = radius.max(0.6);
    push_octahedron(&mut tris, Vec3::new(0.0, r, 0.0), r * 1.08, r * 1.08, Rgb::new(112, 108, 104), MAT_STONE, 0.0);
    push_box(&mut tris, Vec3::new(0.0, r, 0.0), Vec3::new(r * 1.4, r * 1.4, r * 1.4), Rgb::new(96, 92, 88), MAT_STONE, 0.0);
    tris
}

/// Rotating low fire-bar sweeper turret (player can jump over the flame beam!).
pub fn build_flame_sweeper(arm_len: f32, angle: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    let iron = Rgb::new(58, 56, 62);
    push_frustum_prism(&mut tris, Vec3::ZERO, Vec3::new(0.0, 0.95, 0.0), 0.36, 0.28, 6, iron, MAT_METAL, 0.0, true, true);
    let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
    push_oriented_box(
        &mut tris,
        Vec3::new(0.0, 0.52, 0.0),
        dir * arm_len + Vec3::new(0.0, 0.52, 0.0),
        0.24,
        0.24,
        Rgb::EMBER,
        MAT_LAVA,
        1.55,
    );
    tris
}

/// Ceiling iron spike-cage trap (`drop_y` = current height above floor).
pub fn build_drop_cage_trap(drop_y: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(40);
    let iron = Rgb::new(66, 68, 76);
    let y = drop_y.max(0.0);
    push_box_bounds(&mut tris, Vec3::new(-1.1, y + 1.8, -1.1), Vec3::new(1.1, y + 2.05, 1.1), iron, MAT_METAL, 0.0);
    for sx in [-0.95f32, 0.95] {
        for sz in [-0.95f32, 0.95] {
            push_box(&mut tris, Vec3::new(sx, y + 0.95, sz), Vec3::new(0.14, 1.85, 0.14), iron, MAT_METAL, 0.0);
        }
    }
    tris
}

/// Taut horizontal tripwire trap across a corridor (jump over to avoid arrow volley!).
pub fn build_tripwire_trap(width: f32, triggered: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(20);
    let hw = width * 0.5;
    let iron = Rgb::new(64, 64, 70);
    push_box(&mut tris, Vec3::new(-hw, 0.28, 0.0), Vec3::new(0.16, 0.56, 0.16), iron, MAT_METAL, 0.0);
    push_box(&mut tris, Vec3::new(hw, 0.28, 0.0), Vec3::new(0.16, 0.56, 0.16), iron, MAT_METAL, 0.0);
    if !triggered {
        push_box(&mut tris, Vec3::new(0.0, 0.34, 0.0), Vec3::new(width, 0.05, 0.05), Rgb::GOLD, MAT_EMISSIVE, 0.95);
    }
    tris
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_procedural_art_and_furniture_builders_produce_valid_geometry() {
        let batches: Vec<(&str, Vec<Triangle3D>)> = vec![
            ("ancient_oak", build_ancient_oak_tree(1.2, Rgb::new(56, 98, 48), 7)),
            ("weeping_willow", build_weeping_willow_tree(1.1, Rgb::new(52, 102, 58))),
            ("lush_pine", build_lush_pine_tree(1.3, true)),
            ("charred_ash", build_charred_ash_tree(1.0)),
            ("grass_tuft", build_grass_tuft_cluster(0.8, 0.5, Rgb::new(64, 104, 52))),
            ("tall_reeds", build_tall_reeds(1.4, Rgb::new(58, 96, 52))),
            ("fern_bush", build_fern_bush(1.0, Rgb::new(48, 92, 46))),
            ("wildflowers", build_wildflower_patch(Rgb::GOLD, Rgb::PALE_FLAME)),
            ("mossy_boulder", build_mossy_boulder(1.2, 0.9, 1.1, Rgb::DARK_STONE, Rgb::new(56, 92, 48))),
            ("fallen_log", build_fallen_log(3.2, 0.35, Rgb::new(56, 92, 48))),
            ("cliff_outcrop", build_cliff_outcrop(4.0, 6.0, 3.0, Rgb::DARK_STONE)),
            ("wall_torch", build_wall_torch_sconce(Rgb::new(82, 86, 94), Rgb::EMBER)),
            ("standing_torch", build_standing_iron_torch(2.2)),
            ("street_lantern", build_street_lantern_post(3.4, Rgb::GOLD)),
            ("campfire", build_campfire(1.0)),
            ("tavern_hearth", build_tavern_hearth_fireplace(3.0, 4.4)),
            ("hanging_lantern", build_hanging_lantern(1.0, Rgb::GOLD)),
            ("bonfire_pyre", build_bonfire_pyre(1.2)),
            ("candles", build_candle_cluster(4)),
            ("roof_details", build_pitched_roof_and_details(10.0, 8.0, 4.5, 2.8, Rgb::new(72, 44, 38), Rgb::new(66, 44, 28), true, true)),
            ("smithy", build_blacksmith_smithy()),
            ("market_stall", build_market_stall(Rgb::BLOOD, Rgb::PALE_FLAME)),
            ("stone_well", build_stone_well()),
            ("wooden_cart", build_wooden_cart()),
            ("arch_bridge", build_stone_arch_bridge(12.0, 4.2, 2, Rgb::STONE)),
            ("suspension_bridge", build_suspension_bridge(10.0, 2.8, 0b0010_0000)),
            ("balance_beam", build_balance_beam(8.0, 1.2, true)),
            ("crumbling_slab", build_crumbling_slab(2.6, 2.6, 0.7, false)),
            ("climb_pole", build_climb_pole(6.0, 0.18, 0)),
            ("ladder", build_ladder(4.5, 0.9, false)),
            ("climb_wall_ivy", build_climbable_wall_overlay(3.2, 5.0, 1)),
            ("fence", build_fence_segment(3.5, false)),
            ("signpost", build_signpost()),
            ("banner", build_hanging_banner(1.2, 3.2, Rgb::BLOOD, Rgb::GOLD)),
            ("bar_counter", build_tavern_bar_counter(5.0)),
            ("backbar", build_backbar_bottle_shelf(4.2, 2.4)),
            ("tavern_table", build_tavern_table(1.8, 1.2)),
            ("stool", build_wooden_stool()),
            ("chair", build_wooden_chair()),
            ("bench", build_wooden_bench(2.4)),
            ("barrel", build_oak_barrel(1.0)),
            ("crate", build_wooden_crate(1.0)),
            ("inn_bed", build_inn_bed(Rgb::BLOOD)),
            ("weapon_rack", build_weapon_rack()),
            ("stone_altar", build_stone_altar(Rgb::BLOOD)),
            ("rubble", build_rubble_pile(1.0, Rgb::DARK_STONE)),
            ("road_strip", build_road_strip(4.0, 12.0, Rgb::new(92, 82, 68))),
            ("rolling_boulder", build_rolling_boulder(0.95)),
            ("flame_sweeper", build_flame_sweeper(3.6, 0.5)),
            ("drop_cage", build_drop_cage_trap(1.4)),
            ("tripwire", build_tripwire_trap(3.5, false)),
        ];
        for (name, tris) in batches {
            assert!(!tris.is_empty(), "{name} produced 0 triangles");
            for t in &tris {
                for v in t.v {
                    assert!(v.is_finite(), "{name} produced non-finite vertex");
                }
            }
        }
    }
}
