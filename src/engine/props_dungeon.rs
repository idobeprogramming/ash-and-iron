//! Dungeon furniture: candelabras, bone piles, gibbet cages, coffins, alchemy benches,
//! iron maidens, torture racks, cauldrons, lecterns, urns, banner stands, rugs, hanging
//! chains, chandeliers and wall tapestries.
//!
//! Every mesh stands on the floor at the origin and faces local `+z` (the room side for
//! wall pieces). Wall pieces hang from their origin, which sits on the wall face.

use crate::engine::mesh::{push_box, push_frustum_prism, push_octahedron, push_oriented_box, push_quad};
use crate::engine::renderer3d::{
    Triangle3D, MAT_CLOTH, MAT_EMISSIVE, MAT_GLASS, MAT_LAVA, MAT_METAL, MAT_STONE, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use glam::Vec3;
use std::f32::consts::TAU;

const IRON: Rgb = Rgb::new(58, 58, 64);
const DARK_WOOD: Rgb = Rgb::new(70, 46, 30);
const BONE: Rgb = Rgb::new(214, 204, 176);
const WAX: Rgb = Rgb::new(236, 226, 200);
const FLAME: Rgb = Rgb::new(255, 196, 110);

#[allow(clippy::too_many_arguments)]
fn cyl(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3, r0: f32, r1: f32, sides: usize, col: Rgb, mat: u8, em: f32) {
    push_frustum_prism(out, a, b, r0, r1, sides, true, true, col, mat, em);
}

fn candle(out: &mut Vec<Triangle3D>, base: Vec3, h: f32) {
    cyl(out, base, base + Vec3::Y * h, 0.035, 0.032, 5, WAX, MAT_STONE, 0.0);
    push_octahedron(out, base + Vec3::Y * (h + 0.06), 0.03, 0.06, FLAME, MAT_EMISSIVE, 1.8);
}

fn skull(out: &mut Vec<Triangle3D>, c: Vec3, s: f32) {
    push_octahedron(out, c, 0.13 * s, 0.12 * s, BONE, MAT_STONE, 0.0);
    push_box(out, c + Vec3::new(0.0, -0.07 * s, 0.05 * s), Vec3::new(0.07 * s, 0.03 * s, 0.05 * s), BONE, MAT_STONE, 0.0);
    for x in [-0.045f32, 0.045] {
        push_box(out, c + Vec3::new(x * s, 0.0, 0.11 * s), Vec3::new(0.025 * s, 0.025 * s, 0.01 * s), Rgb::new(30, 26, 22), MAT_STONE, 0.0);
    }
}

fn bone(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3) {
    push_oriented_box(out, a, b, 0.03, 0.03, BONE, MAT_STONE, 0.0);
    push_octahedron(out, a, 0.05, 0.04, BONE, MAT_STONE, 0.0);
    push_octahedron(out, b, 0.05, 0.04, BONE, MAT_STONE, 0.0);
}

/// Wrought-iron standing candelabra (about 1.9 m) with five candles.
pub fn build_candelabra() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(120);
    for i in 0..3 {
        let a = i as f32 * TAU / 3.0;
        push_oriented_box(&mut t, Vec3::ZERO + Vec3::Y * 0.02, Vec3::new(a.cos() * 0.32, 0.02, a.sin() * 0.32), 0.03, 0.02, IRON, MAT_METAL, 0.0);
    }
    cyl(&mut t, Vec3::ZERO, Vec3::Y * 1.55, 0.04, 0.03, 6, IRON, MAT_METAL, 0.0);
    push_box(&mut t, Vec3::new(0.0, 1.55, 0.0), Vec3::new(0.42, 0.025, 0.025), IRON, MAT_METAL, 0.0);
    push_box(&mut t, Vec3::new(0.0, 1.55, 0.0), Vec3::new(0.025, 0.025, 0.42), IRON, MAT_METAL, 0.0);
    for (x, z) in [(0.0f32, 0.0f32), (0.4, 0.0), (-0.4, 0.0), (0.0, 0.4), (0.0, -0.4)] {
        cyl(&mut t, Vec3::new(x, 1.56, z), Vec3::new(x, 1.6, z), 0.06, 0.06, 6, IRON, MAT_METAL, 0.0);
        candle(&mut t, Vec3::new(x, 1.6, z), if x == 0.0 && z == 0.0 { 0.22 } else { 0.16 });
    }
    t
}

/// Heap of skulls and long bones.
pub fn build_bone_pile(scale: f32) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(160);
    let s = scale.clamp(0.5, 2.0);
    push_octahedron(&mut t, Vec3::new(0.0, 0.2 * s, 0.0), 0.62 * s, 0.2 * s, Rgb::new(120, 112, 96), MAT_STONE, 0.0);
    let skulls = [(0.0f32, 0.36f32, 0.0f32), (0.3, 0.2, 0.18), (-0.28, 0.2, 0.12), (0.08, 0.18, -0.34), (-0.12, 0.5, 0.06)];
    for (x, y, z) in skulls {
        skull(&mut t, Vec3::new(x, y, z) * s, s);
    }
    for i in 0..6 {
        let a = i as f32 * 1.1;
        let r = 0.45 * s;
        let p = Vec3::new(a.cos() * r, 0.08 * s, a.sin() * r);
        let q = p + Vec3::new((a + 1.7).cos() * 0.5 * s, 0.1 * s, (a + 1.7).sin() * 0.5 * s);
        bone(&mut t, p, q);
    }
    t
}

/// Gibbet: a post with an arm and a hanging iron cage holding a skeleton.
pub fn build_gibbet_cage() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(160);
    push_box(&mut t, Vec3::new(0.0, 1.6, 0.0), Vec3::new(0.1, 1.6, 0.1), DARK_WOOD, MAT_WOOD, 0.0);
    push_box(&mut t, Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.35, 0.08, 0.35), Rgb::new(90, 86, 80), MAT_STONE, 0.0);
    push_box(&mut t, Vec3::new(0.0, 3.1, 0.55), Vec3::new(0.07, 0.07, 0.65), DARK_WOOD, MAT_WOOD, 0.0);
    push_oriented_box(&mut t, Vec3::new(0.0, 2.6, 0.05), Vec3::new(0.0, 3.05, 0.5), 0.05, 0.05, DARK_WOOD, MAT_WOOD, 0.0);
    // Chain and cage.
    push_box(&mut t, Vec3::new(0.0, 2.85, 1.05), Vec3::new(0.015, 0.25, 0.015), IRON, MAT_METAL, 0.0);
    let (cy0, cy1, r) = (1.25f32, 2.6f32, 0.36f32);
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0;
        let p = Vec3::new(a.cos() * r, 0.0, 1.05 + a.sin() * r);
        push_box(&mut t, p + Vec3::Y * ((cy0 + cy1) * 0.5), Vec3::new(0.015, (cy1 - cy0) * 0.5, 0.015), IRON, MAT_METAL, 0.0);
    }
    for y in [cy0, (cy0 + cy1) * 0.5, cy1] {
        cyl(&mut t, Vec3::new(0.0, y - 0.02, 1.05), Vec3::new(0.0, y + 0.02, 1.05), r + 0.02, r + 0.02, 8, IRON, MAT_METAL, 0.0);
    }
    // Slumped skeleton.
    skull(&mut t, Vec3::new(0.05, 2.18, 1.1), 0.9);
    push_box(&mut t, Vec3::new(0.0, 1.8, 1.05), Vec3::new(0.12, 0.25, 0.06), BONE, MAT_STONE, 0.0);
    bone(&mut t, Vec3::new(-0.1, 1.95, 1.05), Vec3::new(-0.2, 1.5, 1.15));
    bone(&mut t, Vec3::new(0.1, 1.95, 1.05), Vec3::new(0.22, 1.55, 0.95));
    bone(&mut t, Vec3::new(-0.06, 1.55, 1.05), Vec3::new(-0.1, 1.28, 1.2));
    bone(&mut t, Vec3::new(0.06, 1.55, 1.05), Vec3::new(0.12, 1.28, 0.9));
    t
}

/// Plain pine coffin lying on two trestles (lid ajar).
pub fn build_coffin(lid_open: bool) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(60);
    let wood = Rgb::new(86, 58, 38);
    for z in [-0.6f32, 0.6] {
        push_box(&mut t, Vec3::new(0.0, 0.22, z), Vec3::new(0.38, 0.22, 0.06), DARK_WOOD, MAT_WOOD, 0.0);
    }
    // Hexagonal coffin outline: wide shoulders, narrow feet.
    push_box(&mut t, Vec3::new(0.0, 0.62, -0.35), Vec3::new(0.34, 0.18, 0.55), wood, MAT_WOOD, 0.0);
    push_box(&mut t, Vec3::new(0.0, 0.62, 0.55), Vec3::new(0.26, 0.18, 0.4), wood, MAT_WOOD, 0.0);
    if lid_open {
        push_oriented_box(&mut t, Vec3::new(0.36, 0.82, -0.9), Vec3::new(0.48, 0.86, 0.9), 0.3, 0.025, wood.scale(1.15), MAT_WOOD, 0.0);
        skull(&mut t, Vec3::new(0.0, 0.84, -0.6), 0.9);
    } else {
        push_box(&mut t, Vec3::new(0.0, 0.82, -0.2), Vec3::new(0.36, 0.03, 0.75), wood.scale(1.15), MAT_WOOD, 0.0);
        push_box(&mut t, Vec3::new(0.0, 0.86, -0.45), Vec3::new(0.03, 0.02, 0.2), Rgb::new(150, 130, 70), MAT_METAL, 0.0);
        push_box(&mut t, Vec3::new(0.0, 0.86, -0.5), Vec3::new(0.12, 0.02, 0.03), Rgb::new(150, 130, 70), MAT_METAL, 0.0);
    }
    t
}

/// Alchemist's bench: a table with bubbling flasks, a retort, a book and a skull.
pub fn build_alchemy_table() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(160);
    let top = 0.92;
    push_box(&mut t, Vec3::new(0.0, top, 0.0), Vec3::new(0.85, 0.05, 0.42), DARK_WOOD, MAT_WOOD, 0.0);
    for (x, z) in [(-0.75f32, -0.35f32), (0.75, -0.35), (-0.75, 0.35), (0.75, 0.35)] {
        push_box(&mut t, Vec3::new(x, top * 0.5, z), Vec3::new(0.05, top * 0.5, 0.05), DARK_WOOD, MAT_WOOD, 0.0);
    }
    push_box(&mut t, Vec3::new(0.0, 0.25, 0.0), Vec3::new(0.75, 0.03, 0.33), DARK_WOOD, MAT_WOOD, 0.0);
    let flasks = [(-0.6f32, 0.1f32, Rgb::new(90, 255, 120)), (-0.4, -0.15, Rgb::new(120, 170, 255)), (0.15, 0.18, Rgb::new(255, 90, 160)), (0.62, -0.1, Rgb::new(255, 210, 90))];
    for (x, z, col) in flasks {
        let b = Vec3::new(x, top + 0.05, z);
        push_octahedron(&mut t, b + Vec3::Y * 0.1, 0.09, 0.1, col, MAT_EMISSIVE, 0.9);
        cyl(&mut t, b + Vec3::Y * 0.18, b + Vec3::Y * 0.3, 0.025, 0.02, 5, Rgb::new(200, 220, 230), MAT_GLASS, 0.0);
    }
    // Retort on a stand with a small burner.
    cyl(&mut t, Vec3::new(-0.1, top + 0.05, -0.2), Vec3::new(-0.1, top + 0.3, -0.2), 0.012, 0.012, 4, IRON, MAT_METAL, 0.0);
    push_octahedron(&mut t, Vec3::new(-0.1, top + 0.36, -0.2), 0.11, 0.1, Rgb::new(160, 255, 200), MAT_GLASS, 0.4);
    push_oriented_box(&mut t, Vec3::new(-0.02, top + 0.4, -0.2), Vec3::new(0.25, top + 0.2, -0.25), 0.012, 0.012, Rgb::new(200, 220, 230), MAT_GLASS, 0.0);
    push_octahedron(&mut t, Vec3::new(-0.1, top + 0.1, -0.2), 0.04, 0.05, Rgb::new(120, 160, 255), MAT_EMISSIVE, 1.6);
    // Open book and a skull.
    push_box(&mut t, Vec3::new(0.38, top + 0.07, 0.12), Vec3::new(0.18, 0.02, 0.13), Rgb::new(230, 220, 190), MAT_CLOTH, 0.0);
    push_box(&mut t, Vec3::new(0.38, top + 0.055, 0.12), Vec3::new(0.2, 0.012, 0.15), Rgb::new(110, 30, 30), MAT_CLOTH, 0.0);
    skull(&mut t, Vec3::new(0.7, top + 0.15, 0.22), 0.8);
    // Sacks and jars on the shelf below.
    for x in [-0.5f32, 0.0, 0.45] {
        push_octahedron(&mut t, Vec3::new(x, 0.38, 0.0), 0.14, 0.12, Rgb::new(150, 130, 96), MAT_CLOTH, 0.0);
    }
    t
}

/// Iron maiden, door ajar on its spikes.
pub fn build_iron_maiden() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(120);
    let iron = Rgb::new(74, 70, 70);
    push_box(&mut t, Vec3::new(0.0, 0.06, 0.0), Vec3::new(0.5, 0.06, 0.42), Rgb::new(80, 76, 72), MAT_STONE, 0.0);
    push_box(&mut t, Vec3::new(0.0, 1.05, -0.12), Vec3::new(0.38, 0.95, 0.22), iron, MAT_METAL, 0.0);
    push_octahedron(&mut t, Vec3::new(0.0, 2.15, -0.12), 0.32, 0.22, iron, MAT_METAL, 0.0);
    // Face.
    push_box(&mut t, Vec3::new(0.0, 1.95, 0.11), Vec3::new(0.14, 0.17, 0.02), Rgb::new(150, 140, 120), MAT_METAL, 0.0);
    // Door swung open with spikes on the inside.
    push_oriented_box(&mut t, Vec3::new(0.38, 0.12, 0.1), Vec3::new(0.38, 2.0, 0.1), 0.02, 0.02, iron, MAT_METAL, 0.0);
    push_box(&mut t, Vec3::new(0.5, 1.05, 0.42), Vec3::new(0.03, 0.92, 0.34), iron, MAT_METAL, 0.0);
    for i in 0..5 {
        for j in 0..2 {
            let p = Vec3::new(0.46, 0.4 + i as f32 * 0.32, 0.25 + j as f32 * 0.3);
            push_oriented_box(&mut t, p, p + Vec3::new(-0.16, 0.0, 0.0), 0.012, 0.012, Rgb::new(150, 40, 30), MAT_METAL, 0.0);
        }
    }
    t
}

/// Torture rack: a timber frame with rollers, rope and a crank.
pub fn build_torture_rack() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(80);
    for (x, z) in [(-0.45f32, -1.0f32), (0.45, -1.0), (-0.45, 1.0), (0.45, 1.0)] {
        push_box(&mut t, Vec3::new(x, 0.45, z), Vec3::new(0.07, 0.45, 0.07), DARK_WOOD, MAT_WOOD, 0.0);
    }
    for x in [-0.45f32, 0.45] {
        push_box(&mut t, Vec3::new(x, 0.82, 0.0), Vec3::new(0.06, 0.06, 1.05), DARK_WOOD, MAT_WOOD, 0.0);
    }
    for z in [-0.95f32, 0.95] {
        cyl(&mut t, Vec3::new(-0.5, 0.82, z), Vec3::new(0.5, 0.82, z), 0.08, 0.08, 6, Rgb::new(96, 70, 44), MAT_WOOD, 0.0);
    }
    push_box(&mut t, Vec3::new(0.0, 0.84, 0.0), Vec3::new(0.38, 0.03, 0.85), Rgb::new(110, 80, 52), MAT_WOOD, 0.0);
    for x in [-0.12f32, 0.12] {
        push_box(&mut t, Vec3::new(x, 0.88, 0.0), Vec3::new(0.012, 0.012, 0.95), Rgb::new(170, 150, 110), MAT_CLOTH, 0.0);
    }
    push_oriented_box(&mut t, Vec3::new(0.56, 0.82, 0.95), Vec3::new(0.56, 1.15, 1.2), 0.03, 0.03, IRON, MAT_METAL, 0.0);
    push_oriented_box(&mut t, Vec3::new(0.52, 0.82, -0.95), Vec3::new(0.7, 1.1, -0.95), 0.03, 0.03, IRON, MAT_METAL, 0.0);
    t
}

/// Iron cauldron on three legs over embers; `brew` tints the glowing contents.
pub fn build_cauldron(brew: Rgb) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(80);
    for i in 0..3 {
        let a = i as f32 * TAU / 3.0 + 0.3;
        push_oriented_box(&mut t, Vec3::new(a.cos() * 0.45, 0.0, a.sin() * 0.45), Vec3::new(a.cos() * 0.32, 0.45, a.sin() * 0.32), 0.03, 0.03, IRON, MAT_METAL, 0.0);
    }
    cyl(&mut t, Vec3::new(0.0, 0.28, 0.0), Vec3::new(0.0, 0.55, 0.0), 0.3, 0.5, 8, IRON, MAT_METAL, 0.0);
    cyl(&mut t, Vec3::new(0.0, 0.55, 0.0), Vec3::new(0.0, 0.92, 0.0), 0.5, 0.46, 8, IRON, MAT_METAL, 0.0);
    cyl(&mut t, Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.0, 0.95, 0.0), 0.5, 0.5, 8, Rgb::new(40, 40, 44), MAT_METAL, 0.0);
    cyl(&mut t, Vec3::new(0.0, 0.93, 0.0), Vec3::new(0.0, 0.955, 0.0), 0.44, 0.44, 8, brew, MAT_LAVA, 1.2);
    for i in 0..3 {
        let a = i as f32 * 2.1;
        push_octahedron(&mut t, Vec3::new(a.cos() * 0.18, 0.99, a.sin() * 0.18), 0.06, 0.04, brew.scale(1.2), MAT_EMISSIVE, 1.4);
    }
    // Embers under the pot.
    push_octahedron(&mut t, Vec3::new(0.0, 0.08, 0.0), 0.3, 0.08, Rgb::new(255, 110, 40), MAT_EMISSIVE, 1.5);
    t
}

/// Carved stone lectern with an open tome and a candle.
pub fn build_lectern() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(60);
    let stone = Rgb::new(120, 114, 108);
    push_box(&mut t, Vec3::new(0.0, 0.06, 0.0), Vec3::new(0.32, 0.06, 0.28), stone, MAT_STONE, 0.0);
    cyl(&mut t, Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.0, 1.0, 0.0), 0.12, 0.09, 6, stone, MAT_STONE, 0.0);
    push_oriented_box(&mut t, Vec3::new(0.0, 1.0, -0.22), Vec3::new(0.0, 1.18, 0.2), 0.32, 0.03, stone.scale(1.1), MAT_STONE, 0.0);
    push_oriented_box(&mut t, Vec3::new(0.0, 1.05, -0.18), Vec3::new(0.0, 1.21, 0.16), 0.26, 0.02, Rgb::new(232, 222, 194), MAT_CLOTH, 0.05);
    push_box(&mut t, Vec3::new(0.0, 1.14, 0.0), Vec3::new(0.01, 0.06, 0.17), Rgb::new(110, 30, 30), MAT_CLOTH, 0.0);
    candle(&mut t, Vec3::new(0.3, 1.0, 0.18), 0.14);
    t
}

/// Cluster of clay urns and amphorae.
pub fn build_urn_cluster(seed: u32) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(90);
    let clays = [Rgb::new(150, 92, 60), Rgb::new(128, 104, 80), Rgb::new(110, 70, 50)];
    let spots = [(0.0f32, 0.0f32, 1.0f32), (0.45, 0.15, 0.75), (-0.38, 0.25, 0.85), (0.1, -0.42, 0.65)];
    for (i, (x, z, s)) in spots.iter().enumerate() {
        let col = clays[(i + seed as usize) % clays.len()];
        let b = Vec3::new(*x, 0.0, *z);
        cyl(&mut t, b, b + Vec3::Y * 0.12 * s, 0.1 * s, 0.22 * s, 7, col, MAT_STONE, 0.0);
        cyl(&mut t, b + Vec3::Y * 0.12 * s, b + Vec3::Y * 0.5 * s, 0.22 * s, 0.24 * s, 7, col, MAT_STONE, 0.0);
        cyl(&mut t, b + Vec3::Y * 0.5 * s, b + Vec3::Y * 0.66 * s, 0.24 * s, 0.09 * s, 7, col, MAT_STONE, 0.0);
        cyl(&mut t, b + Vec3::Y * 0.66 * s, b + Vec3::Y * 0.76 * s, 0.08 * s, 0.11 * s, 7, col.scale(0.85), MAT_STONE, 0.0);
    }
    t
}

/// Free-standing banner on a pole with a crossbar.
pub fn build_banner_stand(cloth: Rgb, trim: Rgb) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(40);
    push_box(&mut t, Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.3, 0.08, 0.3), Rgb::new(84, 80, 76), MAT_STONE, 0.0);
    cyl(&mut t, Vec3::ZERO, Vec3::Y * 3.0, 0.045, 0.04, 6, DARK_WOOD, MAT_WOOD, 0.0);
    push_octahedron(&mut t, Vec3::Y * 3.08, 0.08, 0.12, Rgb::GOLD, MAT_METAL, 0.0);
    push_box(&mut t, Vec3::new(0.0, 2.8, 0.06), Vec3::new(0.48, 0.03, 0.03), DARK_WOOD, MAT_WOOD, 0.0);
    push_quad(&mut t, Vec3::new(-0.44, 2.78, 0.08), Vec3::new(0.44, 2.78, 0.08), Vec3::new(0.44, 1.2, 0.08), Vec3::new(-0.44, 1.2, 0.08), cloth, MAT_CLOTH, 0.0, true);
    push_quad(&mut t, Vec3::new(-0.44, 1.2, 0.08), Vec3::new(0.44, 1.2, 0.08), Vec3::new(0.0, 0.9, 0.08), Vec3::new(0.0, 0.9, 0.08), cloth, MAT_CLOTH, 0.0, true);
    push_box(&mut t, Vec3::new(0.0, 2.1, 0.1), Vec3::new(0.18, 0.22, 0.012), trim, MAT_CLOTH, 0.15);
    t
}

/// Woven rug lying flat on the floor (no collision): `w` x `d` metres.
pub fn build_rug(w: f32, d: f32, base: Rgb, border: Rgb) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(12);
    let (hw, hd) = (w * 0.5, d * 0.5);
    let y = 0.03;
    push_quad(&mut t, Vec3::new(-hw, y, hd), Vec3::new(hw, y, hd), Vec3::new(hw, y, -hd), Vec3::new(-hw, y, -hd), border, MAT_CLOTH, 0.0, false);
    let (iw, id) = (hw - 0.25, hd - 0.25);
    let y2 = y + 0.008;
    push_quad(&mut t, Vec3::new(-iw, y2, id), Vec3::new(iw, y2, id), Vec3::new(iw, y2, -id), Vec3::new(-iw, y2, -id), base, MAT_CLOTH, 0.0, false);
    // Central medallion.
    let y3 = y2 + 0.008;
    let m = (iw.min(id) * 0.45).max(0.2);
    push_quad(&mut t, Vec3::new(0.0, y3, m), Vec3::new(m, y3, 0.0), Vec3::new(0.0, y3, -m), Vec3::new(-m, y3, 0.0), border, MAT_CLOTH, 0.0, false);
    t
}

/// Chains hanging from a ceiling at height `drop` above the origin (origin on the
/// ceiling, chains hang downward), ending in hooks.
pub fn build_hanging_chains(drop: f32, count: usize) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(count * 30);
    for i in 0..count {
        let a = i as f32 * 2.4;
        let off = Vec3::new(a.cos() * 0.35 * i as f32 * 0.5, 0.0, a.sin() * 0.35 * i as f32 * 0.5);
        let len = drop * (0.55 + 0.35 * ((i * 7 % 5) as f32 / 4.0));
        let links = (len / 0.16) as usize;
        for k in 0..links {
            let y = -(k as f32) * 0.16 - 0.08;
            let p = off + Vec3::Y * y;
            if k % 2 == 0 {
                push_box(&mut t, p, Vec3::new(0.04, 0.07, 0.012), IRON, MAT_METAL, 0.0);
            } else {
                push_box(&mut t, p, Vec3::new(0.012, 0.07, 0.04), IRON, MAT_METAL, 0.0);
            }
        }
        let end = off - Vec3::Y * (links as f32 * 0.16 + 0.05);
        push_oriented_box(&mut t, end, end + Vec3::new(0.0, -0.18, 0.1), 0.015, 0.015, IRON, MAT_METAL, 0.0);
    }
    t
}

/// Iron ring chandelier hanging `drop` metres below its ceiling mount (origin), with candles.
pub fn build_chandelier(drop: f32, radius: f32) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(160);
    let ring_y = -drop;
    for k in 0..((drop / 0.2) as usize) {
        push_box(&mut t, Vec3::new(0.0, -(k as f32) * 0.2 - 0.1, 0.0), Vec3::new(0.02, 0.09, 0.02), IRON, MAT_METAL, 0.0);
    }
    for i in 0..4 {
        let a = i as f32 * TAU / 4.0;
        push_oriented_box(&mut t, Vec3::new(0.0, ring_y + 0.5, 0.0), Vec3::new(a.cos() * radius, ring_y, a.sin() * radius), 0.015, 0.015, IRON, MAT_METAL, 0.0);
    }
    cyl(&mut t, Vec3::new(0.0, ring_y - 0.03, 0.0), Vec3::new(0.0, ring_y + 0.03, 0.0), radius + 0.05, radius + 0.05, 10, IRON, MAT_METAL, 0.0);
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0;
        candle(&mut t, Vec3::new(a.cos() * radius, ring_y + 0.03, a.sin() * radius), 0.16);
    }
    t
}

/// Wall tapestry hanging from a rod; origin on the wall face, cloth hangs downward and
/// faces `+z`.
pub fn build_tapestry(w: f32, h: f32, cloth: Rgb, trim: Rgb, motif: Rgb) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(30);
    let hw = w * 0.5;
    push_box(&mut t, Vec3::new(0.0, 0.0, 0.08), Vec3::new(hw + 0.12, 0.035, 0.035), DARK_WOOD, MAT_WOOD, 0.0);
    for x in [-hw - 0.12, hw + 0.12] {
        push_octahedron(&mut t, Vec3::new(x, 0.0, 0.08), 0.06, 0.06, Rgb::GOLD, MAT_METAL, 0.0);
    }
    let z = 0.05;
    push_quad(&mut t, Vec3::new(-hw, -0.03, z), Vec3::new(hw, -0.03, z), Vec3::new(hw, -h, z), Vec3::new(-hw, -h, z), trim, MAT_CLOTH, 0.0, true);
    let (iw, z2) = (hw - 0.12, z + 0.01);
    push_quad(&mut t, Vec3::new(-iw, -0.15, z2), Vec3::new(iw, -0.15, z2), Vec3::new(iw, -h + 0.12, z2), Vec3::new(-iw, -h + 0.12, z2), cloth, MAT_CLOTH, 0.0, true);
    // Heraldic motif: a lozenge over a chevron.
    let z3 = z2 + 0.01;
    let cy = -h * 0.42;
    let m = iw.min(h * 0.3) * 0.55;
    push_quad(&mut t, Vec3::new(0.0, cy + m, z3), Vec3::new(m * 0.7, cy, z3), Vec3::new(0.0, cy - m, z3), Vec3::new(-m * 0.7, cy, z3), motif, MAT_CLOTH, 0.1, true);
    let cy2 = -h * 0.75;
    push_quad(&mut t, Vec3::new(-iw * 0.8, cy2 - 0.1, z3), Vec3::new(0.0, cy2 + 0.18, z3), Vec3::new(0.0, cy2 + 0.04, z3), Vec3::new(-iw * 0.8, cy2 - 0.24, z3), motif, MAT_CLOTH, 0.1, true);
    push_quad(&mut t, Vec3::new(0.0, cy2 + 0.18, z3), Vec3::new(iw * 0.8, cy2 - 0.1, z3), Vec3::new(iw * 0.8, cy2 - 0.24, z3), Vec3::new(0.0, cy2 + 0.04, z3), motif, MAT_CLOTH, 0.1, true);
    t
}

/// Skull niche shelf mounted on a wall (origin on the wall face, at the shelf height).
pub fn build_ossuary_shelf(w: f32) -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(90);
    let stone = Rgb::new(110, 104, 96);
    push_box(&mut t, Vec3::new(0.0, 0.0, 0.2), Vec3::new(w * 0.5, 0.05, 0.2), stone, MAT_STONE, 0.0);
    push_box(&mut t, Vec3::new(0.0, 0.55, 0.2), Vec3::new(w * 0.5, 0.05, 0.2), stone, MAT_STONE, 0.0);
    let n = ((w / 0.32) as usize).max(2);
    for i in 0..n {
        let x = -w * 0.5 + (i as f32 + 0.5) * w / n as f32;
        skull(&mut t, Vec3::new(x, 0.14, 0.22), 0.85);
        if i % 2 == 0 {
            skull(&mut t, Vec3::new(x, 0.69, 0.22), 0.8);
        }
    }
    t
}

/// Treasure pile: coins, a goblet and a crown (decor only).
pub fn build_gold_heap() -> Vec<Triangle3D> {
    let mut t = Vec::with_capacity(60);
    let gold = Rgb::new(236, 190, 80);
    push_octahedron(&mut t, Vec3::new(0.0, 0.2, 0.0), 0.62, 0.2, gold, MAT_METAL, 0.25);
    push_octahedron(&mut t, Vec3::new(0.35, 0.14, 0.25), 0.35, 0.14, gold, MAT_METAL, 0.25);
    cyl(&mut t, Vec3::new(-0.2, 0.2, 0.1), Vec3::new(-0.2, 0.42, 0.1), 0.03, 0.03, 5, gold, MAT_METAL, 0.0);
    cyl(&mut t, Vec3::new(-0.2, 0.42, 0.1), Vec3::new(-0.2, 0.56, 0.1), 0.04, 0.09, 6, gold, MAT_METAL, 0.0);
    cyl(&mut t, Vec3::new(0.15, 0.28, -0.15), Vec3::new(0.15, 0.4, -0.15), 0.14, 0.15, 8, gold, MAT_METAL, 0.2);
    for i in 0..5 {
        let a = i as f32 * TAU / 5.0;
        push_octahedron(&mut t, Vec3::new(0.15 + a.cos() * 0.13, 0.44, -0.15 + a.sin() * 0.13), 0.03, 0.05, Rgb::new(200, 40, 60), MAT_EMISSIVE, 0.6);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dungeon_furniture_meshes_are_finite_and_grounded() {
        let meshes: Vec<(&str, Vec<Triangle3D>, bool)> = vec![
            ("candelabra", build_candelabra(), true),
            ("bones", build_bone_pile(1.0), true),
            ("gibbet", build_gibbet_cage(), true),
            ("coffin", build_coffin(true), true),
            ("coffin_shut", build_coffin(false), true),
            ("alchemy", build_alchemy_table(), true),
            ("maiden", build_iron_maiden(), true),
            ("rack", build_torture_rack(), true),
            ("cauldron", build_cauldron(Rgb::new(90, 255, 120)), true),
            ("lectern", build_lectern(), true),
            ("urns", build_urn_cluster(3), true),
            ("banner", build_banner_stand(Rgb::BLOOD, Rgb::GOLD), true),
            ("rug", build_rug(4.0, 3.0, Rgb::BLOOD, Rgb::GOLD), true),
            ("chains", build_hanging_chains(3.0, 3), false),
            ("chandelier", build_chandelier(2.0, 1.0), false),
            ("tapestry", build_tapestry(2.0, 3.0, Rgb::BLOOD, Rgb::GOLD, Rgb::GOLD), false),
            ("ossuary", build_ossuary_shelf(2.0), true),
            ("gold", build_gold_heap(), true),
        ];
        for (name, m, standing) in meshes {
            assert!(m.len() >= 4, "{name}: {} tris", m.len());
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for t in &m {
                for v in t.v {
                    assert!(v.is_finite(), "{name}");
                    lo = lo.min(v.y);
                    hi = hi.max(v.y);
                }
            }
            if standing {
                assert!(lo > -0.06 && lo < 0.2, "{name} floor contact {lo}");
                assert!(hi < 4.0, "{name} height {hi}");
            } else {
                assert!(hi < 0.3, "{name} hangs below its mount: top {hi}");
            }
        }
    }
}
