//! Procedural open world (Phase B of `docs/PLAN_MONDE.md`): a continuous 2 km x 2 km landscape
//! generated from analytic region masks, fBm relief, carved rivers, graded roads and lakes.
//!
//! Everything here is a pure function of `(x, z)`, so the same terrain feeds three consumers
//! without storing a heightmap:
//! - tile meshing for the ray tracer (`open_world_tiles`, streamed by `WorldStreamer`);
//! - player physics (`World3D::sample_ground_normal_range` and friends call [`OpenWorld::sample`]);
//! - scatter colliders (trees, boulders) regenerated on demand around actors.
//!
//! The open world sits beside the legacy world (far east of it) so the existing game keeps
//! working while later phases move content over. Layout in local coordinates `(u, v)`, metres,
//! `u` = west -> east, `v` = north -> south, both in `[0, 2048]`:
//!
//! ```text
//!   north: Mont Hiemal (Pantheon summit 700,140)            NE: Croc-de-Givre tundra + glacier
//!   west: Whispering Woods, sea cliffs     centre: Ashenvale valley, river, lake   east: Iron plateau
//!   SW: Mirewatch swamp     S: Aurelia plateau, Iron Spire rock, ash lands     SE: Ashcrown caldera
//! ```

use crate::engine::renderer3d::{
    MAT_COBBLE_ROAD, MAT_CRACKED_STONE, MAT_DIRT_PATH, MAT_GRASS, MAT_ICE, MAT_LAVA,
    MAT_MOSSY_STONE, MAT_SCORCHED_STONE, MAT_SNOW, MAT_STONE, MAT_VOLCANIC_BASALT, MAT_WATER,
    MAT_WET_STONE,
};
use crate::engine::terminal::Rgb;
use crate::game::terrain::{TerrainPatch, WallCylinder};
use crate::game::world3d::ZoneId;
use glam::{Vec2, Vec3};

/// World-space position of local `(0, 0)` (north-west corner). Far enough east of the legacy
/// world that neither is within the other's maximum render distance.
/// Flat building pad in local coordinates: terrain inside `[min, max]` is levelled to
/// `height - 0.3` (floors sit at `height`), blending back to nature over `margin` metres.
#[derive(Debug, Clone, Copy)]
pub struct BuildSite {
    pub name: &'static str,
    pub min: Vec2,
    pub max: Vec2,
    pub height: f32,
    pub margin: f32,
    /// Built over water on purpose (stilt village, lake island): no dryness check.
    pub wet: bool,
}

/// Open-world site to level at world creation: centre and half extents in local `(u, v)`,
/// floor height (`None` = the natural height at the centre).
#[derive(Debug, Clone, Copy)]
pub struct SiteSpec {
    pub name: &'static str,
    pub center: (f32, f32),
    pub half: (f32, f32),
    pub height: Option<f32>,
    pub margin: f32,
    pub wet: bool,
}

const fn site(name: &'static str, cu: f32, cv: f32, hu: f32, hv: f32, height: Option<f32>, margin: f32, wet: bool) -> SiteSpec {
    SiteSpec { name, center: (cu, cv), half: (hu, hv), height, margin, wet }
}

/// Every settlement, dungeon and castle pad of phases D-H (see `world_regions`).
pub const SITE_SPECS: &[SiteSpec] = &[
    // Phase D: Ashenvale valley.
    site("Ashenvale", 950.0, 585.0, 46.0, 34.0, None, 24.0, false),
    site("Ashenvale East Mill", 1062.0, 630.0, 10.0, 10.0, None, 12.0, false),
    site("Ashenvale South Mill", 900.0, 720.0, 10.0, 10.0, None, 12.0, false),
    site("Valley Watchtower", 1100.0, 598.0, 7.0, 7.0, None, 10.0, false),
    site("Ashenvale Cisterns", 1040.0, 560.0, 24.0, 20.0, None, 16.0, false),
    site("Black Ford Fort", 1240.0, 840.0, 30.0, 24.0, None, 20.0, false),
    site("Aqueduct Sluices", 780.0, 830.0, 20.0, 16.0, None, 14.0, false),
    // Phase F: the two signature castles.
    site("Frost Citadel", 1700.0, 360.0, 52.0, 44.0, None, 26.0, false),
    site("Ashcrown Rim Gate", 1538.0, 1572.0, 10.0, 10.0, None, 12.0, false),
    site("Ashcrown Fortress", 1720.0, 1760.0, 40.0, 40.0, Some(150.0), 6.0, true),
    // Phase G: the rest of the world.
    site("World Tree", 330.0, 700.0, 28.0, 28.0, None, 18.0, false),
    site("Woodcutters' Camp", 480.0, 680.0, 16.0, 14.0, None, 14.0, false),
    site("Greystone Hamlet", 312.0, 862.0, 32.0, 25.0, None, 14.0, false),
    site("Oblivion Prison", 290.0, 930.0, 16.0, 16.0, None, 14.0, false),
    site("Greystone Lighthouse", 290.0, 1000.0, 14.0, 14.0, None, 14.0, false),
    site("Ghost Ship", 250.0, 1130.0, 20.0, 8.0, Some(4.0), 10.0, true),
    site("Mirewatch", 420.0, 1330.0, 34.0, 26.0, Some(5.5), 10.0, true),
    site("Root Barrow", 330.0, 1460.0, 22.0, 18.0, Some(5.5), 10.0, true),
    site("Rotting Gardens", 520.0, 1450.0, 24.0, 20.0, Some(5.5), 10.0, true),
    site("Viaduct North Pier", 960.0, 880.0, 8.0, 8.0, None, 10.0, false),
    site("Sunken Cathedral", 960.0, 1085.0, 26.0, 34.0, Some(25.0), 6.0, true),
    site("Ironhearth", 1700.0, 1000.0, 34.0, 28.0, None, 20.0, false),
    site("Noirfer Mines", 1810.0, 930.0, 24.0, 20.0, None, 16.0, false),
    site("Clockwork Belfry", 1640.0, 1120.0, 20.0, 20.0, None, 16.0, false),
    site("Aurelia", 945.0, 1525.0, 70.0, 70.0, Some(CAPITAL_HEIGHT), 10.0, false),
    site("Ash Coliseum", 1250.0, 1720.0, 30.0, 30.0, None, 18.0, false),
    site("Vesper Manor", 700.0, 1640.0, 24.0, 20.0, None, 16.0, false),
    site("High Star Observatory", 880.0, 230.0, 14.0, 14.0, None, 14.0, false),
    site("Fang Abyss", 1500.0, 520.0, 20.0, 16.0, None, 14.0, false),
    site("Ember Trench", 1350.0, 1800.0, 24.0, 16.0, None, 14.0, false),
    // Phase H: the Iron Spire.
    site("Spire Base", 1265.0, 1196.0, 10.0, 8.0, None, 10.0, false),
    site("Iron Spire", 1265.0, 1290.0, 20.0, 20.0, Some(SPIRE_ROCK_TOP), 4.0, false),
    // The Drowned Isle.
    // (Pads in the sea band are `wet`: the sea level covers the whole band, dry or not.)
    site("Drowned Isle Chapel", -255.0, 1175.0, 12.0, 10.0, None, 12.0, true),
    site("Bram's Hut", -170.0, 1215.0, 6.0, 6.0, None, 8.0, true),
    // Hollowmere Manor, the haunted house in the western woods.
    site("Hollowmere Manor", 545.0, 985.0, 38.0, 33.0, None, 16.0, false),
];

/// Monastery of Hautcol pad (pilgrim path hairpin, east gate on the road).
pub const SITE_HAUTCOL: BuildSite = BuildSite {
    name: "Hautcol",
    min: Vec2::new(586.0, 278.0),
    max: Vec2::new(640.0, 318.0),
    height: 150.0,
    margin: 22.0,
    wet: false,
};
/// Fort of the Pass pad (the pilgrim path runs through it, north gate -> south gate).
pub const SITE_PASS_FORT: BuildSite = BuildSite {
    name: "Fort of the Pass",
    min: Vec2::new(760.0, 463.0),
    max: Vec2::new(840.0, 527.0),
    height: 64.0,
    margin: 26.0,
    wet: false,
};
pub const BUILD_SITES: [BuildSite; 2] = [SITE_HAUTCOL, SITE_PASS_FORT];

impl BuildSite {
    /// Distance from local `p` to the pad rectangle (0 inside).
    #[inline]
    pub fn dist(&self, p: Vec2) -> f32 {
        let d = (self.min - p).max(p - self.max).max(Vec2::ZERO);
        d.length()
    }
}

/// Set by `--open-world`: new games (and benches) start on the Pantheon summit of the
/// procedural open world instead of the legacy Ashen Sanctuary.
pub static START_IN_OPEN_WORLD: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[inline]
pub fn start_in_open_world() -> bool {
    START_IN_OPEN_WORLD.load(std::sync::atomic::Ordering::Relaxed)
}

pub const OW_ORIGIN_X: f32 = 6144.0;
pub const OW_ORIGIN_Z: f32 = -1024.0;
pub const OW_SIZE: f32 = 2048.0;
/// Extra band of open sea generated west of the map so the horizon is water, not a cut.
pub const OW_SEA_MARGIN: f32 = 768.0;
pub const SEA_LEVEL: f32 = 0.0;
pub const LAKE_LEVEL: f32 = 22.0;
pub const SWAMP_LEVEL: f32 = 3.0;
pub const LAVA_LEVEL: f32 = 60.0;
pub const LAVA_DPS: f32 = 85.0;

/// Pantheon summit plateau (start of the game in the plan).
pub const SUMMIT_UV: Vec2 = Vec2::new(700.0, 140.0);
pub const SUMMIT_HEIGHT: f32 = 262.0;
pub const SUMMIT_RADIUS: f32 = 42.0;
/// Floor of the Pantheon of the Mirror: a 3.5 m stone podium on the summit plateau.
pub const PANTHEON_FLOOR: f32 = SUMMIT_HEIGHT + 3.5;
/// Iron Spire rock (central landmark).
pub const SPIRE_UV: Vec2 = Vec2::new(1265.0, 1290.0);
pub const SPIRE_ROCK_TOP: f32 = 150.0;
pub const SPIRE_HEIGHT: f32 = 340.0;
/// Ashcrown caldera.
pub const CALDERA_UV: Vec2 = Vec2::new(1720.0, 1760.0);
/// Aurelia plateau.
pub const CAPITAL_UV: Vec2 = Vec2::new(985.0, 1520.0);
pub const CAPITAL_HEIGHT: f32 = 78.0;
/// The Drowned Isle, out in the western sea (reached by the Tidewalk sandbar).
pub const ISLE_UV: Vec2 = Vec2::new(-300.0, 1160.0);
pub const ISLE_RADIUS: f32 = 200.0;

/// Scatter grid cell (one tree / rock at most per cell).
pub const SCATTER_CELL: f32 = 8.0;

const SEED: u64 = 0xA5_1AD_1E0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    Summit,
    Mountain,
    Valley,
    Forest,
    Coast,
    Swamp,
    Lake,
    IronPlateau,
    Tundra,
    Capital,
    SpireRock,
    AshLands,
    Caldera,
}

impl Region {
    pub const ALL: [Region; 13] = [
        Region::Summit,
        Region::Mountain,
        Region::Valley,
        Region::Forest,
        Region::Coast,
        Region::Swamp,
        Region::Lake,
        Region::IronPlateau,
        Region::Tundra,
        Region::Capital,
        Region::SpireRock,
        Region::AshLands,
        Region::Caldera,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Region::Summit => "Pantheon Summit",
            Region::Mountain => "Mont Hiemal",
            Region::Valley => "Ashenvale Valley",
            Region::Forest => "Whispering Woods",
            Region::Coast => "Shipwreck Coast",
            Region::Swamp => "Mirewatch Marsh",
            Region::Lake => "Sunken Basin Lake",
            Region::IronPlateau => "Iron Plateau",
            Region::Tundra => "Frostfang Tundra",
            Region::Capital => "Aurelia Plateau",
            Region::SpireRock => "Iron Spire",
            Region::AshLands => "Ashen Wastes",
            Region::Caldera => "Ashcrown Caldera",
        }
    }

    /// Legacy zone used for audio, HUD and gameplay hooks until the plan's later phases add
    /// dedicated zones. Atmosphere does NOT come from it (see [`OpenWorld::atmosphere`]).
    pub const fn zone(self) -> ZoneId {
        match self {
            Region::Summit => ZoneId::PantheonMirror,
            Region::Mountain => ZoneId::FrostpeakOverlook,
            Region::Valley => ZoneId::AshenvaleTown,
            Region::Forest => ZoneId::WhisperingWoods,
            Region::Coast => ZoneId::WindsweptGraveyard,
            Region::Swamp => ZoneId::MirewatchHamlet,
            Region::Lake => ZoneId::SunkenBasin,
            Region::IronPlateau => ZoneId::IronhearthCamp,
            Region::Tundra => ZoneId::FrostfangAbyss,
            Region::Capital => ZoneId::GrandViaduct,
            Region::SpireRock => ZoneId::GrandViaduct,
            Region::AshLands => ZoneId::CinderTrench,
            Region::Caldera => ZoneId::CalderaCastle,
        }
    }

    /// `(ambient, fog colour, fog density, height fog (base_y, falloff, density, colour))`.
    fn atmosphere(self) -> (f32, [f32; 3], f32, (f32, f32, f32, [f32; 3])) {
        match self {
            Region::Summit => (0.40, [30.0, 38.0, 54.0], 0.0016, (150.0, 0.05, 0.010, [52.0, 60.0, 78.0])),
            Region::Mountain => (0.38, [28.0, 35.0, 50.0], 0.0022, (120.0, 0.05, 0.012, [50.0, 58.0, 76.0])),
            Region::Valley => (0.36, [30.0, 30.0, 34.0], 0.0026, (40.0, 0.08, 0.010, [46.0, 44.0, 44.0])),
            Region::Forest => (0.28, [16.0, 26.0, 22.0], 0.0062, (45.0, 0.12, 0.020, [24.0, 40.0, 32.0])),
            Region::Coast => (0.32, [26.0, 32.0, 40.0], 0.0040, (6.0, 0.10, 0.018, [40.0, 50.0, 62.0])),
            Region::Swamp => (0.26, [18.0, 26.0, 20.0], 0.0085, (4.0, 0.20, 0.034, [30.0, 44.0, 30.0])),
            Region::Lake => (0.35, [24.0, 30.0, 40.0], 0.0028, (24.0, 0.10, 0.014, [36.0, 46.0, 60.0])),
            Region::IronPlateau => (0.31, [34.0, 24.0, 18.0], 0.0042, (80.0, 0.08, 0.012, [56.0, 38.0, 28.0])),
            Region::Tundra => (0.37, [36.0, 42.0, 54.0], 0.0070, (100.0, 0.06, 0.024, [62.0, 70.0, 86.0])),
            Region::Capital => (0.36, [34.0, 30.0, 24.0], 0.0026, (70.0, 0.08, 0.010, [52.0, 46.0, 34.0])),
            Region::SpireRock => (0.30, [28.0, 24.0, 22.0], 0.0034, (60.0, 0.06, 0.012, [44.0, 36.0, 32.0])),
            Region::AshLands => (0.27, [36.0, 18.0, 12.0], 0.0060, (40.0, 0.10, 0.020, [60.0, 30.0, 18.0])),
            Region::Caldera => (0.30, [46.0, 18.0, 8.0], 0.0075, (70.0, 0.08, 0.026, [84.0, 34.0, 12.0])),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WaterKind {
    Sea,
    Lake,
    River,
    Swamp,
    Lava,
}

#[derive(Debug, Clone, Copy)]
pub struct TerrainSample {
    pub height: f32,
    pub normal: Vec3,
    pub region: Region,
    pub material: u8,
    pub color: Rgb,
}

/// Blended atmosphere at a point (smooth across region borders).
#[derive(Debug, Clone, Copy)]
pub struct Atmosphere {
    pub ambient: f32,
    pub fog_color: Rgb,
    pub fog_density: f32,
    pub height_fog: (f32, f32, f32, Rgb),
    pub region: Region,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScatterKind {
    Oak,
    Pine,
    SnowPine,
    Willow,
    Charred,
    DeadTree,
    Boulder,
    Obsidian,
    IceCrystal,
}

impl ScatterKind {
    /// `(collider radius, collider height)` at scale 1.
    pub const fn collider(self) -> (f32, f32) {
        match self {
            ScatterKind::Oak => (0.55, 6.0),
            ScatterKind::Pine | ScatterKind::SnowPine => (0.45, 7.0),
            ScatterKind::Willow => (0.6, 5.0),
            ScatterKind::Charred | ScatterKind::DeadTree => (0.4, 5.0),
            ScatterKind::Boulder => (1.3, 2.2),
            ScatterKind::Obsidian => (1.1, 6.0),
            ScatterKind::IceCrystal => (1.0, 3.5),
        }
    }
}

/// One deterministic scatter object (tree, boulder, crystal) of an 8 m scatter cell.
#[derive(Debug, Clone, Copy)]
pub struct ScatterObj {
    pub pos: Vec3,
    pub kind: ScatterKind,
    pub scale: f32,
    pub yaw: f32,
    pub seed: u32,
}

impl ScatterObj {
    pub fn collider(&self) -> WallCylinder {
        let (r, h) = self.kind.collider();
        WallCylinder {
            center_xz: Vec2::new(self.pos.x, self.pos.z),
            radius: r * self.scale,
            min_y: self.pos.y - 0.5,
            max_y: self.pos.y + h * self.scale,
            blocks_camera_only: false,
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
            blocks_while_wall_intact: None,
        }
    }
}

/// A graded road: control points in local `(u, v)`; heights are sampled from the raw terrain
/// once and interpolated, so roads cut and fill smoothly through hills (switchbacks included).
struct Road {
    pts: Vec<Vec2>,
    heights: Vec<f32>,
    half_width: f32,
    paved: bool,
}

/// River polyline in local coordinates with its design water level per point.
struct River {
    pts: Vec<Vec2>,
    levels: Vec<f32>,
}

pub struct OpenWorld {
    roads: Vec<Road>,
    river: River,
    /// Levelled building pads (Mont Hiemal + [`SITE_SPECS`]).
    sites: Vec<BuildSite>,
}

/// Whether local `(u, v)` lies within `margin` of the Drowned Isle's outline.
pub fn near_isle(u: f32, v: f32, margin: f32) -> bool {
    Vec2::new(u, v).distance(ISLE_UV) < ISLE_RADIUS * 1.35 + margin
}

/// Terrain of the Drowned Isle merged into height `h`: beaches, a wooded hill, and sea
/// cliffs on its western face.
fn isle_height(u: f32, v: f32, h: f32) -> f32 {
    let d = Vec2::new(u, v).distance(ISLE_UV);
    if d > ISLE_RADIUS * 1.35 {
        return h;
    }
    let a = (v - ISLE_UV.y).atan2(u - ISLE_UV.x);
    let r = ISLE_RADIUS * (1.0 + 0.14 * (a * 3.0 + 0.7).sin() + 0.08 * (a * 5.0).cos()) + 22.0 * fbm(u, v, 0.01, 2, 40);
    let rn = d / r;
    let base = -16.0 + 22.0 * smoothstep(1.0, 0.72, rn);
    let hill = 28.0 * smoothstep(0.62, 0.12, rn) * (0.75 + 0.25 * fbm(u, v, 0.012, 3, 41));
    let rough = 2.2 * fbm(u, v, 0.04, 2, 42) * smoothstep(0.95, 0.7, rn);
    let west = smoothstep(0.0, -0.8, (u - ISLE_UV.x) / r);
    let cliff = 12.0 * west * smoothstep(0.92, 0.7, rn);
    h.max(base + hill + rough + cliff)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn fbm(u: f32, v: f32, freq: f32, oct: u32, salt: u64) -> f32 {
    TerrainPatch::fbm2(u, v, freq, oct, SEED ^ salt)
}

/// Ridged noise in `[0, 1]` (sharp crests for mountains).
#[inline]
fn ridged(u: f32, v: f32, freq: f32, oct: u32, salt: u64) -> f32 {
    let n = fbm(u, v, freq, oct, salt);
    let r = 1.0 - n.abs();
    r * r
}

#[inline]
fn hash01(ix: i32, iz: i32, salt: u64) -> f32 {
    TerrainPatch::hash2(ix, iz, SEED ^ salt)
}

/// Soft elliptical mask: 1 inside, 0 outside, `edge` = relative falloff width.
#[inline]
fn ellipse(u: f32, v: f32, c: Vec2, r: Vec2, edge: f32) -> f32 {
    let d = (((u - c.x) / r.x).powi(2) + ((v - c.y) / r.y).powi(2)).sqrt();
    smoothstep(1.0, 1.0 - edge, d)
}

/// Distance from `p` to polyline `pts`, plus the segment index and parameter of the closest point.
/// Smooth minimum (blend width `k`).
#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    0.5 * (a + b - ((a - b) * (a - b) + k * k).sqrt())
}

/// Cheap reject before scanning the (dense) river polyline.
#[inline]
fn river_bounds(p: Vec2) -> bool {
    p.x > 570.0 && p.x < 960.0 && p.y > 270.0 && p.y < 980.0
}

fn polyline_dist(p: Vec2, pts: &[Vec2]) -> (f32, usize, f32) {
    let mut best = (f32::INFINITY, 0usize, 0.0f32);
    for i in 0..pts.len().saturating_sub(1) {
        let a = pts[i];
        let b = pts[i + 1];
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let d = p.distance(a + ab * t);
        if d < best.0 {
            best = (d, i, t);
        }
    }
    best
}

/// Region weights that do not depend on height (used by the relief itself).
struct Masks {
    mountain: f32,
    summit: f32,
    tundra: f32,
    glacier: f32,
    forest: f32,
    sea: f32,
    swamp: f32,
    lake: f32,
    plateau: f32,
    capital: f32,
    spire: f32,
    ash: f32,
    caldera_r: f32,
    border: f32,
}

impl OpenWorld {
    pub fn new() -> Self {
        let mut w = Self {
            roads: Vec::new(),
            river: River {
                pts: Vec::new(),
                levels: Vec::new(),
            },
            sites: BUILD_SITES.to_vec(),
        };
        let mk = |pts: &[(f32, f32)]| pts.iter().map(|&(a, b)| Vec2::new(a, b)).collect::<Vec<_>>();

        // River Cendree: mountain foot -> lake.
        let rpts = mk(&[
            (600.0, 300.0),
            (640.0, 420.0),
            (720.0, 540.0),
            (800.0, 660.0),
            (850.0, 780.0),
            (900.0, 880.0),
            (930.0, 950.0),
        ]);
        // Densify so the water level follows the ground closely between control points.
        let mut dense = Vec::new();
        for seg in rpts.windows(2) {
            let steps = (seg[0].distance(seg[1]) / 6.0).ceil().max(1.0) as usize;
            for k in 0..steps {
                dense.push(seg[0].lerp(seg[1], k as f32 / steps as f32));
            }
        }
        dense.push(*rpts.last().unwrap());
        let rpts = dense;
        let n = rpts.len();
        // The surface stays below the lowest ground across the channel (centre and both
        // banks), so the river never floats over the land beside it.
        let mut levels: Vec<f32> = (0..n)
            .map(|i| {
                let a = rpts[i.saturating_sub(1)];
                let b = rpts[(i + 1).min(n - 1)];
                let dir = (b - a).normalize_or_zero();
                let side = Vec2::new(-dir.y, dir.x);
                let p = rpts[i];
                [p, p + side * 10.0, p - side * 10.0, p + side * 5.0, p - side * 5.0]
                    .iter()
                    .map(|q| w.raw_height(q.x, q.y))
                    .fold(f32::INFINITY, f32::min)
                    - 1.2
            })
            .collect();
        // Water only flows downhill.
        for i in 1..n {
            levels[i] = levels[i].min(levels[i - 1]);
        }
        w.river = River { pts: rpts, levels };

        let road_defs: [(&[(f32, f32)], f32, bool); 9] = [
            // Pilgrim path: summit switchbacks down to the monastery hairpin, through the Fort
            // of the Pass (north gate -> south gate) and on to the valley.
            (
                &[
                    (700.0, 182.0),
                    (775.0, 205.0),
                    (650.0, 232.0),
                    (785.0, 262.0),
                    (640.0, 296.0),
                    (760.0, 335.0),
                    (690.0, 380.0),
                    (760.0, 450.0),
                    (771.0, 463.0),
                    // Fort of the Pass: north gate -> barbican -> inner portcullis -> ward ->
                    // south gate (see `world_hiemal`).
                    (796.0, 481.0),
                    (805.0, 527.0),
                    (850.0, 560.0),
                ],
                2.6,
                false,
            ),
            // Valley king's road: Ashenvale -> lake north shore -> capital.
            (
                &[
                    (850.0, 560.0),
                    (1000.0, 700.0),
                    (1150.0, 880.0),
                    (1230.0, 1060.0),
                    (1180.0, 1250.0),
                    (1080.0, 1370.0),
                    (1000.0, 1430.0),
                ],
                3.4,
                true,
            ),
            // West road into the woods and the coast.
            (
                &[(850.0, 560.0), (700.0, 620.0), (520.0, 700.0), (360.0, 760.0), (250.0, 820.0)],
                2.4,
                false,
            ),
            // East road to the iron plateau and the tundra pass.
            (
                &[
                    (1000.0, 700.0),
                    (1200.0, 690.0),
                    (1400.0, 760.0),
                    (1560.0, 880.0),
                    (1680.0, 960.0),
                ],
                2.8,
                false,
            ),
            // South road from the capital through the ash lands, then switchbacks up the
            // Ashcrown cone to the crater rim.
            (
                &[
                    (1000.0, 1430.0),
                    (1150.0, 1600.0),
                    (1311.0, 1666.0),
                    (1452.0, 1519.0),
                    (1435.0, 1639.0),
                    (1538.0, 1572.0),
                ],
                2.6,
                false,
            ),
            // Marsh road: capital west gate -> Beggars' Field -> Mirewatch.
            (
                &[(1000.0, 1430.0), (900.0, 1442.0), (800.0, 1452.0), (700.0, 1432.0), (600.0, 1400.0), (500.0, 1362.0), (452.0, 1340.0)],
                2.4,
                false,
            ),
            // Tundra road: east road -> around the Fang Abyss -> Frost Citadel gate.
            (
                &[(1400.0, 760.0), (1460.0, 650.0), (1560.0, 575.0), (1595.0, 480.0), (1650.0, 428.0), (1700.0, 414.0)],
                2.4,
                false,
            ),
            // Plateau lane: Ironhearth -> Clockwork Belfry door.
            (&[(1700.0, 1000.0), (1668.0, 1050.0), (1641.0, 1090.0)], 2.2, false),
            // The Tidewalk: a sandbar from Mirewatch across the sea to the Drowned Isle.
            (&[(384.0, 1300.0), (300.0, 1292.0), (200.0, 1284.0), (90.0, 1268.0), (-30.0, 1242.0), (-130.0, 1214.0), (-165.0, 1205.0)], 2.6, false),
        ];
        for (pts, half_width, paved) in road_defs {
            let pts = mk(pts);
            let heights = pts.iter().map(|p| w.raw_height(p.x, p.y)).collect();
            w.roads.push(Road {
                pts,
                heights,
                half_width,
                paved,
            });
        }
        // Pilgrim path: graded by arc length between pinned heights (summit plateau, the
        // monastery pad, the fort pad, the valley crossroads), so every leg is even.
        {
            let r = &mut w.roads[0];
            let n = r.pts.len();
            let mut acc = vec![0.0f32; n];
            for k in 1..n {
                acc[k] = acc[k - 1] + r.pts[k].distance(r.pts[k - 1]);
            }
            let pins: [(usize, f32); 7] = [
                (0, SUMMIT_HEIGHT),
                (4, SITE_HAUTCOL.height),
                (7, SITE_PASS_FORT.height + 2.0),
                (8, SITE_PASS_FORT.height),
                (9, SITE_PASS_FORT.height),
                (10, SITE_PASS_FORT.height),
                (n - 1, r.heights[n - 1]),
            ];
            for win in pins.windows(2) {
                let ((ia, ha), (ib, hb)) = (win[0], win[1]);
                for k in ia..=ib {
                    let t = (acc[k] - acc[ia]) / (acc[ib] - acc[ia]).max(1e-3);
                    r.heights[k] = ha + (hb - ha) * t;
                }
            }
        }
        // The Tidewalk rides just above the sea, rising from Mirewatch.
        {
            let r = &mut w.roads[8];
            let start = r.heights[0];
            for (k, h) in r.heights.iter_mut().enumerate() {
                *h = if k == 0 { start } else { 1.1 + 0.25 * (k % 2) as f32 };
            }
            r.heights[1] = (start + 1.2) * 0.5;
            let last = r.heights.len() - 1;
            let end = r.pts[last];
            r.heights[last] = isle_height(end.x, end.y, 1.4);
        }
        for spec in SITE_SPECS {
            let (cu, cv) = spec.center;
            let height = spec.height.unwrap_or_else(|| w.height_local(cu, cv) + 0.3);
            w.sites.push(BuildSite {
                name: spec.name,
                min: Vec2::new(cu - spec.half.0, cv - spec.half.1),
                max: Vec2::new(cu + spec.half.0, cv + spec.half.1),
                height,
                margin: spec.margin,
                wet: spec.wet,
            });
        }
        w
    }

    /// Levelled pads (Mont Hiemal first, then [`SITE_SPECS`] in order).
    pub fn sites(&self) -> &[BuildSite] {
        &self.sites
    }

    /// The pad named `name` (panics if unknown: names come from [`SITE_SPECS`]).
    pub fn site(&self, name: &str) -> BuildSite {
        *self.sites.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("unknown site {name}"))
    }

    // ------------------------------------------------------------------ coordinates

    #[inline]
    pub fn to_local(x: f32, z: f32) -> (f32, f32) {
        (x - OW_ORIGIN_X, z - OW_ORIGIN_Z)
    }

    #[inline]
    pub fn to_world(u: f32, v: f32, y: f32) -> Vec3 {
        Vec3::new(u + OW_ORIGIN_X, y, v + OW_ORIGIN_Z)
    }

    /// Road centre lines (local `(u, v)`) with their half widths.
    pub fn road_polylines(&self) -> Vec<(Vec<Vec2>, f32)> {
        self.roads.iter().map(|r| (r.pts.clone(), r.half_width)).collect()
    }

    /// Distance from local `(u, v)` to the nearest road centre line.
    pub fn road_distance(&self, u: f32, v: f32) -> f32 {
        let p = Vec2::new(u, v);
        self.roads.iter().map(|r| polyline_dist(p, &r.pts).0).fold(f32::INFINITY, f32::min)
    }

    /// Whether world `(x, z)` belongs to the open world (map + western sea band).
    #[inline]
    pub fn contains_xz(x: f32, z: f32) -> bool {
        let (u, v) = Self::to_local(x, z);
        (-OW_SEA_MARGIN..=OW_SIZE).contains(&u) && (0.0..=OW_SIZE).contains(&v)
    }

    /// Spawn point on the Pantheon parvis (podium floor, south of the rotunda).
    pub fn spawn_point(&self) -> Vec3 {
        Self::to_world(SUMMIT_UV.x, SUMMIT_UV.y + 22.0, PANTHEON_FLOOR + 0.05)
    }

    /// Main pilgrimage route as world-space waypoints on the road surface:
    /// Pantheon summit -> pilgrim switchbacks -> valley -> capital -> Ashcrown caldera rim.
    pub fn main_route(&self) -> Vec<Vec3> {
        let mut out = vec![self.spawn_point()];
        for ri in [0usize, 1, 4] {
            for p in &self.roads[ri].pts {
                let w = Self::to_world(p.x, p.y, self.height_local(p.x, p.y));
                if out.last().map_or(true, |l| l.distance(w) > 1.0) {
                    out.push(w);
                }
            }
        }
        out
    }

    /// Named landmarks (debug teleports / tests): `(name, world position)`.
    pub fn landmarks(&self) -> Vec<(&'static str, Vec3)> {
        let pts: [(&str, f32, f32); 14] = [
            ("Pantheon summit", SUMMIT_UV.x, SUMMIT_UV.y + 22.0),
            ("Pilgrim path switchbacks", 715.0, 300.0),
            ("Hautcol monastery gate", 645.0, 296.0),
            ("Fort of the Pass north gate", 771.0, 456.0),
            ("Ashenvale valley crossroads", 850.0, 560.0),
            ("River Cendree ford", 800.0, 660.0),
            ("Sunken Basin lake shore", 1000.0, 870.0),
            ("Whispering Woods", 330.0, 640.0),
            ("Shipwreck Coast cliffs", 300.0, 1000.0),
            ("Mirewatch marsh", 420.0, 1330.0),
            ("Iron plateau", 1680.0, 960.0),
            ("Frostfang tundra", 1650.0, 420.0),
            ("Aurelia plateau", CAPITAL_UV.x, CAPITAL_UV.y),
            ("Ashcrown caldera rim", 1538.0, 1572.0),
        ];
        pts.iter()
            .map(|&(n, u, v)| {
                // The Pantheon parvis stands on its podium, above the natural plateau.
                let on_podium = Vec2::new(u, v).distance(SUMMIT_UV) < SUMMIT_RADIUS - 6.0;
                let y = if on_podium { PANTHEON_FLOOR } else { self.height_local(u, v) };
                (n, Self::to_world(u, v, y + 0.05))
            })
            .collect()
    }

    // ------------------------------------------------------------------ relief

    fn masks(u: f32, v: f32) -> Masks {
        let ridge_v = 150.0 + 45.0 * (u * 0.0045).sin() + 20.0 * fbm(u, 0.0, 0.004, 2, 1);
        let mountain = (-((v - ridge_v) / 175.0).powi(2)).exp() * smoothstep(1650.0, 1350.0, u);
        let summit = (-(Vec2::new(u, v).distance(SUMMIT_UV) / 150.0).powi(2)).exp();
        let tundra = smoothstep(1250.0, 1480.0, u + 60.0 * fbm(u, v, 0.006, 2, 2))
            * smoothstep(820.0, 620.0, v + 60.0 * fbm(u, v, 0.006, 2, 3));
        let glacier = (-(Vec2::new(u, v).distance(Vec2::new(1760.0, 330.0)) / 170.0).powi(2)).exp();
        let forest = ellipse(u, v, Vec2::new(330.0, 700.0), Vec2::new(300.0, 340.0), 0.35);
        let coast_noise = 45.0 * fbm(u, v, 0.008, 3, 4);
        let sea = smoothstep(205.0, 160.0, u + coast_noise);
        let swamp = ellipse(u, v, Vec2::new(400.0, 1360.0), Vec2::new(310.0, 240.0), 0.30);
        let lake_noise = 0.08 * fbm(u, v, 0.012, 3, 5);
        let lake = ellipse(u, v, Vec2::new(960.0, 1080.0), Vec2::new(250.0 * (1.0 + lake_noise), 165.0), 0.25);
        let plateau = ellipse(u, v, Vec2::new(1700.0, 1030.0), Vec2::new(330.0, 290.0), 0.22);
        let capital = smoothstep(
            1.0,
            0.88,
            Vec2::new(u, v).distance(CAPITAL_UV) / (175.0 + 10.0 * fbm(u, v, 0.02, 2, 6)),
        );
        let spire = Vec2::new(u, v).distance(SPIRE_UV);
        let ash = smoothstep(1580.0, 1700.0, v + 40.0 * fbm(u, v, 0.006, 2, 7))
            * smoothstep(250.0, 400.0, u);
        let caldera_r = Vec2::new(u, v).distance(CALDERA_UV);
        let edge = u.max(v).max(OW_SIZE - v);
        let border = smoothstep(OW_SIZE - 150.0, OW_SIZE, edge) * smoothstep(250.0, 400.0, u);
        Masks {
            mountain,
            summit,
            tundra,
            glacier,
            forest,
            sea,
            swamp,
            lake,
            plateau,
            capital,
            spire,
            ash,
            caldera_r,
            border,
        }
    }

    /// Terrain height before roads and the river are carved (used to grade them).
    fn raw_height(&self, u: f32, v: f32) -> f32 {
        let m = Self::masks(u, v);
        // Rolling base land.
        let mut h = 42.0 + 14.0 * fbm(u, v, 0.0035, 4, 10) + 3.0 * fbm(u, v, 0.03, 3, 11);

        // Mountains (north range) and the summit cone.
        let rid = ridged(u, v, 0.006, 5, 12);
        h += m.mountain * (95.0 + 85.0 * rid);
        h += m.summit * 150.0;

        // Forest hills.
        h += m.forest * 18.0 * fbm(u, v, 0.008, 3, 13);

        // Tundra plateau with snow dunes and the glacier dome.
        h += m.tundra * (55.0 + 14.0 * fbm(u, v, 0.01, 3, 14));
        h += m.glacier * m.tundra * 70.0;

        // Iron plateau: terraced mesas.
        if m.plateau > 0.0 {
            let raw = 88.0 + 34.0 * fbm(u, v, 0.006, 3, 15);
            let step = 9.0;
            let q = (raw / step).floor() * step;
            let frac = (raw - q) / step;
            let terr = q + step * smoothstep(0.7, 1.0, frac);
            h = h + (terr - h) * m.plateau;
        }

        // Ash lands: jagged low badlands.
        h += m.ash * (6.0 + 10.0 * ridged(u, v, 0.02, 3, 16));

        // Capital plateau with cliffs.
        h = h + (CAPITAL_HEIGHT + 1.5 * fbm(u, v, 0.05, 2, 17) - h) * m.capital;

        // Lake basin.
        if m.lake > 0.0 {
            let floor = LAKE_LEVEL - 2.0 - 15.0 * m.lake;
            h = h + (floor - h) * smoothstep(0.0, 0.6, m.lake);
        }

        // Swamp: flat mud hovering around the water level (pools and islets).
        if m.swamp > 0.0 {
            let mud = SWAMP_LEVEL + 0.25 + 1.4 * fbm(u, v, 0.04, 3, 18);
            h = h + (mud - h) * m.swamp;
        }

        // Iron Spire pinnacle.
        if m.spire < 110.0 {
            let rock = SPIRE_ROCK_TOP - (m.spire - 22.0).max(0.0) * 1.55
                + 6.0 * ridged(u, v, 0.05, 2, 19);
            h = h.max(rock);
        }

        // Ashcrown caldera: cone, rim, crater lava lake, central island.
        let r = m.caldera_r;
        if r < 560.0 {
            let rim_n = 12.0 * fbm(u, v, 0.02, 3, 20);
            if r > 255.0 {
                let cone = 215.0 * smoothstep(560.0, 255.0, r) + rim_n;
                h = h.max(cone);
            } else {
                let inner = LAVA_LEVEL - 8.0 + (215.0 - LAVA_LEVEL + 8.0) * smoothstep(185.0, 255.0, r);
                h = inner + rim_n * smoothstep(185.0, 255.0, r);
                // Central island: a 150 m basalt pillar carrying the Ashcrown Fortress.
                if r < 70.0 {
                    h = h.max(150.0 - smoothstep(48.0, 70.0, r) * 100.0);
                }
            }
        }

        // World border ridges (north/east/south).
        h += m.border * (160.0 + 60.0 * rid);

        // Ceiling: the Pantheon summit dominates everything. Near it the land stays under a
        // ~24 degree cone falling away from the plateau; farther out no peak or border wall
        // rises above `SUMMIT_HEIGHT - 45`.
        let ds = Vec2::new(u, v).distance(SUMMIT_UV);
        let lim = (SUMMIT_HEIGHT - 2.0 - 0.45 * (ds - SUMMIT_RADIUS)).max(SUMMIT_HEIGHT - 45.0);
        h = smin(h, lim, 8.0);

        // Western sea cliffs: drop to the sea floor.
        if m.sea > 0.0 {
            h = h + (-16.0 + 4.0 * fbm(u, v, 0.02, 2, 21) - h) * m.sea;
        }

        // Summit plateau (the Pantheon stands here).
        let plat = smoothstep(SUMMIT_RADIUS + 26.0, SUMMIT_RADIUS, ds);
        h = h + (SUMMIT_HEIGHT - h) * plat;
        h
    }

    /// Final terrain height at local `(u, v)` (roads graded, river carved).
    pub fn height_local(&self, u: f32, v: f32) -> f32 {
        let p = Vec2::new(u, v);
        let mut h = if u < -1.0 {
            // Open sea band west of the map.
            -18.0 + 3.0 * fbm(u, v, 0.01, 2, 22)
        } else {
            let mut h = self.raw_height(u, v);

            // River channel.
            let (d, i, t) = if river_bounds(p) { polyline_dist(p, &self.river.pts) } else { (f32::INFINITY, 0, 0.0) };
            if d < 18.0 {
                let level = self.river.levels[i] + (self.river.levels[i + 1] - self.river.levels[i]) * t;
                let bed = level - 2.2;
                let w = smoothstep(16.0, 5.0, d);
                if h > bed {
                    let carved = h + (bed.min(h) - h) * w;
                    // Banks beyond the water's edge stay above the surface (no seeping shore).
                    let bank = smoothstep(7.5, 9.5, d);
                    h = carved + ((carved.max(level + 0.1)).min(h) - carved) * bank;
                }
            }
            h
        };
        h = isle_height(u, v, h);

        // Roads: blend toward the graded road bed. Every nearby segment contributes with a
        // continuous weight (no closest-segment switch), so hairpins never fold the ground;
        // deep cuts and fills get wider embankments.
        for r in &self.roads {
            let mut wmax = 0.0f32;
            let mut wsum = 0.0f32;
            let mut hsum = 0.0f32;
            for i in 0..r.pts.len() - 1 {
                let (a, b) = (r.pts[i], r.pts[i + 1]);
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                let d = p.distance(a + ab * t);
                let rh = r.heights[i] + (r.heights[i + 1] - r.heights[i]) * t;
                let outer = r.half_width + 6.0 + (0.9 * (h - rh).abs()).min(12.0);
                if d < outer {
                    let w = smoothstep(outer, r.half_width, d);
                    wmax = wmax.max(w);
                    wsum += w;
                    hsum += w * rh;
                }
            }
            if wsum > 0.0 {
                h += (hsum / wsum - h) * wmax;
            }
        }

        // Building pads.
        for s in &self.sites {
            let d = s.dist(p);
            if d < s.margin {
                let w = smoothstep(s.margin, 0.0, d);
                h += (s.height - 0.3 - h) * w;
            }
        }
        h
    }

    /// Water surface at local `(u, v)` if any (independent of the terrain height).
    pub fn water_level_local(&self, u: f32, v: f32) -> Option<(f32, WaterKind)> {
        if u < 260.0 {
            return Some((SEA_LEVEL, WaterKind::Sea));
        }
        let p = Vec2::new(u, v);
        if Vec2::new(u, v).distance(CALDERA_UV) < 200.0 {
            return Some((LAVA_LEVEL, WaterKind::Lava));
        }
        let m = Self::masks(u, v);
        if m.lake > 0.02 {
            return Some((LAKE_LEVEL, WaterKind::Lake));
        }
        if m.swamp > 0.05 {
            return Some((SWAMP_LEVEL, WaterKind::Swamp));
        }
        let (d, i, t) = if river_bounds(p) { polyline_dist(p, &self.river.pts) } else { (f32::INFINITY, 0, 0.0) };
        if d < 9.0 {
            let level = self.river.levels[i] + (self.river.levels[i + 1] - self.river.levels[i]) * t;
            return Some((level - 0.6, WaterKind::River));
        }
        None
    }

    /// Water/lava surface at world `pos` when the terrain there is below it.
    pub fn water_surface_at(&self, x: f32, z: f32) -> Option<(f32, WaterKind)> {
        if !Self::contains_xz(x, z) {
            return None;
        }
        let (u, v) = Self::to_local(x, z);
        let (level, kind) = self.water_level_local(u, v)?;
        (self.height_local(u, v) < level).then_some((level, kind))
    }

    // ------------------------------------------------------------------ classification

    /// Dominant region at local `(u, v)` for surface height `h`.
    pub fn region_local(&self, u: f32, v: f32, h: f32) -> Region {
        let m = Self::masks(u, v);
        if Vec2::new(u, v).distance(SUMMIT_UV) < SUMMIT_RADIUS + 30.0 {
            return Region::Summit;
        }
        if m.caldera_r < 560.0 {
            return Region::Caldera;
        }
        if m.spire < 110.0 {
            return Region::SpireRock;
        }
        if m.capital > 0.5 {
            return Region::Capital;
        }
        if m.sea > 0.5 || u < 0.0 {
            return Region::Coast;
        }
        if m.lake > 0.3 {
            return Region::Lake;
        }
        if m.swamp > 0.4 {
            return Region::Swamp;
        }
        if m.tundra > 0.5 {
            return Region::Tundra;
        }
        if m.mountain > 0.45 || h > 150.0 {
            return Region::Mountain;
        }
        if m.plateau > 0.4 {
            return Region::IronPlateau;
        }
        if m.ash > 0.5 {
            return Region::AshLands;
        }
        if m.forest > 0.4 {
            return Region::Forest;
        }
        if u < 330.0 {
            return Region::Coast;
        }
        Region::Valley
    }

    fn on_road(&self, u: f32, v: f32) -> Option<bool> {
        let p = Vec2::new(u, v);
        for r in &self.roads {
            let (d, _, _) = polyline_dist(p, &r.pts);
            if d < r.half_width + 0.4 * fbm(u, v, 0.3, 1, 23).abs() {
                return Some(r.paved);
            }
        }
        None
    }

    /// Surface material and colour for a terrain triangle centred at `(u, v, h)` with normal `n`.
    pub fn surface_local(&self, u: f32, v: f32, h: f32, n: Vec3) -> (u8, Rgb, Region) {
        let region = self.region_local(u, v, h);
        let slope = 1.0 - n.y.clamp(0.0, 1.0); // 0 flat .. 1 vertical
        let var = fbm(u, v, 0.08, 2, 24) * 0.5 + 0.5; // 0..1 colour variation
        let tint = |c: [f32; 3], amt: f32| -> Rgb {
            let k = 1.0 + (var - 0.5) * amt;
            Rgb::new(
                (c[0] * k).clamp(0.0, 255.0) as u8,
                (c[1] * k).clamp(0.0, 255.0) as u8,
                (c[2] * k).clamp(0.0, 255.0) as u8,
            )
        };
        let snowline = 175.0 - 25.0 * fbm(u, v, 0.01, 2, 25);

        if let Some((level, kind)) = self.water_level_local(u, v) {
            if h < level - 0.3 {
                let col = match kind {
                    WaterKind::Lava => [40.0, 28.0, 24.0],
                    WaterKind::Swamp => [52.0, 46.0, 30.0],
                    _ => [70.0, 66.0, 58.0],
                };
                let mat = if kind == WaterKind::Lava { MAT_VOLCANIC_BASALT } else { MAT_WET_STONE };
                return (mat, tint(col, 0.3), region);
            }
            if kind == WaterKind::Sea && h < 2.5 && slope < 0.3 {
                return (MAT_DIRT_PATH, tint([168.0, 150.0, 112.0], 0.2), region); // beach sand
            }
        }
        if let Some(paved) = self.on_road(u, v) {
            return if paved {
                (MAT_COBBLE_ROAD, tint([112.0, 104.0, 96.0], 0.25), region)
            } else {
                (MAT_DIRT_PATH, tint([112.0, 92.0, 66.0], 0.25), region)
            };
        }
        let steep = slope > 0.33;
        match region {
            Region::Summit | Region::Mountain => {
                if h > snowline && slope < 0.45 {
                    (MAT_SNOW, tint([226.0, 232.0, 240.0], 0.08), region)
                } else if steep {
                    (MAT_STONE, tint([104.0, 104.0, 110.0], 0.3), region)
                } else if h > snowline - 35.0 {
                    (MAT_MOSSY_STONE, tint([96.0, 102.0, 88.0], 0.3), region)
                } else {
                    (MAT_GRASS, tint([78.0, 104.0, 58.0], 0.35), region)
                }
            }
            Region::Tundra => {
                if steep {
                    (MAT_ICE, tint([150.0, 182.0, 210.0], 0.2), region)
                } else {
                    (MAT_SNOW, tint([220.0, 228.0, 238.0], 0.08), region)
                }
            }
            Region::Valley | Region::Lake => {
                if steep {
                    (MAT_STONE, tint([120.0, 112.0, 98.0], 0.3), region)
                } else {
                    let lush = fbm(u, v, 0.01, 2, 26) * 0.5 + 0.5;
                    let c = [
                        70.0 + 40.0 * lush,
                        112.0 + 20.0 * lush,
                        48.0 + 6.0 * lush,
                    ];
                    (MAT_GRASS, tint(c, 0.3), region)
                }
            }
            Region::Forest => {
                if steep {
                    (MAT_MOSSY_STONE, tint([82.0, 96.0, 70.0], 0.3), region)
                } else {
                    (MAT_GRASS, tint([46.0, 82.0, 40.0], 0.35), region)
                }
            }
            Region::Coast => {
                if steep {
                    (MAT_STONE, tint([110.0, 108.0, 104.0], 0.3), region)
                } else {
                    (MAT_GRASS, tint([92.0, 110.0, 72.0], 0.3), region)
                }
            }
            Region::Swamp => {
                if var > 0.55 {
                    (MAT_GRASS, tint([62.0, 74.0, 40.0], 0.3), region)
                } else {
                    (MAT_DIRT_PATH, tint([64.0, 52.0, 34.0], 0.3), region)
                }
            }
            Region::IronPlateau => {
                if steep {
                    (MAT_CRACKED_STONE, tint([142.0, 86.0, 58.0], 0.25), region)
                } else {
                    (MAT_DIRT_PATH, tint([150.0, 112.0, 72.0], 0.25), region)
                }
            }
            Region::Capital => {
                if steep {
                    (MAT_STONE, tint([150.0, 140.0, 120.0], 0.25), region)
                } else {
                    (MAT_GRASS, tint([110.0, 118.0, 62.0], 0.3), region)
                }
            }
            Region::SpireRock => (MAT_STONE, tint([82.0, 76.0, 74.0], 0.3), region),
            Region::AshLands => {
                if steep {
                    (MAT_VOLCANIC_BASALT, tint([44.0, 40.0, 40.0], 0.3), region)
                } else {
                    (MAT_SCORCHED_STONE, tint([70.0, 62.0, 58.0], 0.35), region)
                }
            }
            Region::Caldera => {
                if steep || h > 150.0 {
                    (MAT_VOLCANIC_BASALT, tint([52.0, 44.0, 42.0], 0.3), region)
                } else {
                    (MAT_SCORCHED_STONE, tint([84.0, 62.0, 50.0], 0.3), region)
                }
            }
        }
    }

    /// Water surface material and colour.
    pub fn water_look(kind: WaterKind) -> (u8, Rgb, f32) {
        match kind {
            WaterKind::Sea => (MAT_WATER, Rgb::new(34, 62, 84), 0.0),
            WaterKind::Lake => (MAT_WATER, Rgb::new(38, 70, 88), 0.0),
            WaterKind::River => (MAT_WATER, Rgb::new(46, 82, 96), 0.0),
            WaterKind::Swamp => (MAT_WATER, Rgb::new(44, 58, 36), 0.0),
            WaterKind::Lava => (MAT_LAVA, Rgb::new(255, 110, 30), 1.6),
        }
    }

    // ------------------------------------------------------------------ physics queries

    /// Ground under world `(x, z)`: height, normal, region, material, colour.
    pub fn sample(&self, x: f32, z: f32) -> Option<TerrainSample> {
        if !Self::contains_xz(x, z) {
            return None;
        }
        let (u, v) = Self::to_local(x, z);
        // Match the 2 m render mesh: interpolate the cell's triangle exactly.
        let cs = crate::game::open_world_tiles::TERRAIN_CELL;
        let fu = (u / cs).floor();
        let fv = (v / cs).floor();
        let (u0, v0) = (fu * cs, fv * cs);
        let tx = (u - u0) / cs;
        let tz = (v - v0) / cs;
        let h00 = self.height_local(u0, v0);
        let h10 = self.height_local(u0 + cs, v0);
        let h01 = self.height_local(u0, v0 + cs);
        let h11 = self.height_local(u0 + cs, v0 + cs);
        // Diagonal (0,0)-(1,1) like `open_world_tiles::build_terrain`.
        let (height, normal) = if tx >= tz {
            let h = h00 + (h10 - h00) * tx + (h11 - h10) * tz;
            let n = Vec3::new(h00 - h10, cs, h10 - h11).normalize();
            (h, n)
        } else {
            let h = h00 + (h11 - h01) * tx + (h01 - h00) * tz;
            let n = Vec3::new(h01 - h11, cs, h00 - h01).normalize();
            (h, n)
        };
        let (material, color, region) = self.surface_local(u, v, height, normal);
        Some(TerrainSample {
            height,
            normal,
            region,
            material,
            color,
        })
    }

    /// Lava contact: `(surface_y, damage_per_sec)` like `World3D::lava_damage_at`.
    pub fn lava_at(&self, pos: Vec3) -> Option<(f32, f32)> {
        let (level, kind) = self.water_surface_at(pos.x, pos.z)?;
        (kind == WaterKind::Lava && pos.y <= level + 0.55 && pos.y >= level - 4.0)
            .then_some((level, LAVA_DPS))
    }

    /// Scatter object of the 8 m cell `(cx, cz)` (local cell indices), if any.
    pub fn scatter_cell(&self, cx: i32, cz: i32) -> Option<ScatterObj> {
        let r0 = hash01(cx, cz, 100);
        let r1 = hash01(cx, cz, 101);
        let r2 = hash01(cx, cz, 102);
        let r3 = hash01(cx, cz, 103);
        let u = (cx as f32 + 0.15 + 0.7 * r1) * SCATTER_CELL;
        let v = (cz as f32 + 0.15 + 0.7 * r2) * SCATTER_CELL;
        if !(-OW_SEA_MARGIN..OW_SIZE).contains(&u) || !(0.0..OW_SIZE).contains(&v) || (u < 0.0 && !near_isle(u, v, 0.0)) {
            return None;
        }
        let h = self.height_local(u, v);
        if let Some((level, _)) = self.water_level_local(u, v) {
            if h < level + 0.3 {
                return None;
            }
        }
        if self.on_road(u, v).is_some() || self.near_road(u, v, 3.5) {
            return None;
        }
        if self.sites.iter().any(|s| s.dist(Vec2::new(u, v)) < s.margin * 0.6 + 2.0)
            || Vec2::new(u, v).distance(SUMMIT_UV) < SUMMIT_RADIUS + 8.0
        {
            return None;
        }
        // Slope check (trees don't grow on cliffs; boulders may).
        let e = 1.5;
        let gx = self.height_local(u + e, v) - self.height_local(u - e, v);
        let gz = self.height_local(u, v + e) - self.height_local(u, v - e);
        let slope = (gx * gx + gz * gz).sqrt() / (2.0 * e);
        let region = self.region_local(u, v, h);
        let dense = 0.5 + 0.5 * fbm(u, v, 0.006, 3, 27); // clumping
        let (density, kinds): (f32, &[ScatterKind]) = match region {
            Region::Summit => (0.0, &[]),
            Region::Mountain => {
                if h > 175.0 {
                    (0.05, &[ScatterKind::Boulder])
                } else {
                    (0.30 * dense, &[ScatterKind::SnowPine, ScatterKind::Pine, ScatterKind::Boulder])
                }
            }
            Region::Valley => (0.07 + 0.25 * dense * dense, &[ScatterKind::Oak, ScatterKind::Oak, ScatterKind::Boulder]),
            Region::Lake => (0.05, &[ScatterKind::Willow, ScatterKind::Oak]),
            Region::Forest => (0.55 + 0.35 * dense, &[ScatterKind::Pine, ScatterKind::Oak, ScatterKind::Pine, ScatterKind::Boulder]),
            Region::Coast if u < 0.0 => {
                if h > 9.0 {
                    (0.22 + 0.4 * dense, &[ScatterKind::Pine, ScatterKind::Pine, ScatterKind::Oak, ScatterKind::DeadTree, ScatterKind::Boulder])
                } else {
                    (0.06, &[ScatterKind::DeadTree, ScatterKind::Boulder])
                }
            }
            Region::Coast => (0.05, &[ScatterKind::DeadTree, ScatterKind::Boulder, ScatterKind::Pine]),
            Region::Swamp => (0.22, &[ScatterKind::Willow, ScatterKind::Willow, ScatterKind::DeadTree]),
            Region::IronPlateau => (0.05, &[ScatterKind::Boulder, ScatterKind::DeadTree]),
            Region::Tundra => (0.10 * dense, &[ScatterKind::SnowPine, ScatterKind::IceCrystal, ScatterKind::Boulder]),
            Region::Capital => (0.04, &[ScatterKind::Oak]),
            Region::SpireRock => (0.03, &[ScatterKind::Boulder]),
            Region::AshLands => (0.12, &[ScatterKind::Charred, ScatterKind::Charred, ScatterKind::Obsidian]),
            Region::Caldera => (0.05, &[ScatterKind::Obsidian, ScatterKind::Charred]),
        };
        if kinds.is_empty() || r0 >= density {
            return None;
        }
        let mut kind = kinds[((r3 * kinds.len() as f32) as usize).min(kinds.len() - 1)];
        let is_tree = !matches!(kind, ScatterKind::Boulder | ScatterKind::Obsidian | ScatterKind::IceCrystal);
        if is_tree && slope > 0.85 {
            if slope > 1.6 {
                return None;
            }
            kind = ScatterKind::Boulder;
        }
        let scale = 0.8 + 0.55 * hash01(cx, cz, 104);
        Some(ScatterObj {
            pos: Self::to_world(u, v, h - 0.15),
            kind,
            scale,
            yaw: hash01(cx, cz, 105) * std::f32::consts::TAU,
            seed: (hash01(cx, cz, 106) * 1.0e6) as u32,
        })
    }

    fn near_road(&self, u: f32, v: f32, margin: f32) -> bool {
        let p = Vec2::new(u, v);
        self.roads
            .iter()
            .any(|r| polyline_dist(p, &r.pts).0 < r.half_width + margin)
    }

    /// Colliders of scatter objects within `radius` of world `(x, z)`.
    pub fn colliders_near(&self, x: f32, z: f32, radius: f32, out: &mut Vec<WallCylinder>) {
        if !Self::contains_xz(x, z) {
            return;
        }
        let (u, v) = Self::to_local(x, z);
        let reach = radius + 2.0;
        let c0x = ((u - reach) / SCATTER_CELL).floor() as i32;
        let c1x = ((u + reach) / SCATTER_CELL).floor() as i32;
        let c0z = ((v - reach) / SCATTER_CELL).floor() as i32;
        let c1z = ((v + reach) / SCATTER_CELL).floor() as i32;
        for cz in c0z..=c1z {
            for cx in c0x..=c1x {
                if let Some(o) = self.scatter_cell(cx, cz) {
                    out.push(o.collider());
                }
            }
        }
    }

    /// Smoothly blended atmosphere at world `pos` (samples a small neighbourhood).
    pub fn atmosphere(&self, pos: Vec3) -> Atmosphere {
        let (u, v) = Self::to_local(pos.x, pos.z);
        let offs = [(0.0, 0.0), (60.0, 0.0), (-60.0, 0.0), (0.0, 60.0), (0.0, -60.0)];
        let mut amb = 0.0;
        let mut fog = [0.0f32; 3];
        let mut den = 0.0;
        let mut hf = [0.0f32; 3];
        let mut hfc = [0.0f32; 3];
        let centre_h = self.height_local(u, v);
        let centre_region = self.region_local(u, v, centre_h);
        for &(du, dv) in &offs {
            let (su, sv) = (u + du, v + dv);
            let r = self.region_local(su, sv, self.height_local(su, sv));
            let (a, f, d, (by, bf, bd, bc)) = r.atmosphere();
            amb += a;
            den += d;
            for i in 0..3 {
                fog[i] += f[i];
                hfc[i] += bc[i];
            }
            hf[0] += by;
            hf[1] += bf;
            hf[2] += bd;
        }
        let k = 1.0 / offs.len() as f32;
        let to_rgb = |c: [f32; 3]| Rgb::new((c[0] * k) as u8, (c[1] * k) as u8, (c[2] * k) as u8);
        Atmosphere {
            ambient: amb * k,
            fog_color: to_rgb(fog),
            fog_density: den * k,
            height_fog: (hf[0] * k, hf[1] * k, hf[2] * k, to_rgb(hfc)),
            region: centre_region,
        }
    }
}

impl Default for OpenWorld {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn river_never_floats_above_its_banks() {
        let w = OpenWorld::new();
        let pts = w.river.pts.clone();
        for seg in pts.windows(2) {
            let dir = (seg[1] - seg[0]).normalize_or_zero();
            let side = Vec2::new(-dir.y, dir.x);
            for k in 0..4 {
                let c = seg[0].lerp(seg[1], k as f32 / 4.0);
                for d in [10.0f32, 13.0, -10.0, -13.0] {
                    let q = c + side * d;
                    if let Some((lv, WaterKind::River)) = w.water_level_local(q.x, q.y).or_else(|| w.water_level_local(c.x, c.y)) {
                        let h = w.height_local(q.x, q.y);
                        assert!(h >= lv - 0.05, "river surface {lv} above bank {h} at {q:?}");
                    }
                }
            }
        }
    }
    use super::*;

    fn ow() -> OpenWorld {
        OpenWorld::new()
    }

    #[test]
    fn summit_is_a_flat_plateau_above_everything_nearby() {
        let w = ow();
        let c = w.height_local(SUMMIT_UV.x, SUMMIT_UV.y);
        assert!((c - SUMMIT_HEIGHT).abs() < 0.5, "summit {c}");
        for a in 0..8 {
            let ang = a as f32 * std::f32::consts::TAU / 8.0;
            let p = SUMMIT_UV + Vec2::new(ang.cos(), ang.sin()) * (SUMMIT_RADIUS - 6.0);
            assert!((w.height_local(p.x, p.y) - SUMMIT_HEIGHT).abs() < 1.0);
            let far = SUMMIT_UV + Vec2::new(ang.cos(), ang.sin()) * 260.0;
            for r in [60.0, 80.0, 120.0, 180.0, 400.0] {
                let q = SUMMIT_UV + Vec2::new(ang.cos(), ang.sin()) * r;
                if (0.0..=OW_SIZE).contains(&q.y) {
                    let hq = w.height_local(q.x, q.y);
                    assert!(hq < SUMMIT_HEIGHT - 1.0, "terrain {hq} above the summit at {q:?}");
                }
            }
            let hf = w.height_local(far.x, far.y);
            assert!(hf < SUMMIT_HEIGHT - 30.0, "summit dominates: {far:?} {hf}");
        }
    }

    #[test]
    fn landmarks_have_expected_features() {
        let w = ow();
        // Lake holds water, sea is below sea level, caldera centre is lava.
        let (lu, lv) = (1100.0, 1080.0);
        assert!(w.height_local(lu, lv) < LAKE_LEVEL - 3.0);
        assert_eq!(w.water_level_local(lu, lv).map(|x| x.1), Some(WaterKind::Lake));
        assert!(w.height_local(-200.0, 900.0) < SEA_LEVEL - 5.0);
        let (cu, cv) = (CALDERA_UV.x + 120.0, CALDERA_UV.y);
        assert!(w.height_local(cu, cv) < LAVA_LEVEL);
        assert_eq!(w.water_level_local(cu, cv).map(|x| x.1), Some(WaterKind::Lava));
        // Caldera rim stands high, the central island stands above the lava.
        assert!(w.height_local(CALDERA_UV.x + 255.0, CALDERA_UV.y) > 170.0);
        assert!(w.height_local(CALDERA_UV.x, CALDERA_UV.y) > LAVA_LEVEL + 15.0);
        // Capital plateau is flat and raised.
        let cap = w.height_local(CAPITAL_UV.x, CAPITAL_UV.y);
        assert!((cap - CAPITAL_HEIGHT).abs() < 3.0, "capital {cap}");
        // Spire rock is a high pinnacle.
        assert!(w.height_local(SPIRE_UV.x, SPIRE_UV.y) > 130.0);
        // Valley is low, rolling land.
        let val = w.height_local(850.0, 560.0);
        assert!(val > LAKE_LEVEL && val < 110.0, "valley {val}");
    }

    #[test]
    fn roads_are_walkable_slopes() {
        let w = ow();
        for r in &w.roads {
            for seg in r.pts.windows(2) {
                let len = seg[0].distance(seg[1]);
                let steps = (len / 2.0) as usize;
                for s in 0..steps {
                    let a = seg[0].lerp(seg[1], s as f32 / steps as f32);
                    let b = seg[0].lerp(seg[1], (s + 1) as f32 / steps as f32);
                    let dh = (w.height_local(b.x, b.y) - w.height_local(a.x, a.y)).abs();
                    let grade = dh / a.distance(b);
                    // 48 deg = player's max walkable slope.
                    assert!(grade < 1.1, "road grade {grade} at {a:?}");
                }
            }
        }
    }

    #[test]
    fn sample_matches_mesh_triangles_and_regions_vary() {
        let w = ow();
        let mut seen = std::collections::HashSet::new();
        for iz in 0..32 {
            for ix in 0..32 {
                let u = 10.0 + ix as f32 * 63.0;
                let v = 10.0 + iz as f32 * 63.0;
                let p = OpenWorld::to_world(u, v, 0.0);
                let s = w.sample(p.x, p.z).expect("inside");
                assert!(s.height.is_finite() && s.normal.y > 0.0);
                seen.insert(s.region);
            }
        }
        assert!(seen.len() >= 10, "regions seen: {seen:?}");
        // Exactly on a lattice vertex the sample equals the analytic height.
        let p = OpenWorld::to_world(400.0, 400.0, 0.0);
        assert!((w.sample(p.x, p.z).unwrap().height - w.height_local(400.0, 400.0)).abs() < 1e-3);
    }

    #[test]
    fn scatter_is_deterministic_and_dense_in_forest() {
        let w = ow();
        let mut forest = 0;
        let mut valley = 0;
        for cz in 0..20 {
            for cx in 0..20 {
                let a = w.scatter_cell(35 + cx, 80 + cz).map(|o| o.pos);
                let b = w.scatter_cell(35 + cx, 80 + cz).map(|o| o.pos);
                assert_eq!(a, b);
                forest += a.is_some() as i32;
                valley += w.scatter_cell(100 + cx, 60 + cz).is_some() as i32;
            }
        }
        assert!(forest > valley, "forest {forest} valley {valley}");
        assert!(forest > 120);
    }
}
