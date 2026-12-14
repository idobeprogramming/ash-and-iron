//! Sculpted 3D heightfield terrains, arbitrary-slope walkable triangles,
//! oriented bounding box & cylinder wall colliders, molten lava hazard basins,
//! and 2D spatial acceleration grid.

use crate::engine::renderer3d::Triangle3D;
use crate::engine::terminal::Rgb;
use crate::game::world3d::ZoneId;
use glam::{Vec2, Vec3};

/// Continuous heightfield patch with deterministic multi-biome relief, road blending,
/// rectangular hole carving, and exact `(0,0)-(1,1)` triangle-diagonal sampling parity.
#[derive(Debug, Clone)]
pub struct TerrainPatch {
    pub origin_x: f32,
    pub origin_z: f32,
    pub cell_size: f32,
    pub cols: usize,
    pub rows: usize,
    /// Row-major `(cols + 1) * (rows + 1)` vertex heights indexed `[iz * (cols + 1) + ix]`.
    pub heights: Vec<f32>,
    /// Row-major `cols * rows` surface material IDs indexed `[cz * cols + cx]`.
    pub materials: Vec<u8>,
    /// Row-major `cols * rows` vertex tint colors indexed `[cz * cols + cx]`.
    pub colors: Vec<Rgb>,
    /// Row-major `cols * rows` zone ownership indexed `[cz * cols + cx]`.
    pub zones: Vec<ZoneId>,
    /// Row-major `cols * rows` hole flags (`true` = open pit / subterranean cutout).
    pub hole_mask: Vec<bool>,
}

impl TerrainPatch {
    pub fn new_flat(
        origin_x: f32,
        origin_z: f32,
        cell_size: f32,
        cols: usize,
        rows: usize,
        base_y: f32,
        zone: ZoneId,
        material: u8,
        color: Rgb,
    ) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let cell_size = cell_size.max(0.25);
        let v_count = (cols + 1) * (rows + 1);
        let c_count = cols * rows;
        Self {
            origin_x,
            origin_z,
            cell_size,
            cols,
            rows,
            heights: vec![base_y; v_count],
            materials: vec![material; c_count],
            colors: vec![color; c_count],
            zones: vec![zone; c_count],
            hole_mask: vec![false; c_count],
        }
    }

    #[inline]
    pub fn min_x(&self) -> f32 {
        self.origin_x
    }

    #[inline]
    pub fn max_x(&self) -> f32 {
        self.origin_x + self.cols as f32 * self.cell_size
    }

    #[inline]
    pub fn min_z(&self) -> f32 {
        self.origin_z
    }

    #[inline]
    pub fn max_z(&self) -> f32 {
        self.origin_z + self.rows as f32 * self.cell_size
    }

    #[inline]
    fn v_idx(&self, ix: usize, iz: usize) -> usize {
        iz * (self.cols + 1) + ix
    }

    #[inline]
    fn c_idx(&self, cx: usize, cz: usize) -> usize {
        cz * self.cols + cx
    }

    /// Deterministic 2D integer lattice hash returning `[0.0, 1.0)`.
    #[inline]
    pub fn hash2(ix: i32, iz: i32, seed: u64) -> f32 {
        let mut x = (ix as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (iz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        ((x >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    /// Smooth deterministic value noise in `[-1.0, 1.0]`.
    pub fn value_noise2(x: f32, z: f32, seed: u64) -> f32 {
        let fx = x.floor();
        let fz = z.floor();
        let ix = fx as i32;
        let iz = fz as i32;
        let tx = x - fx;
        let tz = z - fz;
        let sx = tx * tx * (3.0 - 2.0 * tx);
        let sz = tz * tz * (3.0 - 2.0 * tz);

        let v00 = Self::hash2(ix, iz, seed);
        let v10 = Self::hash2(ix + 1, iz, seed);
        let v01 = Self::hash2(ix, iz + 1, seed);
        let v11 = Self::hash2(ix + 1, iz + 1, seed);

        let a = v00 + (v10 - v00) * sx;
        let b = v01 + (v11 - v01) * sx;
        (a + (b - a) * sz) * 2.0 - 1.0
    }

    /// Multi-octave deterministic fBm noise in `[-1.0, 1.0]`.
    pub fn fbm2(x: f32, z: f32, freq: f32, octaves: u32, seed: u64) -> f32 {
        let oct = octaves.clamp(1, 6);
        let mut sum = 0.0f32;
        let mut amp = 1.0f32;
        let mut norm = 0.0f32;
        let mut f = freq;
        for o in 0..oct {
            sum += Self::value_noise2(x * f, z * f, seed.wrapping_add(o as u64 * 131)) * amp;
            norm += amp;
            amp *= 0.5;
            f *= 2.03;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }

    /// Applies an arbitrary deterministic height evaluation `f(world_x, world_z, cur_h) -> new_h`
    /// over every vertex of this patch.
    pub fn sculpt_with<F: FnMut(f32, f32, f32) -> f32>(&mut self, mut f: F) {
        for iz in 0..=self.rows {
            let wz = self.origin_z + iz as f32 * self.cell_size;
            for ix in 0..=self.cols {
                let wx = self.origin_x + ix as f32 * self.cell_size;
                let idx = self.v_idx(ix, iz);
                self.heights[idx] = f(wx, wz, self.heights[idx]);
            }
        }
    }

    /// Smoothly flattens terrain inside `[x0..x1] x [z0..z1]` to `target_y` with a quintic
    /// falloff margin `blend_margin` around the perimeter (preserving landmarks, staircases & towns).
    pub fn flatten_rect(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        target_y: f32,
        blend_margin: f32,
    ) {
        let (rx0, rx1) = (x0.min(x1), x0.max(x1));
        let (rz0, rz1) = (z0.min(z1), z0.max(z1));
        let m = blend_margin.max(0.0);
        for iz in 0..=self.rows {
            let wz = self.origin_z + iz as f32 * self.cell_size;
            if wz < rz0 - m || wz > rz1 + m {
                continue;
            }
            for ix in 0..=self.cols {
                let wx = self.origin_x + ix as f32 * self.cell_size;
                if wx < rx0 - m || wx > rx1 + m {
                    continue;
                }
                let dx = if wx < rx0 {
                    rx0 - wx
                } else if wx > rx1 {
                    wx - rx1
                } else {
                    0.0
                };
                let dz = if wz < rz0 {
                    rz0 - wz
                } else if wz > rz1 {
                    wz - rz1
                } else {
                    0.0
                };
                let d = (dx * dx + dz * dz).sqrt();
                let w = if d <= 1e-5 {
                    1.0
                } else if m <= 1e-4 || d >= m {
                    0.0
                } else {
                    let t = 1.0 - (d / m).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                if w > 0.0 {
                    let idx = self.v_idx(ix, iz);
                    self.heights[idx] = self.heights[idx] * (1.0 - w) + target_y * w;
                }
            }
        }
    }

    /// Smoothly flattens terrain within circular `radius` around `(cx, cz)` to `target_y`
    /// with a smooth falloff margin `blend_margin`.
    pub fn flatten_circle(
        &mut self,
        cx: f32,
        cz: f32,
        radius: f32,
        target_y: f32,
        blend_margin: f32,
    ) {
        let r = radius.max(0.0);
        let m = blend_margin.max(0.0);
        let outer = r + m;
        for iz in 0..=self.rows {
            let wz = self.origin_z + iz as f32 * self.cell_size;
            if (wz - cz).abs() > outer {
                continue;
            }
            for ix in 0..=self.cols {
                let wx = self.origin_x + ix as f32 * self.cell_size;
                let dist = ((wx - cx).powi(2) + (wz - cz).powi(2)).sqrt();
                if dist >= outer {
                    continue;
                }
                let w = if dist <= r {
                    1.0
                } else if m <= 1e-4 {
                    0.0
                } else {
                    let t = 1.0 - ((dist - r) / m).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                let idx = self.v_idx(ix, iz);
                self.heights[idx] = self.heights[idx] * (1.0 - w) + target_y * w;
            }
        }
    }

    /// Carves out grid cells overlapping `[x0..x1] x [z0..z1]` so subterranean vaults/pits/stairwells
    /// pass unobstructed through the terrain without blocking the player or camera.
    pub fn carve_hole_rect(&mut self, x0: f32, x1: f32, z0: f32, z1: f32) {
        let (hx0, hx1) = (x0.min(x1), x0.max(x1));
        let (hz0, hz1) = (z0.min(z1), z0.max(z1));
        for cz in 0..self.rows {
            let cz_mid = self.origin_z + (cz as f32 + 0.5) * self.cell_size;
            if cz_mid < hz0 || cz_mid > hz1 {
                continue;
            }
            for cx in 0..self.cols {
                let cx_mid = self.origin_x + (cx as f32 + 0.5) * self.cell_size;
                if cx_mid >= hx0 && cx_mid <= hx1 {
                    let c = self.c_idx(cx, cz);
                    self.hole_mask[c] = true;
                }
            }
        }
    }

    /// Paints zone, material, and/or base color across cells whose centers lie within `[x0..x1] x [z0..z1]`.
    pub fn paint_rect(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        zone: Option<ZoneId>,
        material: Option<u8>,
        color: Option<Rgb>,
    ) {
        let (px0, px1) = (x0.min(x1), x0.max(x1));
        let (pz0, pz1) = (z0.min(z1), z0.max(z1));
        for cz in 0..self.rows {
            let cz_mid = self.origin_z + (cz as f32 + 0.5) * self.cell_size;
            if cz_mid < pz0 || cz_mid > pz1 {
                continue;
            }
            for cx in 0..self.cols {
                let cx_mid = self.origin_x + (cx as f32 + 0.5) * self.cell_size;
                if cx_mid >= px0 && cx_mid <= px1 {
                    let c = self.c_idx(cx, cz);
                    if let Some(z) = zone {
                        self.zones[c] = z;
                    }
                    if let Some(m) = material {
                        self.materials[c] = m;
                    }
                    if let Some(col) = color {
                        self.colors[c] = col;
                    }
                }
            }
        }
    }

    /// Blends terrain height smoothly along a polyline road `pts`, creating natural graded hills/ramps
    /// and painting road `material` & `color` across `half_width`.
    pub fn blend_road_spline(
        &mut self,
        pts: &[Vec3],
        half_width: f32,
        shoulder: f32,
        mat: u8,
        col: Rgb,
    ) {
        if pts.len() < 2 {
            return;
        }
        let hw = half_width.max(0.5);
        let sh = shoulder.max(0.0);
        let outer = hw + sh;

        // Blend vertex heights toward nearest spline point Y
        for iz in 0..=self.rows {
            let wz = self.origin_z + iz as f32 * self.cell_size;
            for ix in 0..=self.cols {
                let wx = self.origin_x + ix as f32 * self.cell_size;
                let mut best_d2 = outer * outer;
                let mut best_y = 0.0f32;
                let mut found = false;
                for seg in pts.windows(2) {
                    let a = Vec2::new(seg[0].x, seg[0].z);
                    let b = Vec2::new(seg[1].x, seg[1].z);
                    let ab = b - a;
                    let ab_len2 = ab.length_squared();
                    let t = if ab_len2 > 1e-6 {
                        ((Vec2::new(wx, wz) - a).dot(ab) / ab_len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let proj = a + ab * t;
                    let d2 = Vec2::new(wx - proj.x, wz - proj.y).length_squared();
                    if d2 <= best_d2 {
                        best_d2 = d2;
                        best_y = seg[0].y + (seg[1].y - seg[0].y) * t;
                        found = true;
                    }
                }
                if found {
                    let d = best_d2.sqrt();
                    let w = if d <= hw {
                        1.0
                    } else if sh <= 1e-4 {
                        0.0
                    } else {
                        let t = 1.0 - ((d - hw) / sh).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    if w > 0.0 {
                        let idx = self.v_idx(ix, iz);
                        self.heights[idx] = self.heights[idx] * (1.0 - w) + best_y * w;
                    }
                }
            }
        }

        // Paint road cells within half_width
        let paint_r2 = (hw + self.cell_size * 0.35).powi(2);
        for cz in 0..self.rows {
            let wz = self.origin_z + (cz as f32 + 0.5) * self.cell_size;
            for cx in 0..self.cols {
                let wx = self.origin_x + (cx as f32 + 0.5) * self.cell_size;
                for seg in pts.windows(2) {
                    let a = Vec2::new(seg[0].x, seg[0].z);
                    let b = Vec2::new(seg[1].x, seg[1].z);
                    let ab = b - a;
                    let ab_len2 = ab.length_squared();
                    let t = if ab_len2 > 1e-6 {
                        ((Vec2::new(wx, wz) - a).dot(ab) / ab_len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let proj = a + ab * t;
                    if Vec2::new(wx - proj.x, wz - proj.y).length_squared() <= paint_r2 {
                        let c = self.c_idx(cx, cz);
                        self.materials[c] = mat;
                        self.colors[c] = col;
                        break;
                    }
                }
            }
        }
    }

    /// Samples the exact rendered triangle plane `(height, unit_normal, zone, material)` at `(x, z)`,
    /// returning `None` if `(x, z)` is outside the patch or falls inside a carved `hole_mask` cell.
    pub fn sample(&self, x: f32, z: f32) -> Option<(f32, Vec3, ZoneId, u8)> {
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let lx = (x - self.origin_x) / self.cell_size;
        let lz = (z - self.origin_z) / self.cell_size;
        if lx < -1e-4 || lz < -1e-4 || lx > self.cols as f32 + 1e-4 || lz > self.rows as f32 + 1e-4 {
            return None;
        }
        let cx = (lx.floor() as isize).clamp(0, self.cols as isize - 1) as usize;
        let cz = (lz.floor() as isize).clamp(0, self.rows as isize - 1) as usize;
        let c = self.c_idx(cx, cz);
        if self.hole_mask[c] {
            return None;
        }

        let u = (lx - cx as f32).clamp(0.0, 1.0);
        let v = (lz - cz as f32).clamp(0.0, 1.0);
        let h00 = self.heights[self.v_idx(cx, cz)];
        let h10 = self.heights[self.v_idx(cx + 1, cz)];
        let h01 = self.heights[self.v_idx(cx, cz + 1)];
        let h11 = self.heights[self.v_idx(cx + 1, cz + 1)];

        // Exact (0,0)-(1,1) diagonal split matching build_mesh() vertex order 1:1
        let (h, norm) = if v <= u {
            let y = h00 + u * (h10 - h00) + v * (h11 - h10);
            let p00 = Vec3::new(0.0, h00, 0.0);
            let p11 = Vec3::new(self.cell_size, h11, self.cell_size);
            let p10 = Vec3::new(self.cell_size, h10, 0.0);
            let n = (p11 - p00).cross(p10 - p00).normalize_or(Vec3::Y);
            (y, n)
        } else {
            let y = h00 + u * (h11 - h01) + v * (h01 - h00);
            let p00 = Vec3::new(0.0, h00, 0.0);
            let p01 = Vec3::new(0.0, h01, self.cell_size);
            let p11 = Vec3::new(self.cell_size, h11, self.cell_size);
            let n = (p01 - p00).cross(p11 - p00).normalize_or(Vec3::Y);
            (y, n)
        };
        let n_up = if norm.y < 0.0 { -norm } else { norm };
        Some((h, n_up, self.zones[c], self.materials[c]))
    }

    /// Generates all outward CCW surface triangles plus optional downward cliff skirts around
    /// boundary edges & carved holes (`skirt_depth > 0.0`).
    pub fn build_mesh(&self, skirt_depth: f32) -> Vec<Triangle3D> {
        let mut tris = Vec::with_capacity(self.cols * self.rows * 2);
        let s = self.cell_size;
        for cz in 0..self.rows {
            let z0 = self.origin_z + cz as f32 * s;
            let z1 = z0 + s;
            for cx in 0..self.cols {
                let c = self.c_idx(cx, cz);
                if self.hole_mask[c] {
                    continue;
                }
                let x0 = self.origin_x + cx as f32 * s;
                let x1 = x0 + s;
                let h00 = self.heights[self.v_idx(cx, cz)];
                let h10 = self.heights[self.v_idx(cx + 1, cz)];
                let h01 = self.heights[self.v_idx(cx, cz + 1)];
                let h11 = self.heights[self.v_idx(cx + 1, cz + 1)];

                let p00 = Vec3::new(x0, h00, z0);
                let p10 = Vec3::new(x1, h10, z0);
                let p01 = Vec3::new(x0, h01, z1);
                let p11 = Vec3::new(x1, h11, z1);

                let mat = self.materials[c];
                let col = self.colors[c];

                // Tri A (v <= u): (p00, p11, p10) -> outward +Y CCW
                tris.push(Triangle3D {
                    v: [p00, p11, p10],
                    color: col,
                    material: mat,
                    emissive: 0.0,
                    double_sided: false,
                });
                // Tri B (v > u): (p00, p01, p11) -> outward +Y CCW
                tris.push(Triangle3D {
                    v: [p00, p01, p11],
                    color: col,
                    material: mat,
                    emissive: 0.0,
                    double_sided: false,
                });

                if skirt_depth > 0.05 {
                    let skirt_col = col.scale(0.68);
                    let mut push_skirt = |a: Vec3, b: Vec3| {
                        let a_bot = Vec3::new(a.x, a.y - skirt_depth, a.z);
                        let b_bot = Vec3::new(b.x, b.y - skirt_depth, b.z);
                        tris.push(Triangle3D {
                            v: [a, b, b_bot],
                            color: skirt_col,
                            material: crate::engine::renderer3d::MAT_STONE,
                            emissive: 0.0,
                            double_sided: false,
                        });
                        tris.push(Triangle3D {
                            v: [a, b_bot, a_bot],
                            color: skirt_col,
                            material: crate::engine::renderer3d::MAT_STONE,
                            emissive: 0.0,
                            double_sided: false,
                        });
                    };
                    // Outward normals: North -Z needs a=p00, b=p10 -> (p10-p00)x(p00_bot-p00) = (+X)x(-Y) = -Z
                    if cz == 0 || self.hole_mask[self.c_idx(cx, cz - 1)] {
                        push_skirt(p00, p10);
                    }
                    // South +Z: a=p11, b=p01 -> (-X)x(-Y) = +Z
                    if cz + 1 == self.rows || self.hole_mask[self.c_idx(cx, cz + 1)] {
                        push_skirt(p11, p01);
                    }
                    // West -X: a=p01, b=p00 -> (-Z)x(-Y) = -X
                    if cx == 0 || self.hole_mask[self.c_idx(cx - 1, cz)] {
                        push_skirt(p01, p00);
                    }
                    // East +X: a=p10, b=p11 -> (+Z)x(-Y) = +X
                    if cx + 1 == self.cols || self.hole_mask[self.c_idx(cx + 1, cz)] {
                        push_skirt(p10, p11);
                    }
                }
            }
        }
        tris
    }
}

/// Arbitrary-slope walkable triangle (for curved roads, arched bridges, spiral staircases,
/// cathedral domes/steps) with O(1) XZ AABB rejection and barycentric plane evaluation.
#[derive(Debug, Clone, Copy)]
pub struct WalkTri {
    pub v0: Vec3,
    pub v1: Vec3,
    pub v2: Vec3,
    pub normal: Vec3,
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub zone: ZoneId,
    pub material: u8,
    pub requires_shortcut: Option<usize>,
    pub requires_destroy_wall: Option<usize>,
    /// True if part of an explicit stair flight (bypasses steep cliff slide-back).
    pub is_stair: bool,
}

impl WalkTri {
    pub fn new(v0: Vec3, v1: Vec3, v2: Vec3, zone: ZoneId, material: u8, is_stair: bool) -> Self {
        let mut n = (v1 - v0).cross(v2 - v0).normalize_or(Vec3::Y);
        if n.y < 0.0 {
            n = -n;
        }
        Self {
            v0,
            v1,
            v2,
            normal: n,
            min_x: v0.x.min(v1.x).min(v2.x),
            max_x: v0.x.max(v1.x).max(v2.x),
            min_z: v0.z.min(v1.z).min(v2.z),
            max_z: v0.z.max(v1.z).max(v2.z),
            zone,
            material,
            requires_shortcut: None,
            requires_destroy_wall: None,
            is_stair,
        }
    }

    #[inline]
    pub fn height_at(&self, x: f32, z: f32) -> Option<(f32, Vec3)> {
        if x < self.min_x - 1e-4
            || x > self.max_x + 1e-4
            || z < self.min_z - 1e-4
            || z > self.max_z + 1e-4
        {
            return None;
        }
        if self.normal.y < 0.05 {
            return None;
        }
        let d0x = self.v1.x - self.v0.x;
        let d0z = self.v1.z - self.v0.z;
        let d1x = self.v2.x - self.v0.x;
        let d1z = self.v2.z - self.v0.z;
        let det = d0x * d1z - d1x * d0z;
        if det.abs() < 1e-6 {
            return None;
        }
        let inv_det = 1.0 / det;
        let px = x - self.v0.x;
        let pz = z - self.v0.z;
        let u = (px * d1z - d1x * pz) * inv_det;
        let v = (d0x * pz - px * d0z) * inv_det;
        let w = 1.0 - u - v;
        if u < -1e-4 || v < -1e-4 || w < -1e-4 {
            return None;
        }
        let y = w * self.v0.y + u * self.v1.y + v * self.v2.y;
        Some((y, self.normal))
    }
}

/// Oriented Bounding Box collider (yaw rotated around Y axis) for angled walls,
/// curved bridge parapets, octagonal bastion rooms, and cylindrical tower segments.
#[derive(Debug, Clone, Copy)]
pub struct WallObb {
    pub center: Vec3,
    pub half_extents: Vec3,
    pub yaw: f32,
    pub cos_yaw: f32,
    pub sin_yaw: f32,
    pub blocks_camera_only: bool,
    pub blocks_while_shortcut_locked: Option<usize>,
    pub fog_gate_boss: Option<usize>,
    pub blocks_while_wall_intact: Option<usize>,
}

impl WallObb {
    pub fn new(
        center: Vec3,
        half_extents: Vec3,
        yaw: f32,
        blocks_camera_only: bool,
    ) -> Self {
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        Self {
            center,
            half_extents: half_extents.abs(),
            yaw,
            cos_yaw,
            sin_yaw,
            blocks_camera_only,
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
            blocks_while_wall_intact: None,
        }
    }

    #[inline]
    pub fn aabb_xz(&self) -> (f32, f32, f32, f32) {
        let ex = self.half_extents.x * self.cos_yaw.abs()
            + self.half_extents.z * self.sin_yaw.abs();
        let ez = self.half_extents.x * self.sin_yaw.abs()
            + self.half_extents.z * self.cos_yaw.abs();
        (
            self.center.x - ex,
            self.center.x + ex,
            self.center.z - ez,
            self.center.z + ez,
        )
    }

    #[inline]
    pub fn is_active(
        &self,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> bool {
        if let Some(sc) = self.blocks_while_shortcut_locked {
            if unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(b) = self.fog_gate_boss {
            if defeated_bosses.get(b).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(dw) = self.blocks_while_wall_intact {
            if destroyed_walls.get(dw).copied().unwrap_or(false) {
                return false;
            }
        }
        true
    }

    /// Y-aware circle pushout in world XZ against this oriented box.
    #[inline]
    pub fn pushout_circle(&self, x: f32, y: f32, z: f32, radius: f32) -> Option<(f32, f32)> {
        let actor_y0 = y + 0.15;
        let actor_y1 = y + 1.75;
        let min_y = self.center.y - self.half_extents.y;
        let max_y = self.center.y + self.half_extents.y;
        if actor_y1 <= min_y || actor_y0 >= max_y {
            return None;
        }
        let dx = x - self.center.x;
        let dz = z - self.center.z;
        let lx = dx * self.cos_yaw - dz * self.sin_yaw;
        let lz = dx * self.sin_yaw + dz * self.cos_yaw;
        let hx = self.half_extents.x;
        let hz = self.half_extents.z;

        let cx = lx.clamp(-hx, hx);
        let cz = lz.clamp(-hz, hz);
        let dlx = lx - cx;
        let dlz = lz - cz;
        let d2 = dlx * dlx + dlz * dlz;
        if d2 >= radius * radius {
            return None;
        }
        let (nlx, nlz) = if d2 > 1e-8 {
            let d = d2.sqrt();
            let push = (radius - d) + 0.001;
            (lx + (dlx / d) * push, lz + (dlz / d) * push)
        } else {
            let dl = (lx + hx).abs();
            let dr = (hx - lx).abs();
            let db = (lz + hz).abs();
            let df = (hz - lz).abs();
            let m = dl.min(dr).min(db).min(df);
            if (m - dl).abs() < 1e-5 {
                (-hx - radius - 0.002, lz)
            } else if (m - dr).abs() < 1e-5 {
                (hx + radius + 0.002, lz)
            } else if (m - db).abs() < 1e-5 {
                (lx, -hz - radius - 0.002)
            } else {
                (lx, hz + radius + 0.002)
            }
        };
        let wx = self.center.x + nlx * self.cos_yaw + nlz * self.sin_yaw;
        let wz = self.center.z - nlx * self.sin_yaw + nlz * self.cos_yaw;
        Some((wx, wz))
    }

    #[inline]
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<f32> {
        let rel = origin - self.center;
        let lo = Vec3::new(
            rel.x * self.cos_yaw - rel.z * self.sin_yaw,
            rel.y,
            rel.x * self.sin_yaw + rel.z * self.cos_yaw,
        );
        let ld = Vec3::new(
            dir.x * self.cos_yaw - dir.z * self.sin_yaw,
            dir.y,
            dir.x * self.sin_yaw + dir.z * self.cos_yaw,
        );
        let inv = Vec3::new(
            if ld.x.abs() > 1e-6 { 1.0 / ld.x } else { f32::INFINITY },
            if ld.y.abs() > 1e-6 { 1.0 / ld.y } else { f32::INFINITY },
            if ld.z.abs() > 1e-6 { 1.0 / ld.z } else { f32::INFINITY },
        );
        let bmin = -self.half_extents;
        let bmax = self.half_extents;
        let t1 = (bmin - lo) * inv;
        let t2 = (bmax - lo) * inv;
        let tmin = t1.min(t2);
        let tmax = t1.max(t2);
        let enter = tmin.x.max(tmin.y).max(tmin.z);
        let exit = tmax.x.min(tmax.y).min(tmax.z);
        if exit >= enter.max(0.02) && enter < max_dist {
            Some(enter.max(0.02))
        } else {
            None
        }
    }

    #[inline]
    pub fn ceiling_y_at(&self, pos: Vec3) -> Option<f32> {
        if !self.blocks_camera_only {
            return None;
        }
        let min_y = self.center.y - self.half_extents.y;
        if min_y < pos.y + 0.5 || min_y > pos.y + 12.0 {
            return None;
        }
        let dx = pos.x - self.center.x;
        let dz = pos.z - self.center.z;
        let lx = dx * self.cos_yaw - dz * self.sin_yaw;
        let lz = dx * self.sin_yaw + dz * self.cos_yaw;
        if lx.abs() <= self.half_extents.x && lz.abs() <= self.half_extents.z {
            Some(min_y)
        } else {
            None
        }
    }
}

/// True vertical cylinder wall / pillar collider with exact XZ circle collision & ray intersection.
#[derive(Debug, Clone, Copy)]
pub struct WallCylinder {
    pub center_xz: Vec2,
    pub radius: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub blocks_camera_only: bool,
    pub blocks_while_shortcut_locked: Option<usize>,
    pub fog_gate_boss: Option<usize>,
    pub blocks_while_wall_intact: Option<usize>,
}

impl WallCylinder {
    #[inline]
    pub fn is_active(
        &self,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
    ) -> bool {
        if let Some(sc) = self.blocks_while_shortcut_locked {
            if unlocked_shortcuts.get(sc).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(b) = self.fog_gate_boss {
            if defeated_bosses.get(b).copied().unwrap_or(false) {
                return false;
            }
        }
        if let Some(dw) = self.blocks_while_wall_intact {
            if destroyed_walls.get(dw).copied().unwrap_or(false) {
                return false;
            }
        }
        true
    }

    #[inline]
    pub fn pushout_circle(&self, x: f32, y: f32, z: f32, actor_r: f32) -> Option<(f32, f32)> {
        let actor_y0 = y + 0.15;
        let actor_y1 = y + 1.75;
        if actor_y1 <= self.min_y || actor_y0 >= self.max_y {
            return None;
        }
        let dx = x - self.center_xz.x;
        let dz = z - self.center_xz.y;
        let min_sep = self.radius + actor_r;
        let d2 = dx * dx + dz * dz;
        if d2 >= min_sep * min_sep {
            return None;
        }
        let (nx, nz) = if d2 > 1e-8 {
            let d = d2.sqrt();
            (dx / d, dz / d)
        } else {
            (1.0, 0.0)
        };
        let push = min_sep + 0.001;
        Some((self.center_xz.x + nx * push, self.center_xz.y + nz * push))
    }

    #[inline]
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<f32> {
        let ox = origin.x - self.center_xz.x;
        let oz = origin.z - self.center_xz.y;
        let a = dir.x * dir.x + dir.z * dir.z;
        let mut best: Option<f32> = None;

        if a > 1e-8 {
            let b = 2.0 * (ox * dir.x + oz * dir.z);
            let c = ox * ox + oz * oz - self.radius * self.radius;
            let disc = b * b - 4.0 * a * c;
            if disc >= 0.0 {
                let sdisc = disc.sqrt();
                for t in [(-b - sdisc) / (2.0 * a), (-b + sdisc) / (2.0 * a)] {
                    if t >= 0.02 && t < max_dist {
                        let hy = origin.y + dir.y * t;
                        if hy >= self.min_y && hy <= self.max_y {
                            best = Some(best.map_or(t, |cur| cur.min(t)));
                        }
                    }
                }
            }
        }
        if dir.y.abs() > 1e-6 {
            for cap_y in [self.min_y, self.max_y] {
                let t = (cap_y - origin.y) / dir.y;
                if t >= 0.02 && t < max_dist {
                    let hx = ox + dir.x * t;
                    let hz = oz + dir.z * t;
                    if hx * hx + hz * hz <= self.radius * self.radius {
                        best = Some(best.map_or(t, |cur| cur.min(t)));
                    }
                }
            }
        }
        best
    }

    #[inline]
    pub fn ceiling_y_at(&self, pos: Vec3) -> Option<f32> {
        if !self.blocks_camera_only {
            return None;
        }
        if self.min_y < pos.y + 0.5 || self.min_y > pos.y + 12.0 {
            return None;
        }
        let dx = pos.x - self.center_xz.x;
        let dz = pos.z - self.center_xz.y;
        if dx * dx + dz * dz <= self.radius * self.radius {
            Some(self.min_y)
        } else {
            None
        }
    }
}

/// Molten lava hazard basin inflicting rapid heavy Classic-Souls DoT while wading.
#[derive(Debug, Clone, Copy)]
pub struct LavaZone {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub surface_y: f32,
    pub damage_per_sec: f32,
    pub exclude_circle: Option<(f32, f32, f32)>,
}

impl LavaZone {
    #[inline]
    pub fn contains_xz(&self, x: f32, z: f32) -> bool {
        if x < self.min_x || x > self.max_x || z < self.min_z || z > self.max_z {
            return false;
        }
        if let Some((cx, cz, r)) = self.exclude_circle {
            let dx = x - cx;
            let dz = z - cz;
            if dx * dx + dz * dz <= r * r {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone, Default)]
pub struct GridCell {
    pub walls: Vec<u32>,
    pub wall_obbs: Vec<u32>,
    pub wall_cyls: Vec<u32>,
    pub surfaces: Vec<u32>,
    pub walk_tris: Vec<u32>,
    pub terrains: Vec<u32>,
}

/// Uniform 8m x 8m XZ spatial acceleration grid covering `[-320..320] x [-120..440]`.
/// Items are inflated by `+1.0m` on insertion so point / radius<=1.0 queries check ONLY one cell!
#[derive(Debug, Clone)]
pub struct CollisionGrid {
    pub origin_x: f32,
    pub origin_z: f32,
    pub cell_size: f32,
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<GridCell>,
}

impl Default for CollisionGrid {
    fn default() -> Self {
        let cols = 80;
        let rows = 70;
        Self {
            origin_x: -320.0,
            origin_z: -120.0,
            cell_size: 8.0,
            cols,
            rows,
            cells: vec![GridCell::default(); cols * rows],
        }
    }
}

impl CollisionGrid {
    const INFLATE: f32 = 1.05;

    pub fn build(
        walls_xz: &[(f32, f32, f32, f32)],
        obbs: &[WallObb],
        cyls: &[WallCylinder],
        surfaces_xz: &[(f32, f32, f32, f32)],
        walk_tris: &[WalkTri],
        terrains: &[TerrainPatch],
    ) -> Self {
        Self::build_in(Self::default(), walls_xz, obbs, cyls, surfaces_xz, walk_tris, terrains)
    }

    /// Empty grid of `cols x rows` 8 m cells starting at `(origin_x, origin_z)`.
    pub fn with_extent(origin_x: f32, origin_z: f32, cols: usize, rows: usize) -> Self {
        Self {
            origin_x,
            origin_z,
            cell_size: 8.0,
            cols,
            rows,
            cells: vec![GridCell::default(); cols * rows],
        }
    }

    /// Fills `grid` with everything overlapping its extent (the rest is skipped).
    pub fn build_in(
        mut grid: Self,
        walls_xz: &[(f32, f32, f32, f32)],
        obbs: &[WallObb],
        cyls: &[WallCylinder],
        surfaces_xz: &[(f32, f32, f32, f32)],
        walk_tris: &[WalkTri],
        terrains: &[TerrainPatch],
    ) -> Self {
        for (i, &(x0, x1, z0, z1)) in walls_xz.iter().enumerate() {
            grid.insert_bounds(x0, x1, z0, z1, i as u32, |c, id| c.walls.push(id));
        }
        for (i, obb) in obbs.iter().enumerate() {
            let (x0, x1, z0, z1) = obb.aabb_xz();
            grid.insert_bounds(x0, x1, z0, z1, i as u32, |c, id| c.wall_obbs.push(id));
        }
        for (i, cyl) in cyls.iter().enumerate() {
            grid.insert_bounds(
                cyl.center_xz.x - cyl.radius,
                cyl.center_xz.x + cyl.radius,
                cyl.center_xz.y - cyl.radius,
                cyl.center_xz.y + cyl.radius,
                i as u32,
                |c, id| c.wall_cyls.push(id),
            );
        }
        for (i, &(x0, x1, z0, z1)) in surfaces_xz.iter().enumerate() {
            grid.insert_bounds(x0, x1, z0, z1, i as u32, |c, id| c.surfaces.push(id));
        }
        for (i, wt) in walk_tris.iter().enumerate() {
            grid.insert_bounds(
                wt.min_x,
                wt.max_x,
                wt.min_z,
                wt.max_z,
                i as u32,
                |c, id| c.walk_tris.push(id),
            );
        }
        for (i, t) in terrains.iter().enumerate() {
            grid.insert_bounds(
                t.min_x(),
                t.max_x(),
                t.min_z(),
                t.max_z(),
                i as u32,
                |c, id| c.terrains.push(id),
            );
        }
        grid
    }

    fn insert_bounds<F: FnMut(&mut GridCell, u32)>(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        idx: u32,
        mut push: F,
    ) {
        let min_x = x0.min(x1) - Self::INFLATE;
        let max_x = x0.max(x1) + Self::INFLATE;
        let min_z = z0.min(z1) - Self::INFLATE;
        let max_z = z0.max(z1) + Self::INFLATE;
        let cx0 = (((min_x - self.origin_x) / self.cell_size).floor() as isize)
            .clamp(0, self.cols as isize - 1) as usize;
        let cx1 = (((max_x - self.origin_x) / self.cell_size).floor() as isize)
            .clamp(0, self.cols as isize - 1) as usize;
        let cz0 = (((min_z - self.origin_z) / self.cell_size).floor() as isize)
            .clamp(0, self.rows as isize - 1) as usize;
        let cz1 = (((max_z - self.origin_z) / self.cell_size).floor() as isize)
            .clamp(0, self.rows as isize - 1) as usize;
        if max_x < self.origin_x
            || min_x > self.origin_x + self.cols as f32 * self.cell_size
            || max_z < self.origin_z
            || min_z > self.origin_z + self.rows as f32 * self.cell_size
        {
            return;
        }
        for cz in cz0..=cz1 {
            let row_off = cz * self.cols;
            for cx in cx0..=cx1 {
                push(&mut self.cells[row_off + cx], idx);
            }
        }
    }

    /// Returns the single cell covering `(x, z)` when inside grid bounds, or `None` if outside.
    #[inline]
    pub fn cell_at(&self, x: f32, z: f32) -> Option<&GridCell> {
        let lx = (x - self.origin_x) / self.cell_size;
        let lz = (z - self.origin_z) / self.cell_size;
        if lx < 0.0 || lz < 0.0 || lx >= self.cols as f32 || lz >= self.rows as f32 {
            return None;
        }
        let cx = lx as usize;
        let cz = lz as usize;
        self.cells.get(cz * self.cols + cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::renderer3d::{MAT_DIRT_PATH, MAT_GRASS, MAT_STONE};

    #[test]
    fn terrain_patch_sample_matches_mesh_diagonal_and_carves_holes() {
        let mut tp = TerrainPatch::new_flat(
            10.0,
            20.0,
            2.0,
            6,
            6,
            0.0,
            ZoneId::WhisperingWoods,
            MAT_GRASS,
            Rgb::new(40, 80, 40),
        );
        // Sculpt undulating heights with fBm + asymmetrical slopes inside each cell
        tp.sculpt_with(|wx, wz, _| TerrainPatch::fbm2(wx, wz, 0.18, 3, 42) * 3.5 + (wx - 10.0) * 0.25);
        tp.flatten_rect(12.0, 14.0, 22.0, 24.0, 4.0, 0.0);
        tp.carve_hole_rect(18.0, 20.0, 28.0, 30.0);

        let tris = tp.build_mesh(3.0);
        assert!(tris.len() >= 70);

        // Verify flatten_rect exact height
        let (fy, _, _, _) = tp.sample(13.0, 23.0).expect("flattened patch center");
        assert!((fy - 4.0).abs() < 1e-4, "Flattened rect must match target_y, got {fy}");

        // Verify carved hole returns None and emits boundary skirt walls
        assert!(tp.sample(19.0, 29.0).is_none(), "Carved hole cell must not sample walkable");

        // Verify BOTH diagonal halves (v < u and v > u) match rendered triangle planes to < 1e-4m!
        for &(qx, qz) in &[(11.6, 20.4), (10.4, 21.6), (15.7, 24.3), (14.2, 27.8)] {
            let (sy, sn, _, _) = tp.sample(qx, qz).expect("valid sample");
            assert!(sn.y > 0.3, "Normal must point upward: {sn:?}");
            // Find covering upward surface triangle in tris
            let mut found = false;
            for tri in &tris {
                let n = (tri.v[1] - tri.v[0]).cross(tri.v[2] - tri.v[0]);
                if n.y <= 0.1 {
                    continue; // skirt wall
                }
                let wt = WalkTri::new(tri.v[0], tri.v[1], tri.v[2], ZoneId::WhisperingWoods, MAT_GRASS, false);
                if let Some((ty, _)) = wt.height_at(qx, qz) {
                    assert!(
                        (sy - ty).abs() < 1e-4,
                        "Sample ({sy:.5}) must match rendered tri plane ({ty:.5}) at ({qx}, {qz})!"
                    );
                    found = true;
                    break;
                }
            }
            assert!(found, "No surface triangle covered sample point ({qx}, {qz})");
        }
    }

    #[test]
    fn wall_obb_and_cylinder_pushout_and_raycast_are_accurate() {
        let obb = WallObb::new(Vec3::new(0.0, 2.0, 0.0), Vec3::new(3.0, 2.0, 0.5), 0.785398, false);
        let push = obb.pushout_circle(0.2, 0.0, 0.2, 0.5).expect("inside OBB pushes out");
        assert!(obb.pushout_circle(push.0, 0.0, push.1, 0.49).is_none(), "pushed point must be outside OBB");
        assert!(obb.raycast(Vec3::new(0.0, 1.0, -5.0), Vec3::Z, 10.0).is_some());

        let cyl = WallCylinder {
            center_xz: Vec2::new(10.0, 10.0),
            radius: 1.5,
            min_y: 0.0,
            max_y: 6.0,
            blocks_camera_only: false,
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
            blocks_while_wall_intact: None,
        };
        let cpush = cyl.pushout_circle(11.0, 0.0, 10.0, 0.5).expect("inside cylinder pushes out");
        assert!((cpush.0 - 12.0).abs() < 0.02);
        assert!(cyl.raycast(Vec3::new(10.0, 2.0, 4.0), Vec3::Z, 10.0).is_some());

        let grid = CollisionGrid::build(&[], &[obb], &[cyl], &[], &[], &[]);
        assert!(grid.cell_at(0.0, 0.0).unwrap().wall_obbs.contains(&0));
        assert!(grid.cell_at(10.0, 10.0).unwrap().wall_cyls.contains(&0));
        let _ = (MAT_DIRT_PATH, MAT_STONE);
    }
}

