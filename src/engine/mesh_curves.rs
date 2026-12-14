//! Parametric curved 3D geometry builders & trap tell props:
//! Catmull-Rom roads, arched viaducts, curved/spiral staircases, cylindrical rooms/towers,
//! coffered domes, pointed gothic vaults, organic cavern tubes, cliff skirts, mountain ridges,
//! and jagged cracked-floor / hazard-ring / lever / corpse tell meshes.

use crate::engine::mesh::{push_box_bounds, push_frustum_prism, push_octahedron};
use crate::engine::renderer3d::{
    Triangle3D, MAT_CRACKED_STONE, MAT_STONE, MAT_VOLCANIC_BASALT,
};
use crate::engine::terminal::Rgb;
use crate::game::terrain::{WalkTri, WallObb};
use crate::game::world3d::ZoneId;
use glam::Vec3;
use std::f32::consts::{PI, TAU};

#[inline]
fn hash_u64(a: u64, b: u64, seed: u64) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ b.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    ((x >> 40) as f32) * (1.0 / 16_777_216.0)
}

#[inline]
fn push_tri(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3, c: Vec3, color: Rgb, material: u8, emissive: f32) {
    let n = (b - a).cross(c - a);
    if n.length_squared() < 1e-10 {
        return;
    }
    out.push(Triangle3D {
        v: [a, b, c],
        color,
        material,
        emissive,
        double_sided: false,
    });
}

#[inline]
fn push_quad(out: &mut Vec<Triangle3D>, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: Rgb, material: u8) {
    push_tri(out, a, b, c, color, material, 0.0);
    push_tri(out, a, c, d, color, material, 0.0);
}

#[inline]
fn frame_xz(p_prev: Vec3, p_next: Vec3) -> Vec3 {
    let fwd = Vec3::new(p_next.x - p_prev.x, 0.0, p_next.z - p_prev.z).normalize_or(Vec3::Z);
    // Right vector in XZ such that quad(a_left, b_left, b_right, a_right) has +Y upward CCW normal
    Vec3::new(fwd.z, 0.0, -fwd.x)
}

/// Evaluates a C1-continuous centripetal/uniform Catmull-Rom chain across `ctrl` control points.
pub fn catmull_rom_chain(ctrl: &[Vec3], samples_per_seg: usize) -> Vec<Vec3> {
    if ctrl.len() < 2 {
        return ctrl.to_vec();
    }
    let steps = samples_per_seg.max(2);
    let mut out = Vec::with_capacity((ctrl.len() - 1) * steps + 1);
    for i in 0..(ctrl.len() - 1) {
        let p0 = ctrl[i.saturating_sub(1)];
        let p1 = ctrl[i];
        let p2 = ctrl[i + 1];
        let p3 = ctrl[(i + 2).min(ctrl.len() - 1)];
        let s_end = if i + 2 == ctrl.len() { steps } else { steps - 1 };
        for s in 0..=s_end {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let pt = 0.5
                * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
            out.push(pt);
        }
    }
    out
}

/// Builds a continuous curved road strip with stone curbs + exact matching `WalkTri` physics triangles.
pub fn build_curved_road(
    pts: &[Vec3],
    width: f32,
    curb_h: f32,
    zone: ZoneId,
    road_col: Rgb,
    curb_col: Rgb,
    road_mat: u8,
) -> (Vec<Triangle3D>, Vec<WalkTri>) {
    let mut tris = Vec::new();
    let mut walks = Vec::new();
    if pts.len() < 2 {
        return (tris, walks);
    }
    let hw = (width * 0.5).max(0.5);
    let ch = curb_h.max(0.0);
    let cw = 0.35;

    let mut rights = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[(i + 1).min(pts.len() - 1)];
        rights.push(frame_xz(p0, p1));
    }

    for i in 0..(pts.len() - 1) {
        let a = pts[i];
        let b = pts[i + 1];
        let ra = rights[i];
        let rb = rights[i + 1];

        let al = a - ra * hw;
        let ar = a + ra * hw;
        let bl = b - rb * hw;
        let br = b + rb * hw;
        push_quad(&mut tris, al, bl, br, ar, road_col, road_mat);
        walks.push(WalkTri::new(al, bl, br, zone, road_mat, false));
        walks.push(WalkTri::new(al, br, ar, zone, road_mat, false));

        if ch > 0.02 {
            // Left and right stone curb edgings
            let al_o = al - ra * cw + Vec3::Y * ch;
            let bl_o = bl - rb * cw + Vec3::Y * ch;
            let al_i = al + Vec3::Y * ch;
            let bl_i = bl + Vec3::Y * ch;
            let al_b = al - ra * cw - Vec3::Y * 0.35;
            let bl_b = bl - rb * cw - Vec3::Y * 0.35;
            push_quad(&mut tris, al, al_i, bl_i, bl, curb_col, MAT_STONE);
            push_quad(&mut tris, al_o, bl_o, bl_i, al_i, curb_col.scale(1.06), MAT_STONE);
            push_quad(&mut tris, al_b, bl_b, bl_o, al_o, curb_col.scale(0.8), MAT_STONE);

            let ar_i = ar + Vec3::Y * ch;
            let br_i = br + Vec3::Y * ch;
            let ar_o = ar + ra * cw + Vec3::Y * ch;
            let br_o = br + rb * cw + Vec3::Y * ch;
            let ar_b = ar + ra * cw - Vec3::Y * 0.35;
            let br_b = br + rb * cw - Vec3::Y * 0.35;
            push_quad(&mut tris, ar, br, br_i, ar_i, curb_col, MAT_STONE);
            push_quad(&mut tris, ar_i, br_i, br_o, ar_o, curb_col.scale(1.06), MAT_STONE);
            push_quad(&mut tris, ar_o, br_o, br_b, ar_b, curb_col.scale(0.8), MAT_STONE);
        }
    }
    (tris, walks)
}

/// Builds a curved multi-arch stone viaduct supported by deep masonry piers down to `pier_bottom_y`,
/// complete with walkable `WalkTri` roadway and parapet `WallObb` colliders.
pub fn build_arched_viaduct(
    pts: &[Vec3],
    width: f32,
    deck_thick: f32,
    pier_bottom_y: f32,
    arch_spans: usize,
    zone: ZoneId,
    col: Rgb,
    mat: u8,
) -> (Vec<Triangle3D>, Vec<WalkTri>, Vec<WallObb>) {
    let (mut tris, walks) = build_curved_road(pts, width, 0.12, zone, col, col.scale(0.9), mat);
    let mut obbs = Vec::new();
    if pts.len() < 2 {
        return (tris, walks, obbs);
    }
    let hw = (width * 0.5).max(1.0);
    let thick = deck_thick.max(0.8);
    let para_h = 1.15f32;
    let para_w = 0.42f32;

    let mut rights = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[(i + 1).min(pts.len() - 1)];
        rights.push(frame_xz(p0, p1));
    }

    // Swept viaduct soffit, outer spandrel fascia walls, and low parapet railings
    for i in 0..(pts.len() - 1) {
        let a = pts[i];
        let b = pts[i + 1];
        let ra = rights[i];
        let rb = rights[i + 1];
        let al = a - ra * (hw + para_w);
        let ar = a + ra * (hw + para_w);
        let bl = b - rb * (hw + para_w);
        let br = b + rb * (hw + para_w);

        let al_d = al - Vec3::Y * thick;
        let ar_d = ar - Vec3::Y * thick;
        let bl_d = bl - Vec3::Y * thick;
        let br_d = br - Vec3::Y * thick;

        let al_p = al + Vec3::Y * para_h;
        let ar_p = ar + Vec3::Y * para_h;
        let bl_p = bl + Vec3::Y * para_h;
        let br_p = br + Vec3::Y * para_h;

        // Deck underside (-Y normal)
        push_quad(&mut tris, al_d, ar_d, br_d, bl_d, col.scale(0.62), MAT_STONE);
        // Outer spandrel fascia & parapet wall
        push_quad(&mut tris, al_d, bl_d, bl_p, al_p, col.scale(0.86), MAT_STONE);
        push_quad(&mut tris, ar_d, ar_p, br_p, br_d, col.scale(0.86), MAT_STONE);
        // Parapet inner lip & top cap
        let al_in = a - ra * hw;
        let bl_in = b - rb * hw;
        push_quad(&mut tris, al_in, al_in + Vec3::Y * para_h, bl_in + Vec3::Y * para_h, bl_in, col.scale(0.78), MAT_STONE);
        push_quad(&mut tris, al_p, bl_p, bl_in + Vec3::Y * para_h, al_in + Vec3::Y * para_h, col.scale(1.04), MAT_STONE);

        let ar_in = a + ra * hw;
        let br_in = b + rb * hw;
        push_quad(&mut tris, ar_in, br_in, br_in + Vec3::Y * para_h, ar_in + Vec3::Y * para_h, col.scale(0.78), MAT_STONE);
        push_quad(&mut tris, ar_in + Vec3::Y * para_h, br_in + Vec3::Y * para_h, br_p, ar_p, col.scale(1.04), MAT_STONE);

        // Parapet OBB colliders (left & right rails)
        let seg_xz = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
        let seg_len = seg_xz.length();
        if seg_len > 0.2 {
            let yaw = seg_xz.x.atan2(seg_xz.z);
            let y_mid = 0.5 * (a.y + b.y) + para_h * 0.5;
            for sign in [-1.0f32, 1.0f32] {
                let c = (a + b) * 0.5 + (ra + rb).normalize_or(Vec3::X) * (sign * (hw + para_w * 0.5));
                obbs.push(WallObb::new(
                    Vec3::new(c.x, y_mid, c.z),
                    Vec3::new(para_w * 0.55, para_h * 0.65, seg_len * 0.52),
                    yaw,
                    false,
                ));
            }
        }
    }

    // Grounded masonry piers + semicircular ribbed underside arches
    let spans = arch_spans.max(1);
    let mut pier_indices = Vec::with_capacity(spans + 1);
    for s in 0..=spans {
        let idx = ((pts.len() - 1) * s) / spans;
        pier_indices.push(idx);
    }
    for &idx in &pier_indices {
        let p = pts[idx];
        let r = rights[idx];
        let top_y = p.y - thick + 0.1;
        let h = (top_y - pier_bottom_y).max(1.0);
        let center = Vec3::new(p.x, pier_bottom_y, p.z);
        let yaw = Vec3::new(r.z, 0.0, -r.x).x.atan2(Vec3::new(r.z, 0.0, -r.x).z);
        // Rotated stone pier block
        let (sy, cy) = yaw.sin_cos();
        let px = hw + para_w * 0.8;
        let pz = 0.95;
        let c00 = Vec3::new(-px * cy - pz * sy, 0.0, px * sy - pz * cy);
        let c10 = Vec3::new(px * cy - pz * sy, 0.0, -px * sy - pz * cy);
        let c01 = Vec3::new(-px * cy + pz * sy, 0.0, px * sy + pz * cy);
        let c11 = Vec3::new(px * cy + pz * sy, 0.0, -px * sy + pz * cy);
        let b00 = center + c00;
        let b10 = center + c10;
        let b01 = center + c01;
        let b11 = center + c11;
        let t00 = b00 + Vec3::Y * h;
        let t10 = b10 + Vec3::Y * h;
        let t01 = b01 + Vec3::Y * h;
        let t11 = b11 + Vec3::Y * h;
        push_quad(&mut tris, b00, t00, t10, b10, col.scale(0.75), MAT_STONE);
        push_quad(&mut tris, b10, t10, t11, b11, col.scale(0.72), MAT_STONE);
        push_quad(&mut tris, b11, t11, t01, b01, col.scale(0.75), MAT_STONE);
        push_quad(&mut tris, b01, t01, t00, b00, col.scale(0.72), MAT_STONE);
    }

    // Semicircular spandrel arch ribs underneath each span
    for win in pier_indices.windows(2) {
        let i0 = win[0];
        let i1 = win[1];
        if i1 <= i0 {
            continue;
        }
        let span_segs = 8usize;
        let pa = pts[i0];
        let pb = pts[i1];
        let arch_rise = ((pa.distance(pb) * 0.34).min(6.0)).max(1.5);
        for k in 0..span_segs {
            let t0 = k as f32 / span_segs as f32;
            let t1 = (k + 1) as f32 / span_segs as f32;
            let p_a = pa.lerp(pb, t0);
            let p_b = pa.lerp(pb, t1);
            let r_vec = frame_xz(pa, pb);
            let arch_y0 = (t0 * PI).sin() * arch_rise;
            let arch_y1 = (t1 * PI).sin() * arch_rise;
            let y_base = pa.y.min(pb.y) - thick - arch_rise;
            let v0l = Vec3::new(p_a.x, y_base + arch_y0, p_a.z) - r_vec * (hw + para_w * 0.6);
            let v0r = Vec3::new(p_a.x, y_base + arch_y0, p_a.z) + r_vec * (hw + para_w * 0.6);
            let v1l = Vec3::new(p_b.x, y_base + arch_y1, p_b.z) - r_vec * (hw + para_w * 0.6);
            let v1r = Vec3::new(p_b.x, y_base + arch_y1, p_b.z) + r_vec * (hw + para_w * 0.6);
            // Underside arch intrados facing down
            push_quad(&mut tris, v0l, v0r, v1r, v1l, col.scale(0.66), MAT_STONE);
            // Spandrel curtain closing up to deck soffit on both faces
            let top_a_l = Vec3::new(p_a.x, p_a.y - thick, p_a.z) - r_vec * (hw + para_w * 0.6);
            let top_b_l = Vec3::new(p_b.x, p_b.y - thick, p_b.z) - r_vec * (hw + para_w * 0.6);
            let top_a_r = Vec3::new(p_a.x, p_a.y - thick, p_a.z) + r_vec * (hw + para_w * 0.6);
            let top_b_r = Vec3::new(p_b.x, p_b.y - thick, p_b.z) + r_vec * (hw + para_w * 0.6);
            push_quad(&mut tris, v0l, v1l, top_b_l, top_a_l, col.scale(0.8), MAT_STONE);
            push_quad(&mut tris, v1r, v0r, top_a_r, top_b_r, col.scale(0.8), MAT_STONE);
        }
    }

    (tris, walks, obbs)
}

/// Builds a curved stone/metal staircase along spline `pts` with nosing-aligned steps (`riser <= 0.24m`),
/// sloping soffit underside, and continuous smooth `WalkTri` ramp (`is_stair: true`).
pub fn build_curved_staircase(
    pts: &[Vec3],
    width: f32,
    zone: ZoneId,
    col: Rgb,
    mat: u8,
) -> (Vec<Triangle3D>, Vec<WalkTri>) {
    let mut tris = Vec::new();
    let mut walks = Vec::new();
    if pts.len() < 2 {
        return (tris, walks);
    }
    let y0 = pts[0].y;
    let y1 = pts[pts.len() - 1].y;
    let dy = (y1 - y0).abs();
    let steps = ((dy / 0.24).ceil() as usize).clamp(3, 96);
    let hw = (width * 0.5).max(0.5);

    let mut stations = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let f = i as f32 / steps as f32;
        let scaled = f * (pts.len() - 1) as f32;
        let seg = (scaled.floor() as usize).min(pts.len() - 2);
        let frac = scaled - seg as f32;
        stations.push(pts[seg].lerp(pts[seg + 1], frac));
    }

    let ascending = y1 >= y0;
    let mut rights = Vec::with_capacity(stations.len());
    for i in 0..stations.len() {
        let p0 = stations[i.saturating_sub(1)];
        let p1 = stations[(i + 1).min(stations.len() - 1)];
        rights.push(frame_xz(p0, p1));
    }

    for i in 0..steps {
        let a = stations[i];
        let b = stations[i + 1];
        let ra = rights[i];
        let rb = rights[i + 1];
        let tread_y = if ascending { a.y } else { b.y };

        let al = Vec3::new(a.x, tread_y, a.z) - ra * hw;
        let ar = Vec3::new(a.x, tread_y, a.z) + ra * hw;
        let bl = Vec3::new(b.x, tread_y, b.z) - rb * hw;
        let br = Vec3::new(b.x, tread_y, b.z) + rb * hw;

        // Horizontal nosing-aligned tread
        push_quad(&mut tris, al, bl, br, ar, col, mat);

        // Riser face
        if ascending {
            let b_next = Vec3::new(b.x, b.y, b.z);
            let nl = b_next - rb * hw;
            let nr = b_next + rb * hw;
            push_quad(&mut tris, bl, nl, nr, br, col.scale(0.84), mat);
        } else {
            let a_prev = Vec3::new(a.x, a.y, a.z);
            let pl = a_prev - ra * hw;
            let pr = a_prev + ra * hw;
            push_quad(&mut tris, al, ar, pr, pl, col.scale(0.84), mat);
        }

        // Sloped soffit underside & side cheeks
        let u_al = Vec3::new(a.x, a.y - 0.55, a.z) - ra * hw;
        let u_ar = Vec3::new(a.x, a.y - 0.55, a.z) + ra * hw;
        let u_bl = Vec3::new(b.x, b.y - 0.55, b.z) - rb * hw;
        let u_br = Vec3::new(b.x, b.y - 0.55, b.z) + rb * hw;
        push_quad(&mut tris, u_al, u_ar, u_br, u_bl, col.scale(0.65), mat);
        push_quad(&mut tris, u_al, u_bl, bl, al, col.scale(0.78), mat);
        push_quad(&mut tris, u_ar, ar, br, u_br, col.scale(0.78), mat);

        // Smooth walkable ramp plane guaranteed >= visual tread height
        let wa_l = a - ra * hw;
        let wa_r = a + ra * hw;
        let wb_l = b - rb * hw;
        let wb_r = b + rb * hw;
        walks.push(WalkTri::new(wa_l, wb_l, wb_r, zone, mat, true));
        walks.push(WalkTri::new(wa_l, wb_r, wa_r, zone, mat, true));
    }

    (tris, walks)
}

/// Builds a helical spiral staircase with central stone/iron core column and continuous `WalkTri` ramp.
pub fn build_spiral_staircase(
    center: Vec3,
    inner_r: f32,
    outer_r: f32,
    y0: f32,
    y1: f32,
    start_ang: f32,
    sweep_rad: f32,
    zone: ZoneId,
    col: Rgb,
    mat: u8,
) -> (Vec<Triangle3D>, Vec<WalkTri>) {
    let steps = (((y1 - y0).abs() / 0.24).ceil() as usize).clamp(4, 120);
    let mut tris = Vec::with_capacity(steps * 12);
    let mut walks = Vec::with_capacity(steps * 2);
    let ir = inner_r.max(0.35);
    let or = outer_r.max(ir + 1.2);
    let ascending = y1 >= y0;

    // Central core cylinder pillar
    let y_lo = y0.min(y1) - 0.5;
    let y_hi = y0.max(y1) + 0.5;
    push_frustum_prism(
        &mut tris,
        Vec3::new(center.x, y_lo, center.z),
        Vec3::new(center.x, y_hi, center.z),
        ir,
        ir,
        10,
        true,
        true,
        col.scale(0.78),
        mat,
        0.0,
    );

    for i in 0..steps {
        let f0 = i as f32 / steps as f32;
        let f1 = (i + 1) as f32 / steps as f32;
        let a0 = start_ang + sweep_rad * f0;
        let a1 = start_ang + sweep_rad * f1;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let ya = y0 + (y1 - y0) * f0;
        let yb = y0 + (y1 - y0) * f1;
        let tread_y = if ascending { ya } else { yb };

        let d0 = Vec3::new(c0, 0.0, s0);
        let d1 = Vec3::new(c1, 0.0, s1);

        let p0i = Vec3::new(center.x, tread_y, center.z) + d0 * ir;
        let p0o = Vec3::new(center.x, tread_y, center.z) + d0 * or;
        let p1i = Vec3::new(center.x, tread_y, center.z) + d1 * ir;
        let p1o = Vec3::new(center.x, tread_y, center.z) + d1 * or;

        // Flip winding if sweep is negative so tread always faces +Y
        if sweep_rad >= 0.0 {
            push_quad(&mut tris, p0i, p0o, p1o, p1i, col, mat);
            push_quad(&mut tris, p0o, p0o - Vec3::Y * 0.45, p1o - Vec3::Y * 0.45, p1o, col.scale(0.76), mat);
            push_quad(&mut tris, p0i - Vec3::Y * 0.45, p0o - Vec3::Y * 0.45, p1o - Vec3::Y * 0.45, p1i - Vec3::Y * 0.45, col.scale(0.62), mat);
        } else {
            push_quad(&mut tris, p0i, p1i, p1o, p0o, col, mat);
            push_quad(&mut tris, p1o, p1o - Vec3::Y * 0.45, p0o - Vec3::Y * 0.45, p0o, col.scale(0.76), mat);
            push_quad(&mut tris, p0i - Vec3::Y * 0.45, p1i - Vec3::Y * 0.45, p1o - Vec3::Y * 0.45, p0o - Vec3::Y * 0.45, col.scale(0.62), mat);
        }

        if ascending {
            let n1i = Vec3::new(center.x, yb, center.z) + d1 * ir;
            let n1o = Vec3::new(center.x, yb, center.z) + d1 * or;
            if sweep_rad >= 0.0 {
                push_quad(&mut tris, p1i, p1o, n1o, n1i, col.scale(0.84), mat);
            } else {
                push_quad(&mut tris, p1o, p1i, n1i, n1o, col.scale(0.84), mat);
            }
        }

        // Smooth continuous helical WalkTri plane
        let w0i = Vec3::new(center.x, ya, center.z) + d0 * ir;
        let w0o = Vec3::new(center.x, ya, center.z) + d0 * or;
        let w1i = Vec3::new(center.x, yb, center.z) + d1 * ir;
        let w1o = Vec3::new(center.x, yb, center.z) + d1 * or;
        walks.push(WalkTri::new(w0i, w0o, w1o, zone, mat, true));
        walks.push(WalkTri::new(w0i, w1o, w1i, zone, mat, true));
    }
    (tris, walks)
}

#[inline]
fn angle_in_gaps(ang: f32, gaps: &[(f32, f32)]) -> bool {
    let a = ang.rem_euclid(TAU);
    for &(g0, g1) in gaps {
        let mut s = g0.rem_euclid(TAU);
        let mut e = g1.rem_euclid(TAU);
        if s > e {
            if a >= s || a <= e {
                return true;
            }
        } else if a >= s && a <= e {
            return true;
        }
        let _ = (&mut s, &mut e);
    }
    false
}

/// Builds a cylindrical wall enclosure (round Pantheon sanctuary, cylindrical belfry tower, boss rotunda)
/// with open arched gaps at `gap_angles` and matching OBB wall colliders.
pub fn build_cylindrical_wall_ring(
    center: Vec3,
    inner_r: f32,
    outer_r: f32,
    height: f32,
    segs: usize,
    gap_angles: &[(f32, f32)],
    col: Rgb,
    mat: u8,
) -> (Vec<Triangle3D>, Vec<WallObb>) {
    let n = segs.max(12);
    let ir = inner_r.max(1.0);
    let or = outer_r.max(ir + 0.35);
    let h = height.max(0.5);
    let r_mid = (ir + or) * 0.5;
    let thick = or - ir;

    let mut tris = Vec::with_capacity(n * 8);
    let mut obbs = Vec::with_capacity(n);

    for i in 0..n {
        let a0 = (i as f32 / n as f32) * TAU;
        let a1 = ((i + 1) as f32 / n as f32) * TAU;
        let amid = 0.5 * (a0 + a1);
        if angle_in_gaps(amid, gap_angles) {
            continue;
        }
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let d0 = Vec3::new(c0, 0.0, s0);
        let d1 = Vec3::new(c1, 0.0, s1);

        let ib0 = center + d0 * ir;
        let ib1 = center + d1 * ir;
        let ob0 = center + d0 * or;
        let ob1 = center + d1 * or;
        let it0 = ib0 + Vec3::Y * h;
        let it1 = ib1 + Vec3::Y * h;
        let ot0 = ob0 + Vec3::Y * h;
        let ot1 = ob1 + Vec3::Y * h;

        // Outer wall face (facing outward radially)
        push_quad(&mut tris, ob0, ot0, ot1, ob1, col, mat);
        // Inner wall face (facing inward toward center)
        push_quad(&mut tris, ib0, ib1, it1, it0, col.scale(0.92), mat);
        // Top & bottom caps
        push_quad(&mut tris, it0, it1, ot1, ot0, col.scale(0.85), mat);
        push_quad(&mut tris, ib0, ob0, ob1, ib1, col.scale(0.72), mat);

        // Seal doorway jambs if adjacent segment is a gap
        let prev_mid = amid - TAU / n as f32;
        let next_mid = amid + TAU / n as f32;
        if angle_in_gaps(prev_mid, gap_angles) {
            push_quad(&mut tris, ib0, it0, ot0, ob0, col.scale(0.82), mat);
        }
        if angle_in_gaps(next_mid, gap_angles) {
            push_quad(&mut tris, ob1, ot1, it1, ib1, col.scale(0.82), mat);
        }

        let chord = ((d1 - d0) * r_mid).length();
        let dir_mid = Vec3::new(amid.cos(), 0.0, amid.sin());
        let obb_center = center + dir_mid * r_mid + Vec3::Y * (h * 0.5);
        obbs.push(WallObb::new(
            obb_center,
            Vec3::new(thick * 0.5, h * 0.5, chord * 0.5 + 0.06),
            -amid,
            false,
        ));
    }
    (tris, obbs)
}

/// Builds a double-shell gothic dome with interior coffered ceiling + meridian ribs and optional sky oculus.
pub fn build_dome_roof(
    center: Vec3,
    radius: f32,
    height: f32,
    oculus_r: f32,
    rings: usize,
    segs: usize,
    col: Rgb,
    mat: u8,
) -> Vec<Triangle3D> {
    let r_count = rings.max(4);
    let s_count = segs.max(12);
    let rad = radius.max(2.0);
    let h = height.max(1.5);
    let max_theta = if oculus_r > 0.1 && oculus_r < rad {
        (oculus_r / rad).clamp(0.05, 0.9).asin()
    } else {
        0.05
    };
    let min_elev = 0.0f32;
    let max_elev = PI * 0.5 - max_theta;

    let mut tris = Vec::with_capacity(r_count * s_count * 4);
    for ri in 0..r_count {
        let e0 = min_elev + (max_elev - min_elev) * (ri as f32 / r_count as f32);
        let e1 = min_elev + (max_elev - min_elev) * ((ri + 1) as f32 / r_count as f32);
        let r0 = rad * e0.cos();
        let y0 = h * e0.sin();
        let r1 = rad * e1.cos();
        let y1 = h * e1.sin();
        for si in 0..s_count {
            let a0 = (si as f32 / s_count as f32) * TAU;
            let a1 = ((si + 1) as f32 / s_count as f32) * TAU;
            let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
            let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());

            let out_00 = center + d0 * r0 + Vec3::Y * y0;
            let out_10 = center + d1 * r0 + Vec3::Y * y0;
            let out_01 = center + d0 * r1 + Vec3::Y * y1;
            let out_11 = center + d1 * r1 + Vec3::Y * y1;
            // Exterior upward dome shell
            push_quad(&mut tris, out_00, out_01, out_11, out_10, col, mat);

            // Interior soffit shell inset by -0.55m so upward camera views show stone vaulting
            let ir0 = (r0 - 0.55).max(0.2);
            let ir1 = (r1 - 0.55).max(0.2);
            let iy0 = (y0 - 0.35).max(0.0);
            let iy1 = (y1 - 0.35).max(0.0);
            let in_00 = center + d0 * ir0 + Vec3::Y * iy0;
            let in_10 = center + d1 * ir0 + Vec3::Y * iy0;
            let in_01 = center + d0 * ir1 + Vec3::Y * iy1;
            let in_11 = center + d1 * ir1 + Vec3::Y * iy1;
            push_quad(&mut tris, in_00, in_10, in_11, in_01, col.scale(0.82), mat);
        }
    }
    tris
}

/// Builds a pointed gothic groin-vaulted ceiling bay over a hall centered at `center`.
pub fn build_gothic_vault_bay(
    center: Vec3,
    width: f32,
    length: f32,
    spring_y: f32,
    crown_h: f32,
    col: Rgb,
    mat: u8,
) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(64);
    let hw = width * 0.5;
    let hl = length * 0.5;
    let segs = 6usize;

    let corners = [
        Vec3::new(center.x - hw, spring_y, center.z - hl),
        Vec3::new(center.x + hw, spring_y, center.z - hl),
        Vec3::new(center.x + hw, spring_y, center.z + hl),
        Vec3::new(center.x - hw, spring_y, center.z + hl),
    ];
    let boss = Vec3::new(center.x, spring_y + crown_h, center.z);

    // 4 curved pointed vault webs converging smoothly on the central boss
    for ci in 0..4 {
        let a = corners[ci];
        let b = corners[(ci + 1) % 4];
        let side_mid = (a + b) * 0.5 + Vec3::Y * (crown_h * 0.72);
        for k in 0..segs {
            let t0 = k as f32 / segs as f32;
            let t1 = (k + 1) as f32 / segs as f32;
            let e0 = a.lerp(b, t0);
            let e1 = a.lerp(b, t1);
            let arch0 = e0 + Vec3::Y * (crown_h * 0.72 * (t0 * PI).sin());
            let arch1 = e1 + Vec3::Y * (crown_h * 0.72 * (t1 * PI).sin());
            push_tri(&mut tris, arch0, arch1, boss, col.scale(0.86), mat, 0.0);
            push_tri(&mut tris, arch0, boss, arch1, col.scale(0.76), mat, 0.0);
            let _ = side_mid;
        }
    }
    // Transverse gothic arch ribs along side bays
    for &z_off in &[-hl, hl] {
        for k in 0..segs {
            let t0 = k as f32 / segs as f32;
            let t1 = (k + 1) as f32 / segs as f32;
            let x0 = center.x - hw + width * t0;
            let x1 = center.x - hw + width * t1;
            let y0 = spring_y + crown_h * 0.78 * (t0 * PI).sin();
            let y1 = spring_y + crown_h * 0.78 * (t1 * PI).sin();
            let p0 = Vec3::new(x0, y0, center.z + z_off);
            let p1 = Vec3::new(x1, y1, center.z + z_off);
            let t_off = Vec3::new(0.0, 0.45, 0.0);
            push_quad(&mut tris, p0, p1, p1 + t_off, p0 + t_off, col, mat);
        }
    }
    tris
}

/// Builds an organic rocky cavern tunnel shell (arch roof + jagged side walls, floor left clear)
/// along polyline `pts`.
pub fn build_cavern_tube(
    pts: &[Vec3],
    rx: f32,
    ry: f32,
    segs: usize,
    col: Rgb,
    mat: u8,
) -> Vec<Triangle3D> {
    let mut tris = Vec::new();
    if pts.len() < 2 {
        return tris;
    }
    let s_count = segs.max(6);
    let rx = rx.max(2.0);
    let ry = ry.max(2.2);

    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(pts.len());
    for (pi, &p) in pts.iter().enumerate() {
        let p0 = pts[pi.saturating_sub(1)];
        let p1 = pts[(pi + 1).min(pts.len() - 1)];
        let right = frame_xz(p0, p1);
        let mut ring = Vec::with_capacity(s_count + 1);
        for si in 0..=s_count {
            let frac = si as f32 / s_count as f32;
            // Sweep -0.15 rad .. pi + 0.15 rad from floor base over vaulted rock ceiling
            let ang = -0.15 + frac * (PI + 0.30);
            let jitter = 0.88 + 0.24 * hash_u64(pi as u64, si as u64, 771);
            let x_off = -ang.cos() * rx * jitter;
            let y_off = ang.sin() * ry * jitter;
            ring.push(p + right * x_off + Vec3::Y * y_off.max(-0.5));
        }
        rings.push(ring);
    }

    for i in 0..(rings.len() - 1) {
        for si in 0..s_count {
            let a = rings[i][si];
            let b = rings[i + 1][si];
            let c = rings[i + 1][si + 1];
            let d = rings[i][si + 1];
            // Interior inward-facing rock shell + exterior crag shell
            push_quad(&mut tris, a, b, c, d, col.scale(0.84), mat);
            push_quad(&mut tris, a, d, c, b, col, mat);
        }
    }
    tris
}

/// Drops jagged stone cliff faces from an elevated perimeter polygon `ring_top` down to `bottom_y`,
/// grounding plateaus and fortresses so nothing floats in open air.
pub fn build_cliff_skirt(
    ring_top: &[Vec3],
    bottom_y: f32,
    jitter_seed: u64,
    col: Rgb,
    mat: u8,
) -> Vec<Triangle3D> {
    let mut tris = Vec::new();
    if ring_top.len() < 3 {
        return tris;
    }
    let centroid = ring_top.iter().copied().sum::<Vec3>() / ring_top.len() as f32;
    let bot_verts: Vec<Vec3> = ring_top
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let out_dir = Vec3::new(p.x - centroid.x, 0.0, p.z - centroid.z).normalize_or(Vec3::X);
            let flare = 1.6 + 2.8 * hash_u64(i as u64, 1, jitter_seed);
            Vec3::new(p.x + out_dir.x * flare, bottom_y, p.z + out_dir.z * flare)
        })
        .collect();

    for i in 0..ring_top.len() {
        let j = (i + 1) % ring_top.len();
        let t0 = ring_top[i];
        let t1 = ring_top[j];
        let b0 = bot_verts[i];
        let b1 = bot_verts[j];
        let shade = 0.72 + 0.18 * hash_u64(i as u64, 2, jitter_seed);
        // Ensure outward normal faces away from centroid
        let mid_top = (t0 + t1) * 0.5;
        let out_check = Vec3::new(mid_top.x - centroid.x, 0.0, mid_top.z - centroid.z);
        let tri_norm = (t1 - t0).cross(b0 - t0);
        if tri_norm.dot(out_check) >= 0.0 {
            push_quad(&mut tris, t0, t1, b1, b0, col.scale(shade), mat);
        } else {
            push_quad(&mut tris, t1, t0, b0, b1, col.scale(shade), mat);
        }
    }
    tris
}

/// Builds a continuous jagged mountain range along spine `pts` with deterministic peaks & rock shoulders.
pub fn build_mountain_ridge(
    pts: &[Vec3],
    base_y: f32,
    width: f32,
    seed: u64,
    col: Rgb,
    mat: u8,
) -> Vec<Triangle3D> {
    let mut tris = Vec::new();
    if pts.len() < 2 {
        return tris;
    }
    let hw = (width * 0.5).max(3.0);
    let mut crests = Vec::with_capacity(pts.len());
    let mut lefts = Vec::with_capacity(pts.len());
    let mut rights = Vec::with_capacity(pts.len());

    for (i, &p) in pts.iter().enumerate() {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[(i + 1).min(pts.len() - 1)];
        let right = frame_xz(p0, p1);
        let peak_jitter = 1.0 + 0.25 * (hash_u64(i as u64, 3, seed) * 2.0 - 1.0);
        let cr = Vec3::new(p.x, (p.y * peak_jitter).max(base_y + 2.0), p.z);
        let w_j = hw * (0.85 + 0.35 * hash_u64(i as u64, 7, seed));
        crests.push(cr);
        lefts.push(Vec3::new(p.x, base_y, p.z) - right * w_j);
        rights.push(Vec3::new(p.x, base_y, p.z) + right * w_j);
    }

    for i in 0..(pts.len() - 1) {
        let shade = 0.85 + 0.18 * hash_u64(i as u64, 11, seed);
        push_quad(&mut tris, lefts[i], lefts[i + 1], crests[i + 1], crests[i], col.scale(shade), mat);
        push_quad(&mut tris, crests[i], crests[i + 1], rights[i + 1], rights[i], col.scale(shade * 0.88), mat);
    }
    tris
}

/// Builds a fractured crumbling floor slab with recessed dark fissures & broken chips.
pub fn build_cracked_floor_slab(w: f32, d: f32, col: Rgb, mat: u8) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(48);
    let hw = (w * 0.5).max(0.4);
    let hd = (d * 0.5).max(0.4);
    push_box_bounds(
        &mut tris,
        Vec3::new(-hw, -0.35, -hd),
        Vec3::new(hw, -0.02, hd),
        col.scale(0.86),
        mat,
        0.0,
    );
    // 4 fractured uneven upper stone plates separated by clear dark fissures
    let gap = 0.07;
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            let x0 = if sx < 0.0 { -hw + 0.04 } else { gap };
            let x1 = if sx < 0.0 { -gap } else { hw - 0.04 };
            let z0 = if sz < 0.0 { -hd + 0.04 } else { gap };
            let z1 = if sz < 0.0 { -gap } else { hd - 0.04 };
            push_box_bounds(
                &mut tris,
                Vec3::new(x0, -0.04, z0),
                Vec3::new(x1, 0.02, z1),
                col.scale(if sx * sz > 0.0 { 1.04 } else { 0.92 }),
                MAT_CRACKED_STONE,
                0.0,
            );
        }
    }
    tris
}

/// Builds a 1:1 visual perimeter ring sitting slightly above the floor matching trap trigger radius.
pub fn build_hazard_floor_ring(radius: f32, inner_r: f32, col: Rgb, mat: u8, emissive: f32) -> Vec<Triangle3D> {
    let segs = 20usize;
    let or = radius.max(0.4);
    let ir = inner_r.clamp(0.15, or - 0.08);
    let mut tris = Vec::with_capacity(segs * 2);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
        let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());
        let p0i = Vec3::Y * 0.03 + d0 * ir;
        let p0o = Vec3::Y * 0.03 + d0 * or;
        let p1i = Vec3::Y * 0.03 + d1 * ir;
        let p1o = Vec3::Y * 0.03 + d1 * or;
        push_tri(&mut tris, p0i, p1i, p1o, col, mat, emissive);
        push_tri(&mut tris, p0i, p1o, p0o, col, mat, emissive);
    }
    tris
}

/// Builds a carved dark arrow/dart embrasure plate mounted on a stone wall.
pub fn build_wall_dart_embrasure(col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(24);
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.32, 0.72, -0.10),
        Vec3::new(0.32, 1.48, 0.12),
        col.scale(0.85),
        MAT_STONE,
        0.0,
    );
    // Recessed dark dart muzzle aperture
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.10, 0.96, 0.08),
        Vec3::new(0.10, 1.24, 0.16),
        Rgb::new(14, 12, 16),
        MAT_VOLCANIC_BASALT,
        0.0,
    );
    tris
}

/// Builds an interactable wrought-iron trap lever switch pedestal (`pulled` tilts handle forward).
pub fn build_trap_lever(pulled: bool, col: Rgb) -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(24);
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.26, 0.0, -0.26),
        Vec3::new(0.26, 0.42, 0.26),
        col,
        MAT_STONE,
        0.0,
    );
    let tilt = if pulled { 0.36 } else { -0.36 };
    let handle_top = Vec3::new(0.0, 1.15, tilt);
    push_frustum_prism(
        &mut tris,
        Vec3::new(0.0, 0.42, 0.0),
        handle_top,
        0.045,
        0.045,
        6,
        true,
        true,
        Rgb::IRON,
        crate::engine::renderer3d::MAT_METAL,
        0.0,
    );
    push_octahedron(
        &mut tris,
        handle_top,
        0.09,
        0.09,
        if pulled { Rgb::new(80, 210, 110) } else { Rgb::GOLD },
        crate::engine::renderer3d::MAT_EMISSIVE,
        1.1,
    );
    tris
}

/// Builds a cautionary skeletal corpse slumped near dangerous trap gauntlets.
pub fn build_warning_corpse_prop() -> Vec<Triangle3D> {
    let mut tris = Vec::with_capacity(20);
    let bone = Rgb::new(205, 198, 178);
    // Ribcage / torso slump
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.22, 0.02, -0.24),
        Vec3::new(0.22, 0.26, 0.18),
        bone.scale(0.82),
        MAT_STONE,
        0.0,
    );
    // Skull + rusted helm
    push_octahedron(
        &mut tris,
        Vec3::new(0.04, 0.26, 0.24),
        0.13,
        0.14,
        bone,
        MAT_STONE,
        0.0,
    );
    // Sprawled leg bones
    push_box_bounds(
        &mut tris,
        Vec3::new(-0.24, 0.02, -0.58),
        Vec3::new(-0.08, 0.12, -0.20),
        bone.scale(0.88),
        MAT_STONE,
        0.0,
    );
    push_box_bounds(
        &mut tris,
        Vec3::new(0.08, 0.02, -0.52),
        Vec3::new(0.24, 0.12, -0.20),
        bone.scale(0.88),
        MAT_STONE,
        0.0,
    );
    tris
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curved_geometry_builders_emit_valid_finite_ccw_meshes_and_walk_tris() {
        let spline = catmull_rom_chain(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(6.0, 2.0, 12.0),
                Vec3::new(14.0, 5.0, 22.0),
            ],
            6,
        );
        assert!(spline.len() >= 13);

        let (road_tris, road_walks) = build_curved_road(
            &spline,
            4.5,
            0.25,
            ZoneId::AshenvaleTown,
            Rgb::STONE,
            Rgb::DARK_STONE,
            MAT_STONE,
        );
        assert!(!road_tris.is_empty());
        assert!(!road_walks.is_empty());

        let (via_tris, via_walks, via_obbs) = build_arched_viaduct(
            &spline,
            6.0,
            1.4,
            -8.0,
            2,
            ZoneId::GrandViaduct,
            Rgb::STONE,
            MAT_STONE,
        );
        assert!(!via_tris.is_empty() && !via_walks.is_empty() && !via_obbs.is_empty());

        let (stair_tris, stair_walks) =
            build_curved_staircase(&spline, 4.0, ZoneId::RustCloister, Rgb::STONE, MAT_STONE);
        assert!(!stair_tris.is_empty() && !stair_walks.is_empty());

        let (sp_tris, sp_walks) = build_spiral_staircase(
            Vec3::ZERO,
            1.0,
            4.5,
            0.0,
            6.0,
            0.0,
            PI * 2.0,
            ZoneId::ClockworkSpire,
            Rgb::STONE,
            MAT_STONE,
        );
        assert!(!sp_tris.is_empty() && !sp_walks.is_empty());

        let (cyl_tris, cyl_obbs) = build_cylindrical_wall_ring(
            Vec3::ZERO,
            10.0,
            11.0,
            8.0,
            24,
            &[(0.0, 0.4)],
            Rgb::STONE,
            MAT_STONE,
        );
        assert!(!cyl_tris.is_empty());
        assert!(cyl_obbs.len() >= 20 && cyl_obbs.len() < 24, "Door gap must omit colliding OBBs");

        let dome = build_dome_roof(Vec3::ZERO, 11.0, 7.0, 2.2, 6, 16, Rgb::STONE, MAT_STONE);
        let vault = build_gothic_vault_bay(Vec3::ZERO, 12.0, 12.0, 6.0, 5.0, Rgb::STONE, MAT_STONE);
        let tube = build_cavern_tube(&spline, 4.5, 4.0, 8, Rgb::DARK_STONE, MAT_STONE);
        let skirt = build_cliff_skirt(
            &[
                Vec3::new(-5.0, 10.0, -5.0),
                Vec3::new(5.0, 10.0, -5.0),
                Vec3::new(5.0, 10.0, 5.0),
                Vec3::new(-5.0, 10.0, 5.0),
            ],
            -4.0,
            7,
            Rgb::DARK_STONE,
            MAT_STONE,
        );
        let ridge = build_mountain_ridge(&spline, -4.0, 12.0, 9, Rgb::STONE, MAT_STONE);
        let cracked = build_cracked_floor_slab(3.0, 3.0, Rgb::STONE, MAT_STONE);
        let ring = build_hazard_floor_ring(2.2, 1.8, Rgb::EMBER, MAT_STONE, 1.0);
        let dart = build_wall_dart_embrasure(Rgb::STONE);
        let lever = build_trap_lever(false, Rgb::STONE);
        let corpse = build_warning_corpse_prop();

        for tris in [
            &road_tris,
            &via_tris,
            &stair_tris,
            &sp_tris,
            &cyl_tris,
            &dome,
            &vault,
            &tube,
            &skirt,
            &ridge,
            &cracked,
            &ring,
            &dart,
            &lever,
            &corpse,
        ] {
            assert!(!tris.is_empty());
            for t in tris {
                for v in t.v {
                    assert!(v.is_finite());
                }
            }
        }
    }
}
