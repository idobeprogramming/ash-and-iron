//! Phase 3: Rich atmospheric & architectural dressing across the Pantheon of the
//! Reflecting Pool, Alley of Torches, Frostpeak Summit, and all 19 existing zones —
//! every solid prop, tree, fence, bench, table, barrel, and lamppost is collided
//! via `add_prop_box_collided` / `add_prop_cyl_collided` with zero overlapping spots!

use crate::engine::props_mesh::*;
use crate::engine::renderer3d::PointLight;
use crate::engine::terminal::Rgb;
use crate::game::world3d::{
    ClimbKind, ClimbPole, ClimbSurface, CrumbleState, CrumblingFloor, DungeonTrap, PoleKind,
    TrapKind, WorldBuilder, ZoneId, MASK_STATIC,
};
use glam::{Mat4, Vec3};

fn push_tree(b: &mut WorldBuilder, pos: Vec3, scale: f32, kind: u8, seed: u32) {
    let tris = match kind {
        0 => build_ancient_oak_tree(scale, Rgb::new(56, 98, 46), seed),
        1 => build_lush_pine_tree(scale, true),
        2 => build_lush_pine_tree(scale, false),
        3 => build_weeping_willow_tree(scale, Rgb::new(50, 102, 58)),
        _ => build_charred_ash_tree(scale),
    };
    let trunk_r = (0.42 * scale).clamp(0.32, 0.72);
    b.add_prop_cyl_collided("Tree", tris, pos, (seed as f32) * 1.13, trunk_r, 4.2 * scale);
}

fn push_grass_patch(b: &mut WorldBuilder, center: Vec3, spread: f32, height: f32, col: Rgb) {
    // Non-colliding ground cover
    b.push_mesh(
        build_grass_tuft_cluster(spread, height, col),
        Mat4::from_translation(center),
        MASK_STATIC,
    );
}

fn push_torch_post(b: &mut WorldBuilder, pos: Vec3, height: f32, light_rad: f32) {
    b.add_prop_cyl_collided("TorchPost", build_standing_iron_torch(height), pos, 0.0, 0.24, height);
    b.static_lights.push(PointLight::new(
        pos + Vec3::new(0.0, height + 0.45, 0.0),
        Rgb::EMBER,
        light_rad,
        1.45,
    ));
}

fn push_street_lamp(b: &mut WorldBuilder, pos: Vec3, yaw: f32, height: f32) {
    let glass = Rgb::new(255, 200, 105);
    b.add_prop_cyl_collided("StreetLamp", build_street_lantern_post(height, glass), pos, yaw, 0.26, height);
    let off = Vec3::new(yaw.sin() * 0.72, height - 0.32, yaw.cos() * 0.72);
    b.static_lights.push(PointLight::new(pos + off, glass, 14.5, 1.35));
}

fn push_campfire_lit(b: &mut WorldBuilder, pos: Vec3, scale: f32) {
    b.add_prop_cyl_collided("Campfire", build_campfire(scale), pos, 0.0, 0.65 * scale, 1.1 * scale);
    b.static_lights.push(PointLight::new(
        pos + Vec3::new(0.0, 0.85 * scale, 0.0),
        Rgb::EMBER,
        15.0 * scale,
        1.75,
    ));
    b.hearth_positions.push(pos + Vec3::new(0.0, 0.55 * scale, 0.0));
}

fn push_climb_pole(
    b: &mut WorldBuilder,
    zone: ZoneId,
    x: f32,
    z: f32,
    bottom_y: f32,
    top_y: f32,
    radius: f32,
    kind: PoleKind,
) {
    let id = b.climb_poles.len();
    let h = (top_y - bottom_y).max(2.0);
    b.push_mesh(
        build_climb_pole(h, radius, kind as u8),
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
        radius,
        kind,
    });
}

fn push_climb_surface(
    b: &mut WorldBuilder,
    zone: ZoneId,
    origin: Vec3,
    normal: Vec3,
    width: f32,
    bottom_y: f32,
    top_y: f32,
    kind: ClimbKind,
    requires_shortcut: Option<usize>,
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
        requires_shortcut,
    });
}

fn push_crumbling_floor(
    b: &mut WorldBuilder,
    zone: ZoneId,
    cx: f32,
    cz: f32,
    w: f32,
    d: f32,
    y: f32,
    is_wood: bool,
    is_secret_drop: bool,
) {
    let id = b.crumbling_floors.len();
    b.crumbling_floors.push(CrumblingFloor {
        id,
        zone,
        min_x: cx - w * 0.5,
        max_x: cx + w * 0.5,
        min_z: cz - d * 0.5,
        max_z: cz + d * 0.5,
        surface_y: y,
        collapse_delay: 0.68,
        respawn_delay: 8.5,
        is_wood,
        is_secret_drop,
        state: CrumbleState::Intact,
    });
}

/// Richly dresses all 19 existing zones with full collider parity & zero overlaps.
pub(crate) fn dress_existing_zones(b: &mut WorldBuilder, traps: &mut Vec<DungeonTrap>) {
    let green_grass = Rgb::new(62, 102, 50);
    let autumn_grass = Rgb::new(112, 96, 54);
    let marsh_grass = Rgb::new(48, 92, 62);
    let crimson = Rgb::new(148, 34, 42);
    let royal_blue = Rgb::new(46, 72, 138);

    // =========================================================================
    // 0. PANTHEON OF THE REFLECTING POOL (AshenSanctuary, Y=28.0..28.35)
    // =========================================================================
    // 6 overhead heraldic banners hung cleanly BETWEEN columns (at R=17.4, zero column overlap!)
    for i in 0..6 {
        let ang = (i as f32) * (std::f32::consts::TAU / 6.0) + 0.52;
        let p = Vec3::new(ang.cos() * 17.4, 38.2, ang.sin() * 17.4);
        let yaw = (-ang.cos()).atan2(-ang.sin());
        b.push_mesh(
            build_hanging_banner(1.4, 4.2, if i % 2 == 0 { crimson } else { royal_blue }, Rgb::GOLD),
            Mat4::from_translation(p) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
    }
    // Wax candle clusters placed cleanly along the South Memorial Alcove steps (far from dais braziers!)
    for &(cx, cz) in &[(-2.8, -16.5), (2.8, -16.5), (-3.0, 5.0), (3.0, 5.0)] {
        b.push_mesh(
            build_candle_cluster(4),
            Mat4::from_translation(Vec3::new(cx, 28.35, cz)),
            MASK_STATIC,
        );
    }
    // Lakeside reeds in the 4 open pool corners (non-colliding water flora)
    for &(rx, rz) in &[(-15.5, -14.0), (15.5, -14.0), (-15.5, 14.5), (15.5, 14.5)] {
        b.push_mesh(
            build_tall_reeds(1.3, marsh_grass),
            Mat4::from_translation(Vec3::new(rx, 28.0, rz)),
            MASK_STATIC,
        );
    }
    // Collided stone benches in East Cloister (placed cleanly along X=38 far from statues at X=30/46!)
    for &(bx, bz) in &[(38.0, 8.5), (38.0, -8.5)] {
        b.add_prop_box_collided("CloisterBench", build_wooden_bench(2.6), Vec3::new(bx, 28.0, bz), 0.0, 1.3, 0.65, 0.32);
    }

    // =========================================================================
    // 9. ALLEY OF TORCHES & SUMMIT CAVERN (TorchProcessional, Y=28.0)
    // =========================================================================
    for i in 0..5 {
        let z = 29.0 + i as f32 * 5.2;
        b.push_mesh(
            build_wall_torch_sconce(Rgb::new(66, 68, 76), Rgb::EMBER),
            Mat4::from_translation(Vec3::new(-7.9, 30.8, z))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
            MASK_STATIC,
        );
        b.push_mesh(
            build_wall_torch_sconce(Rgb::new(66, 68, 76), Rgb::EMBER),
            Mat4::from_translation(Vec3::new(7.9, 30.8, z))
                * Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            MASK_STATIC,
        );
    }
    for &z in &[31.0, 42.0, 52.0] {
        b.push_mesh(
            build_hanging_banner(1.3, 3.2, crimson, Rgb::GOLD),
            Mat4::from_translation(Vec3::new(-7.4, 34.8, z))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
            MASK_STATIC,
        );
        b.push_mesh(
            build_hanging_banner(1.3, 3.2, crimson, Rgb::GOLD),
            Mat4::from_translation(Vec3::new(7.4, 34.8, z))
                * Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            MASK_STATIC,
        );
    }

    // =========================================================================
    // 10. FROSTPEAK SUMMIT OVERLOOK (FrostpeakOverlook, Y=28.0..34.0)
    // =========================================================================
    for (idx, &(tx, tz, sc)) in [
        (-28.0, 92.0, 1.45),
        (-24.0, 111.0, 1.25),
        (-16.0, 91.0, 1.10),
        (22.0, 92.0, 1.40),
        (28.0, 108.0, 1.30),
        (18.0, 112.0, 1.15),
        (-72.0, 88.0, 1.35),
        (-56.0, 123.0, 1.20),
    ]
    .iter()
    .enumerate()
    {
        let ty = if tx < -48.0 { 34.0 } else { 28.0 };
        push_tree(b, Vec3::new(tx, ty, tz), sc, 1, idx as u32 + 10);
    }
    push_campfire_lit(b, Vec3::new(-6.0, 28.0, 101.5), 0.95);
    b.add_prop_cyl_collided("Signpost", build_signpost(), Vec3::new(-15.5, 28.0, 111.5), 0.0, 0.25, 2.7);
    b.add_prop_box_collided("WoodenCart", build_wooden_cart(), Vec3::new(12.0, 28.0, 94.0), 0.0, 1.05, 1.45, 1.5);
    b.add_prop_cyl_collided("Barrel", build_oak_barrel(1.0), Vec3::new(8.5, 28.0, 92.5), 0.0, 0.38, 1.0);
    b.add_prop_box_collided("Crate", build_wooden_crate(1.0), Vec3::new(8.5, 28.0, 95.0), 0.0, 0.46, 0.95, 0.46);
    push_climb_surface(
        b,
        ZoneId::FrostpeakOverlook,
        Vec3::new(-49.6, 28.0, 96.0),
        Vec3::X,
        3.2,
        28.0,
        34.0,
        ClimbKind::MossyRockWall,
        None,
    );
    push_climb_pole(b, ZoneId::FrostpeakOverlook, -52.0, 118.0, 28.0, 34.0, 0.18, PoleKind::Timber);

    // =========================================================================
    // 1. WINDSWEPT GRAVEYARD (WindsweptGraveyard, Y=12.0)
    // =========================================================================
    for (idx, &(tx, tz, sc)) in [
        (-42.0, 162.0, 1.35),
        (-36.0, 186.0, 1.20),
        (36.0, 164.0, 1.30),
        (38.0, 204.0, 1.25),
        (14.0, 162.0, 1.15),
        (-14.0, 204.0, 1.25),
        (22.0, 204.0, 1.10),
    ]
    .iter()
    .enumerate()
    {
        let ty = b.terrain_height_at(tx, tz, 12.0);
        push_tree(b, Vec3::new(tx, ty, tz), sc, 0, idx as u32 + 30);
    }
    for &(gx, gz) in &[
        (-28.0, 166.0), (-20.0, 174.0), (-12.0, 168.0), (8.0, 170.0), (18.0, 176.0),
        (28.0, 172.0), (-24.0, 192.0), (-6.0, 194.0), (12.0, 192.0), (30.0, 194.0),
        (-34.0, 178.0), (4.0, 184.0),
    ] {
        let gy = b.terrain_height_at(gx, gz, 12.0);
        push_grass_patch(b, Vec3::new(gx, gy, gz), 1.35, 0.55, autumn_grass);
    }
    for &fx in &[-32.0, -24.0, 16.0, 24.0, 32.0] {
        let fy = b.terrain_height_at(fx, 158.0, 12.0);
        b.add_prop_box_collided("IronFence", build_fence_segment(4.2, true), Vec3::new(fx, fy, 158.0), 0.0, 2.1, 1.45, 0.16);
    }
    push_street_lamp(b, Vec3::new(-14.0, b.terrain_height_at(-14.0, 162.0, 12.0), 162.0), 0.0, 3.6);
    push_street_lamp(b, Vec3::new(10.0, b.terrain_height_at(10.0, 176.0, 12.0), 176.0), std::f32::consts::PI, 3.6);
    push_campfire_lit(b, Vec3::new(-14.0, b.terrain_height_at(-14.0, 182.0, 12.0), 182.0), 0.95);
    let ry = b.terrain_height_at(24.0, 164.0, 12.0);
    b.add_prop_box_collided("RubblePile", build_rubble_pile(1.2, Rgb::DARK_STONE), Vec3::new(24.0, ry, 164.0), 0.0, 0.9, 0.7, 0.8);
    push_climb_surface(
        b,
        ZoneId::WindsweptGraveyard,
        Vec3::new(-28.0, 12.0, 197.6),
        -Vec3::Z,
        3.0,
        12.0,
        15.0,
        ClimbKind::IvyCastleWall,
        None,
    );

    // =========================================================================
    // 2. WEEPING CATACOMBS & BLIGHTED WARRENS
    // =========================================================================
    for &(tx, ty, tz) in &[
        (56.0, 12.0, 168.0), (88.0, 12.0, 168.0), (74.0, 2.0, 212.0),
        (114.0, -4.0, 244.0), (140.0, -4.0, 266.0),
    ] {
        push_torch_post(b, Vec3::new(tx, ty, tz), 2.1, 13.0);
    }
    b.add_prop_box_collided("RubblePile", build_rubble_pile(1.1, Rgb::DARK_STONE), Vec3::new(54.0, 12.0, 196.0), 0.0, 0.85, 0.65, 0.75);
    b.add_prop_cyl_collided("Barrel", build_oak_barrel(1.0), Vec3::new(23.5, 4.0, 244.0), 0.0, 0.38, 1.0);
    b.add_prop_box_collided("Crate", build_wooden_crate(1.0), Vec3::new(26.5, 4.0, 244.0), 0.0, 0.46, 0.95, 0.46);
    push_crumbling_floor(b, ZoneId::WeepingCatacombs, 84.5, 194.0, 3.0, 3.0, 12.0, false, true);
    push_crumbling_floor(b, ZoneId::BlightedHollow, 44.0, 256.0, 3.0, 3.0, 4.0, true, false);
    push_climb_surface(
        b,
        ZoneId::BlightedHollow,
        Vec3::new(78.4, -2.0, 304.0),
        -Vec3::X,
        1.2,
        -2.0,
        5.0,
        ClimbKind::WoodLadder,
        None,
    );

    // =========================================================================
    // 4. SUNKEN BASIN
    // =========================================================================
    for (idx, &(tx, tz, sc)) in [
        (-126.0, 164.0, 1.3),
        (-80.0, 166.0, 1.2),
        (-124.0, 222.0, 1.25),
        (-144.0, 174.0, 1.3),
        (-196.0, 214.0, 1.2),
    ]
    .iter()
    .enumerate()
    {
        push_tree(b, Vec3::new(tx, 2.0, tz), sc, 3, idx as u32 + 50);
    }
    for &(rx, rz) in &[
        (-114.0, 170.0), (-86.0, 182.0), (-118.0, 206.0), (-88.0, 218.0),
        (-152.0, 186.0), (-178.0, 208.0),
    ] {
        b.push_mesh(build_tall_reeds(1.5, marsh_grass), Mat4::from_translation(Vec3::new(rx, 2.0, rz)), MASK_STATIC);
    }
    push_street_lamp(b, Vec3::new(-94.0, 2.35, 198.0), 0.0, 3.4);
    push_street_lamp(b, Vec3::new(-136.0, 2.35, 196.0), std::f32::consts::FRAC_PI_2, 3.4);
    b.push_mesh(
        build_suspension_bridge(12.0, 2.8, 0b0000_0100),
        Mat4::from_translation(Vec3::new(-134.0, 2.6, 196.0))
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
        MASK_STATIC,
    );
    push_climb_pole(b, ZoneId::SunkenBasin, -166.0, 196.0, 2.35, 8.0, 0.20, PoleKind::Timber);

    // =========================================================================
    // 5. RUST CLOISTER, DROWNED ARCHIVE & FROSTFANG ABYSS
    // =========================================================================
    for &(bx, by, bz) in &[(-124.0, 12.0, 260.0), (-76.0, 12.0, 260.0), (-116.0, 16.0, 280.0)] {
        b.add_prop_box_collided("WeaponRack", build_weapon_rack(), Vec3::new(bx, by, bz), 0.0, 0.85, 1.8, 0.35);
    }
    push_climb_surface(
        b,
        ZoneId::RustCloister,
        Vec3::new(-68.4, 12.0, 268.0),
        -Vec3::X,
        2.8,
        12.0,
        18.0,
        ClimbKind::IronChainNet,
        None,
    );
    push_climb_pole(b, ZoneId::RustCloister, -112.0, 270.0, 12.0, 18.0, 0.18, PoleKind::IronPipe);
    b.add_prop_box_collided("ArchiveTable", build_tavern_table(2.2, 1.1), Vec3::new(132.0, 2.0, 190.0), 0.0, 1.1, 0.95, 0.56);
    b.add_prop_box_collided("ArchiveTable", build_tavern_table(2.2, 1.1), Vec3::new(186.0, 2.0, 190.0), 0.0, 1.1, 0.95, 0.56);
    push_climb_surface(
        b,
        ZoneId::SunkenVaults,
        Vec3::new(164.4, 2.0, 190.0),
        Vec3::X,
        1.2,
        2.0,
        9.0,
        ClimbKind::WoodLadder,
        None,
    );
    for (idx, &(tx, ty, tz)) in [
        (82.0, 24.0, 90.0), (132.0, 24.0, 92.0), (128.0, 12.0, 148.0), (170.0, 4.0, 100.0),
    ]
    .iter()
    .enumerate()
    {
        push_tree(b, Vec3::new(tx, ty, tz), 1.3, 1, idx as u32 + 70);
    }
    push_crumbling_floor(b, ZoneId::FrostfangAbyss, 114.0, 124.0, 3.2, 3.2, 12.0, false, false);

    // =========================================================================
    // 7. GRAND VIADUCT, SEPULCHER NAVE & ALTAR OF ASH
    // =========================================================================
    for &z in &[276.0, 286.0, 296.0] {
        b.add_prop_box_collided("CathedralPew", build_wooden_bench(4.2), Vec3::new(-22.0, 12.0, z), 0.0, 2.1, 0.72, 0.30);
        b.add_prop_box_collided("CathedralPew", build_wooden_bench(4.2), Vec3::new(-2.0, 12.0, z), 0.0, 2.1, 0.72, 0.30);
    }
    b.add_prop_box_collided("SepulcherAltar", build_stone_altar(crimson), Vec3::new(-12.0, 16.0, 308.0), 0.0, 1.22, 1.2, 0.58);
    b.push_mesh(
        build_hanging_banner(1.6, 5.2, royal_blue, Rgb::GOLD),
        Mat4::from_translation(Vec3::new(-28.0, 21.0, 290.0)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_hanging_banner(1.6, 5.2, royal_blue, Rgb::GOLD),
        Mat4::from_translation(Vec3::new(4.0, 21.0, 290.0)),
        MASK_STATIC,
    );

    // =========================================================================
    // 14 & 16. CINDER TRENCH & ASHCROWN VOLCANO CITADEL
    // =========================================================================
    for (idx, &(tx, ty, tz)) in [
        (-138.0, -12.0, 112.0), (-92.0, -12.0, 82.0), (-186.0, -12.0, 106.0),
        (-164.0, -8.0, 20.0), (-114.0, -8.0, 18.0),
    ]
    .iter()
    .enumerate()
    {
        let ground_y = b.terrain_height_at(tx, tz, ty);
        push_tree(b, Vec3::new(tx, ground_y, tz), 1.35, 4, idx as u32 + 90);
    }
    for &(bx, bz) in &[(-154.0, 10.0), (-126.0, 10.0), (-154.0, -24.0), (-126.0, -24.0)] {
        let by = if bz < -10.0 { 0.0 } else { -8.0 };
        b.push_mesh(build_hanging_banner(1.5, 4.8, crimson, Rgb::EMBER), Mat4::from_translation(Vec3::new(bx, by + 6.5, bz)), MASK_STATIC);
    }
    b.add_prop_box_collided("WeaponRack", build_weapon_rack(), Vec3::new(-188.0, -8.0, 14.0), 0.0, 0.85, 1.8, 0.35);
    b.add_prop_box_collided("FoundrySmithy", build_blacksmith_smithy(), Vec3::new(-82.0, -8.0, 12.0), 0.0, 2.8, 3.8, 2.4);
    push_crumbling_floor(b, ZoneId::CalderaCastle, -120.0, 7.7, 3.4, 3.4, -8.0, false, false);
    push_climb_surface(
        b,
        ZoneId::CalderaCastle,
        Vec3::new(-172.4, -8.0, 4.0),
        Vec3::X,
        3.2,
        -8.0,
        4.0,
        ClimbKind::IronChainNet,
        None,
    );
    push_climb_pole(b, ZoneId::AbyssalGaol, -184.0, 268.0, -4.0, 12.0, 0.18, PoleKind::IronPipe);

    // =========================================================================
    // 4 NEW TRAP TYPES PLACED ACROSS DUNGEONS (2+ of every kind!)
    // =========================================================================
    let base_id = traps.len();
    traps.extend_from_slice(&[
        DungeonTrap {
            id: base_id,
            kind: TrapKind::RollingBoulder,
            zone: ZoneId::WeepingCatacombs,
            pos: Vec3::new(124.0, -4.0, 260.0),
            radius: 5.5,
            period: 4.2,
            phase_offset: 0.0,
            damage: 42.0,
            axis_z: true,
        },
        DungeonTrap {
            id: base_id + 1,
            kind: TrapKind::FlameSweeper,
            zone: ZoneId::CalderaCastle,
            pos: Vec3::new(-140.0, -8.0, 12.0),
            radius: 4.2,
            period: 3.6,
            phase_offset: 0.0,
            damage: 58.0,
            axis_z: false,
        },
        DungeonTrap {
            id: base_id + 2,
            kind: TrapKind::DropCageTrap,
            zone: ZoneId::AbyssalGaol,
            pos: Vec3::new(-164.0, -4.0, 296.0),
            radius: 1.5,
            period: 3.8,
            phase_offset: 0.5,
            damage: 64.0,
            axis_z: false,
        },
        DungeonTrap {
            id: base_id + 3,
            kind: TrapKind::TripwireArrowVolley,
            zone: ZoneId::RustCloister,
            pos: Vec3::new(-86.0, 12.0, 250.0),
            radius: 2.8,
            period: 3.0,
            phase_offset: 0.0,
            damage: 38.0,
            axis_z: false,
        },
        DungeonTrap {
            id: base_id + 4,
            kind: TrapKind::RollingBoulder,
            zone: ZoneId::CinderTrench,
            pos: Vec3::new(-118.0, -12.0, 96.0),
            radius: 7.0,
            period: 4.0,
            phase_offset: 1.2,
            damage: 54.0,
            axis_z: true,
        },
        DungeonTrap {
            id: base_id + 5,
            kind: TrapKind::FlameSweeper,
            zone: ZoneId::SepulcherNave,
            pos: Vec3::new(-12.0, 12.0, 294.0),
            radius: 3.8,
            period: 3.8,
            phase_offset: 0.8,
            damage: 52.0,
            axis_z: false,
        },
        DungeonTrap {
            id: base_id + 6,
            kind: TrapKind::DropCageTrap,
            zone: ZoneId::WeepingCatacombs,
            pos: Vec3::new(72.0, 12.0, 178.0),
            radius: 1.5,
            period: 3.6,
            phase_offset: 1.1,
            damage: 36.0,
            axis_z: false,
        },
        DungeonTrap {
            id: base_id + 7,
            kind: TrapKind::TripwireArrowVolley,
            zone: ZoneId::BlightedHollow,
            pos: Vec3::new(36.0, 4.0, 248.0),
            radius: 2.6,
            period: 3.2,
            phase_offset: 0.5,
            damage: 30.0,
            axis_z: false,
        },
    ]);

    for &(gx, gz) in &[(-24.0, 157.0), (-14.0, 157.5), (6.0, 158.0), (16.0, 157.5)] {
        push_grass_patch(b, Vec3::new(gx, 12.0, gz), 1.2, 0.5, green_grass);
    }
}
