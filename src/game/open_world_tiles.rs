//! Turns the analytic [`OpenWorld`] into streamable ray-tracing tiles: 2 m terrain mesh,
//! water / lava surfaces, deterministic vegetation & rocks, and the Iron Spire landmark.
//! Tiles are generated on demand by `WorldStreamer` worker threads ([`OpenWorldTiles`]).

use crate::engine::mesh::{build_dead_tree, build_ice_crystal_cluster, build_obsidian_spire, build_snow_pine};
use crate::engine::props_mesh::{
    build_ancient_oak_tree, build_charred_ash_tree, build_fern_bush, build_grass_tuft_cluster,
    build_lush_pine_tree, build_mossy_boulder, build_tall_reeds, build_weeping_willow_tree,
    build_wildflower_patch,
};
use crate::engine::raytracer::RtSourceTri;
use crate::engine::renderer3d::{Triangle3D, MAT_RUSTED_IRON, MAT_EMISSIVE};
use crate::engine::terminal::Rgb;
use crate::game::open_world::{
    OpenWorld, Region, ScatterKind, ScatterObj, OW_ORIGIN_X, OW_ORIGIN_Z, OW_SEA_MARGIN, OW_SIZE,
    SCATTER_CELL, SPIRE_HEIGHT, SPIRE_ROCK_TOP, SPIRE_UV,
};
use crate::game::terrain::TerrainPatch;
use crate::game::world3d::MASK_STATIC;
use crate::game::world_stream::{TileSource, TILE_SIZE};
use glam::{Mat4, Vec3};
use std::sync::{Arc, OnceLock};

/// Terrain mesh resolution (metres per cell).
pub const TERRAIN_CELL: f32 = 2.0;
/// Coarser cells for open-sea tiles (nothing to walk on there).
const SEA_CELL: f32 = 16.0;
/// Water surface cell size.
const WATER_CELL: f32 = 4.0;

/// Streamer layer description for the open world.
pub struct OpenWorldLayer {
    pub source: Arc<dyn TileSource>,
    pub origin_x: f32,
    pub origin_z: f32,
    pub cols: usize,
    pub rows: usize,
    /// Conservative bounds per tile (`None` = nothing to render).
    pub bounds: Vec<Option<(Vec3, Vec3)>>,
}

pub struct OpenWorldTiles {
    world: Arc<OpenWorld>,
    origin_x: f32,
    origin_z: f32,
    cols: usize,
}

/// Layer covering the map plus the western sea band, tile-aligned to the scatter grid.
pub fn open_world_layer(world: Arc<OpenWorld>) -> OpenWorldLayer {
    let origin_x = OW_ORIGIN_X - OW_SEA_MARGIN;
    let origin_z = OW_ORIGIN_Z;
    let cols = ((OW_SIZE + OW_SEA_MARGIN) / TILE_SIZE).ceil() as usize;
    let rows = (OW_SIZE / TILE_SIZE).ceil() as usize;
    let tiles = OpenWorldTiles {
        world: Arc::clone(&world),
        origin_x,
        origin_z,
        cols,
    };

    // Conservative bounds from a coarse height lattice, computed on all cores.
    let n = cols * rows;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let chunk = n.div_ceil(threads);
    let mut bounds: Vec<Option<(Vec3, Vec3)>> = vec![None; n];
    std::thread::scope(|s| {
        for (ci, out) in bounds.chunks_mut(chunk).enumerate() {
            let w = &*world;
            s.spawn(move || {
                for (k, slot) in out.iter_mut().enumerate() {
                    let idx = ci * chunk + k;
                    let (x0, z0) = tile_origin(origin_x, origin_z, cols, idx);
                    let (u0, v0) = OpenWorld::to_local(x0, z0);
                    let mut lo = f32::INFINITY;
                    let mut hi = f32::NEG_INFINITY;
                    for j in 0..=6 {
                        for i in 0..=6 {
                            let u = u0 + TILE_SIZE * i as f32 / 6.0;
                            let v = v0 + TILE_SIZE * j as f32 / 6.0;
                            let h = w.height_local(u, v);
                            lo = lo.min(h);
                            hi = hi.max(h);
                            if let Some((lvl, _)) = w.water_level_local(u, v) {
                                hi = hi.max(lvl);
                            }
                        }
                    }
                    let mut max_y = hi + 26.0;
                    let spire = glam::Vec2::new(SPIRE_UV.x, SPIRE_UV.y);
                    if spire.x >= u0 - 20.0 && spire.x < u0 + TILE_SIZE + 20.0 && spire.y >= v0 - 20.0 && spire.y < v0 + TILE_SIZE + 20.0 {
                        max_y = max_y.max(SPIRE_ROCK_TOP + SPIRE_HEIGHT + 10.0);
                    }
                    *slot = Some((
                        Vec3::new(x0, lo - 6.0, z0),
                        Vec3::new(x0 + TILE_SIZE, max_y, z0 + TILE_SIZE),
                    ));
                }
            });
        }
    });

    OpenWorldLayer {
        source: Arc::new(tiles),
        origin_x,
        origin_z,
        cols,
        rows,
        bounds,
    }
}

#[inline]
fn tile_origin(origin_x: f32, origin_z: f32, cols: usize, idx: usize) -> (f32, f32) {
    let cx = (idx % cols) as f32;
    let cz = (idx / cols) as f32;
    (origin_x + cx * TILE_SIZE, origin_z + cz * TILE_SIZE)
}

impl TileSource for OpenWorldTiles {
    fn tile_tris(&self, tile: usize) -> Vec<RtSourceTri> {
        let (x0, z0) = tile_origin(self.origin_x, self.origin_z, self.cols, tile);
        build_tile(&self.world, x0, z0)
    }
    fn tri_estimate(&self, _tile: usize) -> usize {
        // Measured: ~2.1k average (terrain 2k + scatter), up to ~7k in dense forest.
        2300
    }
}

#[inline]
fn push(out: &mut Vec<RtSourceTri>, tri: Triangle3D) {
    out.push(RtSourceTri {
        tri,
        mask: MASK_STATIC,
    });
}

/// Builds every triangle of the tile whose north-west corner is world `(x0, z0)`.
pub fn build_tile(w: &OpenWorld, x0: f32, z0: f32) -> Vec<RtSourceTri> {
    let mut out = Vec::with_capacity(4096);
    let (u0, v0) = OpenWorld::to_local(x0, z0);
    let sea_tile = u0 + TILE_SIZE <= 0.0
        && !crate::game::open_world::near_isle(u0 + TILE_SIZE * 0.5, v0 + TILE_SIZE * 0.5, TILE_SIZE * 0.75)
        && w.road_distance(u0 + TILE_SIZE * 0.5, v0 + TILE_SIZE * 0.5) > TILE_SIZE;
    build_terrain(w, u0, v0, if sea_tile { SEA_CELL } else { TERRAIN_CELL }, &mut out);
    build_water(w, u0, v0, if sea_tile { SEA_CELL } else { WATER_CELL }, &mut out);
    if !sea_tile {
        build_scatter(w, u0, v0, &mut out);
        let s = SPIRE_UV;
        if s.x >= u0 && s.x < u0 + TILE_SIZE && s.y >= v0 && s.y < v0 + TILE_SIZE {
            build_spire(w, &mut out);
        }
    }
    out
}

/// Heightfield mesh; diagonal `(0,0)-(1,1)` per cell, matching [`OpenWorld::sample`].
fn build_terrain(w: &OpenWorld, u0: f32, v0: f32, cell: f32, out: &mut Vec<RtSourceTri>) {
    let n = (TILE_SIZE / cell) as usize;
    let mut hs = vec![0.0f32; (n + 1) * (n + 1)];
    for j in 0..=n {
        for i in 0..=n {
            hs[j * (n + 1) + i] = w.height_local(u0 + i as f32 * cell, v0 + j as f32 * cell);
        }
    }
    let p = |i: usize, j: usize| -> Vec3 {
        OpenWorld::to_world(u0 + i as f32 * cell, v0 + j as f32 * cell, hs[j * (n + 1) + i])
    };
    for j in 0..n {
        for i in 0..n {
            let p00 = p(i, j);
            let p10 = p(i + 1, j);
            let p01 = p(i, j + 1);
            let p11 = p(i + 1, j + 1);
            for (a, b, c) in [(p00, p11, p10), (p00, p01, p11)] {
                let nrm = (c - a).cross(b - a).normalize_or_zero();
                let nrm = if nrm.y < 0.0 { -nrm } else { nrm };
                let ctr = (a + b + c) / 3.0;
                let (cu, cv) = OpenWorld::to_local(ctr.x, ctr.z);
                let (mat, col, _) = w.surface_local(cu, cv, ctr.y, nrm);
                push(out, Triangle3D::new(a, b, c, col, mat));
            }
        }
    }
}

fn build_water(w: &OpenWorld, u0: f32, v0: f32, cell: f32, out: &mut Vec<RtSourceTri>) {
    let n = (TILE_SIZE / cell) as usize;
    for j in 0..n {
        for i in 0..n {
            let cu = u0 + (i as f32 + 0.5) * cell;
            let cv = v0 + (j as f32 + 0.5) * cell;
            let Some((level, kind)) = w.water_level_local(cu, cv) else {
                continue;
            };
            let (a_u, a_v) = (u0 + i as f32 * cell, v0 + j as f32 * cell);
            let corners = [(a_u, a_v), (a_u + cell, a_v), (a_u, a_v + cell), (a_u + cell, a_v + cell)];
            let submerged = corners
                .iter()
                .any(|&(u, v)| w.height_local(u, v) < level)
                || w.height_local(cu, cv) < level;
            if !submerged {
                continue;
            }
            // Per-corner level so rivers slope smoothly.
            let lv = |u: f32, v: f32| -> f32 {
                match w.water_level_local(u, v) {
                    Some((l, k)) if k == kind => l,
                    _ => level,
                }
            };
            let (mat, col, emissive) = OpenWorld::water_look(kind);
            let q = |k: usize| {
                let (u, v) = corners[k];
                OpenWorld::to_world(u, v, lv(u, v))
            };
            let (p00, p10, p01, p11) = (q(0), q(1), q(2), q(3));
            for (a, b, c) in [(p00, p11, p10), (p00, p01, p11)] {
                let mut t = Triangle3D::new(a, b, c, col, mat);
                t.emissive = emissive;
                push(out, t);
            }
        }
    }
}

struct Templates {
    oak: Vec<Vec<Triangle3D>>,
    pine: Vec<Vec<Triangle3D>>,
    snow_pine: Vec<Vec<Triangle3D>>,
    willow: Vec<Triangle3D>,
    charred: Vec<Triangle3D>,
    dead: Vec<Triangle3D>,
    boulder: Vec<Vec<Triangle3D>>,
    obsidian: Vec<Triangle3D>,
    crystal: Vec<Triangle3D>,
    grass: Vec<Triangle3D>,
    flowers: Vec<Triangle3D>,
    fern: Vec<Triangle3D>,
    reeds: Vec<Triangle3D>,
}

fn templates() -> &'static Templates {
    static T: OnceLock<Templates> = OnceLock::new();
    T.get_or_init(|| Templates {
        oak: (0..3)
            .map(|s| build_ancient_oak_tree(1.0, Rgb::new(54 + s as u8 * 8, 96, 44), 11 + s))
            .collect(),
        pine: vec![build_lush_pine_tree(1.0, false), build_lush_pine_tree(1.2, false)],
        snow_pine: vec![build_snow_pine(7.0), build_lush_pine_tree(1.0, true)],
        willow: build_weeping_willow_tree(1.0, Rgb::new(58, 92, 52)),
        charred: build_charred_ash_tree(1.0),
        dead: build_dead_tree(1.0),
        boulder: vec![
            build_mossy_boulder(1.4, 1.0, 1.2, Rgb::new(110, 108, 104), Rgb::new(70, 96, 56)),
            build_mossy_boulder(1.0, 0.8, 1.5, Rgb::new(104, 100, 96), Rgb::new(84, 92, 60)),
        ],
        obsidian: build_obsidian_spire(5.0, 1.0),
        crystal: build_ice_crystal_cluster(3.0, 1.0),
        grass: build_grass_tuft_cluster(1.6, 0.6, Rgb::new(86, 120, 56)),
        flowers: build_wildflower_patch(Rgb::new(200, 180, 70), Rgb::new(170, 90, 140)),
        fern: build_fern_bush(1.0, Rgb::new(52, 96, 48)),
        reeds: build_tall_reeds(1.6, Rgb::new(108, 120, 70)),
    })
}

fn instance(out: &mut Vec<RtSourceTri>, mesh: &[Triangle3D], m: Mat4) {
    for t in mesh {
        let mut tt = *t;
        tt.v = [
            m.transform_point3(t.v[0]),
            m.transform_point3(t.v[1]),
            m.transform_point3(t.v[2]),
        ];
        push(out, tt);
    }
}

fn scatter_mesh(o: &ScatterObj) -> &'static [Triangle3D] {
    let t = templates();
    let pick = |v: &'static Vec<Vec<Triangle3D>>| -> &'static [Triangle3D] { &v[o.seed as usize % v.len()] };
    match o.kind {
        ScatterKind::Oak => pick(&t.oak),
        ScatterKind::Pine => pick(&t.pine),
        ScatterKind::SnowPine => pick(&t.snow_pine),
        ScatterKind::Willow => &t.willow,
        ScatterKind::Charred => &t.charred,
        ScatterKind::DeadTree => &t.dead,
        ScatterKind::Boulder => pick(&t.boulder),
        ScatterKind::Obsidian => &t.obsidian,
        ScatterKind::IceCrystal => &t.crystal,
    }
}

fn build_scatter(w: &OpenWorld, u0: f32, v0: f32, out: &mut Vec<RtSourceTri>) {
    let n = (TILE_SIZE / SCATTER_CELL) as i32;
    let c0x = (u0 / SCATTER_CELL).round() as i32;
    let c0z = (v0 / SCATTER_CELL).round() as i32;
    let t = templates();
    for dz in 0..n {
        for dx in 0..n {
            let (cx, cz) = (c0x + dx, c0z + dz);
            if let Some(o) = w.scatter_cell(cx, cz) {
                let m = Mat4::from_translation(o.pos)
                    * Mat4::from_rotation_y(o.yaw)
                    * Mat4::from_scale(Vec3::splat(o.scale));
                instance(out, scatter_mesh(&o), m);
            }
            // Ground cover (no collision): grass, flowers, ferns, reeds.
            let r = TerrainPatch::hash2(cx, cz, 0x6C0);
            let ju = (cx as f32 + 0.2 + 0.6 * TerrainPatch::hash2(cx, cz, 0x6C1)) * SCATTER_CELL;
            let jv = (cz as f32 + 0.2 + 0.6 * TerrainPatch::hash2(cx, cz, 0x6C2)) * SCATTER_CELL;
            if !(0.0..OW_SIZE).contains(&ju) || !(0.0..OW_SIZE).contains(&jv) {
                continue;
            }
            let h = w.height_local(ju, jv);
            if w.water_level_local(ju, jv).is_some_and(|(l, _)| h < l + 0.1) {
                // Reeds grow at the waterline.
                if w.water_level_local(ju, jv).is_some_and(|(l, k)| h > l - 0.8 && k != crate::game::open_world::WaterKind::Lava) && r < 0.6 {
                    let m = Mat4::from_translation(OpenWorld::to_world(ju, jv, h));
                    instance(out, &t.reeds, m);
                }
                continue;
            }
            let region = w.region_local(ju, jv, h);
            let pick: Option<&[Triangle3D]> = match region {
                Region::Valley | Region::Capital | Region::Lake => {
                    if r < 0.28 {
                        Some(&t.grass)
                    } else if r < 0.36 {
                        Some(&t.flowers)
                    } else {
                        None
                    }
                }
                Region::Forest => (r < 0.35).then_some(&t.fern[..]),
                Region::Swamp => (r < 0.40).then_some(&t.reeds[..]),
                Region::Coast | Region::Mountain => (r < 0.12 && h < 170.0).then_some(&t.grass[..]),
                _ => None,
            };
            if let Some(mesh) = pick {
                let yaw = TerrainPatch::hash2(cx, cz, 0x6C3) * std::f32::consts::TAU;
                let m = Mat4::from_translation(OpenWorld::to_world(ju, jv, h - 0.05))
                    * Mat4::from_rotation_y(yaw);
                instance(out, mesh, m);
            }
        }
    }
}

/// The Iron Spire: a colossal half-melted iron tower on its pinnacle (landmark silhouette).
fn build_spire(w: &OpenWorld, out: &mut Vec<RtSourceTri>) {
    let base_y = w.height_local(SPIRE_UV.x, SPIRE_UV.y) - 4.0;
    let centre = OpenWorld::to_world(SPIRE_UV.x, SPIRE_UV.y, 0.0);
    let sides = 10usize;
    let rings = 14usize;
    let radius_at = |t: f32| -> f32 {
        // Wide buttressed base, slender shaft, flared crown.
        let base = 26.0 * (1.0 - t).powf(1.8) + 7.0;
        let crown = 6.0 * crate::game::open_world_tiles::smooth_bump(t, 0.9, 0.06);
        base + crown
    };
    let iron = Rgb::new(78, 64, 58);
    let melt = Rgb::new(110, 66, 40);
    let ring_pts: Vec<Vec<Vec3>> = (0..=rings)
        .map(|r| {
            let t = r as f32 / rings as f32;
            let y = base_y + t * SPIRE_HEIGHT;
            let rad = radius_at(t);
            (0..sides)
                .map(|s| {
                    let a = s as f32 / sides as f32 * std::f32::consts::TAU + t * 0.6;
                    // Melted, irregular profile.
                    let wob = 1.0 + 0.12 * ((a * 3.0 + t * 9.0).sin());
                    centre + Vec3::new(a.cos() * rad * wob, y, a.sin() * rad * wob)
                })
                .collect()
        })
        .collect();
    for r in 0..rings {
        let col = if r % 4 == 1 { melt } else { iron };
        for s in 0..sides {
            let s1 = (s + 1) % sides;
            let (a, b) = (ring_pts[r][s], ring_pts[r][s1]);
            let (c, d) = (ring_pts[r + 1][s], ring_pts[r + 1][s1]);
            push(out, Triangle3D::new(a, c, b, col, MAT_RUSTED_IRON));
            push(out, Triangle3D::new(b, c, d, col, MAT_RUSTED_IRON));
        }
    }
    // Glowing crown (visible from the whole world at dusk).
    let top = centre + Vec3::new(0.0, base_y + SPIRE_HEIGHT + 18.0, 0.0);
    for s in 0..sides {
        let s1 = (s + 1) % sides;
        let mut t = Triangle3D::new(ring_pts[rings][s], top, ring_pts[rings][s1], Rgb::new(255, 140, 60), MAT_EMISSIVE);
        t.emissive = 1.4;
        t.double_sided = true;
        push(out, t);
    }
}

#[inline]
pub(crate) fn smooth_bump(t: f32, centre: f32, width: f32) -> f32 {
    (-((t - centre) / width).powi(2)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_are_seamless_and_reasonably_sized() {
        let w = Arc::new(OpenWorld::new());
        let layer = open_world_layer(Arc::clone(&w));
        assert_eq!(layer.bounds.len(), layer.cols * layer.rows);
        // Two neighbouring land tiles share exactly the same edge heights.
        let (x0, z0) = (OW_ORIGIN_X + 832.0, OW_ORIGIN_Z + 576.0);
        let a = build_tile(&w, x0, z0);
        let b = build_tile(&w, x0 + TILE_SIZE, z0);
        let edge = |tris: &[RtSourceTri], x: f32| -> Vec<(i32, i32)> {
            let mut v: Vec<(i32, i32)> = tris
                .iter()
                .flat_map(|t| t.tri.v)
                .filter(|p| (p.x - x).abs() < 1e-3 && p.y > -50.0)
                .map(|p| ((p.z * 100.0).round() as i32, (p.y * 100.0).round() as i32))
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let ea: Vec<_> = edge(&a, x0 + TILE_SIZE).into_iter().filter(|&(z, _)| z % 200 == 0).collect();
        let eb: Vec<_> = edge(&b, x0 + TILE_SIZE).into_iter().filter(|&(z, _)| z % 200 == 0).collect();
        assert!(!ea.is_empty());
        for p in &ea[..ea.len().min(20)] {
            assert!(eb.contains(p), "edge vertex {p:?} missing on neighbour");
        }
        // Budget sanity: a forest tile stays well under 100k triangles.
        let forest = build_tile(&w, OW_ORIGIN_X + 320.0, OW_ORIGIN_Z + 640.0);
        assert!(forest.len() > 3000 && forest.len() < 100_000, "forest tile {}", forest.len());
        // Every tile's geometry is inside its declared bounds.
        for (x, z) in [(x0, z0), (OW_ORIGIN_X + 320.0, OW_ORIGIN_Z + 640.0)] {
            let idx = (((z - layer.origin_z) / TILE_SIZE) as usize) * layer.cols
                + ((x - layer.origin_x) / TILE_SIZE) as usize;
            let (lo, hi) = layer.bounds[idx].unwrap();
            for t in build_tile(&w, x, z) {
                for p in t.tri.v {
                    assert!(p.y >= lo.y - 0.01 && p.y <= hi.y + 0.01, "y {} outside {}..{}", p.y, lo.y, hi.y);
                }
            }
        }
    }
}
