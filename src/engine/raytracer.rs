use crate::engine::renderer3d::{Triangle3D, MAT_FOG_GATE, MAT_WATER, MAT_WEAPON_TRAIL};
use crate::engine::terminal::Rgb;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec3A};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const T_MIN: f32 = 1e-4;
/// Deepest split level of a BLAS (its root is level 0, so a BLAS spans at most
/// `MAX_BVH_DEPTH + 1` levels). Kept low so the composed world tree (a median top level over
/// up to [`MAX_TOP_TILES`] tile roots, then each tile BLAS) never exceeds [`GPU_STACK_DEPTH`]
/// levels: the GPU traversal stacks are that small to keep shader occupancy high.
const MAX_BVH_DEPTH: usize = 19;
/// Levels a BLAS spans at most (root included).
pub const MAX_BLAS_LEVELS: u32 = MAX_BVH_DEPTH as u32 + 1;
/// Traversal stack entries of the GPU kernels (`array<u32, 32>` in WGSL).
pub const GPU_STACK_DEPTH: u32 = 32;
/// Resident tiles the 32-entry GPU stack covers (top level of depth 12).
pub const MAX_TOP_TILES: usize = 1 << 12;
const TRAVERSAL_STACK_CAP: usize = 64;
const SAH_BINS: usize = 12;

/// Default mask bit for standard dynamic meshes (enemies, tombs, gates).
pub const RT_MASK_DYNAMIC_DEFAULT: u64 = 1 << 0;
/// Dedicated mask bit for the player's own 3D mesh so player-attached lights
/// (belt lantern, Pale Flame blade) never self-occlude inside the player's torso.
/// Uses bit 54 (fits inside 55-bit GPU mask: 32 bits in `mask` + 23 bits in `flags >> 9`).
pub const RT_MASK_PLAYER_BODY: u64 = 1 << 54;
/// All 55 valid GPU-representable mask bits.
pub const RT_MASK_ALL: u64 = (1u64 << 55) - 1;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u32)]
pub enum AsciiStyle {
    #[default]
    Classic = 0,
    InkCrosshatch = 1,
    ChunkyRetro = 2,
    PhosphorNoir = 3,
    MatrixGreen = 4,
    ParchmentScroll = 5,
    BloodMoon = 6,
    BlueprintDraft = 7,
    ThermalVision = 8,
    CyberNeon = 9,
    GameBoyPocket = 10,
    ChalkCharcoal = 11,
    StainedGlass = 12,
    MicroHalftone = 13,
}

impl AsciiStyle {
    pub const ALL: [Self; 14] = [
        Self::Classic,
        Self::InkCrosshatch,
        Self::ChunkyRetro,
        Self::PhosphorNoir,
        Self::MatrixGreen,
        Self::ParchmentScroll,
        Self::BloodMoon,
        Self::BlueprintDraft,
        Self::ThermalVision,
        Self::CyberNeon,
        Self::GameBoyPocket,
        Self::ChalkCharcoal,
        Self::StainedGlass,
        Self::MicroHalftone,
    ];

    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic Detailed (67-Char)",
            Self::InkCrosshatch => "Ink Crosshatch (Woodcut)",
            Self::ChunkyRetro => "Chunky Retro (Dithered Fill)",
            Self::PhosphorNoir => "Phosphor Noir (Amber CRT)",
            Self::MatrixGreen => "Matrix Terminal (Green CRT)",
            Self::ParchmentScroll => "Illuminated Parchment (Light)",
            Self::BloodMoon => "Blood Moon (Crimson Gothic)",
            Self::BlueprintDraft => "Architect Blueprint (Cyan)",
            Self::ThermalVision => "Thermal Predator (Infrared)",
            Self::CyberNeon => "Synthwave Neon (Magenta/Cyan)",
            Self::GameBoyPocket => "Handheld DMG (4-Shade Olive)",
            Self::ChalkCharcoal => "Charcoal Sketch (Slate Chalk)",
            Self::StainedGlass => "Stained Glass (Jewel Mosaic)",
            Self::MicroHalftone => "Ultra-Sharp Halftone (Hi-Res)",
        }
    }

    #[inline]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Classic => "Fine 67-character luminance ramp with subtle edges & tinted shadows.",
            Self::InkCrosshatch => "High-contrast dark fantasy woodcut ink with bold crosshatch & crisp outlines.",
            Self::ChunkyRetro => "Bold 10-step Bayer-dithered glyphs with rich volumetric cell backgrounds.",
            Self::PhosphorNoir => "Glowing amber CRT terminal with scanlines + fire/magic color accents.",
            Self::MatrixGreen => "Glowing emerald green phosphor terminal with digital code glyphs & scanlines.",
            Self::ParchmentScroll => "Warm aged parchment light-mode with dark sepia ink & crimson/gold illumination.",
            Self::BloodMoon => "Pitch-black gothic contrast with bone-silver stone & crimson fire/blood.",
            Self::BlueprintDraft => "Prussian-blue architectural blueprint with crisp white/cyan wireframe edges.",
            Self::ThermalVision => "Infrared heat-map palette from deep indigo shadows to blazing yellow-white fire.",
            Self::CyberNeon => "Synthwave dark violet shadows, electric cyan rims & hot-magenta highlights.",
            Self::GameBoyPocket => "Authentic 4-shade Bayer-dithered olive-green handheld pocket LCD palette.",
            Self::ChalkCharcoal => "Soft charcoal slate paper with chalk-white highlights & warm ochre torches.",
            Self::StainedGlass => "Hyper-saturated jewel-tone mosaic fills framed by bold cathedral lead lines.",
            Self::MicroHalftone => "High-contrast micro-sharpened shading tuned for high Resolution Slider detail.",
        }
    }
}

/// Resolution slider presets controlling ASCII cell pixel size (`cell_w x cell_h`) in the native GPU window.
/// Higher levels shrink cell size to pack up to 4x more ASCII cells on screen for ultra-crisp 3D detail!
pub const RESOLUTION_PRESETS: [(u32, u32, &str); 7] = [
    (12, 24, "50% Retro"),
    (10, 20, "75% Chunky"),
    (8, 16, "100% Standard"),
    (7, 14, "115% Sharp"),
    (6, 12, "135% High Detail"),
    (5, 10, "160% Ultra Detail"),
    (4, 8, "200% Hyper Micro"),
];

pub const DEFAULT_RESOLUTION_LEVEL: u8 = 2;

#[inline]
pub fn resolution_cell_px(level: u8) -> (u32, u32) {
    let idx = (level as usize).min(RESOLUTION_PRESETS.len() - 1);
    (RESOLUTION_PRESETS[idx].0, RESOLUTION_PRESETS[idx].1)
}

#[inline]
pub fn resolution_label(level: u8) -> &'static str {
    let idx = (level as usize).min(RESOLUTION_PRESETS.len() - 1);
    RESOLUTION_PRESETS[idx].2
}

/// HUD / menu text size presets (`cell_w x cell_h` pixels per UI character) in the native GPU
/// window. Independent of [`RESOLUTION_PRESETS`], which only sets the 3D scene's cell size.
pub const UI_SCALE_PRESETS: [(u32, u32, &str); 7] = [
    (6, 12, "75%"),
    (7, 14, "88%"),
    (8, 16, "100%"),
    (10, 20, "125%"),
    (12, 24, "150%"),
    (14, 28, "175%"),
    (16, 32, "200%"),
];

pub const DEFAULT_UI_SCALE_LEVEL: u8 = 2;

#[inline]
pub fn ui_scale_cell_px(level: u8) -> (u32, u32) {
    let idx = (level as usize).min(UI_SCALE_PRESETS.len() - 1);
    (UI_SCALE_PRESETS[idx].0, UI_SCALE_PRESETS[idx].1)
}

#[inline]
pub fn ui_scale_label(level: u8) -> &'static str {
    let idx = (level as usize).min(UI_SCALE_PRESETS.len() - 1);
    UI_SCALE_PRESETS[idx].2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtConfig {
    pub mode: RtMode,
    pub quality: RtQuality,
    /// 0 = auto-detect via std::thread::available_parallelism()
    pub threads: usize,
    #[serde(default)]
    pub ascii_style: AsciiStyle,
}

impl Default for RtConfig {
    fn default() -> Self {
        Self {
            mode: RtMode::Hybrid,
            quality: RtQuality::Medium,
            threads: 0,
            ascii_style: AsciiStyle::Classic,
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
    pub mask: u64,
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
    mask: u64,
}

impl RtTri {
    const EMPTY: RtTri = RtTri {
        v0: Vec3::ZERO,
        e1: Vec3::ZERO,
        e2: Vec3::ZERO,
        normal: Vec3::Y,
        color: Rgb { r: 0, g: 0, b: 0 },
        emissive: 0.0,
        material: 0,
        double_sided: false,
        mask: 0,
    };
}

/// Median-split binary tree over tile root nodes. Leaves are copies of the (already
/// relocated) tile roots, so traversal continues seamlessly into each tile's BLAS.
fn build_top_level(nodes: &mut [BvhNode], next: &mut u32, idx: u32, items: &mut [BvhNode]) {
    if items.len() == 1 {
        nodes[idx as usize] = items[0];
        return;
    }
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let mut cmin = Vec3::splat(f32::INFINITY);
    let mut cmax = Vec3::splat(f32::NEG_INFINITY);
    for it in items.iter() {
        let lo = Vec3::from(it.aabb_min);
        let hi = Vec3::from(it.aabb_max);
        bmin = bmin.min(lo);
        bmax = bmax.max(hi);
        let c = (lo + hi) * 0.5;
        cmin = cmin.min(c);
        cmax = cmax.max(c);
    }
    let ext = cmax - cmin;
    let axis = if ext.x >= ext.y && ext.x >= ext.z {
        0
    } else if ext.y >= ext.z {
        1
    } else {
        2
    };
    let mid = items.len() / 2;
    items.select_nth_unstable_by(mid, |a, b| {
        let ca = a.aabb_min[axis] + a.aabb_max[axis];
        let cb = b.aabb_min[axis] + b.aabb_max[axis];
        ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
    });
    let left = *next;
    *next += 2;
    nodes[idx as usize] = BvhNode {
        aabb_min: bmin.into(),
        left_or_first: left,
        aabb_max: bmax.into(),
        count: 0,
    };
    let (l, r) = items.split_at_mut(mid);
    build_top_level(nodes, next, left, l);
    build_top_level(nodes, next, left + 1, r);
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

/// Self-contained bottom-level BVH (one world tile). Pure data: built on worker threads by
/// the world streamer, cached in RAM, then relocated into the scene's static pool.
#[derive(Clone)]
pub struct Blas {
    nodes: Vec<BvhNode>,
    tris: Vec<RtTri>,
    bounds_min: Vec3,
    bounds_max: Vec3,
}

impl Blas {
    pub fn build(tris: &[RtSourceTri]) -> Self {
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

        let mut nodes = Vec::new();
        let mut ordered = Vec::with_capacity(raw_tris.len());
        if !raw_tris.is_empty() {
            nodes.reserve(raw_tris.len() * 2);
            nodes.push(BvhNode::default());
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
                &mut nodes,
                &mut ordered,
            );
            nodes.shrink_to_fit();
        }
        let (bounds_min, bounds_max) = match nodes.first() {
            Some(r) => (Vec3::from(r.aabb_min), Vec3::from(r.aabb_max)),
            None => (Vec3::ZERO, Vec3::ZERO),
        };
        Self {
            nodes,
            tris: ordered,
            bounds_min,
            bounds_max,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    #[inline]
    pub fn tri_count(&self) -> usize {
        self.tris.len()
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        (self.bounds_min, self.bounds_max)
    }

    /// Approximate RAM footprint, used by the streamer's LRU cache budget.
    #[inline]
    pub fn byte_size(&self) -> usize {
        self.nodes.len() * std::mem::size_of::<BvhNode>()
            + self.tris.len() * std::mem::size_of::<RtTri>()
            + std::mem::size_of::<Self>()
    }
}

/// A range of the static pool that changed since the last [`RtScene::begin_static_frame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticDirtyRange {
    /// `true` = BVH node range, `false` = triangle range.
    pub nodes: bool,
    pub start: u32,
    pub len: u32,
}

#[derive(Debug, Clone, Copy)]
struct ResidentBlas {
    node_off: u32,
    node_len: u32,
    tri_off: u32,
    tri_len: u32,
}

/// First-fit free-list allocator over `[base, cap)` with coalescing.
#[derive(Debug, Clone)]
struct RangeAlloc {
    free: Vec<(u32, u32)>, // sorted (start, len)
}

impl RangeAlloc {
    fn new(base: u32, cap: u32) -> Self {
        let free = if cap > base { vec![(base, cap - base)] } else { Vec::new() };
        Self { free }
    }

    fn alloc(&mut self, len: u32) -> Option<u32> {
        if len == 0 {
            return Some(0);
        }
        let pos = self.free.iter().position(|&(_, l)| l >= len)?;
        let (start, l) = self.free[pos];
        if l == len {
            self.free.remove(pos);
        } else {
            self.free[pos] = (start + len, l - len);
        }
        Some(start)
    }

    fn release(&mut self, start: u32, len: u32) {
        if len == 0 {
            return;
        }
        let pos = self.free.partition_point(|&(s, _)| s < start);
        self.free.insert(pos, (start, len));
        // Coalesce with right neighbour, then left neighbour.
        if pos + 1 < self.free.len() {
            let (s, l) = self.free[pos];
            let (ns, nl) = self.free[pos + 1];
            if s + l == ns {
                self.free[pos] = (s, l + nl);
                self.free.remove(pos + 1);
            }
        }
        if pos > 0 {
            let (ps, pl) = self.free[pos - 1];
            let (s, l) = self.free[pos];
            if ps + pl == s {
                self.free[pos - 1] = (ps, pl + l);
                self.free.remove(pos);
            }
        }
    }

    fn free_total(&self) -> u32 {
        self.free.iter().map(|&(_, l)| l).sum()
    }
}

/// Streaming state of the static pool: a small top-level tree over resident tile BLASes
/// lives in nodes `[0, top_cap)`; tile BLASes are relocated into the rest of the pool.
/// The composed tree uses the exact same node layout as a single SAH BVH, so the CPU and
/// GPU traversal code is unchanged.
struct StreamPool {
    top_cap: u32,
    residents: HashMap<u64, ResidentBlas>,
    node_alloc: RangeAlloc,
    tri_alloc: RangeAlloc,
    gen: u64,
    /// Every change after `dirty_floor_gen` is recorded in `dirty`, stamped with its generation.
    dirty_floor_gen: u64,
    dirty: Vec<(u64, StaticDirtyRange)>,
    /// Generations at the last few frame starts; the log keeps a few frames of history so a
    /// consumer that skipped a frame can still patch incrementally.
    frame_marks: std::collections::VecDeque<u64>,
    live_tris: usize,
    /// Hard capacity limits (GPU buffer budget). The pool never grows past these.
    max_nodes: u32,
    max_tris: u32,
}

impl StreamPool {
    #[inline]
    fn mark(&mut self, nodes: bool, start: u32, len: u32) {
        self.gen += 1;
        if len > 0 {
            self.dirty.push((self.gen, StaticDirtyRange { nodes, start, len }));
        }
    }
}

const STREAM_INITIAL_NODES: u32 = 1 << 17;
const STREAM_INITIAL_TRIS: u32 = 1 << 16;

pub struct RtScene {
    static_nodes: Vec<BvhNode>,
    static_tris: Vec<RtTri>,
    /// `false` when the static tree holds no geometry (traversal must not start at node 0).
    static_live: bool,
    pool: Option<StreamPool>,
    active_mask: u64,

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
        let blas = Blas::build(tris);
        let static_live = !blas.nodes.is_empty();
        Self {
            static_nodes: blas.nodes,
            static_tris: blas.tris,
            static_live,
            pool: None,
            active_mask: RT_MASK_ALL,
            dyn_nodes: Vec::with_capacity(512),
            dyn_tris: Vec::with_capacity(512),
            dyn_ordered: Vec::with_capacity(512),
            dyn_prims: Vec::with_capacity(512),
        }
    }

    /// Creates an empty scene whose static geometry is streamed in and out per tile with
    /// [`RtScene::insert_blas`] / [`RtScene::remove_blas`]. `max_resident_hint` sizes the
    /// top-level tree (it grows automatically if exceeded).
    pub fn new_streaming(max_resident_hint: usize) -> Self {
        let top_cap = ((max_resident_hint.max(16) * 2) as u32).next_power_of_two();
        let node_cap = top_cap + STREAM_INITIAL_NODES;
        let tri_cap = STREAM_INITIAL_TRIS;
        Self {
            static_nodes: vec![BvhNode::default(); node_cap as usize],
            static_tris: vec![RtTri::EMPTY; tri_cap as usize],
            static_live: false,
            pool: Some(StreamPool {
                top_cap,
                residents: HashMap::new(),
                node_alloc: RangeAlloc::new(top_cap, node_cap),
                tri_alloc: RangeAlloc::new(0, tri_cap),
                gen: 1,
                dirty_floor_gen: 1,
                dirty: Vec::new(),
                frame_marks: std::collections::VecDeque::new(),
                live_tris: 0,
                max_nodes: u32::MAX / 2,
                max_tris: u32::MAX / 2,
            }),
            active_mask: RT_MASK_ALL,
            dyn_nodes: Vec::with_capacity(512),
            dyn_tris: Vec::with_capacity(512),
            dyn_ordered: Vec::with_capacity(512),
            dyn_prims: Vec::with_capacity(512),
        }
    }

    #[inline]
    pub fn is_streaming(&self) -> bool {
        self.pool.is_some()
    }

    #[inline]
    pub fn static_live(&self) -> bool {
        self.static_live
    }

    #[inline]
    pub fn has_blas(&self, key: u64) -> bool {
        self.pool.as_ref().is_some_and(|p| p.residents.contains_key(&key))
    }

    #[inline]
    pub fn resident_blas_count(&self) -> usize {
        self.pool.as_ref().map_or(0, |p| p.residents.len())
    }

    /// Number of live static triangles (streamed scenes) or all static triangles.
    #[inline]
    pub fn resident_static_tris(&self) -> usize {
        match &self.pool {
            Some(p) => p.live_tris,
            None => self.static_tris.len(),
        }
    }

    /// Monotonic counter bumped by every change of the static pool.
    #[inline]
    pub fn static_generation(&self) -> u64 {
        self.pool.as_ref().map_or(0, |p| p.gen)
    }

    /// `(floor_generation, log)`: every change after `floor_generation` is in `log`, stamped
    /// with the generation that produced it. A consumer whose copy is at generation
    /// `g >= floor_generation` patches the entries stamped `> g`; an older consumer must
    /// re-upload the whole pool.
    #[inline]
    pub fn static_dirty(&self) -> (u64, &[(u64, StaticDirtyRange)]) {
        match &self.pool {
            Some(p) => (p.dirty_floor_gen, &p.dirty),
            None => (u64::MAX, &[]),
        }
    }

    /// Marks a frame boundary and trims dirty history older than a few frames.
    pub fn begin_static_frame(&mut self) {
        const KEEP_FRAMES: usize = 4;
        if let Some(p) = self.pool.as_mut() {
            p.frame_marks.push_back(p.gen);
            while p.frame_marks.len() > KEEP_FRAMES {
                p.frame_marks.pop_front();
            }
            let floor = *p.frame_marks.front().expect("non-empty");
            if floor > p.dirty_floor_gen {
                p.dirty.retain(|(g, _)| *g > floor);
                p.dirty_floor_gen = floor;
            }
        }
    }

    /// Caps how large the streamed pool may grow (set from the GPU memory budget).
    /// Inserts that cannot fit under the cap are refused instead of overflowing the GPU.
    pub fn set_static_pool_limits(&mut self, max_nodes: usize, max_tris: usize) {
        if let Some(p) = self.pool.as_mut() {
            p.max_nodes = max_nodes.clamp(1 << 16, (u32::MAX / 2) as usize) as u32;
            p.max_tris = max_tris.clamp(1 << 16, (u32::MAX / 2) as usize) as u32;
        }
    }

    /// Grows the streaming pool in one step to hold `residents` tiles and about `nodes` /
    /// `tris` BLAS entries (clamped to the pool limits). Never shrinks.
    pub fn reserve_static(&mut self, residents: usize, nodes: usize, tris: usize) {
        let Some(pool) = self.pool.as_ref() else {
            return;
        };
        let top_need = ((residents.max(16) * 2) as u32).next_power_of_two();
        let top_cap = pool.top_cap.max(top_need.min(pool.max_nodes / 4));
        let node_cap = (top_cap as usize + nodes).min(pool.max_nodes as usize) as u32;
        let tri_cap = tris.min(pool.max_tris as usize) as u32;
        let cur_nodes = self.static_nodes.len() as u32;
        let cur_tris = self.static_tris.len() as u32;
        if top_cap > pool.top_cap || node_cap > cur_nodes || tri_cap > cur_tris {
            let node_cap = node_cap.max(cur_nodes - pool.top_cap + top_cap);
            self.repack(top_cap, node_cap, tri_cap.max(cur_tris));
        }
    }

    /// `(max_nodes, max_tris)` the pool may grow to.
    pub fn static_pool_limits(&self) -> (usize, usize) {
        self.pool
            .as_ref()
            .map_or((usize::MAX, usize::MAX), |p| (p.max_nodes as usize, p.max_tris as usize))
    }

    #[inline]
    pub fn static_node_capacity(&self) -> usize {
        self.static_nodes.len()
    }

    #[inline]
    pub fn static_tri_capacity(&self) -> usize {
        self.static_tris.len()
    }

    /// Converts `len` pool triangles starting at `start` into GPU structs (appends to `out`).
    pub fn write_static_gpu_tris_range(&self, start: usize, len: usize, out: &mut Vec<GpuTri>) {
        let end = (start + len).min(self.static_tris.len());
        out.clear();
        if start >= end {
            return;
        }
        out.reserve(end - start);
        for t in &self.static_tris[start..end] {
            out.push(rt_tri_to_gpu(t));
        }
    }

    /// Relocates a tile BLAS into the static pool and recomposes the top-level tree.
    /// Replaces any BLAS already resident under `key`. Returns `false` on non-streamed scenes.
    pub fn insert_blas(&mut self, key: u64, blas: &Blas) -> bool {
        if self.pool.is_none() {
            return false;
        }
        self.remove_blas_inner(key);
        let n_len = blas.nodes.len() as u32;
        let t_len = blas.tris.len() as u32;
        let Some((node_off, tri_off)) = self.alloc_ranges(n_len, t_len) else {
            self.rebuild_top();
            return false;
        };

        for (i, n) in blas.nodes.iter().enumerate() {
            let mut m = *n;
            if m.count > 0 {
                m.left_or_first += tri_off;
            } else {
                m.left_or_first += node_off;
            }
            self.static_nodes[node_off as usize + i] = m;
        }
        if t_len > 0 {
            self.static_tris[tri_off as usize..(tri_off + t_len) as usize]
                .copy_from_slice(&blas.tris);
        }

        let pool = self.pool.as_mut().expect("streaming pool");
        pool.residents.insert(
            key,
            ResidentBlas {
                node_off,
                node_len: n_len,
                tri_off,
                tri_len: t_len,
            },
        );
        pool.live_tris += t_len as usize;
        pool.mark(true, node_off, n_len);
        pool.mark(false, tri_off, t_len);
        self.rebuild_top();
        true
    }

    /// Drops a tile BLAS from the pool (its ranges become free). Returns whether it was resident.
    pub fn remove_blas(&mut self, key: u64) -> bool {
        let removed = self.remove_blas_inner(key);
        if removed {
            self.rebuild_top();
        }
        removed
    }

    fn remove_blas_inner(&mut self, key: u64) -> bool {
        let Some(pool) = self.pool.as_mut() else {
            return false;
        };
        let Some(r) = pool.residents.remove(&key) else {
            return false;
        };
        pool.node_alloc.release(r.node_off, r.node_len);
        pool.tri_alloc.release(r.tri_off, r.tri_len);
        pool.live_tris -= r.tri_len as usize;
        pool.gen += 1;
        true
    }

    /// Allocates node & triangle ranges, compacting or growing the pool when needed.
    /// Returns `None` when the GPU budget caps would be exceeded.
    fn alloc_ranges(&mut self, n_len: u32, t_len: u32) -> Option<(u32, u32)> {
        for attempt in 0..3 {
            let pool = self.pool.as_mut().expect("streaming pool");
            let n = pool.node_alloc.alloc(n_len);
            let t = pool.tri_alloc.alloc(t_len);
            match (n, t) {
                (Some(n), Some(t)) => return Some((n, t)),
                (n, t) => {
                    if let Some(n) = n {
                        pool.node_alloc.release(n, n_len);
                    }
                    if let Some(t) = t {
                        pool.tri_alloc.release(t, t_len);
                    }
                    let node_cap = self.static_nodes.len() as u32;
                    let tri_cap = self.static_tris.len() as u32;
                    let top_cap = pool.top_cap;
                    let fits_after_compaction = pool.node_alloc.free_total() >= n_len
                        && pool.tri_alloc.free_total() >= t_len;
                    if attempt == 0 && fits_after_compaction {
                        self.repack(top_cap, node_cap, tri_cap);
                    } else {
                        let (lim_n, lim_t) = (pool.max_nodes, pool.max_tris);
                        let used_n = node_cap - pool.node_alloc.free_total();
                        let used_t = tri_cap - pool.tri_alloc.free_total();
                        let need_n = used_n.saturating_add(n_len);
                        let need_t = used_t.saturating_add(t_len);
                        if need_n > lim_n || need_t > lim_t {
                            return None;
                        }
                        let new_nodes = node_cap
                            .saturating_mul(2)
                            .max(node_cap.saturating_add(n_len.saturating_mul(2)))
                            .min(lim_n)
                            .max(node_cap);
                        let new_tris = tri_cap
                            .saturating_mul(2)
                            .max(tri_cap.saturating_add(t_len.saturating_mul(2)))
                            .min(lim_t)
                            .max(tri_cap);
                        self.repack(top_cap, new_nodes, new_tris);
                    }
                }
            }
        }
        None
    }

    /// Re-packs all resident BLASes contiguously into freshly sized arrays.
    fn repack(&mut self, top_cap: u32, node_cap: u32, tri_cap: u32) {
        let pool = self.pool.as_mut().expect("streaming pool");
        let mut keys: Vec<u64> = pool.residents.keys().copied().collect();
        keys.sort_unstable();
        let used_nodes: u32 = pool.residents.values().map(|r| r.node_len).sum();
        let used_tris: u32 = pool.residents.values().map(|r| r.tri_len).sum();
        let node_cap = node_cap.max(top_cap + used_nodes);
        let tri_cap = tri_cap.max(used_tris).max(1);

        let mut nodes = vec![BvhNode::default(); node_cap as usize];
        let mut tris = vec![RtTri::EMPTY; tri_cap as usize];
        let mut next_node = top_cap;
        let mut next_tri = 0u32;
        for key in keys {
            let r = pool.residents.get_mut(&key).expect("resident");
            for i in 0..r.node_len {
                let mut m = self.static_nodes[(r.node_off + i) as usize];
                if m.count > 0 {
                    m.left_or_first = m.left_or_first - r.tri_off + next_tri;
                } else {
                    m.left_or_first = m.left_or_first - r.node_off + next_node;
                }
                nodes[(next_node + i) as usize] = m;
            }
            tris[next_tri as usize..(next_tri + r.tri_len) as usize].copy_from_slice(
                &self.static_tris[r.tri_off as usize..(r.tri_off + r.tri_len) as usize],
            );
            r.node_off = next_node;
            r.tri_off = next_tri;
            next_node += r.node_len;
            next_tri += r.tri_len;
        }
        pool.top_cap = top_cap;
        pool.node_alloc = RangeAlloc::new(next_node, node_cap);
        pool.tri_alloc = RangeAlloc::new(next_tri, tri_cap);
        pool.mark(true, 0, node_cap);
        pool.mark(false, 0, tri_cap);
        self.static_nodes = nodes;
        self.static_tris = tris;
    }

    /// Rebuilds the top-level tree over resident tile roots into nodes `[0, top_cap)`.
    fn rebuild_top(&mut self) {
        let Some(pool) = self.pool.as_ref() else {
            return;
        };
        let mut items: Vec<(u64, BvhNode)> = pool
            .residents
            .iter()
            .filter(|(_, r)| r.node_len > 0)
            .map(|(&k, r)| (k, self.static_nodes[r.node_off as usize]))
            .collect();
        if items.is_empty() {
            self.static_nodes[0] = BvhNode::default();
            self.static_live = false;
            let pool = self.pool.as_mut().expect("streaming pool");
            pool.mark(true, 0, 1);
            return;
        }
        let needed = (items.len() * 2 - 1) as u32;
        if needed > pool.top_cap {
            let new_top = needed.next_power_of_two().max(pool.top_cap * 2);
            let node_cap = self.static_nodes.len() as u32 + (new_top - pool.top_cap);
            let tri_cap = self.static_tris.len() as u32;
            self.repack(new_top, node_cap, tri_cap);
            // Roots moved: recollect them.
            let pool = self.pool.as_ref().expect("streaming pool");
            items = pool
                .residents
                .iter()
                .filter(|(_, r)| r.node_len > 0)
                .map(|(&k, r)| (k, self.static_nodes[r.node_off as usize]))
                .collect();
        }
        items.sort_unstable_by_key(|(k, _)| *k);
        let mut roots: Vec<BvhNode> = items.into_iter().map(|(_, n)| n).collect();
        let mut next = 1u32;
        build_top_level(&mut self.static_nodes, &mut next, 0, &mut roots);
        self.static_live = true;
        let pool = self.pool.as_mut().expect("streaming pool");
        pool.mark(true, 0, next);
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
        mask: u64,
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
    pub fn set_active_mask(&mut self, mask: u64) {
        self.active_mask = mask;
    }

    #[inline]
    pub fn active_mask(&self) -> u64 {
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

    /// Deepest leaf of the static and dynamic trees (root = depth 1): GPU traversal stacks
    /// must hold at least this many entries.
    pub fn max_bvh_depths(&self) -> (u32, u32) {
        fn depth(nodes: &[BvhNode]) -> u32 {
            if nodes.is_empty() {
                return 0;
            }
            let mut best = 0;
            let mut stack = vec![(0u32, 1u32)];
            while let Some((i, d)) = stack.pop() {
                let n = nodes[i as usize];
                if n.count > 0 {
                    best = best.max(d);
                } else {
                    stack.push((n.left_or_first, d + 1));
                    stack.push((n.left_or_first + 1, d + 1));
                }
            }
            best
        }
        (if self.static_live { depth(&self.static_nodes) } else { 0 }, depth(&self.dyn_nodes))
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
        ignore_dynamic_mask: u64,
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

        if self.static_live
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

        if self.static_live {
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
                u64::MAX,
                origin,
                dir,
                inv_dir,
                &mut best_t,
                &mut best_hit,
            );
        }

        best_hit
    }

    /// Raycasts against static solid BVH triangles matching `active_mask`, skipping translucent
    /// water, weapon trails, and fog gates, and testing double-sided so curved cliffs & vaults
    /// never suffer backface pass-through. Returns `(t, unit_normal, material)`.
    pub fn raycast_static_solid(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_t: f32,
        active_mask: u64,
    ) -> Option<(f32, Vec3, u8)> {
        if !self.static_live
            || !max_t.is_finite()
            || max_t <= T_MIN
            || !origin.is_finite()
            || !dir.is_finite()
        {
            return None;
        }
        let len_sq = dir.length_squared();
        if !len_sq.is_finite() || len_sq < 1e-12 {
            return None;
        }
        let dir = dir / len_sq.sqrt();
        let inv_dir = safe_inv_dir(dir);
        let mut best_t = max_t;
        let mut best_hit: Option<(f32, Vec3, u8)> = None;
        closest_hit_solid_bvh(
            &self.static_nodes,
            &self.static_tris,
            active_mask,
            origin,
            dir,
            inv_dir,
            &mut best_t,
            &mut best_hit,
        );
        best_hit
    }
}

#[inline]
fn rt_tri_to_gpu(t: &RtTri) -> GpuTri {
    let color_packed =
        (t.color.r as u32) | ((t.color.g as u32) << 8) | ((t.color.b as u32) << 16);
    let mask_hi = ((t.mask >> 32) as u32) & 0x007F_FFFF;
    let flags = (t.material as u32) | ((t.double_sided as u32) << 8) | (mask_hi << 9);
    GpuTri {
        v0: t.v0.to_array(),
        emissive: t.emissive,
        e1: t.e1.to_array(),
        color_packed,
        e2: t.e2.to_array(),
        flags,
        normal: t.normal.to_array(),
        mask: t.mask as u32,
    }
}

#[inline]
fn convert_tri(tri: &Triangle3D, mask: u64) -> Option<(RtTri, Vec3, Vec3, Vec3)> {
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
    active_mask: u64,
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
    active_mask: u64,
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

#[allow(clippy::too_many_arguments)]
fn closest_hit_solid_bvh(
    nodes: &[BvhNode],
    tris: &[RtTri],
    active_mask: u64,
    origin: Vec3,
    dir: Vec3,
    inv_dir: Vec3,
    best_t: &mut f32,
    best_hit: &mut Option<(f32, Vec3, u8)>,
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
                if tri.material == MAT_FOG_GATE
                    || tri.material == MAT_WEAPON_TRAIL
                    || tri.material == MAT_WATER
                {
                    continue;
                }
                let pvec = dir.cross(tri.e2);
                let det = tri.e1.dot(pvec);
                if det.abs() < 1e-7 {
                    continue;
                }
                let inv_det = 1.0 / det;
                let tvec = origin - tri.v0;
                let u = tvec.dot(pvec) * inv_det;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let qvec = tvec.cross(tri.e1);
                let v = dir.dot(qvec) * inv_det;
                if v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let t = tri.e2.dot(qvec) * inv_det;
                if t > T_MIN && t < *best_t {
                    *best_t = t;
                    let normal = if det < 0.0 { -tri.normal } else { tri.normal };
                    *best_hit = Some((t, normal, tri.material));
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
    fn lopsided_soups_stay_within_the_gpu_stack_and_hittable() {
        // Exponential spacing makes the binned SAH peel a few quads per level (a lopsided,
        // deep tree): it must stay within the GPU traversal stack and lose nothing.
        let place = |i: usize| {
            let x = 1.22f32.powi(i as i32);
            (x, 0.1 + x * 0.01)
        };
        let mut src = Vec::new();
        for i in 0..90 {
            let (x, half) = place(i);
            for t in make_quad_tris(Vec3::new(x, 0.0, -5.0), half, Rgb::STONE, MAT_STONE, true) {
                src.push(RtSourceTri { tri: t, mask: 1 });
            }
        }
        let scene = RtScene::build_static(&src);
        let (depth, _) = scene.max_bvh_depths();
        assert!((12..=MAX_BLAS_LEVELS).contains(&depth), "depth {depth}");
        for i in 0..90 {
            // Probe inside one triangle (not on the shared diagonal).
            let (x, half) = place(i);
            let o = Vec3::new(x + half * 0.3, -half * 0.2, 0.0);
            let hit = scene.closest_hit(o, Vec3::NEG_Z, 20.0);
            assert!(hit.is_some_and(|h| (h.t - 5.0).abs() < 1e-2), "quad {i} lost");
            assert!(scene.any_hit(o, Vec3::NEG_Z, 20.0));
        }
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
            ascii_style: AsciiStyle::InkCrosshatch,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: RtConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn all_14_ascii_styles_and_7_resolution_presets_are_valid_and_ordered() {
        assert_eq!(AsciiStyle::ALL.len(), 14);
        for (i, &s) in AsciiStyle::ALL.iter().enumerate() {
            assert_eq!(s.as_u32(), i as u32);
            assert!(!s.label().is_empty() && s.label().is_ascii());
            assert!(!s.description().is_empty() && s.description().is_ascii());
        }
        assert_eq!(RESOLUTION_PRESETS.len(), 7);
        for i in 1..RESOLUTION_PRESETS.len() {
            assert!(
                RESOLUTION_PRESETS[i].0 < RESOLUTION_PRESETS[i - 1].0
                    && RESOLUTION_PRESETS[i].1 < RESOLUTION_PRESETS[i - 1].1,
                "Higher resolution levels must strictly shrink cell size for finer detail"
            );
        }
        assert_eq!(resolution_cell_px(DEFAULT_RESOLUTION_LEVEL), (8, 16));
        assert_eq!(resolution_cell_px(6), (4, 8));
    }
}
