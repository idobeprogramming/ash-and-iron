//! Phase 4: Living Towns, Enterable Taverns/Bars with Paid Private Inn Rooms &
//! Iron Spike Tombs, and Whispering Woods!
//! Every single table, bar counter, chair, stool, bed, hearth, well, bonfire,
//! smithy, stall, cart, barrel, lamp, and tree has an exact solid AABB collider!

use crate::engine::mesh::{build_pillar, build_wall_block};
use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{
    PointLight, MAT_COBBLE_ROAD, MAT_DIRT_PATH, MAT_GRASS, MAT_STONE, MAT_WET_STONE, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use crate::game::terrain::TerrainPatch;
use crate::game::world3d::{
    ClimbKind, ClimbPole, ClimbSurface, CrumbleState, CrumblingFloor, PoleKind, WallAabb,
    WorldBuilder, ZoneId, MASK_STATIC,
};
use glam::{Mat4, Vec3};

fn add_tavern_room_door(
    b: &mut WorldBuilder,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    min_z: f32,
    max_z: f32,
    room_idx: usize,
) {
    let cond = crate::game::world3d::ToggleCond::RoomLocked(room_idx);
    let w = (max_x - min_x).abs().max(0.2);
    let h = (max_y - min_y).abs().max(0.2);
    let d = (max_z - min_z).abs().max(0.2);
    let center = Vec3::new((min_x + max_x) * 0.5, min_y, (min_z + max_z) * 0.5);
    b.push_toggle_mesh(
        build_wall_block(w, h, d, Rgb::new(112, 68, 36), MAT_WOOD),
        Mat4::from_translation(center),
        cond,
    );
    b.walls.push(WallAabb {
        min: Vec3::new(min_x, min_y, min_z),
        max: Vec3::new(max_x, max_y, max_z),
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: Some(room_idx),
        blocks_camera_only: false,
    });
}

fn add_pole(
    b: &mut WorldBuilder,
    zone: ZoneId,
    x: f32,
    z: f32,
    bottom_y: f32,
    top_y: f32,
    kind: PoleKind,
) {
    let id = b.climb_poles.len();
    b.push_mesh(
        build_climb_pole((top_y - bottom_y).max(2.0), 0.18, kind as u8),
        Mat4::from_translation(Vec3::new(x, bottom_y, z)),
        MASK_STATIC,
    );
    b.climb_poles.push(ClimbPole {
        id,
        zone,
        x,
        z,
        bottom_y,
        top_y,
        radius: 0.18,
        kind,
    });
}

fn add_climb_wall(
    b: &mut WorldBuilder,
    zone: ZoneId,
    origin: Vec3,
    normal: Vec3,
    width: f32,
    bottom_y: f32,
    top_y: f32,
    kind: ClimbKind,
) {
    let id = b.climb_surfaces.len();
    let h = (top_y - bottom_y).max(1.5);
    let n = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
    let yaw = n.x.atan2(n.z);
    let mesh = match kind {
        ClimbKind::WoodLadder => build_ladder(h, width, false),
        ClimbKind::IronLadder => build_ladder(h, width, true),
        ClimbKind::MossyRockWall => build_climbable_wall_overlay(width, h, 0),
        ClimbKind::IvyCastleWall => build_climbable_wall_overlay(width, h, 1),
        ClimbKind::IronChainNet => build_climbable_wall_overlay(width, h, 2),
    };
    b.push_mesh(
        mesh,
        Mat4::from_translation(Vec3::new(origin.x, bottom_y, origin.z)) * Mat4::from_rotation_y(yaw),
        MASK_STATIC,
    );
    b.climb_surfaces.push(ClimbSurface {
        id,
        zone,
        origin,
        normal: n,
        width,
        bottom_y,
        top_y,
        kind,
        requires_shortcut: None,
    });
}

/// Builds all 3 living towns/taverns + Whispering Woods with full furniture/prop colliders
/// and zero overlapping objects!
pub(crate) fn build_living_towns_and_woods(b: &mut WorldBuilder) {
    let cobble = Rgb::new(98, 92, 84);
    let grass_floor = Rgb::new(56, 86, 46);
    let plaster = Rgb::new(158, 146, 128);
    let timber = Rgb::new(78, 52, 32);
    let roof_red = Rgb::new(108, 48, 38);
    let roof_slate = Rgb::new(54, 62, 74);
    let warm_glow = Rgb::new(255, 198, 108);
    let crimson = Rgb::new(148, 34, 42);

    // =========================================================================
    // ZONE 19: ASHENVALE CROSSROADS (`AshenvaleTown`, Y=12.0, X:-18..22, Z:122..156)
    // =========================================================================
    b.add_floor_flat(-18.0, 22.0, 122.0, 156.0, 12.0, ZoneId::AshenvaleTown, cobble, MAT_DIRT_PATH, None, None, MASK_STATIC);
    b.push_mesh(
        crate::engine::mesh_curves::build_cliff_skirt(
            &[
                Vec3::new(-18.0, 12.0, 128.0),
                Vec3::new(-18.0, 12.0, 156.0),
                Vec3::new(22.0, 12.0, 156.0),
                Vec3::new(22.0, 12.0, 122.0),
                Vec3::new(-18.0, 12.0, 122.0),
            ],
            2.0,
            37,
            Rgb::DARK_STONE,
            MAT_STONE,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    let town_walkway = crate::engine::mesh_curves::catmull_rom_chain(
        &[
            Vec3::new(0.0, 12.025, 155.0),
            Vec3::new(-5.5, 12.025, 148.0),
            Vec3::new(-6.0, 12.025, 139.0),
            Vec3::new(0.0, 12.025, 138.0),
            Vec3::new(21.5, 12.025, 140.0),
        ],
        4,
    );
    let (tw_tris, _) = crate::engine::mesh_curves::build_curved_road(
        &town_walkway,
        3.2,
        0.0,
        ZoneId::AshenvaleTown,
        Rgb::new(112, 104, 92),
        Rgb::DARK_STONE,
        MAT_COBBLE_ROAD,
    );
    b.push_mesh(tw_tris, Mat4::IDENTITY, MASK_STATIC);
    b.add_solid_wall(-18.0, 22.0, 12.0, 16.5, 121.2, 122.0, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(22.0, 22.8, 12.0, 15.5, 122.0, 136.0, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(22.0, 22.8, 12.0, 15.5, 144.0, 156.0, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);

    // Collided Town Square Props (cleanly spaced, zero overlap!)
    b.add_prop_cyl_collided("StoneWell", build_stone_well(), Vec3::new(-2.0, 12.0, 143.0), 0.0, 1.32, 3.4);
    b.add_prop_cyl_collided("BonfirePyre", build_bonfire_pyre(1.05), Vec3::new(-2.0, 12.0, 134.0), 0.0, 1.35, 2.2);
    b.static_lights.push(PointLight::new(Vec3::new(-2.0, 14.0, 134.0), Rgb::EMBER, 22.0, 1.9));
    b.hearth_positions.push(Vec3::new(-2.0, 13.4, 134.0));
    b.add_prop_cyl_collided("Signpost", build_signpost(), Vec3::new(-6.0, 12.0, 151.0), 0.0, 0.25, 2.7);
    b.add_prop_box_collided("Smithy", build_blacksmith_smithy(), Vec3::new(-12.5, 12.0, 139.0), 0.0, 2.7, 3.8, 2.2);
    b.static_lights.push(PointLight::new(Vec3::new(-13.5, 13.5, 138.0), Rgb::EMBER, 15.0, 1.6));
    b.add_prop_box_collided(
        "MarketStall",
        build_market_stall(crimson, Rgb::PALE_FLAME),
        Vec3::new(-13.0, 12.0, 147.0),
        std::f32::consts::FRAC_PI_2,
        1.65,
        2.7,
        0.95,
    );
    b.add_prop_box_collided("ChapelAltar", build_stone_altar(crimson), Vec3::new(-12.0, 12.0, 126.5), 0.0, 1.22, 1.2, 0.58);
    b.add_prop_box_collided("ChapelBench", build_wooden_bench(3.2), Vec3::new(-12.0, 12.0, 131.8), 0.0, 1.6, 0.65, 0.30);
    b.add_prop_box_collided("WoodenCart", build_wooden_cart(), Vec3::new(0.5, 12.0, 149.5), 0.0, 1.05, 1.45, 1.5);

    for &(lx, lz, yaw) in &[(-6.5, 143.0, 0.0), (0.8, 142.0, -1.5), (13.5, 145.0, 3.1), (-15.0, 152.0, 0.5)] {
        b.add_prop_cyl_collided("StreetLamp", build_street_lantern_post(3.6, warm_glow), Vec3::new(lx, 12.0, lz), yaw, 0.26, 3.6);
        b.static_lights.push(PointLight::new(Vec3::new(lx, 15.2, lz), warm_glow, 16.0, 1.45));
    }
    for (i, &(tx, tz)) in [(-15.5, 124.5), (19.5, 148.5), (16.0, 152.5), (-15.5, 154.0)].iter().enumerate() {
        b.add_prop_cyl_collided(
            "TownOak",
            build_ancient_oak_tree(1.15, Rgb::new(56, 102, 48), i as u32),
            Vec3::new(tx, 12.0, tz),
            0.0,
            0.48,
            4.5,
        );
    }
    for &(gx, gz) in &[(-14.0, 133.5), (12.0, 146.5), (18.0, 143.0), (-5.0, 125.0)] {
        b.push_mesh(build_grass_tuft_cluster(1.1, 0.5, Rgb::new(64, 108, 52)), Mat4::from_translation(Vec3::new(gx, 12.0, gz)), MASK_STATIC);
    }

    // --- ENTERABLE TAVERN #0: "THE CINDER & TANKARD" (X: 2..18, Z: 126..140, Y=12.0) ---
    b.add_solid_wall(2.0, 2.5, 12.0, 16.5, 126.0, 131.2, plaster, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(2.0, 2.5, 12.0, 16.5, 134.8, 140.0, plaster, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(2.0, 18.0, 12.0, 16.5, 125.6, 126.2, plaster, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(2.0, 18.0, 12.0, 16.5, 139.8, 140.4, plaster, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(17.5, 18.1, 12.0, 16.5, 126.0, 140.0, plaster, MAT_STONE, MASK_STATIC, None, None, None);
    b.push_mesh(
        build_pitched_roof_and_details(16.0, 14.0, 4.5, 3.2, roof_red, timber, true, true),
        Mat4::from_translation(Vec3::new(10.0, 12.0, 133.0)),
        MASK_STATIC,
    );
    b.chimney_positions.push(Vec3::new(14.5, 21.6, 129.6));
    b.add_floor_flat(2.0, 18.0, 126.0, 140.0, 16.5, ZoneId::AshenvaleTown, roof_red, MAT_WOOD, None, None, MASK_STATIC);
    add_climb_wall(b, ZoneId::AshenvaleTown, Vec3::new(7.5, 12.0, 140.45), Vec3::Z, 1.1, 12.0, 16.5, ClimbKind::WoodLadder);
    add_pole(b, ZoneId::AshenvaleTown, 1.0, 139.2, 12.0, 17.5, PoleKind::Timber);

    // Collided Tavern Interior Furniture (zero walk-through, zero NPC overlap!)
    b.add_prop_box_collided("BarCounter", build_tavern_bar_counter(5.2), Vec3::new(9.5, 12.0, 135.2), 0.0, 2.6, 1.15, 0.50);
    b.add_prop_box_collided("BackBar", build_backbar_bottle_shelf(4.6, 2.5), Vec3::new(9.5, 12.0, 139.3), 0.0, 2.3, 2.5, 0.25);
    b.add_prop_box_collided("TavernHearth", build_tavern_hearth_fireplace(2.8, 4.4), Vec3::new(6.5, 12.0, 126.9), 0.0, 1.45, 4.2, 0.65);
    b.hearth_positions.push(Vec3::new(6.5, 12.7, 127.2));
    b.static_lights.push(PointLight::new(Vec3::new(6.5, 13.5, 128.0), Rgb::EMBER, 16.0, 1.8));
    b.static_lights.push(PointLight::new(Vec3::new(9.5, 15.2, 134.0), warm_glow, 16.0, 1.55));
    b.push_mesh(build_hanging_lantern(1.1, warm_glow), Mat4::from_translation(Vec3::new(9.5, 16.4, 133.5)), MASK_STATIC);
    b.add_prop_box_collided("TavernTable", build_tavern_table(1.8, 1.2), Vec3::new(6.2, 12.0, 130.6), 0.0, 0.92, 0.95, 0.62);
    b.add_prop_box_collided("Chair", build_wooden_chair(), Vec3::new(4.5, 12.0, 130.6), 0.0, 0.28, 0.95, 0.28);
    b.add_prop_cyl_collided("Barstool", build_wooden_stool(), Vec3::new(8.2, 12.0, 133.9), 0.0, 0.22, 0.72);
    b.add_prop_cyl_collided("Barstool", build_wooden_stool(), Vec3::new(10.6, 12.0, 133.9), 0.0, 0.22, 0.72);
    b.add_prop_cyl_collided("Barrel", build_oak_barrel(1.0), Vec3::new(15.8, 12.0, 138.2), 0.0, 0.38, 1.0);

    // PAID PRIVATE INN ROOM #0 (X: 12.4..17.5, Z: 126.2..132.2) — Unlocked for 250 Ash from Bram!
    b.add_solid_wall(12.2, 12.6, 12.0, 16.5, 126.2, 127.8, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(12.2, 12.6, 12.0, 16.5, 130.6, 132.4, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(12.2, 17.5, 12.0, 16.5, 132.0, 132.4, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    add_tavern_room_door(b, 12.2, 12.6, 12.0, 15.2, 127.8, 130.6, 0);
    b.add_prop_box_collided("InnBed", build_inn_bed(crimson), Vec3::new(16.4, 12.0, 130.6), 0.0, 0.68, 0.95, 1.12);
    b.static_lights.push(PointLight::new(Vec3::new(15.0, 14.5, 129.0), warm_glow, 10.0, 1.3));
    b.add_tomb_collided(Vec3::new(15.8, 12.0, 128.0), -std::f32::consts::FRAC_PI_2);

    // =========================================================================
    // ZONE 20: WHISPERING WOODS (`WhisperingWoods`, Y=12.0, X:32..88, Z:122..154)
    // =========================================================================
    b.add_floor_flat(22.0, 32.0, 136.0, 144.0, 12.0, ZoneId::WhisperingWoods, cobble, MAT_STONE, None, None, MASK_STATIC);
    b.push_mesh(
        build_stone_arch_bridge(10.0, 7.6, 2, Rgb::STONE),
        Mat4::from_translation(Vec3::new(27.0, 12.0, 140.0)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
        MASK_STATIC,
    );
    let mut ww_terrain = TerrainPatch::new_flat(
        32.0,
        122.0,
        4.0,
        14,
        8,
        12.0,
        ZoneId::WhisperingWoods,
        MAT_GRASS,
        grass_floor,
    );
    ww_terrain.sculpt_with(|wx, wz, base| base + TerrainPatch::fbm2(wx, wz, 0.06, 3, 202) * 1.4);
    ww_terrain.flatten_rect(32.0, 36.0, 134.0, 146.0, 12.0, 4.0);
    ww_terrain.flatten_rect(84.0, 88.0, 134.0, 142.0, 12.0, 4.0);
    ww_terrain.flatten_rect(64.0, 80.0, 128.0, 144.0, 12.0, 4.0);
    ww_terrain.flatten_rect(64.0, 76.0, 122.0, 126.0, 12.0, 4.0);
    ww_terrain.flatten_rect(32.0, 88.0, 151.0, 154.0, 12.0, 3.0);
    for &(fx, fz, rad) in &[
        (42.0, 138.0, 3.8),
        (52.0, 138.0, 3.8),
        (56.0, 138.0, 3.6),
        (64.0, 138.0, 3.8),
        (56.0, 148.0, 3.5),
        (80.0, 128.0, 3.6),
        (63.0, 136.0, 3.2),
    ] {
        ww_terrain.flatten_circle(fx, fz, rad, 12.0, 3.5);
    }
    let ww_trail = crate::engine::mesh_curves::catmull_rom_chain(
        &[
            Vec3::new(32.0, 12.0, 140.0),
            Vec3::new(42.0, 12.0, 135.0),
            Vec3::new(52.0, 12.0, 141.0),
            Vec3::new(70.0, 12.0, 146.0),
            Vec3::new(88.0, 12.0, 138.0),
        ],
        4,
    );
    ww_terrain.blend_road_spline(&ww_trail, 2.2, 2.8, MAT_DIRT_PATH, Rgb::new(104, 82, 58));
    b.add_terrain_patch(ww_terrain, 10.0);
    for (idx, &(tx, tz, sc, kind)) in [
        (38.0, 127.0, 1.35, 0u8), (46.0, 149.0, 1.25, 2), (54.0, 126.0, 1.40, 0),
        (64.0, 148.0, 1.30, 0), (76.0, 126.0, 1.35, 2), (82.0, 146.0, 1.45, 0),
        (42.0, 132.0, 1.15, 2), (72.0, 150.0, 1.20, 2), (84.0, 132.0, 1.30, 0),
        (36.0, 148.0, 1.25, 0),
    ]
    .iter()
    .enumerate()
    {
        let mesh = if kind == 0 {
            build_ancient_oak_tree(sc, Rgb::new(48, 96, 44), idx as u32 + 120)
        } else {
            build_lush_pine_tree(sc, false)
        };
        let ty = b.terrain_height_at(tx, tz, 12.0);
        b.add_prop_cyl_collided("WoodsTree", mesh, Vec3::new(tx, ty, tz), 0.0, 0.50 * sc, 4.5 * sc);
    }
    for &(gx, gz) in &[
        (38.0, 138.0), (46.0, 136.0), (50.0, 142.0), (60.0, 132.0), (62.0, 144.0),
        (74.0, 138.0), (80.0, 138.0), (48.0, 128.0),
    ] {
        let gy = b.terrain_height_at(gx, gz, 12.0);
        b.push_mesh(build_grass_tuft_cluster(1.4, 0.6, Rgb::new(56, 108, 48)), Mat4::from_translation(Vec3::new(gx, gy, gz)), MASK_STATIC);
        let fy = b.terrain_height_at(gx + 1.2, gz - 0.8, 12.0);
        b.push_mesh(build_fern_bush(1.0, Rgb::new(44, 92, 46)), Mat4::from_translation(Vec3::new(gx + 1.2, fy, gz - 0.8)), MASK_STATIC);
    }
    let cy = b.terrain_height_at(52.0, 138.0, 12.0);
    b.add_prop_cyl_collided("WoodsCampfire", build_campfire(1.1), Vec3::new(52.0, cy, 138.0), 0.0, 0.72, 1.1);
    b.static_lights.push(PointLight::new(Vec3::new(52.0, cy + 1.0, 138.0), Rgb::EMBER, 18.0, 1.75));
    b.hearth_positions.push(Vec3::new(52.0, cy + 0.6, 138.0));
    let ly = b.terrain_height_at(45.0, 143.0, 12.0);
    b.add_prop_box_collided("FallenLog", build_fallen_log(4.5, 0.42, Rgb::new(52, 98, 48)), Vec3::new(45.0, ly, 143.0), 0.0, 2.25, 0.85, 0.45);
    let my = b.terrain_height_at(62.0, 128.0, 12.0);
    b.add_prop_box_collided("MossyBoulder", build_mossy_boulder(1.4, 1.0, 1.2, Rgb::DARK_STONE, Rgb::new(52, 98, 48)), Vec3::new(62.0, my, 128.0), 0.0, 1.12, 1.0, 0.96);
    b.add_floor_flat(66.0, 78.0, 130.0, 142.0, 16.0, ZoneId::WhisperingWoods, Rgb::STONE, MAT_STONE, None, None, MASK_STATIC);
    b.add_solid_wall(66.0, 78.0, 12.0, 16.0, 130.0, 142.0, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    add_climb_wall(b, ZoneId::WhisperingWoods, Vec3::new(65.8, 12.0, 136.0), -Vec3::X, 3.4, 12.0, 16.0, ClimbKind::IvyCastleWall);
    add_pole(b, ZoneId::WhisperingWoods, 79.2, 136.0, 12.0, 17.0, PoleKind::Vine);
    let cf_id = b.crumbling_floors.len();
    b.crumbling_floors.push(CrumblingFloor {
        id: cf_id,
        zone: ZoneId::WhisperingWoods,
        min_x: 61.5,
        max_x: 64.5,
        min_z: 134.5,
        max_z: 137.5,
        surface_y: 14.5,
        collapse_delay: 0.72,
        respawn_delay: 8.0,
        is_wood: false,
        is_secret_drop: false,
        state: CrumbleState::Intact,
    });

    // =========================================================================
    // ZONE 21: MIREWATCH LANDING (`MirewatchHamlet`, Y=2.35, X:-102..-74, Z:128..156)
    // =========================================================================
    b.add_floor_flat(-102.0, -74.0, 128.0, 156.0, 2.35, ZoneId::MirewatchHamlet, Rgb::new(88, 70, 52), MAT_WOOD, None, None, MASK_STATIC);
    // Ground lakeside timber dock with submerged wooden pilings & stone bank skirt down to lakebed (Y = -6.0)
    for &(px, pz) in &[
        (-100.5, 130.0), (-90.0, 129.0), (-76.0, 129.0),
        (-100.5, 142.0), (-100.5, 154.0), (-88.0, 154.5), (-76.0, 154.5),
    ] {
        b.push_mesh(
            build_pillar(0.38, 8.35, timber.scale(0.85)),
            Mat4::from_translation(Vec3::new(px, -6.0, pz)),
            MASK_STATIC,
        );
    }
    b.push_mesh(
        crate::engine::mesh_curves::build_cliff_skirt(
            &[
                Vec3::new(-102.0, 2.35, 128.0),
                Vec3::new(-74.0, 2.35, 128.0),
                Vec3::new(-74.0, 2.35, 156.0),
                Vec3::new(-102.0, 2.35, 156.0),
            ],
            -6.0,
            43,
            Rgb::new(52, 54, 62),
            MAT_STONE,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    b.add_solid_wall(-96.0, -80.0, 2.35, 6.85, 130.6, 131.2, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(-96.4, -95.8, 2.35, 6.85, 131.0, 144.0, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(-80.2, -79.6, 2.35, 6.85, 131.0, 144.0, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(-96.0, -90.0, 2.35, 6.85, 143.6, 144.2, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(-86.0, -80.0, 2.35, 6.85, 143.6, 144.2, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.push_mesh(
        build_pitched_roof_and_details(16.0, 13.0, 4.5, 2.8, roof_slate, timber, true, true),
        Mat4::from_translation(Vec3::new(-88.0, 2.35, 137.5)),
        MASK_STATIC,
    );
    b.chimney_positions.push(Vec3::new(-83.5, 11.4, 134.5));
    b.add_floor_flat(-96.0, -80.0, 131.0, 144.0, 6.85, ZoneId::MirewatchHamlet, roof_slate, MAT_WOOD, None, None, MASK_STATIC);
    add_pole(b, ZoneId::MirewatchHamlet, -97.0, 143.0, 2.35, 7.6, PoleKind::Timber);
    b.add_prop_box_collided("AnchorBar", build_tavern_bar_counter(4.0), Vec3::new(-88.2, 2.35, 138.6), 0.0, 2.0, 1.15, 0.48);
    b.add_prop_box_collided("AnchorHearth", build_tavern_hearth_fireplace(2.6, 4.2), Vec3::new(-93.2, 2.35, 132.0), 0.0, 1.35, 4.0, 0.65);
    b.hearth_positions.push(Vec3::new(-93.2, 3.0, 132.2));
    b.static_lights.push(PointLight::new(Vec3::new(-90.0, 5.2, 137.5), warm_glow, 18.0, 1.6));
    b.add_prop_box_collided("AnchorTable", build_tavern_table(1.7, 1.1), Vec3::new(-92.5, 2.35, 140.4), 0.0, 0.86, 0.95, 0.56);
    b.add_prop_cyl_collided("DockBarrel", build_oak_barrel(1.0), Vec3::new(-99.5, 2.35, 150.5), 0.0, 0.38, 1.0);
    b.add_prop_cyl_collided("DockLamp", build_street_lantern_post(3.4, warm_glow), Vec3::new(-92.0, 2.35, 151.0), 0.0, 0.26, 3.4);
    b.static_lights.push(PointLight::new(Vec3::new(-92.0, 5.4, 151.0), warm_glow, 16.0, 1.4));

    // PAID PRIVATE INN ROOM #1 (X:-85.5..-80.2, Z:131.2..136.2)
    b.add_solid_wall(-85.7, -85.3, 2.35, 6.85, 131.2, 136.2, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(-85.5, -83.4, 2.35, 6.85, 136.0, 136.4, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    add_tavern_room_door(b, -83.4, -80.2, 2.35, 5.5, 136.0, 136.4, 1);
    b.add_prop_box_collided("InnBed1", build_inn_bed(Rgb::new(48, 86, 128)), Vec3::new(-81.2, 2.35, 132.6), 0.0, 0.68, 0.95, 1.10);
    b.add_tomb_collided(Vec3::new(-82.8, 2.35, 132.4), 0.0);

    // =========================================================================
    // ZONE 22: IRONHEARTH OUTPOST (`IronhearthCamp`, Y=-12.0, X:-84..-48, Z:68..95)
    // =========================================================================
    b.add_floor_flat(-84.0, -48.0, 68.0, 95.0, -12.0, ZoneId::IronhearthCamp, Rgb::new(46, 40, 44), MAT_WET_STONE, None, None, MASK_STATIC);
    b.add_prop_cyl_collided("SiegePyre", build_bonfire_pyre(1.1), Vec3::new(-78.5, -12.0, 82.0), 0.0, 1.35, 2.2);
    b.static_lights.push(PointLight::new(Vec3::new(-78.5, -10.2, 82.0), Rgb::EMBER, 20.0, 1.9));
    b.hearth_positions.push(Vec3::new(-78.5, -10.8, 82.0));
    b.add_prop_box_collided("SiegeRack", build_weapon_rack(), Vec3::new(-76.0, -12.0, 71.5), 0.0, 0.85, 1.8, 0.35);
    b.add_prop_cyl_collided("CharredTree", build_charred_ash_tree(1.3), Vec3::new(-51.5, -12.0, 71.5), 0.0, 0.45, 4.2);

    b.add_solid_wall(-70.0, -52.0, -12.0, -7.5, 73.6, 74.2, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-70.0, -52.0, -12.0, -7.5, 87.8, 88.4, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-52.4, -51.8, -12.0, -7.5, 74.0, 88.0, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-70.4, -69.8, -12.0, -7.5, 74.0, 79.5, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-70.4, -69.8, -12.0, -7.5, 83.5, 88.0, Rgb::DARK_STONE, MAT_STONE, MASK_STATIC, None, None, None);
    b.push_mesh(
        build_pitched_roof_and_details(18.0, 14.0, 4.5, 3.0, Rgb::new(42, 34, 38), timber, true, true),
        Mat4::from_translation(Vec3::new(-61.0, -12.0, 81.0)),
        MASK_STATIC,
    );
    b.chimney_positions.push(Vec3::new(-56.0, -2.5, 77.8));
    b.add_prop_box_collided(
        "FlagonBar",
        build_tavern_bar_counter(4.6),
        Vec3::new(-61.8, -12.0, 82.0),
        std::f32::consts::FRAC_PI_2,
        2.3,
        1.15,
        0.48,
    );
    b.add_prop_box_collided(
        "FlagonHearth",
        build_tavern_hearth_fireplace(2.8, 4.2),
        Vec3::new(-65.5, -12.0, 86.8),
        std::f32::consts::PI,
        1.45,
        4.0,
        0.65,
    );
    b.hearth_positions.push(Vec3::new(-65.5, -11.3, 86.4));
    b.static_lights.push(PointLight::new(Vec3::new(-63.0, -9.2, 81.5), Rgb::EMBER, 18.0, 1.75));
    b.add_prop_box_collided("FlagonTable", build_tavern_table(1.8, 1.2), Vec3::new(-66.0, -12.0, 77.8), 0.0, 0.92, 0.95, 0.62);
    add_climb_wall(b, ZoneId::IronhearthCamp, Vec3::new(-61.0, -12.0, 88.45), Vec3::Z, 1.1, -12.0, -7.5, ClimbKind::IronLadder);

    // PAID PRIVATE INN ROOM #2 (X:-59.0..-52.4, Z:74.2..79.4)
    b.add_solid_wall(-59.2, -58.8, -12.0, -7.5, 74.2, 79.6, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    b.add_solid_wall(-59.0, -56.6, -12.0, -7.5, 79.2, 79.6, timber, MAT_WOOD, MASK_STATIC, None, None, None);
    add_tavern_room_door(b, -56.6, -52.4, -12.0, -8.8, 79.2, 79.6, 2);
    b.add_prop_box_collided("InnBed2", build_inn_bed(crimson), Vec3::new(-53.5, -12.0, 76.2), 0.0, 0.68, 0.95, 1.10);
    b.add_tomb_collided(Vec3::new(-55.6, -12.0, 75.5), 0.0);
}
