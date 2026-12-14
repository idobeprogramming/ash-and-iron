//! Phase 5: 7 Brand-New Interconnected Multi-Level Dungeons, 2 New Boss Arenas
//! & the 18-Shortcut Dark Souls 1 / Elden Ring Interconnected World Web!
//!
//! 1. Rootbound Barrow (Zone 23) — Multi-tier gnarled-root crypt east of Whispering Woods
//!    -> SC#10 Rootbound Hatch into Windswept Graveyard Cellar!
//! 2. Sunken Aqueduct & Cisterns (Zone 24) — 3-Way flooded sewer hub beneath Ashenvale/Mirewatch
//!    -> SC#9 Ashenvale Town Well Lift, SC#11 Weeping Catacombs Drain Gate!
//! 3. Clockwork Belfry & Pendulum Spire (Zone 25) + Belfry Apex (Zone 26, Boss #4: Arch-Automaton Ferrum)
//!    -> 4 stacked vertical floors east of Rust Cloister + SC#15 Sky-Cage Lift!
//! 4. Emerald Canopy Hollow (Zone 27) — Hidden behind illusory World-Tree bark in Whispering Woods
//!    -> 26m vertical branch & vine-pole descent + SC#12 Drowned Archive & SC#13 Frostfang Abyss!
//! 5. Blackiron Mines (Zone 28) — Vertical mine shafts & smelters west of Ashenvale
//!    -> SC#14 Frostpeak West Watchtower Lift & SC#16 Ironhearth Quarry Gate!
//! 6. Sunken Cathedral of St. Vael (Zone 29) + Aurelia Sanctum (Zone 30, Boss #5: Choir-Matriarch Aurelia)
//!    -> Flooded gothic abbey beneath Sunken Basin with stained glass & high balance-beam rafters!
//! 7. The Ashen Underdark (Zone 31) — Vast starry subterranean vault 50m beneath the Pantheon
//!    -> Physical descent from Blackiron Mines + SC#17 Deep Pantheon Lift rising 50.35m back to Pantheon!

use crate::engine::mesh::{
    build_destroyable_wall, build_fog_gate, build_pillar, build_wall_block, build_water_quad,
};
use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{
    PointLight, MAT_DIRT_PATH, MAT_EMISSIVE, MAT_FOLIAGE, MAT_GLASS, MAT_ICE, MAT_METAL,
    MAT_MOSSY_STONE, MAT_POLISHED_METAL, MAT_RUSTED_IRON, MAT_STONE, MAT_VOLCANIC_BASALT,
    MAT_WET_STONE, MAT_WOOD,
};
use crate::engine::terminal::Rgb;
use crate::game::world3d::{
    ClimbKind, ClimbPole, ClimbSurface, CrumbleState, CrumblingFloor, DestroyableWallPoint,
    DungeonTrap, FogGatePoint, MovingPlatform, PoleKind, ShortcutPoint, SpikeTombPoint, TrapKind,
    WallAabb, WaterZone, WorldBuilder, ZoneId, MASK_DESTROY_WALL_BASE, MASK_FOG_GATE_BASE,
    MASK_STATIC,
};
use glam::{Mat4, Vec3};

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

#[allow(clippy::too_many_arguments)]
fn add_climb_surface(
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
    let h = (top_y - bottom_y).max(2.0);
    let yaw = normal.x.atan2(normal.z);
    let mesh = match kind {
        ClimbKind::WoodLadder => build_ladder(h, width.min(1.1), false),
        ClimbKind::IronLadder => build_ladder(h, width.min(1.1), true),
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
        normal: normal.normalize_or_zero(),
        width,
        bottom_y,
        top_y,
        kind,
        requires_shortcut,
    });
}

#[allow(clippy::too_many_arguments)]
fn add_crumble(
    b: &mut WorldBuilder,
    zone: ZoneId,
    min_x: f32,
    max_x: f32,
    min_z: f32,
    max_z: f32,
    surface_y: f32,
    is_wood: bool,
    is_secret_drop: bool,
) {
    let id = b.crumbling_floors.len();
    b.crumbling_floors.push(CrumblingFloor {
        id,
        zone,
        min_x,
        max_x,
        min_z,
        max_z,
        surface_y,
        collapse_delay: 0.72,
        respawn_delay: 7.5,
        is_wood,
        is_secret_drop,
        state: CrumbleState::Intact,
    });
}

#[allow(clippy::too_many_arguments)]
fn add_illusory_wall(
    b: &mut WorldBuilder,
    destroyable_walls: &mut Vec<DestroyableWallPoint>,
    zone: ZoneId,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    min_z: f32,
    max_z: f32,
    color: Rgb,
    _mat: u8,
    hint: &'static str,
) {
    let idx = destroyable_walls.len();
    let mask = MASK_DESTROY_WALL_BASE << idx;
    let w = (max_x - min_x).abs().max(0.4);
    let h = (max_y - min_y).abs().max(0.4);
    let d = (max_z - min_z).abs().max(0.4);
    let center = Vec3::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5, (min_z + max_z) * 0.5);
    b.push_mesh(
        build_destroyable_wall(w, h, d, color),
        Mat4::from_translation(Vec3::new(center.x, min_y, center.z)),
        mask,
    );
    b.walls.push(WallAabb {
        min: Vec3::new(min_x, min_y, min_z),
        max: Vec3::new(max_x, max_y, max_z),
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: Some(idx),
        blocks_while_tavern_room_locked: None,
        blocks_camera_only: false,
    });
    destroyable_walls.push(DestroyableWallPoint {
        index: idx,
        zone,
        center,
        radius: 2.8,
        hint,
    });
}

fn add_dungeon_tomb(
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
    tombs.push(SpikeTombPoint {
        index,
        name,
        zone,
        pos,
        yaw,
        stand_pos,
    });
}

#[allow(clippy::too_many_arguments)]
fn add_boss_fog_gate(
    b: &mut WorldBuilder,
    fog_gates: &mut Vec<FogGatePoint>,
    boss_idx: usize,
    name: &'static str,
    outside_zone: ZoneId,
    arena_zone: ZoneId,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    min_z: f32,
    max_z: f32,
    pos: Vec3,
    enter_pos: Vec3,
) {
    let mask = MASK_FOG_GATE_BASE << boss_idx;
    let dx = (max_x - min_x).abs();
    let dz = (max_z - min_z).abs();
    let span = dx.max(dz).max(0.5);
    let h = (max_y - min_y).abs().max(0.4);
    let yaw = if dz > dx {
        std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    b.push_mesh(
        build_fog_gate(span, h),
        Mat4::from_translation(Vec3::new((min_x + max_x) * 0.5, min_y, (min_z + max_z) * 0.5))
            * Mat4::from_rotation_y(yaw),
        mask,
    );
    b.walls.push(WallAabb {
        min: Vec3::new(min_x, min_y, min_z),
        max: Vec3::new(max_x, max_y, max_z),
        blocks_while_shortcut_locked: None,
        fog_gate_boss: Some(boss_idx),
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: None,
        blocks_camera_only: false,
    });
    fog_gates.push(FogGatePoint {
        boss_idx,
        name,
        outside_zone,
        arena_zone,
        pos,
        enter_pos,
    });
}

pub(crate) fn build_phase5_dungeons(
    b: &mut WorldBuilder,
    tombs: &mut Vec<SpikeTombPoint>,
    shortcuts: &mut Vec<ShortcutPoint>,
    fog_gates: &mut Vec<FogGatePoint>,
    destroyable_walls: &mut Vec<DestroyableWallPoint>,
    moving_platforms: &mut Vec<MovingPlatform>,
    traps: &mut Vec<DungeonTrap>,
) {
    let mut next_trap_id = traps.len();
    let mut push_trap = |kind: TrapKind,
                         zone: ZoneId,
                         pos: Vec3,
                         radius: f32,
                         period: f32,
                         phase_offset: f32,
                         damage: f32,
                         axis_z: bool| {
        traps.push(DungeonTrap {
            id: next_trap_id,
            kind,
            zone,
            pos,
            radius,
            period,
            phase_offset,
            damage,
            axis_z,
        });
        next_trap_id += 1;
    };

    // =========================================================================
    // DUNGEON #10: ROOTBOUND BARROW (Zone 23, Lv 10-16)
    // X: 88..136, Z: 124..152, Y = 12.0 -> 6.0 -> 2.0 (east of Whispering Woods)
    // =========================================================================
    let moss_stone = Rgb::new(62, 68, 56);
    let dark_crypt = Rgb::new(42, 46, 40);
    // Entrance ramp descending east from Whispering Woods (X: 88..98, Z: 135..141, Y: 12.0 -> 6.0)
    b.add_dungeon_ramp_x(88.0, 98.0, 135.0, 141.0, 12.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    // Upper Barrow Gallery (X: 98..136, Z: 124..152, Y = 6.0) — carved around stairwell X: 124..134, Z: 128..148
    // and crumbling secret drop pit X: 110..115, Z: 136..140 into Lower Burial Crypt (Y = 2.0)
    b.add_floor(98.0, 110.0, 124.0, 152.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    b.add_floor(110.0, 115.0, 124.0, 136.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    b.add_floor(110.0, 115.0, 140.0, 152.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    b.add_floor(115.0, 124.0, 124.0, 152.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    b.add_floor(124.0, 136.0, 124.0, 128.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    b.add_floor(134.0, 136.0, 128.0, 152.0, 6.0, moss_stone, MAT_STONE, ZoneId::RootboundBarrow);
    // Ramp down to Lower Burial Vault (X: 124..134, Z: 128..148, Y = 6.0 -> 2.0)
    b.add_dungeon_ramp_z(124.0, 134.0, 128.0, 148.0, 6.0, 2.0, dark_crypt, MAT_STONE, ZoneId::RootboundBarrow);
    // Lower Burial Crypt (X: 98..126, Z: 126..150, Y = 2.0) + Ramp bottom landing
    b.add_floor(98.0, 126.0, 126.0, 150.0, 2.0, dark_crypt, MAT_WET_STONE, ZoneId::RootboundBarrow);
    b.add_floor(124.0, 135.0, 148.0, 152.0, 2.0, dark_crypt, MAT_WET_STONE, ZoneId::RootboundBarrow);
    // Barrow perimeter walls & ceiling
    b.add_solid_wall(98.0, 136.0, 2.0, 12.5, 123.2, 124.0, dark_crypt, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(98.0, 136.0, 2.0, 12.5, 152.0, 152.8, dark_crypt, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(136.0, 136.8, 2.0, 12.5, 124.0, 152.0, dark_crypt, MAT_STONE, MASK_STATIC, None, None, None);
    for &vx in &[107.5, 126.5] {
        b.push_mesh(
            crate::engine::mesh_curves::build_gothic_vault_bay(
                Vec3::new(vx, 10.8, 138.0),
                19.0,
                28.0,
                10.8,
                3.6,
                moss_stone.scale(0.85),
                MAT_MOSSY_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
    }
    // Barrow pillars, braziers, bone piles, crumbling secret drop, and climbable ladder
    for &(px, pz) in &[(106.0, 129.0), (118.0, 129.0), (106.0, 147.0), (118.0, 147.0)] {
        b.add_prop_cyl_collided("barrow_pillar", build_pillar(0.55, 6.0, moss_stone), Vec3::new(px, 6.0, pz), 0.0, 0.55, 6.0);
        b.static_lights.push(PointLight::new(Vec3::new(px, 8.6, pz), Rgb::new(150, 225, 145), 14.0, 1.35));
    }
    b.add_prop_cyl_collided("barrow_torch", build_standing_iron_torch(2.2), Vec3::new(102.0, 2.0, 134.0), 0.0, 0.28, 2.2);
    b.static_lights.push(PointLight::new(Vec3::new(102.0, 4.4, 134.0), Rgb::EMBER, 15.0, 1.55));
    add_crumble(b, ZoneId::RootboundBarrow, 110.0, 115.0, 136.0, 140.0, 6.0, false, true);
    add_climb_surface(b, ZoneId::RootboundBarrow, Vec3::new(98.6, 2.0, 142.0), Vec3::X, 1.1, 2.0, 6.0, ClimbKind::IronLadder, None);
    // Wall-to-wall Rolling Boulder & Dart corridor
    push_trap(TrapKind::RollingBoulder, ZoneId::RootboundBarrow, Vec3::new(112.0, 6.0, 132.5), 3.0, 3.2, 0.0, 32.0, false);
    push_trap(TrapKind::TripwireArrowVolley, ZoneId::RootboundBarrow, Vec3::new(112.0, 2.0, 138.0), 3.2, 2.8, 0.7, 28.0, false);
    // Illusory Walls DW#10 & DW#11 (secret burial alcoves in Rootbound Barrow)
    add_illusory_wall(b, destroyable_walls, ZoneId::RootboundBarrow, 132.0, 132.8, 6.0, 10.0, 125.0, 130.0, moss_stone, MAT_STONE, "Root-cracked masonry in Rootbound Barrow");
    add_illusory_wall(b, destroyable_walls, ZoneId::RootboundBarrow, 100.0, 104.0, 2.0, 5.5, 126.4, 127.2, dark_crypt, MAT_STONE, "Hollow burial slab in Lower Barrow");
    // SC #10: Rootbound Hatch (RootboundBarrow Lower Crypt <-> WindsweptGraveyard East Cellar)
    shortcuts.push(ShortcutPoint {
        index: 10, // pushed after SC#9 below — wait: keep index == vec len! We push SC#9 first below.
        name: "Rootbound Cellar Hatch",
        zone: ZoneId::RootboundBarrow,
        unlock_pos: Vec3::new(104.0, 2.0, 146.0),
        locked_side_pos: Some(Vec3::new(24.0, 12.0, 174.0)),
        locked_side_zone: Some(ZoneId::WindsweptGraveyard),
        gate_pos: Vec3::new(104.0, 2.0, 146.0),
        gate_yaw: 0.0,
        unlock_message: "Unbolted the Rootbound Cellar Hatch to Windswept Graveyard!",
        lift_endpoints: Some((
            Vec3::new(104.0, 2.0, 146.0),
            ZoneId::RootboundBarrow,
            Vec3::new(24.0, 12.0, 174.0),
            ZoneId::WindsweptGraveyard,
        )),
    });
    // Temporarily pop SC#10 so we insert SC#9 first in exact index order (9, 10, 11, 12, 13, 14, 15, 16, 17)!
    let sc10 = shortcuts.pop().unwrap();

    // =========================================================================
    // DUNGEON #11: SUNKEN AQUEDUCT & CISTERNS (Zone 24, Lv 18-26)
    // X: -72..20, Z: 128..154, Y = 2.0 (3-Way Sewer Hub beneath Ashenvale & Mirewatch!)
    // =========================================================================
    let sewer_stone = Rgb::new(48, 56, 62);
    // Physical entrance ramp from MirewatchHamlet (X: -74..-72, Z: 140..146, Y = 2.35 -> 2.0)
    b.add_dungeon_ramp_x(-74.0, -72.0, 140.0, 146.0, 2.35, 2.0, sewer_stone, MAT_WET_STONE, ZoneId::SunkenAqueduct);
    // Main vaulted cistern floor & reflective water channel
    b.add_floor(-72.0, 20.0, 128.0, 154.0, 2.0, sewer_stone, MAT_WET_STONE, ZoneId::SunkenAqueduct);
    b.push_mesh(
        build_water_quad(80.0, 14.0, Rgb::new(24, 52, 74)),
        Mat4::from_translation(Vec3::new(-26.0, 2.12, 141.0)),
        MASK_STATIC,
    );
    b.water_zones.push(WaterZone {
        min_x: -66.0,
        max_x: 14.0,
        min_z: 134.0,
        max_z: 148.0,
        surface_y: 2.12,
        exclude_circle: Some((-26.0, 141.0, 4.5)),
    });
    b.add_solid_wall(-72.0, 20.0, 2.0, 8.5, 127.2, 128.0, sewer_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-72.0, 20.0, 2.0, 8.5, 154.0, 154.8, sewer_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(20.0, 20.8, 2.0, 8.5, 128.0, 154.0, sewer_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    for &ax in &[-58.0, -42.0, -12.0, 6.0] {
        b.add_prop_cyl_collided("aqueduct_pillar_n", build_pillar(0.60, 6.2, sewer_stone), Vec3::new(ax, 2.0, 131.0), 0.0, 0.60, 6.2);
        b.add_prop_cyl_collided("aqueduct_pillar_s", build_pillar(0.60, 6.2, sewer_stone), Vec3::new(ax, 2.0, 151.0), 0.0, 0.60, 6.2);
        b.static_lights.push(PointLight::new(Vec3::new(ax, 5.2, 141.0), Rgb::new(110, 195, 220), 16.0, 1.35));
    }
    for &vx in &[-62.8, -44.4, -26.0, -7.6, 10.8] {
        b.push_mesh(
            crate::engine::mesh_curves::build_gothic_vault_bay(
                Vec3::new(vx, 8.2, 141.0),
                18.4,
                26.0,
                8.2,
                4.6,
                sewer_stone.scale(0.92),
                MAT_WET_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
    }
    push_trap(TrapKind::PoisonVent, ZoneId::SunkenAqueduct, Vec3::new(-46.0, 2.0, 141.0), 2.8, 3.0, 0.0, 34.0, false);
    push_trap(TrapKind::TripwireArrowVolley, ZoneId::SunkenAqueduct, Vec3::new(-8.0, 2.0, 141.0), 3.0, 2.6, 0.5, 36.0, false);
    // Tomb #11: Sunken Aqueduct Cistern
    add_dungeon_tomb(
        b,
        tombs,
        "Sunken Aqueduct Cistern",
        ZoneId::SunkenAqueduct,
        Vec3::new(-26.0, 2.0, 141.0),
        Vec3::new(-26.0, 2.0, 144.2),
        0.0,
    );
    // Illusory Walls DW#12 & DW#13
    add_illusory_wall(b, destroyable_walls, ZoneId::SunkenAqueduct, -50.0, -44.0, 2.0, 6.0, 128.4, 129.2, sewer_stone, MAT_WET_STONE, "Weeping brick alcove in Sunken Aqueduct");
    add_illusory_wall(b, destroyable_walls, ZoneId::SunkenAqueduct, 8.0, 14.0, 2.0, 6.0, 152.8, 153.6, sewer_stone, MAT_WET_STONE, "Cracked cistern vault in Sunken Aqueduct");
    // SC #9: Ashenvale Town Well Lift (SunkenAqueduct <-> AshenvaleTown Square Well)
    add_climb_surface(b, ZoneId::SunkenAqueduct, Vec3::new(-2.0, 2.0, 132.0), Vec3::Z, 1.1, 2.0, 12.0, ClimbKind::IronLadder, Some(9));
    shortcuts.push(ShortcutPoint {
        index: 9,
        name: "Ashenvale Town Well Lift",
        zone: ZoneId::SunkenAqueduct,
        unlock_pos: Vec3::new(-2.0, 2.0, 134.0),
        locked_side_pos: Some(Vec3::new(-2.0, 12.0, 142.0)),
        locked_side_zone: Some(ZoneId::AshenvaleTown),
        gate_pos: Vec3::new(-2.0, 2.0, 134.0),
        gate_yaw: 0.0,
        unlock_message: "Lowered the iron hoist into Ashenvale Square Well!",
        lift_endpoints: Some((
            Vec3::new(-2.0, 2.0, 134.0),
            ZoneId::SunkenAqueduct,
            Vec3::new(-2.0, 12.0, 142.0),
            ZoneId::AshenvaleTown,
        )),
    });
    // Push SC #10 in exact slot 10
    shortcuts.push(sc10);
    // SC #11: Catacomb Drain Gate (SunkenAqueduct East <-> WeepingCatacombs)
    shortcuts.push(ShortcutPoint {
        index: 11,
        name: "Catacomb Drain Sluice",
        zone: ZoneId::SunkenAqueduct,
        unlock_pos: Vec3::new(16.0, 2.0, 144.0),
        locked_side_pos: Some(Vec3::new(58.0, 12.0, 178.0)),
        locked_side_zone: Some(ZoneId::WeepingCatacombs),
        gate_pos: Vec3::new(16.0, 2.0, 144.0),
        gate_yaw: 0.0,
        unlock_message: "Cranked open the Catacomb Drain Sluice!",
        lift_endpoints: Some((
            Vec3::new(16.0, 2.0, 144.0),
            ZoneId::SunkenAqueduct,
            Vec3::new(58.0, 12.0, 178.0),
            ZoneId::WeepingCatacombs,
        )),
    });

    // =========================================================================
    // DUNGEON #12: CLOCKWORK BELFRY & PENDULUM SPIRE (Zone 25, Lv 42-52)
    // + BOSS #4 ARENA: BELFRY APEX (Zone 26, Lv 54-56 — Arch-Automaton Ferrum)
    // X: -68..-34, Z: 228..304, 4 stacked vertical floors Y = 14 -> 22 -> 30 -> 38 -> 42!
    // =========================================================================
    let iron_floor = Rgb::new(66, 62, 70);
    let brass_trim = Rgb::new(168, 128, 66);
    // Entrance ramp east from RustCloister (X: -70..-64, Z: 248..254, Y = 12.0 -> 14.0)
    b.add_dungeon_ramp_x(-70.0, -64.0, 248.0, 254.0, 12.0, 14.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    // Floor 1 (Y = 14.0) — carved around Rust Cloister ramp (X: -56.5..-45.5, Z: 256..270)
    b.add_floor(-64.0, -56.5, 230.0, 270.0, 14.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-56.5, -45.5, 230.0, 256.0, 14.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-45.5, -36.0, 230.0, 270.0, 14.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    // Ramp 1 -> 2 (along Z on East side, X: -42..-36, Z: 234..266, Y = 14.0 -> 22.0)
    b.add_dungeon_ramp_z(-42.0, -36.0, 234.0, 266.0, 14.0, 22.0, brass_trim, MAT_METAL, ZoneId::ClockworkSpire);
    // Floor 2 (Y = 22.0): North & South ledges carved around Ramps 1->2 & 2->3 while keeping Chests #44/#45 solid
    b.add_floor(-64.0, -42.0, 260.0, 270.0, 22.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-42.0, -36.0, 266.0, 270.0, 22.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-64.0, -58.0, 230.0, 234.0, 22.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-58.0, -42.0, 230.0, 242.0, 22.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-42.0, -36.0, 230.0, 234.0, 22.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-53.0, -49.0, 242.0, 260.0, 22.0, brass_trim, MAT_POLISHED_METAL, ZoneId::ClockworkSpire); // narrow balance beam!
    moving_platforms.push(MovingPlatform {
        orbit_radius: 0.0,
        id: moving_platforms.len(),
        zone: ZoneId::ClockworkSpire,
        pos_a: Vec3::new(-58.0, 22.0, 244.0),
        pos_b: Vec3::new(-58.0, 22.0, 258.0),
        half_extents: Vec3::new(2.2, 0.35, 2.2),
        speed: 0.75,
        phase_offset: 0.0,
        color: brass_trim,
    });
    add_crumble(b, ZoneId::ClockworkSpire, -45.0, -41.0, 246.0, 252.0, 22.0, false, false);
    // Ramp 2 -> 3 (along Z on West side, X: -64..-58, Z: 234..264, Y = 22.0 -> 30.0)
    b.add_dungeon_ramp_z(-64.0, -58.0, 234.0, 264.0, 22.0, 30.0, brass_trim, MAT_METAL, ZoneId::ClockworkSpire);
    // Floor 3 (Y = 30.0): Belfry Mid-Tier — carved around Ramps 2->3 & 3->4; keeps Tomb #12, Chest #46 & SC #15 solid!
    b.add_floor(-64.0, -58.0, 230.0, 234.0, 30.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-64.0, -58.0, 264.0, 270.0, 30.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-58.0, -46.0, 230.0, 256.0, 30.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-58.0, -54.0, 256.0, 270.0, 30.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    b.add_floor(-46.0, -36.0, 230.0, 270.0, 30.0, iron_floor, MAT_METAL, ZoneId::ClockworkSpire);
    // Ramp 3 -> 4 -> Belfry Apex (X: -54..-46, Z: 256..274, Y = 30.0 -> 42.0)
    b.add_dungeon_ramp_z(-54.0, -46.0, 256.0, 274.0, 30.0, 42.0, brass_trim, MAT_POLISHED_METAL, ZoneId::ClockworkSpire);
    // Climbing pole & chain-net shortcut inside Clockwork Spire
    add_pole(b, ZoneId::ClockworkSpire, -48.0, 236.0, 14.0, 30.0, PoleKind::IronPipe);
    add_climb_surface(b, ZoneId::ClockworkSpire, Vec3::new(-36.4, 14.0, 250.0), -Vec3::X, 2.6, 14.0, 30.0, ClimbKind::IronChainNet, None);
    // Traps: Pendulums, Rolling Boulders & Flame Sweepers!
    push_trap(TrapKind::PendulumBlade, ZoneId::ClockworkSpire, Vec3::new(-51.0, 22.0, 251.0), 2.4, 2.4, 0.0, 56.0, false);
    push_trap(TrapKind::FlameSweeper, ZoneId::ClockworkSpire, Vec3::new(-50.0, 30.0, 250.0), 3.4, 2.6, 0.4, 58.0, false);
    push_trap(TrapKind::RollingBoulder, ZoneId::ClockworkSpire, Vec3::new(-50.0, 14.0, 250.0), 3.0, 3.0, 0.8, 54.0, false);
    for &fy in &[14.0, 22.0, 30.0] {
        b.static_lights.push(PointLight::new(Vec3::new(-50.0, fy + 4.5, 250.0), Rgb::GOLD, 22.0, 1.65));
    }
    // Cylindrical iron-and-stone belfry outer tower shell + decorative spiral gear staircase
    let (spire_tris, spire_obbs) = crate::engine::mesh_curves::build_cylindrical_wall_ring(
        Vec3::new(-50.0, 14.0, 250.0),
        25.0,
        27.2,
        28.0,
        20,
        &[(2.88, 3.40), (1.35, 1.80)],
        iron_floor.scale(0.85),
        MAT_RUSTED_IRON,
    );
    b.push_mesh(spire_tris, Mat4::IDENTITY, MASK_STATIC);
    for obb in spire_obbs {
        b.add_wall_obb(obb);
    }
    let (sp_stair_tris, _) = crate::engine::mesh_curves::build_spiral_staircase(
        Vec3::new(-38.0, 14.0, 232.0),
        0.55,
        1.75,
        14.0,
        22.0,
        0.0,
        std::f32::consts::TAU,
        ZoneId::ClockworkSpire,
        brass_trim,
        MAT_METAL,
    );
    b.push_mesh(sp_stair_tris, Mat4::IDENTITY, MASK_STATIC);
    // Tomb #12: Clockwork Belfry Landing
    add_dungeon_tomb(
        b,
        tombs,
        "Clockwork Belfry Landing",
        ZoneId::ClockworkSpire,
        Vec3::new(-44.0, 30.0, 236.0),
        Vec3::new(-44.0, 30.0, 239.2),
        0.0,
    );
    // Zone 26: Belfry Apex (Boss #4 Arena — Arch-Automaton Ferrum!) with 360-degree battlements
    b.add_floor(-66.0, -34.0, 274.0, 306.0, 42.0, Rgb::new(78, 72, 82), MAT_POLISHED_METAL, ZoneId::BelfryApex);
    b.add_solid_wall(-66.8, -66.0, 42.0, 45.2, 273.6, 306.8, brass_trim.scale(0.82), MAT_RUSTED_IRON, MASK_STATIC, None, None, None);
    b.add_solid_wall(-34.0, -33.2, 42.0, 45.2, 273.6, 306.8, brass_trim.scale(0.82), MAT_RUSTED_IRON, MASK_STATIC, None, None, None);
    b.add_solid_wall(-66.8, -33.2, 42.0, 45.2, 306.0, 306.8, brass_trim.scale(0.82), MAT_RUSTED_IRON, MASK_STATIC, None, None, None);
    b.add_solid_wall(-66.8, -55.0, 42.0, 48.0, 273.6, 274.4, brass_trim.scale(0.82), MAT_RUSTED_IRON, MASK_STATIC, None, None, None);
    b.add_solid_wall(-45.0, -33.2, 42.0, 48.0, 273.6, 274.4, brass_trim.scale(0.82), MAT_RUSTED_IRON, MASK_STATIC, None, None, None);
    for &(bx, bz) in &[(-62.0, 278.0), (-38.0, 278.0), (-62.0, 302.0), (-38.0, 302.0)] {
        b.add_prop_cyl_collided("belfry_pillar", build_pillar(0.75, 8.0, brass_trim), Vec3::new(bx, 42.0, bz), 0.0, 0.75, 8.0);
        b.static_lights.push(PointLight::new(Vec3::new(bx, 48.0, bz), Rgb::GOLD, 22.0, 1.9));
    }
    add_boss_fog_gate(
        b,
        fog_gates,
        4,
        "Belfry Apex Fog Gate (Arch-Automaton Ferrum)",
        ZoneId::ClockworkSpire,
        ZoneId::BelfryApex,
        -55.0,
        -45.0,
        42.0,
        48.0,
        273.6,
        274.4,
        Vec3::new(-50.0, 42.0, 273.0),
        Vec3::new(-50.0, 42.0, 278.0),
    );

    // =========================================================================
    // DUNGEON #13: EMERALD CANOPY HOLLOW (Zone 27, Lv 48-58)
    // X: 52..88, Z: 84..120, Y = 12.0 -> 4.0 -> -4.0 -> -14.0 (26m vertical World-Tree descent!)
    // =========================================================================
    let bark_col = Rgb::new(66, 52, 36);
    let emerald_col = Rgb::new(42, 136, 92);
    // Entrance behind illusory World-Tree bark DW#14 at north edge of Whispering Woods (Z = 120..122)
    b.add_floor(66.0, 74.0, 118.0, 122.5, 12.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    add_illusory_wall(b, destroyable_walls, ZoneId::WhisperingWoods, 66.0, 74.0, 12.0, 17.0, 121.2, 122.0, bark_col, MAT_WOOD, "Hollowed World-Tree bark concealing Emerald Canopy Hollow");
    // 4 Spiraling Canopy Tiers descending 26m! (Flush-carved around descending ramps)
    b.add_floor(56.0, 84.0, 108.0, 118.0, 12.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(56.0, 74.0, 106.0, 108.0, 12.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_dungeon_ramp_z(74.0, 84.0, 90.0, 108.0, 4.0, 12.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(56.0, 84.0, 86.0, 90.0, 4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(56.0, 74.0, 90.0, 94.0, 4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(66.0, 74.0, 94.0, 96.0, 4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_dungeon_ramp_z(56.0, 66.0, 94.0, 112.0, 4.0, -4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(56.0, 84.0, 112.0, 116.0, -4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(66.0, 84.0, 106.0, 112.0, -4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(66.0, 72.0, 96.0, 106.0, -4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_dungeon_ramp_z(72.0, 84.0, 86.0, 106.0, -14.0, -4.0, bark_col, MAT_WOOD, ZoneId::CanopyHollow);
    b.add_floor(54.0, 86.0, 84.0, 118.0, -14.0, Rgb::new(42, 68, 52), MAT_WET_STONE, ZoneId::CanopyHollow);
    // 360-degree Hollow World-Tree bark cylinder + overhead leafy emerald canopy
    let (bark_tris, bark_obbs) = crate::engine::mesh_curves::build_cylindrical_wall_ring(
        Vec3::new(70.0, -14.0, 100.0),
        24.5,
        27.5,
        31.0,
        20,
        &[(1.30, 1.84)],
        bark_col.scale(0.88),
        MAT_WOOD,
    );
    b.push_mesh(bark_tris, Mat4::IDENTITY, MASK_STATIC);
    for obb in bark_obbs {
        b.add_wall_obb(obb);
    }
    b.push_mesh(
        crate::engine::mesh_curves::build_dome_roof(
            Vec3::new(70.0, 17.0, 100.0),
            26.5,
            9.0,
            7.5,
            5,
            18,
            emerald_col.scale(0.62),
            MAT_FOLIAGE,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    // Giant hanging World-Tree Vine Poles (fast-slide all 26m!) + crumbling bark ledges
    add_pole(b, ZoneId::CanopyHollow, 70.0, 102.0, -14.0, 12.0, PoleKind::Vine);
    add_crumble(b, ZoneId::CanopyHollow, 66.0, 72.0, 96.0, 102.0, 4.0, true, false);
    add_crumble(b, ZoneId::CanopyHollow, 60.0, 66.0, 96.0, 102.0, -4.0, true, false);
    for &cy in &[12.0, 4.0, -4.0, -14.0] {
        b.static_lights.push(PointLight::new(Vec3::new(70.0, cy + 3.2, 100.0), emerald_col, 20.0, 1.65));
    }
    push_trap(TrapKind::PoisonVent, ZoneId::CanopyHollow, Vec3::new(70.0, -14.0, 100.0), 3.0, 2.8, 0.2, 54.0, false);
    // SC #12: Canopy Root Tunnel -> Drowned Archive (SunkenVaults)
    shortcuts.push(ShortcutPoint {
        index: 12,
        name: "Canopy Root Tunnel",
        zone: ZoneId::CanopyHollow,
        unlock_pos: Vec3::new(82.0, -14.0, 102.0),
        locked_side_pos: Some(Vec3::new(118.0, 12.0, 182.0)),
        locked_side_zone: Some(ZoneId::SunkenVaults),
        gate_pos: Vec3::new(82.0, -14.0, 102.0),
        gate_yaw: 0.0,
        unlock_message: "Cleared the tangled roots into Drowned Archive!",
        lift_endpoints: Some((
            Vec3::new(82.0, -14.0, 102.0),
            ZoneId::CanopyHollow,
            Vec3::new(118.0, 12.0, 182.0),
            ZoneId::SunkenVaults,
        )),
    });
    // SC #13: Glacial Root Crevasse -> Frostfang Abyss
    shortcuts.push(ShortcutPoint {
        index: 13,
        name: "Glacial Root Lift",
        zone: ZoneId::CanopyHollow,
        unlock_pos: Vec3::new(60.0, -14.0, 92.0),
        locked_side_pos: Some(Vec3::new(86.0, 24.0, 102.0)),
        locked_side_zone: Some(ZoneId::FrostfangAbyss),
        gate_pos: Vec3::new(60.0, -14.0, 92.0),
        gate_yaw: 0.0,
        unlock_message: "Awakened the Glacial Root Lift up to Frostfang Abyss!",
        lift_endpoints: Some((
            Vec3::new(60.0, -14.0, 92.0),
            ZoneId::CanopyHollow,
            Vec3::new(86.0, 24.0, 102.0),
            ZoneId::FrostfangAbyss,
        )),
    });

    // =========================================================================
    // DUNGEON #14: BLACKIRON MINES (Zone 28, Lv 58-68)
    // X: -46..-20, Z: 82..120, Y = 12.0 -> 2.0 -> -12.0 (west of Ashenvale -> Ironhearth & Underdark!)
    // =========================================================================
    let mine_rock = Rgb::new(48, 42, 42);
    // Physical entrance tunnel west from AshenvaleTown (X: -22..-18, Z: 120..128, Y = 12.0)
    b.add_floor(-24.0, -17.5, 118.0, 128.0, 12.0, mine_rock, MAT_DIRT_PATH, ZoneId::BlackironMines);
    // Upper Mine Shaft (Y = 12.0, X: -46..-20, Z: 106..120)
    b.add_floor(-46.0, -20.0, 106.0, 120.0, 12.0, mine_rock, MAT_STONE, ZoneId::BlackironMines);
    // Ramp down Upper -> Mid (Y = 12.0 -> 2.0)
    b.add_dungeon_ramp_z(-46.0, -36.0, 90.0, 108.0, 2.0, 12.0, mine_rock, MAT_STONE, ZoneId::BlackironMines);
    // Mid Ore Gallery (Y = 2.0, X: -46..-20, Z: 82..94)
    b.add_floor(-46.0, -20.0, 82.0, 94.0, 2.0, mine_rock, MAT_STONE, ZoneId::BlackironMines);
    // Ramp down Mid -> Lower Smelter Pit (Y = 2.0 -> -12.0)
    b.add_dungeon_ramp_z(-30.0, -20.0, 86.0, 114.0, 2.0, -12.0, mine_rock, MAT_STONE, ZoneId::BlackironMines);
    // Lower Smelter Vault (Y = -12.0, X: -48..-20, Z: 82..118)
    b.add_floor(-48.0, -20.0, 82.0, 118.0, -12.0, Rgb::new(42, 36, 38), MAT_METAL, ZoneId::BlackironMines);
    // Organic sculpted rock cavern tubes enclosing the shafts and sloped mine descents
    b.push_mesh(
        crate::engine::mesh_curves::build_cavern_tube(
            &[
                Vec3::new(-33.0, 12.0, 118.0),
                Vec3::new(-35.0, 12.0, 112.0),
                Vec3::new(-41.0, 7.0, 99.0),
                Vec3::new(-41.0, 2.0, 88.0),
            ],
            14.5,
            8.5,
            8,
            mine_rock.scale(0.88),
            MAT_VOLCANIC_BASALT,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    b.push_mesh(
        crate::engine::mesh_curves::build_cavern_tube(
            &[
                Vec3::new(-25.0, 2.0, 84.0),
                Vec3::new(-25.0, -5.0, 100.0),
                Vec3::new(-34.0, -12.0, 112.0),
            ],
            14.5,
            9.2,
            8,
            mine_rock.scale(0.82),
            MAT_VOLCANIC_BASALT,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    // Fast-slide mine pole & iron chain-net wall!
    add_pole(b, ZoneId::BlackironMines, -38.0, 112.0, -12.0, 12.0, PoleKind::Timber);
    add_climb_surface(b, ZoneId::BlackironMines, Vec3::new(-45.5, -12.0, 98.0), Vec3::X, 2.4, -12.0, 2.0, ClimbKind::IronChainNet, None);
    push_trap(TrapKind::RollingBoulder, ZoneId::BlackironMines, Vec3::new(-41.0, 7.0, 99.0), 3.2, 2.9, 0.0, 66.0, true);
    push_trap(TrapKind::CrushingBlock, ZoneId::BlackironMines, Vec3::new(-33.0, -12.0, 108.0), 2.6, 2.7, 0.6, 70.0, false);
    for &my in &[12.0, 2.0, -12.0] {
        b.static_lights.push(PointLight::new(Vec3::new(-33.0, my + 3.8, 96.0), Rgb::EMBER, 19.0, 1.7));
    }
    // Tomb #13: Blackiron Smelter Tomb
    add_dungeon_tomb(
        b,
        tombs,
        "Blackiron Smelter Tomb",
        ZoneId::BlackironMines,
        Vec3::new(-34.0, -12.0, 94.0),
        Vec3::new(-34.0, -12.0, 97.2),
        0.0,
    );
    // Illusory Walls DW#15 & DW#16
    add_illusory_wall(b, destroyable_walls, ZoneId::BlackironMines, -22.0, -21.2, 2.0, 6.0, 84.0, 89.0, mine_rock, MAT_STONE, "Loose timber-shored ore seam");
    add_illusory_wall(b, destroyable_walls, ZoneId::BlackironMines, -44.0, -39.0, -12.0, -8.0, 116.8, 117.6, mine_rock, MAT_STONE, "Sealed smelter vault wall");
    // SC #14: Blackiron Mine Lift -> Frostpeak West Watchtower!
    shortcuts.push(ShortcutPoint {
        index: 14,
        name: "Blackiron Mine Lift",
        zone: ZoneId::BlackironMines,
        unlock_pos: Vec3::new(-34.0, -12.0, 104.0),
        locked_side_pos: Some(Vec3::new(-28.0, 28.0, 100.0)),
        locked_side_zone: Some(ZoneId::FrostpeakOverlook),
        gate_pos: Vec3::new(-34.0, -12.0, 104.0),
        gate_yaw: 0.0,
        unlock_message: "Engaged the Blackiron Mine Lift up to Frostpeak Summit!",
        lift_endpoints: Some((
            Vec3::new(-34.0, -12.0, 104.0),
            ZoneId::BlackironMines,
            Vec3::new(-28.0, 28.0, 100.0),
            ZoneId::FrostpeakOverlook,
        )),
    });
    // SC #15: Clockwork Sky-Cage Lift (ClockworkSpire Y=30 <-> RustCloister Y=12)
    shortcuts.push(ShortcutPoint {
        index: 15,
        name: "Clockwork Sky-Cage Lift",
        zone: ZoneId::ClockworkSpire,
        unlock_pos: Vec3::new(-60.0, 30.0, 266.0),
        locked_side_pos: Some(Vec3::new(-74.0, 12.0, 250.0)),
        locked_side_zone: Some(ZoneId::RustCloister),
        gate_pos: Vec3::new(-60.0, 30.0, 266.0),
        gate_yaw: 0.0,
        unlock_message: "Released the Clockwork Sky-Cage Lift back to Rust Cloister!",
        lift_endpoints: Some((
            Vec3::new(-60.0, 30.0, 266.0),
            ZoneId::ClockworkSpire,
            Vec3::new(-74.0, 12.0, 250.0),
            ZoneId::RustCloister,
        )),
    });
    // SC #16: Quarry Bastion Gate (BlackironMines <-> IronhearthCamp)
    shortcuts.push(ShortcutPoint {
        index: 16,
        name: "Quarry Bastion Gate",
        zone: ZoneId::BlackironMines,
        unlock_pos: Vec3::new(-46.0, -12.0, 86.0),
        locked_side_pos: Some(Vec3::new(-52.0, -12.0, 84.0)),
        locked_side_zone: Some(ZoneId::IronhearthCamp),
        gate_pos: Vec3::new(-46.0, -12.0, 86.0),
        gate_yaw: 0.0,
        unlock_message: "Unbarred the Quarry Bastion Gate into Ironhearth Outpost!",
        lift_endpoints: Some((
            Vec3::new(-46.0, -12.0, 86.0),
            ZoneId::BlackironMines,
            Vec3::new(-52.0, -12.0, 84.0),
            ZoneId::IronhearthCamp,
        )),
    });

    // =========================================================================
    // DUNGEON #15: SUNKEN CATHEDRAL OF ST. VAEL (Zone 29, Lv 74-86)
    // + BOSS #5 ARENA: AURELIA SANCTUM (Zone 30, Lv 88-92 — Choir-Matriarch Aurelia)
    // X: -164..-72, Z: 164..220, Y = -10.0 (submerged gothic abbey beneath Sunken Basin!)
    // =========================================================================
    let abbey_stone = Rgb::new(56, 62, 78);
    // Spiral descent stair from Sunken Basin west bank (X: -124..-116, Z: 196..212, Y: 2.35 -> -10.0)
    b.add_dungeon_ramp_z(-124.0, -116.0, 196.0, 212.0, -10.0, 2.35, abbey_stone, MAT_WET_STONE, ZoneId::SunkenCathedral);
    // Flooded Grand Nave (X: -128..-72, Z: 164..220, Y = -10.0) carved around crumbling vault pit (-98..-92, 180..185)
    b.add_floor(-128.0, -98.0, 164.0, 220.0, -10.0, abbey_stone, MAT_WET_STONE, ZoneId::SunkenCathedral);
    b.add_floor(-98.0, -92.0, 164.0, 180.0, -10.0, abbey_stone, MAT_WET_STONE, ZoneId::SunkenCathedral);
    b.add_floor(-98.0, -92.0, 185.0, 220.0, -10.0, abbey_stone, MAT_WET_STONE, ZoneId::SunkenCathedral);
    b.add_floor(-92.0, -72.0, 164.0, 220.0, -10.0, abbey_stone, MAT_WET_STONE, ZoneId::SunkenCathedral);
    // Sunken Crypt Pit below the crumbling slab (X: -102..-88, Z: 176..189, Y = -16.0) + escape ladder!
    b.add_floor(-102.0, -88.0, 176.0, 189.0, -16.0, abbey_stone.scale(0.8), MAT_WET_STONE, ZoneId::SunkenCathedral);
    b.add_solid_wall(-102.6, -102.0, -16.0, -10.0, 175.4, 189.6, abbey_stone, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-88.0, -87.4, -16.0, -10.0, 175.4, 189.6, abbey_stone, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-102.0, -88.0, -16.0, -10.0, 175.4, 176.0, abbey_stone, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-102.0, -88.0, -16.0, -10.0, 189.0, 189.6, abbey_stone, MAT_STONE, MASK_STATIC, None, None, None);
    add_climb_surface(b, ZoneId::SunkenCathedral, Vec3::new(-88.5, -16.0, 182.5), -Vec3::X, 1.6, -16.0, -10.0, ClimbKind::WoodLadder, None);
    // Split water quads & WaterZones cleanly around the open pit (-98.5..-91.5, 179.5..185.5)
    b.push_mesh(
        build_water_quad(25.5, 48.0, Rgb::new(22, 46, 82)),
        Mat4::from_translation(Vec3::new(-111.25, -9.88, 192.0)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(15.5, 48.0, Rgb::new(22, 46, 82)),
        Mat4::from_translation(Vec3::new(-83.75, -9.88, 192.0)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(7.0, 11.5, Rgb::new(22, 46, 82)),
        Mat4::from_translation(Vec3::new(-95.0, -9.88, 173.75)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(7.0, 30.5, Rgb::new(22, 46, 82)),
        Mat4::from_translation(Vec3::new(-95.0, -9.88, 200.75)),
        MASK_STATIC,
    );
    for &(wx0, wx1, wz0, wz1) in &[
        (-124.0, -98.5, 168.0, 216.0),
        (-91.5, -76.0, 168.0, 216.0),
        (-98.5, -91.5, 168.0, 179.5),
        (-98.5, -91.5, 185.5, 216.0),
    ] {
        b.water_zones.push(WaterZone {
            min_x: wx0,
            max_x: wx1,
            min_z: wz0,
            max_z: wz1,
            surface_y: -9.88,
            exclude_circle: Some((-118.0, 174.0, 4.5)),
        });
    }
    // High gothic cathedral rafters (Y = -4.0) reached by ivy wall & fluted column pole!
    b.add_floor(-110.0, -84.0, 189.0, 193.0, -4.0, Rgb::new(82, 86, 102), MAT_STONE, ZoneId::SunkenCathedral);
    add_pole(b, ZoneId::SunkenCathedral, -86.0, 191.0, -10.0, -4.0, PoleKind::TemplePillar);
    add_climb_surface(b, ZoneId::SunkenCathedral, Vec3::new(-109.5, -10.0, 191.0), -Vec3::X, 2.4, -10.0, -4.0, ClimbKind::IvyCastleWall, None);
    // Stained-glass MAT_GLASS lancet windows & gothic colonnade
    for &cx in &[-116.0, -100.0, -84.0] {
        b.add_prop_cyl_collided("cathedral_pillar_n", build_pillar(0.70, 9.5, abbey_stone), Vec3::new(cx, -10.0, 170.0), 0.0, 0.70, 9.5);
        b.add_prop_cyl_collided("cathedral_pillar_s", build_pillar(0.70, 9.5, abbey_stone), Vec3::new(cx, -10.0, 214.0), 0.0, 0.70, 9.5);
        b.push_mesh(
            build_wall_block(2.6, 6.0, 0.25, Rgb::new(90, 155, 240), MAT_GLASS),
            Mat4::from_translation(Vec3::new(cx, -8.0, 164.4)),
            MASK_STATIC,
        );
        b.push_mesh(
            crate::engine::mesh_curves::build_gothic_vault_bay(
                Vec3::new(cx, -1.5, 192.0),
                18.6,
                56.0,
                -1.5,
                5.2,
                abbey_stone.scale(0.88),
                MAT_WET_STONE,
            ),
            Mat4::IDENTITY,
            MASK_STATIC,
        );
        b.static_lights.push(PointLight::new(Vec3::new(cx, -4.5, 191.0), Rgb::new(135, 185, 255), 22.0, 1.55));
    }
    add_crumble(b, ZoneId::SunkenCathedral, -98.0, -92.0, 180.0, 185.0, -10.0, false, true);
    push_trap(TrapKind::DropCageTrap, ZoneId::SunkenCathedral, Vec3::new(-98.0, -10.0, 192.0), 3.0, 2.8, 0.0, 74.0, false);
    // Tomb #14: Sunken Cloister Tomb
    add_dungeon_tomb(
        b,
        tombs,
        "Sunken Cloister Tomb",
        ZoneId::SunkenCathedral,
        Vec3::new(-98.0, -10.0, 200.0),
        Vec3::new(-98.0, -10.0, 203.2),
        0.0,
    );
    // Illusory Walls DW#17 & DW#18
    add_illusory_wall(b, destroyable_walls, ZoneId::SunkenCathedral, -74.0, -73.2, -10.0, -5.0, 188.0, 195.0, abbey_stone, MAT_STONE, "Submerged reliquary wall in Sunken Cathedral");
    add_illusory_wall(b, destroyable_walls, ZoneId::SunkenCathedral, -104.0, -98.0, -10.0, -5.0, 218.8, 219.6, abbey_stone, MAT_STONE, "Hidden choir crypt wall in Sunken Cathedral");
    // Zone 30: Aurelia Sanctum (Boss #5 Arena — Choir-Matriarch Aurelia!) with full perimeter sanctuary enclosure
    b.add_floor(-164.0, -128.0, 174.0, 210.0, -10.0, Rgb::new(62, 70, 96), MAT_POLISHED_METAL, ZoneId::AureliaSanctum);
    b.add_solid_wall(-164.8, -164.0, -10.0, 2.0, 173.2, 210.8, abbey_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-164.8, -127.6, -10.0, 2.0, 173.2, 174.0, abbey_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-164.8, -127.6, -10.0, 2.0, 210.0, 210.8, abbey_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-128.4, -127.6, -10.0, 2.0, 174.0, 187.0, abbey_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-128.4, -127.6, -10.0, 2.0, 197.0, 210.0, abbey_stone, MAT_WET_STONE, MASK_STATIC, None, None, None);
    b.push_mesh(
        crate::engine::mesh_curves::build_gothic_vault_bay(
            Vec3::new(-146.0, 0.5, 192.0),
            36.0,
            36.0,
            0.5,
            6.5,
            abbey_stone.scale(0.9),
            MAT_WET_STONE,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(28.0, 28.0, Rgb::new(26, 48, 86)),
        Mat4::from_translation(Vec3::new(-146.0, -9.88, 192.0)),
        MASK_STATIC,
    );
    b.water_zones.push(WaterZone {
        min_x: -160.0,
        max_x: -132.0,
        min_z: 178.0,
        max_z: 206.0,
        surface_y: -9.88,
        exclude_circle: Some((-148.0, 192.0, 5.0)),
    });
    for &(ax, az) in &[(-158.0, 180.0), (-158.0, 204.0), (-136.0, 180.0), (-136.0, 204.0)] {
        b.add_prop_cyl_collided("aurelia_pillar", build_pillar(0.75, 9.5, Rgb::new(82, 92, 124)), Vec3::new(ax, -10.0, az), 0.0, 0.75, 9.5);
        b.static_lights.push(PointLight::new(Vec3::new(ax, -3.5, az), Rgb::PALE_FLAME, 22.0, 1.8));
    }
    add_boss_fog_gate(
        b,
        fog_gates,
        5,
        "Aurelia Sanctum Fog Gate (Choir-Matriarch Aurelia)",
        ZoneId::SunkenCathedral,
        ZoneId::AureliaSanctum,
        -128.4,
        -127.6,
        -10.0,
        -3.0,
        187.0,
        197.0,
        Vec3::new(-126.5, -10.0, 192.0),
        Vec3::new(-133.0, -10.0, 192.0),
    );

    // =========================================================================
    // DUNGEON #16: THE ASHEN UNDERDARK (Zone 31, Lv 100-120)
    // X: -28..28, Z: -18..36, Y = -22.0 — Starry vault 50m directly beneath the Pantheon!
    // =========================================================================
    let under_stone = Rgb::new(34, 38, 56);
    // Physical descent tunnel from BlackironMines lower vault (X: -26..-20, Z: 36..82, Y: -22.0 -> -12.0)
    b.add_dungeon_ramp_z(-26.0, -20.0, 36.0, 82.0, -22.0, -12.0, under_stone, MAT_STONE, ZoneId::AshenUnderdark);
    // Vast starry subterranean cavern floor & glowing underground reflective river carved around crumble pit (-10..-6, 18..22)
    b.add_floor(-28.0, -10.0, -18.0, 36.0, -22.0, under_stone, MAT_WET_STONE, ZoneId::AshenUnderdark);
    b.add_floor(-10.0, -6.0, -18.0, 18.0, -22.0, under_stone, MAT_WET_STONE, ZoneId::AshenUnderdark);
    b.add_floor(-10.0, -6.0, 22.0, 36.0, -22.0, under_stone, MAT_WET_STONE, ZoneId::AshenUnderdark);
    b.add_floor(-6.0, 28.0, -18.0, 36.0, -22.0, under_stone, MAT_WET_STONE, ZoneId::AshenUnderdark);
    // Sunken Obsidian Crystal Pit below the crumbling slab (-13..-3, 15..25, Y = -28.0) + IronLadder escape!
    b.add_floor(-13.0, -3.0, 15.0, 25.0, -28.0, under_stone.scale(0.8), MAT_WET_STONE, ZoneId::AshenUnderdark);
    b.add_solid_wall(-13.6, -13.0, -28.0, -22.0, 14.4, 25.6, under_stone, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-3.0, -2.4, -28.0, -22.0, 14.4, 25.6, under_stone, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-13.0, -3.0, -28.0, -22.0, 14.4, 15.0, under_stone, MAT_STONE, MASK_STATIC, None, None, None);
    b.add_solid_wall(-13.0, -3.0, -28.0, -22.0, 25.0, 25.6, under_stone, MAT_STONE, MASK_STATIC, None, None, None);
    add_climb_surface(b, ZoneId::AshenUnderdark, Vec3::new(-3.5, -28.0, 20.0), -Vec3::X, 1.6, -28.0, -22.0, ClimbKind::IronLadder, None);
    b.push_mesh(
        build_water_quad(13.5, 46.0, Rgb::new(16, 28, 56)),
        Mat4::from_translation(Vec3::new(-17.25, -21.88, 9.0)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(29.5, 46.0, Rgb::new(16, 28, 56)),
        Mat4::from_translation(Vec3::new(9.25, -21.88, 9.0)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(5.0, 31.5, Rgb::new(16, 28, 56)),
        Mat4::from_translation(Vec3::new(-8.0, -21.88, 1.75)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_water_quad(5.0, 9.5, Rgb::new(16, 28, 56)),
        Mat4::from_translation(Vec3::new(-8.0, -21.88, 27.25)),
        MASK_STATIC,
    );
    for &(wx0, wx1, wz0, wz1) in &[
        (-24.0, -10.5, -14.0, 32.0),
        (-5.5, 24.0, -14.0, 32.0),
        (-10.5, -5.5, -14.0, 17.5),
        (-10.5, -5.5, 22.5, 32.0),
    ] {
        b.water_zones.push(WaterZone {
            min_x: wx0,
            max_x: wx1,
            min_z: wz0,
            max_z: wz1,
            surface_y: -21.88,
            exclude_circle: Some((0.0, 8.0, 7.5)),
        });
    }
    // Nocturnal Obsidian Dome arching over the Ashen Underdark + scattered celestial stars
    b.push_mesh(
        crate::engine::mesh_curves::build_dome_roof(
            Vec3::new(0.0, -14.0, 9.0),
            38.0,
            18.0,
            0.0,
            7,
            20,
            Rgb::new(22, 24, 38),
            MAT_VOLCANIC_BASALT,
        ),
        Mat4::IDENTITY,
        MASK_STATIC,
    );
    for si in 0..36usize {
        let ang = (si as f32) * 2.3999632;
        let rad = 10.0 + ((si * 17) % 21) as f32;
        let elev = ((1.0 - (rad / 38.0).powi(2)).max(0.05)).sqrt();
        let sx = ang.cos() * rad;
        let sz = 9.0 + ang.sin() * rad;
        let sy = -14.0 + 17.4 * elev;
        b.push_mesh(
            build_wall_block(0.32, 0.32, 0.32, Rgb::new(175, 210, 255), MAT_EMISSIVE),
            Mat4::from_translation(Vec3::new(sx, sy, sz)),
            MASK_STATIC,
        );
    }
    // Glowing pale monoliths & starry ceiling lights!
    for &(mx, mz) in &[(-18.0, -8.0), (18.0, -8.0), (-18.0, 24.0), (18.0, 24.0), (0.0, -12.0)] {
        b.add_prop_cyl_collided("underdark_monolith", build_pillar(0.85, 11.0, Rgb::new(56, 68, 108)), Vec3::new(mx, -22.0, mz), 0.0, 0.85, 11.0);
        b.push_mesh(
            build_wall_block(0.5, 4.0, 0.5, Rgb::PALE_FLAME, MAT_EMISSIVE),
            Mat4::from_translation(Vec3::new(mx, -15.0, mz)),
            MASK_STATIC,
        );
        b.static_lights.push(PointLight::new(Vec3::new(mx, -14.0, mz), Rgb::new(150, 195, 255), 26.0, 1.85));
    }
    // Moving starlight bridge + crumbling obsidian stones + climbable pillar
    moving_platforms.push(MovingPlatform {
        orbit_radius: 0.0,
        id: moving_platforms.len(),
        zone: ZoneId::AshenUnderdark,
        pos_a: Vec3::new(-12.0, -21.8, 8.0),
        pos_b: Vec3::new(12.0, -21.8, 8.0),
        half_extents: Vec3::new(2.4, 0.35, 2.4),
        speed: 0.6,
        phase_offset: 0.5,
        color: Rgb::new(110, 140, 200),
    });
    add_crumble(b, ZoneId::AshenUnderdark, -10.0, -6.0, 18.0, 22.0, -22.0, false, false);
    add_pole(b, ZoneId::AshenUnderdark, 12.0, 18.0, -22.0, -12.0, PoleKind::TemplePillar);
    push_trap(TrapKind::FlameSweeper, ZoneId::AshenUnderdark, Vec3::new(0.0, -22.0, 32.0), 3.4, 2.3, 0.0, 88.0, false);
    // Illusory Wall DW#19 (secret star-vault in Ashen Underdark)
    add_illusory_wall(b, destroyable_walls, ZoneId::AshenUnderdark, 25.2, 26.0, -22.0, -16.0, 4.0, 12.0, Rgb::new(50, 56, 86), MAT_ICE, "Shimmering starlight veil in Ashen Underdark");
    // Tomb #15: Underdark Star-Monolith
    add_dungeon_tomb(
        b,
        tombs,
        "Underdark Star-Monolith",
        ZoneId::AshenUnderdark,
        Vec3::new(0.0, -22.0, 24.0),
        Vec3::new(0.0, -22.0, 27.2),
        0.0,
    );
    // SC #17: DEEP PANTHEON LIFT — rises 50.35m straight back to the Pantheon of the Reflecting Pool!
    shortcuts.push(ShortcutPoint {
        index: 17,
        name: "Deep Pantheon Lift",
        zone: ZoneId::AshenUnderdark,
        unlock_pos: Vec3::new(0.0, -22.0, 8.0),
        locked_side_pos: Some(Vec3::new(0.0, 28.35, 12.0)),
        locked_side_zone: Some(ZoneId::AshenSanctuary),
        gate_pos: Vec3::new(0.0, -22.0, 8.0),
        gate_yaw: 0.0,
        unlock_message: "Awakened the Deep Pantheon Lift — ascending 50m back to the Pantheon of the Reflecting Pool!",
        lift_endpoints: Some((
            Vec3::new(0.0, -22.0, 8.0),
            ZoneId::AshenUnderdark,
            Vec3::new(0.0, 28.35, 12.0),
            ZoneId::AshenSanctuary,
        )),
    });
}
