use crate::engine::renderer3d::{Triangle3D, MAT_FOG_GATE, MAT_WATER, MAT_WEAPON_TRAIL};
use crate::engine::terminal::Rgb;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec3A};
use serde::{Deserialize, Serialize};

const T_MIN: f32 = 1e-4;
const MAX_BVH_DEPTH: usize = 58;
const TRAVERSAL_STACK_CAP: usize = 64;
const SAH_BINS: usize = 12;

/// Default mask bit for standard dynamic meshes (enemies, tombs, gates).
pub const RT_MASK_DYNAMIC_DEFAULT: u32 = 1 << 0;
/// Dedicated mask bit for the player's own 3D mesh so player-attached lights
/// (belt lantern, Pale Flame blade) never self-occlude inside the player's torso.
pub const RT_MASK_PLAYER_BODY: u32 = 1 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RtMode {
    Off,
    #[default]
    Hybrid,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RtQuality {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtConfig {
    pub mode: RtMode,
    pub quality: RtQuality,
    /// 0 = auto-detect via std::thread::available_parallelism()
    pub threads: usize,
}

impl Default for RtConfig {
    fn default() -> Self {
        Self {
            mode: RtMode::Hybrid,
            quality: RtQuality::Medium,
            threads: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RtStats {
    pub primary_rays: u64,
    pub shadow_rays: u64,
    pub reflection_rays: u64,
    pub ao_rays: u64,
    pub rt_ms: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct RtSourceTri {
    pub tri: Triangle3D,
    pub mask: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct RtHit {
    pub t: f32,
    pub pos: Vec3,
    pub normal: Vec3,
    pub color: Rgb,
    pub emissive: f32,
    pub material: u8,
    pub double_sided: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct BvhNode {
    pub aabb_min: [f32; 3],
    pub left_or_first: u32,
    pub aabb_max: [f32; 3],
    pub count: u32,
}

const _: () = assert!(std::mem::size_of::<BvhNode>() == 32);
const _: () = assert!(std::mem::align_of::<BvhNode>() == 4);

/// 64-byte GPU-aligned triangle matching the WGSL `GpuTri` storage layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct GpuTri {
    pub v0: [f32; 3],
    pub emissive: f32,
    pub e1: [f32; 3],
    pub color_packed: u32,
    pub e2: [f32; 3],
    pub flags: u32,
    pub normal: [f32; 3],
    pub mask: u32,
}

const _: () = assert!(std::mem::size_of::<GpuTri>() == 64);
const _: () = assert!(std::mem::align_of::<GpuTri>() == 4);

#[derive(Debug, Clone, Copy)]
struct RtTri {
    v0: Vec3,
    e1: Vec3,
    e2: Vec3,
    normal: Vec3,
    color: Rgb,
    emissive: f32,
    material: u8,
    double_sided: bool,
    mask: u32,
}

#[derive(Debug, Clone, Copy)]
struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    #[inline]
    fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    #[inline]
    fn grow_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    #[inline]
    fn grow_aabb(&mut self, min: Vec3, max: Vec3) {
        self.min = self.min.min(min);
        self.max = self.max.max(max);
    }

    #[inline]
    fn surface_area(self) -> f32 {
        let e = (self.max - self.min).max(Vec3::ZERO);
        2.0 * (e.x * e.y + e.y * e.z + e.z * e.x)
    }
}

pub struct RtScene {
    static_nodes: Vec<BvhNode>,
    static_tris: Vec<RtTri>,
    active_mask: u32,

    // Reusable per-frame dynamic BVH buffers (zero allocations after warmup)
    dyn_nodes: Vec<BvhNode>,
    dyn_tris: Vec<RtTri>,
    dyn_ordered: Vec<RtTri>,
    dyn_prims: Vec<DynPrim>,
}

impl RtScene {
    pub fn empty() -> Self {
        Self::build_static(&[])
    }

    pub fn build_static(tris: &[RtSourceTri]) -> Self {
        let mut raw_tris = Vec::with_capacity(tris.len());
        let mut centroids = Vec::with_capacity(tris.len());
        let mut mins = Vec::with_capacity(tris.len());
        let mut maxs = Vec::with_capacity(tris.len());
        let mut indices = Vec::with_capacity(tris.len());

        for src in tris {
            if let Some((rt_tri, c, bmin, bmax)) = convert_tri(&src.tri, src.mask) {
                let idx = raw_tris.len() as u32;
                raw_tris.push(rt_tri);
                centroids.push(c);
                mins.push(bmin);
                maxs.push(bmax);
                indices.push(idx);
            }
        }

        let mut static_nodes = Vec::new();
        let mut static_tris = Vec::with_capacity(raw_tris.len());

        if !raw_tris.is_empty() {
            static_nodes.reserve(raw_tris.len() * 2);
            static_nodes.push(BvhNode::default());
            build_static_sah(
                0,
                0,
                indices.len(),
                0,
                &raw_tris,
                &centroids,
                &mins,
                &maxs,
                &mut indices,
                &mut static_nodes,
                &mut static_tris,
            );
        }

        Self {
            static_nodes,
            static_tris,
            active_mask: u32::MAX,
            dyn_nodes: Vec::with_capacity(512),
            dyn_tris: Vec::with_capacity(512),
            dyn_ordered: Vec::with_capacity(512),
            dyn_prims: Vec::with_capacity(512),
        }
    }

    pub fn begin_dynamic(&mut self) {
        self.dyn_tris.clear();
        self.dyn_nodes.clear();
    }

    pub fn push_dynamic_triangles(
        &mut self,
        tris: &[Triangle3D],
        transform: Mat4,
        color_override: Option<Rgb>,
        emissive_boost: f32,
    ) {
        self.push_dynamic_triangles_masked(
            tris,
            transform,
            color_override,
            emissive_boost,
            RT_MASK_DYNAMIC_DEFAULT,
        );
    }

    pub fn push_dynamic_triangles_masked(
        &mut self,
        tris: &[Triangle3D],
        transform: Mat4,
        color_override: Option<Rgb>,
        emissive_boost: f32,
        mask: u32,
    ) {
        for tri in tris {
            let mut t = *tri;
            t.v[0] = transform.transform_point3(t.v[0]);
            t.v[1] = transform.transform_point3(t.v[1]);
            t.v[2] = transform.transform_point3(t.v[2]);
            if let Some(col) = color_override {
                t.color = col;
            }
            t.emissive = (t.emissive + emissive_boost).min(2.5);
            if let Some((rt_tri, _, _, _)) = convert_tri(&t, mask) {
                self.dyn_tris.push(rt_tri);
            }
        }
    }

    pub fn finalize_dynamic(&mut self) {
        self.dyn_nodes.clear();
        if self.dyn_tris.is_empty() {
            return;
        }

        self.dyn_prims.clear();
        self.dyn_ordered.clear();
        let n = self.dyn_tris.len();
        self.dyn_prims.reserve(n);
        self.dyn_ordered.reserve(n);

        let mut bounds = DynBounds::empty();
        let mut cent2 = DynBounds::empty();
        for (i, tri) in self.dyn_tris.iter().enumerate() {
            let v0 = Vec3A::from(tri.v0);
            let v1 = v0 + Vec3A::from(tri.e1);
            let v2 = v0 + Vec3A::from(tri.e2);
            let min = v0.min(v1).min(v2);
            let max = v0.max(v1).max(v2);
            bounds.grow(min, max);
            cent2.grow_point(min + max);
            self.dyn_prims.push(DynPrim {
                min,
                max,
                idx: i as u32,
            });
        }

        self.dyn_nodes.push(BvhNode::default());
        build_dynamic_midpoint(
            0,
            &mut self.dyn_prims,
            bounds,
            cent2,
            0,
            &self.dyn_tris,
            &mut self.dyn_nodes,
            &mut self.dyn_ordered,
        );

        std::mem::swap(&mut self.dyn_tris, &mut self.dyn_ordered);
    }

    #[inline]
    pub fn set_active_mask(&mut self, mask: u32) {
        self.active_mask = mask;
    }

    #[inline]
    pub fn active_mask(&self) -> u32 {
        self.active_mask
    }

    #[inline]
    pub fn static_nodes(&self) -> &[BvhNode] {
        &self.static_nodes
    }

    #[inline]
    pub fn dyn_nodes(&self) -> &[BvhNode] {
        &self.dyn_nodes
    }

    #[inline]
    pub fn static_tri_count(&self) -> usize {
        self.static_tris.len()
    }

    #[inline]
    pub fn dyn_tri_count(&self) -> usize {
        self.dyn_tris.len()
    }

    /// Converts static BVH-ordered triangles into 64-byte GPU storage structs (called once at init).
    pub fn build_static_gpu_tris(&self) -> Vec<GpuTri> {
        let mut out = Vec::with_capacity(self.static_tris.len());
        for t in &self.static_tris {
            out.push(rt_tri_to_gpu(t));
        }
        out
    }

    /// Converts per-frame dynamic BVH-ordered triangles into `out` without reallocating.
    pub fn write_dyn_gpu_tris(&self, out: &mut Vec<GpuTri>) {
        out.clear();
        out.reserve(self.dyn_tris.len());
        for t in &self.dyn_tris {
            out.push(rt_tri_to_gpu(t));
        }
    }

    pub fn any_hit(&self, origin: Vec3, dir: Vec3, max_t: f32) -> bool {
        self.any_hit_masked(origin, dir, max_t, 0)
    }

    /// Tests whether any shadow-casting triangle hits the ray, ignoring dynamic
    /// triangles whose mask bits overlap `ignore_dynamic_mask`.
    pub fn any_hit_masked(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_t: f32,
        ignore_dynamic_mask: u32,
    ) -> bool {
        if !max_t.is_finite() || max_t <= T_MIN || !origin.is_finite() || !dir.is_finite() {
            return false;
        }
        let len_sq = dir.length_squared();
        if !len_sq.is_finite() || len_sq < 1e-12 {
            return false;
        }
        let dir = dir / len_sq.sqrt();
        let inv_dir = safe_inv_dir(dir);

        if !self.static_nodes.is_empty()
            && any_hit_bvh(
                &self.static_nodes,
                &self.static_tris,
                self.active_mask,
                origin,
                dir,
                inv_dir,
                max_t,
            )
        {
            return true;
        }

        let dyn_mask = !ignore_dynamic_mask;
        if !self.dyn_nodes.is_empty()
            && dyn_mask != 0
            && any_hit_bvh(
                &self.dyn_nodes,
                &self.dyn_tris,
                dyn_mask,
                origin,
                dir,
                inv_dir,
                max_t,
            )
        {
            return true;
        }

        false
    }

    pub fn closest_hit(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<RtHit> {
        if !max_t.is_finite() || max_t <= T_MIN || !origin.is_finite() || !dir.is_finite() {
            return None;
        }
        let len_sq = dir.length_squared();
        if !len_sq.is_finite() || len_sq < 1e-12 {
            return None;
        }
        let dir = dir / len_sq.sqrt();
        let inv_dir = safe_inv_dir(dir);

        let mut best_t = max_t;
        let mut best_hit: Option<RtHit> = None;

        if !self.static_nodes.is_empty() {
            closest_hit_bvh(
                &self.static_nodes,
                &self.static_tris,
                self.active_mask,
                origin,
                dir,
                inv_dir,
                &mut best_t,
                &mut best_hit,
            );
        }

        if !self.dyn_nodes.is_empty() {
            closest_hit_bvh(
                &self.dyn_nodes,
                &self.dyn_tris,
                u32::MAX,
                origin,
                dir,
                inv_dir,
                &mut best_t,
                &mut best_hit,
            );
        }

        best_hit
    }
}

#[inline]
fn rt_tri_to_gpu(t: &RtTri) -> GpuTri {
    let color_packed =
        (t.color.r as u32) | ((t.color.g as u32) << 8) | ((t.color.b as u32) << 16);
    let flags = (t.material as u32) | ((t.double_sided as u32) << 8);
    GpuTri {
        v0: t.v0.to_array(),
        emissive: t.emissive,
        e1: t.e1.to_array(),
        color_packed,
        e2: t.e2.to_array(),
        flags,
        normal: t.normal.to_array(),
        mask: t.mask,
    }
}

#[inline]
fn convert_tri(tri: &Triangle3D, mask: u32) -> Option<(RtTri, Vec3, Vec3, Vec3)> {
    let v0 = tri.v[0];
    let v1 = tri.v[1];
    let v2 = tri.v[2];
    if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() {
        return None;
    }
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let n = e1.cross(e2);
    let len_sq = n.length_squared();
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return None;
    }
    let normal = n / len_sq.sqrt();
    let centroid = (v0 + v1 + v2) * (1.0 / 3.0);
    let bmin = v0.min(v1).min(v2);
    let bmax = v0.max(v1).max(v2);

    Some((
        RtTri {
            v0,
            e1,
            e2,
            normal,
            color: tri.color,
            emissive: if tri.emissive.is_finite() {
                tri.emissive
            } else {
                0.0
            },
            material: tri.material,
            double_sided: tri.double_sided,
            mask,
        },
        centroid,
        bmin,
        bmax,
    ))
}

#[derive(Clone, Copy)]
struct SahBin {
    bounds: Aabb,
    count: u32,
}

impl Default for SahBin {
    fn default() -> Self {
        Self {
            bounds: Aabb::empty(),
            count: 0,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_static_sah(
    node_idx: usize,
    start: usize,
    end: usize,
    depth: usize,
    raw_tris: &[RtTri],
    centroids: &[Vec3],
    mins: &[Vec3],
    maxs: &[Vec3],
    indices: &mut [u32],
    nodes: &mut Vec<BvhNode>,
    ordered: &mut Vec<RtTri>,
) {
    let mut node_bounds = Aabb::empty();
    let mut cent_bounds = Aabb::empty();
    for &idx in &indices[start..end] {
        let i = idx as usize;
        node_bounds.grow_aabb(mins[i], maxs[i]);
        cent_bounds.grow_point(centroids[i]);
    }

    let count = end - start;
    if count <= 2 || depth >= MAX_BVH_DEPTH {
        let first = ordered.len() as u32;
        for &idx in &indices[start..end] {
            ordered.push(raw_tris[idx as usize]);
        }
        nodes[node_idx] = BvhNode {
            aabb_min: node_bounds.min.into(),
            left_or_first: first,
            aabb_max: node_bounds.max.into(),
            count: count as u32,
        };
        return;
    }

    let extent = cent_bounds.max - cent_bounds.min;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };

    let mut mid_idx: Option<usize> = None;
    let axis_len = extent[axis];

    if axis_len > 1e-6 {
        let mut bins = [SahBin::default(); SAH_BINS];
        let scale = SAH_BINS as f32 / axis_len;
        let c_min = cent_bounds.min[axis];

        for &idx in &indices[start..end] {
            let i = idx as usize;
            let b = (((centroids[i][axis] - c_min) * scale) as usize).min(SAH_BINS - 1);
            bins[b].count += 1;
            bins[b].bounds.grow_aabb(mins[i], maxs[i]);
        }

        let mut left_areas = [0.0f32; SAH_BINS - 1];
        let mut left_counts = [0u32; SAH_BINS - 1];
        let mut left_acc = Aabb::empty();
        let mut left_c = 0u32;
        for i in 0..(SAH_BINS - 1) {
            left_c += bins[i].count;
            left_acc.grow_aabb(bins[i].bounds.min, bins[i].bounds.max);
            left_counts[i] = left_c;
            left_areas[i] = if left_c > 0 { left_acc.surface_area() } else { 0.0 };
        }

        let mut right_areas = [0.0f32; SAH_BINS - 1];
        let mut right_counts = [0u32; SAH_BINS - 1];
        let mut right_acc = Aabb::empty();
        let mut right_c = 0u32;
        for i in (1..SAH_BINS).rev() {
            right_c += bins[i].count;
            right_acc.grow_aabb(bins[i].bounds.min, bins[i].bounds.max);
            right_counts[i - 1] = right_c;
            right_areas[i - 1] = if right_c > 0 { right_acc.surface_area() } else { 0.0 };
        }

        let mut best_cost = f32::INFINITY;
        let mut best_bin = 0usize;
        for i in 0..(SAH_BINS - 1) {
            if left_counts[i] == 0 || right_counts[i] == 0 {
                continue;
            }
            let cost = (left_counts[i] as f32) * left_areas[i]
                + (right_counts[i] as f32) * right_areas[i];
            if cost < best_cost {
                best_cost = cost;
                best_bin = i;
            }
        }

        let parent_area = node_bounds.surface_area().max(1e-8);
        let leaf_cost = count as f32 * parent_area;
        if best_cost.is_finite() && (best_cost < leaf_cost || count > 4) {
            let split_val = c_min + ((best_bin + 1) as f32 / SAH_BINS as f32) * axis_len;
            let p = partition_indices(&mut indices[start..end], |idx| {
                centroids[idx as usize][axis] < split_val
            });
            if p > 0 && p < count {
                mid_idx = Some(start + p);
            }
        }
    }

    let mid = match mid_idx {
        Some(m) => m,
        None => {
            if count <= 4 && axis_len <= 1e-6 {
                let first = ordered.len() as u32;
                for &idx in &indices[start..end] {
                    ordered.push(raw_tris[idx as usize]);
                }
                nodes[node_idx] = BvhNode {
                    aabb_min: node_bounds.min.into(),
                    left_or_first: first,
                    aabb_max: node_bounds.max.into(),
                    count: count as u32,
                };
                return;
            }
            start + count / 2
        }
    };

    let left_child = nodes.len();
    nodes.push(BvhNode::default());
    nodes.push(BvhNode::default());

    nodes[node_idx] = BvhNode {
        aabb_min: node_bounds.min.into(),
        left_or_first: left_child as u32,
        aabb_max: node_bounds.max.into(),
        count: 0,
    };

    build_static_sah(
        left_child,
        start,
        mid,
        depth + 1,
        raw_tris,
        centroids,
        mins,
        maxs,
        indices,
        nodes,
        ordered,
    );
    build_static_sah(
        left_child + 1,
        mid,
        end,
        depth + 1,
        raw_tris,
        centroids,
        mins,
        maxs,
        indices,
        nodes,
        ordered,
    );
}

/// Per-triangle build record for the per-frame dynamic BVH: SIMD-friendly bounds plus the
/// index of the source triangle. Primitives are partitioned in place (no index indirection).
#[derive(Clone, Copy)]
struct DynPrim {
    min: Vec3A,
    max: Vec3A,
    idx: u32,
}

#[derive(Clone, Copy)]
struct DynBounds {
    min: Vec3A,
    max: Vec3A,
}

impl DynBounds {
    #[inline]
    fn empty() -> Self {
        Self {
            min: Vec3A::splat(f32::INFINITY),
            max: Vec3A::splat(f32::NEG_INFINITY),
        }
    }

    #[inline]
    fn grow(&mut self, min: Vec3A, max: Vec3A) {
        self.min = self.min.min(min);
        self.max = self.max.max(max);
    }

    #[inline]
    fn grow_point(&mut self, p: Vec3A) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }
}

/// Spatial-midpoint BVH build for the per-frame dynamic geometry (enemies, player, FX).
///
/// One pass per level: the partition that splits a node also accumulates both children's
/// node bounds and (doubled) centroid bounds, so children never re-scan their primitives.
/// `cent2` holds bounds of `min + max` (= 2 x AABB centroid) to skip a multiply per prim.
#[allow(clippy::too_many_arguments)]
fn build_dynamic_midpoint(
    node_idx: usize,
    prims: &mut [DynPrim],
    bounds: DynBounds,
    cent2: DynBounds,
    depth: usize,
    raw_tris: &[RtTri],
    nodes: &mut Vec<BvhNode>,
    ordered: &mut Vec<RtTri>,
) {
    let count = prims.len();
    if count <= 4 || depth >= MAX_BVH_DEPTH {
        let first = ordered.len() as u32;
        for p in prims.iter() {
            ordered.push(raw_tris[p.idx as usize]);
        }
        nodes[node_idx] = BvhNode {
            aabb_min: bounds.min.to_array(),
            left_or_first: first,
            aabb_max: bounds.max.to_array(),
            count: count as u32,
        };
        return;
    }

    let extent = cent2.max - cent2.min;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };

    let mut lb = DynBounds::empty();
    let mut lc = DynBounds::empty();
    let mut rb = DynBounds::empty();
    let mut rc = DynBounds::empty();
    let mut mid = 0usize;
    if extent[axis] > 2e-6 {
        let split = 0.5 * (cent2.min[axis] + cent2.max[axis]);
        let mut j = count;
        while mid < j {
            let p = prims[mid];
            let c = p.min + p.max;
            if c[axis] < split {
                lb.grow(p.min, p.max);
                lc.grow_point(c);
                mid += 1;
            } else {
                rb.grow(p.min, p.max);
                rc.grow_point(c);
                j -= 1;
                prims.swap(mid, j);
            }
        }
    }
    if mid == 0 || mid == count {
        // Degenerate (all centroids coincide on the axis): split the range in half.
        mid = count / 2;
        lb = DynBounds::empty();
        lc = DynBounds::empty();
        rb = DynBounds::empty();
        rc = DynBounds::empty();
        for p in &prims[..mid] {
            lb.grow(p.min, p.max);
            lc.grow_point(p.min + p.max);
        }
        for p in &prims[mid..] {
            rb.grow(p.min, p.max);
            rc.grow_point(p.min + p.max);
        }
    }

    let left_child = nodes.len();
    nodes.push(BvhNode::default());
    nodes.push(BvhNode::default());
    nodes[node_idx] = BvhNode {
        aabb_min: bounds.min.to_array(),
        left_or_first: left_child as u32,
        aabb_max: bounds.max.to_array(),
        count: 0,
    };

    let (left, right) = prims.split_at_mut(mid);
    build_dynamic_midpoint(left_child, left, lb, lc, depth + 1, raw_tris, nodes, ordered);
    build_dynamic_midpoint(left_child + 1, right, rb, rc, depth + 1, raw_tris, nodes, ordered);
}

#[inline]
fn partition_indices<F>(slice: &mut [u32], mut pred: F) -> usize
where
    F: FnMut(u32) -> bool,
{
    let mut i = 0usize;
    let mut j = slice.len();
    while i < j {
        if pred(slice[i]) {
            i += 1;
        } else {
            j -= 1;
            slice.swap(i, j);
        }
    }
    i
}

#[inline]
fn safe_inv_dir(dir: Vec3) -> Vec3 {
    Vec3::new(
        if dir.x.abs() >= 1e-20 {
            1.0 / dir.x
        } else {
            f32::copysign(1e20, dir.x)
        },
        if dir.y.abs() >= 1e-20 {
            1.0 / dir.y
        } else {
            f32::copysign(1e20, dir.y)
        },
        if dir.z.abs() >= 1e-20 {
            1.0 / dir.z
        } else {
            f32::copysign(1e20, dir.z)
        },
    )
}

#[inline]
fn intersect_aabb(origin: Vec3, inv_dir: Vec3, min: [f32; 3], max: [f32; 3], t_max: f32) -> f32 {
    let tx1 = (min[0] - origin.x) * inv_dir.x;
    let tx2 = (max[0] - origin.x) * inv_dir.x;
    let mut tmin = tx1.min(tx2);
    let mut tmax = tx1.max(tx2);

    let ty1 = (min[1] - origin.y) * inv_dir.y;
    let ty2 = (max[1] - origin.y) * inv_dir.y;
    tmin = tmin.max(ty1.min(ty2));
    tmax = tmax.min(ty1.max(ty2));

    let tz1 = (min[2] - origin.z) * inv_dir.z;
    let tz2 = (max[2] - origin.z) * inv_dir.z;
    tmin = tmin.max(tz1.min(tz2));
    tmax = tmax.min(tz1.max(tz2));

    if tmax >= tmin.max(0.0) && tmin < t_max {
        tmin.max(0.0)
    } else {
        f32::INFINITY
    }
}

fn any_hit_bvh(
    nodes: &[BvhNode],
    tris: &[RtTri],
    active_mask: u32,
    origin: Vec3,
    dir: Vec3,
    inv_dir: Vec3,
    max_t: f32,
) -> bool {
    let root = &nodes[0];
    if !intersect_aabb(origin, inv_dir, root.aabb_min, root.aabb_max, max_t).is_finite() {
        return false;
    }

    let mut stack = [0u32; TRAVERSAL_STACK_CAP];
    let mut sp = 1usize;

    while sp > 0 {
        sp -= 1;
        let node = &nodes[stack[sp] as usize];
        if node.count > 0 {
            let start = node.left_or_first as usize;
            let end = start + node.count as usize;
            for tri in &tris[start..end] {
                if (tri.mask & active_mask) == 0 {
                    continue;
                }
                if tri.material == MAT_FOG_GATE
                    || tri.material == MAT_WEAPON_TRAIL
                    || tri.material == MAT_WATER
                {
                    continue;
                }
                if ray_tri_any(origin, dir, tri, max_t) {
                    return true;
                }
            }
        } else {
            let left = node.left_or_first;
            let right = left + 1;
            let ln = &nodes[left as usize];
            let rn = &nodes[right as usize];
            if intersect_aabb(origin, inv_dir, ln.aabb_min, ln.aabb_max, max_t).is_finite()
                && sp < TRAVERSAL_STACK_CAP
            {
                stack[sp] = left;
                sp += 1;
            }
            if intersect_aabb(origin, inv_dir, rn.aabb_min, rn.aabb_max, max_t).is_finite()
                && sp < TRAVERSAL_STACK_CAP
            {
                stack[sp] = right;
                sp += 1;
            }
        }
    }

    false
}

#[allow(clippy::too_many_arguments)]
fn closest_hit_bvh(
    nodes: &[BvhNode],
    tris: &[RtTri],
    active_mask: u32,
    origin: Vec3,
    dir: Vec3,
    inv_dir: Vec3,
    best_t: &mut f32,
    best_hit: &mut Option<RtHit>,
) {
    let root = &nodes[0];
    let root_t = intersect_aabb(origin, inv_dir, root.aabb_min, root.aabb_max, *best_t);
    if !root_t.is_finite() {
        return;
    }

    let mut stack = [(0u32, 0.0f32); TRAVERSAL_STACK_CAP];
    stack[0] = (0, root_t);
    let mut sp = 1usize;

    while sp > 0 {
        sp -= 1;
        let (node_idx, box_t) = stack[sp];
        if box_t >= *best_t {
            continue;
        }
        let node = &nodes[node_idx as usize];
        if node.count > 0 {
            let start = node.left_or_first as usize;
            let end = start + node.count as usize;
            for tri in &tris[start..end] {
                if (tri.mask & active_mask) == 0 {
                    continue;
                }
                if let Some((t, normal)) = ray_tri_closest(origin, dir, tri, *best_t) {
                    *best_t = t;
                    *best_hit = Some(RtHit {
                        t,
                        pos: origin + dir * t,
                        normal,
                        color: tri.color,
                        emissive: tri.emissive,
                        material: tri.material,
                        double_sided: tri.double_sided,
                    });
                }
            }
        } else {
            let left = node.left_or_first;
            let right = left + 1;
            let ln = &nodes[left as usize];
            let rn = &nodes[right as usize];
            let tl = intersect_aabb(origin, inv_dir, ln.aabb_min, ln.aabb_max, *best_t);
            let tr = intersect_aabb(origin, inv_dir, rn.aabb_min, rn.aabb_max, *best_t);

            match (tl.is_finite(), tr.is_finite()) {
                (true, true) => {
                    // Push farther child first so nearer child is popped first
                    if tl < tr {
                        if sp < TRAVERSAL_STACK_CAP {
                            stack[sp] = (right, tr);
                            sp += 1;
                        }
                        if sp < TRAVERSAL_STACK_CAP {
                            stack[sp] = (left, tl);
                            sp += 1;
                        }
                    } else {
                        if sp < TRAVERSAL_STACK_CAP {
                            stack[sp] = (left, tl);
                            sp += 1;
                        }
                        if sp < TRAVERSAL_STACK_CAP {
                            stack[sp] = (right, tr);
                            sp += 1;
                        }
                    }
                }
                (true, false) => {
                    if sp < TRAVERSAL_STACK_CAP {
                        stack[sp] = (left, tl);
                        sp += 1;
                    }
                }
                (false, true) => {
                    if sp < TRAVERSAL_STACK_CAP {
                        stack[sp] = (right, tr);
                        sp += 1;
                    }
                }
                (false, false) => {}
            }
        }
    }
}

#[inline]
fn ray_tri_any(origin: Vec3, dir: Vec3, tri: &RtTri, max_t: f32) -> bool {
    let pvec = dir.cross(tri.e2);
    let det = tri.e1.dot(pvec);
    if det.abs() < 1e-7 {
        return false;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - tri.v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let qvec = tvec.cross(tri.e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = tri.e2.dot(qvec) * inv_det;
    t > T_MIN && t < max_t
}

#[inline]
fn ray_tri_closest(origin: Vec3, dir: Vec3, tri: &RtTri, best_t: f32) -> Option<(f32, Vec3)> {
    let pvec = dir.cross(tri.e2);
    let det = tri.e1.dot(pvec);
    if tri.double_sided {
        if det.abs() < 1e-7 {
            return None;
        }
    } else if det <= 1e-7 {
        return None;
    }

    let inv_det = 1.0 / det;
    let tvec = origin - tri.v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(tri.e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = tri.e2.dot(qvec) * inv_det;
    if t <= T_MIN || t >= best_t {
        return None;
    }

    let normal = if det < 0.0 { -tri.normal } else { tri.normal };
    Some((t, normal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::renderer3d::{MAT_METAL, MAT_STONE};

    fn make_quad_tris(
        center: Vec3,
        half: f32,
        color: Rgb,
        material: u8,
        double_sided: bool,
    ) -> [Triangle3D; 2] {
        let v0 = Vec3::new(center.x - half, center.y - half, center.z);
        let v1 = Vec3::new(center.x + half, center.y - half, center.z);
        let v2 = Vec3::new(center.x + half, center.y + half, center.z);
        let v3 = Vec3::new(center.x - half, center.y + half, center.z);
        [
            Triangle3D {
                v: [v0, v1, v2],
                color,
                emissive: 0.0,
                material,
                double_sided,
            },
            Triangle3D {
                v: [v0, v2, v3],
                color,
                emissive: 0.0,
                material,
                double_sided,
            },
        ]
    }

    #[test]
    fn bvh_node_layout_is_32_bytes() {
        assert_eq!(std::mem::size_of::<BvhNode>(), 32);
        assert_eq!(std::mem::align_of::<BvhNode>(), 4);
    }

    #[test]
    fn empty_scene_returns_none_and_false() {
        let scene = RtScene::empty();
        assert!(scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 100.0).is_none());
        assert!(!scene.any_hit(Vec3::ZERO, Vec3::NEG_Z, 100.0));
    }

    #[test]
    fn slab_zero_dir_components_hit_and_miss() {
        let quad = make_quad_tris(Vec3::new(0.0, 0.0, -5.0), 1.0, Rgb::STONE, MAT_STONE, false);
        let src = [
            RtSourceTri { tri: quad[0], mask: 1 },
            RtSourceTri { tri: quad[1], mask: 1 },
        ];
        let scene = RtScene::build_static(&src);

        // Axis-aligned ray with zero X and Y components hits centered quad
        let hit = scene.closest_hit(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), 20.0);
        assert!(hit.is_some());
        assert!((hit.unwrap().t - 5.0).abs() < 1e-4);

        // Ray sitting directly on AABB edge (y = -1.0) with zero X/Y dir does not produce NaN
        let edge_hit = scene.closest_hit(Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 0.0, -1.0), 20.0);
        if let Some(h) = edge_hit {
            assert!(h.t.is_finite());
        }

        // Offset ray misses cleanly
        let miss = scene.closest_hit(Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), 20.0);
        assert!(miss.is_none());
    }

    #[test]
    fn closest_hit_picks_nearer_and_handles_backface_culling() {
        let far = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -8.0),
            Vec3::new(2.0, -2.0, -8.0),
            Vec3::new(0.0, 2.0, -8.0),
            Rgb::STONE,
            MAT_STONE,
        );
        let near = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -3.0),
            Vec3::new(2.0, -2.0, -3.0),
            Vec3::new(0.0, 2.0, -3.0),
            Rgb::GOLD,
            MAT_METAL,
        );
        // Backface facing away from -Z ray (clockwise from +Z side)
        let back_only = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -1.5),
            Vec3::new(0.0, 2.0, -1.5),
            Vec3::new(2.0, -2.0, -1.5),
            Rgb::BLOOD,
            MAT_STONE,
        );
        // Double-sided reversed winding at z = -2.0 (Wait: let's test separately too)
        let ds_back = Triangle3D {
            v: [
                Vec3::new(5.0 - 1.0, -1.0, -2.0),
                Vec3::new(5.0, 1.0, -2.0),
                Vec3::new(5.0 + 1.0, -1.0, -2.0),
            ],
            color: Rgb::EMBER,
            emissive: 0.5,
            material: MAT_STONE,
            double_sided: true,
        };

        let src = [
            RtSourceTri { tri: far, mask: 1 },
            RtSourceTri { tri: near, mask: 1 },
            RtSourceTri { tri: back_only, mask: 1 },
            RtSourceTri { tri: ds_back, mask: 1 },
        ];
        let scene = RtScene::build_static(&src);

        let hit = scene
            .closest_hit(Vec3::ZERO, Vec3::NEG_Z, 50.0)
            .expect("should hit near triangle and cull single-sided backface");
        assert_eq!(hit.color, Rgb::GOLD);
        assert!((hit.t - 3.0).abs() < 1e-4);

        let ds_hit = scene
            .closest_hit(Vec3::new(5.0, 0.0, 0.0), Vec3::NEG_Z, 50.0)
            .expect("double_sided should hit from behind");
        assert_eq!(ds_hit.color, Rgb::EMBER);
        assert!(ds_hit.normal.dot(Vec3::NEG_Z) < 0.0);
    }

    #[test]
    fn any_hit_excludes_fog_gate_and_weapon_trail() {
        let fog = Triangle3D {
            v: [
                Vec3::new(-2.0, -2.0, -2.0),
                Vec3::new(2.0, -2.0, -2.0),
                Vec3::new(0.0, 2.0, -2.0),
            ],
            color: Rgb::PALE_FLAME,
            emissive: 0.4,
            material: MAT_FOG_GATE,
            double_sided: true,
        };
        let trail = Triangle3D {
            v: [
                Vec3::new(-2.0, -2.0, -3.0),
                Vec3::new(2.0, -2.0, -3.0),
                Vec3::new(0.0, 2.0, -3.0),
            ],
            color: Rgb::WHITE,
            emissive: 0.8,
            material: MAT_WEAPON_TRAIL,
            double_sided: true,
        };
        let wall = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -5.0),
            Vec3::new(2.0, -2.0, -5.0),
            Vec3::new(0.0, 2.0, -5.0),
            Rgb::STONE,
            MAT_STONE,
        );

        let scene = RtScene::build_static(&[
            RtSourceTri { tri: fog, mask: 1 },
            RtSourceTri { tri: trail, mask: 1 },
            RtSourceTri { tri: wall, mask: 1 },
        ]);

        // closest_hit still returns the fog gate at t = 2
        let ch = scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 10.0).unwrap();
        assert_eq!(ch.material, MAT_FOG_GATE);
        assert!((ch.t - 2.0).abs() < 1e-4);

        // any_hit skips fog gate (t=2) and weapon trail (t=3)
        assert!(!scene.any_hit(Vec3::ZERO, Vec3::NEG_Z, 4.0));
        // any_hit hits stone wall at t = 5 when max_t = 10
        assert!(scene.any_hit(Vec3::ZERO, Vec3::NEG_Z, 10.0));
    }

    #[test]
    fn set_active_mask_toggles_static_geometry_without_rebuild() {
        let door = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -3.0),
            Vec3::new(2.0, -2.0, -3.0),
            Vec3::new(0.0, 2.0, -3.0),
            Rgb::RUST,
            MAT_METAL,
        );
        let back_wall = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -7.0),
            Vec3::new(2.0, -2.0, -7.0),
            Vec3::new(0.0, 2.0, -7.0),
            Rgb::STONE,
            MAT_STONE,
        );

        let mut scene = RtScene::build_static(&[
            RtSourceTri {
                tri: door,
                mask: 1 << 1,
            },
            RtSourceTri {
                tri: back_wall,
                mask: 1 << 0,
            },
        ]);

        assert_eq!(
            scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).unwrap().color,
            Rgb::RUST
        );

        scene.set_active_mask(1 << 0);
        assert_eq!(
            scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).unwrap().color,
            Rgb::STONE
        );

        scene.set_active_mask((1 << 0) | (1 << 1));
        assert_eq!(
            scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).unwrap().color,
            Rgb::RUST
        );
    }

    #[test]
    fn dynamic_triangles_transform_and_clear_cleanly() {
        let mut scene = RtScene::empty();
        let local_tri = Triangle3D::new(
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Rgb::STONE,
            MAT_STONE,
        );

        scene.begin_dynamic();
        scene.push_dynamic_triangles(
            &[local_tri],
            Mat4::from_translation(Vec3::new(0.0, 0.0, -4.0)),
            Some(Rgb::FLASH_WHITE),
            1.2,
        );
        scene.finalize_dynamic();

        let hit = scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).unwrap();
        assert!((hit.t - 4.0).abs() < 1e-4);
        assert_eq!(hit.color, Rgb::FLASH_WHITE);
        assert!((hit.emissive - 1.2).abs() < 1e-4);

        scene.begin_dynamic();
        scene.finalize_dynamic();
        assert!(scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).is_none());
    }

    #[test]
    fn begin_dynamic_without_finalize_does_not_panic_and_falls_back_to_static() {
        let dyn_tri = Triangle3D::new(
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Rgb::FLASH_WHITE,
            MAT_STONE,
        );

        // 1. Empty static scene: begin_dynamic -> push -> finalize -> begin_dynamic (no finalize)
        let mut empty_scene = RtScene::empty();
        empty_scene.begin_dynamic();
        empty_scene.push_dynamic_triangles(
            &[dyn_tri],
            Mat4::from_translation(Vec3::new(0.0, 0.0, -4.0)),
            None,
            0.0,
        );
        empty_scene.finalize_dynamic();
        assert!(empty_scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).is_some());
        assert!(empty_scene.any_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0));

        empty_scene.begin_dynamic();
        assert!(empty_scene.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).is_none());
        assert!(!empty_scene.any_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0));

        // 2. Scene with static wall at z = -8: begin_dynamic (no finalize) returns only static geometry
        let static_wall = Triangle3D::new(
            Vec3::new(-2.0, -2.0, -8.0),
            Vec3::new(2.0, -2.0, -8.0),
            Vec3::new(0.0, 2.0, -8.0),
            Rgb::STONE,
            MAT_STONE,
        );
        let mut scene_with_static = RtScene::build_static(&[RtSourceTri {
            tri: static_wall,
            mask: 1,
        }]);
        scene_with_static.begin_dynamic();
        scene_with_static.push_dynamic_triangles(
            &[dyn_tri],
            Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0)),
            Some(Rgb::GOLD),
            0.0,
        );
        scene_with_static.finalize_dynamic();
        let hit_dyn = scene_with_static.closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0).unwrap();
        assert!((hit_dyn.t - 3.0).abs() < 1e-4);

        scene_with_static.begin_dynamic();
        let hit_static = scene_with_static
            .closest_hit(Vec3::ZERO, Vec3::NEG_Z, 20.0)
            .expect("static geometry should still be hit");
        assert!((hit_static.t - 8.0).abs() < 1e-4);
        assert_eq!(hit_static.color, Rgb::STONE);
        assert!(!scene_with_static.any_hit(Vec3::ZERO, Vec3::NEG_Z, 5.0));
        assert!(scene_with_static.any_hit(Vec3::ZERO, Vec3::NEG_Z, 10.0));
    }

    #[test]
    fn rt_mode_and_quality_serde_roundtrip() {
        let cfg = RtConfig {
            mode: RtMode::Full,
            quality: RtQuality::High,
            threads: 4,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: RtConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, back);
    }
}
