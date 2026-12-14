//! World overhaul: Elden-Ring-style danger pockets (high-level enclaves next to gentle
//! lands, each guarding a piece of unique gear), smithing ore veins whose ore follows the
//! local danger, standing-stone circles and a wanderer's camp near Ashenvale.
//!
//! Like the rest of the open world, every spot is a pure function of its spec (cached), so
//! the geometry built once and the inhabitants spawned from the save always agree.

use crate::engine::mesh::{
    build_ice_crystal_cluster, build_obsidian_spire, build_pillar, push_box_bounds, push_frustum_prism,
    push_octahedron, push_oriented_box,
};
use crate::engine::props_dungeon::{build_banner_stand, build_bone_pile, build_cauldron, build_gibbet_cage, build_gold_heap};
use crate::engine::props_mesh::{build_campfire, build_charred_ash_tree, build_fern_bush, build_inn_bed, build_market_stall};
use crate::engine::renderer3d::{PointLight, Triangle3D, MAT_CLOTH, MAT_EMISSIVE, MAT_STONE, MAT_WOOD};
use crate::engine::terminal::Rgb;
use crate::game::armors::{ArmorId, CapeId};
use crate::game::enemies::{Enemy, EnemyArchetype as A};
use crate::game::items::ItemId;
use crate::game::loot::{LootRarity, LootReward as L, WorldChest};
use crate::game::open_world::OpenWorld;
use crate::game::weapons::{SmithingMaterial as M, WeaponId};
use crate::game::world3d::{Location, PickupReward, WallAabb, WorldBuilder, MASK_STATIC};
use crate::game::world_kit::{self as kit, ow, Ctx};
use crate::game::world_regions::zone_at;
use crate::game::world_treasure::find_spot;
use glam::{Mat4, Vec3};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Scorched,
    Storm,
    Rot,
    Gallows,
    Pale,
    Royal,
    Camp,
}

impl Theme {
    fn light(self) -> Rgb {
        match self {
            Theme::Scorched => Rgb::new(255, 96, 40),
            Theme::Storm => Rgb::new(130, 180, 255),
            Theme::Rot => Rgb::new(150, 230, 90),
            Theme::Gallows => Rgb::new(255, 170, 90),
            Theme::Pale => Rgb::new(200, 170, 255),
            Theme::Royal => Rgb::new(255, 210, 120),
            Theme::Camp => Rgb::EMBER,
        }
    }
}

/// A walled-off enclave of foes far above the surrounding lands.
pub struct PocketSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub levels: (u32, u32),
    pub theme: Theme,
    pub tint: Rgb,
    pub guardians: &'static [(A, &'static str)],
    pub elite: Option<(A, &'static str)>,
    pub chest: &'static str,
    pub rarity: LootRarity,
    pub reward: L,
    pub bonus: Option<L>,
    /// A second prize on a pedestal at the edge of the pocket.
    pub relic: Option<L>,
}

pub const POCKETS: &[PocketSpec] = &[
    PocketSpec {
        name: "The Pale Grove",
        u: 1180.0,
        v: 560.0,
        levels: (30, 34),
        theme: Theme::Pale,
        tint: Rgb::new(210, 200, 255),
        guardians: &[(A::RootboundWraith, "Pale Revenant"), (A::ShadowStalker, "Grove Stalker"), (A::AbyssalStarborn, "Pale Starborn"), (A::RootboundWraith, "Pale Revenant")],
        elite: Some((A::CathedralCantor, "Saint of the Pale Choir")),
        chest: "Pale Choir Reliquary",
        rarity: LootRarity::UltraRare,
        reward: L::Weapon(WeaponId::GravewardenHalberd),
        bonus: Some(L::SmithingMat(M::BlackIronChunk, 2)),
        relic: Some(L::Cape(CapeId::Stormcloud)),
    },
    PocketSpec {
        name: "Scorched Hollow",
        u: 1430.0,
        v: 1660.0,
        levels: (30, 34),
        theme: Theme::Scorched,
        tint: Rgb::new(255, 140, 90),
        guardians: &[(A::AshHound, "Cinder Stalker"), (A::BlackIronKnight, "Scorched Knight"), (A::AshHound, "Cinder Stalker"), (A::BloodFlagellant, "Pyre Zealot")],
        elite: Some((A::ForgeGolem, "Furnace Titan")),
        chest: "Hollow Warlord's Chest",
        rarity: LootRarity::UltraRare,
        reward: L::Weapon(WeaponId::NightfallKatana),
        bonus: Some(L::SmithingMat(M::PaleAshSlab, 1)),
        relic: Some(L::Weapon(WeaponId::ColossusCleaver)),
    },
    PocketSpec {
        name: "Stormbreak Ridge",
        u: 1820.0,
        v: 600.0,
        levels: (28, 32),
        theme: Theme::Storm,
        tint: Rgb::new(170, 200, 255),
        guardians: &[(A::FrostRevenant, "Storm Revenant"), (A::BoneCrossbowman, "Thunder Archer"), (A::FrostRevenant, "Storm Revenant"), (A::FrostRevenant, "Storm Revenant")],
        elite: Some((A::BlackIronKnight, "Stormbreak Champion")),
        chest: "Stormward Armoury",
        rarity: LootRarity::UltraRare,
        reward: L::Armor(ArmorId::StormwardPlate),
        bonus: Some(L::SmithingMat(M::BlackIronChunk, 2)),
        relic: Some(L::Weapon(WeaponId::StormbreakerAxe)),
    },
    PocketSpec {
        name: "Fenwarden's Sink",
        u: 600.0,
        v: 1530.0,
        levels: (24, 28),
        theme: Theme::Rot,
        tint: Rgb::new(150, 200, 110),
        guardians: &[(A::PlagueAcolyte, "Fen Witchling"), (A::CanopySporeling, "Bog Bloom"), (A::PlagueAcolyte, "Fen Witchling"), (A::CanopySporeling, "Bog Bloom")],
        elite: Some((A::RootboundWraith, "The Fenwarden")),
        chest: "Fenwarden's Hoard",
        rarity: LootRarity::Rare,
        reward: L::Armor(ArmorId::FenwardenScale),
        bonus: Some(L::SmithingMat(M::LargeIronShard, 4)),
        relic: Some(L::Cape(CapeId::VerdantMoss)),
    },
    PocketSpec {
        name: "Gallows Field",
        u: 760.0,
        v: 1700.0,
        levels: (34, 38),
        theme: Theme::Gallows,
        tint: Rgb::new(150, 140, 130),
        guardians: &[(A::HollowHusk, "Hanged Man"), (A::HollowHusk, "Hanged Man"), (A::BloodFlagellant, "Gallows Penitent"), (A::BoneCrossbowman, "Gallows Archer")],
        elite: Some((A::BlackIronKnight, "The Hangman")),
        chest: "Hangman's Strongbox",
        rarity: LootRarity::Rare,
        reward: L::Armor(ArmorId::GallowsKnightArmor),
        bonus: Some(L::AshBundle(9000)),
        relic: None,
    },
    PocketSpec {
        name: "Crownguard Barrow",
        u: 1080.0,
        v: 1390.0,
        levels: (32, 36),
        theme: Theme::Royal,
        tint: Rgb::new(255, 220, 140),
        guardians: &[(A::BlackIronKnight, "Crownguard Knight"), (A::BoneCrossbowman, "Crownguard Archer"), (A::BlackIronKnight, "Crownguard Knight"), (A::ClockworkSentinel, "Gilded Sentinel")],
        elite: Some((A::ClockworkSentinel, "The Crownguard Colossus")),
        chest: "Crownguard Treasury",
        rarity: LootRarity::UltraRare,
        reward: L::Armor(ArmorId::CrownguardGilded),
        bonus: Some(L::SmithingMat(M::PaleAshSlab, 1)),
        relic: Some(L::Cape(CapeId::RoyalErmine)),
    },
    PocketSpec {
        name: "Wanderer's Camp",
        u: 870.0,
        v: 520.0,
        levels: (5, 7),
        theme: Theme::Camp,
        tint: Rgb::new(160, 140, 110),
        guardians: &[],
        elite: None,
        chest: "Wanderer's Bedroll Chest",
        rarity: LootRarity::Uncommon,
        reward: L::Armor(ArmorId::WandererLeather),
        bonus: Some(L::Item(ItemId::ThrowingDagger, 8)),
        relic: None,
    },
];

/// One chest per pocket (appended after the manor's).
pub const OVERHAUL_CHEST_COUNT: usize = POCKETS.len();

/// Smithing ore veins: target spots (local `u, v`).
const ORE_VEINS: &[(f32, f32)] = &[
    (700.0, 600.0),
    (1000.0, 450.0),
    (1300.0, 700.0),
    (1550.0, 800.0),
    (1750.0, 1150.0),
    (1450.0, 1350.0),
    (1150.0, 1600.0),
    (850.0, 1750.0),
    (500.0, 1200.0),
    (380.0, 950.0),
    (650.0, 350.0),
    (1900.0, 800.0),
    (1600.0, 1900.0),
    (300.0, 600.0),
];

/// Standing-stone circles: target spot and offering.
const STONE_CIRCLES: &[(&str, f32, f32, PickupReward)] = &[
    ("Moonstone Circle", 480.0, 1080.0, PickupReward::Item(ItemId::AshenManaPhial, 1)),
    ("Thunder Henge", 1320.0, 950.0, PickupReward::Item(ItemId::LumenFlashbang, 3)),
    ("Skyward Menhirs", 1000.0, 300.0, PickupReward::Item(ItemId::RimeResin, 3)),
    ("Ember Cairns", 1650.0, 1450.0, PickupReward::Item(ItemId::CinderShard, 3)),
];

/// Cached centres (world space, on the ground) of the pockets, veins and circles.
pub struct OverhaulPlan {
    pub pockets: Vec<Vec3>,
    pub veins: Vec<Vec3>,
    pub circles: Vec<Vec3>,
}

pub fn plan() -> &'static OverhaulPlan {
    static P: std::sync::OnceLock<OverhaulPlan> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        let at = |u: f32, v: f32, half: f32, rise: f32| {
            let (u, v, h) = find_spot(u, v, half, rise);
            OpenWorld::to_world(u, v, h)
        };
        OverhaulPlan {
            pockets: POCKETS.iter().map(|p| at(p.u, p.v, if p.theme == Theme::Camp { 5.0 } else { 9.0 }, 2.4)).collect(),
            veins: ORE_VEINS.iter().map(|&(u, v)| at(u, v, 2.0, 1.2)).collect(),
            circles: STONE_CIRCLES.iter().map(|&(_, u, v, _)| at(u, v, 6.0, 1.8)).collect(),
        }
    })
}

/// A spot around `c` (angle `a`, distance `r`) on dry ground and clear of trees: tries a
/// few angles, then falls back to the centre.
fn ring_spot(c: Vec3, a: f32, r: f32, clear: f32) -> Vec3 {
    let w = ow();
    for k in 0..10 {
        let aa = a + k as f32 * 0.55;
        let rr = r * (1.0 - 0.06 * k as f32);
        let (x, z) = (c.x + aa.cos() * rr, c.z + aa.sin() * rr);
        let y = kit::ground(x, z);
        if w.water_surface_at(x, z).is_some_and(|(lv, _)| lv > y - 0.3) || (y - c.y).abs() > 3.0 {
            continue;
        }
        let mut cyls = Vec::new();
        w.colliders_near(x, z, clear + 2.0, &mut cyls);
        if cyls.iter().any(|cy| cy.pushout_circle(x, y + 0.5, z, clear).is_some()) {
            continue;
        }
        return Vec3::new(x, y, z);
    }
    c
}

fn aabb(min: Vec3, max: Vec3) -> WallAabb {
    WallAabb {
        min,
        max,
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: None,
        blocks_while_tavern_room_locked: None,
        blocks_camera_only: false,
    }
}

fn deco(b: &mut WorldBuilder, tris: Vec<Triangle3D>, p: Vec3, yaw: f32) {
    b.push_mesh(tris, Mat4::from_translation(p) * Mat4::from_rotation_y(yaw), MASK_STATIC);
}

/// Deco with a small square collider.
fn post(b: &mut WorldBuilder, tris: Vec<Triangle3D>, p: Vec3, yaw: f32, half: f32, h: f32) {
    deco(b, tris, p, yaw);
    b.walls.push(aabb(p - Vec3::new(half, 0.5, half), p + Vec3::new(half, h, half)));
}

/// Ore vein: a dark boulder shot through with glowing crystals.
pub fn build_ore_vein(glow: Rgb) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(80);
    let rock = Rgb::new(64, 60, 66);
    push_octahedron(&mut o, Vec3::new(0.0, 0.55, 0.0), 1.1, 0.75, rock, MAT_STONE, 0.0);
    push_octahedron(&mut o, Vec3::new(0.6, 0.4, 0.3), 0.7, 0.5, rock.scale(0.9), MAT_STONE, 0.0);
    push_octahedron(&mut o, Vec3::new(-0.5, 0.35, -0.4), 0.6, 0.45, rock.scale(1.1), MAT_STONE, 0.0);
    for k in 0..7 {
        let a = k as f32 * 0.9;
        let base = Vec3::new(a.cos() * 0.55, 0.5 + (k % 3) as f32 * 0.15, a.sin() * 0.5);
        let tip = base + Vec3::new(a.cos() * 0.35, 0.45 + (k % 2) as f32 * 0.2, a.sin() * 0.3);
        push_frustum_prism(&mut o, base, tip, 0.09, 0.01, 5, true, false, glow, MAT_EMISSIVE, 0.9);
    }
    o
}

/// Weathered standing stone with a faint rune.
fn build_menhir(h: f32, seed: u32) -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(30);
    let stone = Rgb::new(110 + (seed % 3) as u8 * 8, 112, 116);
    let lean = (seed % 5) as f32 * 0.05 - 0.1;
    push_oriented_box(&mut o, Vec3::ZERO, Vec3::new(lean, h, 0.0), 0.45, 0.3, stone, MAT_STONE, 0.0);
    push_octahedron(&mut o, Vec3::new(lean * 0.6, h * 0.62, 0.31), 0.09, 0.16, Rgb::new(170, 200, 255), MAT_EMISSIVE, 0.7);
    o
}

/// Gallows frame with a hanging cage.
fn build_gallows() -> Vec<Triangle3D> {
    let mut o = Vec::with_capacity(60);
    let wood = Rgb::new(70, 52, 38);
    push_box_bounds(&mut o, Vec3::new(-1.4, 0.0, -0.12), Vec3::new(-1.16, 4.2, 0.12), wood, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(1.16, 0.0, -0.12), Vec3::new(1.4, 4.2, 0.12), wood, MAT_WOOD, 0.0);
    push_box_bounds(&mut o, Vec3::new(-1.6, 4.2, -0.14), Vec3::new(1.6, 4.45, 0.14), wood, MAT_WOOD, 0.0);
    push_oriented_box(&mut o, Vec3::new(-1.28, 3.3, 0.0), Vec3::new(-0.5, 4.2, 0.0), 0.06, 0.06, wood, MAT_WOOD, 0.0);
    push_oriented_box(&mut o, Vec3::new(0.0, 4.2, 0.0), Vec3::new(0.0, 3.0, 0.0), 0.02, 0.02, Rgb::new(150, 130, 90), MAT_CLOTH, 0.0);
    push_frustum_prism(&mut o, Vec3::new(0.0, 2.6, 0.0), Vec3::new(0.0, 3.0, 0.0), 0.13, 0.13, 8, false, false, Rgb::new(150, 130, 90), MAT_CLOTH, 0.0);
    o
}

/// Builds every pocket, vein and circle. Runs after the manor in `build_regions` (its
/// chests and pickups are appended last).
pub(crate) fn build_overhaul(b: &mut WorldBuilder, ctx: &mut Ctx) {
    let p = plan();
    for (spec, &c) in POCKETS.iter().zip(&p.pockets) {
        build_pocket(b, ctx, spec, c);
    }
    for (k, &c) in p.veins.iter().enumerate() {
        let lv = crate::game::world_roads::level_near(c);
        let (reward, glow) = vein_reward(lv);
        let zone = zone_at(c);
        post(b, build_ore_vein(glow), c, k as f32 * 1.3, 1.0, 1.4);
        b.static_lights.push(PointLight::new(c + Vec3::new(0.0, 1.2, 0.0), glow, 6.0, 0.8));
        let side = ring_spot(c, k as f32 * 2.1, 2.2, 0.6);
        ctx.pickup(b, "Ore Vein", zone, side, PickupReward::Loot(reward));
    }
    for ((name, _, _, reward), &c) in STONE_CIRCLES.iter().zip(&p.circles) {
        let zone = zone_at(c);
        for k in 0..7 {
            let a = k as f32 * PI * 2.0 / 7.0;
            let q = ring_spot(c, a, 6.0, 0.8);
            if q == c {
                continue;
            }
            post(b, build_menhir(2.6 + (k % 3) as f32 * 0.7, k), q, -a, 0.45, 3.4);
        }
        b.add_brazier_collided(c + Vec3::new(1.6, 0.0, 0.0), true, Rgb::new(170, 200, 255), 10.0, 1.2);
        ctx.pickup(b, name, zone, c - Vec3::new(1.4, 0.0, 0.0), reward.clone());
        b.locations.push(Location {
            name,
            min: c - Vec3::new(10.0, 6.0, 10.0),
            max: c + Vec3::new(10.0, 10.0, 10.0),
            levels: (crate::game::world_roads::level_near(c), crate::game::world_roads::level_near(c) + 2),
        });
    }
}

/// Smithing ore of a vein in an area of level `lv`, and its glow.
pub fn vein_reward(lv: u32) -> (L, Rgb) {
    if lv < 12 {
        (L::SmithingMat(M::IronShard, 3), Rgb::new(200, 200, 210))
    } else if lv < 20 {
        (L::SmithingMat(M::LargeIronShard, 2), Rgb::new(120, 200, 255))
    } else if lv < 30 {
        (L::SmithingMat(M::BlackIronChunk, 1), Rgb::new(190, 120, 255))
    } else {
        (L::SmithingMat(M::BlackIronChunk, 2), Rgb::new(255, 150, 90))
    }
}

fn build_pocket(b: &mut WorldBuilder, ctx: &mut Ctx, s: &PocketSpec, c: Vec3) {
    let zone = zone_at(c);
    let mut rng = kit::Rng::new(s.name);
    let glow = s.theme.light();
    // Ring of themed landmarks.
    let ring = if s.theme == Theme::Camp { 0 } else { 9 };
    for k in 0..ring {
        let a = k as f32 * PI * 2.0 / ring as f32 + rng.f() * 0.3;
        let q = ring_spot(c, a, 11.0 + rng.f() * 4.0, 1.2);
        if q == c {
            continue;
        }
        let yaw = rng.f() * PI * 2.0;
        match s.theme {
            Theme::Scorched => {
                if k % 2 == 0 {
                    post(b, build_obsidian_spire(4.0 + rng.f() * 3.0, 0.9), q, yaw, 0.7, 5.0);
                } else {
                    post(b, build_charred_ash_tree(1.0 + rng.f() * 0.4), q, yaw, 0.5, 5.0);
                }
            }
            Theme::Storm => {
                if k % 3 == 0 {
                    post(b, build_pillar(0.5, 3.0 + rng.f() * 2.0, Rgb::new(150, 156, 170)), q, yaw, 0.5, 4.0);
                } else {
                    post(b, build_ice_crystal_cluster(2.5 + rng.f() * 2.0, 1.0), q, yaw, 0.8, 3.5);
                }
            }
            Theme::Rot => {
                if k % 2 == 0 {
                    b.add_dead_tree_collided(q - Vec3::Y * 0.1, 4.0 + rng.f() * 2.0, yaw);
                } else {
                    deco(b, build_fern_bush(1.4, Rgb::new(100, 130, 50)), q, yaw);
                }
            }
            Theme::Gallows => {
                if k % 3 == 0 {
                    post(b, build_gallows(), q, yaw, 0.6, 4.4);
                } else if k % 3 == 1 {
                    deco(b, build_bone_pile(0.9), q, yaw);
                } else {
                    b.add_dead_tree_collided(q - Vec3::Y * 0.1, 4.5, yaw);
                }
            }
            Theme::Pale => {
                if k % 2 == 0 {
                    b.add_dead_tree_collided(q - Vec3::Y * 0.1, 4.5 + rng.f() * 2.0, yaw);
                } else {
                    post(b, build_menhir(3.0, k as u32), q, yaw, 0.45, 3.4);
                }
            }
            Theme::Royal => {
                if k % 3 == 0 {
                    b.add_ruined_archway(q, yaw, 4.0, 5.0, Rgb::new(170, 160, 140));
                } else if k % 3 == 1 {
                    b.add_statue_collided(q, yaw, 1.0, Rgb::new(176, 164, 130));
                } else {
                    deco(b, build_banner_stand(Rgb::new(150, 30, 40), Rgb::GOLD), q, yaw);
                }
            }
            Theme::Camp => {}
        }
    }
    // Centre: the prize and its dressing.
    let chest_pos = Vec3::new(c.x, kit::ground(c.x, c.z), c.z);
    b.extra_chests.push(WorldChest {
        id: 0,
        zone,
        pos: chest_pos,
        yaw: rng.f() * PI * 2.0,
        name: s.chest,
        rarity: s.rarity,
        reward: s.reward,
        bonus_reward: s.bonus,
    });
    match s.theme {
        Theme::Camp => {
            let t = ring_spot(c, 0.4, 4.0, 1.5);
            b.add_prop_box_collided("WandererTent", build_market_stall(Rgb::new(110, 90, 60), Rgb::new(170, 150, 110)), t, 0.4, 1.3, 2.6, 0.9);
            let f = ring_spot(c, 2.4, 3.0, 0.8);
            deco(b, build_campfire(1.0), f, 0.0);
            b.static_lights.push(PointLight::new(f + Vec3::new(0.0, 0.8, 0.0), Rgb::EMBER, 9.0, 1.2));
            let bed = ring_spot(c, 4.2, 2.6, 0.8);
            deco(b, build_inn_bed(Rgb::new(90, 110, 80)), bed, 1.2);
        }
        Theme::Rot => {
            deco(b, build_cauldron(Rgb::new(120, 200, 60)), c + Vec3::new(2.2, 0.0, 0.0), 0.0);
        }
        Theme::Gallows => {
            deco(b, build_gibbet_cage(), c + Vec3::new(0.0, 0.0, -2.6), 0.0);
        }
        Theme::Royal => {
            deco(b, build_gold_heap(), c + Vec3::new(1.8, 0.0, 0.6), 0.0);
        }
        _ => {}
    }
    b.static_lights.push(PointLight::new(c + Vec3::new(0.0, 3.0, 0.0), glow, 16.0, 1.3));
    if let Some(relic) = s.relic {
        let q = ring_spot(c, 3.6, 7.0, 0.8);
        ctx.pickup(b, s.name, zone, q, PickupReward::Loot(relic));
        b.static_lights.push(PointLight::new(q + Vec3::new(0.0, 1.4, 0.0), glow, 5.0, 0.9));
    }
    b.locations.push(Location {
        name: s.name,
        min: c - Vec3::new(18.0, 8.0, 18.0),
        max: c + Vec3::new(18.0, 14.0, 18.0),
        levels: s.levels,
    });
}

/// Guardians of every pocket (levels far above their surroundings).
pub fn overhaul_enemies(out: &mut Vec<Enemy>) {
    let p = plan();
    for (spec, &c) in POCKETS.iter().zip(&p.pockets) {
        let zone = zone_at(c);
        for (k, &(a, name)) in spec.guardians.iter().enumerate() {
            let ang = k as f32 * PI * 2.0 / spec.guardians.len().max(1) as f32 + 0.6;
            let q = ring_spot(c, ang, 6.5, 0.7);
            let lv = spec.levels.0 + (k as u32 % (spec.levels.1 - spec.levels.0 + 1));
            out.push(
                Enemy::spawn_scaled(&format!("Pocket_{}_{k}", spec.name.replace(' ', "")), a, zone, q, lv, false)
                    .with_variant(name, spec.tint, 1.0 + (k % 2) as f32 * 0.08, 1.15),
            );
        }
        if let Some((a, name)) = spec.elite {
            let q = ring_spot(c, 0.0, 3.2, 0.9);
            let mut e = Enemy::spawn_scaled(&format!("Pocket_{}_Elite", spec.name.replace(' ', "")), a, zone, q, spec.levels.1, false)
                .with_variant(name, spec.tint, 1.3, 2.4);
            e.aggro_range *= 1.2;
            out.push(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    #[test]
    fn pockets_veins_and_circles_are_dry_and_clear_of_sites() {
        let w = ow();
        let p = plan();
        let all = p.pockets.iter().chain(&p.veins).chain(&p.circles);
        for c in all {
            assert!(c.is_finite());
            assert!(w.water_surface_at(c.x, c.z).map_or(true, |(lv, _)| lv < c.y - 0.3), "{c:?} is under water");
            let (u, v) = OpenWorld::to_local(c.x, c.z);
            for s in w.sites() {
                assert!(s.dist(Vec2::new(u, v)) > 6.0, "{c:?} sits on {}", s.name);
            }
        }
        for (s, c) in POCKETS.iter().zip(&p.pockets) {
            let (u, v) = OpenWorld::to_local(c.x, c.z);
            println!("POCKET {} at ({u:.0}, {v:.0}) lv {:?}", s.name, s.levels);
            assert!(Vec2::new(u, v).distance(Vec2::new(s.u, s.v)) < 220.0, "{} drifted", s.name);
        }
    }

    #[test]
    fn danger_pockets_outclass_their_surroundings() {
        let p = plan();
        let mut bad = Vec::new();
        for (s, c) in POCKETS.iter().zip(&p.pockets) {
            if s.theme == Theme::Camp {
                continue;
            }
            let around = crate::game::world_roads::level_near(*c);
            if s.levels.0 < around + 6 {
                bad.push(format!("{} (lv {:?}) is not a step above its lands (lv {around})", s.name, s.levels));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        let mut out = Vec::new();
        overhaul_enemies(&mut out);
        assert!(out.len() >= 25);
        assert!(out.iter().all(|e| e.pos.is_finite() && e.level >= 24));
    }

    #[test]
    fn ore_follows_danger() {
        assert!(matches!(vein_reward(5).0, L::SmithingMat(M::IronShard, _)));
        assert!(matches!(vein_reward(25).0, L::SmithingMat(M::BlackIronChunk, 1)));
        assert!(!build_ore_vein(Rgb::GOLD).is_empty());
        assert!(!build_gallows().is_empty() && !build_menhir(3.0, 2).is_empty());
    }
}
