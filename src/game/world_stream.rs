//! Open-world geometry streaming.
//!
//! The static world is cut into square tiles of [`TILE_SIZE`] metres. Each tile gets its own
//! bottom-level BVH ([`Blas`]), built on background worker threads, kept in a RAM cache with an
//! LRU byte budget, and made *resident* in the ray-tracing scene only while it lies within the
//! render distance of the camera. The scene composes resident tiles under a tiny top-level tree,
//! so the GPU only receives the node/triangle ranges that changed (see `GpuRayTracer::sync_static`).
//!
//! Guarantees:
//! - Tiles within [`SYNC_RADIUS`] of the focus point are always resident before the frame is
//!   rendered or gameplay raycasts run (teleports / fast travel never show holes).
//! - Loads and unloads use hysteresis so a player walking along a tile border does not thrash.
//! - Per-frame insertion is capped by a triangle budget; the rest streams over following frames.
//! - Tiles leave RAM entirely (LRU) once the cache budget is exceeded and they are far away;
//!   they are rebuilt from the [`TileSource`] if the player comes back.

use crate::engine::raytracer::{Blas, RtScene, RtSourceTri};
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

/// Tile edge length in metres.
pub const TILE_SIZE: f32 = 64.0;
/// Tiles closer than this to the focus are loaded synchronously if missing.
pub const SYNC_RADIUS: f32 = 40.0;
/// A focus jump larger than this in one update is treated as a teleport.
pub const TELEPORT_DISTANCE: f32 = 48.0;
/// Render-distance presets (metres) exposed in the settings menu. The last one, "Max (GPU)",
/// covers the whole open world from any point; everything that fits in the GPU budget is
/// resident, nearest first.
pub const RENDER_DISTANCE_PRESETS: [f32; 9] =
    [128.0, 192.0, 256.0, 320.0, 450.0, 640.0, 1000.0, 2000.0, MAX_RENDER_DISTANCE];
pub const MAX_RENDER_DISTANCE: f32 = 4_096.0;
pub const DEFAULT_RENDER_DISTANCE_LEVEL: u8 = (RENDER_DISTANCE_PRESETS.len() - 1) as u8;

pub fn render_distance_for_level(level: u8) -> f32 {
    let idx = (level as usize).min(RENDER_DISTANCE_PRESETS.len() - 1);
    RENDER_DISTANCE_PRESETS[idx]
}

pub fn render_distance_label(level: u8) -> &'static str {
    match level.min(RENDER_DISTANCE_PRESETS.len() as u8 - 1) {
        0 => "128 m (Low)",
        1 => "192 m",
        2 => "256 m (Medium)",
        3 => "320 m (High)",
        4 => "450 m (Ultra)",
        5 => "640 m",
        6 => "1 km",
        7 => "2 km",
        _ => "Max (GPU)",
    }
}

/// RAM cache budget sized from the machine: 40% of physical memory, 384 MB .. 32 GB.
pub fn default_cache_budget_bytes() -> usize {
    const MIN: u64 = 384 << 20;
    const MAX: u64 = 32 << 30;
    let ram = crate::engine::hw_memory::total_system_ram_bytes().unwrap_or(MIN * 4);
    ((ram as f64 * 0.40) as u64).clamp(MIN, MAX) as usize
}

/// Supplies the raw triangles of one tile. Must be cheap to share across worker threads.
/// The current hand-built world is partitioned up front ([`PartitionedTiles`]); a procedural
/// terrain generator can implement this to create tiles on demand.
pub trait TileSource: Send + Sync {
    fn tile_tris(&self, tile: usize) -> Vec<RtSourceTri>;
    /// Expected triangle count of a non-empty tile (sizes the GPU pool up front so it does
    /// not grow, and re-upload everything, in many steps while the world streams in).
    fn tri_estimate(&self, _tile: usize) -> usize {
        2048
    }
}

/// Pre-partitioned triangle lists, one per tile.
pub struct PartitionedTiles {
    tiles: Vec<Vec<RtSourceTri>>,
}

impl TileSource for PartitionedTiles {
    fn tile_tris(&self, tile: usize) -> Vec<RtSourceTri> {
        self.tiles.get(tile).cloned().unwrap_or_default()
    }
    fn tri_estimate(&self, tile: usize) -> usize {
        self.tiles.get(tile).map_or(0, Vec::len)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StreamSettings {
    /// Geometry beyond this distance is unloaded and hidden in fog.
    pub render_distance: f32,
    /// RAM budget of the built-BLAS cache (resident tiles always stay cached).
    pub cache_budget_bytes: usize,
    /// Maximum triangles made resident per update (bounds the GPU upload per frame).
    pub max_insert_tris_per_update: usize,
    /// GPU budget: most static triangles resident at once. When full, the farthest tiles are
    /// dropped to make room for nearer ones, and the fog edge moves in to hide the cut.
    pub max_resident_tris: usize,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self {
            render_distance: render_distance_for_level(DEFAULT_RENDER_DISTANCE_LEVEL),
            cache_budget_bytes: default_cache_budget_bytes(),
            max_insert_tris_per_update: 400_000,
            max_resident_tris: usize::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StreamStats {
    pub tiles_total: usize,
    pub tiles_resident: usize,
    pub tiles_cached: usize,
    pub tiles_in_flight: usize,
    pub resident_tris: usize,
    pub cache_bytes: usize,
    pub loaded_this_update: usize,
    pub unloaded_this_update: usize,
    pub sync_builds_total: usize,
    pub worker_threads: usize,
    /// Distance actually covered by resident tiles: the render distance, or less when the
    /// GPU budget is full (use it as the fog edge).
    pub effective_render_distance: f32,
    /// `true` when the GPU budget, not the render distance, limited the resident set.
    pub gpu_budget_limited: bool,
}

#[derive(Debug, Clone, Copy)]
struct TileInfo {
    min: Vec3,
    max: Vec3,
    /// `false` = known to contain nothing (never loaded).
    has_content: bool,
    layer: usize,
    local: usize,
}

/// One tiled source of static geometry (legacy world, procedural open world, ...).
struct Layer {
    source: Arc<dyn TileSource>,
    origin_x: f32,
    origin_z: f32,
    cols: usize,
    rows: usize,
    first_tile: usize,
}

type Job = (usize, Arc<dyn TileSource>, usize);

impl TileInfo {
    #[inline]
    fn distance_to(&self, p: Vec3) -> f32 {
        let d = (self.min - p).max(p - self.max).max(Vec3::ZERO);
        d.length()
    }
}

struct CacheEntry {
    blas: Arc<Blas>,
    bytes: usize,
    last_used: u64,
}

pub struct WorldStreamer {
    layers: Vec<Layer>,
    tiles: Vec<TileInfo>,
    cache: HashMap<usize, CacheEntry>,
    cache_bytes: usize,
    resident: HashSet<usize>,
    in_flight: HashSet<usize>,
    job_tx: Option<Sender<Job>>,
    result_rx: Receiver<(usize, Blas)>,
    workers: Vec<thread::JoinHandle<()>>,
    worker_count: usize,
    last_focus: Option<Vec3>,
    update_counter: u64,
    stats: StreamStats,
    /// Sum of `tri_estimate` over every non-empty tile of every layer.
    expected_tris: usize,
    /// Pool limits the last up-front reservation was made for.
    reserved_for: Option<(usize, usize)>,
}

impl WorldStreamer {
    /// Partitions `tris` into tiles by triangle centroid and starts the build workers.
    ///
    /// Hand-built geometry placed on the open world (Mont Hiemal) gets its own layer so the
    /// legacy grid keeps its small extent.
    pub fn from_static_tris(tris: &[RtSourceTri]) -> Self {
        let in_ow = |t: &RtSourceTri| {
            let c = (t.tri.v[0] + t.tri.v[1] + t.tri.v[2]) / 3.0;
            crate::game::open_world::OpenWorld::contains_xz(c.x, c.z)
        };
        let (ow_tris, legacy): (Vec<RtSourceTri>, Vec<RtSourceTri>) = tris.iter().copied().partition(in_ow);
        let mut st = Self::new_empty();
        st.add_partitioned_layer(&legacy);
        if !ow_tris.is_empty() {
            st.add_partitioned_layer(&ow_tris);
        }
        st
    }

    fn add_partitioned_layer(&mut self, tris: &[RtSourceTri]) {
        let (origin_x, origin_z, cols, rows, buckets) = partition(tris);
        let tiles = buckets
            .iter()
            .map(|b| {
                let mut min = Vec3::splat(f32::INFINITY);
                let mut max = Vec3::splat(f32::NEG_INFINITY);
                for t in b {
                    for v in &t.tri.v {
                        if v.is_finite() {
                            min = min.min(*v);
                            max = max.max(*v);
                        }
                    }
                }
                if b.is_empty() || !min.is_finite() {
                    min = Vec3::splat(f32::INFINITY);
                    max = Vec3::splat(f32::INFINITY);
                }
                (!b.is_empty()).then_some((min, max))
            })
            .collect::<Vec<_>>();
        let source: Arc<dyn TileSource> = Arc::new(PartitionedTiles { tiles: buckets });
        self.add_layer(source, origin_x, origin_z, cols, rows, tiles);
    }

    /// Adds a tiled geometry source. `bounds[i]` is the conservative AABB of local tile `i`
    /// (`None` = empty). Returns the global index of the layer's first tile.
    pub fn add_layer(
        &mut self,
        source: Arc<dyn TileSource>,
        origin_x: f32,
        origin_z: f32,
        cols: usize,
        rows: usize,
        bounds: Vec<Option<(Vec3, Vec3)>>,
    ) -> usize {
        let first_tile = self.tiles.len();
        let layer = self.layers.len();
        for (local, b) in bounds.into_iter().enumerate() {
            let (min, max, has_content) = match b {
                Some((lo, hi)) if lo.is_finite() && hi.is_finite() => (lo, hi, true),
                _ => (Vec3::splat(f32::INFINITY), Vec3::splat(f32::INFINITY), false),
            };
            if has_content {
                self.expected_tris += source.tri_estimate(local);
            }
            self.tiles.push(TileInfo {
                min,
                max,
                has_content,
                layer,
                local,
            });
        }
        self.layers.push(Layer {
            source,
            origin_x,
            origin_z,
            cols,
            rows,
            first_tile,
        });
        self.stats.tiles_total = self.tiles.iter().filter(|t| t.has_content).count();
        first_tile
    }

    fn new_empty() -> Self {
        let (job_tx, job_rx) = channel::<Job>();
        let (res_tx, result_rx) = channel::<(usize, Blas)>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        // All cores but one (the game thread) build tiles.
        let worker_count = thread::available_parallelism()
            .map(|n| n.get().saturating_sub(1))
            .unwrap_or(1)
            .clamp(1, 16);
        let mut workers = Vec::with_capacity(worker_count);
        for i in 0..worker_count {
            let job_rx = Arc::clone(&job_rx);
            let res_tx = res_tx.clone();
            let handle = thread::Builder::new()
                .name(format!("tile-builder-{i}"))
                .spawn(move || loop {
                    let job = {
                        let Ok(rx) = job_rx.lock() else { return };
                        rx.recv()
                    };
                    let Ok((tile, source, local)) = job else { return };
                    let blas = Blas::build(&source.tile_tris(local));
                    if res_tx.send((tile, blas)).is_err() {
                        return;
                    }
                })
                .expect("spawn tile builder thread");
            workers.push(handle);
        }
        Self {
            layers: Vec::new(),
            tiles: Vec::new(),
            cache: HashMap::new(),
            cache_bytes: 0,
            resident: HashSet::new(),
            in_flight: HashSet::new(),
            job_tx: Some(job_tx),
            result_rx,
            workers,
            worker_count,
            last_focus: None,
            update_counter: 0,
            expected_tris: 0,
            reserved_for: None,
            stats: StreamStats {
                worker_threads: worker_count,
                ..StreamStats::default()
            },
        }
    }

    #[inline]
    pub fn stats(&self) -> StreamStats {
        self.stats
    }

    /// Grid of the first layer (legacy world): `(origin_x, origin_z, cols, rows)`.
    #[inline]
    pub fn grid_dims(&self) -> (f32, f32, usize, usize) {
        self.layers
            .first()
            .map_or((0.0, 0.0, 0, 0), |l| (l.origin_x, l.origin_z, l.cols, l.rows))
    }

    /// Whether `tile` is currently resident in the scene.
    #[inline]
    pub fn is_resident(&self, tile: usize) -> bool {
        self.resident.contains(&tile)
    }

    /// Tile index containing world point `(x, z)`, if inside the grid.
    pub fn tile_at(&self, x: f32, z: f32) -> Option<usize> {
        self.layers.iter().find_map(|l| {
            let cx = ((x - l.origin_x) / TILE_SIZE).floor();
            let cz = ((z - l.origin_z) / TILE_SIZE).floor();
            if cx < 0.0 || cz < 0.0 || cx as usize >= l.cols || cz as usize >= l.rows {
                return None;
            }
            Some(l.first_tile + cz as usize * l.cols + cx as usize)
        })
    }

    fn source_of(&self, idx: usize) -> (Arc<dyn TileSource>, usize) {
        let t = self.tiles[idx];
        (Arc::clone(&self.layers[t.layer].source), t.local)
    }

    /// Synchronously makes every tile within `radius` of `focus` resident (blocking builds
    /// on this thread). Use at startup, after fast travel, and before gameplay raycasts.
    pub fn ensure_resident_near(&mut self, scene: &mut RtScene, focus: Vec3, radius: f32) {
        self.reserve_pool(scene);
        self.drain_results();
        for idx in 0..self.tiles.len() {
            let t = self.tiles[idx];
            if !t.has_content || self.resident.contains(&idx) || t.distance_to(focus) > radius {
                continue;
            }
            if !self.cache.contains_key(&idx) {
                let (source, local) = self.source_of(idx);
                let blas = Blas::build(&source.tile_tris(local));
                self.stats.sync_builds_total += 1;
                self.cache_insert(idx, blas);
            }
            // Near tiles always win: they are never refused for budget reasons here.
            if !self.make_resident(scene, idx) {
                self.stats.gpu_budget_limited = true;
            }
        }
        self.refresh_counts(scene);
    }

    /// Per-frame streaming step. Starts a new dirty window on `scene`, so call it once per
    /// frame before the GPU uploads the frame.
    /// Sizes the static pool once (per set of pool limits) for the whole expected world,
    /// clamped to the GPU budget, instead of growing it by repeated doubling.
    fn reserve_pool(&mut self, scene: &mut RtScene) {
        let limits = scene.static_pool_limits();
        if self.reserved_for == Some(limits) || !scene.is_streaming() {
            return;
        }
        self.reserved_for = Some(limits);
        let tris = self.expected_tris + self.expected_tris / 8;
        // BLAS leaves hold <= 2 triangles: ~1.3 nodes per triangle.
        scene.reserve_static(self.tiles.len(), tris + tris / 2, tris);
    }

    pub fn update(&mut self, scene: &mut RtScene, focus: Vec3, settings: &StreamSettings) {
        self.reserve_pool(scene);
        scene.begin_static_frame();
        self.update_counter += 1;
        self.stats.loaded_this_update = 0;
        self.stats.unloaded_this_update = 0;

        let teleported = match self.last_focus {
            Some(prev) => prev.distance(focus) > TELEPORT_DISTANCE,
            None => true,
        };
        self.last_focus = Some(focus);

        let rd = settings.render_distance.max(SYNC_RADIUS + TILE_SIZE);
        let load_r = rd + TILE_SIZE * 0.25;
        let unload_r = rd + TILE_SIZE * 0.75;

        // 1. Never render a hole around the camera.
        self.ensure_resident_near(scene, focus, SYNC_RADIUS);

        // 2. Unload far tiles (they stay in the RAM cache until evicted).
        let far: Vec<usize> = self
            .resident
            .iter()
            .copied()
            .filter(|&i| self.tiles[i].distance_to(focus) > unload_r)
            .collect();
        for idx in far {
            scene.remove_blas(idx as u64);
            self.resident.remove(&idx);
            self.stats.unloaded_this_update += 1;
        }

        // 3. Collect finished background builds.
        self.drain_results();

        // 4. Wanted tiles, nearest first.
        let mut wanted: Vec<(f32, usize)> = self
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, t)| t.has_content)
            .map(|(i, t)| (t.distance_to(focus), i))
            .filter(|&(d, i)| d <= load_r && !self.resident.contains(&i))
            .collect();
        wanted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

        // 5. Make cached tiles resident within the per-update triangle budget
        //    (unbounded right after a teleport: the screen is waiting on it anyway).
        let mut budget = if teleported {
            usize::MAX
        } else {
            settings.max_insert_tris_per_update.max(1)
        };
        let mut gpu_limited_at: Option<f32> = None;
        for &(dist, idx) in &wanted {
            if budget == 0 {
                break;
            }
            let Some(n) = self.cache.get(&idx).map(|e| e.blas.tri_count()) else {
                continue;
            };
            // GPU budget: drop farther resident tiles to make room for this nearer one.
            if !self.make_room(scene, focus, dist, n, settings.max_resident_tris) {
                gpu_limited_at = Some(dist);
                break;
            }
            if !self.make_resident(scene, idx) {
                // Pool cap reached (GPU buffer limit): the rest stays out.
                gpu_limited_at = Some(dist);
                break;
            }
            self.stats.loaded_this_update += 1;
            budget = budget.saturating_sub(n.max(1));
        }
        self.stats.gpu_budget_limited = gpu_limited_at.is_some();
        self.stats.effective_render_distance = match gpu_limited_at {
            Some(d) => d.clamp(SYNC_RADIUS + TILE_SIZE, rd),
            None => rd,
        };

        // 6. Queue background builds for missing tiles (bounded queue keeps priorities fresh).
        let max_in_flight = self.worker_count * 2;
        // Don't build tiles that could not fit in the GPU budget anyway.
        let build_limit = gpu_limited_at.map_or(f32::INFINITY, |d| d + TILE_SIZE);
        for &(dist, idx) in &wanted {
            if self.in_flight.len() >= max_in_flight || dist > build_limit {
                break;
            }
            if self.cache.contains_key(&idx) || self.in_flight.contains(&idx) {
                continue;
            }
            let (source, local) = self.source_of(idx);
            if let Some(tx) = &self.job_tx {
                if tx.send((idx, source, local)).is_ok() {
                    self.in_flight.insert(idx);
                }
            }
        }

        // 7. Evict least-recently-used non-resident tiles beyond the RAM budget.
        self.evict(settings.cache_budget_bytes);
        self.refresh_counts(scene);
    }

    fn drain_results(&mut self) {
        while let Ok((idx, blas)) = self.result_rx.try_recv() {
            self.in_flight.remove(&idx);
            if !self.cache.contains_key(&idx) {
                self.cache_insert(idx, blas);
            }
        }
    }

    fn cache_insert(&mut self, idx: usize, blas: Blas) {
        let bytes = blas.byte_size();
        self.cache_bytes += bytes;
        self.cache.insert(
            idx,
            CacheEntry {
                blas: Arc::new(blas),
                bytes,
                last_used: self.update_counter,
            },
        );
    }

    /// Returns whether the tile is resident afterwards (`false` = GPU pool cap reached).
    fn make_resident(&mut self, scene: &mut RtScene, idx: usize) -> bool {
        let Some(e) = self.cache.get_mut(&idx) else {
            return false;
        };
        e.last_used = self.update_counter;
        if scene.insert_blas(idx as u64, &e.blas) {
            self.resident.insert(idx);
            true
        } else {
            false
        }
    }

    /// Frees GPU budget for `incoming` triangles at distance `dist` by unloading resident
    /// tiles that are farther away, farthest first. Returns whether the tile now fits.
    fn make_room(
        &mut self,
        scene: &mut RtScene,
        focus: Vec3,
        dist: f32,
        incoming: usize,
        max_resident_tris: usize,
    ) -> bool {
        if scene.resident_static_tris().saturating_add(incoming) <= max_resident_tris {
            return true;
        }
        let mut farther: Vec<(f32, usize)> = self
            .resident
            .iter()
            .map(|&i| (self.tiles[i].distance_to(focus), i))
            .filter(|&(d, _)| d > dist + TILE_SIZE * 0.5)
            .collect();
        farther.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, i) in farther {
            if scene.resident_static_tris().saturating_add(incoming) <= max_resident_tris {
                break;
            }
            scene.remove_blas(i as u64);
            self.resident.remove(&i);
            self.stats.unloaded_this_update += 1;
        }
        scene.resident_static_tris().saturating_add(incoming) <= max_resident_tris
    }

    fn evict(&mut self, budget: usize) {
        if self.cache_bytes <= budget {
            return;
        }
        for e in self.cache.iter_mut() {
            if self.resident.contains(e.0) {
                e.1.last_used = self.update_counter;
            }
        }
        let mut candidates: Vec<(u64, usize)> = self
            .cache
            .iter()
            .filter(|(i, _)| !self.resident.contains(i))
            .map(|(&i, e)| (e.last_used, i))
            .collect();
        candidates.sort_unstable();
        for (_, idx) in candidates {
            if self.cache_bytes <= budget {
                break;
            }
            if let Some(e) = self.cache.remove(&idx) {
                self.cache_bytes -= e.bytes;
            }
        }
    }

    fn refresh_counts(&mut self, scene: &RtScene) {
        self.stats.tiles_resident = self.resident.len();
        self.stats.tiles_cached = self.cache.len();
        self.stats.tiles_in_flight = self.in_flight.len();
        self.stats.resident_tris = scene.resident_static_tris();
        self.stats.cache_bytes = self.cache_bytes;
    }
}

impl Drop for WorldStreamer {
    fn drop(&mut self) {
        // Closing the job channel ends every worker loop.
        self.job_tx = None;
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

/// Buckets triangles into a `cols x rows` grid by XZ centroid.
fn partition(tris: &[RtSourceTri]) -> (f32, f32, usize, usize, Vec<Vec<RtSourceTri>>) {
    let mut min_x = f32::INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    for t in tris {
        let c = (t.tri.v[0] + t.tri.v[1] + t.tri.v[2]) / 3.0;
        if c.is_finite() {
            min_x = min_x.min(c.x);
            min_z = min_z.min(c.z);
            max_x = max_x.max(c.x);
            max_z = max_z.max(c.z);
        }
    }
    if !min_x.is_finite() {
        return (0.0, 0.0, 1, 1, vec![Vec::new()]);
    }
    let origin_x = (min_x / TILE_SIZE).floor() * TILE_SIZE;
    let origin_z = (min_z / TILE_SIZE).floor() * TILE_SIZE;
    let cols = (((max_x - origin_x) / TILE_SIZE).floor() as usize + 1).max(1);
    let rows = (((max_z - origin_z) / TILE_SIZE).floor() as usize + 1).max(1);
    let mut buckets: Vec<Vec<RtSourceTri>> = vec![Vec::new(); cols * rows];
    for t in tris {
        let c = (t.tri.v[0] + t.tri.v[1] + t.tri.v[2]) / 3.0;
        if !c.is_finite() {
            continue;
        }
        let cx = (((c.x - origin_x) / TILE_SIZE).floor() as usize).min(cols - 1);
        let cz = (((c.z - origin_z) / TILE_SIZE).floor() as usize).min(rows - 1);
        buckets[cz * cols + cx].push(*t);
    }
    (origin_x, origin_z, cols, rows, buckets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::renderer3d::{Triangle3D, MAT_STONE};
    use crate::engine::terminal::Rgb;

    fn quad(x: f32, z: f32, size: f32) -> [RtSourceTri; 2] {
        let a = Vec3::new(x, 0.0, z);
        let b = Vec3::new(x + size, 0.0, z);
        let c = Vec3::new(x + size, 0.0, z + size);
        let d = Vec3::new(x, 0.0, z + size);
        let mk = |v: [Vec3; 3]| RtSourceTri {
            tri: Triangle3D::new(v[0], v[1], v[2], Rgb::new(120, 120, 120), MAT_STONE),
            mask: 1,
        };
        [mk([a, c, b]), mk([a, d, c])]
    }

    /// A flat floor of 1 m quads over `size x size` metres.
    fn floor(size: f32) -> Vec<RtSourceTri> {
        let mut out = Vec::new();
        let n = size as i32;
        for iz in 0..n {
            for ix in 0..n {
                out.extend(quad(ix as f32, iz as f32, 1.0));
            }
        }
        out
    }

    fn down_hit(scene: &RtScene, x: f32, z: f32) -> bool {
        scene.any_hit(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 10.0)
    }

    #[test]
    fn streamed_scene_matches_monolithic_bvh() {
        let tris = floor(256.0);
        let mono = RtScene::build_static(&tris);
        let mut streamed = RtScene::new_streaming(4);
        let mut st = WorldStreamer::from_static_tris(&tris);
        st.ensure_resident_near(&mut streamed, Vec3::new(128.0, 0.0, 128.0), 1000.0);
        assert_eq!(st.stats().tiles_resident, 16);
        assert_eq!(streamed.resident_static_tris(), mono.static_tri_count());
        for &(x, z) in &[(0.5, 0.5), (63.9, 64.1), (128.0, 200.0), (255.5, 255.5), (300.0, 10.0)] {
            assert_eq!(down_hit(&mono, x, z), down_hit(&streamed, x, z), "at {x},{z}");
            let a = mono.closest_hit(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 10.0).map(|h| h.t);
            let b = streamed.closest_hit(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 10.0).map(|h| h.t);
            assert_eq!(a.is_some(), b.is_some());
            if let (Some(a), Some(b)) = (a, b) {
                assert!((a - b).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn far_tiles_unload_and_reload_with_hysteresis() {
        let tris = floor(640.0);
        let mut scene = RtScene::new_streaming(16);
        let mut st = WorldStreamer::from_static_tris(&tris);
        let settings = StreamSettings {
            render_distance: 128.0,
            ..StreamSettings::default()
        };
        let start = Vec3::new(32.0, 1.7, 32.0);
        // Let the workers finish everything around the start.
        for _ in 0..400 {
            st.update(&mut scene, start, &settings);
            if st.stats().tiles_in_flight == 0 && st.stats().loaded_this_update == 0 {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(down_hit(&scene, 32.0, 32.0), "tile under the player is resident");
        assert!(!down_hit(&scene, 600.0, 600.0), "far corner is not resident");
        let resident_before = st.stats().tiles_resident;
        assert!(resident_before > 0 && resident_before < st.stats().tiles_total);

        // Teleport to the far corner: the near ring is loaded synchronously, the start unloads.
        let far = Vec3::new(600.0, 1.7, 600.0);
        st.update(&mut scene, far, &settings);
        assert!(down_hit(&scene, 600.0, 600.0), "teleport target resident immediately");
        assert!(!down_hit(&scene, 32.0, 32.0), "old area unloaded");

        // Hysteresis: a tile just past the load radius but inside the unload radius stays.
        // Tile (576..640)^2 seen from 160 m: beyond load radius (144), inside unload (176).
        let border = Vec3::new(600.0, 1.7, 416.0);
        let idx = st.tile_at(600.0, 600.0).unwrap();
        st.update(&mut scene, border, &settings);
        assert!(st.is_resident(idx));
    }

    #[test]
    fn gpu_budget_keeps_nearest_tiles_and_drops_farthest() {
        let tris = floor(640.0); // 100 tiles of 8192 tris
        let mut scene = RtScene::new_streaming(16);
        let mut st = WorldStreamer::from_static_tris(&tris);
        let per_tile = 64 * 64 * 2;
        let settings = StreamSettings {
            render_distance: MAX_RENDER_DISTANCE,
            max_resident_tris: per_tile * 12,
            ..StreamSettings::default()
        };
        let focus = Vec3::new(320.0, 1.7, 320.0);
        for _ in 0..600 {
            st.update(&mut scene, focus, &settings);
            if st.stats().tiles_in_flight == 0 && st.stats().loaded_this_update == 0 {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(2));
        }
        let s = st.stats();
        assert!(s.resident_tris <= per_tile * 12, "budget respected: {}", s.resident_tris);
        assert!(s.gpu_budget_limited);
        assert!(s.effective_render_distance < MAX_RENDER_DISTANCE);
        assert!(down_hit(&scene, 320.0, 320.0), "centre resident");
        assert!(!down_hit(&scene, 5.0, 5.0), "far corner dropped");

        // Moving to a corner swaps the resident set toward the new focus.
        let corner = Vec3::new(40.0, 1.7, 40.0);
        for _ in 0..600 {
            st.update(&mut scene, corner, &settings);
            if st.stats().tiles_in_flight == 0 && st.stats().loaded_this_update == 0 {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(st.stats().resident_tris <= per_tile * 12);
        assert!(down_hit(&scene, 100.0, 100.0));
        assert!(!down_hit(&scene, 620.0, 620.0));
    }

    #[test]
    fn pool_caps_refuse_instead_of_overflowing() {
        let tris = floor(256.0);
        let mut scene = RtScene::new_streaming(4);
        scene.set_static_pool_limits(1 << 16, 1 << 16); // 65536 tris = 8 tiles
        let mut st = WorldStreamer::from_static_tris(&tris);
        st.ensure_resident_near(&mut scene, Vec3::new(128.0, 0.0, 128.0), 1000.0);
        assert!(scene.static_tri_capacity() <= 1 << 16);
        assert!(scene.resident_static_tris() <= 1 << 16);
        assert!(st.stats().tiles_resident < 16);
        assert!(down_hit(&scene, 128.0, 128.0) || st.stats().tiles_resident > 0);
    }

    #[test]
    fn cache_budget_evicts_only_non_resident_tiles() {
        let tris = floor(512.0);
        let mut scene = RtScene::new_streaming(16);
        let mut st = WorldStreamer::from_static_tris(&tris);
        let tiny = StreamSettings {
            render_distance: 128.0,
            cache_budget_bytes: 1,
            ..StreamSettings::default()
        };
        st.ensure_resident_near(&mut scene, Vec3::new(256.0, 0.0, 256.0), 2000.0);
        st.update(&mut scene, Vec3::new(32.0, 0.0, 32.0), &tiny);
        let s = st.stats();
        assert_eq!(s.tiles_cached, s.tiles_resident, "only resident tiles survive a tiny budget");
        assert!(down_hit(&scene, 32.0, 32.0));
    }

    #[test]
    fn pool_grows_and_compacts_without_corrupting_tiles() {
        let tris = floor(512.0);
        let mut scene = RtScene::new_streaming(2);
        let mut st = WorldStreamer::from_static_tris(&tris);
        // Repeatedly load everything and unload most of it to fragment the pool.
        for round in 0..4 {
            st.ensure_resident_near(&mut scene, Vec3::new(256.0, 0.0, 256.0), 2000.0);
            for &(x, z) in &[(1.0, 1.0), (255.0, 300.0), (511.0, 511.0)] {
                assert!(down_hit(&scene, x, z), "round {round} at {x},{z}");
            }
            let focus = Vec3::new(32.0 + round as f32 * 128.0, 0.0, 32.0);
            st.update(
                &mut scene,
                focus,
                &StreamSettings {
                    render_distance: 128.0,
                    ..StreamSettings::default()
                },
            );
            assert!(down_hit(&scene, focus.x, focus.z));
        }
    }
}
