//! Phase C: the Mont Hiemal vertical slice, built on the procedural open world.
//!
//! 1. Pantheon of the Mirror (summit, tomb #16): ruined rotunda on a 3.5 m podium, mirror
//!    pool and dais, east library wing (jump gap over a pit + ladder), west statue hall
//!    (floor spikes), south parvis balcony guarded by the Warden of the Threshold.
//! 2. Pilgrims' Col: the switchback path down to the monastery (husks and hounds).
//! 3. Hautcol Monastery (tomb #17): walled courtyard, bell tower, well and the
//!    "Pilgrim's Refectory" tavern with a rentable room (tavern room #3, Brother Anselm).
//! 4. Fort of the Pass (tomb #18): barbican, west rampart, inner portcullis, great hall,
//!    cells, watchtower and the open-air throne of Syrith, Blade of the Pass (boss slot 6),
//!    whose death opens the south gate down to the valley. Shortcuts #18..=#22.
//!
//! Layout coordinates are world space (the open world's local `(u, v)` is `x - 6144`,
//! `z + 1024`); `+z` is south, towards the valley.

use crate::engine::mesh::{build_iron_gate, build_loot_pedestal, build_wall_block, build_water_disk_ring};
use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{
    PointLight, MAT_CARVED_MARBLE, MAT_COBBLE_ROAD, MAT_CRACKED_STONE, MAT_STONE, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use crate::game::enemies::{Enemy, EnemyArchetype};
use crate::game::items::ItemId;
use crate::game::open_world::{OpenWorld, PANTHEON_FLOOR, SITE_HAUTCOL, SITE_PASS_FORT, SUMMIT_HEIGHT, SUMMIT_UV};
use crate::game::world3d::{
    ClimbKind, DungeonTrap, FogGatePoint, PickupReward, ShortcutPoint, SpikeTombPoint, TrapKind,
    WallAabb, WaterZone, WorldBuilder, WorldPickup, ZoneId, MASK_STATIC,
};
use glam::{Mat4, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// First tomb of the open world: the game starts (and respawns) here.
pub const PANTHEON_TOMB: usize = 16;
pub const HAUTCOL_TOMB: usize = 17;
pub const PASS_FORT_TOMB: usize = 18;
/// `defeated_bosses` slot of Syrith, Blade of the Pass.
pub const SYRITH_PASS_BOSS: usize = 6;
/// Tavern room of the Pilgrim's Refectory.
pub const HAUTCOL_ROOM: usize = 3;
/// Brother Anselm, refectory keeper.
pub const HAUTCOL_INNKEEPER_NPC: usize = 15;

// Pantheon centre (world) and floors.
const PC_X: f32 = crate::game::open_world::OW_ORIGIN_X + SUMMIT_UV.x;
const PC_Z: f32 = crate::game::open_world::OW_ORIGIN_Z + SUMMIT_UV.y;
const PF: f32 = PANTHEON_FLOOR;
const PG: f32 = SUMMIT_HEIGHT;

// Monastery floor and fort floors.
const MF: f32 = SITE_HAUTCOL.height;
const FF: f32 = SITE_PASS_FORT.height;
/// Keep / throne room floor (6 m above the ward).
const KF: f32 = FF + 6.0;

#[inline]
fn wall(b: &mut WorldBuilder, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, col: Rgb, mat: u8) {
    b.add_solid_wall(x0, x1, y0, y1, z0, z1, col, mat, MASK_STATIC, None, None, None);
}

/// Stone skirt under a raised floor: four walls just inside the rectangle's edges, tops
/// 0.5 m under the floor so the step-up tolerance never catches them.
fn skirt(b: &mut WorldBuilder, x0: f32, x1: f32, z0: f32, z1: f32, y_lo: f32, floor: f32, col: Rgb) {
    let y1 = floor - 0.5;
    wall(b, x0, x1, y_lo, y1, z0, z0 + 0.4, col, MAT_STONE);
    wall(b, x0, x1, y_lo, y1, z1 - 0.4, z1, col, MAT_STONE);
    wall(b, x0, x0 + 0.4, y_lo, y1, z0, z1, col, MAT_STONE);
    wall(b, x1 - 0.4, x1, y_lo, y1, z0, z1, col, MAT_STONE);
}

fn add_tomb(
    b: &mut WorldBuilder,
    tombs: &mut Vec<SpikeTombPoint>,
    name: &'static str,
    zone: ZoneId,
    pos: Vec3,
    stand_pos: Vec3,
    yaw: f32,
) {
    let index = tombs.len();
    b.add_tomb_collided(pos, yaw);
    b.static_lights.push(PointLight::new(pos + Vec3::new(0.0, 1.8, 0.0), Rgb::PALE_FLAME, 9.0, 1.1));
    tombs.push(SpikeTombPoint { index, name, zone, pos, yaw, stand_pos });
}

fn add_pickup(
    b: &mut WorldBuilder,
    pickups: &mut Vec<WorldPickup>,
    id: u32,
    code_name: &'static str,
    label: &'static str,
    zone: ZoneId,
    pos: Vec3,
    reward: PickupReward,
) {
    b.push_mesh(build_loot_pedestal(false), Mat4::from_translation(pos), MASK_STATIC);
    pickups.push(WorldPickup { id, code_name, label, zone, pos, reward });
}

/// Tavern room door (same rules as the town taverns: solid until the room is rented).
fn add_room_door(b: &mut WorldBuilder, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, room: usize) {
    b.push_toggle_mesh(
        build_wall_block(x1 - x0, y1 - y0, z1 - z0, Rgb::new(112, 68, 36), MAT_WOOD),
        Mat4::from_translation(Vec3::new((x0 + x1) * 0.5, y0, (z0 + z1) * 0.5)),
        crate::game::world3d::ToggleCond::RoomLocked(room),
    );
    b.walls.push(WallAabb {
        min: Vec3::new(x0, y0, z0),
        max: Vec3::new(x1, y1, z1),
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: Some(room),
        blocks_camera_only: false,
    });
}

/// Lit wall torch (sconce mesh + flickering light).
fn torch(b: &mut WorldBuilder, pos: Vec3, yaw: f32) {
    b.push_mesh(
        build_wall_torch_sconce(Rgb::IRON, Rgb::EMBER),
        Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
        MASK_STATIC,
    );
    b.static_lights.push(PointLight::new(pos + Vec3::new(0.0, 0.6, 0.0), Rgb::EMBER, 11.0, 1.3));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_mont_hiemal(
    b: &mut WorldBuilder,
    ow: &OpenWorld,
    tombs: &mut Vec<SpikeTombPoint>,
    shortcuts: &mut Vec<ShortcutPoint>,
    fog_gates: &mut Vec<FogGatePoint>,
    pickups: &mut Vec<WorldPickup>,
    traps: &mut Vec<DungeonTrap>,
) {
    debug_assert_eq!(tombs.len(), PANTHEON_TOMB);
    build_pantheon(b, tombs, pickups, traps);
    build_pilgrims_col(b, ow);
    build_hautcol(b, ow, tombs, pickups);
    build_pass_fort(b, ow, tombs, shortcuts, fog_gates, pickups);
}

// =============================================================================
// 1. PANTHEON OF THE MIRROR
// =============================================================================
fn build_pantheon(
    b: &mut WorldBuilder,
    tombs: &mut Vec<SpikeTombPoint>,
    pickups: &mut Vec<WorldPickup>,
    traps: &mut Vec<DungeonTrap>,
) {
    let z = ZoneId::PantheonMirror;
    let (cx, cz) = (PC_X, PC_Z);
    let marble = Rgb::new(186, 184, 178);
    let stone = Rgb::new(150, 148, 144);
    let dark = Rgb::new(104, 104, 108);
    let p = |dx: f32, y: f32, dz: f32| Vec3::new(cx + dx, y, cz + dz);

    // --- Podium floors -------------------------------------------------------
    // Rotunda square, wings, parvis.
    b.add_floor_flat(cx - 17.5, cx + 17.5, cz - 17.5, cz + 17.5, PF, z, marble, MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    b.add_floor_flat(cx + 17.5, cx + 25.0, cz - 9.0, cz + 9.0, PF, z, marble, MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    b.add_floor_flat(cx + 27.4, cx + 34.0, cz - 9.0, cz + 9.0, PF, z, marble, MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    b.add_floor_flat(cx + 25.0, cx + 27.4, cz - 9.0, cz + 9.0, PF - 3.0, z, dark, MAT_CRACKED_STONE, None, None, MASK_STATIC);
    b.add_floor_flat(cx - 34.0, cx - 17.5, cz - 9.0, cz + 9.0, PF, z, marble, MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    b.add_floor_flat(cx - 14.0, cx + 14.0, cz + 17.5, cz + 34.0, PF, z, marble.scale(0.94), MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    // Grand stair down the podium to the pilgrim path.
    b.add_ramp_z(cx - 3.0, cx + 3.0, cz + 34.0, cz + 42.0, PF, PG + 0.05, z, stone, 0.0, false, None);
    // Skirts (the podium is hollow under the slabs).
    skirt(b, cx - 17.5, cx + 17.5, cz - 17.5, cz + 17.5, PG - 0.5, PF, stone);
    skirt(b, cx + 17.5, cx + 34.4, cz - 9.4, cz + 9.4, PG - 0.5, PF, stone);
    skirt(b, cx - 34.4, cx - 17.5, cz - 9.4, cz + 9.4, PG - 0.5, PF, stone);
    skirt(b, cx - 14.0, cx - 3.0, cz + 17.5, cz + 34.0, PG - 0.5, PF, stone);
    skirt(b, cx + 3.0, cx + 14.0, cz + 17.5, cz + 34.0, PG - 0.5, PF, stone);

    // --- Rotunda: broken drum, columns, ruined dome ribs -----------------------
    let (drum, drum_obbs) = crate::engine::mesh_curves::build_cylindrical_wall_ring(
        p(0.0, PF, 0.0),
        16.2,
        17.4,
        14.0,
        32,
        &[(TAU - 0.14, 0.14), (FRAC_PI_2 - 0.21, FRAC_PI_2 + 0.21), (PI - 0.14, PI + 0.14)],
        stone,
        MAT_CARVED_MARBLE,
    );
    b.push_mesh(drum, Mat4::IDENTITY, MASK_STATIC);
    for obb in drum_obbs {
        b.add_wall_obb(obb);
    }
    for k in 0..12 {
        let a = (15.0 + 30.0 * k as f32).to_radians();
        b.add_pantheon_column_collided(p(a.cos() * 13.6, PF, a.sin() * 13.6), 0.55, 12.5, marble);
    }
    // Only the northern half of the dome survives.
    for k in 0..5 {
        let a = PI + k as f32 * PI / 4.0;
        b.push_mesh(
            crate::engine::mesh::build_pantheon_dome_rib(17.0, 4.0, 14.0, 21.0, 0.9, marble.scale(0.9)),
            Mat4::from_translation(p(0.0, PF, 0.0)) * Mat4::from_rotation_y(-a),
            MASK_STATIC,
        );
    }
    for &(dx, dz, s) in &[(-6.0, -12.0, 1.3), (8.0, -11.0, 1.0), (-11.0, 6.0, 0.8)] {
        b.push_mesh(build_rubble_pile(s, stone), Mat4::from_translation(p(dx, PF, dz)), MASK_STATIC);
    }
    // Mirror pool around the dais.
    b.push_mesh(
        build_water_disk_ring(5.2, 11.0, 32, Rgb::new(150, 176, 196)),
        Mat4::from_translation(p(0.0, PF + 0.06, 0.0)),
        MASK_STATIC,
    );
    b.water_zones.push(WaterZone {
        min_x: cx - 9.0,
        max_x: cx + 9.0,
        min_z: cz - 9.0,
        max_z: cz + 9.0,
        surface_y: PF + 0.1,
        exclude_circle: Some((cx, cz, 5.2)),
    });
    b.add_floor_flat(cx - 4.5, cx + 4.5, cz - 4.5, cz + 4.5, PF + 0.35, z, marble, MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    add_tomb(b, tombs, "Pantheon of the Mirror", z, p(0.0, PF + 0.35, -1.2), p(0.0, PF + 0.35, 2.4), 0.0);
    // Parapets on the open podium edges.
    b.add_parapet(cx - 17.5, cx + 17.5, PF, cz - 17.5, cz - 17.1, 1.1, stone);
    for s in [-1.0f32, 1.0] {
        let (xa, xb) = if s > 0.0 { (cx + 17.1, cx + 17.5) } else { (cx - 17.5, cx - 17.1) };
        b.add_parapet(xa, xb, PF, cz - 17.5, cz - 9.4, 1.1, stone);
        b.add_parapet(xa, xb, PF, cz + 9.4, cz + 17.5, 1.1, stone);
        let (xc, xd) = if s > 0.0 { (cx + 14.0, cx + 17.5) } else { (cx - 17.5, cx - 14.0) };
        b.add_parapet(xc, xd, PF, cz + 17.1, cz + 17.5, 1.1, stone);
    }

    // --- East wing: library of the pilgrims (jump the pit, or climb out of it) ---
    let wing = |b: &mut WorldBuilder, x0: f32, x1: f32| {
        wall(b, x0, x1, PF, PF + 8.0, cz - 9.4, cz - 9.0, stone, MAT_STONE);
        wall(b, x0, x1, PF, PF + 8.0, cz + 9.0, cz + 9.4, stone, MAT_STONE);
        b.add_ceiling_slab(x0, x1, PF + 8.0, PF + 8.6, cz - 9.4, cz + 9.4, stone.scale(0.85));
    };
    wing(b, cx + 14.5, cx + 34.4);
    wall(b, cx + 34.0, cx + 34.4, PF, PF + 8.0, cz - 9.4, cz + 9.4, stone, MAT_STONE);
    wing(b, cx - 34.4, cx - 14.5);
    wall(b, cx - 34.4, cx - 34.0, PF, PF + 8.0, cz - 9.4, cz + 9.4, stone, MAT_STONE);

    for &dx in &[19.8, 22.6, 30.0, 32.6] {
        b.add_bookshelf_collided(p(dx, PF, -8.5), 2.4, 3.2, 0.6);
        b.add_bookshelf_collided(p(dx, PF, 8.5), 2.4, 3.2, 0.6);
    }
    // Pit walls (the slabs above are hollow underneath).
    wall(b, cx + 24.6, cx + 25.0, PF - 3.0, PF - 0.5, cz - 9.0, cz + 9.0, dark, MAT_STONE);
    wall(b, cx + 27.4, cx + 27.8, PF - 3.0, PF - 0.5, cz - 9.0, cz + 9.0, dark, MAT_STONE);
    b.add_climb_ladder_or_net(z, p(27.4, PF - 3.0, 0.0), Vec3::NEG_X, 1.1, PF - 3.0, PF, ClimbKind::WoodLadder);
    b.add_prop_box_collided("PantheonReadingTable", build_tavern_table(1.8, 1.0), p(21.0, PF, 0.0), 0.0, 0.92, 0.95, 0.52);
    b.push_mesh(build_candle_cluster(5), Mat4::from_translation(p(21.0, PF + 0.95, 0.0)), MASK_STATIC);
    b.add_prop_box_collided("PantheonLectern", build_tavern_table(1.0, 0.8), p(31.5, PF, 0.0), 0.0, 0.52, 0.95, 0.42);
    b.push_mesh(build_candle_cluster(3), Mat4::from_translation(p(31.5, PF + 0.95, 0.0)), MASK_STATIC);
    for &dx in &[21.0, 31.5] {
        b.static_lights.push(PointLight::new(p(dx, PF + 3.5, 0.0), Rgb::PALE_FLAME, 13.0, 1.3));
    }
    b.static_lights.push(PointLight::new(p(26.2, PF - 1.5, 0.0), Rgb::new(120, 150, 210), 8.0, 0.9));
    add_pickup(
        b,
        pickups,
        100,
        "Pickup_Pantheon_PitPurse",
        "Pilgrim's Ash Purse (400 Ash)",
        z,
        p(26.2, PF - 3.0, 6.5),
        PickupReward::Ash(400),
    );

    // --- West wing: hall of the forgotten statues (floor spikes) ----------------
    for &(dx, dz, yaw) in &[(-22.0, -7.2, 0.0), (-28.0, -7.2, 0.0), (-22.0, 7.2, PI), (-28.0, 7.2, PI)] {
        b.add_statue_collided(p(dx, PF, dz), yaw, 1.0, marble.scale(0.92));
    }
    b.push_mesh(crate::engine::mesh::build_broken_statue(1.2, marble), Mat4::from_translation(p(-31.5, PF, -4.0)), MASK_STATIC);
    traps.push(DungeonTrap {
        id: traps.len(),
        kind: TrapKind::FloorSpikes,
        zone: z,
        pos: p(-25.0, PF, 0.0),
        radius: 1.6,
        period: 3.0,
        phase_offset: 0.0,
        damage: 18.0,
        axis_z: false,
    });
    for &dx in &[-21.0, -31.0] {
        b.static_lights.push(PointLight::new(p(dx, PF + 4.0, 0.0), Rgb::PALE_FLAME, 12.0, 1.1));
    }
    add_pickup(
        b,
        pickups,
        101,
        "Pickup_Pantheon_StatueFirebombs",
        "Pitch Firebomb x2",
        z,
        p(-32.5, PF, 0.0),
        PickupReward::Item(ItemId::PitchFirebomb, 2),
    );

    // --- Parvis & balcony ------------------------------------------------------
    b.add_parapet(cx - 14.0, cx - 13.6, PF, cz + 17.5, cz + 34.0, 1.1, stone);
    b.add_parapet(cx + 13.6, cx + 14.0, PF, cz + 17.5, cz + 34.0, 1.1, stone);
    b.add_parapet(cx - 14.0, cx - 3.0, PF, cz + 33.6, cz + 34.0, 1.1, stone);
    b.add_parapet(cx + 3.0, cx + 14.0, PF, cz + 33.6, cz + 34.0, 1.1, stone);
    for &dx in &[-4.8, 4.8] {
        b.add_brazier_collided(p(dx, PF, 19.6), true, Rgb::EMBER, 14.0, 1.6);
        b.add_brazier_collided(p(dx, PF, 32.6), true, Rgb::EMBER, 12.0, 1.4);
    }
    b.add_ruined_archway(p(0.0, PF, 33.8), 0.0, 6.4, 5.5, marble);
}

// =============================================================================
// 2. PILGRIMS' COL (dressing along the switchbacks)
// =============================================================================
fn build_pilgrims_col(b: &mut WorldBuilder, ow: &OpenWorld) {
    // Waystones and shrines at the hairpins (local coordinates of the pilgrim path).
    for &(u, v) in &[(775.0, 205.0), (650.0, 232.0), (785.0, 262.0)] {
        let pos = OpenWorld::to_world(u, v, ow.height_local(u, v));
        b.add_brazier_collided(pos + Vec3::new(3.6, 0.0, 0.0), true, Rgb::EMBER, 12.0, 1.3);
        b.push_mesh(build_signpost(), Mat4::from_translation(pos + Vec3::new(-3.6, 0.0, 0.0)), MASK_STATIC);
    }
}

// =============================================================================
// 3. HAUTCOL MONASTERY & THE PILGRIM'S REFECTORY
// =============================================================================
fn build_hautcol(b: &mut WorldBuilder, ow: &OpenWorld, tombs: &mut Vec<SpikeTombPoint>, pickups: &mut Vec<WorldPickup>) {
    let z = ZoneId::HautcolMonastery;
    let x0 = crate::game::open_world::OW_ORIGIN_X + SITE_HAUTCOL.min.x; // 6730
    let x1 = crate::game::open_world::OW_ORIGIN_X + SITE_HAUTCOL.max.x; // 6784
    let z0 = crate::game::open_world::OW_ORIGIN_Z + SITE_HAUTCOL.min.y; // -746
    let z1 = crate::game::open_world::OW_ORIGIN_Z + SITE_HAUTCOL.max.y; // -706
    let stone = Rgb::new(140, 132, 120);
    let plaster = Rgb::new(196, 184, 160);
    let timber = Rgb::new(92, 64, 40);
    let warm = Rgb::new(255, 196, 120);
    let crimson = Rgb::new(140, 36, 40);

    // Courtyard and enclosure (east gate on the pilgrim path).
    b.add_floor_flat(x0, x1, z0, z1, MF, z, Rgb::new(120, 116, 108), MAT_COBBLE_ROAD, None, None, MASK_STATIC);
    wall(b, x0, x1, MF, MF + 4.0, z0, z0 + 0.8, stone, MAT_STONE);
    wall(b, x0, x1, MF, MF + 4.0, z1 - 0.8, z1, stone, MAT_STONE);
    wall(b, x0, x0 + 0.8, MF, MF + 4.0, z0, z1, stone, MAT_STONE);
    wall(b, x1 - 0.8, x1, MF, MF + 4.0, z0, -731.0, stone, MAT_STONE);
    wall(b, x1 - 0.8, x1, MF, MF + 4.0, -725.0, z1, stone, MAT_STONE);
    for &gz in &[-731.6, -724.4] {
        b.add_pillar_collided(Vec3::new(x1 - 0.4, MF, gz), 0.6, 5.5, stone);
        b.static_lights.push(PointLight::new(Vec3::new(x1 - 1.4, MF + 4.6, gz), warm, 12.0, 1.3));
    }

    // --- Refectory (x 6734..6758, z -742..-716), door east ---------------------
    let (rx0, rx1, rz0, rz1) = (6734.0, 6758.0, -742.0, -716.0);
    wall(b, rx0 - 0.5, rx1 + 0.5, MF, MF + 5.0, rz0 - 0.5, rz0, plaster, MAT_STONE);
    wall(b, rx0 - 0.5, rx1 + 0.5, MF, MF + 5.0, rz1, rz1 + 0.5, plaster, MAT_STONE);
    wall(b, rx0 - 0.5, rx0, MF, MF + 5.0, rz0, rz1, plaster, MAT_STONE);
    wall(b, rx1, rx1 + 0.5, MF, MF + 5.0, rz0, -731.0, plaster, MAT_STONE);
    wall(b, rx1, rx1 + 0.5, MF, MF + 5.0, -727.0, rz1, plaster, MAT_STONE);
    b.add_ceiling_slab(rx1, rx1 + 0.5, MF + 3.4, MF + 5.0, -731.0, -727.0, plaster.scale(0.9));
    b.add_ceiling_slab(rx0, rx1, MF + 5.0, MF + 5.3, rz0, rz1, timber);
    b.push_mesh(
        build_pitched_roof_and_details(rx1 - rx0 + 1.0, rz1 - rz0 + 1.0, 5.0, 3.6, Rgb::new(70, 74, 84), timber, true, true),
        Mat4::from_translation(Vec3::new((rx0 + rx1) * 0.5, MF, (rz0 + rz1) * 0.5)),
        MASK_STATIC,
    );
    b.chimney_positions.push(Vec3::new(6748.0, MF + 9.0, -740.0));

    // Bar along the south wall (the keeper stands between counter and back bar).
    b.add_prop_box_collided("RefectoryBackBar", build_backbar_bottle_shelf(4.6, 2.5), Vec3::new(6750.0, MF, -716.7), 0.0, 2.3, 2.5, 0.25);
    b.add_prop_box_collided("RefectoryCounter", build_tavern_bar_counter(5.2), Vec3::new(6750.0, MF, -720.8), 0.0, 2.6, 1.15, 0.5);
    b.add_prop_box_collided("RefectoryHearth", build_tavern_hearth_fireplace(2.8, 4.4), Vec3::new(6748.0, MF, -741.1), 0.0, 1.45, 4.2, 0.65);
    b.hearth_positions.push(Vec3::new(6748.0, MF + 0.7, -740.8));
    b.static_lights.push(PointLight::new(Vec3::new(6748.0, MF + 1.5, -739.8), Rgb::EMBER, 16.0, 1.8));
    for &(tx, tz) in &[(6744.0, -728.0), (6752.0, -734.0)] {
        b.add_prop_box_collided("RefectoryTable", build_tavern_table(1.8, 1.2), Vec3::new(tx, MF, tz), 0.0, 0.92, 0.95, 0.62);
        b.add_prop_box_collided("RefectoryBench", build_wooden_bench(3.2), Vec3::new(tx, MF, tz - 1.35), 0.0, 1.6, 0.65, 0.3);
        b.add_prop_box_collided("RefectoryBench", build_wooden_bench(3.2), Vec3::new(tx, MF, tz + 1.35), 0.0, 1.6, 0.65, 0.3);
        b.push_mesh(build_candle_cluster(3), Mat4::from_translation(Vec3::new(tx, MF + 0.95, tz)), MASK_STATIC);
    }
    b.add_prop_cyl_collided("RefectoryBarrel", build_oak_barrel(1.0), Vec3::new(6756.6, MF, -717.4), 0.0, 0.38, 1.0);
    b.add_prop_cyl_collided("RefectoryBarrel", build_oak_barrel(1.0), Vec3::new(6756.6, MF, -718.4), 0.0, 0.38, 1.0);
    b.add_chandelier(Vec3::new(6746.0, MF + 5.0, -729.0), 1.4, warm, 14.0);
    b.add_chandelier(Vec3::new(6752.0, MF + 5.0, -722.5), 1.2, warm, 12.0);
    torch(b, Vec3::new(rx0 + 0.2, MF + 2.4, -726.0), FRAC_PI_2);
    torch(b, Vec3::new(rx1 - 0.2, MF + 2.4, -736.0), -FRAC_PI_2);
    b.push_mesh(
        build_hanging_banner(1.2, 2.6, crimson, Rgb::GOLD),
        Mat4::from_translation(Vec3::new(rx0 + 0.15, MF + 1.6, -722.0)) * Mat4::from_rotation_y(FRAC_PI_2),
        MASK_STATIC,
    );

    // Rentable room (north-west corner) with its coffin tomb.
    wall(b, 6740.0, 6740.4, MF, MF + 5.0, rz0, -740.2, timber, MAT_WOOD);
    wall(b, 6740.0, 6740.4, MF, MF + 5.0, -737.6, -735.2, timber, MAT_WOOD);
    wall(b, rx0, 6740.4, MF, MF + 5.0, -735.6, -735.2, timber, MAT_WOOD);
    b.add_ceiling_slab(6740.0, 6740.4, MF + 3.2, MF + 5.0, -740.2, -737.6, timber);
    add_room_door(b, 6740.0, 6740.4, MF, MF + 3.2, -740.2, -737.6, HAUTCOL_ROOM);
    // Bed head against the west wall, along the south partition: clear of the doorway.
    b.add_prop_box_collided("RefectoryBed", build_inn_bed(crimson), Vec3::new(6735.6, MF, -736.4), FRAC_PI_2, 0.68, 0.95, 1.12);
    b.static_lights.push(PointLight::new(Vec3::new(6737.0, MF + 3.0, -738.5), warm, 9.0, 1.2));
    add_tomb(
        b,
        tombs,
        "Hautcol Refectory Room",
        z,
        Vec3::new(6736.0, MF, -740.3),
        Vec3::new(6736.5, MF, -738.3),
        -FRAC_PI_2,
    );

    // Courtyard: bell tower, well, lanterns.
    b.add_prop_cyl_collided(
        "HautcolBellTower",
        crate::engine::mesh::build_castle_tower(2.6, 14.0, stone),
        Vec3::new(6776.0, MF, -740.0),
        0.0,
        2.6,
        14.0,
    );
    b.static_lights.push(PointLight::new(Vec3::new(6776.0, MF + 12.0, -740.0), warm, 14.0, 1.1));
    b.add_prop_cyl_collided("HautcolWell", build_stone_well(), Vec3::new(6768.0, MF, -716.0), 0.0, 1.32, 3.4);
    for &lz in &[-734.0, -722.0] {
        b.add_prop_cyl_collided("HautcolLamp", build_street_lantern_post(3.6, warm), Vec3::new(6779.5, MF, lz), 0.0, 0.26, 3.6);
        b.static_lights.push(PointLight::new(Vec3::new(6779.5, MF + 3.4, lz), warm, 14.0, 1.3));
    }
    add_pickup(
        b,
        pickups,
        102,
        "Pickup_Hautcol_BloodResin",
        "Blood Resin",
        z,
        Vec3::new(6764.0, MF, -742.5),
        PickupReward::Item(ItemId::BloodResin, 1),
    );

    // Snow pines around the enclosure (on the natural slope).
    for (i, &(u, v)) in [(578.0, 272.0), (574.0, 300.0), (580.0, 326.0), (612.0, 330.0), (650.0, 270.0), (600.0, 268.0)]
        .iter()
        .enumerate()
    {
        let y = ow.height_local(u, v);
        let pos = OpenWorld::to_world(u, v, y - 0.1);
        b.add_snow_pine_collided(pos, 7.0 + (i % 3) as f32 * 1.5, i as f32 * 1.3);
    }
}

// =============================================================================
// 4. FORT OF THE PASS
// =============================================================================
fn build_pass_fort(
    b: &mut WorldBuilder,
    ow: &OpenWorld,
    tombs: &mut Vec<SpikeTombPoint>,
    shortcuts: &mut Vec<ShortcutPoint>,
    fog_gates: &mut Vec<FogGatePoint>,
    pickups: &mut Vec<WorldPickup>,
) {
    let z = ZoneId::PassFort;
    let zk = ZoneId::PassFortKeep;
    let x0 = crate::game::open_world::OW_ORIGIN_X + SITE_PASS_FORT.min.x; // 6904
    let x1 = crate::game::open_world::OW_ORIGIN_X + SITE_PASS_FORT.max.x; // 6984
    let z0 = crate::game::open_world::OW_ORIGIN_Z + SITE_PASS_FORT.min.y; // -561
    let z1 = crate::game::open_world::OW_ORIGIN_Z + SITE_PASS_FORT.max.y; // -497
    let stone = Rgb::new(112, 108, 104);
    let dark = Rgb::new(80, 78, 76);
    let warm = Rgb::new(255, 190, 110);
    let banner = Rgb::new(70, 40, 96);

    b.add_floor_flat(x0, x1, z0, z1, FF, z, Rgb::new(104, 100, 94), MAT_COBBLE_ROAD, None, None, MASK_STATIC);

    // --- Curtain walls (10 m) ---------------------------------------------------
    // North: open main gate x 6911..6919 under the gatehouse.
    wall(b, x0, 6911.0, FF, FF + 10.0, z0, z0 + 1.2, stone, MAT_STONE);
    wall(b, 6919.0, x1, FF, FF + 10.0, z0, z0 + 1.2, stone, MAT_STONE);
    b.add_ceiling_slab(6911.0, 6919.0, FF + 6.0, FF + 10.0, z0, z0 + 1.2, stone.scale(0.9));
    b.push_mesh(build_iron_gate(8.0, 6.0, 1.0), Mat4::from_translation(Vec3::new(6915.0, FF, z0 + 0.6)), MASK_STATIC);
    // West.
    wall(b, x0, x0 + 1.2, FF, FF + 10.0, z0 + 1.2, z1 - 1.2, stone, MAT_STONE);
    // East, with the postern (SC #18) into the barbican.
    b.add_doorway_wall_x(x1 - 0.6, z0 + 1.2, z1 - 1.2, -553.0, -550.0, FF, 10.0, 3.2, 1.2, stone, MAT_STONE, Some(18), None, None);
    // South: the valley gate, barred until Syrith falls.
    wall(b, x0, 6945.0, FF, FF + 10.0, z1 - 1.2, z1, stone, MAT_STONE);
    wall(b, 6953.0, x1, FF, FF + 10.0, z1 - 1.2, z1, stone, MAT_STONE);
    b.add_ceiling_slab(6945.0, 6953.0, FF + 6.0, FF + 10.0, z1 - 1.2, z1, stone.scale(0.9));
    b.push_toggle_mesh(
        build_iron_gate(8.0, 6.0, 0.0),
        Mat4::from_translation(Vec3::new(6949.0, FF, z1 - 0.6)),
        crate::game::world3d::ToggleCond::BossAlive(SYRITH_PASS_BOSS),
    );
    b.walls.push(WallAabb {
        min: Vec3::new(6945.0, FF, z1 - 1.2),
        max: Vec3::new(6953.0, FF + 6.0, z1),
        blocks_while_shortcut_locked: None,
        fog_gate_boss: Some(SYRITH_PASS_BOSS),
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: None,
        blocks_camera_only: false,
    });
    for &gx in &[6943.5, 6954.5] {
        torch(b, Vec3::new(gx, FF + 3.2, z1 - 1.4), PI);
    }

    // --- Inner wall with the portcullis (SC #19, lever on the ward side) --------
    wall(b, x0 + 1.2, 6909.2, FF, FF + 5.1, -541.0, -539.8, stone, MAT_STONE);
    b.add_doorway_wall_z(-540.4, 6909.2, x1 - 1.2, 6936.0, 6944.0, FF, 10.0, 6.0, 1.2, stone, MAT_STONE, Some(19), None, None);

    // --- West rampart: ramp up from the barbican, wall-walk over the inner wall, ladder
    // down into the ward. -----------------------------------------------------------
    b.add_ramp_z(x0 + 1.2, 6909.2, -559.6, -547.0, FF, FF + 6.0, z, stone, 0.0, false, None);
    wall(b, x0 + 1.2, 6909.2, FF, FF + 1.6, -555.0, -551.0, dark, MAT_STONE);
    wall(b, x0 + 1.2, 6909.2, FF, FF + 3.5, -551.0, -547.0, dark, MAT_STONE);
    b.add_floor_flat(x0 + 1.2, 6909.2, -547.0, -537.6, FF + 6.0, z, stone, MAT_STONE, None, None, MASK_STATIC);
    b.add_parapet(6908.8, 6909.2, FF + 6.0, -547.0, -541.0, 1.0, stone);
    b.add_climb_ladder_or_net(z, Vec3::new(6907.2, FF, -537.6), Vec3::Z, 1.1, FF, FF + 6.0, ClimbKind::IronLadder);

    // --- Great hall (x 6912..6936, z -536..-514) ---------------------------------
    let (hx0, hx1, hz0, hz1) = (6912.0, 6936.0, -536.0, -514.0);
    wall(b, hx0, hx1, FF, FF + 8.0, hz0, hz0 + 0.6, dark, MAT_STONE);
    b.add_doorway_wall_z(hz1 - 0.3, hx0, hx1, 6914.0, 6917.0, FF, 8.0, 3.4, 0.6, dark, MAT_STONE, None, None, None);
    // West back door (SC #22) to the rampart strip; main door east.
    b.add_doorway_wall_x(hx0 + 0.3, hz0, hz1, -526.0, -523.0, FF, 8.0, 3.2, 0.6, dark, MAT_STONE, Some(22), None, None);
    b.add_doorway_wall_x(hx1 - 0.3, hz0, hz1, -528.0, -522.0, FF, 8.0, 4.5, 0.6, dark, MAT_STONE, None, None, None);
    b.add_ceiling_slab(hx0, hx1, FF + 8.0, FF + 8.8, hz0, hz1, dark.scale(0.85));
    add_tomb(
        b,
        tombs,
        "Fort of the Pass - Great Hall",
        z,
        Vec3::new(6916.0, FF, -532.0),
        Vec3::new(6916.0, FF, -528.5),
        0.0,
    );
    b.add_prop_box_collided("FortHallTable", build_tavern_table(3.0, 1.2), Vec3::new(6926.0, FF, -525.0), 0.0, 1.5, 0.95, 0.62);
    b.add_prop_box_collided("FortHallBench", build_wooden_bench(3.0), Vec3::new(6926.0, FF, -526.4), 0.0, 1.5, 0.65, 0.3);
    b.add_prop_box_collided("FortHallBench", build_wooden_bench(3.0), Vec3::new(6926.0, FF, -523.6), 0.0, 1.5, 0.65, 0.3);
    b.add_chandelier(Vec3::new(6924.0, FF + 8.0, -529.0), 2.0, warm, 15.0);
    b.add_chandelier(Vec3::new(6924.0, FF + 8.0, -519.0), 2.0, warm, 15.0);
    for &bx in &[6918.0, 6930.0] {
        b.push_mesh(
            build_hanging_banner(1.4, 3.2, banner, Rgb::GOLD),
            Mat4::from_translation(Vec3::new(bx, FF + 3.4, hz0 + 0.7)),
            MASK_STATIC,
        );
    }
    b.add_brazier_collided(Vec3::new(6933.0, FF, -533.0), true, Rgb::EMBER, 12.0, 1.4);

    // --- Cells (x 6912..6930, z -514..-498) -----------------------------------------
    wall(b, hx0, hx0 + 0.6, FF, FF + 5.0, hz1, z1 - 1.2, dark, MAT_STONE);
    b.add_doorway_wall_x(6929.7, hz1, z1 - 1.2, -508.0, -505.0, FF, 5.0, 3.0, 0.6, dark, MAT_STONE, Some(20), None, None);
    b.add_ceiling_slab(hx0, 6930.0, FF + 5.0, FF + 5.6, hz1, z1 - 1.2, dark.scale(0.8));
    wall(b, hx0 + 0.6, 6920.0, FF, FF + 3.0, -504.2, -503.8, Rgb::IRON, MAT_STONE);
    wall(b, 6919.8, 6920.2, FF, FF + 3.0, -503.8, z1 - 1.2, Rgb::IRON, MAT_STONE);
    b.push_mesh(crate::engine::mesh::build_prison_bars(7.4, 3.0), Mat4::from_translation(Vec3::new(6916.3, FF, -504.0)), MASK_STATIC);
    b.add_hanging_cage(Vec3::new(6916.0, FF + 5.0, -501.0), 1.2);
    b.static_lights.push(PointLight::new(Vec3::new(6924.0, FF + 3.5, -510.0), Rgb::EMBER, 10.0, 1.0));
    add_pickup(
        b,
        pickups,
        103,
        "Pickup_PassFort_Cells",
        "Black Iron Shards x3 + Lumen Flashbang",
        z,
        Vec3::new(6926.0, FF, -511.5),
        PickupReward::ShardsAndFlashbang { shards: 3, flashbangs: 1 },
    );

    // --- Watchtower (ladder to a lookout platform) --------------------------------
    let tw = Vec3::new(6974.0, FF, -533.0);
    b.add_prop_cyl_collided("PassWatchtower", crate::engine::mesh::build_castle_tower(3.0, 12.0, stone), tw, 0.0, 3.0, 12.0);
    b.add_floor_flat(tw.x - 3.0, tw.x + 3.0, tw.z - 3.0, tw.z + 3.0, FF + 12.0, z, stone, MAT_STONE, None, None, MASK_STATIC);
    b.add_climb_ladder_or_net(z, Vec3::new(tw.x - 3.0, FF, tw.z), Vec3::NEG_X, 1.1, FF, FF + 12.0, ClimbKind::IronLadder);
    b.static_lights.push(PointLight::new(tw + Vec3::new(0.0, 13.5, 0.0), Rgb::EMBER, 14.0, 1.2));
    add_pickup(
        b,
        pickups,
        104,
        "Pickup_PassFort_Watchtower",
        "Throwing Dagger x5",
        z,
        Vec3::new(tw.x + 1.0, FF + 12.0, tw.z + 1.5),
        PickupReward::Item(ItemId::ThrowingDagger, 5),
    );

    // --- Keep: ramp, landing, fog gate, open-air throne room -----------------------
    b.add_ramp_z(6952.0, 6958.0, -537.0, -526.0, FF, KF, z, stone, 0.0, false, None);
    wall(b, 6951.6, 6952.0, FF, KF - 0.5, -537.0, -516.0, stone, MAT_STONE);
    b.add_floor_flat(6952.0, 6958.0, -526.0, -516.0, KF, z, stone, MAT_STONE, None, None, MASK_STATIC);
    wall(b, 6951.6, 6958.0, FF, KF - 0.5, -516.0, -515.6, stone, MAT_STONE);
    b.add_floor_flat(6958.0, x1 - 1.2, -526.0, z1 - 1.2, KF, zk, Rgb::new(128, 124, 120), MAT_CARVED_MARBLE, None, None, MASK_STATIC);
    wall(b, 6958.0, x1 - 1.2, FF, KF - 0.5, -526.4, -526.0, stone, MAT_STONE);
    wall(b, 6957.6, 6958.0, FF, KF - 0.5, -516.0, z1 - 1.2, stone, MAT_STONE);
    b.add_parapet(6958.4, x1 - 1.2, KF, -526.0, -525.6, 1.2, stone);
    b.add_parapet(6958.0, 6958.4, KF, -516.0, z1 - 1.2, 1.2, stone);
    b.add_doorway_wall_x(6958.0, -526.0, -516.0, -523.0, -519.0, KF, 5.0, 4.0, 0.8, stone, MAT_STONE, None, Some(SYRITH_PASS_BOSS), None);
    fog_gates.push(FogGatePoint {
        boss_idx: SYRITH_PASS_BOSS,
        name: "Throne of the Pass",
        outside_zone: z,
        arena_zone: zk,
        pos: Vec3::new(6956.5, KF, -521.0),
        enter_pos: Vec3::new(6960.5, KF, -521.0),
    });
    for &(cx, cz) in &[(6965.0, -520.0), (6977.0, -520.0), (6965.0, -505.0), (6977.0, -505.0)] {
        b.add_pantheon_column_collided(Vec3::new(cx, KF, cz), 0.6, 6.0, stone.scale(1.1));
    }
    b.add_statue_collided(Vec3::new(6978.5, KF, -501.5), -3.0 * PI / 4.0, 1.3, dark);
    for &(bx, bz) in &[(6961.0, -523.0), (6980.0, -523.0), (6961.0, -501.0)] {
        b.add_brazier_collided(Vec3::new(bx, KF, bz), true, Rgb::EMBER, 14.0, 1.5);
    }

    // --- Shortcuts #18..=#22 -----------------------------------------------------
    let outside_y = ow.height_local(842.5, 471.5) + 0.05;
    let sc = |index: usize,
              name: &'static str,
              zone: ZoneId,
              unlock_pos: Vec3,
              locked_side_pos: Vec3,
              locked_side_zone: ZoneId,
              unlock_message: &'static str,
              lift: bool| ShortcutPoint {
        index,
        name,
        zone,
        unlock_pos,
        locked_side_pos: Some(locked_side_pos),
        locked_side_zone: Some(locked_side_zone),
        gate_pos: unlock_pos,
        gate_yaw: 0.0,
        unlock_message,
        lift_endpoints: lift.then_some((unlock_pos, zone, locked_side_pos, locked_side_zone)),
    };
    debug_assert_eq!(shortcuts.len(), 18);
    shortcuts.push(sc(
        18,
        "Fort East Postern",
        z,
        Vec3::new(6981.6, FF, -551.5),
        Vec3::new(6985.4, outside_y, -551.5),
        ZoneId::FrostpeakOverlook,
        "Unbarred the east postern of the Fort of the Pass!",
        false,
    ));
    shortcuts.push(sc(
        19,
        "Inner Portcullis",
        z,
        Vec3::new(6940.0, FF, -538.4),
        Vec3::new(6940.0, FF, -542.4),
        z,
        "Hauled the chains: the inner portcullis rises!",
        false,
    ));
    shortcuts.push(sc(
        20,
        "Cell Block Door",
        z,
        Vec3::new(6928.4, FF, -506.5),
        Vec3::new(6931.0, FF, -506.5),
        z,
        "Unbolted the cell block door to the ward!",
        false,
    ));
    // Keep lift: from the keep landing down into the great hall (next to the tomb).
    shortcuts.push(sc(
        21,
        "Keep Lift",
        z,
        Vec3::new(6955.0, KF, -518.5),
        Vec3::new(6932.5, FF, -516.5),
        z,
        "Released the keep lift down to the great hall!",
        true,
    ));
    b.push_mesh(crate::engine::mesh::build_cage_lift(2.2, 3.0), Mat4::from_translation(Vec3::new(6932.5, FF, -516.5)), MASK_STATIC);
    shortcuts.push(sc(
        22,
        "Great Hall Back Door",
        z,
        Vec3::new(6913.8, FF, -524.5),
        Vec3::new(6910.4, FF, -524.5),
        z,
        "Unbarred the great hall's back door to the rampart!",
        false,
    ));
}

// =============================================================================
// Inhabitants
// =============================================================================

fn ow() -> &'static OpenWorld {
    static OW: std::sync::OnceLock<OpenWorld> = std::sync::OnceLock::new();
    OW.get_or_init(OpenWorld::new)
}

/// Enemy standing on open-world terrain at local `(u, v)` (zone = the terrain region).
fn on_terrain(id: &str, arch: EnemyArchetype, u: f32, v: f32, level: u32) -> Enemy {
    let w = ow();
    let pos = OpenWorld::to_world(u, v, w.height_local(u, v));
    let zone = w.sample(pos.x, pos.z).map_or(ZoneId::FrostpeakOverlook, |s| s.region.zone());
    Enemy::spawn_scaled(id, arch, zone, pos, level, false)
}

/// Mont Hiemal garrison: Pantheon, Pilgrims' Col, Fort of the Pass and Syrith.
pub fn hiemal_enemies(defeated_bosses: &[bool]) -> Vec<Enemy> {
    use EnemyArchetype as A;
    let syrith_dead = defeated_bosses.get(SYRITH_PASS_BOSS).copied().unwrap_or(false);
    let pz = ZoneId::PantheonMirror;
    let fz = ZoneId::PassFort;
    let p = |dx: f32, dz: f32| Vec3::new(PC_X + dx, PF, PC_Z + dz);
    let f = |x: f32, y: f32, zz: f32| Vec3::new(x, y, zz);
    let mut out = vec![
        // Pantheon (tutorial).
        Enemy::spawn_scaled("Hiemal_StatueHusk", A::HollowHusk, pz, p(-30.0, 3.0), 2, false),
        Enemy::spawn_scaled("Hiemal_LibraryHusk", A::HollowHusk, pz, p(31.0, -5.0), 2, false),
        // Mini-boss: the Warden of the Threshold guards the parvis stair.
        Enemy::spawn_scaled("Hiemal_ThresholdWarden", A::BlackIronKnight, pz, p(0.0, 29.0), 6, false),
        // Fort: barbican, rampart, ward, hall, cells, watchtower.
        Enemy::spawn_scaled("PassFort_BarbicanHusk", A::HollowHusk, fz, f(6925.0, FF, -552.0), 8, false),
        Enemy::spawn_scaled("PassFort_BarbicanHound", A::AshHound, fz, f(6950.0, FF, -550.0), 8, false),
        Enemy::spawn_scaled("PassFort_BarbicanHusk2", A::HollowHusk, fz, f(6966.0, FF, -546.0), 9, false),
        Enemy::spawn_scaled("PassFort_RampartCrossbow", A::BoneCrossbowman, fz, f(6907.2, FF + 6.0, -543.0), 10, false),
        // Mini-boss: the Portcullis Captain holds the lever.
        Enemy::spawn_scaled("PassFort_PortcullisCaptain", A::BlackIronKnight, fz, f(6946.0, FF, -534.0), 13, false),
        Enemy::spawn_scaled("PassFort_HallHusk", A::HollowHusk, fz, f(6928.0, FF, -531.0), 10, false),
        Enemy::spawn_scaled("PassFort_HallFlagellant", A::BloodFlagellant, fz, f(6920.0, FF, -518.0), 11, false),
        Enemy::spawn_scaled("PassFort_CellHusk", A::HollowHusk, fz, f(6922.0, FF, -509.0), 9, false),
        Enemy::spawn_scaled("PassFort_WardHound", A::AshHound, fz, f(6964.0, FF, -534.0), 10, false),
        Enemy::spawn_scaled("PassFort_GateHusk", A::HollowHusk, fz, f(6944.0, FF, -505.0), 10, false),
        Enemy::spawn_scaled("PassFort_TowerCrossbow", A::BoneCrossbowman, fz, f(6975.0, FF + 12.0, -534.5), 11, false),
        // Boss: Syrith, Blade of the Pass.
        Enemy::spawn_scaled("Syrith_Pass", A::Syrith, ZoneId::PassFortKeep, f(6971.0, KF, -512.0), 14, syrith_dead)
            .with_boss_slot(SYRITH_PASS_BOSS),
    ];
    // Pilgrims' Col: husks and hounds on the switchbacks.
    out.push(on_terrain("Col_Husk_01", A::HollowHusk, 738.0, 194.0, 3));
    out.push(on_terrain("Col_Hound_01", A::AshHound, 712.0, 219.0, 4));
    out.push(on_terrain("Col_Husk_02", A::HollowHusk, 717.0, 247.0, 4));
    out.push(on_terrain("Col_Husk_03", A::HollowHusk, 713.0, 279.0, 5));
    out.push(on_terrain("Col_Hound_02", A::AshHound, 700.0, 315.0, 6));
    out.push(on_terrain("Col_Crossbow_01", A::BoneCrossbowman, 725.0, 357.0, 7));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::save::{BOSS_COUNT, SHORTCUT_COUNT};
    use crate::game::world3d::World3D;

    /// Walks `pts` in straight legs with the real player movement + gravity; returns the
    /// final position and zone. Panics when stuck.
    fn walk(world: &World3D, start: Vec3, pts: &[Vec3], unlocked: &[bool], defeated: &[bool]) -> (Vec3, ZoneId) {
        let dt = 1.0f32 / 60.0;
        let mut p = start;
        let mut zone = ZoneId::PantheonMirror;
        let mut vel_y = 0.0f32;
        let mut t = 0.0f32;
        for (wi, goal) in pts.iter().enumerate() {
            let mut stuck = 0;
            let mut best = f32::INFINITY;
            loop {
                let to = Vec3::new(goal.x - p.x, 0.0, goal.z - p.z);
                let d = to.length();
                if d < 0.6 {
                    break;
                }
                let step = to / d * (5.0 * dt).min(d);
                let (np, z, _hit, walked_off) = world.move_actor_player(p, step, 0.4, unlocked, defeated, &[], t);
                p = np;
                zone = z;
                match world.sample_ground_normal_range(p.x, p.y, p.z, -60.0, 0.82, unlocked, &[], Some(t)) {
                    Some((gy, ..)) if p.y - gy <= 0.05 && !walked_off => {
                        p.y = gy;
                        vel_y = 0.0;
                    }
                    Some((gy, ..)) => {
                        vel_y -= 22.0 * dt;
                        p.y = (p.y + vel_y * dt).max(gy);
                        if p.y <= gy {
                            vel_y = 0.0;
                        }
                    }
                    None => panic!("no ground under {p:?} (leg {wi})"),
                }
                t += dt;
                if d < best - 0.02 {
                    best = d;
                    stuck = 0;
                } else {
                    stuck += 1;
                    assert!(stuck < 240, "stuck at {p:?} heading to leg {wi} {goal:?}");
                }
            }
        }
        // Let the actor settle (falls into pits).
        for _ in 0..240 {
            if let Some((gy, ..)) = world.sample_ground_normal_range(p.x, p.y, p.z, -60.0, 0.82, unlocked, &[], Some(t)) {
                vel_y -= 22.0 * dt;
                p.y = (p.y + vel_y * dt).max(gy);
            }
        }
        (p, zone)
    }

    fn v(x: f32, z: f32) -> Vec3 {
        Vec3::new(x, 0.0, z)
    }

    #[test]
    fn hiemal_routes_are_walkable() {
        let mut world = World3D::build();
        world.unlocked_tavern_rooms[HAUTCOL_ROOM] = true;
        let open = [true; SHORTCUT_COUNT];
        let closed = [false; SHORTCUT_COUNT];
        let dead = [true; BOSS_COUNT];
        let alive = [false; BOSS_COUNT];
        let (cx, cz) = (PC_X, PC_Z);
        let tomb = world.tombs[PANTHEON_TOMB].stand_pos;

        // Pantheon: tomb -> parvis -> grand stair -> pilgrim path.
        let (p, _) = walk(&world, tomb, &[v(cx, cz + 22.0), v(cx, cz + 38.0), v(cx, cz + 45.0)], &closed, &alive);
        assert!((p.y - PG).abs() < 1.0, "stair foot at {p:?}");
        // Pantheon east wing: through the drum gap into the library, then fall into the pit.
        let (p, _) = walk(&world, tomb, &[v(cx + 6.0, cz + 2.4), v(cx + 6.0, cz), v(cx + 19.0, cz), v(cx + 19.0, cz + 3.0), v(cx + 23.5, cz + 3.0), v(cx + 26.2, cz + 5.0)], &closed, &alive);
        assert!((p.y - (PF - 3.0)).abs() < 0.3, "pit floor at {p:?}");
        // Pantheon west wing.
        let (p, _) = walk(&world, tomb, &[v(cx - 6.0, cz + 2.4), v(cx - 6.0, cz), v(cx - 32.0, cz)], &closed, &alive);
        assert!((p.y - PF).abs() < 0.3, "statue hall at {p:?}");

        // Hautcol: gate -> refectory -> rented room -> tomb.
        let gate = Vec3::new(6788.0, MF + 0.2, -728.0);
        let (p, z) = walk(
            &world,
            gate,
            &[v(6770.0, -728.0), v(6760.0, -729.0), v(6741.5, -724.0), v(6741.5, -738.9), v(6736.5, -738.3)],
            &closed,
            &alive,
        );
        assert_eq!(z, ZoneId::HautcolMonastery);
        assert!(p.distance(world.tombs[HAUTCOL_TOMB].stand_pos) < 1.0, "room tomb at {p:?}");

        // Fort: barbican -> west rampart ramp -> wall-walk.
        let north = Vec3::new(6915.0, FF, -556.0);
        let (p, _) = walk(&world, north, &[v(6907.2, -558.8), v(6907.2, -547.0), v(6907.2, -538.4)], &closed, &alive);
        assert!((p.y - (FF + 6.0)).abs() < 0.3, "wall-walk at {p:?}");
        // Ward -> keep ramp -> landing; the fog gate holds while Syrith lives.
        let ward = Vec3::new(6940.0, FF, -536.0);
        let up = [v(6955.0, -538.4), v(6955.0, -526.0), v(6955.0, -521.0)];
        let (p, _) = walk(&world, ward, &up, &closed, &alive);
        assert!((p.y - KF).abs() < 0.3, "keep landing at {p:?}");
        let (_, z) = walk(&world, ward, &[up[0], up[1], up[2], v(6966.0, -521.0)], &closed, &dead);
        assert_eq!(z, ZoneId::PassFortKeep);
        // Great hall tomb, cells and the cell block door.
        let (p, _) = walk(&world, Vec3::new(6940.0, FF, -525.0), &[v(6934.0, -525.0), v(6930.0, -529.0), v(6916.0, -528.5)], &closed, &alive);
        assert!(p.distance(world.tombs[PASS_FORT_TOMB].stand_pos) < 1.0, "hall tomb at {p:?}");
        let (p, _) = walk(
            &world,
            Vec3::new(6915.5, FF, -517.0),
            &[v(6915.5, -511.0), v(6926.0, -509.5), v(6928.4, -506.5), v(6933.0, -506.5)],
            &open,
            &alive,
        );
        assert!(p.x > 6931.0, "cell block door at {p:?}");
        // Gates: fog gate and south gate hold while Syrith lives; the portcullis while locked.
        let walls = [false; crate::game::save::DESTROYABLE_WALL_COUNT];
        for g in [Vec3::new(6958.0, KF, -521.0), Vec3::new(6949.0, FF, -497.6)] {
            assert!(world.point_intersects_solid_wall(g, 0.4, &open, &alive, &walls), "gate open at {g:?}");
            assert!(!world.point_intersects_solid_wall(g, 0.4, &open, &dead, &walls), "gate shut at {g:?}");
        }
        let portcullis = Vec3::new(6940.0, FF, -540.4);
        assert!(world.point_intersects_solid_wall(portcullis, 0.4, &closed, &dead, &walls));
        assert!(!world.point_intersects_solid_wall(portcullis, 0.4, &open, &dead, &walls));
        // The south gate opens only after Syrith.
        let inside = Vec3::new(6949.0, FF, -502.0);
        let (p, _) = walk(&world, inside, &[v(6949.0, -490.0)], &open, &dead);
        assert!(p.z > -495.0, "south gate at {p:?}");
    }

    #[test]
    fn hiemal_sites_are_dry_and_level() {
        let w = OpenWorld::new();
        for site in w.sites().iter().copied().filter(|s| !s.wet) {
            for &(fu, fv) in &[(0.1, 0.1), (0.5, 0.5), (0.9, 0.9), (0.1, 0.9), (0.9, 0.1)] {
                let u = site.min.x + (site.max.x - site.min.x) * fu;
                let v = site.min.y + (site.max.y - site.min.y) * fv;
                let h = w.height_local(u, v);
                assert!((h - (site.height - 0.3)).abs() < 0.05, "{} pad at ({u},{v}) = {h}", site.name);
                assert!(w.water_level_local(u, v).is_none(), "{} pad flooded at ({u},{v})", site.name);
            }
        }
        // The Pantheon podium stands on the flat summit plateau.
        for &(dx, dz) in &[(-34.0, 0.0), (34.0, 0.0), (0.0, -17.5), (14.0, 34.0), (-14.0, 34.0), (0.0, 42.0)] {
            let h = w.height_local(SUMMIT_UV.x + dx, SUMMIT_UV.y + dz);
            assert!((h - SUMMIT_HEIGHT).abs() < 0.6, "summit plateau at ({dx},{dz}) = {h}");
        }
    }
}
