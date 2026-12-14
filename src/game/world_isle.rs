//! The Drowned Isle, out in the western sea: a ruined chapel with a Spike Tomb, the
//! hermit Bram's hut, the Sunken Belfry where the Drowned King holds court, a beached
//! wreck, and the lantern posts of the Tidewalk sandbar that leads there from Mirewatch.

use crate::engine::props_dungeon::*;
use crate::engine::props_mesh::*;
use crate::engine::mesh::{push_box, push_frustum_prism, push_oriented_box};
use crate::engine::renderer3d::{PointLight, Triangle3D, MAT_METAL, MAT_STONE, MAT_WOOD};
use crate::engine::terminal::Rgb;
use crate::game::open_world::{OpenWorld, ISLE_RADIUS, ISLE_UV, SEA_LEVEL};
use crate::game::world3d::{Location, WorldBuilder, MASK_STATIC};
use crate::game::world_kit::{self as kit, ow, Ctx, Pad, Side};
use crate::game::world_regions::zone_at;
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;

const STONE: Rgb = Rgb::new(118, 122, 120);
const SEA_STONE: Rgb = Rgb::new(92, 110, 108);

/// Where the hermit Bram waits (outside his hut).
pub fn bram_pos() -> Vec3 {
    let p = Pad::named("Bram's Hut");
    p.at(p.x1 + 1.2, p.cz() + 1.8)
}

/// Centre of the Sunken Belfry (next to the Drowned King's haunt).
pub fn belfry_pos() -> Vec3 {
    let king = crate::game::world_legends::legend_spots()[4];
    let (u, v) = OpenWorld::to_local(king.x, king.z);
    let (bu, bv, h) = crate::game::world_treasure::find_spot(u - 14.0, v + 6.0, 4.0, 2.0);
    OpenWorld::to_world(bu, bv, h)
}

/// Builds the island. Returns the number of Spike Tombs added (one, in the chapel).
pub(crate) fn build_isle(b: &mut WorldBuilder, ctx: &mut Ctx) -> usize {
    let iso = OpenWorld::to_world(ISLE_UV.x, ISLE_UV.y, 0.0);
    b.locations.push(Location {
        name: "The Drowned Isle",
        min: Vec3::new(iso.x - ISLE_RADIUS * 1.2, -20.0, iso.z - ISLE_RADIUS * 1.2),
        max: Vec3::new(iso.x + ISLE_RADIUS * 1.2, 120.0, iso.z + ISLE_RADIUS * 1.2),
        levels: (17, 22),
    });
    build_chapel(b, ctx);
    build_hut(b);
    build_belfry(b);
    build_wreck(b);
    build_tidewalk(b);
    1
}

fn build_chapel(b: &mut WorldBuilder, ctx: &mut Ctx) {
    let p = Pad::named("Drowned Isle Chapel");
    let zone = zone_at(p.at(p.cx(), p.cz()));
    let y = p.y;
    let (x0, x1, z0, z1) = (p.x0 + 2.0, p.x1 - 2.0, p.z0 + 2.0, p.z1 - 2.0);
    let t = 0.8;
    let mut rng = kit::Rng::new("Drowned Isle Chapel");
    b.add_floor_flat(x0, x1, z0, z1, y, zone, STONE.scale(0.85), MAT_STONE, None, None, MASK_STATIC);
    kit::wall(b, x0, x1, y - 3.0, y - 0.02, z0, z1, STONE.scale(0.7), MAT_STONE);
    // Ruined walls: tall at the apse (west), broken toward the sea door (east).
    let seg = |b: &mut WorldBuilder, rng: &mut kit::Rng, a0: f32, a1: f32, zz0: f32, zz1: f32, tall: f32| {
        let h = tall * (0.45 + 0.55 * rng.f());
        kit::wall(b, a0, a1, y, y + h, zz0, zz1, STONE, MAT_STONE);
    };
    let n = 4;
    for k in 0..n {
        let fa = x0 + (x1 - x0) * k as f32 / n as f32;
        let fb = x0 + (x1 - x0) * (k + 1) as f32 / n as f32;
        let tall = 6.5 - k as f32 * 1.2;
        if k != 2 {
            seg(b, &mut rng, fa, fb, z0, z0 + t, tall);
        }
        if k != 1 {
            seg(b, &mut rng, fa, fb, z1 - t, z1, tall);
        }
    }
    kit::wall(b, x0, x0 + t, y, y + 7.0, z0, z1, STONE, MAT_STONE);
    // East front: two jambs flanking the doorway.
    let zm = (z0 + z1) * 0.5;
    kit::wall(b, x1 - t, x1, y, y + 3.4, z0, zm - 2.0, STONE, MAT_STONE);
    kit::wall(b, x1 - t, x1, y, y + 2.2, zm + 2.0, z1, STONE, MAT_STONE);
    // Altar, tomb, pews, candelabras and a tapestry on the apse.
    let altar = Vec3::new(x0 + 2.2, y, zm);
    b.add_prop_box_collided("IsleAltar", build_stone_altar(Rgb::new(40, 90, 110)), altar, FRAC_PI_2, 1.25, 1.1, 0.6);
    b.push_mesh(build_tapestry(3.0, 4.0, Rgb::new(30, 70, 86), Rgb::new(150, 130, 80), Rgb::new(200, 220, 230)), Mat4::from_translation(Vec3::new(x0 + t + 0.02, y + 6.0, zm)) * Mat4::from_rotation_y(FRAC_PI_2), MASK_STATIC);
    for dz in [-2.6f32, 2.6] {
        b.add_prop_cyl_collided("IsleCandelabra", build_candelabra(), Vec3::new(x0 + 2.4, y, zm + dz), 0.0, 0.35, 1.9);
    }
    for k in 0..3 {
        let x = x0 + 6.5 + k as f32 * 2.4;
        for dz in [-2.4f32, 2.4] {
            if rng.f() < 0.25 {
                continue;
            }
            b.add_prop_box_collided("IslePew", build_wooden_bench(2.4), Vec3::new(x, y, zm + dz), FRAC_PI_2, 0.3, 0.9, 1.2);
        }
    }
    let tomb = Vec3::new(x0 + 4.4, y, zm + 3.8);
    ctx.tomb(b, "Drowned Isle Chapel", zone, tomb, tomb + Vec3::new(2.6, 0.0, 0.0), FRAC_PI_2);
    b.push_mesh(build_rug(8.0, 2.4, Rgb::new(40, 70, 90), Rgb::new(150, 130, 80)), Mat4::from_translation(Vec3::new((x0 + x1) * 0.5 + 1.0, y, zm)) * Mat4::from_rotation_y(FRAC_PI_2), MASK_STATIC);
    for dz in [-3.4f32, 3.4] {
        b.add_brazier_collided(Vec3::new(x1 + 1.6, kit::ground(x1 + 1.6, zm + dz), zm + dz), true, Rgb::new(140, 220, 255), 10.0, 1.0);
    }
    b.static_lights.push(PointLight::new(altar + Vec3::new(1.5, 3.0, 0.0), Rgb::new(170, 220, 255), 14.0, 1.1));
    b.push_mesh(build_rubble_pile(1.2, STONE), Mat4::from_translation(Vec3::new(x0 + 9.0, y, z1 - 1.6)), MASK_STATIC);
    b.locations.push(Location {
        name: "Drowned Isle Chapel",
        min: Vec3::new(p.x0 - 4.0, y - 4.0, p.z0 - 4.0),
        max: Vec3::new(p.x1 + 4.0, y + 12.0, p.z1 + 4.0),
        levels: (17, 19),
    });
}

fn build_hut(b: &mut WorldBuilder) {
    let p = Pad::named("Bram's Hut");
    let zone = zone_at(p.at(p.cx(), p.cz()));
    kit::house(b, p.x0 + 1.0, p.z0 + 1.0, 7.0, 6.0, p.y, Side::East, Rgb::new(120, 104, 84), Rgb::new(70, 80, 70), zone, 77);
    let door = Vec3::new(p.x1, p.y, p.cz());
    b.add_prop_cyl_collided("HutBarrel", build_oak_barrel(1.0), Vec3::new(door.x + 1.0, kit::ground(door.x + 1.0, door.z - 3.2), door.z - 3.2), 0.0, 0.4, 1.0);
    let fire = Vec3::new(door.x + 3.6, kit::ground(door.x + 3.6, door.z + 3.0), door.z + 3.0);
    b.add_prop_cyl_collided("HutCampfire", build_campfire(1.0), fire, 0.0, 0.6, 0.6);
    b.static_lights.push(PointLight::new(fire + Vec3::Y * 1.2, Rgb::EMBER, 10.0, 1.1));
    // Drying nets on two poles.
    let mut net: Vec<Triangle3D> = Vec::new();
    for x in [-1.6f32, 1.6] {
        push_box(&mut net, Vec3::new(x, 1.1, 0.0), Vec3::new(0.06, 1.1, 0.06), Rgb::new(90, 70, 50), MAT_WOOD, 0.0);
    }
    push_box(&mut net, Vec3::new(0.0, 2.1, 0.0), Vec3::new(1.65, 0.03, 0.03), Rgb::new(90, 70, 50), MAT_WOOD, 0.0);
    crate::engine::mesh::push_quad(&mut net, Vec3::new(-1.55, 2.08, 0.0), Vec3::new(1.55, 2.08, 0.0), Vec3::new(1.4, 0.7, 0.05), Vec3::new(-1.4, 0.7, 0.05), Rgb::new(150, 140, 110), crate::engine::renderer3d::MAT_CLOTH, 0.0, true);
    let np = Vec3::new(door.x + 3.0, kit::ground(door.x + 3.0, door.z - 4.6), door.z - 4.6);
    b.add_prop_box_collided("DryingNet", net, np, 0.2, 1.7, 2.2, 0.2);
    b.locations.push(Location {
        name: "Bram's Hut",
        min: Vec3::new(p.x0 - 3.0, p.y - 3.0, p.z0 - 3.0),
        max: Vec3::new(p.x1 + 6.0, p.y + 8.0, p.z1 + 3.0),
        levels: (16, 18),
    });
}

/// The Sunken Belfry: four leaning piers of a fallen bell tower and its great bell.
fn build_belfry(b: &mut WorldBuilder) {
    let c = belfry_pos();
    let mut rng = kit::Rng::new("Sunken Belfry");
    for (k, (dx, dz)) in [(-2.6f32, -2.6f32), (2.6, -2.6), (-2.6, 2.6), (2.6, 2.6)].iter().enumerate() {
        let h = if k == 1 { 9.0 } else { 3.0 + rng.f() * 4.0 };
        let (x, z) = (c.x + dx, c.z + dz);
        let g = kit::ground(x, z);
        kit::wall(b, x - 0.7, x + 0.7, g - 1.0, g + h, z - 0.7, z + 0.7, SEA_STONE, MAT_STONE);
    }
    // Fallen lintel and the great bell on its side.
    let g = kit::ground(c.x, c.z);
    b.push_mesh(build_rubble_pile(1.4, SEA_STONE), Mat4::from_translation(Vec3::new(c.x - 4.5, kit::ground(c.x - 4.5, c.z + 1.0), c.z + 1.0)), MASK_STATIC);
    let mut bell: Vec<Triangle3D> = Vec::new();
    let bronze = Rgb::new(110, 140, 120);
    push_frustum_prism(&mut bell, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.8, 0.0), 1.25, 0.7, 10, false, true, bronze, MAT_METAL, 0.0);
    push_frustum_prism(&mut bell, Vec3::new(0.0, 1.8, 0.0), Vec3::new(0.0, 2.1, 0.0), 0.7, 0.4, 10, false, true, bronze, MAT_METAL, 0.0);
    push_box(&mut bell, Vec3::new(0.0, 2.3, 0.0), Vec3::new(0.1, 0.2, 0.3), bronze.scale(0.8), MAT_METAL, 0.0);
    push_oriented_box(&mut bell, Vec3::new(0.0, 1.6, 0.0), Vec3::new(0.0, 0.15, 0.0), 0.1, 0.1, Rgb::new(70, 70, 70), MAT_METAL, 0.0);
    let bell_at = Vec3::new(c.x + 0.6, g + 1.15, c.z - 0.4);
    b.push_mesh(bell, Mat4::from_translation(bell_at) * Mat4::from_rotation_y(0.7) * Mat4::from_rotation_z(-FRAC_PI_2 * 0.96), MASK_STATIC);
    b.add_prop_cyl_collided("SunkenBell", Vec::new(), Vec3::new(bell_at.x, g, bell_at.z), 0.0, 1.3, 2.4);
    for k in 0..3 {
        let a = k as f32 * 2.1;
        let q = c + Vec3::new(a.cos() * 6.5, 0.0, a.sin() * 6.5);
        b.push_mesh(build_bone_pile(0.8), Mat4::from_translation(Vec3::new(q.x, kit::ground(q.x, q.z), q.z)) * Mat4::from_rotation_y(a), MASK_STATIC);
    }
    b.static_lights.push(PointLight::new(Vec3::new(c.x, g + 3.0, c.z), Rgb::new(120, 200, 210), 12.0, 0.8));
    b.locations.push(Location {
        name: "Sunken Belfry",
        min: Vec3::new(c.x - 30.0, g - 6.0, c.z - 30.0),
        max: Vec3::new(c.x + 30.0, g + 16.0, c.z + 30.0),
        levels: (20, 23),
    });
}

/// A beached hull on the eastern shore.
fn build_wreck(b: &mut WorldBuilder) {
    let (u, v, h) = crate::game::world_treasure::find_spot(-130.0, 1120.0, 4.0, 1.8);
    let c = OpenWorld::to_world(u, v, h);
    let yaw = 0.6f32;
    let hull = Rgb::new(78, 60, 44);
    let mut m: Vec<Triangle3D> = Vec::new();
    push_oriented_box(&mut m, Vec3::new(0.0, 0.3, -5.0), Vec3::new(0.0, 0.5, 5.0), 0.25, 0.3, hull.scale(0.8), MAT_WOOD, 0.0);
    for k in 0..7 {
        let z = -4.2 + k as f32 * 1.4;
        let w = 1.9 - (z.abs() * 0.18);
        for side in [-1.0f32, 1.0] {
            push_oriented_box(&mut m, Vec3::new(0.0, 0.3, z), Vec3::new(side * w, 1.6 + (k % 2) as f32 * 0.6, z), 0.08, 0.08, hull, MAT_WOOD, 0.0);
        }
    }
    for k in 0..3 {
        let z = -3.0 + k as f32 * 2.2;
        push_oriented_box(&mut m, Vec3::new(-1.5, 0.9, z - 0.9), Vec3::new(-1.6, 1.4, z + 0.9), 0.04, 0.5, hull.scale(1.1), MAT_WOOD, 0.0);
    }
    push_oriented_box(&mut m, Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.9, 5.5, 1.8), 0.13, 0.13, hull.scale(0.9), MAT_WOOD, 0.0);
    let base = Vec3::new(c.x, c.y - 0.2, c.z);
    b.push_mesh(m, Mat4::from_translation(base) * Mat4::from_rotation_y(yaw), MASK_STATIC);
    // The hull is long and turned: three small boxes along its keel instead of one
    // huge axis-aligned one.
    let (sn, cs) = yaw.sin_cos();
    for z in [-3.4f32, 0.0, 3.4] {
        let p = base + Vec3::new(z * sn, 0.0, z * cs);
        b.add_prop_box_collided("Shipwreck", Vec::new(), p, 0.0, 1.6, 2.4, 1.6);
    }
    b.locations.push(Location {
        name: "Wreck of the Gull's Lament",
        min: Vec3::new(c.x - 12.0, c.y - 5.0, c.z - 12.0),
        max: Vec3::new(c.x + 12.0, c.y + 10.0, c.z + 12.0),
        levels: (17, 19),
    });
}

/// Lantern posts along the dry stretches of the Tidewalk.
fn build_tidewalk(b: &mut WorldBuilder) {
    let w = ow();
    let roads = w.road_polylines();
    let Some((pts, half)) = roads.last() else { return };
    let glass = Rgb::new(170, 220, 255);
    let mut s = 0.0f32;
    let mut k = 0;
    let total: f32 = pts.windows(2).map(|p| p[0].distance(p[1])).sum();
    while s < total {
        let mut acc = s;
        let mut at = None;
        for seg in pts.windows(2) {
            let len = seg[0].distance(seg[1]);
            if acc <= len {
                let d = (seg[1] - seg[0]) / len.max(1e-3);
                at = Some((seg[0] + d * acc, d));
                break;
            }
            acc -= len;
        }
        let Some((c, d)) = at else { break };
        s += 28.0;
        k += 1;
        if c.x > 200.0 {
            continue;
        }
        let n = Vec2::new(-d.y, d.x) * if k % 2 == 0 { 1.0 } else { -1.0 };
        let q = c + n * (half + 1.4);
        let h = w.height_local(q.x, q.y);
        if h < SEA_LEVEL + 0.25 {
            continue;
        }
        let pos = OpenWorld::to_world(q.x, q.y, h);
        let to_road = -n;
        let yaw = to_road.x.atan2(to_road.y);
        b.add_prop_cyl_collided("TideLantern", build_street_lantern_post(3.0, glass), pos, yaw, 0.2, 3.2);
        let arm = Vec3::new(yaw.sin() * 0.72, 2.6, yaw.cos() * 0.72);
        b.static_lights.push(PointLight::new(pos + arm, glass, 9.0, 0.8));
    }
    // The open-sea stretch of the sandbar as one place.
    let a = OpenWorld::to_world(-90.0, 1200.0, 0.0);
    let bb = OpenWorld::to_world(150.0, 1300.0, 0.0);
    b.locations.push(Location { name: "The Tidewalk", min: Vec3::new(a.x, -10.0, a.z), max: Vec3::new(bb.x, 30.0, bb.z), levels: (14, 17) });
}
