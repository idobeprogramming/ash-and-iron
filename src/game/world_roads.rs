//! Life along the open-world roads: lantern posts, wayside shrines (some with a Spike
//! Tomb), signposts at the forks, scattered ruins with loot, and their wardens.
//!
//! Everything is a pure function of the terrain and the road polylines, so the geometry
//! built here and the enemies spawned by [`roadside_enemies`] always agree.

use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{PointLight, MAT_STONE};
use crate::engine::terminal::Rgb;
use crate::game::enemies::{Enemy, EnemyArchetype as A};
use crate::game::items::ItemId;
use crate::game::open_world::OpenWorld;
use crate::game::world3d::{Location, PickupReward as R, WorldBuilder, MASK_STATIC};
use crate::game::world_kit::{self as kit, ow, Ctx};
use crate::game::world_regions::{zone_at, CAMPS};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::PI;

/// Spacing of lantern posts along a road (metres of arc length).
const LANTERN_STEP: f32 = 95.0;
/// Spacing of wayside shrines along a road.
const SHRINE_STEP: f32 = 400.0;
/// Pickup ids of the ruins (stable, independent of the dungeon pickups).
const RUIN_PICKUP_BASE: u32 = 900;

const SHRINE_NAMES: &[&str] = &[
    "Pilgrim's Wayshrine",
    "Shrine of the King's Mile",
    "Shrine of the Last Milestone",
    "Westroad Wayshrine",
    "Shrine of the Sunset Bend",
    "Eastroad Wayshrine",
    "Shrine of the Iron Mile",
    "Southroad Wayshrine",
    "Shrine of the Ash Verge",
    "Marsh Road Wayshrine",
    "Shrine of the Reeds",
    "Tundra Road Wayshrine",
    "Shrine of the White Mile",
    "Plateau Wayshrine",
    "Shrine of the Far Mile",
    "Shrine of the Lost Mile",
];

#[derive(Debug, Clone, Copy)]
pub struct Shrine {
    pub name: &'static str,
    pub pos: Vec3,
    /// Facing the road.
    pub yaw: f32,
    pub tomb: bool,
    pub wardens: bool,
}

pub struct RuinSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub reward: R,
    pub label: &'static str,
}

const RUINS: &[RuinSpec] = &[
    RuinSpec { name: "Toppled Watch Post", u: 600.0, v: 450.0, reward: R::Item(ItemId::AshenVial, 1), label: "Ashen Vial" },
    RuinSpec { name: "Shepherd's Cairn", u: 1000.0, v: 250.0, reward: R::Ash(900), label: "Ash x900" },
    RuinSpec { name: "Mossgrown Manor", u: 250.0, v: 700.0, reward: R::Item(ItemId::BloodResin, 3), label: "Blood Resin x3" },
    RuinSpec { name: "Pilgrim's Rest", u: 520.0, v: 1000.0, reward: R::ShardsAndFlashbang { shards: 4, flashbangs: 2 }, label: "Black Iron Shards x4 + Lumen Flashbang x2" },
    RuinSpec { name: "Sunken Chapel", u: 700.0, v: 1060.0, reward: R::Item(ItemId::AshenManaPhial, 1), label: "Ashen Mana Phial" },
    RuinSpec { name: "Forgotten Barrow Stones", u: 210.0, v: 930.0, reward: R::Item(ItemId::RimeResin, 3), label: "Rime Resin x3" },
    RuinSpec { name: "Old Toll House", u: 1300.0, v: 830.0, reward: R::Item(ItemId::ThrowingDagger, 8), label: "Throwing Dagger x8" },
    RuinSpec { name: "Hermit's Ruin", u: 1760.0, v: 600.0, reward: R::Item(ItemId::CinderShard, 2), label: "Cinder Shard x2" },
    RuinSpec { name: "Collapsed Mine Head", u: 1900.0, v: 900.0, reward: R::ShardsAndFlashbang { shards: 6, flashbangs: 1 }, label: "Black Iron Shards x6 + Lumen Flashbang" },
    RuinSpec { name: "Weeping Arch", u: 1650.0, v: 1350.0, reward: R::Item(ItemId::PitchFirebomb, 4), label: "Pitch Firebomb x4" },
    RuinSpec { name: "Scorched Villa", u: 1200.0, v: 1760.0, reward: R::Item(ItemId::CinderResin, 3), label: "Cinder Resin x3" },
    RuinSpec { name: "Gallows Chapel", u: 760.0, v: 1600.0, reward: R::Ash(4200), label: "Ash x4200" },
];

pub struct RoadsidePlan {
    /// Lantern post base and the yaw that hangs its lantern over the road.
    pub lanterns: Vec<(Vec3, f32)>,
    pub shrines: Vec<Shrine>,
    /// Signposts at road forks.
    pub signs: Vec<(Vec3, f32)>,
    /// Ruin index into [`RUINS`] and its centre.
    pub ruins: Vec<(usize, Vec3)>,
}

/// Whether local `(u, v)` is a sensible spot for roadside furniture.
pub(crate) fn free_spot(u: f32, v: f32, site_pad: f32, max_slope: f32) -> bool {
    let w = ow();
    if w.water_level_local(u, v).is_some() {
        return false;
    }
    let p = Vec2::new(u, v);
    if w.sites().iter().any(|s| s.dist(p) < s.margin + site_pad) {
        return false;
    }
    let h = w.height_local(u, v);
    let slope = (w.height_local(u + 3.0, v) - h).abs().max((w.height_local(u, v + 3.0) - h).abs());
    if slope > max_slope {
        return false;
    }
    let pos = OpenWorld::to_world(u, v, h);
    let mut cyls = Vec::new();
    w.colliders_near(pos.x, pos.z, 3.0, &mut cyls);
    !cyls.iter().any(|c| c.pushout_circle(pos.x, pos.y + 0.5, pos.z, 1.6).is_some())
}

fn camp_far(p: Vec2, d: f32) -> bool {
    CAMPS.iter().all(|c| Vec2::new(c.u, c.v).distance(p) > d)
}

/// Point and unit tangent at arc length `s` along `pts`.
fn along(pts: &[Vec2], mut s: f32) -> Option<(Vec2, Vec2)> {
    for w in pts.windows(2) {
        let d = w[1] - w[0];
        let len = d.length();
        if len < 1e-3 {
            continue;
        }
        if s <= len {
            return Some((w[0] + d * (s / len), d / len));
        }
        s -= len;
    }
    None
}

fn length(pts: &[Vec2]) -> f32 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn plan() -> RoadsidePlan {
    let w = ow();
    let roads = w.road_polylines();
    let mut out = RoadsidePlan { lanterns: Vec::new(), shrines: Vec::new(), signs: Vec::new(), ruins: Vec::new() };
    let mut shrine_name = 0usize;
    for (ri, (pts, half)) in roads.iter().enumerate() {
        let total = length(pts);
        // Lanterns, alternating sides.
        let mut k = 0;
        let mut s = LANTERN_STEP * 0.5;
        while s < total - 10.0 {
            for ds in [0.0f32, 9.0, -9.0, 18.0, -18.0] {
                let Some((c, t)) = along(pts, s + ds) else { continue };
                let n = Vec2::new(-t.y, t.x) * if k % 2 == 0 { 1.0 } else { -1.0 };
                let q = c + n * (half + 2.2);
                if free_spot(q.x, q.y, 4.0, 2.6) && w.road_distance(q.x, q.y) > half + 1.2 {
                    let pos = OpenWorld::to_world(q.x, q.y, w.height_local(q.x, q.y));
                    // The lantern arm points along local +z: turn it toward the road.
                    let to_road = -n;
                    out.lanterns.push((pos, to_road.x.atan2(to_road.y)));
                    break;
                }
            }
            k += 1;
            s += LANTERN_STEP;
        }
        // Shrines, on the left side, set back from the road.
        let mut s = SHRINE_STEP * 0.5 + ri as f32 * 37.0;
        while s < total - 40.0 {
            'search: for ds in [0.0f32, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0, 120.0, -120.0] {
                let Some((c, t)) = along(pts, s + ds) else { continue };
                let n = Vec2::new(-t.y, t.x);
                for side in [1.0f32, -1.0] {
                    let q = c + n * side * (half + 7.5);
                    if !free_spot(q.x, q.y, 25.0, 1.4) || w.road_distance(q.x, q.y) < half + 5.0 {
                        continue;
                    }
                    // Plinth corners must be dry and flat too.
                    let h = w.height_local(q.x, q.y);
                    let flat = [(-3.0, -3.0), (3.0, -3.0), (-3.0, 3.0), (3.0, 3.0)]
                        .iter()
                        .all(|&(a, b)| w.water_level_local(q.x + a, q.y + b).is_none() && (w.height_local(q.x + a, q.y + b) - h).abs() < 1.5);
                    if !flat {
                        continue;
                    }
                    let p2 = Vec2::new(q.x, q.y);
                    let far_sites = w.sites().iter().all(|st| st.dist(p2) > st.margin + 70.0);
                    let to_road = -n * side;
                    let name = SHRINE_NAMES[shrine_name % SHRINE_NAMES.len()];
                    shrine_name += 1;
                    let wardens = camp_far(p2, 70.0) && out.shrines.len() % 2 == 1;
                    out.shrines.push(Shrine {
                        name,
                        pos: OpenWorld::to_world(q.x, q.y, h),
                        yaw: to_road.x.atan2(to_road.y),
                        tomb: far_sites,
                        wardens,
                    });
                    break 'search;
                }
            }
            s += SHRINE_STEP;
        }
        // Signpost at the start of every road but the first (they start at forks).
        if ri > 0 {
            if let Some((c, t)) = along(pts, 14.0) {
                let n = Vec2::new(-t.y, t.x);
                let q = c + n * (half + 1.8);
                if free_spot(q.x, q.y, 0.0, 2.6) {
                    out.signs.push((OpenWorld::to_world(q.x, q.y, w.height_local(q.x, q.y)), t.x.atan2(t.y)));
                }
            }
        }
    }
    for (i, r) in RUINS.iter().enumerate() {
        for k in 0..32 {
            let a = k as f32 * 2.4;
            let rad = if k == 0 { 0.0 } else { 8.0 + k as f32 * 4.5 };
            let (u, v) = (r.u + a.cos() * rad, r.v + a.sin() * rad);
            let ok = free_spot(u, v, 30.0, 1.6)
                && w.road_distance(u, v) > 18.0
                && camp_far(Vec2::new(u, v), 45.0)
                && [(-7.0, -6.0), (7.0, -6.0), (-7.0, 6.0), (7.0, 6.0)]
                    .iter()
                    .all(|&(a, b)| w.water_level_local(u + a, v + b).is_none() && (w.height_local(u + a, v + b) - w.height_local(u, v)).abs() < 3.0);
            if ok {
                out.ruins.push((i, OpenWorld::to_world(u, v, w.height_local(u, v))));
                break;
            }
        }
    }
    out
}

pub fn roadside() -> &'static RoadsidePlan {
    static P: std::sync::OnceLock<RoadsidePlan> = std::sync::OnceLock::new();
    P.get_or_init(plan)
}

/// Builds everything along the roads. Returns the number of wayside tombs added.
pub(crate) fn build_roadside(b: &mut WorldBuilder, ctx: &mut Ctx) -> usize {
    let p = roadside();
    let glass = Rgb::new(255, 206, 130);
    for &(pos, yaw) in &p.lanterns {
        b.add_prop_cyl_collided("RoadLantern", build_street_lantern_post(3.4, glass), pos, yaw, 0.2, 3.6);
        let arm = Vec3::new(yaw.sin() * 0.72, 3.0, yaw.cos() * 0.72);
        b.static_lights.push(PointLight::new(pos + arm, glass, 10.0, 0.9));
    }
    for &(pos, yaw) in &p.signs {
        b.add_prop_cyl_collided("RoadSign", build_signpost(), pos, yaw, 0.16, 2.8);
    }
    let mut tombs = 0;
    for s in &p.shrines {
        build_shrine(b, ctx, s);
        tombs += s.tomb as usize;
    }
    for &(i, c) in &p.ruins {
        build_ruin(b, ctx, &RUINS[i], c, i);
    }
    tombs
}

fn rot(yaw: f32, x: f32, z: f32) -> Vec3 {
    // Local +z faces the road; +x is the shrine's right.
    let (s, c) = yaw.sin_cos();
    Vec3::new(x * c + z * s, 0.0, -x * s + z * c)
}

fn build_shrine(b: &mut WorldBuilder, ctx: &mut Ctx, s: &Shrine) {
    let zone = zone_at(s.pos);
    let c = s.pos;
    let stone = Rgb::new(132, 128, 122);
    // Paving (surface accent only: every piece below stands on the real ground).
    b.push_mesh(build_road_strip(6.4, 6.4, stone), Mat4::from_translation(c + Vec3::Y * 0.04) * Mat4::from_rotation_y(s.yaw), MASK_STATIC);
    let at = |x: f32, z: f32| {
        let q = c + rot(s.yaw, x, z);
        Vec3::new(q.x, kit::ground(q.x, q.z), q.z)
    };
    b.add_prop_box_collided("ShrineAltar", build_stone_altar(Rgb::new(150, 40, 40)), at(0.0, -2.5), s.yaw, 1.25, 1.1, 0.6);
    for x in [-2.5f32, 2.5] {
        b.add_brazier_collided(at(x, -1.4), true, Rgb::EMBER, 10.0, 1.0);
    }
    if s.tomb {
        // Long axis toward the road, stand point on the road side.
        ctx.tomb(b, s.name, zone, at(0.0, 0.1), at(0.0, 2.9), s.yaw);
    }
    b.locations.push(Location {
        name: s.name,
        min: c - Vec3::new(9.0, 5.0, 9.0),
        max: c + Vec3::new(9.0, 10.0, 9.0),
        levels: (level_near(c), level_near(c) + 2),
    });
}

fn build_ruin(b: &mut WorldBuilder, ctx: &mut Ctx, r: &RuinSpec, c: Vec3, index: usize) {
    let mut rng = kit::Rng::new(r.name);
    let zone = zone_at(c);
    let stone = Rgb::new(118 + rng.range(20) as u8, 112 + rng.range(16) as u8, 102);
    let moss = Rgb::new(70, 96, 52);
    let (hx, hz) = (6.0f32, 5.0f32);
    let t = 0.7;
    let floor = |x: f32, z: f32| kit::ground(x, z);
    let low = [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)].iter().map(|&(a, bb)| floor(c.x + a, c.z + bb)).fold(c.y, f32::min);
    // Broken walls: each side split into 3 segments of random height, one gap.
    let gap_side = rng.range(4);
    for side in 0..4 {
        for seg in 0..3 {
            if side == gap_side && seg == 1 {
                continue;
            }
            let h = if rng.f() < 0.25 { 0.6 } else { 1.4 + rng.f() * 3.2 };
            let f0 = -1.0 + seg as f32 * (2.0 / 3.0);
            let f1 = f0 + 2.0 / 3.0;
            let (x0, x1, z0, z1) = match side {
                0 => (c.x + hx * f0, c.x + hx * f1, c.z - hz - t * 0.5, c.z - hz + t * 0.5),
                1 => (c.x + hx * f0, c.x + hx * f1, c.z + hz - t * 0.5, c.z + hz + t * 0.5),
                2 => (c.x - hx - t * 0.5, c.x - hx + t * 0.5, c.z + hz * f0, c.z + hz * f1),
                _ => (c.x + hx - t * 0.5, c.x + hx + t * 0.5, c.z + hz * f0, c.z + hz * f1),
            };
            let base = floor((x0 + x1) * 0.5, (z0 + z1) * 0.5);
            kit::wall(b, x0, x1, low - 1.0, base + h, z0, z1, stone, MAT_STONE);
        }
    }
    // Rubble and a boulder inside and around.
    for k in 0..4 {
        let a = rng.f() * PI * 2.0;
        let d = if k < 2 { 2.5 + rng.f() } else { hx + 2.0 + rng.f() * 2.0 };
        let (x, z) = (c.x + a.cos() * d, c.z + a.sin() * d * 0.8);
        b.push_mesh(build_rubble_pile(0.8 + rng.f() * 0.6, stone.scale(0.9)), Mat4::from_translation(Vec3::new(x, floor(x, z), z)) * Mat4::from_rotation_y(a), MASK_STATIC);
    }
    let bx = c.x + hx + 3.5;
    b.push_mesh(build_mossy_boulder(1.3, 0.9, 1.1, stone, moss), Mat4::from_translation(Vec3::new(bx, floor(bx, c.z) - 0.2, c.z)), MASK_STATIC);
    // Loot on its pedestal in the middle.
    let id = ctx.next_pickup;
    ctx.next_pickup = RUIN_PICKUP_BASE + index as u32;
    ctx.pickup(b, r.label, zone, Vec3::new(c.x + 1.2, floor(c.x + 1.2, c.z - 0.8), c.z - 0.8), r.reward.clone());
    ctx.next_pickup = id;
    b.static_lights.push(PointLight::new(Vec3::new(c.x + 1.2, floor(c.x + 1.2, c.z - 0.8) + 1.6, c.z - 0.8), Rgb::GOLD, 6.0, 0.7));
    b.locations.push(Location {
        name: r.name,
        min: c - Vec3::new(hx + 6.0, 6.0, hz + 6.0),
        max: c + Vec3::new(hx + 6.0, 12.0, hz + 6.0),
        levels: (level_near(c), level_near(c) + 2),
    });
}

/// Level of the nearest monster camp (the region's difficulty) at world `pos`.
pub fn level_near(pos: Vec3) -> u32 {
    let (u, v) = OpenWorld::to_local(pos.x, pos.z);
    let p = Vec2::new(u, v);
    CAMPS
        .iter()
        .min_by(|a, b| Vec2::new(a.u, a.v).distance(p).total_cmp(&Vec2::new(b.u, b.v).distance(p)))
        .map_or(5, |c| c.level.saturating_sub(1).max(4))
}

fn nearest_camp(pos: Vec3) -> &'static crate::game::world_regions::CampSpec {
    let (u, v) = OpenWorld::to_local(pos.x, pos.z);
    let p = Vec2::new(u, v);
    CAMPS
        .iter()
        .min_by(|a, b| Vec2::new(a.u, a.v).distance(p).total_cmp(&Vec2::new(b.u, b.v).distance(p)))
        .expect("camps")
}

/// Road wardens at every other shrine and scavengers in the ruins.
pub fn roadside_enemies(out: &mut Vec<Enemy>) {
    let p = roadside();
    let warden = Rgb::new(150, 160, 180);
    let put = |out: &mut Vec<Enemy>, id: String, kind: A, name: &str, tint: Rgb, pos: Vec3, level: u32| {
        let (x, z) = (pos.x, pos.z);
        if ow().water_surface_at(x, z).is_some() {
            return;
        }
        let pos = Vec3::new(x, kit::ground(x, z), z);
        let mut cyls = Vec::new();
        ow().colliders_near(x, z, 2.0, &mut cyls);
        if cyls.iter().any(|c| c.pushout_circle(pos.x, pos.y, pos.z, 0.7).is_some()) {
            return;
        }
        out.push(Enemy::spawn_scaled(&id, kind, zone_at(pos), pos, level, false).with_variant(name, tint, 1.0, 1.0));
    };
    for (k, s) in p.shrines.iter().enumerate() {
        if !s.wardens {
            continue;
        }
        let lv = level_near(s.pos);
        for (j, (x, kind, name)) in [(-5.0f32, A::BlackIronKnight, "Road Warden"), (5.0, A::BoneCrossbowman, "Warden Archer")].into_iter().enumerate() {
            let q = s.pos + rot(s.yaw, x, 4.0);
            put(out, format!("Warden_{k}_{j}"), kind, name, warden, q, lv);
        }
    }
    for &(i, c) in &p.ruins {
        let camp = nearest_camp(c);
        let lv = level_near(c);
        for j in 0..2 {
            let a = j as f32 * PI + 0.7;
            let q = c + Vec3::new(a.cos() * 3.0, 0.0, a.sin() * 2.4);
            let ki = j % camp.kinds.len();
            let name = camp.names[ki.min(camp.names.len() - 1)];
            put(out, format!("Ruin_{i}_{j}"), camp.kinds[ki], name, camp.tint, q, lv);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roads_are_furnished() {
        let p = roadside();
        println!("ROADSIDE lanterns {} shrines {} (tombs {}) signs {} ruins {}", p.lanterns.len(), p.shrines.len(), p.shrines.iter().filter(|s| s.tomb).count(), p.signs.len(), p.ruins.len());
        assert!(p.lanterns.len() >= 45, "lanterns: {}", p.lanterns.len());
        assert!(p.shrines.len() >= 8, "shrines: {}", p.shrines.len());
        for (i, r) in RUINS.iter().enumerate() {
            if !p.ruins.iter().any(|&(k, _)| k == i) {
                println!("RUIN missing: {}", r.name);
            }
        }
        assert!(p.ruins.len() >= 10, "ruins: {}", p.ruins.len());
        // Every lantern stands off the paving but next to it.
        let w = ow();
        for (pos, _) in &p.lanterns {
            let (u, v) = OpenWorld::to_local(pos.x, pos.z);
            let d = w.road_distance(u, v);
            assert!(d > 1.5 && d < 8.0, "lantern at {pos:?} is {d} m from the road");
        }
    }
}
