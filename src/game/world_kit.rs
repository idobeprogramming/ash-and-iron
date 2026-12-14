//! Building kit for the open world (phases D-H): houses, taverns with rentable rooms,
//! towers, windmills, viaducts, and a deterministic room-grid dungeon generator with a
//! boss arena (fog gate), a tomb by the entrance and a lift shortcut back out.
//!
//! Every layout is a pure function of its spec and pad, so the geometry (built once in
//! [`crate::game::world3d::World3D::build`]) and the inhabitants (spawned from save
//! state) always agree.

use crate::engine::mesh::{build_cage_lift, build_castle_tower, build_loot_pedestal, build_wall_block};
use crate::engine::props_dungeon::*;
use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{PointLight, MAT_STONE, MAT_WOOD};
use crate::engine::terminal::Rgb;
use crate::game::enemies::{Enemy, EnemyArchetype};
use crate::game::open_world::{BuildSite, OpenWorld, OW_ORIGIN_X, OW_ORIGIN_Z};
use crate::game::world3d::{
    DungeonTrap, FogGatePoint, Location, PickupReward, ShortcutPoint, SpikeTombPoint, ToggleCond, TrapKind,
    WallAabb, WorldBuilder, WorldPickup, ZoneId, MASK_STATIC,
};
use glam::{Mat4, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// Shared open world used to place things on the terrain without a built `World3D`.
pub fn ow() -> &'static OpenWorld {
    static OW: std::sync::OnceLock<OpenWorld> = std::sync::OnceLock::new();
    OW.get_or_init(OpenWorld::new)
}

/// World-space pad rectangle and floor height.
#[derive(Debug, Clone, Copy)]
pub struct Pad {
    pub x0: f32,
    pub x1: f32,
    pub z0: f32,
    pub z1: f32,
    pub y: f32,
}

impl Pad {
    pub fn of(site: BuildSite) -> Self {
        Self {
            x0: OW_ORIGIN_X + site.min.x,
            x1: OW_ORIGIN_X + site.max.x,
            z0: OW_ORIGIN_Z + site.min.y,
            z1: OW_ORIGIN_Z + site.max.y,
            y: site.height,
        }
    }
    pub fn named(name: &str) -> Self {
        Self::of(ow().site(name))
    }
    pub fn cx(&self) -> f32 {
        (self.x0 + self.x1) * 0.5
    }
    pub fn cz(&self) -> f32 {
        (self.z0 + self.z1) * 0.5
    }
    pub fn at(&self, x: f32, z: f32) -> Vec3 {
        Vec3::new(x, self.y, z)
    }
}

/// Natural terrain height at world `(x, z)`.
pub fn ground(x: f32, z: f32) -> f32 {
    ow().sample(x, z).map_or_else(
        || {
            let (u, v) = OpenWorld::to_local(x, z);
            ow().height_local(u, v)
        },
        |s| s.height,
    )
}

/// Tiny deterministic RNG (xorshift), seeded from a name.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(name: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in name.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        Self(h | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

#[inline]
pub fn wall(b: &mut WorldBuilder, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, col: Rgb, mat: u8) {
    b.add_solid_wall(x0, x1, y0, y1, z0, z1, col, mat, MASK_STATIC, None, None, None);
}

pub fn torch(b: &mut WorldBuilder, pos: Vec3, yaw: f32, flame: Rgb) {
    b.push_mesh(
        build_wall_torch_sconce(Rgb::IRON, flame),
        Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw),
        MASK_STATIC,
    );
    b.static_lights.push(PointLight::new(pos + Vec3::new(0.0, 0.6, 0.0), flame, 11.0, 1.3));
}

/// Running counters shared by every region builder.
pub struct Ctx<'a> {
    pub tombs: &'a mut Vec<SpikeTombPoint>,
    pub shortcuts: &'a mut Vec<ShortcutPoint>,
    /// Fog gates are collected here and appended in boss-slot order at the end.
    pub fog_gates: Vec<FogGatePoint>,
    pub pickups: &'a mut Vec<WorldPickup>,
    pub traps: &'a mut Vec<DungeonTrap>,
    pub next_pickup: u32,
}

impl Ctx<'_> {
    pub fn tomb(&mut self, b: &mut WorldBuilder, name: &'static str, zone: ZoneId, pos: Vec3, stand: Vec3, yaw: f32) -> usize {
        let index = self.tombs.len();
        b.add_tomb_collided(pos, yaw);
        b.static_lights.push(PointLight::new(pos + Vec3::new(0.0, 1.8, 0.0), Rgb::PALE_FLAME, 9.0, 1.1));
        self.tombs.push(SpikeTombPoint { index, name, zone, pos, yaw, stand_pos: stand });
        index
    }

    pub fn pickup(&mut self, b: &mut WorldBuilder, label: &'static str, zone: ZoneId, pos: Vec3, reward: PickupReward) {
        let id = self.next_pickup;
        self.next_pickup += 1;
        b.push_mesh(build_loot_pedestal(false), Mat4::from_translation(pos), MASK_STATIC);
        self.pickups.push(WorldPickup { id, code_name: label, label, zone, pos, reward });
    }

    /// Lift shortcut between two points (unlocked from `top`, the far side).
    pub fn lift(
        &mut self,
        b: &mut WorldBuilder,
        name: &'static str,
        message: &'static str,
        far: (Vec3, ZoneId),
        near: (Vec3, ZoneId),
    ) -> usize {
        let index = self.shortcuts.len();
        for p in [far.0, near.0] {
            b.push_mesh(build_cage_lift(2.0, 2.8), Mat4::from_translation(p), MASK_STATIC);
            b.static_lights.push(PointLight::new(p + Vec3::new(0.0, 3.2, 0.0), Rgb::GOLD, 7.0, 0.9));
        }
        self.shortcuts.push(ShortcutPoint {
            index,
            name,
            zone: far.1,
            unlock_pos: far.0,
            locked_side_pos: Some(near.0),
            locked_side_zone: Some(near.1),
            gate_pos: far.0,
            gate_yaw: 0.0,
            unlock_message: message,
            lift_endpoints: Some((far.0, far.1, near.0, near.1)),
        });
        index
    }

    /// Door shortcut: `unlock` stands on the opening side, `locked` on the barred side.
    pub fn door(&mut self, name: &'static str, message: &'static str, zone: ZoneId, unlock: Vec3, locked: (Vec3, ZoneId)) -> usize {
        let index = self.shortcuts.len();
        self.shortcuts.push(ShortcutPoint {
            index,
            name,
            zone,
            unlock_pos: unlock,
            locked_side_pos: Some(locked.0),
            locked_side_zone: Some(locked.1),
            gate_pos: unlock,
            gate_yaw: 0.0,
            unlock_message: message,
            lift_endpoints: None,
        });
        index
    }

    pub fn trap(&mut self, kind: TrapKind, zone: ZoneId, pos: Vec3, damage: f32) {
        let id = self.traps.len();
        self.traps.push(DungeonTrap {
            id,
            kind,
            zone,
            pos,
            radius: 1.8,
            period: 2.8,
            phase_offset: (id % 5) as f32 * 0.5,
            damage,
            axis_z: id % 2 == 0,
        });
    }
}

/// Which wall a door is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    North,
    South,
    East,
    West,
}

/// Rectangular room with a door: walls, floor, ceiling and a pitched roof.
#[allow(clippy::too_many_arguments)]
pub fn shell(
    b: &mut WorldBuilder,
    x0: f32,
    x1: f32,
    z0: f32,
    z1: f32,
    y: f32,
    h: f32,
    door: Side,
    door_w: f32,
    col: Rgb,
    roof: Option<Rgb>,
    zone: ZoneId,
) {
    let t = 0.5;
    let (cx, cz) = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
    let dh = 3.0f32.min(h - 0.4);
    let hw = door_w * 0.5;
    let solid_z = |b: &mut WorldBuilder, z: f32| wall(b, x0 - t, x1 + t, y, y + h, z - t * 0.5, z + t * 0.5, col, MAT_STONE);
    let solid_x = |b: &mut WorldBuilder, x: f32| wall(b, x - t * 0.5, x + t * 0.5, y, y + h, z0, z1, col, MAT_STONE);
    match door {
        Side::North => b.add_doorway_wall_z(z0, x0 - t, x1 + t, cx - hw, cx + hw, y, h, dh, t, col, MAT_STONE, None, None, None),
        _ => solid_z(b, z0),
    }
    match door {
        Side::South => b.add_doorway_wall_z(z1, x0 - t, x1 + t, cx - hw, cx + hw, y, h, dh, t, col, MAT_STONE, None, None, None),
        _ => solid_z(b, z1),
    }
    match door {
        Side::West => b.add_doorway_wall_x(x0, z0, z1, cz - hw, cz + hw, y, h, dh, t, col, MAT_STONE, None, None, None),
        _ => solid_x(b, x0),
    }
    match door {
        Side::East => b.add_doorway_wall_x(x1, z0, z1, cz - hw, cz + hw, y, h, dh, t, col, MAT_STONE, None, None, None),
        _ => solid_x(b, x1),
    }
    b.add_floor_flat(x0, x1, z0, z1, y, zone, Rgb::new(104, 78, 54), MAT_WOOD, None, None, MASK_STATIC);
    b.add_ceiling_slab(x0, x1, y + h, y + h + 0.3, z0, z1, Rgb::new(84, 62, 44));
    if let Some(rc) = roof {
        b.push_mesh(
            build_pitched_roof_and_details(x1 - x0, z1 - z0, h, 2.6, rc, Rgb::new(92, 64, 40), true, false),
            Mat4::from_translation(Vec3::new(cx, y, cz)),
            MASK_STATIC,
        );
    }
}

/// A furnished house (bed, table, barrel) with its door on `door`.
pub fn house(b: &mut WorldBuilder, x0: f32, z0: f32, w: f32, d: f32, y: f32, door: Side, wall_col: Rgb, roof: Rgb, zone: ZoneId, seed: u64) {
    let (x1, z1) = (x0 + w, z0 + d);
    shell(b, x0, x1, z0, z1, y, 4.2, door, 2.2, wall_col, Some(roof), zone);
    // Furniture in the corners away from the door.
    let far_corner = match door {
        Side::North => (x1 - 1.4, z1 - 1.6),
        Side::South => (x0 + 1.4, z0 + 1.6),
        Side::East => (x0 + 1.6, z1 - 1.4),
        Side::West => (x1 - 1.6, z0 + 1.4),
    };
    let other_corner = match door {
        Side::North => (x0 + 1.4, z1 - 1.4),
        Side::South => (x1 - 1.4, z0 + 1.4),
        Side::East => (x0 + 1.4, z0 + 1.4),
        Side::West => (x1 - 1.4, z1 - 1.4),
    };
    let blanket = [Rgb::new(140, 36, 40), Rgb::new(48, 82, 118), Rgb::new(92, 110, 60)][(seed % 3) as usize];
    b.add_prop_box_collided("HouseBed", build_inn_bed(blanket), Vec3::new(far_corner.0, y, far_corner.1), 0.0, 0.68, 0.95, 1.12);
    b.add_prop_cyl_collided("HouseBarrel", build_oak_barrel(0.9), Vec3::new(other_corner.0, y, other_corner.1), 0.0, 0.36, 0.95);
    b.add_prop_box_collided(
        "HouseTable",
        build_tavern_table(1.2, 0.9),
        Vec3::new((x0 + x1) * 0.5, y, (z0 + z1) * 0.5),
        0.0,
        0.62,
        0.95,
        0.47,
    );
    b.static_lights.push(PointLight::new(Vec3::new((x0 + x1) * 0.5, y + 3.0, (z0 + z1) * 0.5), Rgb::new(255, 190, 120), 9.0, 1.0));
}

/// Where a tavern's keeper stands and the tomb of its room.
#[derive(Debug, Clone, Copy)]
pub struct TavernSpots {
    pub keeper: Vec3,
    pub tomb: usize,
}

/// Tavern (door on its south wall, `w >= 20`, `d >= 16`): bar along the north wall, hearth
/// on the west wall, tables, chandeliers, and a rentable room in the north-east corner
/// with its tomb.
#[allow(clippy::too_many_arguments)]
pub fn tavern(
    b: &mut WorldBuilder,
    ctx: &mut Ctx,
    x0: f32,
    z0: f32,
    w: f32,
    d: f32,
    y: f32,
    room: usize,
    tomb_name: &'static str,
    wall_col: Rgb,
    roof: Rgb,
    zone: ZoneId,
) -> TavernSpots {
    let (x1, z1) = (x0 + w, z0 + d);
    let cx = (x0 + x1) * 0.5;
    let warm = Rgb::new(255, 196, 120);
    let timber = Rgb::new(92, 64, 40);
    shell(b, x0, x1, z0, z1, y, 5.0, Side::South, 3.2, wall_col, Some(roof), zone);
    b.chimney_positions.push(Vec3::new(x0 + 1.0, y + 8.0, (z0 + z1) * 0.5));
    // Bar: back shelf on the north wall, counter in front, keeper between.
    let bar_x = x0 + (w - 6.4) * 0.5;
    b.add_prop_box_collided("TavernBackBar", build_backbar_bottle_shelf(4.6, 2.5), Vec3::new(bar_x, y, z0 + 0.7), PI, 2.3, 2.5, 0.25);
    b.add_prop_box_collided("TavernCounter", build_tavern_bar_counter(5.2), Vec3::new(bar_x, y, z0 + 4.4), PI, 2.6, 1.15, 0.5);
    let keeper = Vec3::new(bar_x, y, z0 + 2.9);
    // Hearth on the west wall.
    let hz = (z0 + z1) * 0.5 + 1.5;
    b.add_prop_box_collided("TavernHearth", build_tavern_hearth_fireplace(2.8, 4.4), Vec3::new(x0 + 0.9, y, hz), FRAC_PI_2, 1.45, 4.2, 0.65);
    b.hearth_positions.push(Vec3::new(x0 + 1.2, y + 0.7, hz));
    b.static_lights.push(PointLight::new(Vec3::new(x0 + 2.2, y + 1.5, hz), Rgb::EMBER, 14.0, 1.7));
    // Tables in the south half (clear of the door lane).
    for &(tx, tz) in &[(x0 + 5.0, z1 - 4.2), (x1 - 5.0, z1 - 4.2), (x0 + 5.0, z1 - 9.0)] {
        if tz < z0 + 7.5 {
            continue;
        }
        b.add_prop_box_collided("TavernTable", build_tavern_table(1.8, 1.2), Vec3::new(tx, y, tz), 0.0, 0.92, 0.95, 0.62);
        b.add_prop_box_collided("TavernBench", build_wooden_bench(3.0), Vec3::new(tx, y, tz - 1.35), 0.0, 1.5, 0.65, 0.3);
        b.add_prop_box_collided("TavernBench", build_wooden_bench(3.0), Vec3::new(tx, y, tz + 1.35), 0.0, 1.5, 0.65, 0.3);
        b.push_mesh(build_candle_cluster(3), Mat4::from_translation(Vec3::new(tx, y + 0.95, tz)), MASK_STATIC);
    }
    b.add_chandelier(Vec3::new(cx, y + 5.0, (z0 + z1) * 0.5), 1.4, warm, 14.0);
    torch(b, Vec3::new(x1 - 0.3, y + 2.4, z1 - 3.0), -FRAC_PI_2, Rgb::EMBER);
    b.push_mesh(
        build_hanging_banner(1.2, 2.4, Rgb::new(140, 36, 40), Rgb::GOLD),
        Mat4::from_translation(Vec3::new(x0 + 0.3, y + 1.6, z1 - 3.0)) * Mat4::from_rotation_y(FRAC_PI_2),
        MASK_STATIC,
    );
    // Rentable room: north-east corner, door on its west partition.
    let rx0 = x1 - 6.4;
    let rz1 = z0 + 6.4;
    wall(b, rx0 - 0.2, rx0 + 0.2, y, y + 5.0, z0, z0 + 2.0, timber, MAT_WOOD);
    wall(b, rx0 - 0.2, rx0 + 0.2, y, y + 5.0, z0 + 4.6, rz1 + 0.2, timber, MAT_WOOD);
    wall(b, rx0 - 0.2, x1, y, y + 5.0, rz1 - 0.2, rz1 + 0.2, timber, MAT_WOOD);
    b.add_ceiling_slab(rx0 - 0.2, rx0 + 0.2, y + 3.2, y + 5.0, z0 + 2.0, z0 + 4.6, timber);
    b.push_toggle_mesh(
        build_wall_block(0.4, 3.2, 2.6, Rgb::new(112, 68, 36), MAT_WOOD),
        Mat4::from_translation(Vec3::new(rx0, y, z0 + 3.3)),
        ToggleCond::RoomLocked(room),
    );
    b.walls.push(WallAabb {
        min: Vec3::new(rx0 - 0.2, y, z0 + 2.0),
        max: Vec3::new(rx0 + 0.2, y + 3.2, z0 + 4.6),
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: Some(room),
        blocks_camera_only: false,
    });
    b.add_prop_box_collided("RoomBed", build_inn_bed(Rgb::new(140, 36, 40)), Vec3::new(x1 - 1.2, y, z0 + 4.6), 0.0, 0.68, 0.95, 1.12);
    b.static_lights.push(PointLight::new(Vec3::new(x1 - 3.0, y + 3.0, z0 + 3.2), warm, 8.0, 1.1));
    let tomb = ctx.tomb(
        b,
        tomb_name,
        zone,
        Vec3::new(x1 - 1.6, y, z0 + 1.6),
        Vec3::new(x1 - 4.2, y, z0 + 3.2),
        -FRAC_PI_2,
    );
    TavernSpots { keeper, tomb }
}

/// Round tower with a lookout platform and an inside ladder (climb from the door side).
pub fn watchtower(b: &mut WorldBuilder, x: f32, z: f32, y: f32, r: f32, h: f32, col: Rgb, zone: ZoneId) {
    b.add_prop_cyl_collided("Watchtower", build_castle_tower(r, h, col), Vec3::new(x, y, z), 0.0, r, h);
    b.add_floor_flat(x - r, x + r, z - r, z + r, y + h, zone, col, MAT_STONE, None, None, MASK_STATIC);
    b.add_climb_ladder_or_net(zone, Vec3::new(x, y, z + r), Vec3::Z, 1.1, y, y + h, crate::game::world3d::ClimbKind::IronLadder);
    b.static_lights.push(PointLight::new(Vec3::new(x, y + h + 1.5, z), Rgb::EMBER, 14.0, 1.2));
}

/// Windmill: stone drum and four sails facing south.
pub fn windmill(b: &mut WorldBuilder, x: f32, z: f32, y: f32, seed: u64) {
    let stone = Rgb::new(176, 168, 150);
    b.add_prop_cyl_collided("WindmillDrum", build_castle_tower(3.2, 10.0, stone), Vec3::new(x, y, z), 0.0, 3.2, 10.0);
    let hub = Vec3::new(x, y + 9.0, z + 3.6);
    let a0 = (seed % 90) as f32 * 0.0174;
    for k in 0..4 {
        let a = a0 + k as f32 * FRAC_PI_2;
        b.push_mesh(
            build_wall_block(1.4, 7.5, 0.15, Rgb::new(222, 214, 196), MAT_WOOD),
            Mat4::from_translation(hub) * Mat4::from_rotation_z(a),
            MASK_STATIC,
        );
    }
    b.push_mesh(
        build_pitched_roof_and_details(6.8, 6.8, 0.0, 3.0, Rgb::new(96, 70, 52), Rgb::new(92, 64, 40), false, false),
        Mat4::from_translation(Vec3::new(x, y + 10.0, z)),
        MASK_STATIC,
    );
}

/// Walkable arched viaduct along `pts` (deck surface points).
pub fn viaduct(b: &mut WorldBuilder, pts: &[Vec3], width: f32, pier_bottom: f32, zone: ZoneId, col: Rgb) {
    let (tris, walks, obbs) =
        crate::engine::mesh_curves::build_arched_viaduct(pts, width, 1.4, pier_bottom, (pts.len() / 4).max(1), zone, col, MAT_STONE);
    b.push_mesh(tris, Mat4::IDENTITY, MASK_STATIC);
    b.walk_tris.extend(walks);
    for o in obbs {
        b.add_wall_obb(o);
    }
}

/// Straight polyline from `a` to `b` sampled every `step` metres (for viaducts).
pub fn line(a: Vec3, b: Vec3, step: f32) -> Vec<Vec3> {
    let n = ((a.distance(b) / step).ceil() as usize).max(1);
    (0..=n).map(|i| a.lerp(b, i as f32 / n as f32)).collect()
}

// =============================================================================
// Dungeon generator
// =============================================================================

/// Visual theme of a dungeon.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub wall: Rgb,
    pub floor: Rgb,
    pub wall_mat: u8,
    pub floor_mat: u8,
    pub light: Rgb,
    /// Corner props: 0 pillar, 1 brazier, 2 bookshelf, 3 sarcophagus, 4 statue, 5 rubble,
    /// 6 barrel, 7 crate, 8 ice crystal, 9 obsidian spire, 10 dead tree, 11 gravestone,
    /// 12 candelabra, 13 bone pile, 14 gibbet cage, 15 weapon rack, 16 coffin, 17 alchemy
    /// bench, 18 iron maiden, 19 torture rack, 20 cauldron, 21 lectern, 22 urns, 23 banner
    /// stand, 24 gold heap, 25 altar.
    pub props: &'static [u8],
    /// Purposes of the dead-end rooms (see [`RoomKind`]).
    pub rooms: &'static [RoomKind],
}

/// What a dead-end dungeon room is furnished as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    Library,
    Crypt,
    Armory,
    Alchemy,
    Torture,
    Storeroom,
    Chapel,
    Treasury,
}

impl RoomKind {
    /// Furniture (prop kinds) along the room's solid walls.
    fn furniture(self) -> &'static [u8] {
        match self {
            Self::Library => &[2, 21, 2, 12],
            Self::Crypt => &[16, 12, 16, 13],
            Self::Armory => &[15, 23, 15, 6],
            Self::Alchemy => &[17, 20, 22, 2],
            Self::Torture => &[18, 19, 14, 13],
            Self::Storeroom => &[6, 7, 22, 7],
            Self::Chapel => &[25, 12, 23, 12],
            Self::Treasury => &[24, 22, 24, 12],
        }
    }
}

/// Boss of a dungeon (fights in a 2x2-cell arena behind a fog gate).
#[derive(Debug, Clone, Copy)]
pub struct BossSpec {
    pub slot: usize,
    pub archetype: EnemyArchetype,
    pub title: &'static str,
    pub level: u32,
    /// Open sky over the arena.
    pub open_air: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DungeonSpec {
    pub name: &'static str,
    pub site: &'static str,
    /// Fraction of the site pad used: `[u0, v0, u1, v1]`.
    pub sub: [f32; 4],
    /// Floor offset from the pad height (negative: sealed underground dungeon reached by lift).
    pub depth: f32,
    pub levels: (u32, u32),
    pub theme: Theme,
    pub entrance: Side,
    pub cell: f32,
    pub height: f32,
    pub enemies: &'static [EnemyArchetype],
    pub elite: EnemyArchetype,
    pub boss: Option<BossSpec>,
    pub tomb: Option<&'static str>,
    pub traps: &'static [TrapKind],
    pub loot: &'static [PickupReward],
}

/// A cell of the dungeon grid.
#[derive(Debug, Clone)]
pub struct Cell {
    pub c: usize,
    pub r: usize,
    pub center: Vec3,
    pub arena: bool,
    pub depth: usize,
    pub links: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct DungeonPlan {
    pub spec: DungeonSpec,
    pub pad: Pad,
    pub cols: usize,
    pub rows: usize,
    pub gx0: f32,
    pub gz0: f32,
    pub cells: Vec<Cell>,
    pub entrance: usize,
    /// (maze cell, arena cell) crossed by the fog gate.
    pub fog_edge: Option<(usize, usize)>,
}

impl DungeonPlan {
    pub fn idx(&self, c: usize, r: usize) -> usize {
        r * self.cols + c
    }
    pub fn cell_rect(&self, i: usize) -> (f32, f32, f32, f32) {
        let cl = &self.cells[i];
        let s = self.spec.cell;
        let x0 = self.gx0 + cl.c as f32 * s;
        let z0 = self.gz0 + cl.r as f32 * s;
        (x0, x0 + s, z0, z0 + s)
    }
    pub fn arena_center(&self) -> Option<Vec3> {
        let a: Vec<&Cell> = self.cells.iter().filter(|c| c.arena).collect();
        if a.is_empty() {
            return None;
        }
        let sum = a.iter().fold(Vec3::ZERO, |s, c| s + c.center);
        Some(sum / a.len() as f32)
    }
    /// Entrance doorway point just outside the dungeon.
    pub fn outside_entrance(&self) -> Vec3 {
        let e = &self.cells[self.entrance];
        if self.spec.depth < 0.0 {
            return e.center;
        }
        let s = self.spec.cell * 0.5 + 2.5;
        let off = match self.spec.entrance {
            Side::North => Vec3::new(0.0, 0.0, -s),
            Side::South => Vec3::new(0.0, 0.0, s),
            Side::West => Vec3::new(-s, 0.0, 0.0),
            Side::East => Vec3::new(s, 0.0, 0.0),
        };
        e.center + off
    }
    /// Doorway midpoint between linked cells `a` and `b`.
    pub fn door_between(&self, a: usize, b: usize) -> Vec3 {
        (self.cells[a].center + self.cells[b].center) * 0.5
    }
}

/// Lays out the dungeon grid: spanning tree from the entrance, a few extra loops, and a
/// 2x2 arena on the far side when there is a boss.
pub fn plan_dungeon(spec: &DungeonSpec) -> DungeonPlan {
    let full = Pad::named(spec.site);
    let (w, d) = (full.x1 - full.x0, full.z1 - full.z0);
    let pad = Pad {
        x0: full.x0 + w * spec.sub[0],
        x1: full.x0 + w * spec.sub[2],
        z0: full.z0 + d * spec.sub[1],
        z1: full.z0 + d * spec.sub[3],
        y: full.y + spec.depth,
    };
    let s = spec.cell;
    let cols = (((pad.x1 - pad.x0) - 2.0) / s).floor().max(2.0) as usize;
    let rows = (((pad.z1 - pad.z0) - 2.0) / s).floor().max(2.0) as usize;
    let gx0 = pad.cx() - cols as f32 * s * 0.5;
    let gz0 = pad.cz() - rows as f32 * s * 0.5;
    let mut cells = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            cells.push(Cell {
                c,
                r,
                center: Vec3::new(gx0 + (c as f32 + 0.5) * s, pad.y, gz0 + (r as f32 + 0.5) * s),
                arena: false,
                depth: usize::MAX,
                links: Vec::new(),
            });
        }
    }
    let idx = |c: usize, r: usize| r * cols + c;
    let entrance = match spec.entrance {
        Side::North => idx(cols / 2, 0),
        Side::South => idx(cols / 2, rows - 1),
        Side::West => idx(0, rows / 2),
        Side::East => idx(cols - 1, rows / 2),
    };
    // Arena: 2x2 block on the opposite side.
    let mut arena_cells = Vec::new();
    if spec.boss.is_some() && cols >= 2 && rows >= 3 || spec.boss.is_some() && cols >= 3 && rows >= 2 {
        let (ac, ar) = match spec.entrance {
            Side::North => (cols / 2 - usize::from(cols / 2 > 0 && cols % 2 == 0).min(1), rows - 2),
            Side::South => (cols / 2 - usize::from(cols % 2 == 0), 0),
            Side::West => (cols - 2, rows / 2 - usize::from(rows % 2 == 0)),
            Side::East => (0, rows / 2 - usize::from(rows % 2 == 0)),
        };
        let ac = ac.min(cols - 2);
        let ar = ar.min(rows - 2);
        for (dc, dr) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            arena_cells.push(idx(ac + dc, ar + dr));
        }
    }
    for &a in &arena_cells {
        cells[a].arena = true;
    }
    // Arena cells are one open room.
    for &a in &arena_cells {
        for &bb in &arena_cells {
            let (ca, cb) = (&cells[a], &cells[bb]);
            if a != bb && ca.c.abs_diff(cb.c) + ca.r.abs_diff(cb.r) == 1 && !cells[a].links.contains(&bb) {
                cells[a].links.push(bb);
            }
        }
    }
    // Randomised DFS spanning tree over the non-arena cells.
    let mut rng = Rng::new(spec.name);
    let neighbors = |i: usize| -> Vec<usize> {
        let (c, r) = (i % cols, i / cols);
        let mut v = Vec::new();
        if c > 0 {
            v.push(i - 1);
        }
        if c + 1 < cols {
            v.push(i + 1);
        }
        if r > 0 {
            v.push(i - cols);
        }
        if r + 1 < rows {
            v.push(i + cols);
        }
        v
    };
    let mut visited = vec![false; cells.len()];
    let mut stack = vec![entrance];
    visited[entrance] = true;
    cells[entrance].depth = 0;
    while let Some(&cur) = stack.last() {
        let opts: Vec<usize> = neighbors(cur).into_iter().filter(|&n| !visited[n] && !cells[n].arena).collect();
        if opts.is_empty() {
            stack.pop();
            continue;
        }
        let n = opts[rng.range(opts.len())];
        visited[n] = true;
        cells[n].depth = cells[cur].depth + 1;
        cells[cur].links.push(n);
        cells[n].links.push(cur);
        stack.push(n);
    }
    // Extra loops (1 in 5 remaining internal edges).
    for i in 0..cells.len() {
        if cells[i].arena || !visited[i] {
            continue;
        }
        for n in neighbors(i) {
            if n > i && !cells[n].arena && visited[n] && !cells[i].links.contains(&n) && rng.range(5) == 0 {
                cells[i].links.push(n);
                cells[n].links.push(i);
            }
        }
    }
    // Fog gate: deepest maze cell adjacent to the arena.
    let mut fog_edge = None;
    if !arena_cells.is_empty() {
        let mut best: Option<(usize, usize, usize)> = None;
        for &a in &arena_cells {
            for n in neighbors(a) {
                if !cells[n].arena && visited[n] {
                    let d = cells[n].depth;
                    if best.map_or(true, |(bd, _, _)| d > bd) {
                        best = Some((d, n, a));
                    }
                }
            }
        }
        if let Some((d, n, a)) = best {
            cells[n].links.push(a);
            cells[a].links.push(n);
            for &ac in &arena_cells {
                cells[ac].depth = d + 1;
            }
            fog_edge = Some((n, a));
        }
    }
    DungeonPlan { spec: *spec, pad, cols, rows, gx0, gz0, cells, entrance, fog_edge }
}

/// What a built dungeon exposes to the region builder.
#[derive(Debug, Clone, Copy)]
pub struct DungeonOut {
    pub tomb: Option<usize>,
    pub entrance_outside: Vec3,
}

fn place_prop(b: &mut WorldBuilder, kind: u8, pos: Vec3, theme: &Theme, yaw: f32) {
    match kind {
        0 => b.add_pillar_collided(pos, 0.6, 5.0, theme.wall.scale(1.1)),
        1 => b.add_brazier_collided(pos, true, theme.light, 12.0, 1.4),
        2 => b.add_bookshelf_collided(pos, 2.0, 3.0, 0.6),
        3 => b.add_sarcophagus_collided(pos, yaw, theme.wall.scale(1.15)),
        4 => b.add_statue_collided(pos, yaw, 0.9, theme.wall.scale(1.25)),
        5 => b.push_mesh(build_rubble_pile(1.0, theme.wall), Mat4::from_translation(pos), MASK_STATIC),
        6 => b.add_prop_cyl_collided("DungeonBarrel", build_oak_barrel(1.0), pos, 0.0, 0.4, 1.0),
        7 => b.add_prop_box_collided("DungeonCrate", build_wooden_crate(1.0), pos, yaw, 0.5, 1.0, 0.5),
        8 => b.add_prop_cyl_collided("IceCrystal", crate::engine::mesh::build_ice_crystal_cluster(3.0, 0.9), pos, 0.0, 0.9, 3.0),
        9 => b.add_prop_cyl_collided("ObsidianSpire", crate::engine::mesh::build_obsidian_spire(4.0, 0.9), pos, 0.0, 0.9, 4.0),
        10 => b.add_dead_tree_collided(pos, 4.5, yaw),
        11 => b.add_gravestone_collided(pos, yaw, 1.0),
        12 => b.add_prop_cyl_collided("Candelabra", build_candelabra(), pos, yaw, 0.35, 1.9),
        13 => b.add_prop_cyl_collided("BonePile", build_bone_pile(1.0), pos, yaw, 0.55, 0.5),
        14 => b.add_prop_box_collided("GibbetCage", shifted(build_gibbet_cage(), Vec3::new(0.0, 0.0, -0.52)), pos, yaw, 0.45, 3.2, 0.95),
        15 => b.add_prop_box_collided("WeaponRack", build_weapon_rack(), pos, yaw, 0.85, 1.9, 0.3),
        16 => b.add_prop_box_collided("Coffin", build_coffin(pos.x.abs() as u32 % 2 == 0), pos, yaw + FRAC_PI_2, 0.42, 0.95, 1.0),
        17 => b.add_prop_box_collided("AlchemyBench", build_alchemy_table(), pos, yaw, 0.9, 1.3, 0.45),
        18 => b.add_prop_box_collided("IronMaiden", build_iron_maiden(), pos, yaw, 0.55, 2.4, 0.5),
        19 => b.add_prop_box_collided("TortureRack", build_torture_rack(), pos, yaw + FRAC_PI_2, 0.55, 1.2, 1.1),
        20 => {
            b.add_prop_cyl_collided("Cauldron", build_cauldron(theme.light), pos, yaw, 0.55, 1.0);
            b.static_lights.push(PointLight::new(pos + Vec3::Y * 1.4, theme.light, 5.0, 0.6));
        }
        21 => b.add_prop_cyl_collided("Lectern", build_lectern(), pos, yaw, 0.38, 1.3),
        22 => b.add_prop_cyl_collided("Urns", build_urn_cluster(pos.z.abs() as u32), pos, yaw, 0.62, 0.8),
        23 => b.add_prop_cyl_collided("BannerStand", build_banner_stand(banner_cloth(theme), Rgb::GOLD), pos, yaw, 0.32, 3.1),
        24 => b.add_prop_cyl_collided("GoldHeap", build_gold_heap(), pos, yaw, 0.65, 0.6),
        WALL_BOOKSHELF => b.add_prop_box_collided("WallBookshelf", crate::engine::mesh::build_arcane_bookshelf(2.0, 3.0, 0.6), pos, yaw, 1.0, 3.0, 0.3),
        _ => b.add_prop_box_collided("RoomAltar", build_stone_altar(banner_cloth(theme)), pos, yaw, 1.25, 1.1, 0.6),
    }
}

/// Bookshelf turned to stand against a wall (prop kind).
const WALL_BOOKSHELF: u8 = 26;

/// Footprint radius of a prop kind (as recorded by the collided builders).
fn prop_radius(kind: u8) -> f32 {
    match kind {
        12 => 0.35,
        13 => 0.55,
        14 => 0.45,
        15 | 17 | 22 | 24 => 0.65,
        16 | 19 => 0.45,
        18 => 0.5,
        20 => 0.55,
        21 => 0.38,
        23 => 0.32,
        WALL_BOOKSHELF => 0.6,
        _ => 0.8,
    }
}

/// Places the deferred room furniture, skipping any piece that would overlap a prop or
/// stand inside a wall.
pub(crate) fn flush_room_furniture(b: &mut WorldBuilder) {
    for (kind, pos, yaw, theme) in std::mem::take(&mut b.pending_furniture) {
        let r = prop_radius(kind);
        let blocked = b.prop_footprints.iter().any(|&(_, p, pr)| {
            (p.y - pos.y).abs() <= 2.0 && Vec3::new(p.x - pos.x, 0.0, p.z - pos.z).length() < (pr + r) * 0.75
        }) || b.walls.iter().any(|w| {
            !w.blocks_camera_only
                && pos.x + r * 0.6 > w.min.x
                && pos.x - r * 0.6 < w.max.x
                && pos.z + r * 0.6 > w.min.z
                && pos.z - r * 0.6 < w.max.z
                && pos.y + 1.0 > w.min.y
                && pos.y + 0.2 < w.max.y
        });
        if !blocked {
            place_prop(b, kind, pos, &theme, yaw);
        }
    }
}

/// Mesh translated in its own frame.
fn shifted(mut tris: Vec<crate::engine::renderer3d::Triangle3D>, off: Vec3) -> Vec<crate::engine::renderer3d::Triangle3D> {
    for t in &mut tris {
        for v in &mut t.v {
            *v += off;
        }
    }
    tris
}

/// Heraldic cloth colour of a dungeon theme (a deep shade of its light).
fn banner_cloth(theme: &Theme) -> Rgb {
    let l = theme.light;
    Rgb::new((l.r as f32 * 0.55) as u8, (l.g as f32 * 0.32) as u8, (l.b as f32 * 0.38) as u8)
}

/// Builds a planned dungeon: floors, walls with doorways, fog gate, ceiling, props,
/// lights, traps, loot, tomb and the arena lift.
pub fn build_dungeon(b: &mut WorldBuilder, ctx: &mut Ctx, plan: &DungeonPlan) -> DungeonOut {
    let spec = &plan.spec;
    let th = spec.theme;
    let s = spec.cell;
    let y = plan.pad.y;
    let h = spec.height;
    let t = 0.8;
    let door_w = 3.2;
    let door_h = 3.6f32.min(h - 0.5);
    let zone = ZoneId::OwDungeon;
    let mut rng = Rng::new(spec.name);
    let gx1 = plan.gx0 + plan.cols as f32 * s;
    let gz1 = plan.gz0 + plan.rows as f32 * s;

    b.locations.push(Location {
        name: spec.name,
        min: Vec3::new(plan.gx0, y - 4.0, plan.gz0),
        max: Vec3::new(gx1, y + h + 2.0, gz1),
        levels: spec.levels,
    });

    // Floors.
    for (i, cl) in plan.cells.iter().enumerate() {
        let (x0, x1, z0, z1) = plan.cell_rect(i);
        let z = if cl.arena { ZoneId::BossArena } else { zone };
        let col = if cl.arena { th.floor.scale(1.12) } else { th.floor };
        b.add_floor_flat(x0, x1, z0, z1, y, z, col, th.floor_mat, None, None, MASK_STATIC);
    }

    // Internal edges.
    let fog = plan.fog_edge;
    let slot = spec.boss.map(|bs| bs.slot);
    for i in 0..plan.cells.len() {
        let (c, r) = (plan.cells[i].c, plan.cells[i].r);
        // East edge.
        if c + 1 < plan.cols {
            let n = plan.idx(c + 1, r);
            let x = plan.gx0 + (c + 1) as f32 * s;
            let (_, _, z0, z1) = plan.cell_rect(i);
            let both_arena = plan.cells[i].arena && plan.cells[n].arena;
            if both_arena {
                // Open arena: no wall.
            } else if plan.cells[i].links.contains(&n) {
                let fog_here = fog == Some((i, n)) || fog == Some((n, i));
                let zm = (z0 + z1) * 0.5;
                b.add_doorway_wall_x(
                    x,
                    z0,
                    z1,
                    zm - door_w * 0.5,
                    zm + door_w * 0.5,
                    y,
                    h,
                    door_h,
                    t,
                    th.wall,
                    th.wall_mat,
                    None,
                    if fog_here { slot } else { None },
                    None,
                );
            } else {
                wall(b, x - t * 0.5, x + t * 0.5, y, y + h, z0, z1, th.wall, th.wall_mat);
            }
        }
        // South edge.
        if r + 1 < plan.rows {
            let n = plan.idx(c, r + 1);
            let z = plan.gz0 + (r + 1) as f32 * s;
            let (x0, x1, _, _) = plan.cell_rect(i);
            let both_arena = plan.cells[i].arena && plan.cells[n].arena;
            if both_arena {
            } else if plan.cells[i].links.contains(&n) {
                let fog_here = fog == Some((i, n)) || fog == Some((n, i));
                let xm = (x0 + x1) * 0.5;
                b.add_doorway_wall_z(
                    z,
                    x0,
                    x1,
                    xm - door_w * 0.5,
                    xm + door_w * 0.5,
                    y,
                    h,
                    door_h,
                    t,
                    th.wall,
                    th.wall_mat,
                    None,
                    if fog_here { slot } else { None },
                    None,
                );
            } else {
                wall(b, x0, x1, y, y + h, z - t * 0.5, z + t * 0.5, th.wall, th.wall_mat);
            }
        }
    }
    // Outer walls (entrance doorway on the entrance side).
    let e = &plan.cells[plan.entrance];
    let ew = 4.0;
    let underground = spec.depth < 0.0;
    let door_side = if underground { None } else { Some(spec.entrance) };
    match door_side {
        Some(Side::North) => b.add_doorway_wall_z(plan.gz0, plan.gx0 - t, gx1 + t, e.center.x - ew * 0.5, e.center.x + ew * 0.5, y, h, door_h, t, th.wall, th.wall_mat, None, None, None),
        _ => wall(b, plan.gx0 - t, gx1 + t, y, y + h, plan.gz0 - t * 0.5, plan.gz0 + t * 0.5, th.wall, th.wall_mat),
    }
    match door_side {
        Some(Side::South) => b.add_doorway_wall_z(gz1, plan.gx0 - t, gx1 + t, e.center.x - ew * 0.5, e.center.x + ew * 0.5, y, h, door_h, t, th.wall, th.wall_mat, None, None, None),
        _ => wall(b, plan.gx0 - t, gx1 + t, y, y + h, gz1 - t * 0.5, gz1 + t * 0.5, th.wall, th.wall_mat),
    }
    match door_side {
        Some(Side::West) => b.add_doorway_wall_x(plan.gx0, plan.gz0, gz1, e.center.z - ew * 0.5, e.center.z + ew * 0.5, y, h, door_h, t, th.wall, th.wall_mat, None, None, None),
        _ => wall(b, plan.gx0 - t * 0.5, plan.gx0 + t * 0.5, y, y + h, plan.gz0, gz1, th.wall, th.wall_mat),
    }
    match door_side {
        Some(Side::East) => b.add_doorway_wall_x(gx1, plan.gz0, gz1, e.center.z - ew * 0.5, e.center.z + ew * 0.5, y, h, door_h, t, th.wall, th.wall_mat, None, None, None),
        _ => wall(b, gx1 - t * 0.5, gx1 + t * 0.5, y, y + h, plan.gz0, gz1, th.wall, th.wall_mat),
    }
    // Ceiling (the arena may be open to the sky) and battlements on the roof edge.
    let open_arena = spec.boss.is_some_and(|bs| bs.open_air);
    for (i, cl) in plan.cells.iter().enumerate() {
        if cl.arena && open_arena {
            continue;
        }
        let (x0, x1, z0, z1) = plan.cell_rect(i);
        b.add_ceiling_slab(x0, x1, y + h, y + h + 0.8, z0, z1, th.wall.scale(0.8));
    }
    b.push_mesh(
        build_wall_block(gx1 - plan.gx0 + 1.6, 1.2, 0.6, th.wall.scale(0.9), th.wall_mat),
        Mat4::from_translation(Vec3::new((plan.gx0 + gx1) * 0.5, y + h + 0.8, plan.gz0 - 0.5)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_wall_block(gx1 - plan.gx0 + 1.6, 1.2, 0.6, th.wall.scale(0.9), th.wall_mat),
        Mat4::from_translation(Vec3::new((plan.gx0 + gx1) * 0.5, y + h + 0.8, gz1 + 0.5)),
        MASK_STATIC,
    );
    // Architecture: vaults, piers, arched doorways, flagstones and the dungeon's theme.
    crate::game::world_dungeon_arch::architect_dungeon(b, plan);
    // Entrance braziers outside.
    let out = plan.outside_entrance();
    let side = match spec.entrance {
        Side::North | Side::South => Vec3::X * 3.2,
        _ => Vec3::Z * 3.2,
    };
    if !underground {
        b.add_brazier_collided(out + side, true, th.light, 12.0, 1.3);
        b.add_brazier_collided(out - side, true, th.light, 12.0, 1.3);
    }

    // Per-cell dressing.
    let tomb_corner = |cl: &Cell| cl.center + Vec3::new(-s * 0.5 + 2.0, 0.0, -s * 0.5 + 2.3);
    let mut dead_ends: Vec<usize> = Vec::new();
    for (i, cl) in plan.cells.iter().enumerate() {
        let hs = s * 0.5 - 1.6;
        let corners = [
            cl.center + Vec3::new(-hs, 0.0, -hs),
            cl.center + Vec3::new(hs, 0.0, -hs),
            cl.center + Vec3::new(-hs, 0.0, hs),
            cl.center + Vec3::new(hs, 0.0, hs),
        ];
        for (k, &p) in corners.iter().enumerate() {
            if i == plan.entrance && (k == 0 || k == 1) {
                continue; // tomb and lift corners
            }
            if cl.arena && rng.range(2) == 0 {
                continue;
            }
            if rng.range(3) == 0 {
                continue;
            }
            let kind = th.props[rng.range(th.props.len())];
            let yaw = if k % 2 == 0 { FRAC_PI_2 } else { -FRAC_PI_2 };
            if kind >= 12 {
                // New furniture waits until the surrounding structures stand.
                b.pending_furniture.push((kind, p, yaw, th));
            } else {
                place_prop(b, kind, p, &th, yaw);
            }
        }
        // Every room is lit (rooms without a light read as black boxes).
        // Dark stone needs more light to read (a black-walled crypt is still a room).
        let lum = 0.299 * th.wall.r as f32 + 0.587 * th.wall.g as f32 + 0.114 * th.wall.b as f32;
        let boost = (170.0 / lum.max(30.0)).powf(1.3).clamp(1.0, 3.0);
        let (lr, li) = if i % 2 == 0 || cl.arena { (s * 1.35, 1.45 * boost) } else { (s * 1.15, 1.1 * boost) };
        b.static_lights.push(PointLight::new(cl.center + Vec3::new(0.0, (h - 1.5).min(4.6), 0.0), th.light, lr, li));
        if !cl.arena && i != plan.entrance && cl.links.len() == 1 {
            dead_ends.push(i);
        }
    }
    // Traps in mid-depth corridors.
    let mut trap_cells: Vec<usize> = (0..plan.cells.len())
        .filter(|&i| !plan.cells[i].arena && i != plan.entrance && plan.cells[i].links.len() >= 2)
        .collect();
    trap_cells.sort_by_key(|&i| plan.cells[i].depth);
    let trapped: Vec<usize> = (0..spec.traps.len())
        .filter_map(|k| trap_cells.get(trap_cells.len() * (k + 1) / (spec.traps.len() + 1)).copied())
        .collect();
    decorate_dungeon(b, plan, &dead_ends, &trapped, open_arena);
    for (k, &kind) in spec.traps.iter().enumerate() {
        if let Some(&i) = trap_cells.get(trap_cells.len() * (k + 1) / (spec.traps.len() + 1)) {
            ctx.trap(kind, zone, plan.cells[i].center + Vec3::new(0.0, 0.0, 0.0), 14.0 + spec.levels.0 as f32 * 1.2);
        }
    }
    // Loot in dead ends (then deepest cells).
    let mut loot_cells = dead_ends.clone();
    let mut by_depth: Vec<usize> = (0..plan.cells.len()).filter(|&i| !plan.cells[i].arena && i != plan.entrance).collect();
    by_depth.sort_by_key(|&i| std::cmp::Reverse(plan.cells[i].depth));
    loot_cells.extend(by_depth.into_iter().filter(|i| !dead_ends.contains(i)));
    for (k, reward) in spec.loot.iter().enumerate() {
        if let Some(&i) = loot_cells.get(k) {
            ctx.pickup(b, spec.name, zone, plan.cells[i].center + Vec3::new(1.6, 0.0, 1.6), reward.clone());
        }
    }
    // Tomb in the entrance cell.
    let tomb = spec.tomb.map(|name| {
        let p = tomb_corner(e);
        ctx.tomb(b, name, zone, p, p + Vec3::new(0.0, 0.0, 2.9), 0.0)
    });
    // Arena: fog gate point + lift back to the entrance.
    if let (Some(bs), Some((maze, arena))) = (spec.boss, plan.fog_edge) {
        let door = plan.door_between(maze, arena);
        let dir = (plan.cells[arena].center - plan.cells[maze].center).normalize();
        ctx.fog_gates.push(FogGatePoint {
            boss_idx: bs.slot,
            name: spec.name,
            outside_zone: zone,
            arena_zone: ZoneId::BossArena,
            pos: door - dir * 1.6,
            enter_pos: door + dir * 3.0,
        });
        let ac = plan.arena_center().unwrap();
        b.locations.push(Location {
            name: bs.title,
            min: Vec3::new(ac.x - s, y - 2.0, ac.z - s),
            max: Vec3::new(ac.x + s, y + h + 2.0, ac.z + s),
            levels: (bs.level, bs.level + 2),
        });
        let far = ac + (ac - e.center).normalize() * (s * 0.7);
        let near = e.center + Vec3::new(s * 0.5 - 2.0, 0.0, -s * 0.5 + 2.0);
        ctx.lift(b, spec.name, "The arena lift rattles down to the entrance!", (far, ZoneId::BossArena), (near, zone));
    }
    DungeonOut { tomb, entrance_outside: out }
}

/// Sides of a dungeon cell: `(unit normal into the neighbour, neighbour index)`.
fn cell_sides(plan: &DungeonPlan, i: usize) -> [(Vec3, Option<usize>); 4] {
    let (c, r) = (plan.cells[i].c, plan.cells[i].r);
    [
        (Vec3::new(0.0, 0.0, -1.0), (r > 0).then(|| plan.idx(c, r - 1))),
        (Vec3::new(0.0, 0.0, 1.0), (r + 1 < plan.rows).then(|| plan.idx(c, r + 1))),
        (Vec3::new(-1.0, 0.0, 0.0), (c > 0).then(|| plan.idx(c - 1, r))),
        (Vec3::new(1.0, 0.0, 0.0), (c + 1 < plan.cols).then(|| plan.idx(c + 1, r))),
    ]
}

/// Yaw turning local `+z` toward `dir` (horizontal).
fn yaw_to(dir: Vec3) -> f32 {
    dir.x.atan2(dir.z)
}

/// The cell holding the dungeon's treasure chest and the wall the chest stands against:
/// the deepest dead end, the wall facing its doorway.
pub fn chest_spot(plan: &DungeonPlan) -> Option<(usize, Vec3)> {
    let dead: Vec<usize> = (0..plan.cells.len())
        .filter(|&i| !plan.cells[i].arena && i != plan.entrance && plan.cells[i].links.len() == 1)
        .collect();
    let cell = dead
        .iter()
        .copied()
        .max_by_key(|&i| plan.cells[i].depth)
        .or_else(|| {
            (0..plan.cells.len())
                .filter(|&i| !plan.cells[i].arena && i != plan.entrance)
                .max_by_key(|&i| plan.cells[i].depth)
        })?;
    let sides = cell_sides(plan, cell);
    let open = |n: Option<usize>| n.is_some_and(|n| plan.cells[cell].links.contains(&n));
    // Opposite the (first) doorway, else any solid wall.
    let door = sides.iter().find(|(_, n)| open(*n)).map(|(d, _)| *d);
    let dir = door
        .map(|d| -d)
        .filter(|d| sides.iter().any(|(sd, n)| sd.dot(*d) > 0.9 && !open(*n)))
        .or_else(|| sides.iter().find(|(_, n)| !open(*n)).map(|(d, _)| *d))?;
    Some((cell, dir))
}

/// Gives a dungeon its life: tapestries and sconces on the walls, rugs, hanging chains,
/// a chandelier over a roofed arena, themed dead-end rooms (library, crypt, armory...)
/// and a treasure chest in the deepest room.
fn decorate_dungeon(b: &mut WorldBuilder, plan: &DungeonPlan, dead_ends: &[usize], trapped: &[usize], open_arena: bool) {
    let spec = &plan.spec;
    let th = spec.theme;
    let s = spec.cell;
    let y = plan.pad.y;
    let h = spec.height;
    let mut rng = Rng::new(&format!("{}#decor", spec.name));
    let cloth = banner_cloth(&th);
    let motif = th.light;
    let chest = chest_spot(plan);
    let room_kinds = if th.rooms.is_empty() { &[RoomKind::Storeroom][..] } else { th.rooms };
    let mut room_k = rng.range(room_kinds.len());
    for (i, cl) in plan.cells.iter().enumerate() {
        let sides = cell_sides(plan, i);
        let open = |n: Option<usize>| n.is_some_and(|n| cl.links.contains(&n));
        let is_dead = dead_ends.contains(&i);
        let chest_dir = chest.filter(|&(ci, _)| ci == i).map(|(_, d)| d);
        // Wall pieces on solid walls (the entrance cell keeps its outer walls bare).
        for (dir, n) in sides {
            if open(n) || (i == plan.entrance && n.is_none()) {
                continue;
            }
            let face = cl.center + dir * (s * 0.5 - 0.42);
            let yaw = yaw_to(-dir);
            let roll = rng.f();
            if chest_dir.is_some_and(|d| d.dot(dir) > 0.9) {
                // Above the chest: a tapestry and two sconces.
                let top = y + (h - 0.9).min(4.6);
                b.push_mesh(build_tapestry(2.2, (top - y - 1.6).clamp(1.6, 3.2), cloth, Rgb::GOLD, motif), Mat4::from_translation(Vec3::new(face.x, top, face.z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
                continue;
            }
            if roll < 0.32 && h >= 4.5 {
                let top = y + (h - 0.9).min(4.8);
                let tw = (s * 0.28).clamp(1.4, 2.6);
                b.push_mesh(build_tapestry(tw, (top - y - 1.2).clamp(1.6, 3.6), cloth, Rgb::new(60, 50, 40), motif), Mat4::from_translation(Vec3::new(face.x, top, face.z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
            } else if roll < 0.52 {
                b.push_mesh(build_wall_torch_sconce(Rgb::IRON, th.light), Mat4::from_translation(Vec3::new(face.x, y + 2.2, face.z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
                b.static_lights.push(PointLight::new(Vec3::new(face.x, y + 2.7, face.z) - dir * 0.5, th.light, 6.5, 1.0));
            } else if roll < 0.62 && matches!(th.props.first(), Some(3 | 11 | 5 | 9)) {
                b.push_mesh(build_ossuary_shelf((s * 0.25).clamp(1.2, 2.4)), Mat4::from_translation(Vec3::new(face.x, y + 1.3, face.z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
            }
        }
        if cl.arena {
            continue;
        }
        // Rugs on quiet floors, chains in the corridors.
        if !trapped.contains(&i) && i != plan.entrance && rng.f() < 0.45 {
            let (rw, rd) = (s * 0.42, s * 0.28);
            let yaw = if rng.range(2) == 0 { 0.0 } else { FRAC_PI_2 };
            b.push_mesh(build_rug(rw, rd, cloth.scale(0.9), Rgb::new(150, 120, 70)), Mat4::from_translation(Vec3::new(cl.center.x, y, cl.center.z)) * Mat4::from_rotation_y(yaw), MASK_STATIC);
        } else if cl.links.len() >= 2 && rng.f() < 0.4 {
            let off = Vec3::new(rng.f() - 0.5, 0.0, rng.f() - 0.5) * (s * 0.4);
            b.push_mesh(build_hanging_chains((h - 2.4).max(0.8), 1 + rng.range(3)), Mat4::from_translation(Vec3::new(cl.center.x + off.x, y + h, cl.center.z + off.z)), MASK_STATIC);
        }
        // Dead-end rooms get a purpose.
        if is_dead {
            let kind = if chest_dir.is_some() { RoomKind::Treasury } else { room_kinds[room_k % room_kinds.len()] };
            room_k += 1;
            let furniture = kind.furniture();
            let mut slot = rng.range(furniture.len());
            for (dir, n) in sides {
                if open(n) || chest_dir.is_some_and(|d| d.dot(dir) > 0.9) {
                    continue;
                }
                let mut piece = furniture[slot % furniture.len()];
                slot += 1;
                let pos = cl.center + dir * (s * 0.5 - 1.2);
                let yaw = yaw_to(-dir);
                if piece == 2 {
                    piece = WALL_BOOKSHELF;
                }
                if piece == 12 && h < 3.0 {
                    piece = 22;
                }
                b.pending_furniture.push((piece, pos, yaw, th));
            }
        }
        // The treasure chest.
        if let Some(dir) = chest_dir {
            let pos = cl.center + dir * (s * 0.5 - 1.3);
            let (rarity, reward, bonus) = crate::game::world_treasure::dungeon_chest(spec.name, spec.levels);
            b.extra_chests.push(crate::game::loot::WorldChest {
                id: 0,
                zone: ZoneId::OwDungeon,
                pos: Vec3::new(pos.x, y, pos.z),
                yaw: yaw_to(-dir),
                name: crate::game::world_treasure::dungeon_chest_name(spec.name),
                rarity,
                reward,
                bonus_reward: bonus,
            });
            b.static_lights.push(PointLight::new(Vec3::new(pos.x, y + 1.8, pos.z) - dir * 0.8, Rgb::GOLD, 7.0, 0.9));
        }
    }
    // A chandelier over a roofed arena.
    if !open_arena {
        if let Some(ac) = plan.arena_center() {
            let drop = (h * 0.38).clamp(1.2, 4.0);
            b.push_mesh(build_chandelier(drop, (s * 0.12).clamp(0.8, 1.6)), Mat4::from_translation(Vec3::new(ac.x, y + h, ac.z)), MASK_STATIC);
            b.static_lights.push(PointLight::new(Vec3::new(ac.x, y + h - drop, ac.z), Rgb::new(255, 200, 130), s * 1.2, 1.1));
        }
    }
}

/// Inhabitants of a planned dungeon (boss slot from the spec; dead bosses stay dead).
pub fn dungeon_enemies(plan: &DungeonPlan, defeated_bosses: &[bool], out: &mut Vec<Enemy>) {
    let spec = &plan.spec;
    let zone = ZoneId::OwDungeon;
    let max_depth = plan.cells.iter().filter(|c| !c.arena).map(|c| c.depth).max().unwrap_or(1).max(1);
    let mut rng = Rng::new(spec.name);
    let (lo, hi) = spec.levels;
    for (i, cl) in plan.cells.iter().enumerate() {
        if cl.arena || i == plan.entrance {
            continue;
        }
        let elite_cell = plan.fog_edge.is_some_and(|(m, _)| m == i);
        if !elite_cell && rng.range(10) >= 6 {
            continue;
        }
        let t = cl.depth as f32 / max_depth as f32;
        let level = lo + ((hi - lo) as f32 * t).round() as u32;
        let (arch, lv) = if elite_cell { (spec.elite, hi) } else { (spec.enemies[rng.range(spec.enemies.len())], level) };
        let id = format!("{}_{}{}", spec.site.replace(' ', ""), i, if elite_cell { "_Elite" } else { "" });
        out.push(Enemy::spawn_scaled(&id, arch, zone, cl.center + Vec3::new(-1.0, 0.0, 0.8), lv, false));
    }
    if let (Some(bs), Some(ac)) = (spec.boss, plan.arena_center()) {
        let dead = defeated_bosses.get(bs.slot).copied().unwrap_or(false);
        let id = format!("Boss_{}", spec.site.replace(' ', ""));
        out.push(
            Enemy::spawn_scaled(&id, bs.archetype, ZoneId::BossArena, ac, bs.level, dead)
                .with_boss_slot(bs.slot)
                .with_title(bs.title),
        );
    }
}
