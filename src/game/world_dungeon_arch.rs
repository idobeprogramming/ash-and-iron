//! Dungeon architecture: turns the room-grid dungeons of [`crate::game::world_kit`] from
//! bare boxes into places.
//!
//! Every dungeon gets an architectural *style* (rib vaults, barrel vaults, timber ceilings,
//! raw caves, mine galleries, a ship's hull) and theme details: flagstones or planks,
//! plinths and cornices, corner pilasters, arched door surrounds, gutters, burial niches,
//! prison alcoves, stained-glass lancets, gears, icicles, lava seams, roots, crystals...
//! Cave-like dungeons are buried under a rocky mound with a carved portal; built ones get a
//! stone gateway, a battered plinth and a crenellated parapet.
//!
//! All of it is visual dressing laid against walls, floors and ceilings: the walkable floor,
//! the wall colliders, the doorways and the gameplay spots (tombs, lifts, chests, traps)
//! stay exactly where the generator put them. The only new colliders are the mound skirts
//! around buried dungeons and the gateway jambs, both outside the walls.

use crate::engine::mesh::{build_gothic_arch, build_prison_bars, push_box_bounds, push_frustum_prism, push_octahedron, push_oriented_box, push_quad};
use crate::engine::renderer3d::{
    PointLight, Triangle3D, MAT_CRACKED_STONE, MAT_EMISSIVE, MAT_FOLIAGE, MAT_GLASS, MAT_LAVA, MAT_METAL,
    MAT_MOSSY_STONE, MAT_STONE, MAT_WATER, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use crate::game::world3d::{WallAabb, WorldBuilder, MASK_STATIC};
use crate::game::world_kit::{DungeonPlan, Rng, Side};
use glam::{Mat4, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// Wall thickness used by the dungeon generator (walls are centred on the grid lines).
const WALL_T: f32 = 0.8;
/// Doorway width / height used by the dungeon generator.
const DOOR_W: f32 = 3.2;
const DOOR_H: f32 = 3.6;
/// Width of the outer entrance doorway.
const ENTRANCE_W: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ceiling {
    /// Gothic quadripartite rib vault over every room.
    RibVault,
    /// Segmental barrel vault with transverse arches (cisterns, crypts, arcades).
    Barrel,
    /// Flat ceiling carried by joists and a girder.
    Timber,
    /// Raw rock: stalactites and lumps, no masonry.
    Cave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mound {
    /// Rocky hill with a timber-framed adit.
    Mine,
    /// Grassy barrow with a dolmen portal.
    Barrow,
    /// Bare black rock (abyss, ember trench).
    Crag,
}

/// Everything that decides how a dungeon looks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    pub ceiling: Ceiling,
    /// Floor pattern: 0 flagstones, 1 planks, 2 rough rock.
    pub floor: u8,
    pub masonry: bool,
    pub gutters: bool,
    pub loculi: bool,
    pub cells: bool,
    pub windows: bool,
    pub gears: bool,
    pub icicles: bool,
    pub lava: bool,
    pub roots: bool,
    pub crystals: bool,
    pub shoring: bool,
    pub rails: bool,
    pub wainscot: bool,
    pub hull: bool,
    pub mound: Option<Mound>,
}

impl Style {
    const fn base(ceiling: Ceiling) -> Self {
        Self {
            ceiling,
            floor: 0,
            masonry: true,
            gutters: false,
            loculi: false,
            cells: false,
            windows: false,
            gears: false,
            icicles: false,
            lava: false,
            roots: false,
            crystals: false,
            shoring: false,
            rails: false,
            wainscot: false,
            hull: false,
            mound: None,
        }
    }
}

/// The architectural style of a dungeon, by name (falls back on its materials).
pub(crate) fn style_of(plan: &DungeonPlan) -> Style {
    use Ceiling::*;
    let mut s = Style::base(Barrel);
    match plan.spec.name {
        "Ashenvale Cisterns" | "Aqueduct Sluices" => {
            s.gutters = true;
        }
        "Black Ford Fort" | "Greystone Lighthouse" => {
            s = Style::base(Timber);
        }
        "Oblivion Prison" => {
            s.cells = true;
        }
        "Frost Citadel" => {
            s = Style::base(RibVault);
            s.icicles = true;
            s.windows = true;
        }
        "Ashcrown Fortress" | "Iron Spire" => {
            s = Style::base(RibVault);
            s.lava = true;
        }
        "Canopy Hollow" => {
            s = Style::base(Cave);
            s.masonry = false;
            s.floor = 1;
            s.roots = true;
        }
        "Ghost Ship" => {
            s = Style::base(Timber);
            s.floor = 1;
            s.masonry = false;
            s.hull = true;
        }
        "Root Barrow" => {
            s.loculi = true;
            s.roots = true;
            s.mound = Some(Mound::Barrow);
        }
        "Rotting Gardens" => {
            s.roots = true;
        }
        "Sunken Cathedral" | "Gilded Palace" | "High Star Observatory" => {
            s = Style::base(RibVault);
            s.windows = true;
        }
        "Necropolis of Aurelia" => {
            s = Style::base(RibVault);
            s.loculi = true;
        }
        "Noirfer Mines" => {
            s = Style::base(Cave);
            s.masonry = false;
            s.floor = 2;
            s.shoring = true;
            s.rails = true;
            s.mound = Some(Mound::Mine);
        }
        "Clockwork Belfry" => {
            s = Style::base(Timber);
            s.gears = true;
        }
        "Ash Coliseum" => {}
        "Vesper Manor" => {
            s = Style::base(Timber);
            s.floor = 1;
            s.wainscot = true;
            s.windows = true;
        }
        "Fang Abyss" => {
            s = Style::base(Cave);
            s.masonry = false;
            s.floor = 2;
            s.crystals = true;
            s.mound = Some(Mound::Crag);
        }
        "Ember Trench" => {
            s = Style::base(Cave);
            s.masonry = false;
            s.floor = 2;
            s.lava = true;
            s.mound = Some(Mound::Crag);
        }
        "Ashen Underdark" => {
            s = Style::base(Cave);
            s.masonry = false;
            s.floor = 2;
            s.crystals = true;
        }
        _ => {
            if plan.spec.theme.wall_mat == MAT_WOOD {
                s = Style::base(Timber);
                s.floor = 1;
            }
        }
    }
    s
}

/// What a cell side is: a solid wall, a wall with a doorway of the given width, or open
/// (inside the boss arena).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    Solid,
    Door(f32),
    Open,
}

/// A cell side seen from inside the cell: `p(u, v, w)` maps tangent `u` (0 at the wall
/// centre), height `v` (0 at the floor) and depth `w` (0 on the inner wall face, positive
/// into the room) to world space.
#[derive(Debug, Clone, Copy)]
struct Face {
    origin: Vec3,
    tan: Vec3,
    inward: Vec3,
    /// Half length of the face (to the inner faces of the corner walls).
    half: f32,
    edge: Edge,
    outer: bool,
}

impl Face {
    fn p(&self, u: f32, v: f32, w: f32) -> Vec3 {
        self.origin + self.tan * u + Vec3::Y * v + self.inward * w
    }
    /// Axis-aligned box spanning `u0..u1`, `v0..v1`, `w0..w1` in face coordinates.
    #[allow(clippy::too_many_arguments)]
    fn bx(&self, out: &mut Vec<Triangle3D>, u0: f32, u1: f32, v0: f32, v1: f32, w0: f32, w1: f32, col: Rgb, mat: u8, em: f32) {
        let a = self.p(u0, v0, w0);
        let b = self.p(u1, v1, w1);
        push_box_bounds(out, a.min(b), a.max(b), col, mat, em);
    }
    /// Flat panel on the plane `w`, facing the room.
    #[allow(clippy::too_many_arguments)]
    fn panel(&self, out: &mut Vec<Triangle3D>, u0: f32, u1: f32, v0: f32, v1: f32, w: f32, col: Rgb, mat: u8, em: f32) {
        push_quad(out, self.p(u0, v0, w), self.p(u1, v0, w), self.p(u1, v1, w), self.p(u0, v1, w), col, mat, em, true);
    }
    /// `u` intervals of the face that are solid wall below `v` (doorways cut out).
    fn solid_spans(&self, margin: f32) -> Vec<(f32, f32)> {
        let h = self.half;
        match self.edge {
            Edge::Solid => vec![(-h, h)],
            Edge::Door(dw) => {
                let d = dw * 0.5 + margin;
                vec![(-h, -d), (d, h)]
            }
            Edge::Open => Vec::new(),
        }
    }
}

fn tri(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3, c: Vec3, col: Rgb, mat: u8, em: f32) {
    out.push(Triangle3D { v: [a, b, c], color: col, emissive: em, material: mat, double_sided: true });
}

/// Rib-like square bar from `a` to `b` (three visible faces are enough under a ceiling,
/// but a full oriented box keeps it simple and robust).
fn bar(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3, half: f32, col: Rgb, mat: u8) {
    push_oriented_box(out, a, b, half, half, col, mat, 0.0);
}

/// Sides of each cell, in the order North, South, West, East: `(outward dir, edge)`.
fn cell_edges(plan: &DungeonPlan, i: usize) -> [(Vec3, Edge, bool); 4] {
    let cl = &plan.cells[i];
    let (c, r) = (cl.c, cl.r);
    let nb = [
        (Vec3::new(0.0, 0.0, -1.0), (r > 0).then(|| plan.idx(c, r - 1)), Side::North),
        (Vec3::new(0.0, 0.0, 1.0), (r + 1 < plan.rows).then(|| plan.idx(c, r + 1)), Side::South),
        (Vec3::new(-1.0, 0.0, 0.0), (c > 0).then(|| plan.idx(c - 1, r)), Side::West),
        (Vec3::new(1.0, 0.0, 0.0), (c + 1 < plan.cols).then(|| plan.idx(c + 1, r)), Side::East),
    ];
    let underground = plan.spec.depth < 0.0;
    nb.map(|(d, n, side)| {
        let edge = match n {
            Some(n) if cl.arena && plan.cells[n].arena => Edge::Open,
            Some(n) if cl.links.contains(&n) => Edge::Door(DOOR_W),
            Some(_) => Edge::Solid,
            None if i == plan.entrance && !underground && side == plan.spec.entrance => Edge::Door(ENTRANCE_W),
            None => Edge::Solid,
        };
        (d, edge, n.is_none())
    })
}

fn faces_of(plan: &DungeonPlan, i: usize) -> [Face; 4] {
    let s = plan.spec.cell;
    let f = s * 0.5 - WALL_T * 0.5;
    let c = plan.cells[i].center;
    cell_edges(plan, i).map(|(d, edge, outer)| {
        let inward = -d;
        let tan = Vec3::new(-d.z, 0.0, d.x);
        Face { origin: c + d * f, tan, inward, half: f, edge, outer }
    })
}

/// Rise of the vault (from its springing line to its crown) that keeps doorways clear.
fn vault_rise(plan: &DungeonPlan, span: f32) -> f32 {
    let h = plan.spec.height;
    (h - DOOR_H - 0.7).min(span * 0.3).max(0.0)
}

/// Dresses every cell of a planned dungeon (called after its walls, floors and ceilings).
pub(crate) fn architect_dungeon(b: &mut WorldBuilder, plan: &DungeonPlan) {
    let st = style_of(plan);
    let spec = &plan.spec;
    let th = spec.theme;
    let s = spec.cell;
    let y = plan.pad.y;
    let h = spec.height;
    let mut rng = Rng::new(&format!("{}#arch", spec.name));
    let open_arena = spec.boss.is_some_and(|bs| bs.open_air);
    let stone = th.wall;
    let trim = th.wall.scale(1.18);
    let dark = th.wall.scale(0.62);
    let timber = Rgb::new(78, 54, 34);
    let rise = vault_rise(plan, s - WALL_T);
    let vaulted = matches!(st.ceiling, Ceiling::RibVault | Ceiling::Barrel) && rise >= 1.2;
    // Springing line of the vaults (the walls end there visually).
    let spring = if vaulted { h - rise } else { h };
    let mut out: Vec<Triangle3D> = Vec::with_capacity(plan.cells.len() * 900);
    let mut lights: Vec<PointLight> = Vec::new();

    for (i, cl) in plan.cells.iter().enumerate() {
        let faces = faces_of(plan, i);
        let floor_y = y;
        let roofed = !(cl.arena && open_arena);

        // --- Floor -----------------------------------------------------------------
        floor_pattern(&mut out, plan, i, &st, &mut rng);

        // --- Walls -----------------------------------------------------------------
        for (k, fc) in faces.iter().enumerate() {
            if fc.edge == Edge::Open {
                continue;
            }
            let fy = Face { origin: fc.origin.with_y(floor_y), ..*fc };
            if st.masonry {
                // Plinth course and a string course at the springing line / under the ceiling.
                for (u0, u1) in fy.solid_spans(0.0) {
                    fy.bx(&mut out, u0, u1, 0.0, 0.5, -0.05, 0.14, stone.scale(0.72), th.wall_mat, 0.0);
                }
                let band_top = if vaulted { spring } else { h - 0.05 };
                if roofed {
                    fy.bx(&mut out, -fy.half, fy.half, band_top - 0.32, band_top, -0.05, 0.2, trim, MAT_STONE, 0.0);
                }
                // Wall pilasters between the bays of large rooms (not on window walls).
                if s >= 11.0 && fc.edge == Edge::Solid && !(st.windows && fc.outer) {
                    for u in [-s * 0.25, s * 0.25] {
                        pilaster(&mut out, &fy, u, 0.5, if roofed { band_top } else { h }, stone, trim, th.wall_mat);
                    }
                }
            }
            if st.wainscot {
                for (u0, u1) in fy.solid_spans(0.15) {
                    fy.bx(&mut out, u0, u1, 0.0, 1.25, -0.05, 0.07, Rgb::new(84, 54, 38), MAT_WOOD, 0.0);
                    fy.bx(&mut out, u0, u1, 1.25, 1.37, -0.05, 0.11, Rgb::new(110, 74, 46), MAT_WOOD, 0.0);
                }
            }
            if let Edge::Door(dw) = fc.edge {
                door_surround(&mut out, &fy, dw, st, stone, trim, dark, timber, th.wall_mat, k, i, plan);
            }
            // Theme pieces on the solid walls.
            if fc.edge == Edge::Solid && !cl.arena {
                wall_features(&mut out, &mut lights, &fy, plan, &st, spring, roofed, &mut rng, i);
            }
            if st.gutters {
                for (u0, u1) in fy.solid_spans(0.3) {
                    if u1 - u0 > 0.8 {
                        fy.panel_flat(&mut out, u0 + 0.2, u1 - 0.2, 0.16, 0.62, 0.035, Rgb::new(40, 70, 88), MAT_WATER);
                        fy.bx(&mut out, u0 + 0.2, u1 - 0.2, 0.0, 0.1, 0.62, 0.72, stone.scale(0.85), th.wall_mat, 0.0);
                    }
                }
            }
            if st.roots {
                roots_on_wall(&mut out, &fy, h, &mut rng);
            }
        }

        // --- Corners -----------------------------------------------------------------
        if st.masonry {
            for (fa, fb) in [(0usize, 3usize), (3, 1), (1, 2), (2, 0)] {
                let (a, bb) = (&faces[fa], &faces[fb]);
                if a.edge == Edge::Open || bb.edge == Edge::Open {
                    continue;
                }
                // Corner where the two faces meet: on face `a` at the end towards `bb`.
                let u = if a.tan.dot(-bb.inward) > 0.0 { a.half } else { -a.half };
                let fa_y = Face { origin: a.origin.with_y(floor_y), ..*a };
                corner_pier(&mut out, &fa_y, u, bb, spring.min(h), stone, trim, th.wall_mat);
            }
        }
        if st.hull {
            hull_ribs(&mut out, &faces, floor_y, h, timber);
        }

        // --- Ceiling -----------------------------------------------------------------
        if roofed && !cl.arena {
            let c = cl.center.with_y(y);
            let half = s * 0.5 - WALL_T * 0.5;
            ceiling(&mut out, &st, c, half, half, h, rise, vaulted, stone, trim, timber, &faces, &mut rng);
        }
        if st.lava && !cl.arena {
            lava_seams(&mut out, cl.center.with_y(y), s, &mut rng);
        }
        if st.rails && !cl.arena {
            for &n in &cl.links {
                let d = (plan.cells[n].center - cl.center).normalize_or_zero();
                rails(&mut out, cl.center.with_y(y), cl.center.with_y(y) + d * (s * 0.5), timber);
            }
        }
    }
    // One great vault over a roofed arena.
    if !open_arena {
        if let Some(ac) = plan.arena_center() {
            let half = s - WALL_T * 0.5;
            let arise = vault_rise(plan, 2.0 * s - WALL_T);
            let faces_dummy: [Face; 4] = faces_of(plan, plan.cells.iter().position(|c| c.arena).unwrap_or(0));
            let avaulted = matches!(st.ceiling, Ceiling::RibVault | Ceiling::Barrel) && arise >= 1.2;
            ceiling(&mut out, &st, ac.with_y(y), half, half, h, arise, avaulted, stone, trim, timber, &faces_dummy, &mut rng);
        }
    }
    b.push_mesh(out, Mat4::IDENTITY, MASK_STATIC);
    b.static_lights.extend(lights);
}

impl Face {
    /// Horizontal strip on the floor along the face, `w0..w1` into the room, at height `v`.
    #[allow(clippy::too_many_arguments)]
    fn panel_flat(&self, out: &mut Vec<Triangle3D>, u0: f32, u1: f32, w0: f32, w1: f32, v: f32, col: Rgb, mat: u8) {
        push_quad(out, self.p(u0, v, w0), self.p(u1, v, w0), self.p(u1, v, w1), self.p(u0, v, w1), col, mat, 0.0, true);
    }
}

/// Engaged pilaster: base, shaft and capital against the wall at `u`.
#[allow(clippy::too_many_arguments)]
fn pilaster(out: &mut Vec<Triangle3D>, f: &Face, u: f32, hw: f32, top: f32, stone: Rgb, trim: Rgb, mat: u8) {
    f.bx(out, u - hw - 0.1, u + hw + 0.1, 0.0, 0.6, -0.05, 0.42, stone.scale(0.8), mat, 0.0);
    f.bx(out, u - hw, u + hw, 0.6, top - 0.45, -0.05, 0.3, stone.scale(1.06), mat, 0.0);
    f.bx(out, u - hw - 0.12, u + hw + 0.12, top - 0.45, top, -0.05, 0.42, trim, MAT_STONE, 0.0);
}

/// Square pier filling a room corner, rising to the springing line.
#[allow(clippy::too_many_arguments)]
fn corner_pier(out: &mut Vec<Triangle3D>, a: &Face, u_end: f32, _b: &Face, top: f32, stone: Rgb, trim: Rgb, mat: u8) {
    let sgn = u_end.signum();
    let span = |d: f32| if sgn > 0.0 { (u_end - d, u_end + 0.05) } else { (u_end - 0.05, u_end + d) };
    let (u0, u1) = span(0.6);
    a.bx(out, u0, u1, 0.0, 0.7, -0.05, 0.55, stone.scale(0.78), mat, 0.0);
    let (s0, s1) = span(0.45);
    a.bx(out, s0, s1, 0.7, top - 0.5, -0.05, 0.42, stone.scale(1.04), mat, 0.0);
    let (c0, c1) = span(0.65);
    a.bx(out, c0, c1, top - 0.5, top, -0.05, 0.6, trim, MAT_STONE, 0.0);
}

/// Arched (or timber-framed) surround of a doorway, seen from this cell.
#[allow(clippy::too_many_arguments)]
fn door_surround(
    out: &mut Vec<Triangle3D>,
    f: &Face,
    dw: f32,
    st: Style,
    stone: Rgb,
    trim: Rgb,
    dark: Rgb,
    timber: Rgb,
    mat: u8,
    _k: usize,
    _i: usize,
    _plan: &DungeonPlan,
) {
    let hw = dw * 0.5;
    if st.shoring || st.hull || (!st.masonry && st.ceiling == Ceiling::Cave) {
        // Timber frame: two posts and a cap beam (mines), or rough stones for caves.
        if st.shoring || st.hull {
            f.bx(out, -hw - 0.42, -hw - 0.06, 0.0, DOOR_H + 0.1, -0.05, 0.36, timber, MAT_WOOD, 0.0);
            f.bx(out, hw + 0.06, hw + 0.42, 0.0, DOOR_H + 0.1, -0.05, 0.36, timber, MAT_WOOD, 0.0);
            f.bx(out, -hw - 0.7, hw + 0.7, DOOR_H + 0.1, DOOR_H + 0.48, -0.05, 0.4, timber.scale(0.9), MAT_WOOD, 0.0);
        } else {
            for (u, v) in [(-hw - 0.4, 0.5), (-hw - 0.3, 1.6), (-hw - 0.45, 2.8), (hw + 0.4, 0.6), (hw + 0.35, 1.9), (hw + 0.42, 3.0), (-hw * 0.4, DOOR_H + 0.3), (hw * 0.5, DOOR_H + 0.35)] {
                f.bx(out, u - 0.45, u + 0.45, v - 0.5, v + 0.45, -0.05, 0.3, stone.scale(0.9), MAT_CRACKED_STONE, 0.0);
            }
        }
        return;
    }
    // Segmental arch: springs at `sv`, crown at the lintel (DOOR_H).
    let arise = (hw * 0.55).min(1.0);
    let sv = DOOR_H - arise;
    let n = 8;
    let arc = |t: f32| -> (f32, f32) {
        // t in [0, 1] from left springer to right springer.
        let a = PI * (1.0 - t);
        (hw * a.cos(), sv + arise * a.sin())
    };
    // Spandrels: fill the opening's upper corners through the wall thickness.
    let (w_back, w_front) = (-WALL_T * 0.5, 0.0);
    for k in 0..n {
        let (u0, v0) = arc(k as f32 / n as f32);
        let (u1, v1) = arc((k + 1) as f32 / n as f32);
        let corner_u = if k < n / 2 { -hw } else { hw };
        for w in [w_back, w_front] {
            tri(out, f.p(u0, v0, w), f.p(u1, v1, w), f.p(corner_u, DOOR_H + 0.01, w), stone, mat, 0.0);
        }
        // Intrados (underside of the arch).
        push_quad(out, f.p(u0, v0, w_back), f.p(u1, v1, w_back), f.p(u1, v1, w_front), f.p(u0, v0, w_front), stone.scale(0.85), mat, 0.0, true);
    }
    // Voussoir ring on the face, keystone, jambs with imposts.
    let ring = 0.38;
    for k in 0..n {
        let t0 = k as f32 / n as f32;
        let t1 = (k + 1) as f32 / n as f32;
        let (a0, a1) = (PI * (1.0 - t0), PI * (1.0 - t1));
        let inner = |a: f32| f.p(hw * a.cos(), sv + arise * a.sin(), 0.09);
        let outer = |a: f32| f.p((hw + ring) * a.cos(), sv + (arise + ring) * a.sin(), 0.09);
        let col = if k % 2 == 0 { trim } else { trim.scale(0.9) };
        push_quad(out, inner(a0), inner(a1), outer(a1), outer(a0), col, MAT_STONE, 0.0, true);
    }
    f.bx(out, -0.22, 0.22, DOOR_H - 0.1, DOOR_H + ring + 0.12, -0.05, 0.16, trim.scale(1.08), MAT_STONE, 0.0);
    for sg in [-1.0f32, 1.0] {
        let (u0, u1) = if sg < 0.0 { (-hw - 0.36, -hw) } else { (hw, hw + 0.36) };
        f.bx(out, u0, u1, 0.0, sv, -0.05, 0.1, stone.scale(1.08), mat, 0.0);
        let (i0, i1) = if sg < 0.0 { (-hw - 0.46, -hw + 0.08) } else { (hw - 0.08, hw + 0.46) };
        f.bx(out, i0, i1, sv - 0.2, sv, -0.05, 0.16, dark.scale(1.3), MAT_STONE, 0.0);
    }
}

/// Burial niches, prison alcoves, lancet windows, gears, wall crystals, rock lumps.
#[allow(clippy::too_many_arguments)]
fn wall_features(
    out: &mut Vec<Triangle3D>,
    lights: &mut Vec<PointLight>,
    f: &Face,
    plan: &DungeonPlan,
    st: &Style,
    spring: f32,
    roofed: bool,
    rng: &mut Rng,
    _cell: usize,
) {
    let s = plan.spec.cell;
    let h = plan.spec.height;
    let th = plan.spec.theme;
    let half = f.half;
    // Keep the wall centre free (tapestries, sconces, dead-end furniture, the chest) and
    // the bay pilasters.
    let free = |u: f32| u.abs() > 1.7 && (u.abs() - s * 0.25).abs() > 0.75 && u.abs() < half - 1.0;
    if st.loculi {
        let rows: Vec<f32> = [0.75, 1.55, 2.35, 3.15].into_iter().filter(|&v| v + 0.5 < spring - 0.4).collect();
        let mut u = -half + 1.1;
        while u < half - 1.0 {
            if free(u) {
                for &v in &rows {
                    f.panel(out, u - 0.52, u + 0.52, v - 0.06, v + 0.5, 0.012, th.wall.scale(1.2), MAT_STONE, 0.0);
                    f.panel(out, u - 0.42, u + 0.42, v, v + 0.42, 0.024, Rgb::new(16, 14, 14), MAT_STONE, 0.0);
                    if rng.range(4) == 0 {
                        // A skull peering out.
                        push_octahedron(out, f.p(u + 0.1, v + 0.14, 0.14), 0.12, 0.1, Rgb::new(206, 196, 168), MAT_STONE, 0.0);
                    }
                }
            }
            u += 1.25;
        }
    }
    if st.cells && rng.range(3) != 0 {
        let u = if rng.range(2) == 0 { -s * 0.25 } else { s * 0.25 };
        let w = (s * 0.22).clamp(1.6, 2.6);
        if u.abs() + w * 0.5 < half - 0.4 {
            f.panel(out, u - w * 0.5, u + w * 0.5, 0.0, 2.7, 0.015, Rgb::new(12, 11, 12), MAT_STONE, 0.0);
            f.bx(out, u - w * 0.5 - 0.2, u + w * 0.5 + 0.2, 2.7, 3.0, -0.05, 0.18, th.wall.scale(0.8), MAT_STONE, 0.0);
            let mut bars = build_prison_bars(w, 2.7);
            let yaw = f.inward.x.atan2(f.inward.z);
            crate::engine::mesh::transform_mesh(&mut bars, Mat4::from_translation(f.p(u, 0.0, 0.16)) * Mat4::from_rotation_y(yaw));
            out.extend(bars);
        }
    }
    if st.windows && f.outer && roofed {
        let top = (spring - 0.5).min(h - 0.8);
        let bottom = (DOOR_H - 0.4).max(2.4);
        if top - bottom > 2.0 {
            let glass = [Rgb::new(200, 60, 60), Rgb::new(70, 110, 210), Rgb::new(220, 180, 70), Rgb::new(90, 170, 110)];
            for u in [-s * 0.25, s * 0.25] {
                if u.abs() + 0.8 > half - 0.6 {
                    continue;
                }
                lancet(out, f, u, bottom, top, 0.55, th.wall.scale(1.15), glass[rng.range(glass.len())]);
            }
            lights.push(PointLight::new(f.p(0.0, (bottom + top) * 0.5, 1.6), Rgb::new(200, 210, 255), s * 0.6, 0.55));
        }
    }
    if st.gears && rng.range(2) == 0 {
        let u = if rng.range(2) == 0 { -s * 0.25 } else { s * 0.25 };
        let r = 0.9 + rng.f() * 0.6;
        if u.abs() + r < half - 0.3 && 2.0 + r < h - 0.6 {
            gear(out, f, u, 2.2 + r * 0.6, r, rng.f() * 0.5);
        }
    }
    if st.crystals && rng.range(2) == 0 {
        let u = (rng.f() - 0.5) * 2.0 * (half - 1.2);
        if free(u) {
            for k in 0..3 {
                let p = f.p(u + (k as f32 - 1.0) * 0.35, 0.3 + rng.f() * 1.8, 0.2);
                push_octahedron(out, p, 0.18 + rng.f() * 0.12, 0.45 + rng.f() * 0.4, th.light, MAT_GLASS, 0.85);
            }
            lights.push(PointLight::new(f.p(u, 1.2, 0.8), th.light, 6.0, 0.8));
        }
    }
    if st.ceiling == Ceiling::Cave {
        // Lumpy rock against the wall.
        let n = (s * 0.8) as usize;
        for _ in 0..n {
            let u = (rng.f() - 0.5) * 2.0 * half;
            let v = rng.f() * h;
            if u.abs() < 1.6 && v < 3.4 {
                continue;
            }
            let r = 0.4 + rng.f() * 0.7;
            let w = 0.15 + rng.f() * 0.3;
            let col = th.wall.scale(0.8 + rng.f() * 0.4);
            f.bx(out, u - r, u + r, v - r * 0.7, v + r * 0.7, -0.1, w, col, MAT_CRACKED_STONE, 0.0);
        }
    }
    if st.shoring {
        // Timber sets every ~3.5 m: two posts against the wall.
        let mut u = -half + 1.2;
        while u < half - 0.6 {
            if u.abs() > 1.4 {
                f.bx(out, u - 0.16, u + 0.16, 0.0, h, -0.05, 0.3, Rgb::new(84, 58, 36), MAT_WOOD, 0.0);
            }
            u += 3.4;
        }
    }
    if st.icicles && roofed {
        let mut u = -half + 0.5;
        while u < half - 0.4 {
            let len = 0.3 + rng.f() * 0.9;
            push_frustum_prism(out, f.p(u, spring - 0.32, 0.12), f.p(u, spring - 0.32 - len, 0.12), 0.08, 0.005, 4, true, false, Rgb::new(200, 228, 255), crate::engine::renderer3d::MAT_ICE, 0.0);
            u += 0.45 + rng.f() * 0.6;
        }
    }
}

/// Tall pointed window with emissive stained glass, mullion and sill.
#[allow(clippy::too_many_arguments)]
fn lancet(out: &mut Vec<Triangle3D>, f: &Face, u: f32, v0: f32, v1: f32, hw: f32, stone: Rgb, glass: Rgb) {
    let point = hw * 1.3;
    let vs = v1 - point;
    // Recess and glass.
    f.panel(out, u - hw, u + hw, v0, vs, 0.02, glass, MAT_GLASS, 0.9);
    tri(out, f.p(u - hw, vs, 0.02), f.p(u + hw, vs, 0.02), f.p(u, v1, 0.02), glass.scale(0.9), MAT_GLASS, 0.9);
    // Frame.
    f.bx(out, u - hw - 0.16, u - hw, v0, vs, -0.05, 0.12, stone, MAT_STONE, 0.0);
    f.bx(out, u + hw, u + hw + 0.16, v0, vs, -0.05, 0.12, stone, MAT_STONE, 0.0);
    bar(out, f.p(u - hw - 0.08, vs, 0.06), f.p(u, v1 + 0.12, 0.06), 0.09, stone, MAT_STONE);
    bar(out, f.p(u + hw + 0.08, vs, 0.06), f.p(u, v1 + 0.12, 0.06), 0.09, stone, MAT_STONE);
    f.bx(out, u - 0.04, u + 0.04, v0, vs, -0.05, 0.08, stone.scale(0.8), MAT_STONE, 0.0);
    f.bx(out, u - hw - 0.25, u + hw + 0.25, v0 - 0.18, v0, -0.05, 0.28, stone.scale(0.9), MAT_STONE, 0.0);
}

/// Toothed cog wheel standing out from the wall.
fn gear(out: &mut Vec<Triangle3D>, f: &Face, u: f32, v: f32, r: f32, phase: f32) {
    let brass = Rgb::new(150, 118, 62);
    push_frustum_prism(out, f.p(u, v, 0.0), f.p(u, v, 0.14), r, r, 14, true, true, brass, MAT_METAL, 0.0);
    push_frustum_prism(out, f.p(u, v, 0.14), f.p(u, v, 0.3), r * 0.22, r * 0.22, 8, true, true, Rgb::new(70, 66, 62), MAT_METAL, 0.0);
    let teeth = (r * 9.0) as usize;
    for k in 0..teeth {
        let a = phase + k as f32 / teeth as f32 * std::f32::consts::TAU;
        let (ca, sa) = (a.cos(), a.sin());
        let p0 = f.p(u + ca * r * 0.92, v + sa * r * 0.92, 0.07);
        let p1 = f.p(u + ca * (r + 0.18), v + sa * (r + 0.18), 0.07);
        bar(out, p0, p1, 0.07, brass.scale(0.9), MAT_METAL);
    }
}

/// Hanging roots and creepers from the top of the wall.
fn roots_on_wall(out: &mut Vec<Triangle3D>, f: &Face, h: f32, rng: &mut Rng) {
    let n = 3 + rng.range(4);
    for _ in 0..n {
        let u = (rng.f() - 0.5) * 2.0 * (f.half - 0.4);
        if let Edge::Door(dw) = f.edge {
            if u.abs() < dw * 0.5 + 0.4 {
                continue;
            }
        }
        let len = 1.2 + rng.f() * (h * 0.45);
        let green = rng.range(2) == 0;
        let col = if green { Rgb::new(58, 96, 44) } else { Rgb::new(70, 52, 34) };
        let mat = if green { MAT_FOLIAGE } else { MAT_WOOD };
        let mut p = f.p(u, h, 0.06);
        let segs = 4;
        for _ in 0..segs {
            let q = p + Vec3::new(0.0, -len / segs as f32, 0.0) + f.tan * ((rng.f() - 0.5) * 0.4) + f.inward * (rng.f() * 0.08);
            bar(out, p, q, 0.045, col, mat);
            p = q;
        }
    }
}

/// Curved hull ribs along the long sides (ghost ship).
fn hull_ribs(out: &mut Vec<Triangle3D>, faces: &[Face; 4], floor: f32, h: f32, timber: Rgb) {
    for f in faces {
        if f.edge == Edge::Open {
            continue;
        }
        let fy = Face { origin: f.origin.with_y(floor), ..*f };
        let mut u = -f.half + 0.5;
        while u < f.half - 0.3 {
            if let Edge::Door(dw) = f.edge {
                if u.abs() < dw * 0.5 + 0.5 {
                    u += 1.1;
                    continue;
                }
            }
            let pts = [fy.p(u, 0.0, 0.05), fy.p(u, h * 0.45, 0.32), fy.p(u, h * 0.8, 0.24), fy.p(u, h, 0.02)];
            for w in pts.windows(2) {
                bar(out, w[0], w[1], 0.11, timber, MAT_WOOD);
            }
            u += 1.1;
        }
    }
}

/// Floor of a cell: flagstones, planks or rough rock patches.
fn floor_pattern(out: &mut Vec<Triangle3D>, plan: &DungeonPlan, i: usize, st: &Style, rng: &mut Rng) {
    let s = plan.spec.cell;
    let th = plan.spec.theme;
    let c = plan.cells[i].center;
    let y = plan.pad.y + 0.012;
    let half = s * 0.5 - WALL_T * 0.5;
    let mat = th.floor_mat;
    match st.floor {
        1 => {
            // Planks along x.
            let pw = 0.32;
            let n = (2.0 * half / pw) as usize;
            for k in 0..n {
                let z0 = c.z - half + k as f32 * pw;
                let mut x = c.x - half;
                while x < c.x + half - 0.05 {
                    let len = (1.6 + rng.f() * 2.4).min(c.x + half - x);
                    let col = th.floor.scale(0.86 + rng.f() * 0.28);
                    push_quad(out, Vec3::new(x + 0.02, y, z0 + 0.025), Vec3::new(x + len - 0.02, y, z0 + 0.025), Vec3::new(x + len - 0.02, y, z0 + pw - 0.025), Vec3::new(x + 0.02, y, z0 + pw - 0.025), col, mat, 0.0, false);
                    x += len;
                }
            }
        }
        2 => {
            // Rough rock: scattered slabs and rubble near the walls.
            for _ in 0..(s as usize) {
                let px = c.x + (rng.f() - 0.5) * 2.0 * (half - 0.6);
                let pz = c.z + (rng.f() - 0.5) * 2.0 * (half - 0.6);
                let r = 0.4 + rng.f() * 0.9;
                let col = th.floor.scale(0.8 + rng.f() * 0.45);
                let a = rng.f() * PI;
                let (ca, sa) = (a.cos() * r, a.sin() * r);
                push_quad(out, Vec3::new(px + ca, y, pz + sa), Vec3::new(px - sa, y, pz + ca), Vec3::new(px - ca, y, pz - sa), Vec3::new(px + sa, y, pz - ca), col, mat, 0.0, false);
            }
            for _ in 0..(s as usize / 2) {
                let edge = rng.range(4);
                let t = (rng.f() - 0.5) * 2.0 * (half - 0.5);
                let (px, pz) = match edge {
                    0 => (c.x + t, c.z - half + 0.35),
                    1 => (c.x + t, c.z + half - 0.35),
                    2 => (c.x - half + 0.35, c.z + t),
                    _ => (c.x + half - 0.35, c.z + t),
                };
                let r = 0.15 + rng.f() * 0.25;
                push_box_bounds(out, Vec3::new(px - r, y - 0.01, pz - r), Vec3::new(px + r, y + r * 1.1, pz + r), th.wall.scale(0.75 + rng.f() * 0.3), MAT_CRACKED_STONE, 0.0);
            }
        }
        _ => {
            // Flagstones in staggered courses, a darker border along the walls.
            let border = 0.55;
            let inner = half - border;
            let n = ((2.0 * inner) / 1.7).round().max(2.0) as usize;
            let cs = 2.0 * inner / n as f32;
            for r in 0..n {
                let z0 = c.z - inner + r as f32 * cs;
                let off = if r % 2 == 0 { 0.0 } else { cs * 0.5 };
                let mut x = c.x - inner;
                let mut first = true;
                while x < c.x + inner - 0.05 {
                    let w = if first && off > 0.0 { off } else { cs };
                    first = false;
                    let x1 = (x + w).min(c.x + inner);
                    let col = th.floor.scale(0.88 + rng.f() * 0.26);
                    push_quad(out, Vec3::new(x + 0.04, y, z0 + 0.04), Vec3::new(x1 - 0.04, y, z0 + 0.04), Vec3::new(x1 - 0.04, y, z0 + cs - 0.04), Vec3::new(x + 0.04, y, z0 + cs - 0.04), col, mat, 0.0, false);
                    x = x1;
                }
            }
            let bc = th.floor.scale(0.74);
            let (x0, x1, z0, z1) = (c.x - half, c.x + half, c.z - half, c.z + half);
            for (a, b2, cc, d) in [
                ((x0, z0), (x1, z0), (x1, z0 + border - 0.03), (x0, z0 + border - 0.03)),
                ((x0, z1 - border + 0.03), (x1, z1 - border + 0.03), (x1, z1), (x0, z1)),
                ((x0, z0 + border), (x0 + border - 0.03, z0 + border), (x0 + border - 0.03, z1 - border), (x0, z1 - border)),
                ((x1 - border + 0.03, z0 + border), (x1, z0 + border), (x1, z1 - border), (x1 - border + 0.03, z1 - border)),
            ] {
                push_quad(out, Vec3::new(a.0, y, a.1), Vec3::new(b2.0, y, b2.1), Vec3::new(cc.0, y, cc.1), Vec3::new(d.0, y, d.1), bc, mat, 0.0, false);
            }
        }
    }
}

/// Ceiling of a room `[c.x +- hx] x [c.z +- hz]` whose flat slab sits at `c.y + h`.
#[allow(clippy::too_many_arguments)]
fn ceiling(
    out: &mut Vec<Triangle3D>,
    st: &Style,
    c: Vec3,
    hx: f32,
    hz: f32,
    h: f32,
    rise: f32,
    vaulted: bool,
    stone: Rgb,
    trim: Rgb,
    timber: Rgb,
    faces: &[Face; 4],
    rng: &mut Rng,
) {
    let top = c.y + h - 0.02;
    match st.ceiling {
        Ceiling::RibVault if vaulted => rib_vault(out, c, hx, hz, top - rise, top, stone, trim),
        Ceiling::Barrel if vaulted => {
            // Axis along the side with the most doorways (or x).
            let doors_x = faces[2..].iter().filter(|f| matches!(f.edge, Edge::Door(_))).count();
            let doors_z = faces[..2].iter().filter(|f| matches!(f.edge, Edge::Door(_))).count();
            barrel_vault(out, c, hx, hz, top - rise, rise, doors_z > doors_x, stone, trim);
        }
        Ceiling::Cave => {
            let n = ((hx * hz) * 0.12) as usize + 3;
            for _ in 0..n {
                let p = Vec3::new(c.x + (rng.f() - 0.5) * 2.0 * hx * 0.9, top, c.z + (rng.f() - 0.5) * 2.0 * hz * 0.9);
                let len = 0.4 + rng.f() * (h * 0.22).min(1.8);
                let r = 0.18 + rng.f() * 0.3;
                push_frustum_prism(out, p, p - Vec3::Y * len, r, 0.02, 5, true, false, stone.scale(0.8 + rng.f() * 0.3), MAT_CRACKED_STONE, 0.0);
            }
            for _ in 0..(n / 2) {
                let p = Vec3::new(c.x + (rng.f() - 0.5) * 2.0 * hx * 0.8, top, c.z + (rng.f() - 0.5) * 2.0 * hz * 0.8);
                let r = 0.8 + rng.f() * 1.2;
                push_box_bounds(out, p - Vec3::new(r, r * 0.45, r * 0.8), p + Vec3::new(r, 0.05, r * 0.8), stone.scale(0.7 + rng.f() * 0.3), MAT_CRACKED_STONE, 0.0);
            }
            if st.shoring {
                // Cross beams under the rock.
                for dz in [-hz * 0.45, hz * 0.45] {
                    push_box_bounds(out, Vec3::new(c.x - hx, top - 0.42, c.z + dz - 0.17), Vec3::new(c.x + hx, top - 0.05, c.z + dz + 0.17), timber, MAT_WOOD, 0.0);
                }
            }
        }
        _ => {
            // Timber: joists across z every ~1.4 m, a girder along x.
            let n = ((2.0 * hx) / 1.4).floor().max(2.0) as usize;
            for k in 0..=n {
                let x = c.x - hx + 2.0 * hx * k as f32 / n as f32;
                push_box_bounds(out, Vec3::new(x - 0.13, top - 0.34, c.z - hz), Vec3::new(x + 0.13, top, c.z + hz), timber.scale(0.92 + 0.12 * (k % 2) as f32), MAT_WOOD, 0.0);
            }
            push_box_bounds(out, Vec3::new(c.x - hx, top - 0.72, c.z - 0.22), Vec3::new(c.x + hx, top - 0.3, c.z + 0.22), timber.scale(0.85), MAT_WOOD, 0.0);
            if !st.hull {
                // Knee braces where the girder meets the end walls.
                for sx in [-1.0f32, 1.0] {
                    let a = Vec3::new(c.x + sx * hx, top - 1.7, c.z);
                    let b = Vec3::new(c.x + sx * (hx - 1.1), top - 0.6, c.z);
                    bar(out, a, b, 0.1, timber.scale(0.8), MAT_WOOD);
                }
            }
            let _ = (stone, trim);
        }
    }
}

/// Quadripartite rib vault: four webs meeting at a carved boss, diagonal and wall ribs.
#[allow(clippy::too_many_arguments)]
fn rib_vault(out: &mut Vec<Triangle3D>, c: Vec3, hx: f32, hz: f32, spring: f32, crown: f32, stone: Rgb, trim: Rgb) {
    let rise = crown - spring;
    let corners = [Vec3::new(c.x - hx, spring, c.z - hz), Vec3::new(c.x + hx, spring, c.z - hz), Vec3::new(c.x + hx, spring, c.z + hz), Vec3::new(c.x - hx, spring, c.z + hz)];
    let boss = Vec3::new(c.x, crown, c.z);
    let wall_rise = rise * 0.78;
    let (n, m) = (6usize, 4usize);
    let web = stone.scale(0.92);
    for ci in 0..4 {
        let a = corners[ci];
        let b = corners[(ci + 1) % 4];
        let wall_pt = |k: usize| {
            let t = k as f32 / n as f32;
            let p = a.lerp(b, t);
            Vec3::new(p.x, spring + wall_rise * (t * PI).sin(), p.z)
        };
        let grid = |k: usize, j: usize| {
            let w = wall_pt(k);
            let s = j as f32 / m as f32;
            let hpos = Vec3::new(w.x, 0.0, w.z).lerp(Vec3::new(boss.x, 0.0, boss.z), s);
            let yy = w.y + (crown - w.y) * (s * FRAC_PI_2).sin();
            Vec3::new(hpos.x, yy, hpos.z)
        };
        for k in 0..n {
            for j in 0..m {
                let shade = if (k + j) % 2 == 0 { web } else { web.scale(0.95) };
                push_quad(out, grid(k, j), grid(k + 1, j), grid(k + 1, j + 1), grid(k, j + 1), shade, MAT_STONE, 0.0, true);
            }
        }
        // Wall rib.
        for k in 0..n {
            bar(out, wall_pt(k) - Vec3::Y * 0.05, wall_pt(k + 1) - Vec3::Y * 0.05, 0.13, trim, MAT_STONE);
        }
        // Diagonal rib from this corner to the boss.
        let diag = |j: usize| {
            let s = j as f32 / m as f32;
            let p = a.lerp(boss, s);
            Vec3::new(p.x, spring + rise * (s * FRAC_PI_2).sin() - 0.08, p.z)
        };
        for j in 0..m {
            bar(out, diag(j), diag(j + 1), 0.14, trim, MAT_STONE);
        }
    }
    push_octahedron(out, boss - Vec3::Y * 0.2, 0.42, 0.3, trim.scale(1.1), MAT_STONE, 0.0);
}

/// Segmental barrel vault along x (or z when `along_z`) with transverse arches.
#[allow(clippy::too_many_arguments)]
fn barrel_vault(out: &mut Vec<Triangle3D>, c: Vec3, hx: f32, hz: f32, spring: f32, rise: f32, along_z: bool, stone: Rgb, trim: Rgb) {
    let (span_half, len_half) = if along_z { (hx, hz) } else { (hz, hx) };
    let n = 10usize;
    // Cross-section point at parameter t in [0, 1] (wall to wall), offset `l` along the axis.
    let pt = |t: f32, l: f32| {
        let a = PI * (1.0 - t);
        let across = span_half * a.cos();
        let up = spring + rise * a.sin();
        if along_z {
            Vec3::new(c.x + across, up, c.z + l)
        } else {
            Vec3::new(c.x + l, up, c.z + across)
        }
    };
    let l0 = -len_half - WALL_T * 0.5;
    let l1 = len_half + WALL_T * 0.5;
    for k in 0..n {
        let t0 = k as f32 / n as f32;
        let t1 = (k + 1) as f32 / n as f32;
        let col = if k % 2 == 0 { stone.scale(0.9) } else { stone.scale(0.86) };
        push_quad(out, pt(t0, l0), pt(t1, l0), pt(t1, l1), pt(t0, l1), col, MAT_STONE, 0.0, true);
    }
    // Transverse arches.
    let bays = ((2.0 * len_half) / 3.2).round().max(1.0) as usize;
    for bi in 0..=bays {
        let l = -len_half + 2.0 * len_half * bi as f32 / bays as f32;
        let l = l.clamp(-len_half + 0.2, len_half - 0.2);
        for k in 0..n {
            let t0 = k as f32 / n as f32;
            let t1 = (k + 1) as f32 / n as f32;
            bar(out, pt(t0, l) - Vec3::Y * 0.1, pt(t1, l) - Vec3::Y * 0.1, 0.17, trim, MAT_STONE);
        }
    }
}

/// Glowing cracks in the floor (ash and ember dungeons).
fn lava_seams(out: &mut Vec<Triangle3D>, c: Vec3, s: f32, rng: &mut Rng) {
    if rng.range(3) == 0 {
        return;
    }
    let half = s * 0.5 - 1.2;
    let mut p = Vec3::new(c.x + (rng.f() - 0.5) * half, c.y + 0.02, c.z + (rng.f() - 0.5) * half);
    let mut dir = rng.f() * std::f32::consts::TAU;
    for _ in 0..5 {
        dir += (rng.f() - 0.5) * 1.4;
        let len = 0.8 + rng.f() * 1.4;
        let q = Vec3::new((p.x + dir.cos() * len).clamp(c.x - half, c.x + half), p.y, (p.z + dir.sin() * len).clamp(c.z - half, c.z + half));
        let side = Vec3::new(-(q.z - p.z), 0.0, q.x - p.x).normalize_or_zero() * 0.07;
        push_quad(out, p - side, q - side, q + side, p + side, Rgb::new(255, 110, 30), MAT_LAVA, 1.2, false);
        p = q;
    }
}

/// Mine-cart rails from `a` to `b` (on the floor).
fn rails(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3, timber: Rgb) {
    let d = b - a;
    let len = d.length();
    if len < 0.5 {
        return;
    }
    let dir = d / len;
    let side = Vec3::new(-dir.z, 0.0, dir.x);
    let mut t = 0.4;
    while t < len {
        let p = a + dir * t + Vec3::Y * 0.02;
        push_box_bounds(out, (p - side * 0.7 - dir * 0.12).min(p + side * 0.7 + dir * 0.12), (p - side * 0.7 - dir * 0.12).max(p + side * 0.7 + dir * 0.12) + Vec3::Y * 0.06, timber.scale(0.8), MAT_WOOD, 0.0);
        t += 0.8;
    }
    for sg in [-0.45f32, 0.45] {
        let p0 = a + side * sg + Vec3::Y * 0.1;
        let p1 = b + side * sg + Vec3::Y * 0.1;
        bar(out, p0, p1, 0.035, Rgb::new(110, 104, 98), MAT_METAL);
    }
}

// =============================================================================
// Exterior
// =============================================================================

/// Gateway, parapet and plinth of a built dungeon, or the mound over a buried one.
/// Returns `true` when the dungeon is buried (the region dresser then skips its towers,
/// buttresses and roof).
pub(crate) fn exterior(b: &mut WorldBuilder, plan: &DungeonPlan) -> bool {
    // Underground, or with a bespoke exterior elsewhere (citadel walls, the ship's hull,
    // Ashcrown's ramparts, the World Tree).
    if plan.spec.depth < 0.0 || matches!(plan.spec.name, "Frost Citadel" | "Ghost Ship" | "Ashcrown Fortress" | "Canopy Hollow") {
        return false;
    }
    let pitched = matches!(plan.spec.name, "Vesper Manor" | "Oblivion Prison" | "Black Ford Fort" | "Greystone Lighthouse" | "Ashenvale Cisterns");
    let st = style_of(plan);
    let s = plan.spec.cell;
    let (x0, z0) = (plan.gx0, plan.gz0);
    let (x1, z1) = (x0 + plan.cols as f32 * s, z0 + plan.rows as f32 * s);
    let (y, h) = (plan.pad.y, plan.spec.height);
    let th = plan.spec.theme;
    let door = plan.outside_entrance();
    let inward = (plan.cells[plan.entrance].center - door).with_y(0.0).normalize_or_zero();
    // Doorway centre on the outer wall face.
    let face_off = s * 0.5 + WALL_T * 0.5;
    let door_face = plan.cells[plan.entrance].center - inward * face_off;
    let mut rng = Rng::new(&format!("{}#ext", plan.spec.name));
    let mut out: Vec<Triangle3D> = Vec::new();

    if let Some(kind) = st.mound {
        mound(b, &mut out, plan, kind, (x0, x1, z0, z1), y, h, door_face, inward, &mut rng);
        b.push_mesh(out, Mat4::IDENTITY, MASK_STATIC);
        return true;
    }

    let stone = th.wall;
    let o = WALL_T * 0.5;
    // Battered plinth all around (skipping the doorway).
    let gap = ENTRANCE_W * 0.5 + 0.9;
    for (a, bb, n) in [
        (Vec3::new(x0 - o, y, z0 - o), Vec3::new(x1 + o, y, z0 - o), Vec3::new(0.0, 0.0, -1.0)),
        (Vec3::new(x0 - o, y, z1 + o), Vec3::new(x1 + o, y, z1 + o), Vec3::new(0.0, 0.0, 1.0)),
        (Vec3::new(x0 - o, y, z0 - o), Vec3::new(x0 - o, y, z1 + o), Vec3::new(-1.0, 0.0, 0.0)),
        (Vec3::new(x1 + o, y, z0 - o), Vec3::new(x1 + o, y, z1 + o), Vec3::new(1.0, 0.0, 0.0)),
    ] {
        let dir = (bb - a).normalize();
        let len = (bb - a).length();
        let on_door_side = n.dot(-inward) > 0.9;
        let t_door = (door_face - a).dot(dir);
        let spans: Vec<(f32, f32)> = if on_door_side { vec![(0.0, t_door - gap), (t_door + gap, len)] } else { vec![(0.0, len)] };
        for (t0, t1) in spans {
            if t1 - t0 < 0.2 {
                continue;
            }
            let p0 = a + dir * t0;
            let p1 = a + dir * t1;
            // Sloped talus: a quad leaning out from the wall.
            push_quad(&mut out, p0 + Vec3::Y * 1.3, p1 + Vec3::Y * 1.3, p1 + n * 0.7 - Vec3::Y * 0.4, p0 + n * 0.7 - Vec3::Y * 0.4, stone.scale(0.78), th.wall_mat, 0.0, true);
            push_box_bounds(&mut out, (p0 + Vec3::Y * 1.3).min(p1 + n * 0.12 + Vec3::Y * 1.55), (p0 + Vec3::Y * 1.3).max(p1 + n * 0.12 + Vec3::Y * 1.55), stone.scale(0.9), MAT_STONE, 0.0);
            // String course under the parapet.
            push_box_bounds(&mut out, (p0 + Vec3::Y * (h - 0.2)).min(p1 + n * 0.25 + Vec3::Y * (h + 0.15)), (p0 + Vec3::Y * (h - 0.2)).max(p1 + n * 0.25 + Vec3::Y * (h + 0.15)), stone.scale(1.12), MAT_STONE, 0.0);
            // Arrow slits / small windows along the long walls.
            let mut t = t0 + 2.6;
            while t < t1 - 2.0 {
                let p = a + dir * t + n * 0.02;
                let lo = p + Vec3::Y * (h * 0.45);
                push_quad(&mut out, lo - dir * 0.14, lo + dir * 0.14, lo + dir * 0.14 + Vec3::Y * 1.3, lo - dir * 0.14 + Vec3::Y * 1.3, Rgb::new(14, 12, 12), MAT_STONE, 0.0, true);
                t += 4.4 + rng.f() * 1.6;
            }
        }
        // Crenellated parapet on the full side (flat roofs only).
        if pitched {
            continue;
        }
        let top = y + h + 0.8;
        let mut t = 0.0;
        let mut k = 0;
        while t < len {
            let t1 = (t + 0.9).min(len);
            let p0 = a + dir * t;
            let p1 = a + dir * t1;
            let hgt = if k % 2 == 0 { 1.25 } else { 0.55 };
            push_box_bounds(&mut out, (p0 - n * 0.05 + Vec3::Y * top).min(p1 + n * 0.45 + Vec3::Y * (top + hgt)), (p0 - n * 0.05 + Vec3::Y * top).max(p1 + n * 0.45 + Vec3::Y * (top + hgt)), stone.scale(0.95), th.wall_mat, 0.0);
            t = t1;
            k += 1;
        }
    }
    // Gateway: a deep pointed arch in front of the doorway, with steps.
    let gw = ENTRANCE_W + 1.7;
    let gh = (DOOR_H + 2.6).min(h + 0.6);
    let yaw = (-inward).x.atan2((-inward).z);
    let mut arch = build_gothic_arch(gw, gh, 1.3, stone.scale(1.12));
    crate::engine::mesh::transform_mesh(&mut arch, Mat4::from_translation(door_face.with_y(y) - inward * 0.65) * Mat4::from_rotation_y(yaw));
    out.extend(arch);
    // Jamb colliders (the arch's piers stand outside the wall).
    let side = Vec3::new(-inward.z, 0.0, inward.x);
    for sg in [-1.0f32, 1.0] {
        let c = door_face.with_y(y) - inward * 0.65 + side * sg * (gw * 0.5 - 0.37);
        let ext = side.abs() * 0.38 + inward.abs() * 0.68;
        b.walls.push(WallAabb {
            min: Vec3::new(c.x - ext.x, y, c.z - ext.z),
            max: Vec3::new(c.x + ext.x, y + gh, c.z + ext.z),
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
            blocks_while_wall_intact: None,
            blocks_while_tavern_room_locked: None,
            blocks_camera_only: false,
        });
    }
    // Two shallow steps out of the gateway (walkable: under the step height).
    for k in 0..2 {
        let c = door_face.with_y(y) - inward * (1.6 + k as f32 * 0.55);
        let hh = 0.12 - k as f32 * 0.06;
        let half = side.abs() * (gw * 0.5 - 0.2 + k as f32 * 0.3) + inward.abs() * 0.28;
        push_box_bounds(&mut out, c - half - Vec3::Y * 0.4, c + half + Vec3::Y * hh, stone.scale(0.85), MAT_STONE, 0.0);
    }
    b.push_mesh(out, Mat4::IDENTITY, MASK_STATIC);
    false
}

/// Rocky / grassy hill over a buried dungeon, with its portal.
#[allow(clippy::too_many_arguments)]
fn mound(
    b: &mut WorldBuilder,
    out: &mut Vec<Triangle3D>,
    plan: &DungeonPlan,
    kind: Mound,
    (x0, x1, z0, z1): (f32, f32, f32, f32),
    y: f32,
    h: f32,
    door_face: Vec3,
    inward: Vec3,
    rng: &mut Rng,
) {
    let (rock, top_col, top_mat) = match kind {
        Mound::Mine => (Rgb::new(96, 86, 74), Rgb::new(88, 96, 62), MAT_MOSSY_STONE),
        Mound::Barrow => (Rgb::new(84, 82, 66), Rgb::new(70, 104, 52), crate::engine::renderer3d::MAT_GRASS),
        Mound::Crag => (Rgb::new(52, 46, 48), Rgb::new(60, 52, 52), MAT_CRACKED_STONE),
    };
    let o = WALL_T * 0.5;
    let reach = 3.2; // how far the skirt foot lies from the wall
    let top_y = y + h + 0.8;
    let crest = (h * 0.55).clamp(3.0, 6.0);
    let (cx, cz) = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
    let gap = 4.2; // half width of the portal opening in the skirt
    // Perimeter rings: foot (outside, on the ground), eaves (wall top), crest (over the roof).
    let step = 2.4;
    let counts = [((x1 - x0) / step).ceil().max(1.0) as usize, ((z1 - z0) / step).ceil().max(1.0) as usize];
    let ring = |off: f32, yy: f32, jit: f32, rng: &mut Rng| -> Vec<Vec3> {
        let (ax0, ax1, az0, az1) = (x0 - o - off, x1 + o + off, z0 - o - off, z1 + o + off);
        let mut pts = Vec::new();
        let edges = [((ax0, az0), (ax1, az0), counts[0]), ((ax1, az0), (ax1, az1), counts[1]), ((ax1, az1), (ax0, az1), counts[0]), ((ax0, az1), (ax0, az0), counts[1])];
        for ((sx, sz), (ex, ez), n) in edges {
            for k in 0..n {
                let t = k as f32 / n as f32;
                let mut p = Vec3::new(sx + (ex - sx) * t, yy, sz + (ez - sz) * t);
                let outv = Vec3::new(p.x - cx, 0.0, p.z - cz).normalize_or_zero();
                p += outv * (rng.f() * jit) + Vec3::Y * ((rng.f() - 0.5) * jit);
                pts.push(p);
            }
        }
        pts
    };
    let foot = ring(reach, y - 0.6, 0.9, rng);
    let eave = ring(0.25, top_y, 0.7, rng);
    let shoulder = ring(-((x1 - x0).min(z1 - z0) * 0.18), top_y + crest * 0.7, 1.0, rng);
    let n = foot.len().min(eave.len()).min(shoulder.len());
    let in_gap = |p: Vec3| {
        let d = p - door_face;
        (d.dot(-inward)) > -1.0 && Vec3::new(d.x, 0.0, d.z).dot(Vec3::new(-inward.z, 0.0, inward.x)).abs() < gap + 0.6
    };
    for k in 0..n {
        let k1 = (k + 1) % n;
        let (f0, f1, e0, e1, s0, s1) = (foot[k], foot[k1], eave[k], eave[k1], shoulder[k], shoulder[k1]);
        let shade = 0.85 + rng.f() * 0.3;
        if !(in_gap(f0) || in_gap(f1)) {
            push_quad(out, f0, f1, e1, e0, rock.scale(shade), MAT_CRACKED_STONE, 0.0, true);
        }
        push_quad(out, e0, e1, s1, s0, rock.lerp(top_col, 0.5).scale(shade), top_mat, 0.0, true);
    }
    // Crest: fan from the shoulder ring to a ridge point over the middle.
    let peak = Vec3::new(cx + (rng.f() - 0.5) * 2.0, top_y + crest, cz + (rng.f() - 0.5) * 2.0);
    for k in 0..n {
        let k1 = (k + 1) % n;
        tri(out, shoulder[k], shoulder[k1], peak, top_col.scale(0.85 + rng.f() * 0.3), top_mat, 0.0);
    }
    // Boulders on the slopes.
    for k in (0..n).step_by(3) {
        if in_gap(foot[k]) {
            continue;
        }
        let p = foot[k].lerp(eave[k], 0.35 + rng.f() * 0.3);
        let r = 0.7 + rng.f() * 0.9;
        push_box_bounds(out, p - Vec3::splat(r), p + Vec3::new(r, r * 0.8, r), rock.scale(0.75 + rng.f() * 0.3), MAT_CRACKED_STONE, 0.0);
    }
    // Skirt colliders: a band out from each wall, broken at the portal.
    let side = Vec3::new(-inward.z, 0.0, inward.x);
    let band = reach - 0.25;
    let mut push = |min: Vec3, max: Vec3| {
        b.walls.push(WallAabb { min, max, blocks_while_shortcut_locked: None, fog_gate_boss: None, blocks_while_wall_intact: None, blocks_while_tavern_room_locked: None, blocks_camera_only: false });
    };
    let yy0 = y - 1.0;
    let yy1 = y + h;
    for (min, max) in [
        (Vec3::new(x0 - o - band, yy0, z0 - o - band), Vec3::new(x1 + o + band, yy1, z0 - o)),
        (Vec3::new(x0 - o - band, yy0, z1 + o), Vec3::new(x1 + o + band, yy1, z1 + o + band)),
        (Vec3::new(x0 - o - band, yy0, z0 - o), Vec3::new(x0 - o, yy1, z1 + o)),
        (Vec3::new(x1 + o, yy0, z0 - o), Vec3::new(x1 + o + band, yy1, z1 + o)),
    ] {
        // Split the band crossing the portal.
        let c = (min + max) * 0.5;
        let faces_portal = (Vec3::new(c.x - door_face.x, 0.0, c.z - door_face.z)).dot(-inward) > 0.0
            && (max - min).dot(side.abs()) > (max - min).dot(inward.abs());
        if faces_portal {
            let along = side.abs();
            let lo = min.dot(along);
            let hi = max.dot(along);
            let d = door_face.dot(along);
            let base_min = min - along * lo;
            let base_max = max - along * hi;
            if d - gap > lo {
                push(base_min + along * lo, base_max + along * (d - gap));
            }
            if d + gap < hi {
                push(base_min + along * (d + gap), base_max + along * hi);
            }
        } else {
            push(min, max);
        }
    }
    // Portal walls flanking the opening (the skirt's cut faces) and the portal itself.
    let df = door_face.with_y(y);
    for sg in [-1.0f32, 1.0] {
        let a = df + side * sg * gap;
        let bb = a - inward * reach;
        push_quad(out, a - Vec3::Y * 0.6, bb - Vec3::Y * 0.6, bb + Vec3::Y * (h * 0.3), a + Vec3::Y * (h + 0.8), rock.scale(0.8), MAT_CRACKED_STONE, 0.0, true);
    }
    match kind {
        Mound::Mine => {
            let timber = Rgb::new(84, 58, 36);
            for k in 0..3 {
                let c = df - inward * (0.4 + k as f32 * 1.1);
                for sg in [-1.0f32, 1.0] {
                    let p = c + side * sg * (ENTRANCE_W * 0.5 + 0.3);
                    push_box_bounds(out, p - Vec3::new(0.18, 0.0, 0.18), p + Vec3::new(0.18, DOOR_H + 0.3, 0.18), timber, MAT_WOOD, 0.0);
                }
                let l = c + Vec3::Y * (DOOR_H + 0.3);
                let e = side.abs() * (ENTRANCE_W * 0.5 + 0.7) + inward.abs() * 0.2;
                push_box_bounds(out, l - e, l + e + Vec3::Y * 0.4, timber.scale(0.9), MAT_WOOD, 0.0);
            }
            // A lantern on the frame.
            let lp = df - inward * 1.4 + Vec3::Y * (DOOR_H - 0.2);
            push_octahedron(out, lp, 0.16, 0.22, Rgb::new(255, 200, 120), MAT_EMISSIVE, 1.2);
            b.static_lights.push(PointLight::new(lp, Rgb::new(255, 180, 100), 9.0, 1.0));
        }
        Mound::Barrow => {
            // Dolmen: two standing stones and a capstone.
            let stone = Rgb::new(128, 124, 112);
            for sg in [-1.0f32, 1.0] {
                let p = df - inward * 1.0 + side * sg * (ENTRANCE_W * 0.5 + 0.5);
                push_box_bounds(out, p - Vec3::new(0.5, 0.0, 0.5), p + Vec3::new(0.5, DOOR_H + 0.4, 0.5), stone, MAT_MOSSY_STONE, 0.0);
            }
            let cap = df - inward * 1.0 + Vec3::Y * (DOOR_H + 0.4);
            let e = side.abs() * (ENTRANCE_W * 0.5 + 1.4) + inward.abs() * 0.9;
            push_box_bounds(out, cap - e, cap + e + Vec3::Y * 0.7, stone.scale(0.95), MAT_MOSSY_STONE, 0.0);
        }
        Mound::Crag => {
            // Jagged teeth around a cave mouth.
            for k in 0..9 {
                let t = (k as f32 / 8.0 - 0.5) * 2.0;
                let p = df - inward * 0.6 + side * t * (ENTRANCE_W * 0.5 + 0.8) + Vec3::Y * (DOOR_H + 0.6 - t.abs() * 1.5);
                let len = 0.6 + rng.f() * 0.9;
                push_frustum_prism(out, p + Vec3::Y * 0.5, p - Vec3::Y * len, 0.35, 0.03, 5, true, false, rock.scale(0.9), MAT_CRACKED_STONE, 0.0);
            }
        }
    }
    let _ = plan;
}
