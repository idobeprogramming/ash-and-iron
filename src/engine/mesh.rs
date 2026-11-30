use crate::engine::renderer3d::{
    Triangle3D, MAT_BLOOD, MAT_EMISSIVE, MAT_FLESH, MAT_FOG_GATE, MAT_ICE, MAT_METAL,
    MAT_POLISHED_METAL, MAT_SNOW, MAT_STONE, MAT_VOID, MAT_WATER, MAT_WEAPON_TRAIL, MAT_WET_STONE,
};
use crate::engine::terminal::Rgb;
use glam::{Mat4, Vec3};
use std::f32::consts::{PI, TAU};

const MIN_TRI_CROSS_SQ: f32 = 1e-8;

#[inline]
fn push_tri_checked(
    out: &mut Vec<Triangle3D>,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    color: Rgb,
    material: u8,
    emissive: f32,
    double_sided: bool,
) {
    if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() {
        return;
    }
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let cross_sq = e1.cross(e2).length_squared();
    if !cross_sq.is_finite() || cross_sq < MIN_TRI_CROSS_SQ {
        return;
    }
    let em = if emissive.is_finite() && emissive > 0.0 {
        emissive
    } else {
        0.0
    };
    out.push(Triangle3D {
        v: [v0, v1, v2],
        color,
        emissive: em,
        material,
        double_sided,
    });
}

#[inline]
fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_dim(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

#[inline]
fn sanitize_phase(v: f32) -> f32 {
    if v.is_finite() {
        v.rem_euclid(TAU)
    } else {
        0.0
    }
}

#[inline]
fn push_quad(
    out: &mut Vec<Triangle3D>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
    color: Rgb,
    material: u8,
    emissive: f32,
    double_sided: bool,
) {
    push_tri_checked(out, a, b, c, color, material, emissive, double_sided);
    push_tri_checked(out, a, c, d, color, material, emissive, double_sided);
}

fn push_box_bounds(
    out: &mut Vec<Triangle3D>,
    min: Vec3,
    max: Vec3,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    if !min.is_finite()
        || !max.is_finite()
        || (max.x - min.x) <= 1e-4
        || (max.y - min.y) <= 1e-4
        || (max.z - min.z) <= 1e-4
    {
        return;
    }
    let p000 = Vec3::new(min.x, min.y, min.z);
    let p100 = Vec3::new(max.x, min.y, min.z);
    let p010 = Vec3::new(min.x, max.y, min.z);
    let p110 = Vec3::new(max.x, max.y, min.z);
    let p001 = Vec3::new(min.x, min.y, max.z);
    let p101 = Vec3::new(max.x, min.y, max.z);
    let p011 = Vec3::new(min.x, max.y, max.z);
    let p111 = Vec3::new(max.x, max.y, max.z);

    // +Z front
    push_quad(out, p001, p101, p111, p011, color, material, emissive, false);
    // -Z back
    push_quad(out, p100, p000, p010, p110, color, material, emissive, false);
    // +X right
    push_quad(out, p101, p100, p110, p111, color, material, emissive, false);
    // -X left
    push_quad(out, p000, p001, p011, p010, color, material, emissive, false);
    // +Y top
    push_quad(out, p011, p111, p110, p010, color, material, emissive, false);
    // -Y bottom
    push_quad(out, p000, p100, p101, p001, color, material, emissive, false);
}

fn push_box(
    out: &mut Vec<Triangle3D>,
    center: Vec3,
    half_extents: Vec3,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    let h = half_extents.abs();
    push_box_bounds(out, center - h, center + h, color, material, emissive);
}

fn push_transformed_box(
    out: &mut Vec<Triangle3D>,
    mat: Mat4,
    half_extents: Vec3,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    let mut local = Vec::with_capacity(12);
    push_box(&mut local, Vec3::ZERO, half_extents, color, material, emissive);
    transform_mesh(&mut local, mat);
    out.extend(local);
}

fn push_oriented_box_basis(
    out: &mut Vec<Triangle3D>,
    p0: Vec3,
    p1: Vec3,
    fwd_hint: Vec3,
    half_w: f32,
    half_d: f32,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    let diff = p1 - p0;
    let len = diff.length();
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let up = diff / len;
    let right = up.cross(fwd_hint).normalize_or_zero();
    if right.length_squared() < 1e-6 {
        return;
    }
    let fwd = right.cross(up).normalize();
    let mid = (p0 + p1) * 0.5;
    let mat = Mat4::from_cols(
        right.extend(0.0),
        up.extend(0.0),
        fwd.extend(0.0),
        mid.extend(1.0),
    );
    push_transformed_box(
        out,
        mat,
        Vec3::new(half_w.max(0.005), len * 0.5, half_d.max(0.005)),
        color,
        material,
        emissive,
    );
}

fn push_oriented_box(
    out: &mut Vec<Triangle3D>,
    p0: Vec3,
    p1: Vec3,
    half_w: f32,
    half_d: f32,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    let diff = p1 - p0;
    let len = diff.length();
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let up = diff / len;
    let ref_axis = if up.y.abs() < 0.92 { Vec3::Y } else { Vec3::Z };
    push_oriented_box_basis(out, p0, p1, ref_axis, half_w, half_d, color, material, emissive);
}

fn push_frustum_prism(
    out: &mut Vec<Triangle3D>,
    base: Vec3,
    top: Vec3,
    r_bot: f32,
    r_top: f32,
    sides: usize,
    cap_bot: bool,
    cap_top: bool,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    let segs = sides.max(3);
    let diff = top - base;
    let len = diff.length();
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let up = diff / len;
    let ref_axis = if up.z.abs() < 0.92 { Vec3::Z } else { Vec3::X };
    let right = up.cross(ref_axis).normalize_or_zero();
    if right.length_squared() < 1e-6 {
        return;
    }
    let fwd = right.cross(up).normalize();

    let rb = r_bot.max(0.0);
    let rt = r_top.max(0.0);
    if rb < 1e-4 && rt < 1e-4 {
        return;
    }

    let ring_pt = |center: Vec3, rad: f32, i: usize| -> Vec3 {
        let theta = TAU * (i as f32) / (segs as f32);
        center + (right * theta.cos() - fwd * theta.sin()) * rad
    };

    for i in 0..segs {
        let next = (i + 1) % segs;
        if rb >= 1e-4 && rt >= 1e-4 {
            let b0 = ring_pt(base, rb, i);
            let b1 = ring_pt(base, rb, next);
            let t1 = ring_pt(top, rt, next);
            let t0 = ring_pt(top, rt, i);
            push_quad(out, b0, b1, t1, t0, color, material, emissive, false);
        } else if rt < 1e-4 && rb >= 1e-4 {
            let b0 = ring_pt(base, rb, i);
            let b1 = ring_pt(base, rb, next);
            push_tri_checked(out, b0, b1, top, color, material, emissive, false);
        } else if rb < 1e-4 && rt >= 1e-4 {
            let t0 = ring_pt(top, rt, i);
            let t1 = ring_pt(top, rt, next);
            push_tri_checked(out, base, t1, t0, color, material, emissive, false);
        }
    }

    if cap_bot && rb >= 1e-4 {
        for i in 0..segs {
            let next = (i + 1) % segs;
            let b0 = ring_pt(base, rb, i);
            let b1 = ring_pt(base, rb, next);
            push_tri_checked(out, base, b1, b0, color, material, emissive, false);
        }
    }

    if cap_top && rt >= 1e-4 {
        for i in 0..segs {
            let next = (i + 1) % segs;
            let t0 = ring_pt(top, rt, i);
            let t1 = ring_pt(top, rt, next);
            push_tri_checked(out, top, t0, t1, color, material, emissive, false);
        }
    }
}

fn push_octahedron(
    out: &mut Vec<Triangle3D>,
    center: Vec3,
    radius_xz: f32,
    radius_y: f32,
    color: Rgb,
    material: u8,
    emissive: f32,
) {
    let rx = radius_xz.max(0.01);
    let ry = radius_y.max(0.01);
    let top = center + Vec3::new(0.0, ry, 0.0);
    let bot = center - Vec3::new(0.0, ry, 0.0);
    let ring = [
        center + Vec3::new(rx, 0.0, 0.0),
        center + Vec3::new(0.0, 0.0, -rx),
        center + Vec3::new(-rx, 0.0, 0.0),
        center + Vec3::new(0.0, 0.0, rx),
    ];
    for i in 0..4 {
        let next = (i + 1) % 4;
        push_tri_checked(out, ring[i], ring[next], top, color, material, emissive, false);
        push_tri_checked(out, ring[next], ring[i], bot, color, material, emissive, false);
    }
}

pub fn compute_bounding_radius(tris: &[Triangle3D]) -> f32 {
    if tris.is_empty() {
        return 0.0;
    }
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for tri in tris {
        for v in tri.v {
            if v.is_finite() {
                min = min.min(v);
                max = max.max(v);
                any = true;
            }
        }
    }
    if !any {
        return 0.0;
    }
    let center = (min + max) * 0.5;
    if !center.is_finite() {
        return 0.0;
    }
    let mut max_sq = 0.0f32;
    for tri in tris {
        for v in tri.v {
            if v.is_finite() {
                let d2 = v.distance_squared(center);
                if d2.is_finite() {
                    max_sq = max_sq.max(d2);
                }
            }
        }
    }
    let r = max_sq.sqrt();
    if r.is_finite() { r } else { 0.0 }
}

pub fn transform_mesh(tris: &mut [Triangle3D], mat: Mat4) {
    if !mat.is_finite() {
        return;
    }
    let det = mat.determinant();
    if !det.is_finite() {
        return;
    }
    let flip = det < 0.0;
    for tri in tris {
        let v0 = mat.transform_point3(tri.v[0]);
        let v1 = mat.transform_point3(tri.v[1]);
        let v2 = mat.transform_point3(tri.v[2]);
        if v0.is_finite() && v1.is_finite() && v2.is_finite() {
            tri.v = [v0, v1, v2];
            if flip {
                tri.v.swap(1, 2);
            }
        }
    }
}

fn apply_hit_flash(tris: &mut [Triangle3D], hit_flash: bool) {
    if !hit_flash {
        return;
    }
    for tri in tris {
        tri.color = tri.color.lerp(Rgb::FLASH_WHITE, 0.72);
        tri.emissive = (tri.emissive + 0.65).min(2.5);
    }
}

// ============================================================================
// 1. Gothic Architecture & Props (12 Builders)
// ============================================================================

pub fn build_wall_block(
    width: f32,
    height: f32,
    depth: f32,
    color: Rgb,
    material: u8,
) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 0.1, 1000.0, 1.0);
    let h = sanitize_dim(height, 0.1, 1000.0, 1.0);
    let d = sanitize_dim(depth, 0.1, 1000.0, 1.0);
    let mut tris = Vec::with_capacity(36);

    if h >= 1.5 && w >= 0.6 && d >= 0.4 {
        let plinth_h = (h * 0.12).clamp(0.18, 0.34);
        let cornice_h = (h * 0.10).clamp(0.14, 0.28);
        let mid_h = (h - plinth_h - cornice_h).max(0.1);

        push_box_bounds(
            &mut tris,
            Vec3::new(-w * 0.5 - 0.05, 0.0, -d * 0.5 - 0.05),
            Vec3::new(w * 0.5 + 0.05, plinth_h, d * 0.5 + 0.05),
            color.scale(0.84),
            material,
            0.0,
        );
        push_box_bounds(
            &mut tris,
            Vec3::new(-w * 0.5, plinth_h, -d * 0.5),
            Vec3::new(w * 0.5, plinth_h + mid_h, d * 0.5),
            color,
            material,
            0.0,
        );
        push_box_bounds(
            &mut tris,
            Vec3::new(-w * 0.5 - 0.06, plinth_h + mid_h, -d * 0.5 - 0.06),
            Vec3::new(w * 0.5 + 0.06, h, d * 0.5 + 0.06),
            color.scale(1.08),
            material,
            0.0,
        );
    } else {
        push_box_bounds(
            &mut tris,
            Vec3::new(-w * 0.5, 0.0, -d * 0.5),
            Vec3::new(w * 0.5, h, d * 0.5),
            color,
            material,
            0.0,
        );
    }
    tris
}

pub fn build_gothic_arch(width: f32, height: f32, depth: f32, color: Rgb) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 1.2, 1000.0, 4.0);
    let h = sanitize_dim(height, 1.8, 1000.0, 4.5);
    let d = sanitize_dim(depth, 0.3, 1000.0, 1.0);
    let mut tris = Vec::with_capacity(110);

    let jamb_w = (w * 0.16).clamp(0.24, 0.75);
    let inner_half_w = (w * 0.5 - jamb_w).max(0.35);
    let spring_y = h * 0.56;
    let apex_y = h * 0.94;
    let dark = color.lerp(Rgb::DARK_STONE, 0.45);

    for sign in [-1.0f32, 1.0f32] {
        let cx = sign * (inner_half_w + jamb_w * 0.5);
        push_box_bounds(
            &mut tris,
            Vec3::new(cx - jamb_w * 0.58, 0.0, -d * 0.55),
            Vec3::new(cx + jamb_w * 0.58, 0.28, d * 0.55),
            dark,
            MAT_WET_STONE,
            0.0,
        );
        push_box_bounds(
            &mut tris,
            Vec3::new(cx - jamb_w * 0.5, 0.28, -d * 0.5),
            Vec3::new(cx + jamb_w * 0.5, spring_y - 0.14, d * 0.5),
            color,
            MAT_STONE,
            0.0,
        );
        push_box_bounds(
            &mut tris,
            Vec3::new(cx - jamb_w * 0.60, spring_y - 0.14, -d * 0.56),
            Vec3::new(cx + jamb_w * 0.60, spring_y, d * 0.56),
            dark,
            MAT_STONE,
            0.0,
        );

        let arch_segs = 3usize;
        let arch_thick = jamb_w * 0.44;
        for s in 0..arch_segs {
            let t0 = s as f32 / arch_segs as f32;
            let t1 = (s + 1) as f32 / arch_segs as f32;
            let x0 = sign * (inner_half_w + jamb_w * 0.42) * (1.0 - t0 * 0.92);
            let x1 = sign * (inner_half_w + jamb_w * 0.42) * (1.0 - t1 * 0.92);
            let y0 = spring_y + (apex_y - spring_y) * (t0 * PI * 0.5).sin();
            let y1 = spring_y + (apex_y - spring_y) * (t1 * PI * 0.5).sin();
            push_oriented_box_basis(
                &mut tris,
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x1, y1, 0.0),
                Vec3::Z,
                arch_thick,
                d * 0.52,
                color,
                MAT_STONE,
                0.0,
            );
        }
    }

    // Keystone & upper spandrel cap
    push_box_bounds(
        &mut tris,
        Vec3::new(-jamb_w * 0.42, apex_y - 0.22, -d * 0.58),
        Vec3::new(jamb_w * 0.42, h, d * 0.58),
        dark,
        MAT_STONE,
        0.0,
    );
    tris
}

pub fn build_pillar(radius: f32, height: f32, color: Rgb) -> Vec<Triangle3D> {
    let r = sanitize_dim(radius, 0.15, 200.0, 0.5);
    let h = sanitize_dim(height, 0.8, 1000.0, 4.0);
    let mut tris = Vec::with_capacity(80);

    let plinth_h = (h * 0.11).clamp(0.16, 0.42);
    let cap_h = (h * 0.13).clamp(0.20, 0.48);
    let shaft_top = (h - cap_h).max(plinth_h + 0.2);
    let dark = color.lerp(Rgb::DARK_STONE, 0.4);

    // Square stepped plinth
    push_box_bounds(
        &mut tris,
        Vec3::new(-r * 1.42, 0.0, -r * 1.42),
        Vec3::new(r * 1.42, plinth_h * 0.6, r * 1.42),
        dark,
        MAT_WET_STONE,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, plinth_h * 0.6, 0.0),
        Vec3::new(0.0, plinth_h, 0.0),
        r * 1.32,
        r * 1.06,
        8,
        true,
        true,
        dark,
        MAT_WET_STONE,
        0.0,
    );

    // 8-sided fluted shaft
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, plinth_h, 0.0),
        Vec3::new(0.0, shaft_top, 0.0),
        r,
        r * 0.94,
        8,
        true,
        true,
        color,
        MAT_STONE,
        0.0,
    );

    // Flared gothic capital + abacus
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, shaft_top, 0.0),
        Vec3::new(0.0, h - cap_h * 0.35, 0.0),
        r * 0.96,
        r * 1.36,
        8,
        true,
        true,
        color.scale(1.06),
        MAT_STONE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-r * 1.45, h - cap_h * 0.35, -r * 1.45),
        Vec3::new(r * 1.45, h, r * 1.45),
        dark,
        MAT_STONE,
        0.0,
    );

    tris
}

pub fn build_staircase(
    width: f32,
    height: f32,
    depth: f32,
    steps: usize,
    color: Rgb,
) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 0.4, 1000.0, 2.5);
    let h = sanitize_dim(height, 0.2, 1000.0, 3.0);
    let d = sanitize_dim(depth, 0.4, 1000.0, 5.0);
    let n = steps.max(1).min(48);
    let mut tris = Vec::with_capacity(n * 12 + 24);

    let step_z = d / n as f32;
    let step_y = h / n as f32;

    for i in 0..n {
        let z0 = i as f32 * step_z;
        let z1 = (i + 1) as f32 * step_z;
        let y_top = (i + 1) as f32 * step_y;
        let step_col = if i % 2 == 0 { color } else { color.scale(0.92) };
        push_box_bounds(
            &mut tris,
            Vec3::new(-w * 0.5, 0.0, z0),
            Vec3::new(w * 0.5, y_top, z1),
            step_col,
            MAT_STONE,
            0.0,
        );
    }

    // Side stringer curbs for crisp silhouette
    let curb_w = (w * 0.07).clamp(0.06, 0.18);
    let curb_col = color.lerp(Rgb::DARK_STONE, 0.35);
    for sign in [-1.0f32, 1.0f32] {
        let cx = sign * (w * 0.5 + curb_w * 0.5);
        push_oriented_box(
            &mut tris,
            Vec3::new(cx, step_y * 0.6, 0.0),
            Vec3::new(cx, h + 0.14, d),
            curb_w * 0.5,
            0.14,
            curb_col,
            MAT_STONE,
            0.0,
        );
    }

    tris
}

pub fn build_dead_tree(scale: f32) -> Vec<Triangle3D> {
    let s = sanitize_dim(scale, 0.25, 100.0, 1.0);
    let mut tris = Vec::with_capacity(72);
    let bark_dark = Rgb::DARK_STONE;
    let bark_ash = Rgb::DARK_STONE.lerp(Rgb::ASH, 0.28);

    let p0 = Vec3::new(0.0, 0.0, 0.0);
    let p1 = Vec3::new(0.14 * s, 1.45 * s, 0.08 * s);
    let p2 = Vec3::new(-0.18 * s, 2.95 * s, -0.10 * s);
    let p3 = Vec3::new(0.10 * s, 4.35 * s, 0.06 * s);

    push_frustum_prism(&mut tris, p0, p1, 0.34 * s, 0.24 * s, 6, true, true, bark_dark, MAT_STONE, 0.0);
    push_frustum_prism(&mut tris, p1, p2, 0.24 * s, 0.16 * s, 6, true, true, bark_ash, MAT_STONE, 0.0);
    push_frustum_prism(&mut tris, p2, p3, 0.16 * s, 0.06 * s, 6, true, false, bark_dark, MAT_STONE, 0.0);

    // Gnarled exposed roots
    let roots = [
        Vec3::new(0.68 * s, 0.0, 0.22 * s),
        Vec3::new(-0.62 * s, 0.0, 0.38 * s),
        Vec3::new(0.10 * s, 0.0, -0.72 * s),
    ];
    for r in roots {
        push_frustum_prism(
            &mut tris,
            r,
            Vec3::new(0.0, 0.45 * s, 0.0),
            0.05 * s,
            0.16 * s,
            5,
            true,
            true,
            bark_dark,
            MAT_WET_STONE,
            0.0,
        );
    }

    // Jagged leafless boughs
    let branches = [
        (p1, Vec3::new(1.15 * s, 2.65 * s, 0.45 * s), 0.12 * s),
        (p1, Vec3::new(-1.05 * s, 2.40 * s, -0.35 * s), 0.11 * s),
        (p2, Vec3::new(-1.25 * s, 4.10 * s, 0.55 * s), 0.10 * s),
        (p2, Vec3::new(0.95 * s, 4.35 * s, -0.60 * s), 0.09 * s),
        (p3, Vec3::new(-0.55 * s, 5.05 * s, -0.25 * s), 0.05 * s),
    ];
    for (start, end, rad) in branches {
        let mid = start.lerp(end, 0.55) + Vec3::new(0.12 * s, 0.18 * s, -0.10 * s);
        push_frustum_prism(&mut tris, start, mid, rad, rad * 0.65, 5, true, true, bark_ash, MAT_STONE, 0.0);
        push_frustum_prism(&mut tris, mid, end, rad * 0.65, 0.0, 5, true, false, bark_dark, MAT_STONE, 0.0);
    }

    tris
}

pub fn build_gravestone(variant: u8, scale: f32) -> Vec<Triangle3D> {
    let s = sanitize_dim(scale, 0.25, 100.0, 1.0);
    let mut tris = Vec::with_capacity(48);

    // Shared mossy plinth
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.42 * s, 0.0, -0.24 * s),
        Vec3::new(0.42 * s, 0.14 * s, 0.24 * s),
        Rgb::DARK_STONE,
        MAT_WET_STONE,
        0.0,
    );

    match variant % 3 {
        0 => {
            // Weathered gothic cross
            push_box_bounds(
                &mut tris,
                Vec3::new(-0.12 * s, 0.14 * s, -0.09 * s),
                Vec3::new(0.12 * s, 1.38 * s, 0.09 * s),
                Rgb::STONE,
                MAT_STONE,
                0.0,
            );
            push_box_bounds(
                &mut tris,
                Vec3::new(-0.42 * s, 0.88 * s, -0.08 * s),
                Vec3::new(0.42 * s, 1.08 * s, 0.08 * s),
                Rgb::ASH,
                MAT_STONE,
                0.0,
            );
        }
        1 => {
            // Tilted pointed obelisk
            let tilt = Mat4::from_translation(Vec3::new(0.0, 0.12 * s, 0.0))
                * Mat4::from_rotation_z(0.14)
                * Mat4::from_rotation_x(-0.08);
            let mut local = Vec::with_capacity(24);
            push_frustum_prism(
                &mut local,
                Vec3::ZERO,
                Vec3::new(0.0, 1.25 * s, 0.0),
                0.24 * s,
                0.14 * s,
                4,
                true,
                true,
                Rgb::STONE,
                MAT_STONE,
                0.0,
            );
            push_frustum_prism(
                &mut local,
                Vec3::new(0.0, 1.25 * s, 0.0),
                Vec3::new(0.0, 1.56 * s, 0.0),
                0.14 * s,
                0.0,
                4,
                true,
                false,
                Rgb::ASH,
                MAT_STONE,
                0.0,
            );
            transform_mesh(&mut local, tilt);
            tris.extend(local);
        }
        _ => {
            // Cracked tablet headstone with dark blood stain
            push_box_bounds(
                &mut tris,
                Vec3::new(-0.32 * s, 0.14 * s, -0.10 * s),
                Vec3::new(0.04 * s, 1.12 * s, 0.10 * s),
                Rgb::STONE,
                MAT_STONE,
                0.0,
            );
            push_box_bounds(
                &mut tris,
                Vec3::new(0.04 * s, 0.14 * s, -0.10 * s),
                Vec3::new(0.30 * s, 0.86 * s, 0.10 * s),
                Rgb::DARK_STONE,
                MAT_STONE,
                0.0,
            );
            push_box_bounds(
                &mut tris,
                Vec3::new(-0.18 * s, 0.35 * s, 0.09 * s),
                Vec3::new(0.06 * s, 0.62 * s, 0.115 * s),
                Rgb::DARK_BLOOD,
                MAT_BLOOD,
                0.0,
            );
        }
    }

    tris
}

pub fn build_brazier(lit: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);

    // Base ring & 3 splayed iron tripod legs
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, 0.10, 0.0),
        0.34,
        0.28,
        6,
        true,
        true,
        Rgb::DARK_STONE,
        MAT_METAL,
        0.0,
    );
    for i in 0..3 {
        let ang = TAU * (i as f32) / 3.0;
        let foot = Vec3::new(ang.cos() * 0.32, 0.06, ang.sin() * 0.32);
        let top = Vec3::new(ang.cos() * 0.18, 0.78, ang.sin() * 0.18);
        push_oriented_box(&mut tris, foot, top, 0.045, 0.045, Rgb::IRON, MAT_METAL, 0.0);
    }

    // Iron pedestal stem & flared bowl
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.10, 0.0),
        Vec3::new(0.0, 0.72, 0.0),
        0.10,
        0.14,
        6,
        true,
        true,
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.72, 0.0),
        Vec3::new(0.0, 1.06, 0.0),
        0.22,
        0.44,
        8,
        true,
        true,
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );

    if lit {
        // Glowing embers + jagged flame tips
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, 1.04, 0.0),
            Vec3::new(0.0, 1.24, 0.0),
            0.34,
            0.14,
            6,
            true,
            true,
            Rgb::EMBER,
            MAT_EMISSIVE,
            1.5,
        );
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, 1.20, 0.0),
            Vec3::new(0.03, 1.56, -0.02),
            0.14,
            0.0,
            4,
            true,
            false,
            Rgb::GOLD,
            MAT_EMISSIVE,
            1.8,
        );
    } else {
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, 1.04, 0.0),
            Vec3::new(0.0, 1.14, 0.0),
            0.32,
            0.18,
            6,
            true,
            true,
            Rgb::DARK_STONE,
            MAT_STONE,
            0.0,
        );
    }

    tris
}

pub fn build_iron_gate(width: f32, height: f32, open_t: f32) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 0.8, 1000.0, 3.0);
    let h = sanitize_dim(height, 1.2, 1000.0, 3.5);
    let t = sanitize_unit(open_t);
    let mut tris = Vec::with_capacity(96);

    let frame_w = (w * 0.07).clamp(0.08, 0.22);
    let frame_d = 0.16;

    // Fixed outer iron frame
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.5, 0.0, -frame_d * 0.5),
        Vec3::new(-w * 0.5 + frame_w, h, frame_d * 0.5),
        Rgb::DARK_STONE,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(w * 0.5 - frame_w, 0.0, -frame_d * 0.5),
        Vec3::new(w * 0.5, h, frame_d * 0.5),
        Rgb::DARK_STONE,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.5, h - frame_w, -frame_d * 0.55),
        Vec3::new(w * 0.5, h, frame_d * 0.55),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );

    // Animated portcullis grate sliding upward
    let lift_y = t * (h * 0.82);
    let inner_w = (w - frame_w * 2.0).max(0.4);
    let bar_count = ((inner_w / 0.38).round() as usize).clamp(3, 9);
    let bar_h = h * 0.86;

    for i in 0..bar_count {
        let frac = (i as f32 + 0.5) / bar_count as f32 - 0.5;
        let bx = frac * inner_w;
        push_box_bounds(
            &mut tris,
            Vec3::new(bx - 0.035, lift_y + 0.12, -0.04),
            Vec3::new(bx + 0.035, lift_y + bar_h, 0.04),
            Rgb::IRON,
            MAT_METAL,
            0.0,
        );
        // Bottom portcullis spike
        push_frustum_prism(
            &mut tris,
            Vec3::new(bx, lift_y + 0.12, 0.0),
            Vec3::new(bx, lift_y, 0.0),
            0.045,
            0.0,
            4,
            true,
            false,
            Rgb::RUST,
            MAT_METAL,
            0.0,
        );
    }

    // Horizontal crossbars
    for frac in [0.22f32, 0.52, 0.82] {
        let cy = lift_y + bar_h * frac;
        push_box_bounds(
            &mut tris,
            Vec3::new(-inner_w * 0.5, cy - 0.04, -0.055),
            Vec3::new(inner_w * 0.5, cy + 0.04, 0.055),
            Rgb::RUST,
            MAT_METAL,
            0.0,
        );
    }

    tris
}

pub fn build_drawbridge(width: f32, length: f32, lower_t: f32) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 1.0, 1000.0, 3.0);
    let len = sanitize_dim(length, 1.2, 1000.0, 5.0);
    let t = sanitize_unit(lower_t);
    let mut tris = Vec::with_capacity(84);

    // Fixed hinge mounts at z = 0
    for sign in [-1.0f32, 1.0f32] {
        push_box_bounds(
            &mut tris,
            Vec3::new(sign * (w * 0.5) - 0.16, -0.18, -0.18),
            Vec3::new(sign * (w * 0.5) + 0.16, 0.24, 0.18),
            Rgb::DARK_STONE,
            MAT_METAL,
            0.0,
        );
    }

    let mut deck = Vec::with_capacity(72);
    // Side iron beams
    for sign in [-1.0f32, 1.0f32] {
        let sx = sign * (w * 0.5 - 0.10);
        push_box_bounds(
            &mut deck,
            Vec3::new(sx - 0.10, -0.16, 0.0),
            Vec3::new(sx + 0.10, 0.06, len),
            Rgb::IRON,
            MAT_METAL,
            0.0,
        );
        // Side rail posts + top rail
        for post_frac in [0.18f32, 0.52, 0.86] {
            let pz = len * post_frac;
            push_box_bounds(
                &mut deck,
                Vec3::new(sx - 0.05, 0.06, pz - 0.05),
                Vec3::new(sx + 0.05, 0.72, pz + 0.05),
                Rgb::RUST,
                MAT_METAL,
                0.0,
            );
        }
        push_box_bounds(
            &mut deck,
            Vec3::new(sx - 0.04, 0.66, 0.08),
            Vec3::new(sx + 0.04, 0.74, len * 0.94),
            Rgb::IRON,
            MAT_METAL,
            0.0,
        );
    }

    // Cross planks along +Z
    let planks = ((len / 0.75).round() as usize).clamp(3, 12);
    let plank_len = len / planks as f32;
    for i in 0..planks {
        let z0 = i as f32 * plank_len + 0.03;
        let z1 = (i + 1) as f32 * plank_len - 0.03;
        let col = if i % 2 == 0 {
            Rgb::DARK_STONE
        } else {
            Rgb::STONE.lerp(Rgb::RUST, 0.35)
        };
        push_box_bounds(
            &mut deck,
            Vec3::new(-w * 0.5 + 0.18, -0.14, z0),
            Vec3::new(w * 0.5 - 0.18, 0.02, z1),
            col,
            MAT_STONE,
            0.0,
        );
    }

    // Rotate around X: -80 deg raises +Z span upward (+Y), 0 deg lays flat along +Z
    let angle = -(1.0 - t) * 80f32.to_radians();
    transform_mesh(&mut deck, Mat4::from_rotation_x(angle));
    tris.extend(deck);
    tris
}

pub fn build_cage_lift(width: f32, height: f32) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 1.2, 1000.0, 2.2);
    let h = sanitize_dim(height, 1.8, 1000.0, 2.6);
    let hw = w * 0.5;
    let mut tris = Vec::with_capacity(96);

    // Iron floor deck
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw, 0.0, -hw),
        Vec3::new(hw, 0.14, hw),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );

    // 4 corner vertical cage bars
    let bar_r = 0.06;
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            let cx = sx * (hw - bar_r);
            let cz = sz * (hw - bar_r);
            push_box_bounds(
                &mut tris,
                Vec3::new(cx - bar_r, 0.14, cz - bar_r),
                Vec3::new(cx + bar_r, h * 0.78, cz + bar_r),
                Rgb::IRON,
                MAT_METAL,
                0.0,
            );
            // Arched crown rib from corner to center apex
            push_oriented_box(
                &mut tris,
                Vec3::new(cx, h * 0.78, cz),
                Vec3::new(0.0, h, 0.0),
                0.045,
                0.045,
                Rgb::RUST,
                MAT_METAL,
                0.0,
            );
        }
    }

    // Waist guard rails on left, right, and rear (-Z) leaving +Z entry open
    let rail_y = h * 0.42;
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw, rail_y - 0.04, -hw),
        Vec3::new(hw, rail_y + 0.04, -hw + 0.08),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    for sx in [-1.0f32, 1.0f32] {
        let rx = if sx < 0.0 { -hw } else { hw - 0.08 };
        push_box_bounds(
            &mut tris,
            Vec3::new(rx, rail_y - 0.04, -hw),
            Vec3::new(rx + 0.08, rail_y + 0.04, hw),
            Rgb::RUST,
            MAT_METAL,
            0.0,
        );
    }

    // Top ring & suspension chain link
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, h - 0.06, 0.0),
        Vec3::new(0.0, h + 0.14, 0.0),
        0.22,
        0.16,
        6,
        true,
        true,
        Rgb::GOLD,
        MAT_METAL,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, h + 0.14, 0.0),
        Vec3::new(0.0, h + 0.70, 0.0),
        0.05,
        0.05,
        4,
        true,
        true,
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );

    tris
}

pub fn build_fog_gate(width: f32, height: f32) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 0.5, 1000.0, 3.0);
    let h = sanitize_dim(height, 0.8, 1000.0, 3.6);
    let cols = 4usize;
    let rows = 4usize;
    let mut tris = Vec::with_capacity(cols * rows * 2);

    let grid_pt = |ix: usize, iy: usize| -> Vec3 {
        let u = ix as f32 / cols as f32;
        let v = iy as f32 / rows as f32;
        let x = (u - 0.5) * w;
        let y = v * h;
        let z = ((u * PI * 2.0).sin() * (v * PI).sin()) * 0.09;
        Vec3::new(x, y, z)
    };

    for iy in 0..rows {
        for ix in 0..cols {
            let a = grid_pt(ix, iy);
            let b = grid_pt(ix + 1, iy);
            let c = grid_pt(ix + 1, iy + 1);
            let d = grid_pt(ix, iy + 1);
            let col = if (ix + iy) % 2 == 0 {
                Rgb::PALE_FLAME
            } else {
                Rgb::ASH.lerp(Rgb::PALE_FLAME, 0.55)
            };
            push_quad(&mut tris, a, b, c, d, col, MAT_FOG_GATE, 0.55, true);
        }
    }

    tris
}

pub fn build_loot_pedestal(has_orb: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(56);

    // Stepped wet-stone altar
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, 0.22, 0.0),
        0.58,
        0.48,
        8,
        true,
        true,
        Rgb::DARK_STONE,
        MAT_WET_STONE,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.22, 0.0),
        Vec3::new(0.0, 0.84, 0.0),
        0.30,
        0.24,
        8,
        true,
        true,
        Rgb::STONE,
        MAT_WET_STONE,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.84, 0.0),
        Vec3::new(0.0, 0.98, 0.0),
        0.36,
        0.40,
        8,
        true,
        true,
        Rgb::DARK_STONE,
        MAT_WET_STONE,
        0.0,
    );

    // 4 iron cradle prongs
    for i in 0..4 {
        let ang = PI * 0.25 + TAU * (i as f32) / 4.0;
        let base = Vec3::new(ang.cos() * 0.26, 0.96, ang.sin() * 0.26);
        let tip = Vec3::new(ang.cos() * 0.16, 1.22, ang.sin() * 0.16);
        push_oriented_box(&mut tris, base, tip, 0.03, 0.03, Rgb::IRON, MAT_METAL, 0.0);
    }

    if has_orb {
        push_octahedron(
            &mut tris,
            Vec3::new(0.0, 1.38, 0.0),
            0.18,
            0.24,
            Rgb::GOLD,
            MAT_EMISSIVE,
            1.5,
        );
    }

    tris
}

/// Classical fluted Pantheon column with stepped square plinth and carved capital.
pub fn build_pantheon_column(height: f32, radius: f32, color: Rgb) -> Vec<Triangle3D> {
    let h = sanitize_dim(height, 2.0, 60.0, 12.0);
    let r = sanitize_dim(radius, 0.25, 4.0, 0.85);
    let mut tris = Vec::with_capacity(96);
    let plinth_h = (h * 0.08).clamp(0.4, 1.1);
    let cap_h = (h * 0.09).clamp(0.45, 1.2);
    push_box_bounds(
        &mut tris,
        Vec3::new(-r * 1.28, 0.0, -r * 1.28),
        Vec3::new(r * 1.28, plinth_h, r * 1.28),
        color.scale(0.84),
        MAT_WET_STONE,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, plinth_h, 0.0),
        Vec3::new(0.0, h - cap_h, 0.0),
        r,
        r * 0.88,
        8,
        false,
        false,
        color,
        MAT_STONE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-r * 1.32, h - cap_h, -r * 1.32),
        Vec3::new(r * 1.32, h, r * 1.32),
        color.scale(1.08),
        MAT_STONE,
        0.0,
    );
    tris
}

/// Arched Pantheon dome rib curving from `(r_outer, y_spring)` to open oculus `(r_oculus, y_crown)` along +X.
pub fn build_pantheon_dome_rib(
    r_outer: f32,
    r_oculus: f32,
    y_spring: f32,
    y_crown: f32,
    width: f32,
    color: Rgb,
) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);
    let segs = 5usize;
    let hw = (width * 0.5).clamp(0.25, 2.0);
    let mut prev = Vec3::new(r_outer, y_spring, 0.0);
    for i in 1..=segs {
        let t = i as f32 / segs as f32;
        let ang = t * (PI * 0.5);
        let r = r_oculus + (r_outer - r_oculus) * ang.cos();
        let y = y_spring + (y_crown - y_spring) * ang.sin();
        let next = Vec3::new(r, y, 0.0);
        push_oriented_box(&mut tris, prev, next, hw, hw * 0.85, color, MAT_STONE, 0.0);
        prev = next;
    }
    tris
}

/// Planar annular reflecting water pool (`MAT_WATER`) centered at local origin `y = 0`.
pub fn build_water_disk_ring(inner_r: f32, outer_r: f32, segs: usize, color: Rgb) -> Vec<Triangle3D> {
    let n = segs.clamp(8, 32);
    let ri = inner_r.max(0.0);
    let ro = outer_r.max(ri + 0.5);
    let mut tris = Vec::with_capacity(n * 2);
    for i in 0..n {
        let a0 = TAU * (i as f32) / (n as f32);
        let a1 = TAU * ((i + 1) as f32) / (n as f32);
        let p00 = Vec3::new(a0.cos() * ri, 0.0, a0.sin() * ri);
        let p10 = Vec3::new(a0.cos() * ro, 0.0, a0.sin() * ro);
        let p11 = Vec3::new(a1.cos() * ro, 0.0, a1.sin() * ro);
        let p01 = Vec3::new(a1.cos() * ri, 0.0, a1.sin() * ri);
        if ri > 0.05 {
            push_quad(&mut tris, p00, p01, p11, p10, color, MAT_WATER, 0.0, true);
        } else {
            push_tri_checked(&mut tris, Vec3::ZERO, p11, p10, color, MAT_WATER, 0.0, true);
        }
    }
    tris
}

/// Rectangular planar reflecting water sheet (`MAT_WATER`) centered at local origin `y = 0`.
pub fn build_water_quad(width: f32, depth: f32, color: Rgb) -> Vec<Triangle3D> {
    let hw = sanitize_dim(width, 0.5, 400.0, 8.0) * 0.5;
    let hd = sanitize_dim(depth, 0.5, 400.0, 8.0) * 0.5;
    let mut tris = Vec::with_capacity(2);
    push_quad(
        &mut tris,
        Vec3::new(-hw, 0.0, hd),
        Vec3::new(hw, 0.0, hd),
        Vec3::new(hw, 0.0, -hd),
        Vec3::new(-hw, 0.0, -hd),
        color,
        MAT_WATER,
        0.0,
        true,
    );
    tris
}

/// Sculpted rocky cavern arch segment spanning along Z with jagged rock ribs and optional hanging icicles.
pub fn build_cavern_arch_segment(
    inner_width: f32,
    wall_h: f32,
    vault_h: f32,
    depth: f32,
    rock_col: Rgb,
    has_icicles: bool,
) -> Vec<Triangle3D> {
    let hw = sanitize_dim(inner_width, 4.0, 40.0, 16.0) * 0.5;
    let wh = sanitize_dim(wall_h, 3.0, 20.0, 6.5);
    let vh = sanitize_dim(vault_h, wh + 1.0, 30.0, 9.5);
    let hd = sanitize_dim(depth, 1.0, 20.0, 4.0) * 0.5;
    let mut tris = Vec::with_capacity(96);

    // Left and right sloped haunches + flat keystone ceiling cap
    let p_l0 = Vec3::new(-hw - 1.2, wh - 0.5, 0.0);
    let p_l1 = Vec3::new(-hw * 0.45, vh, 0.0);
    let p_r1 = Vec3::new(hw * 0.45, vh, 0.0);
    let p_r0 = Vec3::new(hw + 1.2, wh - 0.5, 0.0);
    push_oriented_box(&mut tris, p_l0, p_l1, 1.1, hd, rock_col.scale(0.86), MAT_STONE, 0.0);
    push_oriented_box(&mut tris, p_r0, p_r1, 1.1, hd, rock_col.scale(0.86), MAT_STONE, 0.0);
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw * 0.52, vh - 0.65, -hd),
        Vec3::new(hw * 0.52, vh + 1.4, hd),
        rock_col.scale(0.78),
        MAT_STONE,
        0.0,
    );

    if has_icicles {
        for &ix in &[-hw * 0.35, 0.0, hw * 0.35] {
            push_frustum_prism(
                &mut tris,
                Vec3::new(ix, vh - 0.55, 0.0),
                Vec3::new(ix, vh - 2.35, 0.0),
                0.24,
                0.0,
                5,
                true,
                false,
                Rgb::new(170, 208, 238),
                MAT_ICE,
                0.08,
            );
        }
    }
    tris
}

/// Towering alpine mountain peak with dark craggy stone base and bright snowy summit (`MAT_SNOW`).
pub fn build_snow_peak(base_r: f32, height: f32, snow_line_ratio: f32) -> Vec<Triangle3D> {
    let r = sanitize_dim(base_r, 4.0, 120.0, 22.0);
    let h = sanitize_dim(height, 6.0, 140.0, 44.0);
    let s = snow_line_ratio.clamp(0.2, 0.85);
    let mid_y = h * s;
    let mid_r = r * (1.0 - s * 0.72);
    let mut tris = Vec::with_capacity(48);

    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, mid_y, 0.0),
        r,
        mid_r,
        6,
        false,
        false,
        Rgb::new(58, 62, 74),
        MAT_STONE,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, mid_y - 0.3, 0.0),
        Vec3::new(0.0, h, 0.0),
        mid_r * 1.03,
        0.0,
        6,
        false,
        false,
        Rgb::new(225, 234, 246),
        MAT_SNOW,
        0.05,
    );
    tris
}

/// Snow-laden alpine conifer pine tree.
pub fn build_snow_pine(height: f32) -> Vec<Triangle3D> {
    let h = sanitize_dim(height, 2.5, 24.0, 7.5);
    let mut tris = Vec::with_capacity(64);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, h * 0.35, 0.0),
        0.34,
        0.22,
        6,
        true,
        false,
        Rgb::new(54, 42, 34),
        MAT_STONE,
        0.0,
    );
    for tier in 0..3usize {
        let base_y = h * (0.24 + tier as f32 * 0.22);
        let top_y = base_y + h * 0.34;
        let rad = h * (0.28 - tier as f32 * 0.065);
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, base_y, 0.0),
            Vec3::new(0.0, top_y, 0.0),
            rad,
            0.0,
            6,
            true,
            false,
            Rgb::new(34, 52, 46),
            MAT_STONE,
            0.0,
        );
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, base_y + (top_y - base_y) * 0.38, 0.0),
            Vec3::new(0.0, top_y + 0.12, 0.0),
            rad * 0.72,
            0.0,
            6,
            false,
            false,
            Rgb::new(218, 228, 242),
            MAT_SNOW,
            0.04,
        );
    }
    tris
}

/// Stone parapet railing with merlon crenellations along the longer horizontal axis.
pub fn build_stone_parapet(width: f32, depth: f32, height: f32, color: Rgb) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 0.3, 200.0, 6.0);
    let d = sanitize_dim(depth, 0.3, 200.0, 0.8);
    let h = sanitize_dim(height, 0.6, 8.0, 1.35);
    let mut tris = Vec::with_capacity(64);
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.5, 0.0, -d * 0.5),
        Vec3::new(w * 0.5, h * 0.78, d * 0.5),
        color,
        MAT_STONE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.5 - 0.04, h * 0.78, -d * 0.5 - 0.04),
        Vec3::new(w * 0.5 + 0.04, h, d * 0.5 + 0.04),
        color.scale(1.12),
        MAT_STONE,
        0.0,
    );
    tris
}

/// Gothic volcanic/fortress watchtower with crenellated top crown.
pub fn build_castle_tower(radius: f32, height: f32, color: Rgb) -> Vec<Triangle3D> {
    let r = sanitize_dim(radius, 1.5, 16.0, 4.5);
    let h = sanitize_dim(height, 6.0, 90.0, 26.0);
    let mut tris = Vec::with_capacity(96);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, h * 0.86, 0.0),
        r * 1.08,
        r * 0.94,
        8,
        false,
        true,
        color,
        MAT_STONE,
        0.0,
    );
    // Flared battlement crown
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, h * 0.84, 0.0),
        Vec3::new(0.0, h, 0.0),
        r * 1.12,
        r * 1.16,
        8,
        true,
        true,
        color.scale(1.15),
        MAT_METAL,
        0.0,
    );
    // Pointed obsidian spire cap
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, h, 0.0),
        Vec3::new(0.0, h + r * 2.2, 0.0),
        r * 0.82,
        0.0,
        8,
        false,
        false,
        color.scale(0.72),
        MAT_METAL,
        0.0,
    );
    tris
}

/// Glowing molten lava sheet (`MAT_EMISSIVE`) for volcanic caldera lakes & magma fissures.
pub fn build_magma_sheet(width: f32, depth: f32) -> Vec<Triangle3D> {
    let hw = sanitize_dim(width, 1.0, 300.0, 20.0) * 0.5;
    let hd = sanitize_dim(depth, 1.0, 300.0, 20.0) * 0.5;
    let mut tris = Vec::with_capacity(2);
    push_quad(
        &mut tris,
        Vec3::new(-hw, 0.0, hd),
        Vec3::new(hw, 0.0, hd),
        Vec3::new(hw, 0.0, -hd),
        Vec3::new(-hw, 0.0, -hd),
        Rgb::new(245, 92, 22),
        MAT_EMISSIVE,
        1.45,
        true,
    );
    tris
}

/// Circular glowing molten caldera lava lake.
pub fn build_magma_disk(radius: f32, segs: usize) -> Vec<Triangle3D> {
    let n = segs.clamp(8, 28);
    let r = sanitize_dim(radius, 4.0, 200.0, 88.0);
    let mut tris = Vec::with_capacity(n);
    for i in 0..n {
        let a0 = TAU * (i as f32) / (n as f32);
        let a1 = TAU * ((i + 1) as f32) / (n as f32);
        let p0 = Vec3::new(a0.cos() * r, 0.0, a0.sin() * r);
        let p1 = Vec3::new(a1.cos() * r, 0.0, a1.sin() * r);
        let col = if i % 2 == 0 {
            Rgb::new(245, 92, 22)
        } else {
            Rgb::new(225, 72, 16)
        };
        push_tri_checked(&mut tris, Vec3::ZERO, p1, p0, col, MAT_EMISSIVE, 1.40, true);
    }
    tris
}

/// Jagged volcanic basalt & magma crystal spire.
pub fn build_obsidian_spire(height: f32, radius: f32) -> Vec<Triangle3D> {
    let h = sanitize_dim(height, 1.5, 40.0, 6.0);
    let r = sanitize_dim(radius, 0.4, 8.0, 1.3);
    let mut tris = Vec::with_capacity(32);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, h, 0.0),
        r,
        0.0,
        5,
        false,
        false,
        Rgb::new(34, 28, 36),
        MAT_METAL,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(r * 0.45, 0.0, 0.0),
        Vec3::new(r * 0.75, h * 0.55, 0.2),
        r * 0.42,
        0.0,
        4,
        false,
        false,
        Rgb::new(235, 90, 22),
        MAT_EMISSIVE,
        1.1,
    );
    tris
}

/// Reflective glacial ice crystal cluster (`MAT_ICE`).
pub fn build_ice_crystal_cluster(height: f32, radius: f32) -> Vec<Triangle3D> {
    let h = sanitize_dim(height, 1.0, 24.0, 4.5);
    let r = sanitize_dim(radius, 0.3, 5.0, 0.9);
    let mut tris = Vec::with_capacity(40);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, h, 0.0),
        r,
        0.0,
        6,
        false,
        false,
        Rgb::new(155, 205, 245),
        MAT_ICE,
        0.15,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(-r * 0.6, 0.0, r * 0.4),
        Vec3::new(-r * 1.1, h * 0.65, r * 0.8),
        r * 0.52,
        0.0,
        5,
        false,
        false,
        Rgb::new(180, 222, 252),
        MAT_ICE,
        0.18,
    );
    tris
}

/// Tall arcane library bookcase stack for the Drowned Archive.
pub fn build_arcane_bookshelf(width: f32, height: f32, depth: f32) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 1.0, 12.0, 3.6);
    let h = sanitize_dim(height, 2.0, 14.0, 5.5);
    let d = sanitize_dim(depth, 0.5, 4.0, 1.0);
    let mut tris = Vec::with_capacity(48);
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.5, 0.0, -d * 0.5),
        Vec3::new(w * 0.5, h, d * 0.5),
        Rgb::new(56, 44, 52),
        MAT_STONE,
        0.0,
    );
    // Glowing arcane tome stripe
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.44, h * 0.42, -d * 0.54),
        Vec3::new(w * 0.44, h * 0.54, d * 0.54),
        Rgb::new(90, 155, 225),
        MAT_EMISSIVE,
        0.65,
    );
    tris
}

/// Iron prison cell bar grate for the Abyssal Gaol.
pub fn build_prison_bars(width: f32, height: f32) -> Vec<Triangle3D> {
    let w = sanitize_dim(width, 1.0, 24.0, 4.0);
    let h = sanitize_dim(height, 2.0, 12.0, 4.2);
    let mut tris = Vec::with_capacity(48);
    let bars = ((w / 0.55).round() as usize).clamp(3, 10);
    for i in 0..bars {
        let bx = -w * 0.5 + (i as f32 + 0.5) * (w / bars as f32);
        push_box_bounds(
            &mut tris,
            Vec3::new(bx - 0.04, 0.0, -0.04),
            Vec3::new(bx + 0.04, h, 0.04),
            Rgb::IRON,
            MAT_METAL,
            0.0,
        );
    }
    push_box_bounds(
        &mut tris,
        Vec3::new(-w * 0.5, h * 0.48, -0.06),
        Vec3::new(w * 0.5, h * 0.54, 0.06),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    tris
}

/// Interactive 3D Iron-Bound Treasure Chest with animated hinged lid (`open_ratio: 0..1`).
pub fn build_treasure_chest(open_ratio: f32, rare_gold: bool) -> Vec<Triangle3D> {
    let t = sanitize_unit(open_ratio);
    let mut tris = Vec::with_capacity(84);
    let body_col = if rare_gold {
        Rgb::new(66, 48, 38)
    } else {
        Rgb::new(56, 44, 36)
    };
    let trim_col = if rare_gold { Rgb::GOLD } else { Rgb::IRON };
    let trim_mat = if rare_gold { MAT_POLISHED_METAL } else { MAT_METAL };

    // Base box (1.30 x 0.62 x 0.84)
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.65, 0.0, -0.42),
        Vec3::new(0.65, 0.62, 0.42),
        body_col,
        MAT_STONE,
        0.0,
    );
    // Iron/Gold corner trim straps
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.68, 0.0, -0.45),
        Vec3::new(-0.56, 0.64, 0.45),
        trim_col,
        trim_mat,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(0.56, 0.0, -0.45),
        Vec3::new(0.68, 0.64, 0.45),
        trim_col,
        trim_mat,
        0.0,
    );
    // Hinged lid rotating back around z = -0.42, y = 0.62
    let mut lid = Vec::with_capacity(24);
    push_box_bounds(
        &mut lid,
        Vec3::new(-0.67, 0.0, 0.0),
        Vec3::new(0.67, 0.30, 0.86),
        trim_col.scale(0.85),
        trim_mat,
        0.0,
    );
    let lid_mat = Mat4::from_translation(Vec3::new(0.0, 0.62, -0.42))
        * Mat4::from_rotation_x(-t * 1.75);
    transform_mesh(&mut lid, lid_mat);
    tris.extend(lid);

    // Inner golden loot glow when unopened or opening
    if t < 0.95 {
        push_octahedron(
            &mut tris,
            Vec3::new(0.0, 0.56 + t * 0.25, 0.0),
            0.22,
            0.22,
            if rare_gold { Rgb::GOLD } else { Rgb::PALE_FLAME },
            MAT_EMISSIVE,
            1.4,
        );
    }
    tris
}

/// Moving dungeon iron-rimmed stone platform deck.
pub fn build_moving_platform(width: f32, depth: f32, thickness: f32, color: Rgb) -> Vec<Triangle3D> {
    let hw = sanitize_dim(width, 1.5, 24.0, 5.0) * 0.5;
    let hd = sanitize_dim(depth, 1.5, 24.0, 5.0) * 0.5;
    let th = sanitize_dim(thickness, 0.3, 3.0, 0.7);
    let mut tris = Vec::with_capacity(36);
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw, -th, -hd),
        Vec3::new(hw, 0.0, hd),
        color,
        MAT_WET_STONE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw - 0.12, -th * 0.8, -hd - 0.12),
        Vec3::new(hw + 0.12, -th * 0.2, hd + 0.12),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    tris
}

/// Dungeon floor pressure-plate spike trap (`extended_t`: 0 = recessed, 1 = lethal spikes out).
pub fn build_spike_trap(extended_t: f32) -> Vec<Triangle3D> {
    let t = sanitize_unit(extended_t);
    let mut tris = Vec::with_capacity(48);
    push_box_bounds(
        &mut tris,
        Vec3::new(-1.1, 0.0, -1.1),
        Vec3::new(1.1, 0.08, 1.1),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    if t > 0.05 {
        let sh = 0.15 + t * 1.25;
        for &sx in &[-0.65, 0.0, 0.65] {
            for &sz in &[-0.65, 0.65] {
                push_frustum_prism(
                    &mut tris,
                    Vec3::new(sx, 0.06, sz),
                    Vec3::new(sx, sh, sz),
                    0.10,
                    0.0,
                    4,
                    false,
                    false,
                    Rgb::IRON,
                    MAT_POLISHED_METAL,
                    0.0,
                );
            }
        }
    }
    tris
}

/// Swinging Sen's-Fortress-style giant iron pendulum axe pivoted from `(0, arm_len, 0)`.
pub fn build_pendulum_blade(arm_len: f32, swing_angle: f32) -> Vec<Triangle3D> {
    let len = sanitize_dim(arm_len, 3.0, 18.0, 7.5);
    let mut local = Vec::with_capacity(32);
    // Shaft hanging down from pivot (0, 0, 0) to (0, -len, 0)
    push_box_bounds(
        &mut local,
        Vec3::new(-0.08, -len, -0.08),
        Vec3::new(0.08, 0.0, 0.08),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    // Broad crescent-style iron blade at bottom
    push_box_bounds(
        &mut local,
        Vec3::new(-1.25, -len - 0.65, -0.07),
        Vec3::new(1.25, -len + 0.55, 0.07),
        Rgb::new(185, 192, 205),
        MAT_POLISHED_METAL,
        0.0,
    );
    let mat = Mat4::from_translation(Vec3::new(0.0, len, 0.0)) * Mat4::from_rotation_z(swing_angle);
    transform_mesh(&mut local, mat);
    local
}

/// Glowing 3D World Loot Drop Beacon Orb (color-coded by rarity tier).
pub fn build_loot_drop_orb(color: Rgb, pulse: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(24);
    let s = 0.24 + 0.06 * pulse.sin();
    push_octahedron(
        &mut tris,
        Vec3::new(0.0, 0.65 + 0.12 * pulse.cos(), 0.0),
        s,
        s * 1.45,
        color,
        MAT_EMISSIVE,
        1.75,
    );
    // Vertical rarity pillar glint
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.05, 0.0),
        Vec3::new(0.0, 2.2, 0.0),
        0.06,
        0.01,
        4,
        false,
        false,
        color,
        MAT_EMISSIVE,
        1.15,
    );
    tris
}

/// Fractured masonry wall hinting at a hidden destroyable / illusory passage.
pub fn build_destroyable_wall(width: f32, height: f32, depth: f32, color: Rgb) -> Vec<Triangle3D> {
    let mut tris = build_wall_block(width, height, depth, color.scale(0.92), MAT_STONE);
    // Subtle dark masonry fracture seam visible on both faces
    let h = sanitize_dim(height, 1.5, 20.0, 4.5);
    let d = sanitize_dim(depth, 0.3, 6.0, 1.2);
    push_oriented_box(
        &mut tris,
        Vec3::new(-0.35, h * 0.12, 0.0),
        Vec3::new(0.28, h * 0.84, 0.0),
        0.09,
        d * 0.53,
        Rgb::new(22, 18, 24),
        MAT_STONE,
        0.0,
    );
    tris
}

/// Heavy iron-bound crushing ceiling monolith suspended on twin chains (`drop_t`: 0 = hoisted, 1 = slammed to floor).
pub fn build_crushing_block(drop_t: f32, half_w: f32) -> Vec<Triangle3D> {
    let t = sanitize_unit(drop_t);
    let hw = sanitize_dim(half_w, 0.9, 4.0, 1.8);
    let bottom_y = (1.0 - t) * 4.4 + 0.04;
    let block_h = 2.2;
    let top_y = bottom_y + block_h;
    let ceil_y = 7.4;
    let mut tris = Vec::with_capacity(64);
    // Main obsidian-iron crusher body
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw, bottom_y, -hw),
        Vec3::new(hw, top_y, hw),
        Rgb::new(56, 54, 62),
        MAT_METAL,
        0.0,
    );
    // Bottom spiked iron impact plate
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw * 0.94, bottom_y - 0.14, -hw * 0.94),
        Vec3::new(hw * 0.94, bottom_y, hw * 0.94),
        Rgb::new(155, 162, 175),
        MAT_POLISHED_METAL,
        0.0,
    );
    // Twin iron winch chains up to ceiling anchor
    if ceil_y > top_y + 0.1 {
        for &cx in &[-hw * 0.55, hw * 0.55] {
            push_box_bounds(
                &mut tris,
                Vec3::new(cx - 0.09, top_y, -0.09),
                Vec3::new(cx + 0.09, ceil_y, 0.09),
                Rgb::IRON,
                MAT_METAL,
                0.0,
            );
        }
    }
    // Floor impact warning border
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw, 0.0, -hw),
        Vec3::new(hw, 0.05, hw),
        Rgb::RUST,
        MAT_STONE,
        0.0,
    );
    tris
}

/// Recessed floor iron rail with a spinning serrated buzzsaw racing along X (`slide_offset` in meters).
pub fn build_sawblade_trap(slide_offset: f32, spin_angle: f32, track_len: f32) -> Vec<Triangle3D> {
    let tl = sanitize_dim(track_len, 3.0, 18.0, 7.0);
    let hl = tl * 0.5;
    let off = if slide_offset.is_finite() {
        slide_offset.clamp(-hl + 0.6, hl - 0.6)
    } else {
        0.0
    };
    let ang = if spin_angle.is_finite() { spin_angle } else { 0.0 };
    let mut tris = Vec::with_capacity(64);
    // Dark floor iron track slot
    push_box_bounds(
        &mut tris,
        Vec3::new(-hl, 0.0, -0.22),
        Vec3::new(hl, 0.07, 0.22),
        Rgb::new(34, 30, 34),
        MAT_METAL,
        0.0,
    );
    // Spinning octagonal steel buzzsaw disc rising out of the slot
    let mut disc = Vec::with_capacity(40);
    let r = 0.85;
    for i in 0..4usize {
        let a = ang + (i as f32) * (std::f32::consts::FRAC_PI_4);
        let c = a.cos() * r;
        let s = a.sin() * r;
        push_oriented_box(
            &mut disc,
            Vec3::new(-c, -s, 0.0),
            Vec3::new(c, s, 0.0),
            0.18,
            0.055,
            Rgb::new(198, 206, 220),
            MAT_POLISHED_METAL,
            0.0,
        );
    }
    push_box_bounds(
        &mut disc,
        Vec3::new(-0.22, -0.22, -0.10),
        Vec3::new(0.22, 0.22, 0.10),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    transform_mesh(&mut disc, Mat4::from_translation(Vec3::new(off, 0.52, 0.0)));
    tris.extend(disc);
    tris
}

/// Volcanic floor magma vent that telegraphs ember glow and erupts an incandescent lava column.
pub fn build_lava_jet_trap(erupt_t: f32) -> Vec<Triangle3D> {
    let t = sanitize_unit(erupt_t);
    let mut tris = Vec::with_capacity(48);
    // Basalt vent collar
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, 0.24, 0.0),
        1.15,
        0.92,
        8,
        false,
        true,
        Rgb::new(42, 34, 38),
        MAT_STONE,
        0.0,
    );
    // Glowing molten magma grate inside collar
    let em = 0.45 + t * 1.15;
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.68, 0.18, -0.68),
        Vec3::new(0.68, 0.27, 0.68),
        Rgb::EMBER,
        MAT_EMISSIVE,
        em,
    );
    if t > 0.08 {
        let h = 0.45 + t * 3.35;
        let r_bot = 0.42 + t * 0.36;
        let r_top = 0.18 + t * 0.22;
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, 0.24, 0.0),
            Vec3::new(0.0, h, 0.0),
            r_bot,
            r_top,
            6,
            false,
            true,
            Rgb::new(255, 118, 34),
            MAT_EMISSIVE,
            1.45,
        );
    }
    tris
}

/// Glacial fissure vent that erupts a jagged icy frost spire (`erupt_t`: 0 = dormant, 1 = full geyser).
pub fn build_frost_geyser_trap(erupt_t: f32) -> Vec<Triangle3D> {
    let t = sanitize_unit(erupt_t);
    let mut tris = Vec::with_capacity(48);
    push_frustum_prism(
        &mut tris,
        Vec3::ZERO,
        Vec3::new(0.0, 0.22, 0.0),
        1.1,
        0.85,
        6,
        false,
        true,
        Rgb::new(115, 160, 205),
        MAT_ICE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.55, 0.18, -0.55),
        Vec3::new(0.55, 0.26, 0.55),
        Rgb::new(145, 220, 255),
        MAT_EMISSIVE,
        0.35 + t * 1.0,
    );
    if t > 0.08 {
        let h = 0.5 + t * 3.1;
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, 0.22, 0.0),
            Vec3::new(0.0, h, 0.0),
            0.52,
            0.0,
            6,
            false,
            false,
            Rgb::new(175, 232, 255),
            MAT_EMISSIVE,
            1.2,
        );
    }
    tris
}

/// Corroded sewer poison grate emitting toxic emerald gas columns.
pub fn build_poison_vent_trap(erupt_t: f32) -> Vec<Triangle3D> {
    let t = sanitize_unit(erupt_t);
    let mut tris = Vec::with_capacity(40);
    push_box_bounds(
        &mut tris,
        Vec3::new(-1.15, 0.0, -1.15),
        Vec3::new(1.15, 0.14, 1.15),
        Rgb::new(52, 66, 48),
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.78, 0.12, -0.78),
        Vec3::new(0.78, 0.18, 0.78),
        Rgb::new(76, 185, 68),
        MAT_EMISSIVE,
        0.35 + t * 0.85,
    );
    if t > 0.08 {
        let h = 0.4 + t * 2.2;
        push_frustum_prism(
            &mut tris,
            Vec3::new(0.0, 0.16, 0.0),
            Vec3::new(0.0, h, 0.0),
            0.68,
            0.95,
            6,
            false,
            true,
            Rgb::new(82, 210, 74),
            MAT_EMISSIVE,
            0.95,
        );
    }
    tris
}

/// Visible floor pressure-plate slab wired to a wall dart-slit ambush.
pub fn build_pressure_plate(depressed: bool) -> Vec<Triangle3D> {
    let h = if depressed { 0.04 } else { 0.16 };
    let mut tris = Vec::with_capacity(24);
    push_box_bounds(
        &mut tris,
        Vec3::new(-1.05, 0.0, -1.05),
        Vec3::new(1.05, 0.04, 1.05),
        Rgb::DARK_STONE,
        MAT_STONE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.82, 0.03, -0.82),
        Vec3::new(0.82, h, 0.82),
        if depressed { Rgb::BLOOD } else { Rgb::new(124, 118, 108) },
        MAT_WET_STONE,
        if depressed { 0.35 } else { 0.0 },
    );
    tris
}

/// Carved gothic stone sarcophagus for crypts, mausoleums, and catacomb chambers.
pub fn build_sarcophagus(color: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(48);
    // Base plinth
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.78, 0.0, -1.35),
        Vec3::new(0.78, 0.25, 1.35),
        color.scale(0.82),
        MAT_STONE,
        0.0,
    );
    // Main coffin body
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.62, 0.25, -1.18),
        Vec3::new(0.62, 0.96, 1.18),
        color,
        MAT_WET_STONE,
        0.0,
    );
    // Beveled capstone lid
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.68, 0.96, -1.24),
        Vec3::new(0.68, 1.18, 1.24),
        color.scale(1.08),
        MAT_STONE,
        0.0,
    );
    // Cross iron clasp
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.14, 1.18, -0.95),
        Vec3::new(0.14, 1.26, 0.95),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    tris
}

/// Iron hanging gibbet cage suspended from dungeon vaults and cavern ceilings.
pub fn build_hanging_cage(chain_len: f32) -> Vec<Triangle3D> {
    let cl = sanitize_dim(chain_len, 1.0, 14.0, 4.0);
    let mut tris = Vec::with_capacity(96);
    // Top chain from y = 0 down to y = -cl
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.07, -cl, -0.07),
        Vec3::new(0.07, 0.0, 0.07),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    let top_y = -cl;
    let bot_y = top_y - 2.1;
    // Cage top & bottom iron frames
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.62, top_y - 0.10, -0.62),
        Vec3::new(0.62, top_y, 0.62),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.62, bot_y, -0.62),
        Vec3::new(0.62, bot_y + 0.12, 0.62),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    // 4 vertical corner bars
    for &bx in &[-0.55, 0.55] {
        for &bz in &[-0.55, 0.55] {
            push_box_bounds(
                &mut tris,
                Vec3::new(bx - 0.06, bot_y, bz - 0.06),
                Vec3::new(bx + 0.06, top_y, bz + 0.06),
                Rgb::IRON,
                MAT_METAL,
                0.0,
            );
        }
    }
    tris
}

/// Hanging forged-iron gothic chandelier with 4 blazing emissive candles.
pub fn build_chandelier(chain_len: f32, flame_col: Rgb) -> Vec<Triangle3D> {
    let cl = sanitize_dim(chain_len, 1.0, 14.0, 4.5);
    let mut tris = Vec::with_capacity(96);
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.08, -cl, -0.08),
        Vec3::new(0.08, 0.0, 0.08),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    let ring_y = -cl;
    // Cross iron spokes
    push_box_bounds(
        &mut tris,
        Vec3::new(-1.55, ring_y - 0.12, -0.10),
        Vec3::new(1.55, ring_y + 0.08, 0.10),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.10, ring_y - 0.12, -1.55),
        Vec3::new(0.10, ring_y + 0.08, 1.55),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    for &(fx, fz) in &[(-1.45, 0.0), (1.45, 0.0), (0.0, -1.45), (0.0, 1.45)] {
        push_octahedron(
            &mut tris,
            Vec3::new(fx, ring_y + 0.34, fz),
            0.22,
            0.34,
            flame_col,
            MAT_EMISSIVE,
            1.35,
        );
    }
    tris
}

/// Weathered dark-fantasy sentinel statue on a carved stone pedestal.
pub fn build_broken_statue(scale: f32, color: Rgb) -> Vec<Triangle3D> {
    let s = sanitize_dim(scale, 0.6, 3.0, 1.2);
    let mut tris = Vec::with_capacity(72);
    // Pedestal
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.85 * s, 0.0, -0.85 * s),
        Vec3::new(0.85 * s, 0.85 * s, 0.85 * s),
        color.scale(0.82),
        MAT_STONE,
        0.0,
    );
    // Robed lower column
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.85 * s, 0.0),
        Vec3::new(0.0, 2.35 * s, 0.0),
        0.58 * s,
        0.42 * s,
        6,
        false,
        true,
        color,
        MAT_WET_STONE,
        0.0,
    );
    // Armored shoulders & hooded helm
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.56 * s, 2.25 * s, -0.32 * s),
        Vec3::new(0.56 * s, 2.85 * s, 0.32 * s),
        color.scale(1.06),
        MAT_STONE,
        0.0,
    );
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 2.85 * s, 0.0),
        Vec3::new(0.0, 3.45 * s, 0.0),
        0.28 * s,
        0.10 * s,
        6,
        false,
        true,
        color,
        MAT_STONE,
        0.0,
    );
    // Vertical stone greatsword planted in front
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.08 * s, 0.85 * s, 0.42 * s),
        Vec3::new(0.08 * s, 2.65 * s, 0.56 * s),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    tris
}

/// Asymmetric ruined stone archway framing scenic valleys, bridges, and broken chapels.
pub fn build_ruined_archway(span: f32, height: f32, color: Rgb) -> Vec<Triangle3D> {
    let sp = sanitize_dim(span, 3.0, 24.0, 8.0);
    let h = sanitize_dim(height, 3.5, 18.0, 7.0);
    let hs = sp * 0.5;
    let mut tris = Vec::with_capacity(60);
    // Full left pillar
    push_box_bounds(
        &mut tris,
        Vec3::new(-hs - 0.9, 0.0, -0.75),
        Vec3::new(-hs, h, 0.75),
        color,
        MAT_STONE,
        0.0,
    );
    // Crumbled shorter right pillar
    push_box_bounds(
        &mut tris,
        Vec3::new(hs, 0.0, -0.75),
        Vec3::new(hs + 0.9, h * 0.74, 0.75),
        color.scale(0.92),
        MAT_STONE,
        0.0,
    );
    // Partial overhanging broken lintel from left side
    push_box_bounds(
        &mut tris,
        Vec3::new(-hs - 0.9, h - 0.95, -0.82),
        Vec3::new(hs * 0.32, h + 0.15, 0.82),
        color.scale(0.96),
        MAT_STONE,
        0.0,
    );
    tris
}

/// Heavy iron-framed siege ballista mounted on castle battlements and belfry ramparts.
pub fn build_ballista(color: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(60);
    // Base tripod carriage
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.65, 0.0, -0.85),
        Vec3::new(0.65, 0.95, 0.85),
        color.scale(0.75),
        MAT_STONE,
        0.0,
    );
    // Sloped firing stock
    push_oriented_box(
        &mut tris,
        Vec3::new(0.0, 1.05, -1.25),
        Vec3::new(0.0, 1.38, 1.35),
        0.22,
        0.18,
        color,
        MAT_METAL,
        0.0,
    );
    // Heavy iron bow arms
    push_oriented_box(
        &mut tris,
        Vec3::new(-1.55, 1.25, 0.75),
        Vec3::new(1.55, 1.25, 1.15),
        0.16,
        0.14,
        Rgb::IRON,
        MAT_POLISHED_METAL,
        0.0,
    );
    tris
}

// ============================================================================
// 2. Animated Iron Spike Tomb
// ============================================================================

pub fn build_spike_tomb_base() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(140);

    // Stepped wet-stone plinth (1.90 x 0.20 x 3.00)
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.95, 0.0, -1.50),
        Vec3::new(0.95, 0.20, 1.50),
        Rgb::DARK_STONE,
        MAT_WET_STONE,
        0.0,
    );

    // Sarcophagus floor slab (y = 0.20..0.34)
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.73, 0.20, -1.28),
        Vec3::new(0.73, 0.34, 1.28),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );

    // Left & right iron side walls (hollow interior 1.10 wide x 2.20 long)
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.73, 0.34, -1.28),
        Vec3::new(-0.55, 0.88, 1.28),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(0.55, 0.34, -1.28),
        Vec3::new(0.73, 0.88, 1.28),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );

    // Rear (-Z) and front (+Z) iron end walls
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.55, 0.34, -1.28),
        Vec3::new(0.55, 0.88, -1.10),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.55, 0.34, 1.10),
        Vec3::new(0.55, 0.88, 1.28),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );

    // Recessed interior blood-drain grooves
    for sx in [-0.26f32, 0.26f32] {
        push_box_bounds(
            &mut tris,
            Vec3::new(sx - 0.04, 0.34, -0.96),
            Vec3::new(sx + 0.04, 0.365, 0.96),
            Rgb::DARK_BLOOD,
            MAT_BLOOD,
            0.0,
        );
    }

    // Interior rim spikes pointing inward/upward along inner edges
    for z in [-0.72f32, -0.24, 0.24, 0.72] {
        for sx in [-1.0f32, 1.0f32] {
            let base = Vec3::new(sx * 0.52, 0.56, z);
            let mid = Vec3::new(sx * 0.36, 0.70, z);
            let tip = Vec3::new(sx * 0.26, 0.78, z);
            push_frustum_prism(&mut tris, base, mid, 0.045, 0.024, 4, true, true, Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, mid, tip, 0.024, 0.0, 4, true, false, Rgb::BLOOD, MAT_BLOOD, 0.0);
        }
    }

    // Glowing crimson runes on exterior flanks and front/head panel
    for sx in [-0.745f32, 0.745f32] {
        let min_x = if sx < 0.0 { sx } else { 0.73 };
        let max_x = if sx < 0.0 { -0.73 } else { sx };
        for z in [-0.65f32, 0.0, 0.65] {
            push_box_bounds(
                &mut tris,
                Vec3::new(min_x, 0.48, z - 0.16),
                Vec3::new(max_x, 0.72, z + 0.16),
                Rgb::BLOOD,
                MAT_EMISSIVE,
                1.4,
            );
        }
    }
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.32, 0.46, 1.28),
        Vec3::new(0.32, 0.74, 1.30),
        Rgb::BLOOD,
        MAT_EMISSIVE,
        1.4,
    );

    tris
}

pub fn build_spike_tomb_lid(close_t: f32) -> Vec<Triangle3D> {
    let t = sanitize_unit(close_t);
    let mut local = Vec::with_capacity(96);

    // Local coordinates relative to rear hinge at (0.0, 0.88, -1.24).
    // At close_t = 1.0 (0 deg), lid extends from z = 0.0 to z = +2.48 along +Z,
    // resting horizontally at y = 0.0..0.18 with spikes pointing -Y into the cavity.
    push_box_bounds(
        &mut local,
        Vec3::new(-0.74, 0.0, -0.04),
        Vec3::new(0.74, 0.16, 2.52),
        Rgb::IRON,
        MAT_METAL,
        0.0,
    );
    // Dorsal iron spine ridge + crimson rune seal
    push_box_bounds(
        &mut local,
        Vec3::new(-0.18, 0.16, 0.24),
        Vec3::new(0.18, 0.24, 2.24),
        Rgb::RUST,
        MAT_METAL,
        0.0,
    );
    push_box_bounds(
        &mut local,
        Vec3::new(-0.10, 0.24, 0.56),
        Vec3::new(0.10, 0.265, 1.92),
        Rgb::BLOOD,
        MAT_EMISSIVE,
        1.35,
    );
    push_box_bounds(
        &mut local,
        Vec3::new(-0.42, 0.16, 1.02),
        Vec3::new(0.42, 0.20, 1.20),
        Rgb::BLOOD,
        MAT_EMISSIVE,
        1.35,
    );

    // 10 sharp inward-pointing spikes on the underside (-Y in closed pose)
    for row in 0..5 {
        let sz = 0.36 + row as f32 * 0.44;
        for sx in [-0.30f32, 0.30f32] {
            let base = Vec3::new(sx, 0.0, sz);
            let mid = Vec3::new(sx, -0.22, sz);
            let tip = Vec3::new(sx, -0.34, sz);
            push_frustum_prism(&mut local, base, mid, 0.065, 0.030, 4, true, true, Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut local, mid, tip, 0.030, 0.0, 4, true, false, Rgb::BLOOD, MAT_BLOOD, 0.0);
        }
    }

    // Negative X rotation lifts +Z lid upward & backward to ~105 deg when close_t = 0.0
    let angle = -(1.0 - t) * 105f32.to_radians();
    let mat = Mat4::from_translation(Vec3::new(0.0, 0.88, -1.24)) * Mat4::from_rotation_x(angle);
    transform_mesh(&mut local, mat);
    local
}

// ============================================================================
// 3. Weapons (12 Base + 3 Boss) & Slash Ribbons
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WeaponMeshKind {
    ForgottenBlade = 0,
    WatchersSword = 1,
    RustedClaymore = 2,
    AshCleaver = 3,
    BloodlettingDirk = 4,
    ExecutionersFangs = 5,
    CryptSpear = 6,
    PenitentsScythe = 7,
    OssuaryMaul = 8,
    SepulcherBreaker = 9,
    CursedCenser = 10,
    BoneCrossbow = 11,
    UmbralStiletto = 12,
    OssuaryGreathammer = 13,
    GreatswordOfThePaleFlame = 14,
    ParryingMisericorde = 15,
    GlacialIcepick = 16,
    ObsidianKris = 17,
    ThornedBloodWhip = 18,
    CinderFlameWhip = 19,
    PaleAbyssalLash = 20,
    HuntersShortbow = 21,
    RepeatingCrossbow = 22,
    FrostpeakLongbow = 23,
    BlackIronGreatbow = 24,
    VolcanicSiegeArbalest = 25,
    SawCleaver = 26,
    TombstoneHammer = 27,
    BurialScythe = 28,
    CalderaTwinEdge = 29,
    ThreadedIronCane = 30,
}

impl WeaponMeshKind {
    pub const ALL: [Self; 31] = [
        Self::ForgottenBlade,
        Self::WatchersSword,
        Self::RustedClaymore,
        Self::AshCleaver,
        Self::BloodlettingDirk,
        Self::ExecutionersFangs,
        Self::CryptSpear,
        Self::PenitentsScythe,
        Self::OssuaryMaul,
        Self::SepulcherBreaker,
        Self::CursedCenser,
        Self::BoneCrossbow,
        Self::UmbralStiletto,
        Self::OssuaryGreathammer,
        Self::GreatswordOfThePaleFlame,
        Self::ParryingMisericorde,
        Self::GlacialIcepick,
        Self::ObsidianKris,
        Self::ThornedBloodWhip,
        Self::CinderFlameWhip,
        Self::PaleAbyssalLash,
        Self::HuntersShortbow,
        Self::RepeatingCrossbow,
        Self::FrostpeakLongbow,
        Self::BlackIronGreatbow,
        Self::VolcanicSiegeArbalest,
        Self::SawCleaver,
        Self::TombstoneHammer,
        Self::BurialScythe,
        Self::CalderaTwinEdge,
        Self::ThreadedIronCane,
    ];

    #[inline]
    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::ForgottenBlade)
    }

    #[inline]
    pub const fn to_index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn is_forward_crossbow(self) -> bool {
        matches!(
            self,
            Self::BoneCrossbow | Self::RepeatingCrossbow | Self::VolcanicSiegeArbalest
        )
    }
}

pub fn build_weapon_mesh_by_index(idx: usize) -> Vec<Triangle3D> {
    build_weapon_mesh(WeaponMeshKind::from_index(idx))
}

pub fn build_weapon_mesh(kind: WeaponMeshKind) -> Vec<Triangle3D> {
    build_weapon_mesh_transformed(kind, false)
}

pub fn build_weapon_mesh_transformed(kind: WeaponMeshKind, transformed: bool) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);

    match kind {
        WeaponMeshKind::ForgottenBlade => {
            // Grip + pommel + straight crossguard + pitted rusty straight blade
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.0, 0.08, 0.0), 0.025, 0.028, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, -0.16, 0.0), 0.04, 0.04, Rgb::RUST, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.14, 0.07, -0.025), Vec3::new(0.14, 0.11, 0.025), Rgb::RUST, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.04, 0.11, -0.015), Vec3::new(0.04, 0.78, 0.015), Rgb::IRON.lerp(Rgb::RUST, 0.45), MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.78, 0.0), Vec3::new(0.0, 0.94, 0.0), 0.042, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
        }
        WeaponMeshKind::WatchersSword => {
            // Longer straight sword with upturned gilded crescent guard
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.16, 0.0), Vec3::new(0.0, 0.09, 0.0), 0.026, 0.030, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, -0.19, 0.0), 0.045, 0.05, Rgb::GOLD, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.09, 0.0), Vec3::new(0.19, 0.17, 0.0), 0.022, 0.022, Rgb::GOLD, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.09, 0.0), Vec3::new(-0.19, 0.17, 0.0), 0.022, 0.022, Rgb::GOLD, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.048, 0.10, -0.018), Vec3::new(0.048, 0.88, 0.018), Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.88, 0.0), Vec3::new(0.0, 1.06, 0.0), 0.050, 0.0, 4, true, false, Rgb::WHITE, MAT_METAL, 0.0);
        }
        WeaponMeshKind::RustedClaymore => {
            // Heavy two-handed greatsword with wide angled quillons
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.26, 0.0), Vec3::new(0.0, 0.10, 0.0), 0.030, 0.034, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.26, 0.0), Vec3::new(0.0, -0.36, 0.0), 0.042, 0.0, 4, true, false, Rgb::RUST, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.10, 0.0), Vec3::new(0.24, 0.21, 0.0), 0.028, 0.028, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.10, 0.0), Vec3::new(-0.24, 0.21, 0.0), 0.028, 0.028, Rgb::IRON, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.068, 0.11, -0.022), Vec3::new(0.068, 1.18, 0.022), Rgb::IRON.lerp(Rgb::RUST, 0.35), MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.18, 0.0), Vec3::new(0.0, 1.42, 0.0), 0.072, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
        }
        WeaponMeshKind::AshCleaver => {
            // Broad asymmetric butcher greatsword with notched spine
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.22, 0.0), Vec3::new(0.0, 0.10, 0.0), 0.034, 0.036, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.08, 0.09, -0.03), Vec3::new(0.12, 0.14, 0.03), Rgb::DARK_STONE, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.04, 0.14, -0.022), Vec3::new(0.16, 1.05, 0.022), Rgb::ASH.lerp(Rgb::IRON, 0.5), MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.04, 1.05, -0.018), Vec3::new(0.19, 1.32, 0.018), Rgb::IRON, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.07, 0.55, -0.024), Vec3::new(-0.02, 0.92, 0.024), Rgb::RUST, MAT_METAL, 0.0);
        }
        WeaponMeshKind::BloodlettingDirk => {
            // Compact crimson-channeled dagger
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.0, 0.05, 0.0), 0.020, 0.022, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.08, 0.05, -0.02), Vec3::new(0.08, 0.08, 0.02), Rgb::RUST, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.0, 0.52, 0.0), 0.035, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.014, 0.12, -0.016), Vec3::new(0.014, 0.36, 0.016), Rgb::BLOOD, MAT_BLOOD, 0.0);
        }
        WeaponMeshKind::ExecutionersFangs => {
            // Twin-pronged forked dagger with knuckle guard
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.11, 0.0), Vec3::new(0.0, 0.05, 0.0), 0.022, 0.024, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.09, 0.04, -0.025), Vec3::new(0.09, 0.09, 0.025), Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(-0.035, 0.09, 0.0), Vec3::new(-0.055, 0.58, 0.0), 0.022, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.035, 0.09, 0.0), Vec3::new(0.055, 0.52, 0.0), 0.022, 0.0, 4, true, false, Rgb::DARK_BLOOD, MAT_BLOOD, 0.0);
        }
        WeaponMeshKind::CryptSpear => {
            // Long iron polearm with winged spearhead
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.58, 0.0), Vec3::new(0.0, 1.24, 0.0), 0.026, 0.024, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.58, 0.0), Vec3::new(0.0, -0.72, 0.0), 0.030, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.14, 1.22, -0.022), Vec3::new(0.14, 1.28, 0.022), Rgb::RUST, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.26, 0.0), Vec3::new(0.0, 1.68, 0.0), 0.062, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
        }
        WeaponMeshKind::PenitentsScythe => {
            // Tall curved reaper polearm with sweeping horizontal crescent blade
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.56, 0.0), Vec3::new(0.0, 1.48, 0.0), 0.028, 0.026, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_oriented_box_basis(&mut tris, Vec3::new(-0.06, 1.44, 0.0), Vec3::new(0.36, 1.56, 0.0), Vec3::Z, 0.045, 0.018, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box_basis(&mut tris, Vec3::new(0.36, 1.56, 0.0), Vec3::new(0.68, 1.38, 0.0), Vec3::Z, 0.038, 0.016, Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.68, 1.38, 0.0), Vec3::new(0.84, 1.12, 0.0), 0.036, 0.0, 4, true, false, Rgb::BLOOD, MAT_METAL, 0.0);
        }
        WeaponMeshKind::OssuaryMaul => {
            // Heavy chamfered rectangular maul head on thick haft
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.35, 0.0), Vec3::new(0.0, 1.10, 0.0), 0.036, 0.042, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.28, 0.88, -0.17), Vec3::new(0.28, 1.24, 0.17), Rgb::IRON, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.31, 0.93, -0.13), Vec3::new(0.31, 1.19, 0.13), Rgb::RUST, MAT_METAL, 0.0);
        }
        WeaponMeshKind::SepulcherBreaker => {
            // Tall flanged octagonal great-mace with top crown spike
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.38, 0.0), Vec3::new(0.0, 1.18, 0.0), 0.038, 0.044, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.90, 0.0), Vec3::new(0.0, 1.32, 0.0), 0.16, 0.24, 8, true, true, Rgb::IRON, MAT_METAL, 0.0);
            for i in 0..4 {
                let ang = TAU * (i as f32) / 4.0;
                let dir = Vec3::new(ang.cos() * 0.28, 1.12, ang.sin() * 0.28);
                push_oriented_box(&mut tris, Vec3::new(0.0, 1.12, 0.0), dir, 0.025, 0.09, Rgb::RUST, MAT_METAL, 0.0);
            }
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.32, 0.0), Vec3::new(0.0, 1.56, 0.0), 0.10, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
        }
        WeaponMeshKind::CursedCenser => {
            // Crooked arcane staff suspending a glowing umbral spiked orb
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.25, 0.0), Vec3::new(0.0, 0.85, 0.0), 0.028, 0.026, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.85, 0.0), Vec3::new(0.0, 1.05, 0.24), 0.025, 0.025, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 1.05, 0.24), Vec3::new(0.0, 0.72, 0.24), 0.016, 0.016, Rgb::RUST, MAT_METAL, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, 0.60, 0.24), 0.15, 0.18, Rgb::UMBRAL, MAT_EMISSIVE, 1.25);
        }
        WeaponMeshKind::BoneCrossbow => {
            // Forward-aimed (+Z) bone bow prod + iron stock + pale bolt
            push_box_bounds(&mut tris, Vec3::new(-0.045, -0.10, -0.12), Vec3::new(0.045, 0.06, 0.06), Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.04, 0.0, -0.16), Vec3::new(0.04, 0.09, 0.72), Rgb::DARK_STONE, MAT_STONE, 0.0);
            // Wide bone prod limbs
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.05, 0.62), Vec3::new(-0.44, 0.05, 0.44), 0.032, 0.032, Rgb::ASH, MAT_STONE, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.05, 0.62), Vec3::new(0.44, 0.05, 0.44), 0.032, 0.032, Rgb::ASH, MAT_STONE, 0.0);
            // Bowstring + glowing pale bolt
            push_oriented_box(&mut tris, Vec3::new(-0.44, 0.05, 0.44), Vec3::new(0.0, 0.07, 0.10), 0.009, 0.009, Rgb::ASH, MAT_STONE, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.44, 0.05, 0.44), Vec3::new(0.0, 0.07, 0.10), 0.009, 0.009, Rgb::ASH, MAT_STONE, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.09, 0.12), Vec3::new(0.0, 0.09, 0.88), 0.022, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.1);
        }
        WeaponMeshKind::UmbralStiletto => {
            // Boss #1 (Syrith): S-curved dark metal blade with glowing umbral core edge
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.12, 0.0), Vec3::new(0.0, 0.06, 0.0), 0.022, 0.024, 6, true, true, Rgb::ABYSS, MAT_METAL, 0.0);
            push_oriented_box_basis(&mut tris, Vec3::new(-0.12, 0.09, 0.0), Vec3::new(0.12, 0.04, 0.0), Vec3::Z, 0.022, 0.022, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box_basis(&mut tris, Vec3::new(0.0, 0.06, 0.0), Vec3::new(0.06, 0.36, 0.0), Vec3::Z, 0.030, 0.016, Rgb::ABYSS, MAT_METAL, 0.0);
            push_oriented_box_basis(&mut tris, Vec3::new(0.06, 0.36, 0.0), Vec3::new(-0.03, 0.62, 0.0), Vec3::Z, 0.026, 0.015, Rgb::UMBRAL, MAT_EMISSIVE, 1.3);
            push_frustum_prism(&mut tris, Vec3::new(-0.03, 0.62, 0.0), Vec3::new(0.02, 0.82, 0.0), 0.028, 0.0, 4, true, false, Rgb::UMBRAL, MAT_EMISSIVE, 1.45);
        }
        WeaponMeshKind::OssuaryGreathammer => {
            // Boss #2 (Malakor): colossal horned skull-maul with molten ember cracks
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.42, 0.0), Vec3::new(0.0, 1.32, 0.0), 0.042, 0.052, 6, true, true, Rgb::DARK_STONE, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.38, 0.98, -0.22), Vec3::new(0.38, 1.48, 0.22), Rgb::IRON, MAT_METAL, 0.0);
            // Glowing ember cracks along maul faces
            push_box_bounds(&mut tris, Vec3::new(-0.39, 1.18, -0.23), Vec3::new(0.39, 1.28, 0.23), Rgb::EMBER, MAT_EMISSIVE, 1.35);
            // Horned spikes on top & sides
            push_frustum_prism(&mut tris, Vec3::new(-0.22, 1.48, 0.0), Vec3::new(-0.34, 1.78, 0.0), 0.075, 0.0, 4, true, false, Rgb::RUST, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.22, 1.48, 0.0), Vec3::new(0.34, 1.78, 0.0), 0.075, 0.0, 4, true, false, Rgb::RUST, MAT_METAL, 0.0);
        }
        WeaponMeshKind::GreatswordOfThePaleFlame => {
            // Boss #3 (Vaelor) & Trick Weapon #1: charred greatsword <-> blazing radiant pale broadblade
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.28, 0.0), Vec3::new(0.0, 0.12, 0.0), 0.032, 0.036, 6, true, true, Rgb::DARK_STONE, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.28, 0.24, 0.0), 0.030, 0.030, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.12, 0.0), Vec3::new(-0.28, 0.24, 0.0), 0.030, 0.030, Rgb::IRON, MAT_METAL, 0.0);
            let bw = if transformed { 0.11 } else { 0.072 };
            let blen = if transformed { 1.54 } else { 1.34 };
            let core_mat = if transformed { MAT_EMISSIVE } else { MAT_METAL };
            let core_em = if transformed { 1.45 } else { 0.0 };
            push_box_bounds(&mut tris, Vec3::new(-bw, 0.13, -0.024), Vec3::new(bw, blen, 0.024), if transformed { Rgb::PALE_FLAME } else { Rgb::DARK_STONE }, core_mat, core_em);
            push_box_bounds(&mut tris, Vec3::new(-0.036, 0.20, -0.034), Vec3::new(0.036, blen - 0.02, 0.034), Rgb::PALE_FLAME, MAT_ICE, if transformed { 1.25 } else { 0.25 });
            for fy in [0.42f32, 0.78, 1.12] {
                let fin_w = if transformed { 0.24 } else { 0.17 };
                push_frustum_prism(&mut tris, Vec3::new(bw, fy, 0.0), Vec3::new(fin_w, fy + 0.24, 0.0), 0.048, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.65);
                push_frustum_prism(&mut tris, Vec3::new(-bw, fy + 0.08, 0.0), Vec3::new(-fin_w, fy + 0.32, 0.0), 0.048, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.65);
            }
            push_frustum_prism(&mut tris, Vec3::new(0.0, blen, 0.0), Vec3::new(0.0, blen + 0.30, 0.0), bw * 1.1, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.75);
        }
        WeaponMeshKind::ParryingMisericorde => {
            // Needle-thin polished steel mercy dagger with ring-guard
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.0, 0.06, 0.0), 0.018, 0.020, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.12, 0.05, -0.018), Vec3::new(0.12, 0.08, 0.018), Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.0, 0.62, 0.0), 0.024, 0.0, 4, true, false, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
        }
        WeaponMeshKind::GlacialIcepick => {
            // Crystalline Frostpeak ice dagger
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.0, 0.05, 0.0), 0.020, 0.022, 6, true, true, Rgb::IRON, MAT_METAL, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, 0.07, 0.0), 0.075, 0.04, Rgb::PALE_FLAME, MAT_ICE, 0.4);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.0, 0.60, 0.0), 0.036, 0.0, 5, true, false, Rgb::PALE_FLAME, MAT_ICE, 0.65);
        }
        WeaponMeshKind::ObsidianKris => {
            // Wavy volcanic glass ember kris dagger
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.11, 0.0), Vec3::new(0.0, 0.05, 0.0), 0.022, 0.024, 6, true, true, Rgb::ABYSS, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.09, 0.05, -0.02), Vec3::new(0.09, 0.08, 0.02), Rgb::EMBER, MAT_EMISSIVE, 0.9);
            push_oriented_box_basis(&mut tris, Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.05, 0.28, 0.0), Vec3::Z, 0.028, 0.014, Rgb::ABYSS, MAT_METAL, 0.0);
            push_oriented_box_basis(&mut tris, Vec3::new(0.05, 0.28, 0.0), Vec3::new(-0.04, 0.48, 0.0), Vec3::Z, 0.024, 0.014, Rgb::EMBER, MAT_EMISSIVE, 1.15);
            push_frustum_prism(&mut tris, Vec3::new(-0.04, 0.48, 0.0), Vec3::new(0.02, 0.64, 0.0), 0.024, 0.0, 4, true, false, Rgb::EMBER, MAT_EMISSIVE, 1.35);
        }
        WeaponMeshKind::ThornedBloodWhip | WeaponMeshKind::CinderFlameWhip | WeaponMeshKind::PaleAbyssalLash => {
            // Segmented articulated curved iron/flame/frost whip extending dramatically forward/up
            let (cord_col, cord_mat, cord_em, barb_col, len_scale, curl_x) = match kind {
                WeaponMeshKind::CinderFlameWhip => (Rgb::EMBER, MAT_EMISSIVE, 1.35, Rgb::GOLD, 1.08f32, 0.08f32),
                WeaponMeshKind::PaleAbyssalLash => (Rgb::PALE_FLAME, MAT_ICE, 0.95, Rgb::WHITE, 1.16f32, -0.09f32),
                _ => (Rgb::DARK_BLOOD, MAT_METAL, 0.0, Rgb::BLOOD, 0.96f32, 0.04f32),
            };
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.0, 0.14, 0.0), 0.026, 0.030, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            let pts = [
                Vec3::new(0.0, 0.14, 0.0),
                Vec3::new(curl_x, 0.48 * len_scale, 0.10),
                Vec3::new(-curl_x * 1.4, 0.84 * len_scale, 0.22),
                Vec3::new(curl_x * 1.8, 1.22 * len_scale, 0.30),
                Vec3::new(-curl_x, 1.62 * len_scale, 0.24),
                Vec3::new(0.02, 2.02 * len_scale, 0.08),
            ];
            for i in 0..(pts.len() - 1) {
                let rad = 0.022 - (i as f32) * 0.0028;
                push_oriented_box(&mut tris, pts[i], pts[i + 1], rad, rad, cord_col, cord_mat, cord_em);
                push_octahedron(&mut tris, pts[i + 1], rad * 1.9, rad * 1.4, barb_col, cord_mat, cord_em);
            }
        }
        WeaponMeshKind::HuntersShortbow | WeaponMeshKind::FrostpeakLongbow | WeaponMeshKind::BlackIronGreatbow => {
            // Curved vertical bow staves + taut bowstring + nocked arrow
            let (scale, stave_col, stave_mat, arrow_col, arrow_em) = match kind {
                WeaponMeshKind::HuntersShortbow => (0.72f32, Rgb::RUST, MAT_STONE, Rgb::ASH, 0.0f32),
                WeaponMeshKind::FrostpeakLongbow => (1.05f32, Rgb::WHITE, MAT_ICE, Rgb::PALE_FLAME, 0.85f32),
                _ => (1.42f32, Rgb::IRON, MAT_METAL, Rgb::IRON, 0.2f32),
            };
            let t = 0.028 * scale.sqrt();
            let top = Vec3::new(0.0, 0.78 * scale, -0.22 * scale);
            let up_mid = Vec3::new(0.0, 0.42 * scale, 0.08 * scale);
            let grip = Vec3::new(0.0, 0.0, 0.12 * scale);
            let lo_mid = Vec3::new(0.0, -0.42 * scale, 0.08 * scale);
            let bot = Vec3::new(0.0, -0.78 * scale, -0.22 * scale);
            push_oriented_box(&mut tris, bot, lo_mid, t, t, stave_col, stave_mat, 0.0);
            push_oriented_box(&mut tris, lo_mid, grip, t * 1.15, t * 1.15, stave_col, stave_mat, 0.0);
            push_oriented_box(&mut tris, grip, up_mid, t * 1.15, t * 1.15, stave_col, stave_mat, 0.0);
            push_oriented_box(&mut tris, up_mid, top, t, t, stave_col, stave_mat, 0.0);
            // Taut string
            push_oriented_box(&mut tris, top, bot, 0.008, 0.008, Rgb::ASH, MAT_STONE, 0.0);
            // Nocked arrow pointing +Z
            push_frustum_prism(
                &mut tris,
                Vec3::new(0.0, 0.02, -0.20 * scale),
                Vec3::new(0.0, 0.02, 0.62 * scale),
                0.018 * scale.sqrt(),
                0.0,
                4,
                true,
                false,
                arrow_col,
                if arrow_em > 0.1 { MAT_EMISSIVE } else { MAT_METAL },
                arrow_em,
            );
        }
        WeaponMeshKind::RepeatingCrossbow => {
            // Compact drum-magazine clockwork repeating crossbow (+Z)
            push_box_bounds(&mut tris, Vec3::new(-0.05, -0.06, -0.14), Vec3::new(0.05, 0.08, 0.64), Rgb::IRON, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.075, 0.08, 0.08), Vec3::new(0.075, 0.22, 0.34), Rgb::GOLD, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.05, 0.56), Vec3::new(-0.36, 0.05, 0.42), 0.026, 0.026, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.05, 0.56), Vec3::new(0.36, 0.05, 0.42), 0.026, 0.026, Rgb::IRON, MAT_METAL, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.09, 0.16), Vec3::new(0.0, 0.09, 0.78), 0.020, 0.0, 4, true, false, Rgb::GOLD, MAT_METAL, 0.25);
        }
        WeaponMeshKind::VolcanicSiegeArbalest => {
            // Massive twin-prod volcanic magma ballista (+Z)
            push_box_bounds(&mut tris, Vec3::new(-0.08, -0.10, -0.24), Vec3::new(0.08, 0.12, 0.96), Rgb::ABYSS, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.06, 0.84), Vec3::new(-0.62, 0.06, 0.56), 0.046, 0.046, Rgb::IRON, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.0, 0.06, 0.84), Vec3::new(0.62, 0.06, 0.56), 0.046, 0.046, Rgb::IRON, MAT_METAL, 0.0);
            // Glowing magma payload bolt
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.12, 0.10), Vec3::new(0.0, 0.12, 1.15), 0.048, 0.015, 6, true, true, Rgb::EMBER, MAT_EMISSIVE, 1.6);
        }
        WeaponMeshKind::SawCleaver => {
            // Trick Weapon #2: Folded serrated cleaver <-> Extended long-reach hinged pole-saw!
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.22, 0.0), Vec3::new(0.0, 0.52, 0.0), 0.030, 0.032, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, 0.52, 0.0), 0.06, 0.06, Rgb::RUST, MAT_METAL, 0.0);
            if transformed {
                // Extended 1.55m pole-saw blade snapped straight up with serrated blood-stained teeth
                push_box_bounds(&mut tris, Vec3::new(-0.05, 0.52, -0.02), Vec3::new(0.14, 1.56, 0.02), Rgb::IRON, MAT_METAL, 0.0);
                for ty in [0.68f32, 0.92, 1.16, 1.40] {
                    push_frustum_prism(&mut tris, Vec3::new(0.14, ty, 0.0), Vec3::new(0.24, ty + 0.07, 0.0), 0.032, 0.0, 4, true, false, Rgb::BLOOD, MAT_METAL, 0.0);
                }
            } else {
                // Folded beast-cleaver curved forward at 90 degrees with serrated underside
                push_box_bounds(&mut tris, Vec3::new(-0.03, 0.44, -0.022), Vec3::new(0.16, 0.92, 0.022), Rgb::IRON, MAT_METAL, 0.0);
                for ty in [0.54f32, 0.68, 0.82] {
                    push_frustum_prism(&mut tris, Vec3::new(0.16, ty, 0.0), Vec3::new(0.26, ty - 0.04, 0.0), 0.028, 0.0, 4, true, false, Rgb::BLOOD, MAT_METAL, 0.0);
                }
            }
        }
        WeaponMeshKind::TombstoneHammer => {
            // Trick Weapon #3: Polished silver straight sword <-> Massive carved stone Kirkhammer monolith!
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.24, 0.0), Vec3::new(0.0, 0.12, 0.0), 0.030, 0.034, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.16, 0.10, -0.025), Vec3::new(0.16, 0.15, 0.025), Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
            if transformed {
                // Extended haft jammed into colossal carved granite headstone block!
                push_frustum_prism(&mut tris, Vec3::new(0.0, 0.15, 0.0), Vec3::new(0.0, 1.05, 0.0), 0.040, 0.044, 6, true, true, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
                push_box_bounds(&mut tris, Vec3::new(-0.34, 0.82, -0.24), Vec3::new(0.34, 1.56, 0.24), Rgb::STONE, MAT_STONE, 0.0);
                push_box_bounds(&mut tris, Vec3::new(-0.36, 1.12, -0.25), Vec3::new(0.36, 1.24, 0.25), Rgb::IRON, MAT_METAL, 0.0);
            } else {
                // Sleek gleaming silver broadsword
                push_box_bounds(&mut tris, Vec3::new(-0.048, 0.15, -0.016), Vec3::new(0.048, 0.90, 0.016), Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
                push_frustum_prism(&mut tris, Vec3::new(0.0, 0.90, 0.0), Vec3::new(0.0, 1.08, 0.0), 0.050, 0.0, 4, true, false, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
            }
        }
        WeaponMeshKind::BurialScythe => {
            // Trick Weapon #4: Curved hunter saber <-> Extended frost-edged siderite reaping scythe!
            if transformed {
                push_frustum_prism(&mut tris, Vec3::new(0.0, -0.58, 0.0), Vec3::new(0.0, 1.56, 0.0), 0.028, 0.026, 6, true, true, Rgb::ABYSS, MAT_METAL, 0.0);
                push_oriented_box_basis(&mut tris, Vec3::new(-0.06, 1.52, 0.0), Vec3::new(0.42, 1.64, 0.0), Vec3::Z, 0.050, 0.018, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
                push_oriented_box_basis(&mut tris, Vec3::new(0.42, 1.64, 0.0), Vec3::new(0.80, 1.40, 0.0), Vec3::Z, 0.042, 0.016, Rgb::PALE_FLAME, MAT_ICE, 0.85);
                push_frustum_prism(&mut tris, Vec3::new(0.80, 1.40, 0.0), Vec3::new(0.96, 1.12, 0.0), 0.038, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.25);
            } else {
                push_frustum_prism(&mut tris, Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.0, 0.10, 0.0), 0.024, 0.026, 6, true, true, Rgb::ABYSS, MAT_STONE, 0.0);
                push_oriented_box_basis(&mut tris, Vec3::new(0.0, 0.10, 0.0), Vec3::new(0.08, 0.56, 0.0), Vec3::Z, 0.042, 0.016, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
                push_frustum_prism(&mut tris, Vec3::new(0.08, 0.56, 0.0), Vec3::new(0.0, 1.02, 0.0), 0.044, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_ICE, 0.45);
            }
        }
        WeaponMeshKind::CalderaTwinEdge => {
            // Boss #3 (Ignis) & Trick Weapon #5: Volcanic Greatsword-Katana <-> Blazing Dual Opposing Twinblades!
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.32, 0.0), Vec3::new(0.0, 0.18, 0.0), 0.030, 0.032, 6, true, true, Rgb::ABYSS, MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.16, 0.15, -0.025), Vec3::new(0.16, 0.20, 0.025), Rgb::GOLD, MAT_METAL, 0.2);
            if transformed {
                // Double-ended twinblade blazing at BOTH ends!
                push_box_bounds(&mut tris, Vec3::new(-0.048, 0.20, -0.018), Vec3::new(0.048, 1.18, 0.018), Rgb::EMBER, MAT_EMISSIVE, 1.55);
                push_frustum_prism(&mut tris, Vec3::new(0.0, 1.18, 0.0), Vec3::new(0.0, 1.42, 0.0), 0.052, 0.0, 4, true, false, Rgb::GOLD, MAT_EMISSIVE, 1.8);
                push_box_bounds(&mut tris, Vec3::new(-0.048, -1.12, -0.018), Vec3::new(0.048, -0.32, 0.018), Rgb::EMBER, MAT_EMISSIVE, 1.55);
                push_frustum_prism(&mut tris, Vec3::new(0.0, -1.12, 0.0), Vec3::new(0.0, -1.36, 0.0), 0.052, 0.0, 4, true, false, Rgb::GOLD, MAT_EMISSIVE, 1.8);
            } else {
                // Single long molten obsidian odachi/greatsword
                push_box_bounds(&mut tris, Vec3::new(-0.058, 0.20, -0.020), Vec3::new(0.058, 1.32, 0.020), Rgb::ABYSS, MAT_METAL, 0.0);
                push_box_bounds(&mut tris, Vec3::new(0.035, 0.22, -0.022), Vec3::new(0.072, 1.30, 0.022), Rgb::EMBER, MAT_EMISSIVE, 1.4);
                push_frustum_prism(&mut tris, Vec3::new(0.0, 1.32, 0.0), Vec3::new(0.0, 1.58, 0.0), 0.062, 0.0, 4, true, false, Rgb::EMBER, MAT_EMISSIVE, 1.55);
            }
        }
        WeaponMeshKind::ThreadedIronCane => {
            // Trick Weapon #6: Sleek scholar cane-sword <-> Uncoiled serrated 6-link iron chain-whip!
            push_frustum_prism(&mut tris, Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.0, 0.10, 0.0), 0.024, 0.026, 6, true, true, Rgb::GOLD, MAT_POLISHED_METAL, 0.0);
            if transformed {
                let pts = [
                    Vec3::new(0.0, 0.10, 0.0),
                    Vec3::new(0.06, 0.48, 0.08),
                    Vec3::new(-0.07, 0.88, 0.18),
                    Vec3::new(0.09, 1.30, 0.24),
                    Vec3::new(-0.06, 1.72, 0.18),
                    Vec3::new(0.02, 2.15, 0.06),
                ];
                for i in 0..(pts.len() - 1) {
                    push_oriented_box(&mut tris, pts[i], pts[i + 1], 0.026, 0.014, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
                    push_octahedron(&mut tris, pts[i + 1], 0.042, 0.032, Rgb::BLOOD, MAT_METAL, 0.0);
                }
            } else {
                push_frustum_prism(&mut tris, Vec3::new(0.0, 0.10, 0.0), Vec3::new(0.0, 1.04, 0.0), 0.026, 0.016, 6, true, true, Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
            }
        }
    }

    tris
}

pub fn build_slash_ribbon(arc_points: &[Vec3], width: f32, color: Rgb) -> Vec<Triangle3D> {
    if arc_points.len() < 2 || !width.is_finite() || width <= 1e-4 {
        return Vec::new();
    }
    let width = sanitize_dim(width, 1e-4, 50.0, 0.0);

    let mut pts: Vec<Vec3> = Vec::with_capacity(arc_points.len());
    for &p in arc_points {
        if !p.is_finite() {
            continue;
        }
        if let Some(&last) = pts.last() {
            if last.distance_squared(p) < 1e-8 {
                continue;
            }
        }
        pts.push(p);
    }

    if pts.len() < 2 {
        return Vec::new();
    }

    let n = pts.len();
    let mut tris = Vec::with_capacity((n - 1) * 2);

    // Parallel-transport smooth side vector along arc tangents
    let tangent_at = |i: usize| -> Vec3 {
        if i == 0 {
            (pts[1] - pts[0]).normalize_or_zero()
        } else if i + 1 == n {
            (pts[n - 1] - pts[n - 2]).normalize_or_zero()
        } else {
            (pts[i + 1] - pts[i - 1]).normalize_or_zero()
        }
    };

    let t0 = tangent_at(0);
    if t0.length_squared() < 1e-6 {
        return Vec::new();
    }
    let seed_ref = if t0.y.abs() < 0.90 { Vec3::Y } else { Vec3::X };
    let mut prev_side = t0.cross(seed_ref).normalize_or_zero();
    if prev_side.length_squared() < 1e-6 {
        prev_side = Vec3::Z;
    }

    let mut left_edge = Vec::with_capacity(n);
    let mut right_edge = Vec::with_capacity(n);

    for i in 0..n {
        let u = i as f32 / (n - 1) as f32;
        let ti = tangent_at(i);
        let side = if ti.length_squared() >= 1e-6 {
            let proj = prev_side - ti * prev_side.dot(ti);
            if proj.length_squared() >= 1e-6 {
                proj.normalize()
            } else {
                let alt = if ti.y.abs() < 0.90 { Vec3::Y } else { Vec3::X };
                ti.cross(alt).normalize_or_zero()
            }
        } else {
            prev_side
        };
        prev_side = side;

        let taper = 0.20 + 0.80 * (u * PI).sin().max(0.15);
        let half_w = width * 0.5 * taper;
        left_edge.push(pts[i] - side * half_w);
        right_edge.push(pts[i] + side * half_w);
    }

    for i in 0..(n - 1) {
        let u = (i as f32 + 0.5) / (n - 1) as f32;
        let em = 0.40 + 0.85 * u;
        let col = color.scale(0.65 + 0.35 * u);
        push_quad(
            &mut tris,
            left_edge[i],
            right_edge[i],
            right_edge[i + 1],
            left_edge[i + 1],
            col,
            MAT_WEAPON_TRAIL,
            em,
            true,
        );
    }

    tris
}

// ============================================================================
// 4. Articulated Actors (Player, 6 Enemies, 3 Two-Phase Bosses)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ArmorMeshStyle {
    #[default]
    TatteredShroud = 0,
    AshenKnightPlate = 1,
    WeepingCryptRobes = 2,
    RustedSentinelMail = 3,
    BlackIronJuggernaut = 4,
    SepulcherLordRegalia = 5,
    PaleScholarRobes = 6,
    FrostfangIceplate = 7,
    CalderaObsidianPlate = 8,
}

impl ArmorMeshStyle {
    pub const ALL: [Self; 9] = [
        Self::TatteredShroud,
        Self::AshenKnightPlate,
        Self::WeepingCryptRobes,
        Self::RustedSentinelMail,
        Self::BlackIronJuggernaut,
        Self::SepulcherLordRegalia,
        Self::PaleScholarRobes,
        Self::FrostfangIceplate,
        Self::CalderaObsidianPlate,
    ];

    #[inline]
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::TatteredShroud,
            1 => Self::AshenKnightPlate,
            2 => Self::WeepingCryptRobes,
            3 => Self::RustedSentinelMail,
            4 => Self::BlackIronJuggernaut,
            5 => Self::SepulcherLordRegalia,
            6 => Self::PaleScholarRobes,
            7 => Self::FrostfangIceplate,
            _ => Self::CalderaObsidianPlate,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum WeaponAnimKind {
    #[default]
    StraightSword = 0,
    GreatswordSweep = 1,
    DaggerFlurry = 2,
    PolearmThrust = 3,
    PolearmReap = 4,
    GreatHammerSlam = 5,
    ArcaneCenser = 6,
    CrossbowAim = 7,
    WhipLash = 8,
    BowDraw = 9,
    TwinbladeFlurry = 10,
}

impl WeaponAnimKind {
    pub const ALL: [Self; 11] = [
        Self::StraightSword,
        Self::GreatswordSweep,
        Self::DaggerFlurry,
        Self::PolearmThrust,
        Self::PolearmReap,
        Self::GreatHammerSlam,
        Self::ArcaneCenser,
        Self::CrossbowAim,
        Self::WhipLash,
        Self::BowDraw,
        Self::TwinbladeFlurry,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActorPose {
    pub walk_phase: f32,
    pub attack_t: f32,
    pub guard: bool,
    pub roll_t: f32,
    pub stagger_t: f32,
    pub hit_flash: bool,
    pub phase2: bool,
    pub attack_combo: u8,
    pub has_shield: bool,
    pub resin_color: Option<Rgb>,
    pub armor_style: ArmorMeshStyle,
    pub weapon_anim: WeaponAnimKind,
    /// 0..=2 = Light combo 0..2, 3 = Heavy, 4 = Weapon Art.
    pub attack_kind_tag: u8,
    /// Normalized windup end in `[0.14, 0.52]` matching gameplay attack timing.
    pub windup_frac: f32,
    /// Normalized active window end in `[windup_frac + 0.12, 0.85]`.
    pub active_end_frac: f32,
    /// Active weapon weight (kg) scaling windup drag, torso lean, and follow-through recoil.
    pub weapon_weight: f32,
    /// 0 = Fast roll, 1 = Mid roll, 2 = Fat roll.
    pub roll_tier: u8,
    /// Whether a Bloodborne-style Trick Weapon is in its transformed state.
    pub weapon_transformed: bool,
    /// Hold-to-charge animation progress `[0.0, 1.0]` for charged weapon/bow/magic attacks.
    pub charge_t: f32,
    /// True when charging a magic spell (both hands channel a glowing orb).
    pub charge_is_magic: bool,
    /// Independent Left-Hand attack / Shield-Bash progress `[0.0, 1.0]`.
    pub left_attack_t: f32,
    /// Optional weapon rendered in the player's Left Hand for dual-wielding / Powerstance.
    pub left_weapon_mesh: Option<WeaponMeshKind>,
    /// Shield mesh style index `0..=6` matching `ShieldId`.
    pub shield_style: u8,
    /// Optional spell catalyst (`Some(0)` = Pale Glint Staff, `Some(1)` = Ember Ash Talisman) in Left Hand.
    pub left_catalyst_style: Option<u8>,
    /// Modular mix-and-match piece overrides (fall back to `armor_style` when `None`).
    pub head_style: Option<ArmorMeshStyle>,
    pub gloves_style: Option<ArmorMeshStyle>,
    pub legs_style: Option<ArmorMeshStyle>,
    pub boots_style: Option<ArmorMeshStyle>,
    /// Cosmetic Cape style `0..=9` matching `CapeId` (when `None`, renders default cloak for `armor_style`).
    pub cape_style: Option<u8>,
    /// Continuous world clock in seconds for animated fire/water/magma/void capes.
    pub anim_time: f32,
}

impl Default for ActorPose {
    fn default() -> Self {
        Self {
            walk_phase: 0.0,
            attack_t: 0.0,
            guard: false,
            roll_t: 0.0,
            stagger_t: 0.0,
            hit_flash: false,
            phase2: false,
            attack_combo: 0,
            has_shield: true,
            resin_color: None,
            armor_style: ArmorMeshStyle::TatteredShroud,
            weapon_anim: WeaponAnimKind::StraightSword,
            attack_kind_tag: 0,
            windup_frac: 0.28,
            active_end_frac: 0.65,
            weapon_weight: 4.5,
            roll_tier: 0,
            weapon_transformed: false,
            charge_t: 0.0,
            charge_is_magic: false,
            left_attack_t: 0.0,
            left_weapon_mesh: None,
            shield_style: 2,
            left_catalyst_style: None,
            head_style: None,
            gloves_style: None,
            legs_style: None,
            boots_style: None,
            cape_style: None,
            anim_time: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct PoseAngles {
    bob_y: f32,
    leg_swing: f32,
    torso_pitch: f32,
    torso_yaw: f32,
    r_arm_pitch: f32,
    r_arm_roll: f32,
    l_arm_pitch: f32,
    l_arm_roll: f32,
    weapon_pitch: f32,
    roll_crouch_y: f32,
    roll_pitch: f32,
}

fn compute_pose_angles(pose: &ActorPose) -> PoseAngles {
    let walk_phase = sanitize_phase(pose.walk_phase);
    let stride = walk_phase.sin();
    let bob_y = walk_phase.cos().abs() * 0.035;
    let leg_swing = stride * 0.45;

    let stagger = sanitize_unit(pose.stagger_t);
    let atk = sanitize_unit(pose.attack_t);

    // For downward-hanging arm vectors (0, -L, +z) transformed by Mat4::from_rotation_x(theta):
    //   theta > 0 swings backward (-Z), theta < 0 swings forward (+Z).
    // Windup (0..0.28) draws the arm back (+0.85 rad); strike (0.28..0.65) sweeps forward (-1.50 rad);
    // recovery (0.65..1.0) returns from -1.50 to 0.0.
    let swing_arc = if atk <= 0.001 {
        0.0
    } else if atk < 0.28 {
        0.85 * (atk / 0.28)
    } else if atk < 0.65 {
        0.85 - 2.35 * ((atk - 0.28) / 0.37)
    } else {
        -1.50 * (1.0 - (atk - 0.65) / 0.35)
    };

    let (atk_pitch, atk_yaw, atk_roll) = match pose.attack_combo % 3 {
        0 => (swing_arc * 0.72, -swing_arc * 0.45, -0.35 * (atk > 0.001) as u8 as f32),
        1 => (swing_arc * 0.58, swing_arc * 0.55, 0.38 * (atk > 0.001) as u8 as f32),
        _ => (swing_arc * 1.02, 0.0, 0.0),
    };

    // Counter-swing arms opposite legs: when stride > 0, right leg (-X) moves +Z so right arm swings -Z (+theta)
    let mut r_arm_pitch = stride * 0.35 + atk_pitch;
    let mut r_arm_roll = atk_roll;
    let mut l_arm_pitch = -stride * 0.35;
    let mut l_arm_roll = 0.0f32;
    let weapon_pitch = if atk > 0.001 { -atk_pitch * 1.22 } else { 0.0 };
    let mut torso_pitch = 0.08 * stride.abs() - stagger * 0.52;
    let torso_yaw = atk_yaw * 0.55;

    if pose.guard {
        l_arm_pitch = -1.05;
        l_arm_roll = -0.38;
        if atk <= 0.001 {
            r_arm_pitch = r_arm_pitch.min(-0.22);
        }
        torso_pitch += 0.12;
    }

    if stagger > 0.001 {
        r_arm_pitch -= stagger * 0.65;
        r_arm_roll -= stagger * 0.72;
        l_arm_pitch -= stagger * 0.55;
        l_arm_roll += stagger * 0.72;
    }

    let roll_t = sanitize_unit(pose.roll_t);
    let (roll_crouch_y, roll_pitch) = if roll_t > 0.001 {
        (-0.38 * (roll_t * PI).sin(), roll_t * TAU)
    } else {
        (0.0, 0.0)
    };

    PoseAngles {
        bob_y,
        leg_swing,
        torso_pitch,
        torso_yaw,
        r_arm_pitch,
        r_arm_roll,
        l_arm_pitch,
        l_arm_roll,
        weapon_pitch,
        roll_crouch_y,
        roll_pitch,
    }
}

fn append_weapon_in_socket(
    out: &mut Vec<Triangle3D>,
    weapon: WeaponMeshKind,
    socket: Mat4,
    scale: f32,
    resin_color: Option<Rgb>,
) {
    append_weapon_in_socket_ex(out, weapon, false, socket, scale, resin_color);
}

fn append_weapon_in_socket_ex(
    out: &mut Vec<Triangle3D>,
    weapon: WeaponMeshKind,
    transformed: bool,
    socket: Mat4,
    scale: f32,
    resin_color: Option<Rgb>,
) {
    let mut w_tris = build_weapon_mesh_transformed(weapon, transformed);
    if let Some(rc) = resin_color {
        for tri in &mut w_tris {
            if tri.material == MAT_METAL || tri.material == MAT_POLISHED_METAL || tri.material == MAT_ICE {
                tri.color = tri.color.lerp(rc, 0.55);
                tri.emissive = (tri.emissive + 0.45).min(2.5);
            }
        }
    }
    let mat = socket * Mat4::from_scale(Vec3::splat(scale));
    transform_mesh(&mut w_tris, mat);
    out.extend(w_tris);
}

fn wrap_roll_if_needed(tris: &mut [Triangle3D], angles: &PoseAngles, center_y: f32) {
    if angles.roll_pitch.abs() > 1e-4 {
        let m = Mat4::from_translation(Vec3::new(0.0, center_y + angles.roll_crouch_y, 0.0))
            * Mat4::from_rotation_x(angles.roll_pitch)
            * Mat4::from_translation(Vec3::new(0.0, -center_y, 0.0));
        transform_mesh(tris, m);
    }
}

#[derive(Debug, Clone, Copy)]
struct PlayerRigPose {
    hip_drop: f32,
    step_z: f32,
    torso_pitch: f32,
    torso_yaw: f32,
    torso_roll: f32,
    r_pitch: f32,
    r_yaw: f32,
    r_roll: f32,
    r_elbow_bend: f32,
    w_pitch: f32,
    w_yaw: f32,
    w_roll: f32,
    l_pitch: f32,
    l_roll: f32,
    l_elbow_bend: f32,
    two_handed: bool,
    offhand_grip_local: Vec3,
    roll_crouch_y: f32,
    roll_pitch: f32,
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn lerpf(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Solves a 2-bone limb joint `(shoulder -> elbow -> hand)` reaching toward `target`
/// with pole vector `pole_hint` controlling elbow bend direction.
fn solve_two_bone_elbow(
    root: Vec3,
    target: Vec3,
    len1: f32,
    len2: f32,
    pole_hint: Vec3,
) -> (Vec3, Vec3) {
    let to_t = target - root;
    let raw_d = to_t.length();
    if !raw_d.is_finite() || raw_d < 1e-4 {
        let elbow = root + Vec3::new(0.0, -len1, 0.0);
        return (elbow, elbow + Vec3::new(0.0, -len2, 0.0));
    }
    let dir = to_t / raw_d;
    let max_reach = (len1 + len2) * 0.995;
    let min_reach = (len1 - len2).abs().max(0.06);
    let d = raw_d.clamp(min_reach, max_reach);
    let end = root + dir * d;

    let cos_a = ((len1 * len1 + d * d - len2 * len2) / (2.0 * len1 * d)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

    let mut bend = pole_hint - dir * pole_hint.dot(dir);
    if bend.length_squared() < 1e-6 {
        bend = Vec3::new(1.0, -0.4, 0.0);
        bend -= dir * bend.dot(dir);
    }
    let bend_dir = bend.normalize_or_zero();
    let elbow = root + dir * (len1 * cos_a) + bend_dir * (len1 * sin_a);
    (elbow, end)
}

#[derive(Debug, Clone, Copy)]
struct SwingKeyframe {
    hip_drop: f32,
    step_z: f32,
    torso_pitch: f32,
    torso_yaw: f32,
    torso_roll: f32,
    r_pitch: f32,
    r_yaw: f32,
    r_roll: f32,
    r_elbow: f32,
    w_pitch: f32,
    w_yaw: f32,
    w_roll: f32,
}

impl SwingKeyframe {
    #[inline]
    fn lerp(self, o: Self, t: f32) -> Self {
        Self {
            hip_drop: lerpf(self.hip_drop, o.hip_drop, t),
            step_z: lerpf(self.step_z, o.step_z, t),
            torso_pitch: lerpf(self.torso_pitch, o.torso_pitch, t),
            torso_yaw: lerpf(self.torso_yaw, o.torso_yaw, t),
            torso_roll: lerpf(self.torso_roll, o.torso_roll, t),
            r_pitch: lerpf(self.r_pitch, o.r_pitch, t),
            r_yaw: lerpf(self.r_yaw, o.r_yaw, t),
            r_roll: lerpf(self.r_roll, o.r_roll, t),
            r_elbow: lerpf(self.r_elbow, o.r_elbow, t),
            w_pitch: lerpf(self.w_pitch, o.w_pitch, t),
            w_yaw: lerpf(self.w_yaw, o.w_yaw, t),
            w_roll: lerpf(self.w_roll, o.w_roll, t),
        }
    }
}

fn weapon_idle_keyframe(style: WeaponAnimKind, weight_norm: f32) -> (SwingKeyframe, bool, Vec3) {
    match style {
        WeaponAnimKind::StraightSword => (
            SwingKeyframe {
                hip_drop: 0.0,
                step_z: 0.0,
                torso_pitch: 0.05,
                torso_yaw: -0.10,
                torso_roll: 0.0,
                r_pitch: -0.24,
                r_yaw: -0.10,
                r_roll: -0.18,
                r_elbow: 0.62,
                w_pitch: 0.72,
                w_yaw: -0.22,
                w_roll: -0.12,
            },
            false,
            Vec3::new(0.0, 0.14, 0.0),
        ),
        WeaponAnimKind::GreatswordSweep => (
            // Iconic Souls two-handed shoulder rest: blade leans back over right shoulder
            SwingKeyframe {
                hip_drop: -0.02 - weight_norm * 0.02,
                step_z: 0.0,
                torso_pitch: 0.07,
                torso_yaw: -0.14,
                torso_roll: -0.04,
                r_pitch: -0.42,
                r_yaw: -0.18,
                r_roll: -0.22,
                r_elbow: 1.24,
                w_pitch: -0.56,
                w_yaw: -0.28,
                w_roll: -0.22,
            },
            true,
            Vec3::new(0.0, 0.24, 0.0),
        ),
        WeaponAnimKind::DaggerFlurry => (
            // Low predatory assassin stance
            SwingKeyframe {
                hip_drop: -0.08,
                step_z: 0.04,
                torso_pitch: 0.18,
                torso_yaw: -0.18,
                torso_roll: 0.0,
                r_pitch: -0.34,
                r_yaw: -0.14,
                r_roll: -0.24,
                r_elbow: 0.92,
                w_pitch: 1.18,
                w_yaw: -0.28,
                w_roll: 0.18,
            },
            false,
            Vec3::new(0.0, 0.10, 0.0),
        ),
        WeaponAnimKind::PolearmThrust => (
            // Two-handed diagonal braced spear guard
            SwingKeyframe {
                hip_drop: -0.03,
                step_z: 0.02,
                torso_pitch: 0.08,
                torso_yaw: -0.22,
                torso_roll: 0.0,
                r_pitch: -0.22,
                r_yaw: -0.14,
                r_roll: -0.16,
                r_elbow: 0.78,
                w_pitch: 1.08,
                w_yaw: 0.26,
                w_roll: 0.08,
            },
            true,
            Vec3::new(0.0, 0.46, 0.0),
        ),
        WeaponAnimKind::PolearmReap => (
            // Sweeping two-handed gravekeeper scythe guard
            SwingKeyframe {
                hip_drop: -0.03,
                step_z: 0.0,
                torso_pitch: 0.08,
                torso_yaw: -0.16,
                torso_roll: -0.04,
                r_pitch: -0.32,
                r_yaw: -0.22,
                r_roll: -0.24,
                r_elbow: 0.88,
                w_pitch: 0.42,
                w_yaw: -0.38,
                w_roll: -0.34,
            },
            true,
            Vec3::new(0.0, 0.44, 0.0),
        ),
        WeaponAnimKind::GreatHammerSlam => (
            // Colossal two-handed low diagonal heavy carry
            SwingKeyframe {
                hip_drop: -0.05 - weight_norm * 0.03,
                step_z: 0.0,
                torso_pitch: 0.12 + weight_norm * 0.04,
                torso_yaw: -0.18,
                torso_roll: -0.06,
                r_pitch: -0.28,
                r_yaw: -0.22,
                r_roll: -0.26,
                r_elbow: 0.74,
                w_pitch: -0.32,
                w_yaw: -0.45,
                w_roll: -0.40,
            },
            true,
            Vec3::new(0.0, 0.42, 0.0),
        ),
        WeaponAnimKind::ArcaneCenser => (
            // Raised ritual lantern/censer swing guard
            SwingKeyframe {
                hip_drop: 0.0,
                step_z: 0.0,
                torso_pitch: 0.04,
                torso_yaw: -0.08,
                torso_roll: 0.0,
                r_pitch: -0.68,
                r_yaw: -0.12,
                r_roll: -0.14,
                r_elbow: 0.65,
                w_pitch: 0.55,
                w_yaw: -0.10,
                w_roll: 0.0,
            },
            false,
            Vec3::new(0.0, 0.15, 0.0),
        ),
        WeaponAnimKind::CrossbowAim => (
            // Two-handed raised arbalest sightline
            SwingKeyframe {
                hip_drop: -0.03,
                step_z: 0.02,
                torso_pitch: 0.06,
                torso_yaw: -0.14,
                torso_roll: 0.0,
                r_pitch: -0.82,
                r_yaw: 0.08,
                r_roll: 0.04,
                r_elbow: 0.62,
                w_pitch: 1.54,
                w_yaw: 0.0,
                w_roll: 0.0,
            },
            true,
            Vec3::new(0.0, 0.0, 0.24),
        ),
        WeaponAnimKind::WhipLash => (
            // Coiled whip-fighter stance: hip low, whip angled behind shoulder
            SwingKeyframe {
                hip_drop: -0.05,
                step_z: 0.03,
                torso_pitch: 0.10,
                torso_yaw: -0.22,
                torso_roll: -0.06,
                r_pitch: -0.35,
                r_yaw: -0.28,
                r_roll: -0.30,
                r_elbow: 0.85,
                w_pitch: 0.20,
                w_yaw: -0.40,
                w_roll: -0.25,
            },
            false,
            Vec3::new(0.0, 0.10, 0.0),
        ),
        WeaponAnimKind::BowDraw => (
            // Sideways archer stance with bow upright and offhand ready on bowstring
            SwingKeyframe {
                hip_drop: -0.04 - weight_norm * 0.04,
                step_z: 0.04,
                torso_pitch: 0.06,
                torso_yaw: -0.45,
                torso_roll: 0.0,
                r_pitch: -1.18,
                r_yaw: 0.18,
                r_roll: -0.08,
                r_elbow: 0.25,
                w_pitch: 0.08,
                w_yaw: 0.35,
                w_roll: 0.0,
            },
            true,
            Vec3::new(0.0, 0.02, -0.18),
        ),
        WeaponAnimKind::TwinbladeFlurry => (
            // Low martial twirling twinblade stance
            SwingKeyframe {
                hip_drop: -0.06,
                step_z: 0.04,
                torso_pitch: 0.14,
                torso_yaw: -0.24,
                torso_roll: -0.06,
                r_pitch: -0.55,
                r_yaw: -0.20,
                r_roll: -0.35,
                r_elbow: 0.80,
                w_pitch: 0.85,
                w_yaw: -0.42,
                w_roll: -0.55,
            },
            true,
            Vec3::new(0.0, -0.10, 0.0),
        ),
    }
}

/// Returns `(windup, strike_mid, follow_through)` keyframes for a specific weapon style
/// and attack kind tag (`0=Light0, 1=Light1, 2=Light2, 3=Heavy, 4=WeaponArt`).
fn weapon_attack_keyframes(
    style: WeaponAnimKind,
    attack_tag: u8,
    weight_norm: f32,
) -> (SwingKeyframe, SwingKeyframe, SwingKeyframe) {
    let w_lean = weight_norm * 0.10;
    match style {
        WeaponAnimKind::StraightSword => match attack_tag {
            0 => (
                // Light 0: Diagonal High-Right -> Low-Left slash
                SwingKeyframe {
                    hip_drop: -0.04,
                    step_z: -0.05,
                    torso_pitch: -0.06,
                    torso_yaw: -0.58,
                    torso_roll: -0.10,
                    r_pitch: -1.45,
                    r_yaw: -0.72,
                    r_roll: -0.62,
                    r_elbow: 1.05,
                    w_pitch: 0.45,
                    w_yaw: -1.25,
                    w_roll: -0.78,
                },
                SwingKeyframe {
                    hip_drop: -0.08,
                    step_z: 0.14,
                    torso_pitch: 0.16,
                    torso_yaw: 0.12,
                    torso_roll: 0.06,
                    r_pitch: -1.18,
                    r_yaw: 0.08,
                    r_roll: 0.12,
                    r_elbow: 0.22,
                    w_pitch: 1.58,
                    w_yaw: 0.06,
                    w_roll: 0.65,
                },
                SwingKeyframe {
                    hip_drop: -0.09,
                    step_z: 0.18,
                    torso_pitch: 0.20,
                    torso_yaw: 0.56,
                    torso_roll: 0.14,
                    r_pitch: -0.82,
                    r_yaw: 0.62,
                    r_roll: 0.58,
                    r_elbow: 0.34,
                    w_pitch: 1.72,
                    w_yaw: 0.68,
                    w_roll: 0.92,
                },
            ),
            1 => (
                // Light 1: Backhand Low-Left -> High-Right upward cross-slash
                SwingKeyframe {
                    hip_drop: -0.08,
                    step_z: -0.04,
                    torso_pitch: 0.12,
                    torso_yaw: 0.64,
                    torso_roll: 0.12,
                    r_pitch: -0.72,
                    r_yaw: 0.72,
                    r_roll: 0.68,
                    r_elbow: 0.95,
                    w_pitch: 1.78,
                    w_yaw: 1.15,
                    w_roll: 1.05,
                },
                SwingKeyframe {
                    hip_drop: -0.05,
                    step_z: 0.15,
                    torso_pitch: 0.06,
                    torso_yaw: -0.06,
                    torso_roll: -0.04,
                    r_pitch: -1.25,
                    r_yaw: -0.05,
                    r_roll: -0.10,
                    r_elbow: 0.20,
                    w_pitch: 1.48,
                    w_yaw: -0.08,
                    w_roll: -0.62,
                },
                SwingKeyframe {
                    hip_drop: -0.04,
                    step_z: 0.16,
                    torso_pitch: -0.04,
                    torso_yaw: -0.54,
                    torso_roll: -0.12,
                    r_pitch: -1.48,
                    r_yaw: -0.58,
                    r_roll: -0.52,
                    r_elbow: 0.32,
                    w_pitch: 1.18,
                    w_yaw: -0.64,
                    w_roll: -0.88,
                },
            ),
            2 => (
                // Light 2: Stepped overhead-diagonal finishing cleave
                SwingKeyframe {
                    hip_drop: 0.02,
                    step_z: -0.06,
                    torso_pitch: -0.14,
                    torso_yaw: -0.34,
                    torso_roll: -0.08,
                    r_pitch: -2.05,
                    r_yaw: -0.30,
                    r_roll: -0.22,
                    r_elbow: 0.55,
                    w_pitch: -0.20,
                    w_yaw: -0.28,
                    w_roll: -0.18,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.20,
                    torso_pitch: 0.18,
                    torso_yaw: 0.14,
                    torso_roll: 0.04,
                    r_pitch: -1.32,
                    r_yaw: 0.10,
                    r_roll: 0.10,
                    r_elbow: 0.16,
                    w_pitch: 1.56,
                    w_yaw: 0.14,
                    w_roll: 0.24,
                },
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: 0.22,
                    torso_pitch: 0.26,
                    torso_yaw: 0.42,
                    torso_roll: 0.10,
                    r_pitch: -0.78,
                    r_yaw: 0.38,
                    r_roll: 0.32,
                    r_elbow: 0.26,
                    w_pitch: 2.02,
                    w_yaw: 0.42,
                    w_roll: 0.42,
                },
            ),
            _ => (
                // Heavy: Coiled hip draw-back -> explosive forward piercing thrust lunge
                SwingKeyframe {
                    hip_drop: -0.11,
                    step_z: -0.12,
                    torso_pitch: 0.10,
                    torso_yaw: -0.58,
                    torso_roll: -0.08,
                    r_pitch: 0.32,
                    r_yaw: -0.35,
                    r_roll: -0.18,
                    r_elbow: 1.35,
                    w_pitch: 1.52,
                    w_yaw: -0.22,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.13,
                    step_z: 0.26,
                    torso_pitch: 0.22,
                    torso_yaw: 0.16,
                    torso_roll: 0.0,
                    r_pitch: -1.46,
                    r_yaw: 0.06,
                    r_roll: 0.04,
                    r_elbow: 0.04,
                    w_pitch: 1.58,
                    w_yaw: 0.02,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: 0.30,
                    torso_pitch: 0.25,
                    torso_yaw: 0.22,
                    torso_roll: 0.04,
                    r_pitch: -1.42,
                    r_yaw: 0.10,
                    r_roll: 0.08,
                    r_elbow: 0.12,
                    w_pitch: 1.62,
                    w_yaw: 0.05,
                    w_roll: 0.0,
                },
            ),
        },

        WeaponAnimKind::GreatswordSweep => match attack_tag {
            0 => (
                // Light 0: Weighty 165-deg right-to-left two-handed horizontal cleave
                SwingKeyframe {
                    hip_drop: -0.07,
                    step_z: -0.10,
                    torso_pitch: 0.02,
                    torso_yaw: -0.88,
                    torso_roll: -0.14,
                    r_pitch: -1.05,
                    r_yaw: -0.92,
                    r_roll: -0.68,
                    r_elbow: 0.96,
                    w_pitch: 1.28,
                    w_yaw: -1.68,
                    w_roll: -1.35,
                },
                SwingKeyframe {
                    hip_drop: -0.11,
                    step_z: 0.16,
                    torso_pitch: 0.18 + w_lean,
                    torso_yaw: 0.08,
                    torso_roll: 0.04,
                    r_pitch: -1.24,
                    r_yaw: 0.05,
                    r_roll: 0.05,
                    r_elbow: 0.16,
                    w_pitch: 1.56,
                    w_yaw: 0.08,
                    w_roll: 1.42,
                },
                SwingKeyframe {
                    hip_drop: -0.15,
                    step_z: 0.22,
                    torso_pitch: 0.24 + w_lean,
                    torso_yaw: 0.92,
                    torso_roll: 0.18,
                    r_pitch: -0.88,
                    r_yaw: 0.82,
                    r_roll: 0.62,
                    r_elbow: 0.34,
                    w_pitch: 1.72,
                    w_yaw: 1.42,
                    w_roll: 1.50,
                },
            ),
            1 => (
                // Light 1: Momentum-carrying reverse left-to-right colossal sweep
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: -0.08,
                    torso_pitch: 0.16,
                    torso_yaw: 0.88,
                    torso_roll: 0.16,
                    r_pitch: -0.85,
                    r_yaw: 0.86,
                    r_roll: 0.68,
                    r_elbow: 0.92,
                    w_pitch: 1.68,
                    w_yaw: 1.52,
                    w_roll: 1.45,
                },
                SwingKeyframe {
                    hip_drop: -0.08,
                    step_z: 0.18,
                    torso_pitch: 0.12 + w_lean,
                    torso_yaw: -0.05,
                    torso_roll: -0.04,
                    r_pitch: -1.26,
                    r_yaw: -0.06,
                    r_roll: -0.08,
                    r_elbow: 0.16,
                    w_pitch: 1.48,
                    w_yaw: -0.08,
                    w_roll: -1.40,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.20,
                    torso_pitch: 0.06,
                    torso_yaw: -0.84,
                    torso_roll: -0.16,
                    r_pitch: -1.16,
                    r_yaw: -0.78,
                    r_roll: -0.58,
                    r_elbow: 0.38,
                    w_pitch: 1.18,
                    w_yaw: -1.36,
                    w_roll: -1.45,
                },
            ),
            _ => (
                // Light 2 / Heavy / Pale Flame Art: Towering overhead guillotine chop
                SwingKeyframe {
                    hip_drop: 0.04,
                    step_z: -0.10,
                    torso_pitch: -0.20 - w_lean * 0.5,
                    torso_yaw: -0.16,
                    torso_roll: -0.04,
                    r_pitch: -2.12,
                    r_yaw: -0.12,
                    r_roll: -0.08,
                    r_elbow: 0.52,
                    w_pitch: -0.24,
                    w_yaw: -0.10,
                    w_roll: -0.06,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.22,
                    torso_pitch: 0.18 + w_lean,
                    torso_yaw: 0.04,
                    torso_roll: 0.0,
                    r_pitch: -1.36,
                    r_yaw: 0.04,
                    r_roll: 0.02,
                    r_elbow: 0.12,
                    w_pitch: 1.54,
                    w_yaw: 0.04,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.20 - w_lean * 0.4,
                    step_z: 0.26,
                    torso_pitch: 0.36 + w_lean,
                    torso_yaw: 0.12,
                    torso_roll: 0.04,
                    r_pitch: -0.56,
                    r_yaw: 0.10,
                    r_roll: 0.08,
                    r_elbow: 0.18,
                    w_pitch: 2.34,
                    w_yaw: 0.08,
                    w_roll: 0.06,
                },
            ),
        },

        WeaponAnimKind::DaggerFlurry => match attack_tag {
            0 => (
                // Rapid darting slash right -> left
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: -0.02,
                    torso_pitch: 0.16,
                    torso_yaw: -0.56,
                    torso_roll: -0.08,
                    r_pitch: -1.05,
                    r_yaw: -0.62,
                    r_roll: -0.45,
                    r_elbow: 1.12,
                    w_pitch: 1.10,
                    w_yaw: -0.95,
                    w_roll: -0.65,
                },
                SwingKeyframe {
                    hip_drop: -0.13,
                    step_z: 0.16,
                    torso_pitch: 0.24,
                    torso_yaw: 0.22,
                    torso_roll: 0.08,
                    r_pitch: -1.24,
                    r_yaw: 0.24,
                    r_roll: 0.24,
                    r_elbow: 0.18,
                    w_pitch: 1.58,
                    w_yaw: 0.26,
                    w_roll: 0.72,
                },
                SwingKeyframe {
                    hip_drop: -0.12,
                    step_z: 0.18,
                    torso_pitch: 0.22,
                    torso_yaw: 0.62,
                    torso_roll: 0.12,
                    r_pitch: -0.92,
                    r_yaw: 0.64,
                    r_roll: 0.48,
                    r_elbow: 0.45,
                    w_pitch: 1.66,
                    w_yaw: 0.78,
                    w_roll: 0.90,
                },
            ),
            1 => (
                // Snappy reverse-grip cross-rip
                SwingKeyframe {
                    hip_drop: -0.12,
                    step_z: 0.0,
                    torso_pitch: 0.20,
                    torso_yaw: 0.64,
                    torso_roll: 0.10,
                    r_pitch: -0.88,
                    r_yaw: 0.68,
                    r_roll: 0.54,
                    r_elbow: 1.05,
                    w_pitch: 1.62,
                    w_yaw: 1.02,
                    w_roll: 1.10,
                },
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: 0.18,
                    torso_pitch: 0.22,
                    torso_yaw: -0.18,
                    torso_roll: -0.06,
                    r_pitch: -1.28,
                    r_yaw: -0.18,
                    r_roll: -0.22,
                    r_elbow: 0.16,
                    w_pitch: 1.50,
                    w_yaw: -0.22,
                    w_roll: -0.78,
                },
                SwingKeyframe {
                    hip_drop: -0.11,
                    step_z: 0.20,
                    torso_pitch: 0.18,
                    torso_yaw: -0.60,
                    torso_roll: -0.12,
                    r_pitch: -1.16,
                    r_yaw: -0.62,
                    r_roll: -0.48,
                    r_elbow: 0.42,
                    w_pitch: 1.32,
                    w_yaw: -0.74,
                    w_roll: -0.92,
                },
            ),
            2 => (
                // Spinning double-cut flourish
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: -0.04,
                    torso_pitch: 0.20,
                    torso_yaw: -0.92,
                    torso_roll: -0.14,
                    r_pitch: -1.12,
                    r_yaw: -0.86,
                    r_roll: -0.60,
                    r_elbow: 0.90,
                    w_pitch: 1.40,
                    w_yaw: -1.30,
                    w_roll: -1.10,
                },
                SwingKeyframe {
                    hip_drop: -0.16,
                    step_z: 0.22,
                    torso_pitch: 0.26,
                    torso_yaw: 0.16,
                    torso_roll: 0.08,
                    r_pitch: -1.34,
                    r_yaw: 0.18,
                    r_roll: 0.18,
                    r_elbow: 0.12,
                    w_pitch: 1.56,
                    w_yaw: 0.18,
                    w_roll: 1.05,
                },
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: 0.24,
                    torso_pitch: 0.22,
                    torso_yaw: 0.88,
                    torso_roll: 0.16,
                    r_pitch: -0.98,
                    r_yaw: 0.82,
                    r_roll: 0.56,
                    r_elbow: 0.36,
                    w_pitch: 1.62,
                    w_yaw: 1.15,
                    w_roll: 1.20,
                },
            ),
            _ => (
                // Heavy / Shadowstep Lunge: deep crouched shadow-pierce thrust
                SwingKeyframe {
                    hip_drop: -0.20,
                    step_z: -0.10,
                    torso_pitch: 0.26,
                    torso_yaw: -0.52,
                    torso_roll: -0.08,
                    r_pitch: 0.24,
                    r_yaw: -0.32,
                    r_roll: -0.18,
                    r_elbow: 1.32,
                    w_pitch: 1.55,
                    w_yaw: -0.18,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.22,
                    step_z: 0.34,
                    torso_pitch: 0.34,
                    torso_yaw: 0.12,
                    torso_roll: 0.0,
                    r_pitch: -1.52,
                    r_yaw: 0.04,
                    r_roll: 0.02,
                    r_elbow: 0.02,
                    w_pitch: 1.58,
                    w_yaw: 0.02,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.18,
                    step_z: 0.32,
                    torso_pitch: 0.30,
                    torso_yaw: 0.16,
                    torso_roll: 0.04,
                    r_pitch: -1.42,
                    r_yaw: 0.08,
                    r_roll: 0.06,
                    r_elbow: 0.14,
                    w_pitch: 1.62,
                    w_yaw: 0.04,
                    w_roll: 0.0,
                },
            ),
        },

        WeaponAnimKind::PolearmThrust => match attack_tag {
            0 | 1 => (
                // Two-handed hip draw-back -> explosive long-range straight spear jab
                SwingKeyframe {
                    hip_drop: -0.06,
                    step_z: -0.12,
                    torso_pitch: 0.08,
                    torso_yaw: -0.46,
                    torso_roll: -0.04,
                    r_pitch: 0.42,
                    r_yaw: -0.24,
                    r_roll: -0.12,
                    r_elbow: 1.38,
                    w_pitch: 1.54,
                    w_yaw: -0.08,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.09,
                    step_z: 0.24,
                    torso_pitch: 0.18,
                    torso_yaw: 0.14,
                    torso_roll: 0.0,
                    r_pitch: -1.48,
                    r_yaw: 0.04,
                    r_roll: 0.0,
                    r_elbow: 0.04,
                    w_pitch: 1.57,
                    w_yaw: 0.0,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.08,
                    step_z: 0.26,
                    torso_pitch: 0.18,
                    torso_yaw: 0.18,
                    torso_roll: 0.02,
                    r_pitch: -1.40,
                    r_yaw: 0.06,
                    r_roll: 0.02,
                    r_elbow: 0.14,
                    w_pitch: 1.60,
                    w_yaw: 0.02,
                    w_roll: 0.0,
                },
            ),
            2 => (
                // Wide horizontal polearm knockback sweep
                SwingKeyframe {
                    hip_drop: -0.06,
                    step_z: -0.06,
                    torso_pitch: 0.08,
                    torso_yaw: -0.78,
                    torso_roll: -0.10,
                    r_pitch: -0.96,
                    r_yaw: -0.82,
                    r_roll: -0.52,
                    r_elbow: 0.84,
                    w_pitch: 1.48,
                    w_yaw: -1.45,
                    w_roll: -1.20,
                },
                SwingKeyframe {
                    hip_drop: -0.09,
                    step_z: 0.16,
                    torso_pitch: 0.16,
                    torso_yaw: 0.10,
                    torso_roll: 0.04,
                    r_pitch: -1.24,
                    r_yaw: 0.08,
                    r_roll: 0.08,
                    r_elbow: 0.18,
                    w_pitch: 1.55,
                    w_yaw: 0.08,
                    w_roll: 1.25,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.20,
                    torso_pitch: 0.18,
                    torso_yaw: 0.78,
                    torso_roll: 0.12,
                    r_pitch: -0.94,
                    r_yaw: 0.74,
                    r_roll: 0.50,
                    r_elbow: 0.36,
                    w_pitch: 1.64,
                    w_yaw: 1.28,
                    w_roll: 1.32,
                },
            ),
            _ => (
                // Heavy charging impale
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: -0.16,
                    torso_pitch: 0.14,
                    torso_yaw: -0.58,
                    torso_roll: -0.06,
                    r_pitch: 0.56,
                    r_yaw: -0.32,
                    r_roll: -0.14,
                    r_elbow: 1.44,
                    w_pitch: 1.54,
                    w_yaw: -0.10,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.16,
                    step_z: 0.36,
                    torso_pitch: 0.26,
                    torso_yaw: 0.20,
                    torso_roll: 0.02,
                    r_pitch: -1.52,
                    r_yaw: 0.04,
                    r_roll: 0.0,
                    r_elbow: 0.02,
                    w_pitch: 1.58,
                    w_yaw: 0.0,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: 0.34,
                    torso_pitch: 0.24,
                    torso_yaw: 0.24,
                    torso_roll: 0.04,
                    r_pitch: -1.44,
                    r_yaw: 0.06,
                    r_roll: 0.02,
                    r_elbow: 0.12,
                    w_pitch: 1.62,
                    w_yaw: 0.02,
                    w_roll: 0.0,
                },
            ),
        },

        WeaponAnimKind::PolearmReap => match attack_tag {
            0 => (
                // Wide reaping crescent sweep right -> left
                SwingKeyframe {
                    hip_drop: -0.05,
                    step_z: -0.08,
                    torso_pitch: 0.04,
                    torso_yaw: -0.84,
                    torso_roll: -0.12,
                    r_pitch: -1.24,
                    r_yaw: -0.88,
                    r_roll: -0.58,
                    r_elbow: 0.88,
                    w_pitch: 1.24,
                    w_yaw: -1.55,
                    w_roll: -1.15,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.16,
                    torso_pitch: 0.18,
                    torso_yaw: 0.08,
                    torso_roll: 0.04,
                    r_pitch: -1.26,
                    r_yaw: 0.08,
                    r_roll: 0.08,
                    r_elbow: 0.18,
                    w_pitch: 1.54,
                    w_yaw: 0.08,
                    w_roll: 1.15,
                },
                SwingKeyframe {
                    hip_drop: -0.12,
                    step_z: 0.20,
                    torso_pitch: 0.22,
                    torso_yaw: 0.86,
                    torso_roll: 0.14,
                    r_pitch: -0.88,
                    r_yaw: 0.82,
                    r_roll: 0.58,
                    r_elbow: 0.36,
                    w_pitch: 1.68,
                    w_yaw: 1.38,
                    w_roll: 1.35,
                },
            ),
            1 => (
                // Reverse sweeping reap left -> right
                SwingKeyframe {
                    hip_drop: -0.09,
                    step_z: -0.06,
                    torso_pitch: 0.14,
                    torso_yaw: 0.84,
                    torso_roll: 0.14,
                    r_pitch: -0.88,
                    r_yaw: 0.82,
                    r_roll: 0.58,
                    r_elbow: 0.88,
                    w_pitch: 1.62,
                    w_yaw: 1.42,
                    w_roll: 1.30,
                },
                SwingKeyframe {
                    hip_drop: -0.08,
                    step_z: 0.16,
                    torso_pitch: 0.12,
                    torso_yaw: -0.06,
                    torso_roll: -0.04,
                    r_pitch: -1.26,
                    r_yaw: -0.06,
                    r_roll: -0.08,
                    r_elbow: 0.18,
                    w_pitch: 1.48,
                    w_yaw: -0.06,
                    w_roll: -1.15,
                },
                SwingKeyframe {
                    hip_drop: -0.08,
                    step_z: 0.18,
                    torso_pitch: 0.06,
                    torso_yaw: -0.80,
                    torso_roll: -0.14,
                    r_pitch: -1.20,
                    r_yaw: -0.76,
                    r_roll: -0.54,
                    r_elbow: 0.36,
                    w_pitch: 1.18,
                    w_yaw: -1.28,
                    w_roll: -1.28,
                },
            ),
            _ => (
                // High hooked overhead downward reap
                SwingKeyframe {
                    hip_drop: 0.02,
                    step_z: -0.08,
                    torso_pitch: -0.16,
                    torso_yaw: -0.20,
                    torso_roll: -0.06,
                    r_pitch: -2.08,
                    r_yaw: -0.20,
                    r_roll: -0.14,
                    r_elbow: 0.54,
                    w_pitch: -0.22,
                    w_yaw: -0.16,
                    w_roll: -0.10,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.22,
                    torso_pitch: 0.18,
                    torso_yaw: 0.08,
                    torso_roll: 0.02,
                    r_pitch: -1.36,
                    r_yaw: 0.06,
                    r_roll: 0.04,
                    r_elbow: 0.14,
                    w_pitch: 1.56,
                    w_yaw: 0.06,
                    w_roll: 0.04,
                },
                SwingKeyframe {
                    hip_drop: -0.18,
                    step_z: 0.24,
                    torso_pitch: 0.32,
                    torso_yaw: 0.18,
                    torso_roll: 0.06,
                    r_pitch: -0.64,
                    r_yaw: 0.16,
                    r_roll: 0.12,
                    r_elbow: 0.24,
                    w_pitch: 2.22,
                    w_yaw: 0.14,
                    w_roll: 0.10,
                },
            ),
        },

        WeaponAnimKind::GreatHammerSlam => match attack_tag {
            0 => (
                // Light 0: Heavy two-handed low-right side heave sweeping across
                SwingKeyframe {
                    hip_drop: -0.14,
                    step_z: -0.12,
                    torso_pitch: 0.16,
                    torso_yaw: -0.96,
                    torso_roll: -0.18,
                    r_pitch: -0.64,
                    r_yaw: -0.96,
                    r_roll: -0.74,
                    r_elbow: 0.94,
                    w_pitch: 1.66,
                    w_yaw: -1.72,
                    w_roll: -1.42,
                },
                SwingKeyframe {
                    hip_drop: -0.12,
                    step_z: 0.18,
                    torso_pitch: 0.16 + w_lean,
                    torso_yaw: 0.08,
                    torso_roll: 0.04,
                    r_pitch: -1.24,
                    r_yaw: 0.08,
                    r_roll: 0.08,
                    r_elbow: 0.14,
                    w_pitch: 1.52,
                    w_yaw: 0.10,
                    w_roll: 1.40,
                },
                SwingKeyframe {
                    hip_drop: -0.16,
                    step_z: 0.24,
                    torso_pitch: 0.20 + w_lean,
                    torso_yaw: 0.96,
                    torso_roll: 0.20,
                    r_pitch: -1.04,
                    r_yaw: 0.88,
                    r_roll: 0.68,
                    r_elbow: 0.32,
                    w_pitch: 1.34,
                    w_yaw: 1.48,
                    w_roll: 1.46,
                },
            ),
            1 => (
                // Light 1: Slow towering overhead heave -> crushing vertical ground smash
                SwingKeyframe {
                    hip_drop: 0.05,
                    step_z: -0.12,
                    torso_pitch: -0.20 - w_lean * 0.5,
                    torso_yaw: -0.12,
                    torso_roll: -0.04,
                    r_pitch: -2.14,
                    r_yaw: -0.10,
                    r_roll: -0.06,
                    r_elbow: 0.52,
                    w_pitch: -0.22,
                    w_yaw: -0.08,
                    w_roll: -0.04,
                },
                SwingKeyframe {
                    hip_drop: -0.10,
                    step_z: 0.20,
                    torso_pitch: 0.20 + w_lean,
                    torso_yaw: 0.02,
                    torso_roll: 0.0,
                    r_pitch: -1.32,
                    r_yaw: 0.02,
                    r_roll: 0.0,
                    r_elbow: 0.12,
                    w_pitch: 1.62,
                    w_yaw: 0.02,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.25,
                    step_z: 0.26,
                    torso_pitch: 0.42 + w_lean,
                    torso_yaw: 0.08,
                    torso_roll: 0.04,
                    r_pitch: -0.58,
                    r_yaw: 0.06,
                    r_roll: 0.06,
                    r_elbow: 0.14,
                    w_pitch: 2.32,
                    w_yaw: 0.06,
                    w_roll: 0.04,
                },
            ),
            _ => (
                // Light 2 / Heavy / Earthshatter Slam: Colossal leap-heave overhead smash
                SwingKeyframe {
                    hip_drop: 0.10,
                    step_z: -0.14,
                    torso_pitch: -0.24 - w_lean * 0.5,
                    torso_yaw: -0.08,
                    torso_roll: -0.02,
                    r_pitch: -2.20,
                    r_yaw: -0.06,
                    r_roll: -0.04,
                    r_elbow: 0.48,
                    w_pitch: -0.26,
                    w_yaw: -0.06,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.12,
                    step_z: 0.26,
                    torso_pitch: 0.24 + w_lean,
                    torso_yaw: 0.0,
                    torso_roll: 0.0,
                    r_pitch: -1.30,
                    r_yaw: 0.0,
                    r_roll: 0.0,
                    r_elbow: 0.10,
                    w_pitch: 1.68,
                    w_yaw: 0.0,
                    w_roll: 0.0,
                },
                SwingKeyframe {
                    hip_drop: -0.28,
                    step_z: 0.30,
                    torso_pitch: 0.46 + w_lean,
                    torso_yaw: 0.04,
                    torso_roll: 0.02,
                    r_pitch: -0.52,
                    r_yaw: 0.04,
                    r_roll: 0.04,
                    r_elbow: 0.12,
                    w_pitch: 2.38,
                    w_yaw: 0.04,
                    w_roll: 0.0,
                },
            ),
        },

        WeaponAnimKind::ArcaneCenser => (
            // Ritual pendulum windup -> wide forward casting sweep
            SwingKeyframe {
                hip_drop: -0.04,
                step_z: -0.06,
                torso_pitch: -0.06,
                torso_yaw: -0.52,
                torso_roll: -0.08,
                r_pitch: 0.28,
                r_yaw: -0.46,
                r_roll: -0.32,
                r_elbow: 0.76,
                w_pitch: -0.45,
                w_yaw: -0.52,
                w_roll: -0.30,
            },
            SwingKeyframe {
                hip_drop: -0.02,
                step_z: 0.12,
                torso_pitch: 0.10,
                torso_yaw: 0.14,
                torso_roll: 0.04,
                r_pitch: -1.46,
                r_yaw: 0.10,
                r_roll: 0.10,
                r_elbow: 0.12,
                w_pitch: 1.48,
                w_yaw: 0.12,
                w_roll: 0.20,
            },
            SwingKeyframe {
                hip_drop: 0.0,
                step_z: 0.10,
                torso_pitch: 0.06,
                torso_yaw: 0.32,
                torso_roll: 0.06,
                r_pitch: -1.72,
                r_yaw: 0.24,
                r_roll: 0.22,
                r_elbow: 0.26,
                w_pitch: 0.96,
                w_yaw: 0.28,
                w_roll: 0.30,
            },
        ),

        WeaponAnimKind::CrossbowAim => (
            // Steadied aim -> sharp upward bolt kick recoil -> reload dip
            SwingKeyframe {
                hip_drop: -0.05,
                step_z: 0.0,
                torso_pitch: 0.08,
                torso_yaw: -0.16,
                torso_roll: 0.0,
                r_pitch: -0.92,
                r_yaw: 0.08,
                r_roll: 0.04,
                r_elbow: 0.56,
                w_pitch: 1.56,
                w_yaw: 0.0,
                w_roll: 0.0,
            },
            SwingKeyframe {
                hip_drop: -0.04,
                step_z: -0.05,
                torso_pitch: -0.06,
                torso_yaw: -0.18,
                torso_roll: 0.0,
                r_pitch: -1.26,
                r_yaw: 0.06,
                r_roll: 0.04,
                r_elbow: 0.44,
                w_pitch: 1.18,
                w_yaw: 0.0,
                w_roll: 0.0,
            },
            SwingKeyframe {
                hip_drop: -0.06,
                step_z: -0.02,
                torso_pitch: 0.14,
                torso_yaw: -0.10,
                torso_roll: 0.0,
                r_pitch: -0.62,
                r_yaw: 0.14,
                r_roll: 0.08,
                r_elbow: 0.88,
                w_pitch: 1.88,
                w_yaw: 0.04,
                w_roll: 0.0,
            },
        ),
        WeaponAnimKind::WhipLash => (
            // Deep back-coil -> sweeping 180-degree whip crack across front -> follow snap
            SwingKeyframe {
                hip_drop: -0.06,
                step_z: -0.08,
                torso_pitch: -0.12,
                torso_yaw: -0.92,
                torso_roll: -0.14,
                r_pitch: -1.45,
                r_yaw: -0.88,
                r_roll: -0.78,
                r_elbow: 0.58,
                w_pitch: -0.40,
                w_yaw: -0.80,
                w_roll: -0.50,
            },
            SwingKeyframe {
                hip_drop: -0.10,
                step_z: 0.18,
                torso_pitch: 0.16,
                torso_yaw: 0.24,
                torso_roll: 0.06,
                r_pitch: -1.35,
                r_yaw: 0.30,
                r_roll: 0.25,
                r_elbow: 0.10,
                w_pitch: 1.62,
                w_yaw: 0.35,
                w_roll: 0.50,
            },
            SwingKeyframe {
                hip_drop: -0.08,
                step_z: 0.14,
                torso_pitch: 0.18,
                torso_yaw: 0.78,
                torso_roll: 0.12,
                r_pitch: -0.70,
                r_yaw: 0.82,
                r_roll: 0.65,
                r_elbow: 0.32,
                w_pitch: 1.95,
                w_yaw: 0.88,
                w_roll: 0.75,
            },
        ),
        WeaponAnimKind::BowDraw => (
            // Full deep bowstring draw (heavier bows brace lower!) -> release snap -> settle
            SwingKeyframe {
                hip_drop: -0.08 - w_lean * 0.4,
                step_z: -0.04,
                torso_pitch: 0.04,
                torso_yaw: -0.68,
                torso_roll: -0.04,
                r_pitch: -1.38,
                r_yaw: 0.24,
                r_roll: -0.06,
                r_elbow: 0.16,
                w_pitch: 0.05,
                w_yaw: 0.52,
                w_roll: 0.0,
            },
            SwingKeyframe {
                hip_drop: -0.06,
                step_z: -0.10,
                torso_pitch: -0.08 - w_lean * 0.6,
                torso_yaw: -0.52,
                torso_roll: 0.0,
                r_pitch: -1.62,
                r_yaw: 0.20,
                r_roll: -0.04,
                r_elbow: 0.10,
                w_pitch: -0.20,
                w_yaw: 0.42,
                w_roll: 0.0,
            },
            SwingKeyframe {
                hip_drop: -0.04,
                step_z: 0.0,
                torso_pitch: 0.08,
                torso_yaw: -0.35,
                torso_roll: 0.0,
                r_pitch: -1.02,
                r_yaw: 0.16,
                r_roll: -0.06,
                r_elbow: 0.38,
                w_pitch: 0.18,
                w_yaw: 0.30,
                w_roll: 0.0,
            },
        ),
        WeaponAnimKind::TwinbladeFlurry => (
            // High-velocity spinning twinblade cross-whirl
            SwingKeyframe {
                hip_drop: -0.08,
                step_z: 0.0,
                torso_pitch: 0.06,
                torso_yaw: -0.82,
                torso_roll: -0.14,
                r_pitch: -1.25,
                r_yaw: -0.78,
                r_roll: -0.68,
                r_elbow: 0.55,
                w_pitch: 0.45,
                w_yaw: -0.95,
                w_roll: -1.10,
            },
            SwingKeyframe {
                hip_drop: -0.10,
                step_z: 0.22,
                torso_pitch: 0.18,
                torso_yaw: 0.30,
                torso_roll: 0.10,
                r_pitch: -1.32,
                r_yaw: 0.40,
                r_roll: 0.45,
                r_elbow: 0.22,
                w_pitch: 1.48,
                w_yaw: 0.55,
                w_roll: 1.05,
            },
            SwingKeyframe {
                hip_drop: -0.08,
                step_z: 0.26,
                torso_pitch: 0.14,
                torso_yaw: 0.94,
                torso_roll: 0.16,
                r_pitch: -0.82,
                r_yaw: 0.92,
                r_roll: 0.78,
                r_elbow: 0.44,
                w_pitch: 1.85,
                w_yaw: 1.15,
                w_roll: 1.65,
            },
        ),
    }
}

fn compute_player_rig(pose: &ActorPose) -> PlayerRigPose {
    let walk_phase = sanitize_phase(pose.walk_phase);
    let stride = walk_phase.sin();
    let stagger = sanitize_unit(pose.stagger_t);
    let atk = sanitize_unit(pose.attack_t);
    let weight = if pose.weapon_weight.is_finite() {
        pose.weapon_weight.clamp(1.5, 24.0)
    } else {
        4.5
    };
    let weight_norm = ((weight - 2.0) / 19.0).clamp(0.0, 1.0);

    let (idle_kf, default_two_handed, offhand_grip) =
        weapon_idle_keyframe(pose.weapon_anim, weight_norm);

    let mut kf = idle_kf;
    let attack_tag = if pose.attack_kind_tag != 0 {
        pose.attack_kind_tag
    } else {
        pose.attack_combo % 3
    };

    if atk > 0.001 {
        let w_end = if pose.windup_frac.is_finite() {
            pose.windup_frac.clamp(0.14, 0.52)
        } else {
            0.28
        };
        let a_end = if pose.active_end_frac.is_finite() {
            pose.active_end_frac.clamp(w_end + 0.12, 0.85)
        } else {
            0.65
        };

        let (k_wind, k_mid, k_follow) =
            weapon_attack_keyframes(pose.weapon_anim, attack_tag, weight_norm);

        if atk < w_end {
            // Heavier weapons draw back with deeper anticipation hold before release
            let u = (atk / w_end).clamp(0.0, 1.0);
            let coil = 1.0 - (1.0 - u).powf(1.8 + weight_norm * 1.1);
            kf = idle_kf.lerp(k_wind, coil);
        } else if atk < a_end {
            // Explosive strike acceleration through mid-arc into follow-through
            let u = ((atk - w_end) / (a_end - w_end)).clamp(0.0, 1.0);
            let snap = u.powf(0.72 - weight_norm * 0.12);
            if snap < 0.52 {
                kf = k_wind.lerp(k_mid, smoothstep01(snap / 0.52));
            } else {
                kf = k_mid.lerp(k_follow, smoothstep01((snap - 0.52) / 0.48));
            }
        } else {
            // Follow-through inertia overshoot (heavier weapons visibly dip/recoil!) then return
            let u = ((atk - a_end) / (1.0 - a_end).max(0.01)).clamp(0.0, 1.0);
            let ret = smoothstep01(u);
            kf = k_follow.lerp(idle_kf, ret);
            let overshoot = (u * PI).sin() * (0.04 + 0.14 * weight_norm) * (1.0 - u);
            kf.hip_drop -= overshoot * 0.35;
            kf.torso_pitch += overshoot * 0.55;
            kf.w_pitch += overshoot * 0.45;
        }
    } else if pose.charge_t > 0.001 {
        // Distinct Hold-to-Charge animation per weapon/magic category!
        let ct = sanitize_unit(pose.charge_t);
        let tremor = (ct * 38.0).sin() * 0.025 * ct;
        if pose.charge_is_magic {
            kf.hip_drop = -0.06 * ct;
            kf.torso_pitch = -0.10 * ct;
            kf.r_pitch = lerpf(kf.r_pitch, -1.55, ct) + tremor;
            kf.r_yaw = lerpf(kf.r_yaw, 0.35, ct);
            kf.r_roll = lerpf(kf.r_roll, 0.25, ct);
            kf.r_elbow = lerpf(kf.r_elbow, 0.65, ct);
        } else {
            let (k_wind, _, _) = weapon_attack_keyframes(pose.weapon_anim, 3, weight_norm);
            let deep = smoothstep01(ct);
            kf = idle_kf.lerp(k_wind, deep);
            kf.hip_drop -= 0.06 * deep;
            kf.torso_yaw -= 0.18 * deep;
            kf.r_pitch += tremor;
            kf.w_pitch += tremor * 1.4;
        }
    } else {
        // Subtle natural locomotion counter-swing on idle weapon carry
        kf.r_pitch += stride * (0.28 - weight_norm * 0.12);
        kf.torso_pitch += 0.06 * stride.abs();
    }

    let mut l_pitch = -stride * 0.35;
    let mut l_roll = 0.0f32;
    let mut l_elbow_bend = 0.45f32;
    let mut two_handed = default_two_handed
        && !pose.guard
        && stagger <= 0.001
        && pose.left_weapon_mesh.is_none()
        && pose.left_attack_t <= 0.001
        && !pose.charge_is_magic;
    if atk > 0.001
        && matches!(attack_tag, 3 | 4)
        && pose.weapon_anim != WeaponAnimKind::DaggerFlurry
        && !pose.guard
        && pose.left_weapon_mesh.is_none()
        && pose.left_attack_t <= 0.001
    {
        if pose.weapon_weight >= 7.5 {
            two_handed = true;
        }
    }

    if pose.charge_t > 0.001 && pose.charge_is_magic {
        let ct = sanitize_unit(pose.charge_t);
        two_handed = false;
        l_pitch = lerpf(l_pitch, -1.52, ct);
        l_roll = lerpf(0.0, -0.35, ct);
        l_elbow_bend = 0.62;
    }

    if pose.left_attack_t > 0.001 {
        let lat = sanitize_unit(pose.left_attack_t);
        two_handed = false;
        // Independent Left-Arm Shield Bash thrust or Left-Hand Weapon swing!
        let arc = (lat * PI).sin();
        l_pitch = lerpf(-0.35, -1.78, arc);
        l_roll = lerpf(0.35, -0.45, lat);
        l_elbow_bend = lerpf(0.85, 0.15, arc);
        kf.torso_yaw += 0.35 * (lat * PI).sin();
        kf.step_z += 0.16 * arc;
    }

    if pose.guard {
        two_handed = false;
        l_pitch = -1.05;
        l_roll = -0.34;
        l_elbow_bend = 0.42;
        if atk <= 0.001 {
            kf.r_pitch = kf.r_pitch.min(-0.22);
        }
        kf.torso_pitch += 0.10;
    }

    if stagger > 0.001 {
        two_handed = false;
        kf.torso_pitch -= stagger * 0.52;
        kf.r_pitch -= stagger * 0.55;
        kf.r_roll -= stagger * 0.65;
        l_pitch -= stagger * 0.55;
        l_roll += stagger * 0.65;
    }

    let roll_t = sanitize_unit(pose.roll_t);
    let (roll_crouch_y, roll_pitch) = if roll_t > 0.001 {
        let (drop_amp, pitch_eased) = match pose.roll_tier {
            2 => (0.48, smoothstep01(roll_t) * TAU), // Heavy fat roll: deeper slump & sluggish turn
            1 => (0.40, roll_t * TAU),
            _ => (0.34, roll_t * TAU),
        };
        (-drop_amp * (roll_t * PI).sin(), pitch_eased)
    } else {
        (0.0, 0.0)
    };

    PlayerRigPose {
        hip_drop: kf.hip_drop,
        step_z: kf.step_z,
        torso_pitch: kf.torso_pitch,
        torso_yaw: kf.torso_yaw,
        torso_roll: kf.torso_roll,
        r_pitch: kf.r_pitch,
        r_yaw: kf.r_yaw,
        r_roll: kf.r_roll,
        r_elbow_bend: kf.r_elbow,
        w_pitch: kf.w_pitch,
        w_yaw: kf.w_yaw,
        w_roll: kf.w_roll,
        l_pitch,
        l_roll,
        l_elbow_bend,
        two_handed,
        offhand_grip_local: offhand_grip,
        roll_crouch_y,
        roll_pitch,
    }
}

/// Computes `(torso_mat, r_elbow, r_hand, weapon_socket)` in player local space so
/// `build_player_mesh` and the progressive 3D blade slash trail share identical math.
fn compute_player_weapon_transform(
    pose: &ActorPose,
    weapon: WeaponMeshKind,
    rig: &PlayerRigPose,
) -> (Mat4, Vec3, Vec3, Mat4) {
    let walk_phase = sanitize_phase(pose.walk_phase);
    let bob_y = walk_phase.cos().abs() * 0.035;
    let hip_y = (0.86 + bob_y + rig.hip_drop).max(0.48);

    let torso_mat = Mat4::from_translation(Vec3::new(0.0, hip_y, rig.step_z))
        * Mat4::from_rotation_y(rig.torso_yaw)
        * Mat4::from_rotation_x(rig.torso_pitch)
        * Mat4::from_rotation_z(rig.torso_roll);

    let r_shoulder = Vec3::new(-0.28, 0.50, 0.0);
    let r_upper_rot = Mat4::from_rotation_y(rig.r_yaw)
        * Mat4::from_rotation_x(rig.r_pitch)
        * Mat4::from_rotation_z(rig.r_roll);
    let r_elbow = r_shoulder + r_upper_rot.transform_vector3(Vec3::new(0.0, -0.28, 0.02));
    let r_fore_rot = Mat4::from_rotation_y(rig.r_yaw)
        * Mat4::from_rotation_x(rig.r_pitch - rig.r_elbow_bend)
        * Mat4::from_rotation_z(rig.r_roll);
    let r_hand = r_elbow + r_fore_rot.transform_vector3(Vec3::new(0.0, -0.27, 0.03));

    let blade_rot = if weapon.is_forward_crossbow() {
        Mat4::from_rotation_y(rig.w_yaw)
            * Mat4::from_rotation_x(rig.w_pitch - std::f32::consts::FRAC_PI_2)
            * Mat4::from_rotation_z(rig.w_roll)
    } else {
        Mat4::from_rotation_y(rig.w_yaw)
            * Mat4::from_rotation_x(rig.w_pitch)
            * Mat4::from_rotation_z(rig.w_roll)
    };
    let weapon_socket = Mat4::from_translation(r_hand) * blade_rot;
    (torso_mat, r_elbow, r_hand, weapon_socket)
}

#[inline]
fn weapon_blade_tip_local(weapon: WeaponMeshKind, transformed: bool) -> (Vec3, Vec3) {
    match weapon {
        WeaponMeshKind::BloodlettingDirk
        | WeaponMeshKind::ExecutionersFangs
        | WeaponMeshKind::UmbralStiletto
        | WeaponMeshKind::ParryingMisericorde
        | WeaponMeshKind::GlacialIcepick
        | WeaponMeshKind::ObsidianKris => (Vec3::new(0.0, 0.14, 0.0), Vec3::new(0.0, 0.64, 0.0)),
        WeaponMeshKind::ForgottenBlade | WeaponMeshKind::WatchersSword => {
            (Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.0, 1.12, 0.0))
        }
        WeaponMeshKind::RustedClaymore | WeaponMeshKind::AshCleaver => {
            (Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.0, 1.56, 0.0))
        }
        WeaponMeshKind::GreatswordOfThePaleFlame => {
            if transformed {
                (Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.0, 1.84, 0.0))
            } else {
                (Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.0, 1.62, 0.0))
            }
        }
        WeaponMeshKind::CryptSpear | WeaponMeshKind::PenitentsScythe => {
            (Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.0, 1.98, 0.0))
        }
        WeaponMeshKind::OssuaryMaul
        | WeaponMeshKind::SepulcherBreaker
        | WeaponMeshKind::OssuaryGreathammer => {
            (Vec3::new(0.0, 0.72, 0.0), Vec3::new(0.0, 1.48, 0.0))
        }
        WeaponMeshKind::CursedCenser => (Vec3::new(0.0, 0.10, 0.0), Vec3::new(0.0, 0.65, 0.0)),
        WeaponMeshKind::BoneCrossbow
        | WeaponMeshKind::RepeatingCrossbow
        | WeaponMeshKind::VolcanicSiegeArbalest => {
            (Vec3::new(0.0, 0.0, 0.10), Vec3::new(0.0, 0.0, 0.85))
        }
        WeaponMeshKind::HuntersShortbow
        | WeaponMeshKind::FrostpeakLongbow
        | WeaponMeshKind::BlackIronGreatbow => {
            (Vec3::new(0.0, -0.5, 0.0), Vec3::new(0.0, 0.65, 0.0))
        }
        WeaponMeshKind::ThornedBloodWhip
        | WeaponMeshKind::CinderFlameWhip
        | WeaponMeshKind::PaleAbyssalLash => {
            (Vec3::new(0.0, 0.45, 0.08), Vec3::new(0.0, 2.05, 0.08))
        }
        WeaponMeshKind::SawCleaver => {
            if transformed {
                (Vec3::new(0.0, 0.55, 0.0), Vec3::new(0.0, 1.65, 0.0))
            } else {
                (Vec3::new(0.0, 0.35, 0.0), Vec3::new(0.0, 0.98, 0.0))
            }
        }
        WeaponMeshKind::TombstoneHammer => {
            if transformed {
                (Vec3::new(0.0, 0.82, 0.0), Vec3::new(0.0, 1.56, 0.0))
            } else {
                (Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.0, 1.08, 0.0))
            }
        }
        WeaponMeshKind::BurialScythe => {
            if transformed {
                (Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.65, 1.62, 0.0))
            } else {
                (Vec3::new(0.0, 0.20, 0.0), Vec3::new(0.0, 1.02, 0.0))
            }
        }
        WeaponMeshKind::CalderaTwinEdge => {
            if transformed {
                (Vec3::new(0.0, -1.25, 0.0), Vec3::new(0.0, 1.42, 0.0))
            } else {
                (Vec3::new(0.0, 0.25, 0.0), Vec3::new(0.0, 1.58, 0.0))
            }
        }
        WeaponMeshKind::ThreadedIronCane => {
            if transformed {
                (Vec3::new(0.0, 0.45, 0.08), Vec3::new(0.0, 2.15, 0.06))
            } else {
                (Vec3::new(0.0, 0.20, 0.0), Vec3::new(0.0, 1.05, 0.0))
            }
        }
    }
}

/// Returns `(blade_base_local, blade_tip_local)` in player-local space for any `ActorPose`,
/// enabling real-time blade-tracked 3D slash ribbons across every weapon animation.
pub fn compute_player_weapon_segment_local(
    pose: &ActorPose,
    weapon: WeaponMeshKind,
) -> (Vec3, Vec3) {
    let rig = compute_player_rig(pose);
    let (torso_mat, _, _, weapon_socket) = compute_player_weapon_transform(pose, weapon, &rig);
    let (base_l, tip_l) = weapon_blade_tip_local(weapon, pose.weapon_transformed);
    let full = torso_mat * weapon_socket * Mat4::from_scale(Vec3::splat(0.92));
    let mut base = full.transform_point3(base_l);
    let mut tip = full.transform_point3(tip_l);
    if rig.roll_pitch.abs() > 1e-4 {
        let rm = Mat4::from_translation(Vec3::new(0.0, 0.90 + rig.roll_crouch_y, 0.0))
            * Mat4::from_rotation_x(rig.roll_pitch)
            * Mat4::from_translation(Vec3::new(0.0, -0.90, 0.0));
        base = rm.transform_point3(base);
        tip = rm.transform_point3(tip);
    }
    (base, tip)
}

#[derive(Debug, Clone, Copy)]
struct ArmorPalette {
    limb_col: Rgb,
    limb_mat: u8,
    leg_radius: f32,
    arm_radius: f32,
    torso_col: Rgb,
    torso_mat: u8,
}

fn armor_palette(style: ArmorMeshStyle) -> ArmorPalette {
    match style {
        ArmorMeshStyle::TatteredShroud => ArmorPalette {
            limb_col: Rgb::new(56, 54, 64),
            limb_mat: MAT_STONE,
            leg_radius: 0.078,
            arm_radius: 0.058,
            torso_col: Rgb::new(62, 60, 72),
            torso_mat: MAT_STONE,
        },
        ArmorMeshStyle::AshenKnightPlate => ArmorPalette {
            // Gleaming mirror steel plate!
            limb_col: Rgb::IRON.lerp(Rgb::WHITE, 0.22),
            limb_mat: MAT_POLISHED_METAL,
            leg_radius: 0.088,
            arm_radius: 0.066,
            torso_col: Rgb::IRON.lerp(Rgb::WHITE, 0.28),
            torso_mat: MAT_POLISHED_METAL,
        },
        ArmorMeshStyle::WeepingCryptRobes => ArmorPalette {
            limb_col: Rgb::new(52, 42, 74),
            limb_mat: MAT_STONE,
            leg_radius: 0.095,
            arm_radius: 0.064,
            torso_col: Rgb::new(58, 46, 84),
            torso_mat: MAT_STONE,
        },
        ArmorMeshStyle::RustedSentinelMail => ArmorPalette {
            limb_col: Rgb::RUST.lerp(Rgb::IRON, 0.42),
            limb_mat: MAT_METAL,
            leg_radius: 0.094,
            arm_radius: 0.070,
            torso_col: Rgb::RUST.lerp(Rgb::DARK_STONE, 0.30),
            torso_mat: MAT_METAL,
        },
        ArmorMeshStyle::BlackIronJuggernaut => ArmorPalette {
            limb_col: Rgb::new(54, 58, 68),
            limb_mat: MAT_METAL,
            leg_radius: 0.112,
            arm_radius: 0.082,
            torso_col: Rgb::new(48, 52, 62),
            torso_mat: MAT_METAL,
        },
        ArmorMeshStyle::SepulcherLordRegalia => ArmorPalette {
            // Mirror gilded obsidian plate!
            limb_col: Rgb::new(56, 58, 76),
            limb_mat: MAT_POLISHED_METAL,
            leg_radius: 0.098,
            arm_radius: 0.072,
            torso_col: Rgb::new(48, 50, 68),
            torso_mat: MAT_POLISHED_METAL,
        },
        ArmorMeshStyle::PaleScholarRobes => ArmorPalette {
            limb_col: Rgb::new(150, 178, 210),
            limb_mat: MAT_ICE,
            leg_radius: 0.084,
            arm_radius: 0.060,
            torso_col: Rgb::new(135, 165, 200),
            torso_mat: MAT_ICE,
        },
        ArmorMeshStyle::FrostfangIceplate => ArmorPalette {
            // Gleaming chrome-ice glacial mirror plate!
            limb_col: Rgb::new(205, 232, 250),
            limb_mat: MAT_POLISHED_METAL,
            leg_radius: 0.096,
            arm_radius: 0.072,
            torso_col: Rgb::new(218, 240, 255),
            torso_mat: MAT_POLISHED_METAL,
        },
        ArmorMeshStyle::CalderaObsidianPlate => ArmorPalette {
            limb_col: Rgb::new(44, 34, 38),
            limb_mat: MAT_METAL,
            leg_radius: 0.110,
            arm_radius: 0.080,
            torso_col: Rgb::new(38, 28, 32),
            torso_mat: MAT_METAL,
        },
    }
}

/// Builds the equipped Torso cuirass, pauldrons, and hip belt lantern in torso-local space.
fn build_player_torso(upper: &mut Vec<Triangle3D>, style: ArmorMeshStyle) {
    let pal = armor_palette(style);

    // Belt lantern charm anchored cleanly outside right hip (-X, +Z) matching PointLight
    push_octahedron(
        upper,
        Vec3::new(-0.30, 0.14, 0.20),
        0.044,
        0.056,
        Rgb::GOLD,
        MAT_EMISSIVE,
        1.15,
    );

    match style {
        ArmorMeshStyle::TatteredShroud => {
            push_box_bounds(upper, Vec3::new(-0.20, 0.0, -0.13), Vec3::new(0.20, 0.55, 0.13), pal.torso_col, pal.torso_mat, 0.0);
            push_box_bounds(upper, Vec3::new(-0.21, 0.14, -0.14), Vec3::new(0.21, 0.24, 0.14), Rgb::ASH, MAT_STONE, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.22 - 0.08, 0.44, -0.12), Vec3::new(sign * 0.22 + 0.08, 0.56, 0.12), Rgb::DARK_STONE, MAT_STONE, 0.0);
            }
        }
        ArmorMeshStyle::AshenKnightPlate => {
            push_box_bounds(upper, Vec3::new(-0.22, 0.0, -0.14), Vec3::new(0.22, 0.56, 0.14), pal.torso_col, pal.torso_mat, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.25 - 0.10, 0.42, -0.13), Vec3::new(sign * 0.25 + 0.10, 0.60, 0.13), Rgb::IRON.lerp(Rgb::WHITE, 0.30), MAT_POLISHED_METAL, 0.0);
            }
        }
        ArmorMeshStyle::WeepingCryptRobes => {
            push_box_bounds(upper, Vec3::new(-0.21, -0.08, -0.14), Vec3::new(0.21, 0.56, 0.14), pal.torso_col, pal.torso_mat, 0.0);
            push_box_bounds(upper, Vec3::new(-0.06, -0.16, 0.11), Vec3::new(0.06, 0.52, 0.16), Rgb::ASH, MAT_STONE, 0.0);
            push_box_bounds(upper, Vec3::new(-0.33, 0.42, -0.16), Vec3::new(0.33, 0.56, 0.15), Rgb::new(76, 56, 108), MAT_STONE, 0.0);
        }
        ArmorMeshStyle::RustedSentinelMail => {
            push_box_bounds(upper, Vec3::new(-0.23, 0.0, -0.15), Vec3::new(0.23, 0.57, 0.15), pal.torso_col, pal.torso_mat, 0.0);
            push_box_bounds(upper, Vec3::new(-0.24, 0.24, -0.16), Vec3::new(0.24, 0.32, 0.16), Rgb::IRON, MAT_METAL, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.26 - 0.11, 0.42, -0.14), Vec3::new(sign * 0.26 + 0.11, 0.61, 0.14), Rgb::RUST, MAT_METAL, 0.0);
                push_frustum_prism(upper, Vec3::new(sign * 0.29, 0.60, 0.0), Vec3::new(sign * 0.38, 0.74, 0.0), 0.045, 0.008, 4, true, true, Rgb::IRON, MAT_METAL, 0.0);
            }
        }
        ArmorMeshStyle::BlackIronJuggernaut => {
            push_box_bounds(upper, Vec3::new(-0.27, -0.04, -0.18), Vec3::new(0.27, 0.60, 0.18), pal.torso_col, pal.torso_mat, 0.0);
            push_box_bounds(upper, Vec3::new(-0.26, -0.18, -0.15), Vec3::new(0.26, 0.02, 0.15), Rgb::DARK_STONE, MAT_METAL, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.30 - 0.13, 0.40, -0.17), Vec3::new(sign * 0.30 + 0.13, 0.68, 0.17), Rgb::new(66, 70, 82), MAT_METAL, 0.0);
            }
        }
        ArmorMeshStyle::SepulcherLordRegalia => {
            push_box_bounds(upper, Vec3::new(-0.24, 0.0, -0.15), Vec3::new(0.24, 0.58, 0.15), pal.torso_col, pal.torso_mat, 0.0);
            push_box_bounds(upper, Vec3::new(-0.07, 0.08, 0.11), Vec3::new(0.07, 0.54, 0.17), Rgb::GOLD, MAT_POLISHED_METAL, 0.18);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.27 - 0.11, 0.42, -0.15), Vec3::new(sign * 0.27 + 0.11, 0.62, 0.15), Rgb::new(50, 52, 68), MAT_POLISHED_METAL, 0.0);
                push_box_bounds(upper, Vec3::new(sign * 0.28 - 0.10, 0.60, -0.05), Vec3::new(sign * 0.28 + 0.10, 0.66, 0.05), Rgb::GOLD, MAT_POLISHED_METAL, 0.15);
            }
        }
        ArmorMeshStyle::PaleScholarRobes => {
            push_box_bounds(upper, Vec3::new(-0.20, -0.12, -0.14), Vec3::new(0.20, 0.56, 0.14), pal.torso_col, pal.torso_mat, 0.05);
            push_box_bounds(upper, Vec3::new(-0.24, 0.44, -0.15), Vec3::new(0.24, 0.57, 0.15), Rgb::PALE_FLAME, MAT_ICE, 0.25);
        }
        ArmorMeshStyle::FrostfangIceplate => {
            // Mirror chrome-ice cuirass + jagged crystalline glacier pauldrons
            push_box_bounds(upper, Vec3::new(-0.24, -0.02, -0.15), Vec3::new(0.24, 0.58, 0.15), pal.torso_col, MAT_POLISHED_METAL, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.26 - 0.11, 0.42, -0.14), Vec3::new(sign * 0.26 + 0.11, 0.61, 0.14), Rgb::PALE_FLAME, MAT_POLISHED_METAL, 0.08);
                push_frustum_prism(upper, Vec3::new(sign * 0.28, 0.60, 0.0), Vec3::new(sign * 0.42, 0.80, -0.04), 0.055, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_ICE, 0.45);
            }
        }
        ArmorMeshStyle::CalderaObsidianPlate => {
            // Volcanic heavy basalt armor veined with glowing magma cracks!
            push_box_bounds(upper, Vec3::new(-0.26, -0.04, -0.17), Vec3::new(0.26, 0.60, 0.17), pal.torso_col, MAT_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.04, 0.06, 0.14), Vec3::new(0.04, 0.54, 0.18), Rgb::EMBER, MAT_EMISSIVE, 1.25);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(upper, Vec3::new(sign * 0.29 - 0.12, 0.42, -0.16), Vec3::new(sign * 0.29 + 0.12, 0.66, 0.16), Rgb::new(48, 34, 38), MAT_METAL, 0.0);
                push_box_bounds(upper, Vec3::new(sign * 0.29 - 0.10, 0.52, 0.14), Vec3::new(sign * 0.29 + 0.10, 0.57, 0.17), Rgb::EMBER, MAT_EMISSIVE, 1.15);
            }
        }
    }
}

/// Builds the equipped Head armor piece (Helm / Hood / Crown / Hat) in torso-local space.
fn build_player_head(upper: &mut Vec<Triangle3D>, style: ArmorMeshStyle) {
    match style {
        ArmorMeshStyle::TatteredShroud => {
            push_frustum_prism(upper, Vec3::new(0.0, 0.56, -0.02), Vec3::new(0.0, 0.92, -0.06), 0.15, 0.05, 6, true, true, Rgb::new(50, 48, 58), MAT_STONE, 0.0);
            push_box_bounds(upper, Vec3::new(-0.07, 0.65, 0.06), Vec3::new(0.07, 0.78, 0.12), Rgb::ABYSS, MAT_STONE, 0.0);
        }
        ArmorMeshStyle::AshenKnightPlate => {
            push_frustum_prism(upper, Vec3::new(0.0, 0.58, 0.0), Vec3::new(0.0, 0.90, 0.0), 0.14, 0.11, 6, true, true, Rgb::IRON.lerp(Rgb::WHITE, 0.28), MAT_POLISHED_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.08, 0.72, 0.08), Vec3::new(0.08, 0.76, 0.15), Rgb::ABYSS, MAT_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.02, 0.84, -0.09), Vec3::new(0.02, 0.95, 0.09), Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
        }
        ArmorMeshStyle::WeepingCryptRobes => {
            push_frustum_prism(upper, Vec3::new(0.0, 0.56, 0.0), Vec3::new(0.0, 1.02, -0.02), 0.15, 0.03, 6, true, true, Rgb::new(72, 54, 102), MAT_STONE, 0.0);
            push_box_bounds(upper, Vec3::new(-0.07, 0.68, 0.07), Vec3::new(0.07, 0.74, 0.14), Rgb::PALE_FLAME, MAT_EMISSIVE, 0.35);
        }
        ArmorMeshStyle::RustedSentinelMail => {
            push_frustum_prism(upper, Vec3::new(0.0, 0.58, 0.0), Vec3::new(0.0, 0.90, 0.0), 0.145, 0.12, 6, true, true, Rgb::RUST.lerp(Rgb::IRON, 0.45), MAT_METAL, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_frustum_prism(upper, Vec3::new(sign * 0.11, 0.80, 0.0), Vec3::new(sign * 0.27, 0.98, 0.04), 0.036, 0.008, 4, true, true, Rgb::ASH, MAT_METAL, 0.0);
            }
            push_box_bounds(upper, Vec3::new(-0.08, 0.71, 0.09), Vec3::new(0.08, 0.75, 0.15), Rgb::ABYSS, MAT_METAL, 0.0);
        }
        ArmorMeshStyle::BlackIronJuggernaut => {
            push_box_bounds(upper, Vec3::new(-0.15, 0.58, -0.15), Vec3::new(0.15, 0.92, 0.15), Rgb::new(52, 56, 66), MAT_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.10, 0.74, 0.11), Vec3::new(0.10, 0.78, 0.165), Rgb::EMBER, MAT_EMISSIVE, 0.78);
        }
        ArmorMeshStyle::SepulcherLordRegalia => {
            push_frustum_prism(upper, Vec3::new(0.0, 0.58, 0.0), Vec3::new(0.0, 0.88, 0.0), 0.145, 0.125, 6, true, true, Rgb::new(48, 50, 68), MAT_POLISHED_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.09, 0.72, 0.09), Vec3::new(0.09, 0.76, 0.155), Rgb::PALE_FLAME, MAT_EMISSIVE, 0.85);
            for i in 0..5 {
                let ang = (i as f32) * (TAU / 5.0);
                let cx = ang.cos() * 0.11;
                let cz = ang.sin() * 0.11;
                push_frustum_prism(upper, Vec3::new(cx, 0.86, cz), Vec3::new(cx * 1.12, 1.00, cz * 1.12), 0.025, 0.005, 4, true, true, Rgb::GOLD, MAT_POLISHED_METAL, 0.22);
            }
        }
        ArmorMeshStyle::PaleScholarRobes => {
            // Wide-brimmed scholar hat + silver mask!
            push_frustum_prism(upper, Vec3::new(0.0, 0.58, 0.0), Vec3::new(0.0, 0.86, 0.0), 0.13, 0.11, 6, true, true, Rgb::new(150, 178, 210), MAT_ICE, 0.08);
            push_frustum_prism(upper, Vec3::new(0.0, 0.83, 0.0), Vec3::new(0.0, 0.87, 0.0), 0.34, 0.30, 8, true, true, Rgb::new(115, 145, 185), MAT_ICE, 0.05);
            push_frustum_prism(upper, Vec3::new(0.0, 0.87, 0.0), Vec3::new(0.0, 1.12, -0.04), 0.13, 0.02, 6, true, true, Rgb::new(115, 145, 185), MAT_ICE, 0.05);
        }
        ArmorMeshStyle::FrostfangIceplate => {
            // Gleaming chrome-ice helm crowned with crystalline glacial spires!
            push_frustum_prism(upper, Vec3::new(0.0, 0.58, 0.0), Vec3::new(0.0, 0.90, 0.0), 0.145, 0.115, 6, true, true, Rgb::new(218, 240, 255), MAT_POLISHED_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.08, 0.72, 0.09), Vec3::new(0.08, 0.76, 0.155), Rgb::PALE_FLAME, MAT_EMISSIVE, 0.95);
            for sign in [-1.0f32, 0.0, 1.0] {
                push_frustum_prism(upper, Vec3::new(sign * 0.08, 0.88, -0.02), Vec3::new(sign * 0.14, 1.08, -0.06), 0.030, 0.0, 4, true, false, Rgb::PALE_FLAME, MAT_ICE, 0.55);
            }
        }
        ArmorMeshStyle::CalderaObsidianPlate => {
            // Volcanic horned obsidian greathelm with blazing caldera visor!
            push_box_bounds(upper, Vec3::new(-0.15, 0.58, -0.15), Vec3::new(0.15, 0.92, 0.15), Rgb::new(38, 28, 32), MAT_METAL, 0.0);
            push_box_bounds(upper, Vec3::new(-0.10, 0.73, 0.12), Vec3::new(0.10, 0.79, 0.17), Rgb::EMBER, MAT_EMISSIVE, 1.45);
            for sign in [-1.0f32, 1.0f32] {
                push_frustum_prism(upper, Vec3::new(sign * 0.13, 0.86, 0.0), Vec3::new(sign * 0.30, 1.08, 0.06), 0.042, 0.008, 4, true, true, Rgb::EMBER, MAT_EMISSIVE, 0.95);
            }
        }
    }
}

/// Builds one of 10 purely cosmetic Capes (`0..=9` matching `CapeId`), including animated
/// Scorched Fire, reflective Tidal Water, illuminating Radiant Light, pulsing Molten Magma,
/// and light-devouring Oblivion Black-Hole Void!
pub fn build_player_cape(
    upper: &mut Vec<Triangle3D>,
    cape_style: u8,
    anim_time: f32,
    leg_swing_abs: f32,
) {
    let t = if anim_time.is_finite() { anim_time } else { 0.0 };
    let billow = -0.26 - leg_swing_abs * 0.18 - (t * 2.4).sin() * 0.04;
    let sway_x = (t * 1.9).sin() * 0.035;

    match cape_style {
        0 => {} // No Cape
        1 => {
            // Tattered Linen Cloak: twin tattered strips
            for sign in [-1.0f32, 1.0f32] {
                let x0 = sign * 0.18;
                let x1 = sign * 0.03;
                let (lx, rx) = if x0 < x1 { (x0, x1) } else { (x1, x0) };
                push_quad(
                    upper,
                    Vec3::new(lx, 0.50, -0.15),
                    Vec3::new(rx, 0.50, -0.15),
                    Vec3::new(rx * 1.35 + sway_x, -0.44, billow),
                    Vec3::new(lx * 1.35 + sway_x, -0.48, billow),
                    Rgb::DARK_STONE,
                    MAT_STONE,
                    0.0,
                    true,
                );
            }
        }
        2 => {
            // Traveler's Wool Cloak
            push_quad(
                upper,
                Vec3::new(-0.22, 0.52, -0.16),
                Vec3::new(0.22, 0.52, -0.16),
                Vec3::new(0.30 + sway_x, -0.46, billow),
                Vec3::new(-0.30 + sway_x, -0.46, billow),
                Rgb::new(72, 68, 52),
                MAT_STONE,
                0.0,
                true,
            );
        }
        3 => {
            // Crimson Knight Mantle
            push_quad(
                upper,
                Vec3::new(-0.24, 0.53, -0.16),
                Vec3::new(0.24, 0.53, -0.16),
                Vec3::new(0.36 + sway_x, -0.52, billow),
                Vec3::new(-0.36 + sway_x, -0.52, billow),
                Rgb::DARK_BLOOD.lerp(Rgb::BLOOD, 0.35),
                MAT_STONE,
                0.0,
                true,
            );
        }
        4 => {
            // Frostwoven Summit Fur Cape (glistening MAT_SNOW!)
            push_quad(
                upper,
                Vec3::new(-0.25, 0.54, -0.16),
                Vec3::new(0.25, 0.54, -0.16),
                Vec3::new(0.37 + sway_x, -0.50, billow),
                Vec3::new(-0.37 + sway_x, -0.50, billow),
                Rgb::new(225, 236, 250),
                MAT_SNOW,
                0.08,
                true,
            );
        }
        5 => {
            // LEGENDARY: Scorched Fire Cape (charred upper + STILL ON FIRE flickering flames along the hem!)
            push_quad(
                upper,
                Vec3::new(-0.24, 0.53, -0.16),
                Vec3::new(0.24, 0.53, -0.16),
                Vec3::new(0.32 + sway_x * 0.6, -0.05, -0.22 - leg_swing_abs * 0.10),
                Vec3::new(-0.32 + sway_x * 0.6, -0.05, -0.22 - leg_swing_abs * 0.10),
                Rgb::new(36, 26, 26),
                MAT_STONE,
                0.0,
                true,
            );
            // Glowing smoldering lower half + animated flickering flame tongues!
            push_quad(
                upper,
                Vec3::new(-0.32 + sway_x * 0.6, -0.05, -0.22 - leg_swing_abs * 0.10),
                Vec3::new(0.32 + sway_x * 0.6, -0.05, -0.22 - leg_swing_abs * 0.10),
                Vec3::new(0.38 + sway_x, -0.44, billow),
                Vec3::new(-0.38 + sway_x, -0.44, billow),
                Rgb::EMBER,
                MAT_EMISSIVE,
                1.35 + (t * 9.0).sin() * 0.25,
                true,
            );
            for i in 0..5 {
                let fx = -0.28 + (i as f32) * 0.14 + sway_x;
                let flick = (t * (11.0 + i as f32 * 2.1) + i as f32).sin();
                let tip_y = -0.64 - flick.abs() * 0.16;
                push_tri_checked(
                    upper,
                    Vec3::new(fx - 0.06, -0.42, billow),
                    Vec3::new(fx + 0.06, -0.42, billow),
                    Vec3::new(fx + flick * 0.05, tip_y, billow - 0.05),
                    Rgb::GOLD,
                    MAT_EMISSIVE,
                    1.85,
                    true,
                );
            }
        }
        6 => {
            // LEGENDARY: Tidal Water Cape (undulating multi-strip reflective MAT_WATER!)
            let rows = 4usize;
            for r in 0..rows {
                let u0 = r as f32 / rows as f32;
                let u1 = (r + 1) as f32 / rows as f32;
                let y0 = lerpf(0.53, -0.54, u0);
                let y1 = lerpf(0.53, -0.54, u1);
                let w0 = lerpf(0.24, 0.40, u0);
                let w1 = lerpf(0.24, 0.40, u1);
                let z0 = lerpf(-0.16, billow, u0) + (t * 4.2 - u0 * 4.5).sin() * 0.055 * u0;
                let z1 = lerpf(-0.16, billow, u1) + (t * 4.2 - u1 * 4.5).sin() * 0.055 * u1;
                let col = Rgb::new(42, 118, 175).lerp(Rgb::PALE_FLAME, u1 * 0.35);
                push_quad(
                    upper,
                    Vec3::new(-w0 + sway_x * u0, y0, z0),
                    Vec3::new(w0 + sway_x * u0, y0, z0),
                    Vec3::new(w1 + sway_x * u1, y1, z1),
                    Vec3::new(-w1 + sway_x * u1, y1, z1),
                    col,
                    MAT_WATER,
                    0.12,
                    true,
                );
            }
        }
        7 => {
            // LEGENDARY: Radiant Light Cape (brilliant starlight MAT_EMISSIVE illuminating dungeons!)
            let pulse = 1.65 + (t * 3.5).sin() * 0.25;
            push_quad(
                upper,
                Vec3::new(-0.26, 0.54, -0.16),
                Vec3::new(0.26, 0.54, -0.16),
                Vec3::new(0.42 + sway_x, -0.58, billow - 0.04),
                Vec3::new(-0.42 + sway_x, -0.58, billow - 0.04),
                Rgb::FLASH_WHITE,
                MAT_EMISSIVE,
                pulse,
                true,
            );
            // Golden radiant inner trim
            push_quad(
                upper,
                Vec3::new(-0.10, 0.52, -0.175),
                Vec3::new(0.10, 0.52, -0.175),
                Vec3::new(0.14 + sway_x, -0.56, billow - 0.055),
                Vec3::new(-0.14 + sway_x, -0.56, billow - 0.055),
                Rgb::GOLD,
                MAT_EMISSIVE,
                pulse + 0.35,
                true,
            );
        }
        8 => {
            // LEGENDARY: Molten Magma Cape (cracked volcanic obsidian + pulsing glowing lava rivers!)
            push_quad(
                upper,
                Vec3::new(-0.25, 0.54, -0.16),
                Vec3::new(0.25, 0.54, -0.16),
                Vec3::new(0.38 + sway_x, -0.54, billow),
                Vec3::new(-0.38 + sway_x, -0.54, billow),
                Rgb::new(34, 24, 26),
                MAT_METAL,
                0.0,
                true,
            );
            let lava_em = 1.50 + (t * 5.0).sin() * 0.35;
            for lx in [-0.14f32, 0.0, 0.14] {
                let shift = (t * 2.5 + lx * 8.0).sin() * 0.03;
                push_quad(
                    upper,
                    Vec3::new(lx - 0.025, 0.48, -0.175),
                    Vec3::new(lx + 0.025, 0.48, -0.175),
                    Vec3::new(lx * 1.45 + 0.035 + sway_x + shift, -0.52, billow - 0.015),
                    Vec3::new(lx * 1.45 - 0.035 + sway_x + shift, -0.52, billow - 0.015),
                    Rgb::new(255, 92, 24),
                    MAT_EMISSIVE,
                    lava_em,
                    true,
                );
            }
        }
        9 => {
            // MYTHIC: Oblivion Black-Hole Cape (light-devouring MAT_VOID core + swirling violet accretion rim!)
            push_quad(
                upper,
                Vec3::new(-0.25, 0.54, -0.16),
                Vec3::new(0.25, 0.54, -0.16),
                Vec3::new(0.40 + sway_x, -0.56, billow - 0.03),
                Vec3::new(-0.40 + sway_x, -0.56, billow - 0.03),
                Rgb::BLACK,
                MAT_VOID,
                0.0,
                true,
            );
            // Swirling violet gravitational event-horizon shards orbiting the void core!
            let center = Vec3::new(sway_x * 0.5, 0.0, -0.24 - leg_swing_abs * 0.10);
            for i in 0..6 {
                let ang = t * 2.6 + (i as f32) * (TAU / 6.0);
                let ox = ang.cos() * 0.24;
                let oy = ang.sin() * 0.36;
                push_octahedron(
                    upper,
                    center + Vec3::new(ox, oy, -0.02),
                    0.038,
                    0.055,
                    Rgb::UMBRAL,
                    MAT_EMISSIVE,
                    1.45,
                );
            }
        }
        _ => {}
    }
}

/// Builds one of 7 distinct 3D Shield meshes (`0..=6` matching `ShieldId`).
pub fn build_shield_mesh(style: u8) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(32);
    match style {
        0 => {
            // Tattered Buckler: compact octagonal dueling buckler
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.0, -0.025), Vec3::new(0.0, 0.0, 0.025), 0.19, 0.17, 6, true, true, Rgb::RUST, MAT_METAL, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, 0.0, 0.045), 0.06, 0.06, Rgb::IRON, MAT_METAL, 0.0);
        }
        1 => {
            // Ashwood Round Shield: medium charred-oak round shield with iron rim boss
            push_frustum_prism(&mut tris, Vec3::new(0.0, 0.0, -0.028), Vec3::new(0.0, 0.0, 0.028), 0.27, 0.25, 8, true, true, Rgb::new(86, 56, 38), MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.0, 0.0, 0.05), 0.08, 0.08, Rgb::IRON, MAT_METAL, 0.0);
        }
        3 => {
            // Spiked Bone Shield: dark bone targe bristling with outward spikes!
            push_box(&mut tris, Vec3::ZERO, Vec3::new(0.22, 0.30, 0.032), Rgb::ASH.lerp(Rgb::DARK_STONE, 0.45), MAT_STONE, 0.0);
            for (sx, sy) in [(0.0f32, 0.0f32), (-0.11, 0.14), (0.11, 0.14), (-0.11, -0.14), (0.11, -0.14)] {
                push_frustum_prism(&mut tris, Vec3::new(sx, sy, 0.032), Vec3::new(sx * 1.15, sy * 1.15, 0.18), 0.036, 0.0, 4, true, false, Rgb::BLOOD.lerp(Rgb::ASH, 0.55), MAT_METAL, 0.0);
            }
        }
        4 => {
            // Silver Crest Shield: mirror-polished reflective MAT_POLISHED_METAL heater shield
            push_box(&mut tris, Vec3::ZERO, Vec3::new(0.23, 0.34, 0.034), Rgb::WHITE, MAT_POLISHED_METAL, 0.0);
            push_box(&mut tris, Vec3::new(0.0, 0.04, 0.036), Vec3::new(0.05, 0.24, 0.014), Rgb::GOLD, MAT_POLISHED_METAL, 0.12);
            push_box(&mut tris, Vec3::new(0.0, 0.08, 0.036), Vec3::new(0.15, 0.045, 0.014), Rgb::GOLD, MAT_POLISHED_METAL, 0.12);
        }
        5 => {
            // Tower Greatshield: massive rectangular riveted iron fortress door!
            push_box(&mut tris, Vec3::ZERO, Vec3::new(0.32, 0.58, 0.052), Rgb::new(62, 68, 80), MAT_METAL, 0.0);
            push_box(&mut tris, Vec3::new(0.0, 0.0, 0.055), Vec3::new(0.06, 0.52, 0.018), Rgb::IRON, MAT_METAL, 0.0);
            push_box(&mut tris, Vec3::new(0.0, 0.20, 0.055), Vec3::new(0.28, 0.045, 0.018), Rgb::RUST, MAT_METAL, 0.0);
            push_box(&mut tris, Vec3::new(0.0, -0.20, 0.055), Vec3::new(0.28, 0.045, 0.018), Rgb::RUST, MAT_METAL, 0.0);
        }
        6 => {
            // Obsidian Caldera Greatshield: volcanic monolith shield with glowing lava fissures!
            push_box(&mut tris, Vec3::ZERO, Vec3::new(0.34, 0.62, 0.056), Rgb::ABYSS.lerp(Rgb::DARK_STONE, 0.35), MAT_METAL, 0.0);
            push_box(&mut tris, Vec3::new(0.0, 0.0, 0.058), Vec3::new(0.045, 0.52, 0.018), Rgb::EMBER, MAT_EMISSIVE, 1.45);
            push_box(&mut tris, Vec3::new(0.0, 0.12, 0.058), Vec3::new(0.26, 0.038, 0.018), Rgb::EMBER, MAT_EMISSIVE, 1.35);
            push_octahedron(&mut tris, Vec3::new(0.0, 0.0, 0.085), 0.11, 0.14, Rgb::GOLD, MAT_EMISSIVE, 1.55);
        }
        _ => {
            // 2: Iron Kite Shield (default classic steel kite)
            push_box(&mut tris, Vec3::ZERO, Vec3::new(0.22, 0.34, 0.035), Rgb::DARK_STONE.lerp(Rgb::IRON, 0.48), MAT_METAL, 0.0);
            push_box(&mut tris, Vec3::new(0.0, 0.0, 0.036), Vec3::new(0.035, 0.28, 0.012), Rgb::IRON, MAT_METAL, 0.0);
        }
    }
    tris
}

/// Builds a physical 3D friendly NPC mesh (`role_style`: 0=Keeper, 1=Forgemaster,
/// 2=Scholar, 3=CalderaKnight, 4=Hunter) with subtle idle breathing sway.
pub fn build_npc_mesh(cloak_color: Rgb, role_style: u8, time: f32) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(96);
    let sway = if time.is_finite() { (time * 1.7).sin() * 0.02 } else { 0.0 };

    // Robed lower pedestal / legs
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.92, 0.0),
        0.30,
        0.21,
        6,
        true,
        true,
        Rgb::DARK_STONE.lerp(cloak_color, 0.25),
        MAT_STONE,
        0.0,
    );
    // Upper torso & cloak mantle
    let torso_mat = if matches!(role_style, 1 | 3) {
        MAT_POLISHED_METAL
    } else {
        MAT_STONE
    };
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.23, 0.88, -0.15),
        Vec3::new(0.23, 1.48 + sway, 0.15),
        cloak_color.lerp(Rgb::DARK_STONE, 0.45),
        torso_mat,
        0.0,
    );
    // Flowing cloak back panel
    push_quad(
        &mut tris,
        Vec3::new(-0.26, 1.44 + sway, -0.16),
        Vec3::new(0.26, 1.44 + sway, -0.16),
        Vec3::new(0.36, 0.14, -0.28),
        Vec3::new(-0.36, 0.14, -0.28),
        cloak_color,
        MAT_STONE,
        0.0,
        true,
    );
    // Arms + role-distinct prop (Lantern / Forge Hammer / Starlight Staff / Shield / Hunter Blade)
    push_oriented_box(&mut tris, Vec3::new(-0.28, 1.40, 0.0), Vec3::new(-0.32, 0.98, 0.18), 0.065, 0.065, Rgb::DARK_STONE, MAT_STONE, 0.0);
    push_oriented_box(&mut tris, Vec3::new(0.28, 1.40, 0.0), Vec3::new(0.32, 0.98, 0.18), 0.065, 0.065, Rgb::DARK_STONE, MAT_STONE, 0.0);

    match role_style {
        0 => {
            // Veyra: hooded pale cowl + glowing starlight lantern
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.48, 0.0), Vec3::new(0.0, 1.88 + sway, -0.02), 0.15, 0.04, 6, true, true, cloak_color, MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(-0.34, 1.05, 0.30), 0.08, 0.11, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.4);
        }
        1 => {
            // Doran: broad iron helm + glowing ember smithing hammer
            push_box_bounds(&mut tris, Vec3::new(-0.14, 1.48, -0.14), Vec3::new(0.14, 1.80 + sway, 0.14), Rgb::IRON, MAT_POLISHED_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(-0.32, 0.85, 0.22), Vec3::new(-0.32, 1.55, 0.28), 0.03, 0.03, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.48, 1.44, 0.18), Vec3::new(-0.16, 1.66, 0.38), Rgb::EMBER, MAT_EMISSIVE, 0.95);
        }
        2 => {
            // Selen: wide scholar hat + Pale Glint Staff
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.48, 0.0), Vec3::new(0.0, 1.76 + sway, 0.0), 0.13, 0.11, 6, true, true, Rgb::ASH, MAT_ICE, 0.1);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.74 + sway, 0.0), Vec3::new(0.0, 1.78 + sway, 0.0), 0.36, 0.32, 8, true, true, cloak_color, MAT_STONE, 0.0);
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.78 + sway, 0.0), Vec3::new(0.0, 2.02 + sway, -0.04), 0.13, 0.02, 6, true, true, cloak_color, MAT_STONE, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.34, 0.10, 0.22), Vec3::new(0.34, 1.92, 0.24), 0.025, 0.025, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.34, 2.02, 0.24), 0.11, 0.15, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.5);
        }
        3 => {
            // Kael: horned Caldera helm + volcanic greatsword planted in front
            push_box_bounds(&mut tris, Vec3::new(-0.15, 1.48, -0.15), Vec3::new(0.15, 1.82 + sway, 0.15), Rgb::new(46, 36, 40), MAT_METAL, 0.0);
            push_box_bounds(&mut tris, Vec3::new(-0.09, 1.62, 0.12), Vec3::new(0.09, 1.68, 0.17), Rgb::EMBER, MAT_EMISSIVE, 1.3);
            push_box_bounds(&mut tris, Vec3::new(-0.04, 0.02, 0.32), Vec3::new(0.04, 1.32, 0.38), Rgb::IRON, MAT_POLISHED_METAL, 0.0);
        }
        _ => {
            // Marrow: peaked hunter tricorne cowl + umbral charm
            push_frustum_prism(&mut tris, Vec3::new(0.0, 1.48, 0.0), Vec3::new(0.0, 1.90 + sway, -0.04), 0.15, 0.03, 5, true, true, Rgb::ABYSS.lerp(Rgb::UMBRAL, 0.4), MAT_STONE, 0.0);
            push_octahedron(&mut tris, Vec3::new(0.34, 1.05, 0.28), 0.08, 0.11, Rgb::UMBRAL, MAT_EMISSIVE, 1.45);
        }
    }
    tris
}

pub fn build_player_mesh(pose: &ActorPose, weapon: WeaponMeshKind) -> Vec<Triangle3D> {
    let a = compute_pose_angles(pose);
    let rig = compute_player_rig(pose);
    let torso_style = pose.armor_style;
    let head_style = pose.head_style.unwrap_or(torso_style);
    let gloves_style = pose.gloves_style.unwrap_or(torso_style);
    let legs_style = pose.legs_style.unwrap_or(torso_style);
    let boots_style = pose.boots_style.unwrap_or(torso_style);
    let cape_style = pose.cape_style.unwrap_or(match torso_style {
        ArmorMeshStyle::TatteredShroud => 1,
        ArmorMeshStyle::AshenKnightPlate => 3,
        ArmorMeshStyle::WeepingCryptRobes => 2,
        ArmorMeshStyle::RustedSentinelMail => 2,
        ArmorMeshStyle::BlackIronJuggernaut => 1,
        ArmorMeshStyle::SepulcherLordRegalia => 3,
        ArmorMeshStyle::PaleScholarRobes => 4,
        ArmorMeshStyle::FrostfangIceplate => 4,
        ArmorMeshStyle::CalderaObsidianPlate => 5,
    });

    let pal = armor_palette(torso_style);
    let gloves_pal = armor_palette(gloves_style);
    let legs_pal = armor_palette(legs_style);
    let boots_pal = armor_palette(boots_style);
    let mut tris = Vec::with_capacity(280);

    let hip_y = (0.86 + a.bob_y + rig.hip_drop).max(0.48);

    // Modular Legs (hip -> knee) + Boots (knee -> foot + armored boot toe)!
    for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
        let hip = Vec3::new(sign * 0.14, hip_y, rig.step_z * 0.65);
        let stride_z = 0.86 * swing.sin() + sign * rig.step_z * 0.55;
        let foot = Vec3::new(sign * 0.14, (hip_y - 0.86 * swing.cos()).max(0.0), stride_z);
        let knee = hip.lerp(foot, 0.52);
        push_oriented_box(
            &mut tris,
            hip,
            knee,
            legs_pal.leg_radius,
            legs_pal.leg_radius,
            legs_pal.limb_col,
            legs_pal.limb_mat,
            0.0,
        );
        push_oriented_box(
            &mut tris,
            knee,
            foot,
            boots_pal.leg_radius * 0.96,
            boots_pal.leg_radius * 1.05,
            boots_pal.limb_col,
            boots_pal.limb_mat,
            0.0,
        );
    }

    let (torso_mat, r_elbow, r_hand, weapon_socket) =
        compute_player_weapon_transform(pose, weapon, &rig);

    let mut upper = Vec::with_capacity(180);
    build_player_torso(&mut upper, torso_style);
    build_player_head(&mut upper, head_style);
    build_player_cape(&mut upper, cape_style, pose.anim_time, a.leg_swing.abs());

    // Articulated 2-segment Right Arm (upper arm = Torso, forearm gauntlet = Gloves!)
    let r_shoulder = Vec3::new(-0.28, 0.50, 0.0);
    push_oriented_box(
        &mut upper,
        r_shoulder,
        r_elbow,
        pal.arm_radius,
        pal.arm_radius,
        pal.limb_col,
        pal.limb_mat,
        0.0,
    );
    push_oriented_box(
        &mut upper,
        r_elbow,
        r_hand,
        gloves_pal.arm_radius * 0.94,
        gloves_pal.arm_radius * 0.94,
        gloves_pal.limb_col,
        gloves_pal.limb_mat,
        0.0,
    );

    append_weapon_in_socket_ex(
        &mut upper,
        weapon,
        pose.weapon_transformed,
        weapon_socket,
        0.92,
        pose.resin_color,
    );

    // Articulated 2-segment Left Arm (2-bone IK gripping weapon hilt for heavy/2H weapons,
    // or standard free / raised-shield guard posture)
    let l_shoulder = Vec3::new(0.28, 0.50, 0.0);
    let (l_elbow, l_hand, l_arm_rot) = if rig.two_handed {
        let grip_target = weapon_socket.transform_point3(rig.offhand_grip_local);
        let (elb, hnd) = solve_two_bone_elbow(
            l_shoulder,
            grip_target,
            0.29,
            0.28,
            Vec3::new(0.85, -0.30, 0.12),
        );
        (elb, hnd, Mat4::IDENTITY)
    } else {
        let upper_rot = Mat4::from_rotation_x(rig.l_pitch) * Mat4::from_rotation_z(rig.l_roll);
        let elb = l_shoulder + upper_rot.transform_vector3(Vec3::new(0.0, -0.26, 0.05));
        let fore_rot = Mat4::from_rotation_x(rig.l_pitch - rig.l_elbow_bend)
            * Mat4::from_rotation_z(rig.l_roll);
        let hnd = elb + fore_rot.transform_vector3(Vec3::new(0.0, -0.24, 0.12));
        (elb, hnd, upper_rot)
    };
    push_oriented_box(
        &mut upper,
        l_shoulder,
        l_elbow,
        pal.arm_radius,
        pal.arm_radius,
        pal.limb_col,
        pal.limb_mat,
        0.0,
    );
    push_oriented_box(
        &mut upper,
        l_elbow,
        l_hand,
        gloves_pal.arm_radius * 0.94,
        gloves_pal.arm_radius * 0.94,
        gloves_pal.limb_col,
        gloves_pal.limb_mat,
        0.0,
    );

    if let Some(lw) = pose.left_weapon_mesh {
        // Dual-wielding Left-Hand Weapon!
        let lw_rot = l_arm_rot * Mat4::from_rotation_x(0.82 - pose.left_attack_t * 0.65);
        let lw_socket = Mat4::from_translation(l_hand) * lw_rot;
        append_weapon_in_socket(&mut upper, lw, lw_socket, 0.88, None);
    } else if let Some(cat_style) = pose.left_catalyst_style {
        // Left-Hand Spell Catalyst (Pale Glint Staff or Ember Ash Talisman)
        let cat_mat = Mat4::from_translation(l_hand) * l_arm_rot * Mat4::from_rotation_x(0.75);
        let mut c_tris = Vec::with_capacity(28);
        if cat_style == 0 {
            push_frustum_prism(&mut c_tris, Vec3::new(0.0, -0.32, 0.0), Vec3::new(0.0, 0.86, 0.0), 0.024, 0.022, 6, true, true, Rgb::DARK_STONE, MAT_STONE, 0.0);
            push_octahedron(&mut c_tris, Vec3::new(0.0, 0.94, 0.0), 0.09, 0.14, Rgb::PALE_FLAME, MAT_EMISSIVE, 1.45);
        } else {
            push_box_bounds(&mut c_tris, Vec3::new(-0.07, -0.02, -0.02), Vec3::new(0.07, 0.22, 0.02), Rgb::GOLD, MAT_METAL, 0.2);
            push_octahedron(&mut c_tris, Vec3::new(0.0, 0.14, 0.05), 0.07, 0.09, Rgb::EMBER, MAT_EMISSIVE, 1.45);
        }
        transform_mesh(&mut c_tris, cat_mat);
        upper.extend(c_tris);
    } else if pose.has_shield {
        let bash_fwd = (sanitize_unit(pose.left_attack_t) * PI).sin();
        let shield_rot = if pose.guard || bash_fwd > 0.05 {
            l_arm_rot * Mat4::from_rotation_x(0.88)
        } else {
            l_arm_rot * Mat4::from_rotation_y(0.72)
        };
        let shield_offset = if pose.guard || bash_fwd > 0.05 {
            Vec3::new(-0.04, 0.02, 0.10 + bash_fwd * 0.24)
        } else if rig.two_handed {
            Vec3::new(0.14, -0.04, -0.08)
        } else {
            Vec3::new(0.06, 0.02, 0.08)
        };
        let shield_mat = Mat4::from_translation(l_hand + shield_offset) * shield_rot;
        let mut s_tris = build_shield_mesh(pose.shield_style);
        transform_mesh(&mut s_tris, shield_mat);
        upper.extend(s_tris);
    }

    // Glowing channeling orb between hands while charging a magic spell!
    if pose.charge_t > 0.05 && pose.charge_is_magic {
        let ct = sanitize_unit(pose.charge_t);
        let orb_pos = (r_hand + l_hand) * 0.5 + Vec3::new(0.0, 0.05, 0.16);
        let orb_col = if pose.left_catalyst_style == Some(1) {
            Rgb::EMBER
        } else {
            Rgb::PALE_FLAME
        };
        push_octahedron(&mut upper, orb_pos, 0.06 + ct * 0.10, 0.06 + ct * 0.10, orb_col, MAT_EMISSIVE, 1.4 + ct * 0.9);
    }

    transform_mesh(&mut upper, torso_mat);
    tris.extend(upper);

    if rig.roll_pitch.abs() > 1e-4 {
        let m = Mat4::from_translation(Vec3::new(0.0, 0.90 + rig.roll_crouch_y, 0.0))
            * Mat4::from_rotation_x(rig.roll_pitch)
            * Mat4::from_translation(Vec3::new(0.0, -0.90, 0.0));
        transform_mesh(&mut tris, m);
    }
    apply_hit_flash(&mut tris, pose.hit_flash);
    tris
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EnemyMeshKind {
    HollowHusk = 0,
    AshHound = 1,
    BoneCrossbowman = 2,
    BloodFlagellant = 3,
    BlackIronKnight = 4,
    ShadowStalker = 5,
}

impl EnemyMeshKind {
    pub const ALL: [Self; 6] = [
        Self::HollowHusk,
        Self::AshHound,
        Self::BoneCrossbowman,
        Self::BloodFlagellant,
        Self::BlackIronKnight,
        Self::ShadowStalker,
    ];

    #[inline]
    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::HollowHusk)
    }

    #[inline]
    pub const fn to_index(self) -> usize {
        self as usize
    }
}

pub fn build_enemy_mesh(kind: EnemyMeshKind, pose: &ActorPose) -> Vec<Triangle3D> {
    let a = compute_pose_angles(pose);
    let mut tris = Vec::with_capacity(110);

    match kind {
        EnemyMeshKind::HollowHusk => {
            let hip_y = 0.80 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.12, hip_y, 0.0);
                let foot = hip + Vec3::new(0.0, -0.80 * swing.cos(), 0.80 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.06, 0.06, Rgb::ASH.scale(0.8), MAT_FLESH, 0.0);
            }
            let mut upper = Vec::with_capacity(48);
            // Hunched withered torso & gaunt skull
            push_box_bounds(&mut upper, Vec3::new(-0.16, 0.0, -0.11), Vec3::new(0.16, 0.52, 0.11), Rgb::ASH, MAT_FLESH, 0.0);
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.52, 0.05), Vec3::new(0.0, 0.80, 0.12), 0.11, 0.09, 6, true, true, Rgb::ASH, MAT_FLESH, 0.0);
            let r_sh = Vec3::new(-0.20, 0.46, 0.04);
            let r_rot = Mat4::from_rotation_x(a.r_arm_pitch - 0.35) * Mat4::from_rotation_z(a.r_arm_roll);
            let r_hand = r_sh + r_rot.transform_vector3(Vec3::new(0.0, -0.44, 0.14));
            push_oriented_box(&mut upper, r_sh, r_hand, 0.045, 0.045, Rgb::ASH, MAT_FLESH, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::ForgottenBlade,
                Mat4::from_translation(r_hand) * r_rot * Mat4::from_rotation_x(65f32.to_radians() + a.weapon_pitch),
                0.78,
                None,
            );
            let l_sh = Vec3::new(0.20, 0.46, 0.04);
            let l_rot = Mat4::from_rotation_x(a.l_arm_pitch - 0.35) * Mat4::from_rotation_z(a.l_arm_roll);
            let l_hand = l_sh + l_rot.transform_vector3(Vec3::new(0.0, -0.42, 0.14));
            push_oriented_box(&mut upper, l_sh, l_hand, 0.042, 0.042, Rgb::ASH, MAT_FLESH, 0.0);
            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(0.26 + a.torso_pitch),
            );
            tris.extend(upper);
        }
        EnemyMeshKind::AshHound => {
            // Quadruped hound (~0.92 high, ~1.55 long)
            let body_y = 0.54 + a.bob_y * 0.8;
            let stride = a.leg_swing;
            let legs = [
                (Vec3::new(-0.16, body_y, 0.42), stride),
                (Vec3::new(0.16, body_y, 0.42), -stride),
                (Vec3::new(-0.16, body_y, -0.38), -stride),
                (Vec3::new(0.16, body_y, -0.38), stride),
            ];
            for (hip, sw) in legs {
                let paw = hip + Vec3::new(0.0, -body_y * sw.cos(), body_y * sw.sin());
                push_oriented_box(&mut tris, hip, paw, 0.045, 0.05, Rgb::DARK_STONE, MAT_FLESH, 0.0);
            }
            push_box_bounds(&mut tris, Vec3::new(-0.19, body_y - 0.12, -0.46), Vec3::new(0.19, body_y + 0.18, 0.48), Rgb::DARK_STONE.lerp(Rgb::ASH, 0.25), MAT_FLESH, 0.0);
            // Snarling horned head + glowing blood eyes
            let atk = sanitize_unit(pose.attack_t);
            let lunge = if atk > 0.01 { 0.22 * (atk * PI).sin() } else { 0.0 };
            let head_c = Vec3::new(0.0, body_y + 0.16, 0.62 + lunge);
            push_frustum_prism(&mut tris, head_c - Vec3::new(0.0, 0.0, 0.16), head_c + Vec3::new(0.0, -0.02, 0.22), 0.14, 0.07, 6, true, true, Rgb::ASH, MAT_FLESH, 0.0);
            for sx in [-0.07f32, 0.07] {
                push_octahedron(&mut tris, head_c + Vec3::new(sx, 0.06, 0.08), 0.025, 0.025, Rgb::BLOOD, MAT_EMISSIVE, 1.3);
            }
            // Jagged tail
            push_frustum_prism(&mut tris, Vec3::new(0.0, body_y + 0.08, -0.46), Vec3::new(0.0, body_y + 0.28, -0.82), 0.05, 0.0, 4, true, false, Rgb::DARK_STONE, MAT_FLESH, 0.0);
        }
        EnemyMeshKind::BoneCrossbowman => {
            let hip_y = 0.82 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.13, hip_y, 0.0);
                let foot = hip + Vec3::new(0.0, -0.82 * swing.cos(), 0.82 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.055, 0.055, Rgb::ASH, MAT_STONE, 0.0);
            }
            let mut upper = Vec::with_capacity(60);
            // Skeletal ribcage + spine + skull
            push_box_bounds(&mut upper, Vec3::new(-0.18, 0.0, -0.10), Vec3::new(0.18, 0.50, 0.10), Rgb::ASH, MAT_STONE, 0.0);
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.52, 0.0), Vec3::new(0.0, 0.84, 0.02), 0.12, 0.10, 6, true, true, Rgb::WHITE, MAT_STONE, 0.0);
            let atk = sanitize_unit(pose.attack_t);
            let aim_pitch = if atk > 0.01 { -0.15 } else { 0.0 };
            let r_sh = Vec3::new(-0.22, 0.44, 0.0);
            let r_hand = Vec3::new(-0.08, 0.38, 0.34);
            push_oriented_box(&mut upper, r_sh, r_hand, 0.045, 0.045, Rgb::ASH, MAT_STONE, 0.0);
            push_oriented_box(&mut upper, Vec3::new(0.22, 0.44, 0.0), Vec3::new(0.04, 0.38, 0.36), 0.045, 0.045, Rgb::ASH, MAT_STONE, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::BoneCrossbow,
                Mat4::from_translation(Vec3::new(0.0, 0.38, 0.36)) * Mat4::from_rotation_x(aim_pitch),
                0.88,
                None,
            );
            transform_mesh(&mut upper, Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0)) * Mat4::from_rotation_x(a.torso_pitch));
            tris.extend(upper);
        }
        EnemyMeshKind::BloodFlagellant => {
            let hip_y = 0.88 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.14, hip_y, 0.0);
                let foot = hip + Vec3::new(0.0, -0.88 * swing.cos(), 0.88 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.075, 0.075, Rgb::DARK_BLOOD, MAT_BLOOD, 0.0);
            }
            let mut upper = Vec::with_capacity(64);
            // Tall blood-soaked cultist robe & spiked iron penitent hood
            push_frustum_prism(&mut upper, Vec3::new(0.0, -0.18, 0.0), Vec3::new(0.0, 0.56, 0.0), 0.28, 0.20, 6, true, true, Rgb::DARK_BLOOD, MAT_BLOOD, 0.0);
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.56, 0.0), Vec3::new(0.0, 0.96, 0.04), 0.14, 0.04, 6, true, true, Rgb::IRON, MAT_METAL, 0.0);
            // Spiked crown ring
            for i in 0..4 {
                let ang = TAU * i as f32 / 4.0;
                push_frustum_prism(
                    &mut upper,
                    Vec3::new(ang.cos() * 0.12, 0.72, ang.sin() * 0.12),
                    Vec3::new(ang.cos() * 0.24, 0.84, ang.sin() * 0.24),
                    0.028,
                    0.0,
                    4,
                    true,
                    false,
                    Rgb::BLOOD,
                    MAT_BLOOD,
                    0.0,
                );
            }
            let r_sh = Vec3::new(-0.24, 0.48, 0.0);
            let r_rot = Mat4::from_rotation_x(a.r_arm_pitch) * Mat4::from_rotation_z(a.r_arm_roll);
            let r_hand = r_sh + r_rot.transform_vector3(Vec3::new(0.0, -0.46, 0.15));
            push_oriented_box(&mut upper, r_sh, r_hand, 0.055, 0.055, Rgb::ASH.lerp(Rgb::BLOOD, 0.5), MAT_FLESH, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::AshCleaver,
                Mat4::from_translation(r_hand) * r_rot * Mat4::from_rotation_x(72f32.to_radians() + a.weapon_pitch),
                0.76,
                None,
            );
            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(a.torso_pitch),
            );
            tris.extend(upper);
        }
        EnemyMeshKind::BlackIronKnight => {
            // Towering broad-shouldered black-iron knight (~2.15 tall)
            let hip_y = 1.02 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.19, hip_y, 0.0);
                let foot = hip + Vec3::new(0.0, -1.02 * swing.cos(), 1.02 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.115, 0.115, Rgb::DARK_STONE, MAT_METAL, 0.0);
            }
            let mut upper = Vec::with_capacity(80);
            push_box_bounds(&mut upper, Vec3::new(-0.30, 0.0, -0.18), Vec3::new(0.30, 0.68, 0.18), Rgb::DARK_STONE, MAT_METAL, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_box_bounds(&mut upper, Vec3::new(sign * 0.34 - 0.14, 0.48, -0.18), Vec3::new(sign * 0.34 + 0.14, 0.76, 0.18), Rgb::IRON, MAT_METAL, 0.0);
                push_frustum_prism(&mut upper, Vec3::new(sign * 0.12, 0.98, 0.0), Vec3::new(sign * 0.24, 1.24, 0.0), 0.045, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
            }
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.68, 0.0), Vec3::new(0.0, 1.06, 0.0), 0.18, 0.15, 6, true, true, Rgb::DARK_STONE, MAT_METAL, 0.0);
            let r_sh = Vec3::new(-0.38, 0.58, 0.0);
            let r_rot = Mat4::from_rotation_x(a.r_arm_pitch) * Mat4::from_rotation_z(a.r_arm_roll);
            let r_hand = r_sh + r_rot.transform_vector3(Vec3::new(0.0, -0.54, 0.18));
            push_oriented_box(&mut upper, r_sh, r_hand, 0.085, 0.085, Rgb::IRON, MAT_METAL, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::RustedClaymore,
                Mat4::from_translation(r_hand) * r_rot * Mat4::from_rotation_x(68f32.to_radians() + a.weapon_pitch),
                0.96,
                None,
            );
            // Massive tower shield on left arm
            let l_sh = Vec3::new(0.38, 0.58, 0.0);
            let l_rot = Mat4::from_rotation_x(a.l_arm_pitch) * Mat4::from_rotation_z(a.l_arm_roll);
            let l_hand = l_sh + l_rot.transform_vector3(Vec3::new(0.0, -0.46, 0.22));
            push_oriented_box(&mut upper, l_sh, l_hand, 0.085, 0.085, Rgb::IRON, MAT_METAL, 0.0);
            let shield_rot = if pose.guard {
                l_rot * Mat4::from_rotation_x(0.88)
            } else {
                l_rot
            };
            let shield_offset = if pose.guard {
                Vec3::new(-0.06, 0.05, 0.12)
            } else {
                Vec3::new(0.06, 0.05, 0.12)
            };
            push_transformed_box(
                &mut upper,
                Mat4::from_translation(l_hand + shield_offset) * shield_rot,
                Vec3::new(0.28, 0.52, 0.05),
                Rgb::DARK_STONE,
                MAT_METAL,
                0.0,
            );
            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(a.torso_pitch),
            );
            tris.extend(upper);
        }
        EnemyMeshKind::ShadowStalker => {
            // Crouched angular stealth assassin with glowing umbral eyes & twin blades
            let hip_y = 0.72 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.15, hip_y, -0.06);
                let foot = hip + Vec3::new(0.0, -0.72 * swing.cos(), 0.72 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.065, 0.065, Rgb::ABYSS, MAT_STONE, 0.0);
            }
            let mut upper = Vec::with_capacity(64);
            push_box_bounds(&mut upper, Vec3::new(-0.18, 0.0, -0.12), Vec3::new(0.18, 0.52, 0.12), Rgb::ABYSS, MAT_STONE, 0.0);
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.52, 0.04), Vec3::new(0.0, 0.82, 0.16), 0.13, 0.05, 6, true, true, Rgb::ABYSS, MAT_STONE, 0.0);
            for sx in [-0.05f32, 0.05] {
                push_octahedron(&mut upper, Vec3::new(sx, 0.66, 0.16), 0.024, 0.024, Rgb::UMBRAL, MAT_EMISSIVE, 1.45);
            }
            for (sign, pitch, roll) in [(-1.0f32, a.r_arm_pitch, a.r_arm_roll), (1.0f32, a.l_arm_pitch, a.l_arm_roll)] {
                let sh = Vec3::new(sign * 0.22, 0.44, 0.04);
                let rot = Mat4::from_rotation_x(pitch - 0.35) * Mat4::from_rotation_z(roll);
                let hand = sh + rot.transform_vector3(Vec3::new(0.0, -0.44, 0.18));
                push_oriented_box(&mut upper, sh, hand, 0.05, 0.05, Rgb::ABYSS, MAT_STONE, 0.0);
                let wp = if sign < 0.0 { a.weapon_pitch } else { 0.0 };
                append_weapon_in_socket(
                    &mut upper,
                    WeaponMeshKind::BloodlettingDirk,
                    Mat4::from_translation(hand) * rot * Mat4::from_rotation_x(78f32.to_radians() + wp),
                    0.95,
                    Some(Rgb::UMBRAL),
                );
            }
            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(0.32 + a.torso_pitch),
            );
            tris.extend(upper);
        }
    }

    wrap_roll_if_needed(&mut tris, &a, 0.90);
    apply_hit_flash(&mut tris, pose.hit_flash);
    tris
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BossMeshKind {
    Syrith = 0,
    Malakor = 1,
    Vaelor = 2,
    Ignis = 3,
}

impl BossMeshKind {
    pub const ALL: [Self; 4] = [Self::Syrith, Self::Malakor, Self::Vaelor, Self::Ignis];

    #[inline]
    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::Syrith)
    }

    #[inline]
    pub const fn to_index(self) -> usize {
        self as usize
    }
}

pub fn build_boss_mesh(
    kind: BossMeshKind,
    pose: &ActorPose,
    armor_cracked: bool,
) -> Vec<Triangle3D> {
    let a = compute_pose_angles(pose);
    let mut tris = Vec::with_capacity(200);

    match kind {
        BossMeshKind::Syrith => {
            // Matron of the Weeping Crypt (~2.60 tall): sweeping shroud, crescent crown, twin umbral blades
            let base_y = 0.0 + a.bob_y;
            push_frustum_prism(
                &mut tris,
                Vec3::new(0.0, base_y, 0.0),
                Vec3::new(0.0, base_y + 1.38, 0.0),
                0.56,
                0.24,
                8,
                true,
                true,
                Rgb::ABYSS.lerp(Rgb::UMBRAL, 0.18),
                MAT_STONE,
                0.0,
            );
            let mut upper = Vec::with_capacity(110);
            push_box_bounds(&mut upper, Vec3::new(-0.22, 0.0, -0.14), Vec3::new(0.22, 0.68, 0.14), Rgb::DARK_STONE, MAT_METAL, 0.0);
            // Elongated head + crescent veil horns
            let eye_em = if pose.phase2 { 1.65 } else { 1.10 };
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.68, 0.0), Vec3::new(0.0, 1.12, 0.02), 0.15, 0.11, 6, true, true, Rgb::ASH, MAT_FLESH, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_oriented_box(&mut upper, Vec3::new(sign * 0.10, 0.98, 0.0), Vec3::new(sign * 0.38, 1.44, -0.08), 0.04, 0.025, Rgb::UMBRAL, MAT_EMISSIVE, eye_em);
                push_octahedron(&mut upper, Vec3::new(sign * 0.06, 0.90, 0.12), 0.025, 0.025, Rgb::UMBRAL, MAT_EMISSIVE, eye_em);
            }
            // Twin articulated claw-blade arms
            for (sign, pitch, roll) in [(-1.0f32, a.r_arm_pitch, a.r_arm_roll), (1.0f32, a.l_arm_pitch, a.l_arm_roll)] {
                let sh = Vec3::new(sign * 0.28, 0.60, 0.0);
                let rot = Mat4::from_rotation_x(pitch) * Mat4::from_rotation_z(roll);
                let hand = sh + rot.transform_vector3(Vec3::new(0.0, -0.62, 0.22));
                push_oriented_box(&mut upper, sh, hand, 0.06, 0.06, Rgb::DARK_STONE, MAT_METAL, 0.0);
                let wp = if sign < 0.0 { a.weapon_pitch } else { 0.0 };
                append_weapon_in_socket(
                    &mut upper,
                    WeaponMeshKind::UmbralStiletto,
                    Mat4::from_translation(hand) * rot * Mat4::from_rotation_x(68f32.to_radians() + wp),
                    1.25,
                    if pose.phase2 { Some(Rgb::UMBRAL) } else { None },
                );
            }
            // Phase 2: 4 unfurled umbral shadow wings
            if pose.phase2 {
                for sign in [-1.0f32, 1.0f32] {
                    for (wy, span, drop) in [(0.62f32, 1.28f32, 0.95f32), (0.36f32, 1.05f32, 0.15f32)] {
                        let w0 = Vec3::new(sign * 0.14, wy, -0.16);
                        let w1 = Vec3::new(sign * span, wy + drop, -0.45);
                        let w2 = Vec3::new(sign * (span * 0.55), wy - 0.35, -0.35);
                        push_tri_checked(&mut upper, w0, w1, w2, Rgb::UMBRAL, MAT_EMISSIVE, 1.35, true);
                    }
                }
            }
            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, base_y + 1.36, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(a.torso_pitch),
            );
            tris.extend(upper);
        }
        BossMeshKind::Malakor => {
            // The Iron Ossuary (~3.40 tall): colossal horned juggernaut with crackable armor core
            let hip_y = 1.48 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.34, hip_y, 0.0);
                let foot = hip + Vec3::new(0.0, -1.48 * swing.cos(), 1.48 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.19, 0.19, Rgb::IRON, MAT_METAL, 0.0);
            }
            let mut upper = Vec::with_capacity(130);
            let split = if armor_cracked { 0.16 } else { 0.0 };
            let core_em = if pose.phase2 { 1.85 } else if armor_cracked { 1.55 } else { 0.0 };
            if armor_cracked || pose.phase2 {
                // Exposed blazing molten furnace core
                push_octahedron(&mut upper, Vec3::new(0.0, 0.52, 0.06), 0.34, 0.44, Rgb::EMBER, MAT_EMISSIVE, core_em);
            }
            // Split/intact iron chest plates
            if !armor_cracked {
                push_box_bounds(
                    &mut upper,
                    Vec3::new(-0.04, 0.04, -0.31),
                    Vec3::new(0.04, 1.00, 0.33),
                    Rgb::DARK_STONE,
                    MAT_METAL,
                    0.0,
                );
            }
            for sign in [-1.0f32, 1.0f32] {
                let min_x = if sign < 0.0 { -0.52 - split } else { 0.02 + split };
                let max_x = if sign < 0.0 { -0.02 - split } else { 0.52 + split };
                push_box_bounds(&mut upper, Vec3::new(min_x, 0.0, -0.32), Vec3::new(max_x, 1.04, 0.32), Rgb::IRON, MAT_METAL, 0.0);
                // Spiked giant pauldrons
                let px = sign * (0.64 + split * 0.8);
                push_box_bounds(&mut upper, Vec3::new(px - 0.24, 0.72, -0.28), Vec3::new(px + 0.24, 1.18, 0.28), Rgb::RUST, MAT_METAL, 0.0);
                push_frustum_prism(&mut upper, Vec3::new(px, 1.18, 0.0), Vec3::new(px + sign * 0.18, 1.62, 0.0), 0.09, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
            }
            // Horned iron ossuary greathelm (top ~ 3.40)
            push_frustum_prism(&mut upper, Vec3::new(0.0, 1.06, 0.0), Vec3::new(0.0, 1.62, 0.0), 0.28, 0.24, 6, true, true, Rgb::DARK_STONE, MAT_METAL, 0.0);
            for sign in [-1.0f32, 1.0f32] {
                push_frustum_prism(&mut upper, Vec3::new(sign * 0.20, 1.48, 0.0), Vec3::new(sign * 0.52, 1.94, 0.12), 0.08, 0.0, 4, true, false, Rgb::IRON, MAT_METAL, 0.0);
            }
            // Phase 2 dorsal furnace vents
            if pose.phase2 {
                for sign in [-1.0f32, 1.0f32] {
                    push_frustum_prism(&mut upper, Vec3::new(sign * 0.26, 0.96, -0.28), Vec3::new(sign * 0.42, 1.56, -0.46), 0.11, 0.0, 4, true, false, Rgb::EMBER, MAT_EMISSIVE, 1.75);
                }
            }
            // Right arm + OssuaryGreathammer
            let r_sh = Vec3::new(-0.68 - split * 0.6, 0.88, 0.0);
            let r_rot = Mat4::from_rotation_x(a.r_arm_pitch) * Mat4::from_rotation_z(a.r_arm_roll);
            let r_hand = r_sh + r_rot.transform_vector3(Vec3::new(0.0, -0.82, 0.28));
            push_oriented_box(&mut upper, r_sh, r_hand, 0.14, 0.14, Rgb::IRON, MAT_METAL, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::OssuaryGreathammer,
                Mat4::from_translation(r_hand) * r_rot * Mat4::from_rotation_x(66f32.to_radians() + a.weapon_pitch),
                1.35,
                if pose.phase2 { Some(Rgb::EMBER) } else { None },
            );
            let l_sh = Vec3::new(0.68 + split * 0.6, 0.88, 0.0);
            let l_hand = l_sh + Mat4::from_rotation_x(a.l_arm_pitch).transform_vector3(Vec3::new(0.0, -0.80, 0.24));
            push_oriented_box(&mut upper, l_sh, l_hand, 0.14, 0.14, Rgb::IRON, MAT_METAL, 0.0);

            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(a.torso_pitch),
            );
            tris.extend(upper);
        }
        BossMeshKind::Vaelor => {
            // Keeper of the Extinguished Flame (~2.85 tall): crowned ash-king + Pale Flame greatsword
            let hip_y = 1.32 + a.bob_y;
            for (sign, swing) in [(-1.0f32, a.leg_swing), (1.0f32, -a.leg_swing)] {
                let hip = Vec3::new(sign * 0.22, hip_y, 0.0);
                let foot = hip + Vec3::new(0.0, -1.32 * swing.cos(), 1.32 * swing.sin());
                push_oriented_box(&mut tris, hip, foot, 0.125, 0.125, Rgb::DARK_STONE, MAT_METAL, 0.0);
            }
            let mut upper = Vec::with_capacity(120);
            push_box_bounds(&mut upper, Vec3::new(-0.32, 0.0, -0.20), Vec3::new(0.32, 0.86, 0.20), Rgb::DARK_STONE, MAT_METAL, 0.0);
            // Tattered cinder cloak (double_sided: true)
            push_quad(
                &mut upper,
                Vec3::new(-0.34, 0.82, -0.22),
                Vec3::new(0.34, 0.82, -0.22),
                Vec3::new(0.52, -0.95, -0.44),
                Vec3::new(-0.52, -0.95, -0.44),
                Rgb::DARK_STONE.lerp(Rgb::PALE_FLAME, if pose.phase2 { 0.35 } else { 0.08 }),
                MAT_STONE,
                0.0,
                true,
            );
            // Crowned helm (top ~ 2.85)
            push_frustum_prism(&mut upper, Vec3::new(0.0, 0.88, 0.0), Vec3::new(0.0, 1.34, 0.0), 0.19, 0.15, 6, true, true, Rgb::IRON, MAT_METAL, 0.0);
            for i in 0..5 {
                let ang = -0.9 + i as f32 * 0.45;
                let mat_crown = if pose.phase2 { MAT_EMISSIVE } else { MAT_METAL };
                let col_crown = if pose.phase2 { Rgb::PALE_FLAME } else { Rgb::GOLD };
                let em_crown = if pose.phase2 { 1.55 } else { 0.0 };
                push_frustum_prism(
                    &mut upper,
                    Vec3::new(ang.sin() * 0.15, 1.32, ang.cos() * 0.15),
                    Vec3::new(ang.sin() * 0.22, 1.56, ang.cos() * 0.22),
                    0.032,
                    0.0,
                    4,
                    true,
                    false,
                    col_crown,
                    mat_crown,
                    em_crown,
                );
            }
            // Phase 2 Pale Flame mantle crystals & wings
            if pose.phase2 {
                for sign in [-1.0f32, 1.0f32] {
                    push_frustum_prism(
                        &mut upper,
                        Vec3::new(sign * 0.30, 0.78, -0.14),
                        Vec3::new(sign * 0.86, 1.48, -0.34),
                        0.12,
                        0.0,
                        4,
                        true,
                        false,
                        Rgb::PALE_FLAME,
                        MAT_EMISSIVE,
                        1.7,
                    );
                    push_octahedron(
                        &mut upper,
                        Vec3::new(sign * 0.48, 0.94, 0.04),
                        0.12,
                        0.18,
                        Rgb::PALE_FLAME,
                        MAT_ICE,
                        0.5,
                    );
                }
            }
            let r_sh = Vec3::new(-0.40, 0.74, 0.0);
            let r_rot = Mat4::from_rotation_x(a.r_arm_pitch) * Mat4::from_rotation_z(a.r_arm_roll);
            let r_hand = r_sh + r_rot.transform_vector3(Vec3::new(0.0, -0.68, 0.24));
            push_oriented_box(&mut upper, r_sh, r_hand, 0.09, 0.09, Rgb::IRON, MAT_METAL, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::GreatswordOfThePaleFlame,
                Mat4::from_translation(r_hand) * r_rot * Mat4::from_rotation_x(64f32.to_radians() + a.weapon_pitch),
                1.28,
                if pose.phase2 { Some(Rgb::PALE_FLAME) } else { None },
            );
            let l_sh = Vec3::new(0.40, 0.74, 0.0);
            let l_rot = Mat4::from_rotation_x(a.l_arm_pitch) * Mat4::from_rotation_z(a.l_arm_roll);
            let l_hand = l_sh + l_rot.transform_vector3(Vec3::new(0.0, -0.64, 0.22));
            push_oriented_box(&mut upper, l_sh, l_hand, 0.085, 0.085, Rgb::IRON, MAT_METAL, 0.0);

            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(a.torso_pitch),
            );
            tris.extend(upper);
        }
        BossMeshKind::Ignis => {
            // Sovereign of the Ashcrown Caldera (~3.45m volcanic obsidian titan with magma core)
            let hip_y = 1.48 + a.bob_y;
            let obs = Rgb::new(34, 26, 36);
            let magma = Rgb::new(255, 96, 22);
            push_oriented_box(&mut tris, Vec3::new(-0.28, hip_y, 0.0), Vec3::new(-0.32, 0.0, a.leg_swing * 0.4), 0.16, 0.16, obs, MAT_METAL, 0.0);
            push_oriented_box(&mut tris, Vec3::new(0.28, hip_y, 0.0), Vec3::new(0.32, 0.0, -a.leg_swing * 0.4), 0.16, 0.16, obs, MAT_METAL, 0.0);

            let mut upper = Vec::with_capacity(110);
            push_frustum_prism(&mut upper, Vec3::ZERO, Vec3::new(0.0, 1.25, 0.0), 0.44, 0.56, 6, true, true, obs, MAT_METAL, 0.0);
            // Blazing molten caldera core visible through chest armor
            push_octahedron(&mut upper, Vec3::new(0.0, 0.72, 0.36), 0.24, 0.34, magma, MAT_EMISSIVE, if pose.phase2 { 2.2 } else { 1.45 });
            // Crowned volcanic helm with 4 blazing horn spires
            push_frustum_prism(&mut upper, Vec3::new(0.0, 1.26, 0.0), Vec3::new(0.0, 1.72, 0.0), 0.25, 0.20, 6, true, true, obs, MAT_METAL, 0.0);
            for i in 0..4usize {
                let ang = std::f32::consts::FRAC_PI_4 + i as f32 * std::f32::consts::FRAC_PI_2;
                let base = Vec3::new(ang.cos() * 0.22, 1.66, ang.sin() * 0.22);
                let tip = Vec3::new(ang.cos() * 0.38, 2.15, ang.sin() * 0.38);
                push_frustum_prism(&mut upper, base, tip, 0.06, 0.0, 4, false, false, magma, MAT_EMISSIVE, 1.6);
            }
            let r_sh = Vec3::new(-0.56, 1.08, 0.0);
            let r_rot = Mat4::from_rotation_x(a.r_arm_pitch) * Mat4::from_rotation_z(a.r_arm_roll);
            let r_hand = r_sh + r_rot.transform_vector3(Vec3::new(0.0, -0.82, 0.28));
            push_oriented_box(&mut upper, r_sh, r_hand, 0.12, 0.12, obs, MAT_METAL, 0.0);
            append_weapon_in_socket(
                &mut upper,
                WeaponMeshKind::AshCleaver,
                Mat4::from_translation(r_hand) * r_rot * Mat4::from_rotation_x(62f32.to_radians() + a.weapon_pitch),
                1.48,
                Some(magma),
            );
            let l_sh = Vec3::new(0.56, 1.08, 0.0);
            let l_rot = Mat4::from_rotation_x(a.l_arm_pitch) * Mat4::from_rotation_z(a.l_arm_roll);
            let l_hand = l_sh + l_rot.transform_vector3(Vec3::new(0.0, -0.78, 0.24));
            push_oriented_box(&mut upper, l_sh, l_hand, 0.12, 0.12, obs, MAT_METAL, 0.0);
            transform_mesh(
                &mut upper,
                Mat4::from_translation(Vec3::new(0.0, hip_y, 0.0))
                    * Mat4::from_rotation_y(a.torso_yaw)
                    * Mat4::from_rotation_x(a.torso_pitch),
            );
            tris.extend(upper);
        }
    }

    wrap_roll_if_needed(&mut tris, &a, 1.35);
    apply_hit_flash(&mut tris, pose.hit_flash);
    tris
}

// ============================================================================
// 5. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::particles3d::ParticleSystem3D;
    use crate::engine::raytracer::{RtConfig, RtMode, RtQuality, RtScene, RtSourceTri};
    use crate::engine::renderer3d::{PointLight, RenderEnv, Renderer3D, MAT_SKY};
    use crate::engine::terminal::TerminalBuffer;

    fn assert_valid_mesh(tris: &[Triangle3D], label: &str) {
        assert!(!tris.is_empty(), "{label} produced an empty mesh");
        for (i, t) in tris.iter().enumerate() {
            for v in t.v {
                assert!(v.is_finite(), "{label} tri {i} has non-finite vertex {v:?}");
            }
            let e1 = t.v[1] - t.v[0];
            let e2 = t.v[2] - t.v[0];
            let cross = e1.cross(e2);
            assert!(
                cross.is_finite() && cross.length_squared() >= MIN_TRI_CROSS_SQ,
                "{label} tri {i} is degenerate: cross_sq={}",
                cross.length_squared()
            );
            assert!(
                t.emissive.is_finite() && t.emissive >= 0.0,
                "{label} tri {i} has invalid emissive {}",
                t.emissive
            );
            assert!(
                t.material != MAT_SKY && t.material <= crate::engine::renderer3d::MAT_VOID,
                "{label} tri {i} has invalid material {}",
                t.material
            );
        }
    }

    fn mesh_aabb(tris: &[Triangle3D]) -> (Vec3, Vec3) {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for t in tris {
            for v in t.v {
                min = min.min(v);
                max = max.max(v);
            }
        }
        (min, max)
    }

    #[test]
    fn all_architecture_and_props_produce_valid_geometry() {
        assert_valid_mesh(&build_wall_block(4.0, 3.0, 0.8, Rgb::STONE, MAT_STONE), "wall_tall");
        assert_valid_mesh(&build_wall_block(1.0, 0.5, 0.5, Rgb::STONE, MAT_WET_STONE), "wall_short");
        assert_valid_mesh(&build_gothic_arch(4.0, 4.5, 1.0, Rgb::STONE), "gothic_arch");
        assert_valid_mesh(&build_pillar(0.5, 4.0, Rgb::STONE), "pillar");
        assert_valid_mesh(&build_staircase(2.5, 3.0, 5.0, 10, Rgb::STONE), "staircase");
        assert_valid_mesh(&build_dead_tree(1.0), "dead_tree");
        for v in 0..3u8 {
            assert_valid_mesh(&build_gravestone(v, 1.0), "gravestone");
        }
        assert_valid_mesh(&build_brazier(true), "brazier_lit");
        assert_valid_mesh(&build_brazier(false), "brazier_unlit");
        assert_valid_mesh(&build_iron_gate(3.0, 3.5, 0.0), "iron_gate_closed");
        assert_valid_mesh(&build_iron_gate(3.0, 3.5, 0.5), "iron_gate_mid");
        assert_valid_mesh(&build_iron_gate(3.0, 3.5, 1.0), "iron_gate_open");
        assert_valid_mesh(&build_drawbridge(3.0, 5.0, 0.0), "drawbridge_raised");
        assert_valid_mesh(&build_drawbridge(3.0, 5.0, 1.0), "drawbridge_lowered");
        assert_valid_mesh(&build_cage_lift(2.2, 2.6), "cage_lift");

        let fog = build_fog_gate(3.0, 3.6);
        assert_valid_mesh(&fog, "fog_gate");
        assert!(fog.iter().all(|t| t.material == MAT_FOG_GATE && t.double_sided));

        let ped_orb = build_loot_pedestal(true);
        let ped_empty = build_loot_pedestal(false);
        assert_valid_mesh(&ped_orb, "loot_pedestal_orb");
        assert_valid_mesh(&ped_empty, "loot_pedestal_empty");
        assert!(ped_orb.len() > ped_empty.len());

        // Expanded trap & gothic architectural prop meshes
        assert_valid_mesh(&build_crushing_block(0.0, 1.8), "crushing_block_up");
        assert_valid_mesh(&build_crushing_block(1.0, 1.8), "crushing_block_down");
        assert_valid_mesh(&build_sawblade_trap(1.2, 0.7, 7.0), "sawblade_trap");
        assert_valid_mesh(&build_lava_jet_trap(0.85), "lava_jet_trap");
        assert_valid_mesh(&build_frost_geyser_trap(0.85), "frost_geyser_trap");
        assert_valid_mesh(&build_poison_vent_trap(0.85), "poison_vent_trap");
        assert_valid_mesh(&build_pressure_plate(false), "pressure_plate_up");
        assert_valid_mesh(&build_pressure_plate(true), "pressure_plate_down");
        assert_valid_mesh(&build_sarcophagus(Rgb::STONE), "sarcophagus");
        assert_valid_mesh(&build_hanging_cage(4.0), "hanging_cage");
        assert_valid_mesh(&build_chandelier(4.5, Rgb::EMBER), "chandelier");
        assert_valid_mesh(&build_broken_statue(1.2, Rgb::STONE), "broken_statue");
        assert_valid_mesh(&build_ruined_archway(8.0, 7.0, Rgb::STONE), "ruined_archway");
        assert_valid_mesh(&build_ballista(Rgb::RUST), "ballista");
    }

    #[test]
    fn closed_solid_box_and_prisms_have_strictly_outward_ccw_winding() {
        let wall = build_wall_block(2.0, 1.0, 1.4, Rgb::STONE, MAT_STONE);
        assert_eq!(wall.len(), 12);
        let center = Vec3::new(0.0, 0.5, 0.0);
        for (i, tri) in wall.iter().enumerate() {
            assert!(!tri.double_sided);
            let tri_center = (tri.v[0] + tri.v[1] + tri.v[2]) / 3.0;
            let normal = (tri.v[1] - tri.v[0]).cross(tri.v[2] - tri.v[0]).normalize();
            assert!(
                (tri_center - center).dot(normal) > 0.0,
                "box tri {i} normal points inward: {normal:?}"
            );
        }

        let mut cyl = Vec::new();
        push_frustum_prism(
            &mut cyl,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
            0.5,
            0.4,
            8,
            true,
            true,
            Rgb::STONE,
            MAT_STONE,
            0.0,
        );
        let cyl_center = Vec3::new(0.0, 1.0, 0.0);
        for (i, tri) in cyl.iter().enumerate() {
            let tri_center = (tri.v[0] + tri.v[1] + tri.v[2]) / 3.0;
            let normal = (tri.v[1] - tri.v[0]).cross(tri.v[2] - tri.v[0]).normalize();
            assert!(
                (tri_center - cyl_center).dot(normal) > 0.0,
                "cylinder tri {i} normal points inward: {normal:?}"
            );
        }

        let mut cone = Vec::new();
        push_frustum_prism(
            &mut cone,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.5, 0.0),
            0.5,
            0.0,
            6,
            true,
            false,
            Rgb::IRON,
            MAT_METAL,
            0.0,
        );
        let cone_center = Vec3::new(0.0, 0.5, 0.0);
        for (i, tri) in cone.iter().enumerate() {
            let tri_center = (tri.v[0] + tri.v[1] + tri.v[2]) / 3.0;
            let normal = (tri.v[1] - tri.v[0]).cross(tri.v[2] - tri.v[0]).normalize();
            assert!(
                (tri_center - cone_center).dot(normal) > 0.0,
                "cone tri {i} normal points inward: {normal:?}"
            );
        }

        let mut oct = Vec::new();
        push_octahedron(&mut oct, Vec3::ZERO, 0.4, 0.6, Rgb::GOLD, MAT_EMISSIVE, 1.0);
        for (i, tri) in oct.iter().enumerate() {
            let tri_center = (tri.v[0] + tri.v[1] + tri.v[2]) / 3.0;
            let normal = (tri.v[1] - tri.v[0]).cross(tri.v[2] - tri.v[0]).normalize();
            assert!(
                tri_center.dot(normal) > 0.0,
                "octahedron tri {i} normal points inward: {normal:?}"
            );
        }
    }

    #[test]
    fn drawbridge_and_iron_gate_articulate_cleanly() {
        let db_up = build_drawbridge(3.0, 5.0, 0.0);
        let db_down = build_drawbridge(3.0, 5.0, 1.0);
        let (_, up_max) = mesh_aabb(&db_up);
        let (_, down_max) = mesh_aabb(&db_down);
        assert!(up_max.y > 3.5 && down_max.y < 1.2);
        assert!(down_max.z > 4.5 && up_max.z < 2.0);

        let gate_closed = build_iron_gate(3.0, 3.6, 0.0);
        let gate_open = build_iron_gate(3.0, 3.6, 1.0);
        let (_, closed_max) = mesh_aabb(&gate_closed);
        let (_, open_max) = mesh_aabb(&gate_open);
        assert!(open_max.y > closed_max.y + 1.5);
    }

    #[test]
    fn spike_tomb_base_and_lid_interpolation() {
        let base = build_spike_tomb_base();
        assert_valid_mesh(&base, "spike_tomb_base");
        assert!(base.iter().any(|t| t.material == MAT_METAL));
        assert!(base.iter().any(|t| t.material == MAT_BLOOD));
        assert!(base.iter().any(|t| t.material == MAT_EMISSIVE));

        let lid_open = build_spike_tomb_lid(0.0);
        let lid_mid = build_spike_tomb_lid(0.5);
        let lid_shut = build_spike_tomb_lid(1.0);
        assert_valid_mesh(&lid_open, "tomb_lid_open");
        assert_valid_mesh(&lid_mid, "tomb_lid_mid");
        assert_valid_mesh(&lid_shut, "tomb_lid_shut");

        let (_, max_open) = mesh_aabb(&lid_open);
        let (_, max_mid) = mesh_aabb(&lid_mid);
        let (_, max_shut) = mesh_aabb(&lid_shut);
        assert!(max_open.y > max_mid.y && max_mid.y > max_shut.y);

        // Verify downward inward spikes at close_t = 1.0
        let (min_shut, _) = mesh_aabb(&lid_shut);
        assert!(min_shut.y < 0.65, "expected spikes inside cavity, min_y={}", min_shut.y);

        // Out-of-range close_t clamps cleanly
        let lid_neg = build_spike_tomb_lid(-2.0);
        let lid_over = build_spike_tomb_lid(3.0);
        assert_eq!(mesh_aabb(&lid_neg), mesh_aabb(&lid_open));
        assert_eq!(mesh_aabb(&lid_over), mesh_aabb(&lid_shut));
    }

    #[test]
    fn all_15_weapons_are_valid_and_distinct() {
        let mut signatures: Vec<(usize, [i32; 3], [i32; 3])> = Vec::new();
        for (idx, &kind) in WeaponMeshKind::ALL.iter().enumerate() {
            assert_eq!(WeaponMeshKind::from_index(idx), kind);
            assert_eq!(kind.to_index(), idx);
            let mesh = build_weapon_mesh(kind);
            assert_valid_mesh(&mesh, &format!("weapon_{idx}"));
            let (min, max) = mesh_aabb(&mesh);
            let extent = max - min;
            let sig = (
                mesh.len(),
                [
                    (extent.x * 100.0).round() as i32,
                    (extent.y * 100.0).round() as i32,
                    (extent.z * 100.0).round() as i32,
                ],
                [
                    (min.x * 100.0).round() as i32,
                    (max.y * 100.0).round() as i32,
                    (max.z * 100.0).round() as i32,
                ],
            );
            assert!(
                !signatures.contains(&sig),
                "weapon {kind:?} collides with prior silhouette signature {sig:?}"
            );
            signatures.push(sig);
        }
        for &tw in &[
            WeaponMeshKind::GreatswordOfThePaleFlame,
            WeaponMeshKind::SawCleaver,
            WeaponMeshKind::TombstoneHammer,
            WeaponMeshKind::BurialScythe,
            WeaponMeshKind::CalderaTwinEdge,
            WeaponMeshKind::ThreadedIronCane,
        ] {
            let base = build_weapon_mesh_transformed(tw, false);
            let morph = build_weapon_mesh_transformed(tw, true);
            assert_valid_mesh(&morph, &format!("trick_{tw:?}"));
            assert_ne!(
                mesh_aabb(&base),
                mesh_aabb(&morph),
                "Trick weapon {tw:?} must visibly change 3D geometry when transformed"
            );
        }
        assert_eq!(WeaponMeshKind::from_index(999), WeaponMeshKind::ForgottenBlade);
    }

    #[test]
    fn slash_ribbon_handles_edge_cases_and_3d_arcs() {
        assert!(build_slash_ribbon(&[], 0.5, Rgb::WHITE).is_empty());
        assert!(build_slash_ribbon(&[Vec3::ZERO], 0.5, Rgb::WHITE).is_empty());
        assert!(build_slash_ribbon(&[Vec3::ZERO, Vec3::X], 0.0, Rgb::WHITE).is_empty());
        assert!(build_slash_ribbon(&[Vec3::ZERO, Vec3::X], -0.5, Rgb::WHITE).is_empty());
        assert!(build_slash_ribbon(&[Vec3::ZERO, Vec3::X], f32::NAN, Rgb::WHITE).is_empty());
        assert!(build_slash_ribbon(&[Vec3::ZERO, Vec3::ZERO], 0.5, Rgb::WHITE).is_empty());

        let horiz_arc = [
            Vec3::new(-1.0, 1.0, 0.0),
            Vec3::new(-0.3, 1.0, 0.8),
            Vec3::new(0.4, 1.0, 0.9),
            Vec3::new(1.0, 1.0, 0.2),
        ];
        let h_ribbon = build_slash_ribbon(&horiz_arc, 0.35, Rgb::PALE_FLAME);
        assert_valid_mesh(&h_ribbon, "slash_ribbon_horiz");
        assert!(h_ribbon.iter().all(|t| t.material == MAT_WEAPON_TRAIL && t.double_sided));

        let vert_arc = [
            Vec3::new(0.0, 0.2, 0.6),
            Vec3::new(0.0, 1.0, 0.9),
            Vec3::new(0.0, 1.8, 0.5),
            Vec3::new(0.0, 2.2, -0.1),
        ];
        let v_ribbon = build_slash_ribbon(&vert_arc, 0.30, Rgb::BLOOD);
        assert_valid_mesh(&v_ribbon, "slash_ribbon_vert");
        assert!(v_ribbon.iter().all(|t| t.material == MAT_WEAPON_TRAIL && t.double_sided));
    }

    #[test]
    fn actors_and_boss_phases_transform_cleanly() {
        let idle = ActorPose::default();
        let walking = ActorPose { walk_phase: 1.3, ..idle };
        let attacking = ActorPose { attack_t: 0.45, attack_combo: 1, ..idle };
        let guarding = ActorPose { guard: true, ..idle };
        let rolling = ActorPose { roll_t: 0.5, ..idle };
        let staggered = ActorPose { stagger_t: 0.85, ..idle };
        let flashed = ActorPose {
            hit_flash: true,
            resin_color: Some(Rgb::EMBER),
            ..idle
        };

        let p_idle = build_player_mesh(&idle, WeaponMeshKind::WatchersSword);
        assert_valid_mesh(&p_idle, "player_idle");
        let (_, p_max) = mesh_aabb(&p_idle);
        assert!((p_max.y - 1.80).abs() < 0.20, "player height {}", p_max.y);

        for (name, p) in [
            ("walk", walking),
            ("attack", attacking),
            ("guard", guarding),
            ("roll", rolling),
            ("stagger", staggered),
            ("flash", flashed),
        ] {
            let m = build_player_mesh(&p, WeaponMeshKind::WatchersSword);
            assert_valid_mesh(&m, name);
            let differs = m.iter().zip(p_idle.iter()).any(|(a, b)| {
                a.v[0].distance_squared(b.v[0]) > 1e-4
                    || a.color != b.color
                    || (a.emissive - b.emissive).abs() > 1e-3
            });
            assert!(differs, "pose {name} produced identical geometry to idle");
        }

        assert_eq!(
            build_weapon_mesh_by_index(14).len(),
            build_weapon_mesh(WeaponMeshKind::GreatswordOfThePaleFlame).len()
        );

        let no_shield = ActorPose { has_shield: false, ..idle };
        assert!(build_player_mesh(&no_shield, WeaponMeshKind::ForgottenBlade).len() < p_idle.len());

        for &ek in &EnemyMeshKind::ALL {
            assert_valid_mesh(&build_enemy_mesh(ek, &idle), &format!("enemy_{ek:?}_idle"));
            assert_valid_mesh(&build_enemy_mesh(ek, &attacking), &format!("enemy_{ek:?}_atk"));
        }
        let (_, hound_max) = mesh_aabb(&build_enemy_mesh(EnemyMeshKind::AshHound, &idle));
        let (_, knight_max) = mesh_aabb(&build_enemy_mesh(EnemyMeshKind::BlackIronKnight, &idle));
        assert!(hound_max.y < knight_max.y * 0.65);

        for &bk in &BossMeshKind::ALL {
            let p1 = build_boss_mesh(bk, &idle, false);
            let p2_pose = ActorPose { phase2: true, ..idle };
            let p2 = build_boss_mesh(bk, &p2_pose, false);
            assert_valid_mesh(&p1, &format!("boss_{bk:?}_p1"));
            assert_valid_mesh(&p2, &format!("boss_{bk:?}_p2"));
            let em1: f32 = p1.iter().map(|t| t.emissive).sum();
            let em2: f32 = p2.iter().map(|t| t.emissive).sum();
            assert!(em2 > em1, "boss {bk:?} phase2 should increase emissive ({em1} -> {em2})");
        }

        let mal_intact = build_boss_mesh(BossMeshKind::Malakor, &idle, false);
        let mal_cracked = build_boss_mesh(BossMeshKind::Malakor, &idle, true);
        let em_intact: f32 = mal_intact.iter().map(|t| t.emissive).sum();
        let em_cracked: f32 = mal_cracked.iter().map(|t| t.emissive).sum();
        assert!(em_cracked > em_intact);
    }

    #[test]
    fn raytracer_and_renderer3d_smoke_test() {
        let mut static_tris: Vec<RtSourceTri> = Vec::new();
        for tri in build_spike_tomb_base() {
            static_tris.push(RtSourceTri { tri, mask: 1 });
        }
        for tri in build_wall_block(10.0, 0.2, 10.0, Rgb::STONE, MAT_WET_STONE) {
            let shifted = Triangle3D {
                v: [
                    tri.v[0] - Vec3::new(0.0, 0.2, 0.0),
                    tri.v[1] - Vec3::new(0.0, 0.2, 0.0),
                    tri.v[2] - Vec3::new(0.0, 0.2, 0.0),
                ],
                ..tri
            };
            static_tris.push(RtSourceTri { tri: shifted, mask: 1 });
        }

        let mut scene = RtScene::build_static(&static_tris);
        scene.begin_dynamic();
        let lid = build_spike_tomb_lid(0.25);
        scene.push_dynamic_triangles(&lid, Mat4::IDENTITY, None, 0.0);
        let boss = build_boss_mesh(
            BossMeshKind::Malakor,
            &ActorPose { phase2: true, ..ActorPose::default() },
            true,
        );
        let boss_tf = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.5));
        scene.push_dynamic_triangles(&boss, boss_tf, None, 0.0);
        let ribbon = build_slash_ribbon(
            &[
                Vec3::new(-1.0, 1.2, -2.5),
                Vec3::new(0.0, 1.5, -2.2),
                Vec3::new(1.0, 1.1, -2.6),
            ],
            0.3,
            Rgb::EMBER,
        );
        scene.push_dynamic_triangles(&ribbon, Mat4::IDENTITY, None, 0.0);
        scene.finalize_dynamic();

        assert!(compute_bounding_radius(&boss) > 1.0);

        let lights = [PointLight::new(
            Vec3::new(1.5, 2.8, 1.5),
            Rgb::EMBER,
            14.0,
            1.8,
        )];
        let particles = ParticleSystem3D::new();
        let env = RenderEnv::default();

        for mode in [RtMode::Hybrid, RtMode::Full] {
            let mut renderer = Renderer3D::new(64, 28);
            let mut term = TerminalBuffer::new(64, 28);
            renderer.begin_frame(Vec3::new(0.0, 2.0, 4.5), Vec3::new(0.0, 1.0, -1.5), 60f32.to_radians());
            if mode == RtMode::Hybrid {
                for src in &static_tris {
                    renderer.submit_triangle(src.tri);
                }
                renderer.submit_triangles(&lid);
                renderer.submit_triangles_transformed(&boss, boss_tf, None, 0.0);
                renderer.submit_triangles(&ribbon);
            }
            let stats = renderer.render_frame_rt(
                &scene,
                &lights,
                &particles,
                &env,
                &RtConfig {
                    mode,
                    quality: RtQuality::Low,
                    threads: 1,
                },
                &mut term,
            );
            assert!(term.back.iter().any(|c| c.ch != ' '));
            if mode == RtMode::Full {
                assert!(stats.primary_rays > 0);
            }
        }
    }

    #[test]
    fn guard_and_attack_poses_orient_arms_and_weapons_forward_in_plus_z() {
        // 1. Guard pose puts left hand & shield cleanly in front of chest (+Z > 0.25)
        let guard_with_shield = ActorPose {
            guard: true,
            has_shield: true,
            ..ActorPose::default()
        };
        let guard_no_shield = ActorPose {
            guard: true,
            has_shield: false,
            ..ActorPose::default()
        };
        let m_with = build_player_mesh(&guard_with_shield, WeaponMeshKind::ForgottenBlade);
        let m_without = build_player_mesh(&guard_no_shield, WeaponMeshKind::ForgottenBlade);
        assert_eq!(
            m_with.len(),
            m_without.len() + build_shield_mesh(guard_with_shield.shield_style).len()
        );
        for style in 0..7u8 {
            assert_valid_mesh(&build_shield_mesh(style), &format!("shield_{style}"));
        }
        let shield_tris = &m_with[m_without.len()..];
        let mut z_sum = 0.0f32;
        let mut v_count = 0usize;
        for t in shield_tris {
            for v in t.v {
                assert!(
                    v.z > 0.25,
                    "guard shield vertex must be in front of chest (+Z > 0.25), got {v:?}"
                );
                z_sum += v.z;
                v_count += 1;
            }
        }
        assert!(z_sum / v_count as f32 > 0.40);

        // 2. Walk counter-swing: when right leg (-X) moves forward (+Z), right arm swings back (-Z -> +pitch)
        let walk_pose = ActorPose {
            walk_phase: PI * 0.5,
            ..ActorPose::default()
        };
        let walk_angles = compute_pose_angles(&walk_pose);
        assert!(walk_angles.leg_swing > 0.0);
        assert!(walk_angles.r_arm_pitch > 0.0);
        assert!(walk_angles.l_arm_pitch < 0.0);

        // 3. Attack windup pulls arm back (-Z) and strike sweeps arm + weapon forward (+Z)
        let windup_angles = compute_pose_angles(&ActorPose {
            attack_t: 0.25,
            attack_combo: 2,
            ..ActorPose::default()
        });
        assert!(windup_angles.r_arm_pitch > 0.5);

        for combo in 0..3u8 {
            let strike_pose = ActorPose {
                attack_t: 0.65,
                attack_combo: combo,
                has_shield: false,
                ..ActorPose::default()
            };
            let strike_angles = compute_pose_angles(&strike_pose);
            assert!(
                strike_angles.r_arm_pitch < -0.5,
                "combo {combo} strike r_arm_pitch should be negative (+Z forward), got {}",
                strike_angles.r_arm_pitch
            );
            let m_strike = build_player_mesh(&strike_pose, WeaponMeshKind::WatchersSword);
            let (_, strike_max) = mesh_aabb(&m_strike);
            assert!(
                strike_max.z > 0.85,
                "combo {combo} weapon tip should sweep forward in +Z, got max_z={}",
                strike_max.z
            );
        }

        // 4. HollowHusk & ShadowStalker arms reach forward (+Z)
        for ek in [EnemyMeshKind::HollowHusk, EnemyMeshKind::ShadowStalker] {
            let m = build_enemy_mesh(ek, &ActorPose::default());
            let (_, emax) = mesh_aabb(&m);
            assert!(
                emax.z > 0.45,
                "{ek:?} outstretched arm/weapon should reach forward into +Z, got max_z={}",
                emax.z
            );
        }
    }

    #[test]
    fn gothic_arch_and_scythe_orientations_preserve_z_depth_and_clearance() {
        // Thick arch: d = 2.4 should stay 2.4 deep in Z and keep inner passage clear
        let arch = build_gothic_arch(4.0, 4.5, 2.4, Rgb::STONE);
        assert_valid_mesh(&arch, "thick_arch");
        let (min, max) = mesh_aabb(&arch);
        assert!(
            max.z - min.z >= 2.4 && max.z - min.z <= 2.9,
            "arch Z depth expected ~2.4..2.78, got {}",
            max.z - min.z
        );

        let src: Vec<RtSourceTri> = arch.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect();
        let scene = RtScene::build_static(&src);
        for (rx, ry) in [(0.0, 1.2), (0.8, 1.5), (-0.8, 1.5), (0.0, 2.5)] {
            assert!(
                scene
                    .closest_hit(Vec3::new(rx, ry, -5.0), Vec3::Z, 12.0)
                    .is_none(),
                "arch passage blocked at ({rx}, {ry})"
            );
        }
        // Voussoir segment hit should preserve full ~2.4 depth (hit near z = -1.25)
        let voussoir_hit = scene
            .closest_hit(Vec3::new(1.1, 3.35, -5.0), Vec3::Z, 12.0)
            .expect("expected hit on arch voussoir");
        assert!(
            voussoir_hit.pos.z < -1.10,
            "arch voussoir Z-depth collapsed, front hit z={}",
            voussoir_hit.pos.z
        );

        // Tall narrow arch crossing up.y >= 0.92 threshold
        let tall_arch = build_gothic_arch(2.4, 8.0, 2.4, Rgb::STONE);
        assert_valid_mesh(&tall_arch, "tall_arch");
        let tall_src: Vec<RtSourceTri> = tall_arch
            .iter()
            .map(|&tri| RtSourceTri { tri, mask: 1 })
            .collect();
        let tall_scene = RtScene::build_static(&tall_src);
        assert!(
            tall_scene
                .closest_hit(Vec3::new(0.0, 3.0, -5.0), Vec3::Z, 12.0)
                .is_none(),
            "tall arch center passage blocked"
        );

        // Penitent's Scythe blade segments stay thin in Z and wide in XY
        let scythe = build_weapon_mesh(WeaponMeshKind::PenitentsScythe);
        let blade_tris: Vec<Triangle3D> = scythe
            .into_iter()
            .filter(|t| t.material == MAT_METAL && t.color == Rgb::IRON && t.v.iter().all(|v| v.y > 1.30))
            .collect();
        assert_eq!(blade_tris.len(), 24);
        let (bmin, bmax) = mesh_aabb(&blade_tris);
        assert!(
            bmax.z - bmin.z < 0.05,
            "scythe blade should be thin along Z, got {}",
            bmax.z - bmin.z
        );
        assert!(
            bmax.x - bmin.x > 0.50,
            "scythe blade should sweep across XY, got {}",
            bmax.x - bmin.x
        );
    }

    #[test]
    fn nan_and_infinity_resilience_across_all_builders() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let lid = build_spike_tomb_lid(bad);
            assert_valid_mesh(&lid, "tomb_lid_bad");
            assert_eq!(lid.len(), build_spike_tomb_lid(0.0).len());

            let db = build_drawbridge(3.0, 5.0, bad);
            assert_valid_mesh(&db, "drawbridge_t_bad");
            assert_eq!(db.len(), build_drawbridge(3.0, 5.0, 0.0).len());
            assert_valid_mesh(&build_drawbridge(bad, bad, bad), "drawbridge_all_bad");

            let gate = build_iron_gate(3.0, 3.5, bad);
            assert_valid_mesh(&gate, "iron_gate_t_bad");
            assert_eq!(gate.len(), build_iron_gate(3.0, 3.5, 0.0).len());
            assert_valid_mesh(&build_iron_gate(bad, bad, bad), "iron_gate_all_bad");

            assert_valid_mesh(&build_wall_block(bad, bad, bad, Rgb::STONE, MAT_STONE), "wall_bad");
            assert_valid_mesh(&build_gothic_arch(bad, bad, bad, Rgb::STONE), "arch_bad");
            assert_valid_mesh(&build_pillar(bad, bad, Rgb::STONE), "pillar_bad");
            assert_valid_mesh(&build_staircase(bad, bad, bad, 6, Rgb::STONE), "stair_bad");
            assert_valid_mesh(&build_dead_tree(bad), "tree_bad");
            for v in 0..3u8 {
                assert_valid_mesh(&build_gravestone(v, bad), "grave_bad");
            }
            assert_valid_mesh(&build_cage_lift(bad, bad), "cage_bad");
            assert_valid_mesh(&build_fog_gate(bad, bad), "fog_bad");

            let pose = ActorPose {
                walk_phase: bad,
                attack_t: bad,
                roll_t: bad,
                stagger_t: bad,
                ..ActorPose::default()
            };
            assert_valid_mesh(
                &build_player_mesh(&pose, WeaponMeshKind::WatchersSword),
                "player_bad_pose",
            );
            for &ek in &EnemyMeshKind::ALL {
                assert_valid_mesh(&build_enemy_mesh(ek, &pose), &format!("enemy_{ek:?}_bad_pose"));
            }
            for &bk in &BossMeshKind::ALL {
                assert_valid_mesh(
                    &build_boss_mesh(bk, &pose, false),
                    &format!("boss_{bk:?}_bad_pose"),
                );
            }
        }

        // Slash ribbon handles INFINITY & huge finite width cleanly
        assert!(build_slash_ribbon(&[Vec3::ZERO, Vec3::X], f32::INFINITY, Rgb::WHITE).is_empty());
        assert_valid_mesh(
            &build_slash_ribbon(&[Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0)], 1e20, Rgb::WHITE),
            "ribbon_huge_width",
        );

        // transform_mesh ignores non-finite matrices safely
        let mut wall = build_wall_block(2.0, 2.0, 2.0, Rgb::STONE, MAT_STONE);
        let orig_len = wall.len();
        transform_mesh(&mut wall, Mat4::from_scale(Vec3::splat(f32::NAN)));
        transform_mesh(&mut wall, Mat4::from_translation(Vec3::splat(f32::INFINITY)));
        assert_eq!(wall.len(), orig_len);
        assert_valid_mesh(&wall, "transform_nonfinite_noop");

        // compute_bounding_radius handles non-finite triangles without returning NaN
        let bad_tris = [Triangle3D {
            v: [Vec3::splat(f32::NAN), Vec3::splat(f32::INFINITY), Vec3::ZERO],
            color: Rgb::WHITE,
            emissive: 0.0,
            material: MAT_STONE,
            double_sided: false,
        }];
        let r = compute_bounding_radius(&bad_tris);
        assert!(r.is_finite() && r >= 0.0);
        let all_nan_tris = [Triangle3D {
            v: [Vec3::splat(f32::NAN); 3],
            color: Rgb::WHITE,
            emissive: 0.0,
            material: MAT_STONE,
            double_sided: false,
        }];
        assert_eq!(compute_bounding_radius(&all_nan_tris), 0.0);
    }

    #[test]
    fn malakor_intact_chest_seam_blocks_center_ray() {
        let idle = ActorPose::default();
        let intact = build_boss_mesh(BossMeshKind::Malakor, &idle, false);
        let cracked = build_boss_mesh(BossMeshKind::Malakor, &idle, true);

        let intact_src: Vec<RtSourceTri> = intact.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect();
        let cracked_src: Vec<RtSourceTri> = cracked.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect();

        let intact_scene = RtScene::build_static(&intact_src);
        let cracked_scene = RtScene::build_static(&cracked_src);

        let hit_intact = intact_scene
            .closest_hit(Vec3::new(0.0, 2.0, 4.0), Vec3::new(0.0, 0.0, -1.0), 10.0)
            .expect("expected center chest hit on intact Malakor");
        assert_eq!(hit_intact.material, MAT_METAL);

        let hit_cracked = cracked_scene
            .closest_hit(Vec3::new(0.0, 2.0, 4.0), Vec3::new(0.0, 0.0, -1.0), 10.0)
            .expect("expected center core hit on cracked Malakor");
        assert_eq!(hit_cracked.material, MAT_EMISSIVE);
    }

    #[test]
    fn player_belt_lantern_never_self_occludes_when_standing_or_rolling() {
        use crate::engine::raytracer::RT_MASK_PLAYER_BODY;

        let floor = build_wall_block(12.0, 0.2, 12.0, Rgb::STONE, MAT_STONE);
        let floor_src: Vec<RtSourceTri> = floor
            .into_iter()
            .map(|mut tri| {
                for v in &mut tri.v {
                    v.y -= 0.2;
                }
                RtSourceTri { tri, mask: 1 }
            })
            .collect();
        let mut scene = RtScene::build_static(&floor_src);

        let floor_probes = [
            Vec3::new(0.0, 0.03, 2.0),
            Vec3::new(0.0, 0.03, -2.0),
            Vec3::new(2.0, 0.03, 0.0),
            Vec3::new(-2.0, 0.03, 0.0),
            Vec3::new(1.5, 0.03, 1.5),
            Vec3::new(-1.5, 0.03, -1.5),
        ];

        for roll_t in [0.0f32, 0.25, 0.5, 0.75] {
            let pose = ActorPose {
                roll_t,
                armor_style: ArmorMeshStyle::BlackIronJuggernaut,
                ..ActorPose::default()
            };
            let p_tris = build_player_mesh(&pose, WeaponMeshKind::RustedClaymore);
            scene.begin_dynamic();
            scene.push_dynamic_triangles_masked(&p_tris, Mat4::IDENTITY, None, 0.0, RT_MASK_PLAYER_BODY);
            scene.finalize_dynamic();

            let roll_drop = if roll_t > 0.001 { -0.30 * (roll_t * PI).sin() } else { 0.0 };
            let lantern_pos = Vec3::new(-0.36, 1.04 + roll_drop, 0.24);

            for &probe in &floor_probes {
                let diff = lantern_pos - probe;
                let dist = diff.length();
                assert!(
                    !scene.any_hit_masked(probe, diff / dist, dist - 0.05, RT_MASK_PLAYER_BODY),
                    "belt lantern must not self-occlude at roll_t={roll_t} from floor probe {probe:?}"
                );
            }
        }

        // World brazier light (mask 0) still properly casts a player shadow on the opposite floor
        let standing_tris = build_player_mesh(&ActorPose::default(), WeaponMeshKind::ForgottenBlade);
        scene.begin_dynamic();
        scene.push_dynamic_triangles_masked(
            &standing_tris,
            Mat4::IDENTITY,
            None,
            0.0,
            RT_MASK_PLAYER_BODY,
        );
        scene.finalize_dynamic();
        let brazier = Vec3::new(0.0, 1.2, 2.5);
        let behind_player = Vec3::new(0.0, 1.1, -2.0);
        let d = brazier - behind_player;
        assert!(
            scene.any_hit_masked(behind_player, d.normalize(), d.length() - 0.05, 0),
            "player mesh should still cast dynamic shadow from world brazier"
        );
    }

    #[test]
    fn all_six_armor_sets_produce_valid_distinct_3d_meshes() {
        let mut signatures = std::collections::HashSet::new();
        for &style in &ArmorMeshStyle::ALL {
            let pose = ActorPose {
                armor_style: style,
                ..ActorPose::default()
            };
            let mesh = build_player_mesh(&pose, WeaponMeshKind::ForgottenBlade);
            assert_valid_mesh(&mesh, &format!("armor_{style:?}"));
            let color_sig: u64 = mesh
                .iter()
                .map(|t| (t.color.r as u64) * 3 + (t.color.g as u64) * 7 + (t.color.b as u64) * 13)
                .sum();
            assert!(
                signatures.insert((mesh.len(), color_sig)),
                "armor {style:?} mesh should be visually distinct"
            );
        }
    }

    #[test]
    fn weapon_anim_styles_produce_distinct_weighted_3d_swing_trajectories() {
        // Every style + attack tag + phase is valid and finite
        for &style in &WeaponAnimKind::ALL {
            let wkind = match style {
                WeaponAnimKind::StraightSword => WeaponMeshKind::ForgottenBlade,
                WeaponAnimKind::GreatswordSweep => WeaponMeshKind::RustedClaymore,
                WeaponAnimKind::DaggerFlurry => WeaponMeshKind::BloodlettingDirk,
                WeaponAnimKind::PolearmThrust => WeaponMeshKind::CryptSpear,
                WeaponAnimKind::PolearmReap => WeaponMeshKind::PenitentsScythe,
                WeaponAnimKind::GreatHammerSlam => WeaponMeshKind::OssuaryMaul,
                WeaponAnimKind::ArcaneCenser => WeaponMeshKind::CursedCenser,
                WeaponAnimKind::CrossbowAim => WeaponMeshKind::BoneCrossbow,
                WeaponAnimKind::WhipLash => WeaponMeshKind::ThornedBloodWhip,
                WeaponAnimKind::BowDraw => WeaponMeshKind::FrostpeakLongbow,
                WeaponAnimKind::TwinbladeFlurry => WeaponMeshKind::CalderaTwinEdge,
            };
            for tag in 0..=4u8 {
                for &t in &[0.0f32, 0.22, 0.48, 0.65, 0.90] {
                    let pose = ActorPose {
                        weapon_anim: style,
                        attack_kind_tag: tag,
                        attack_combo: tag % 3,
                        attack_t: t,
                        weapon_weight: 10.0,
                        ..ActorPose::default()
                    };
                    let mesh = build_player_mesh(&pose, wkind);
                    assert_valid_mesh(&mesh, &format!("{style:?}_tag{tag}_t{t}"));
                    let (b, tip) = compute_player_weapon_segment_local(&pose, wkind);
                    assert!(b.is_finite() && tip.is_finite());
                }
            }
        }

        // Greatsword Light 0 sweeps widely right (-X) to left (+X)
        let gs_wind = ActorPose {
            weapon_anim: WeaponAnimKind::GreatswordSweep,
            attack_kind_tag: 0,
            attack_t: 0.27,
            weapon_weight: 12.0,
            ..ActorPose::default()
        };
        let gs_follow = ActorPose { attack_t: 0.65, ..gs_wind };
        let (_, tip_gs_w) = compute_player_weapon_segment_local(&gs_wind, WeaponMeshKind::RustedClaymore);
        let (_, tip_gs_f) = compute_player_weapon_segment_local(&gs_follow, WeaponMeshKind::RustedClaymore);
        assert!(
            tip_gs_w.x < -0.5 && tip_gs_f.x > 0.5,
            "Greatsword Light 0 should sweep wide right-to-left, got x: {} -> {}",
            tip_gs_w.x,
            tip_gs_f.x
        );

        // Great Hammer overhead slam drops dramatically vertically from overhead to low ground
        let gh_wind = ActorPose {
            weapon_anim: WeaponAnimKind::GreatHammerSlam,
            attack_kind_tag: 1,
            attack_t: 0.27,
            weapon_weight: 18.0,
            ..ActorPose::default()
        };
        let gh_follow = ActorPose { attack_t: 0.65, ..gh_wind };
        let (_, tip_gh_w) = compute_player_weapon_segment_local(&gh_wind, WeaponMeshKind::OssuaryMaul);
        let (_, tip_gh_f) = compute_player_weapon_segment_local(&gh_follow, WeaponMeshKind::OssuaryMaul);
        assert!(
            tip_gh_w.y > 2.0 && tip_gh_f.y < 1.1 && (tip_gh_w.y - tip_gh_f.y) > 1.2,
            "Great Hammer slam should drop vertically, got y: {} -> {}",
            tip_gh_w.y,
            tip_gh_f.y
        );

        // Crypt Spear thrust drives blade tip strongly forward (+Z)
        let sp_wind = ActorPose {
            weapon_anim: WeaponAnimKind::PolearmThrust,
            attack_kind_tag: 0,
            attack_t: 0.27,
            weapon_weight: 8.0,
            ..ActorPose::default()
        };
        let sp_mid = ActorPose { attack_t: 0.48, ..sp_wind };
        let (_, tip_sp_w) = compute_player_weapon_segment_local(&sp_wind, WeaponMeshKind::CryptSpear);
        let (_, tip_sp_m) = compute_player_weapon_segment_local(&sp_mid, WeaponMeshKind::CryptSpear);
        assert!(
            tip_sp_m.z > tip_sp_w.z + 0.55,
            "Crypt Spear thrust should extend forward along +Z, got z: {} -> {}",
            tip_sp_w.z,
            tip_sp_m.z
        );
    }
}
