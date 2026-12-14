//! Treasure of the open world: a chest in the deepest room of every dungeon, secret vaults
//! sealed behind illusory walls, and hidden caches by stone cairns in remote corners.
//!
//! Chest ids follow the 64 legacy chests in build order (dungeons, vaults, caches), so the
//! order of these tables is part of the save format: only ever append.

use crate::engine::mesh::build_destroyable_wall;
use crate::engine::props_dungeon::*;
use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{PointLight, MAT_STONE};
use crate::engine::terminal::Rgb;
use crate::game::armors::{ArmorId, CapeId};
use crate::game::items::ItemId;
use crate::game::loot::{LootRarity, LootReward as L, WorldChest};
use crate::game::magic::SpellId;
use crate::game::open_world::OpenWorld;
use crate::game::shields::{CatalystId, ShieldId};
use crate::game::weapons::{SmithingMaterial as M, WeaponId};
use crate::game::world3d::{
    DestroyableWallPoint, Location, ToggleCond, WallAabb, WorldBuilder, FIRST_OW_WALL, MASK_STATIC,
};
use crate::game::world_kit::{self as kit, ow};
use crate::game::world_regions::{zone_at, DUNGEONS};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::PI;

/// A vault sealed by an illusory front wall.
pub struct VaultSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub rarity: LootRarity,
    pub reward: L,
    pub bonus: Option<L>,
    pub hint: &'static str,
}

/// A chest hidden by a stone cairn.
pub struct CacheSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub rarity: LootRarity,
    pub reward: L,
    pub bonus: Option<L>,
}

pub const VAULTS: &[VaultSpec] = &[
    VaultSpec { name: "Briarwood Sealed Vault", u: 215.0, v: 590.0, rarity: LootRarity::Rare, reward: L::Cape(CapeId::CrimsonMantle), bonus: Some(L::Item(ItemId::BloodResin, 3)), hint: "the briar-choked vault door" },
    VaultSpec { name: "Frostbound Reliquary", u: 1660.0, v: 640.0, rarity: LootRarity::Rare, reward: L::Spell(SpellId::LightningSpear), bonus: Some(L::Item(ItemId::RimeResin, 3)), hint: "the frost-cracked reliquary wall" },
    VaultSpec { name: "Fenmother's Crypt", u: 700.0, v: 1290.0, rarity: LootRarity::Rare, reward: L::Armor(ArmorId::BlackIronJuggernaut), bonus: Some(L::SmithingMat(M::LargeIronShard, 3)), hint: "the moss-sealed crypt door" },
    VaultSpec { name: "Cinderbone Ossuary", u: 880.0, v: 1820.0, rarity: LootRarity::UltraRare, reward: L::Shield(ShieldId::ObsidianCalderaGreatshield), bonus: Some(L::Item(ItemId::CinderShard, 4)), hint: "the soot-black ossuary wall" },
    VaultSpec { name: "Skyward Hermitage Vault", u: 1180.0, v: 250.0, rarity: LootRarity::UltraRare, reward: L::Weapon(WeaponId::SunpiercerLongbow), bonus: Some(L::SmithingMat(M::BlackIronChunk, 2)), hint: "the wind-worn hermitage seal" },
    VaultSpec { name: "Bellkeeper's Tomb", u: -380.0, v: 1090.0, rarity: LootRarity::UltraRare, reward: L::Catalyst(CatalystId::EmberAshTalisman), bonus: Some(L::SmithingMat(M::PaleAshSlab, 1)), hint: "the barnacled tomb door" },
];

pub const CACHES: &[CacheSpec] = &[
    CacheSpec { name: "Smuggler's Strongbox", u: 222.0, v: 960.0, rarity: LootRarity::Uncommon, reward: L::Item(ItemId::LumenFlashbang, 3), bonus: Some(L::AshBundle(2500)) },
    CacheSpec { name: "Lost Shepherd's Coffer", u: 1290.0, v: 430.0, rarity: LootRarity::Uncommon, reward: L::SmithingMat(M::IronShard, 6), bonus: Some(L::Item(ItemId::AshenVial, 1)) },
    CacheSpec { name: "Woodcutter's Buried Chest", u: 590.0, v: 560.0, rarity: LootRarity::Uncommon, reward: L::Item(ItemId::ThrowingDagger, 12), bonus: Some(L::AshBundle(1800)) },
    CacheSpec { name: "Lakeside Pilgrim's Coffer", u: 1120.0, v: 1200.0, rarity: LootRarity::Rare, reward: L::Item(ItemId::AshenManaPhial, 2), bonus: Some(L::SmithingMat(M::LargeIronShard, 2)) },
    CacheSpec { name: "Glacier Cairn Cache", u: 1900.0, v: 470.0, rarity: LootRarity::Rare, reward: L::Cape(CapeId::FrostwovenFur), bonus: Some(L::Item(ItemId::RimeResin, 4)) },
    CacheSpec { name: "Wastes Wayfarer's Chest", u: 1450.0, v: 1880.0, rarity: LootRarity::Rare, reward: L::Item(ItemId::CinderResin, 4), bonus: Some(L::SmithingMat(M::BlackIronChunk, 2)) },
    CacheSpec { name: "Watcher's Peak Cache", u: 470.0, v: 260.0, rarity: LootRarity::Rare, reward: L::Item(ItemId::AshenVial, 1), bonus: Some(L::AshBundle(6000)) },
    CacheSpec { name: "Drowned Captain's Strongbox", u: -190.0, v: 1060.0, rarity: LootRarity::Rare, reward: L::Cape(CapeId::TidalWater), bonus: Some(L::AshBundle(5000)) },
];

/// Illusory walls of the open world (one per vault).
pub const SECRET_WALL_COUNT: usize = VAULTS.len();

/// Chests added on top of the legacy ones: one per dungeon, the vaults and the caches.
pub const EXTRA_CHEST_COUNT: usize =
    DUNGEONS.len()
        + VAULTS.len()
        + CACHES.len()
        + crate::game::world_manor::MANOR_CHEST_COUNT
        + crate::game::world_overhaul::OVERHAUL_CHEST_COUNT;

/// Treasure of a dungeon's deepest room, scaled to its level band.
pub fn dungeon_chest(name: &str, levels: (u32, u32)) -> (LootRarity, L, Option<L>) {
    let mut rng = kit::Rng::new(name);
    let lv = levels.1;
    let pick = |rng: &mut kit::Rng, options: &[L]| options[rng.range(options.len())];
    if lv < 14 {
        let r = pick(&mut rng, &[L::SmithingMat(M::IronShard, 5), L::Item(ItemId::PitchFirebomb, 4), L::Item(ItemId::BloodResin, 3)]);
        (LootRarity::Uncommon, r, Some(L::AshBundle(1200 + lv * 120)))
    } else if lv < 24 {
        let r = pick(&mut rng, &[L::SmithingMat(M::LargeIronShard, 3), L::Item(ItemId::AshenManaPhial, 2), L::Item(ItemId::LumenFlashbang, 4), L::Item(ItemId::CinderShard, 3)]);
        (LootRarity::Rare, r, Some(L::AshBundle(2500 + lv * 200)))
    } else if lv < 34 {
        let r = pick(&mut rng, &[L::SmithingMat(M::BlackIronChunk, 2), L::Item(ItemId::AshenVial, 1), L::SmithingMat(M::LargeIronShard, 5)]);
        (LootRarity::Rare, r, Some(L::AshBundle(5000 + lv * 300)))
    } else {
        let r = pick(&mut rng, &[L::SmithingMat(M::PaleAshSlab, 1), L::SmithingMat(M::BlackIronChunk, 4)]);
        (LootRarity::UltraRare, r, Some(L::AshBundle(12_000 + lv * 400)))
    }
}

/// Name of a dungeon's treasure chest.
pub fn dungeon_chest_name(dungeon: &str) -> &'static str {
    const NAMES: &[(&str, &str)] = &[
        ("Ashenvale Cisterns", "Cistern Keeper's Chest"),
        ("Black Ford Fort", "Ford Lord's War Chest"),
        ("Aqueduct Sluices", "Sluicewarden's Chest"),
        ("Frost Citadel", "Rime Treasury Chest"),
        ("Ashcrown Fortress", "Ashcrown Tithe Chest"),
        ("Canopy Hollow", "Rootbound Coffer"),
        ("Greystone Lighthouse", "Lightkeeper's Chest"),
        ("Ghost Ship", "Captain's Sea Chest"),
        ("Oblivion Prison", "Confiscated Goods Chest"),
        ("Root Barrow", "Barrow King's Hoard"),
        ("Rotting Gardens", "Gardener's Strongbox"),
        ("Sunken Cathedral", "Cathedral Reliquary"),
        ("Noirfer Mines", "Foreman's Strongbox"),
        ("Clockwork Belfry", "Bellwright's Coffer"),
        ("Gilded Palace", "Royal Treasury Chest"),
        ("Necropolis of Aurelia", "Crownless Hoard"),
        ("Ash Coliseum", "Champion's Purse Chest"),
        ("Vesper Manor", "Lady Vesper's Jewel Chest"),
        ("High Star Observatory", "Astronomer's Coffer"),
        ("Fang Abyss", "Abyssal Hoard"),
        ("Ember Trench", "Trench Warden's Chest"),
        ("Ashen Underdark", "Starless Treasury"),
        ("Iron Spire", "Forger's Strongbox"),
    ];
    NAMES.iter().find(|(d, _)| *d == dungeon).map_or("Dungeon Treasure Chest", |(_, n)| n)
}

/// Whether local `(u, v)` is above any water, off the building pads and clear of trees.
pub fn dry_free(u: f32, v: f32) -> bool {
    let w = ow();
    let h = w.height_local(u, v);
    if w.water_level_local(u, v).is_some_and(|(lvl, _)| h < lvl + 0.6) {
        return false;
    }
    let p = Vec2::new(u, v);
    if w.sites().iter().any(|s| s.dist(p) < s.margin + 12.0) {
        return false;
    }
    let slope = (w.height_local(u + 3.0, v) - h).abs().max((w.height_local(u, v + 3.0) - h).abs());
    slope < 2.0
}

/// First dry, flat, unobstructed spot spiralling out from `(u, v)` with a `half` m
/// footprint (local coordinates, height).
pub fn find_spot(u: f32, v: f32, half: f32, max_rise: f32) -> (f32, f32, f32) {
    let w = ow();
    for k in 0..48 {
        let a = k as f32 * 2.4;
        let rad = if k == 0 { 0.0 } else { 6.0 + k as f32 * 4.0 };
        let (cu, cv) = (u + a.cos() * rad, v + a.sin() * rad);
        if !dry_free(cu, cv) || w.road_distance(cu, cv) < half + 8.0 {
            continue;
        }
        let h = w.height_local(cu, cv);
        let corners = [(-half, -half), (half, -half), (-half, half), (half, half), (0.0, half), (0.0, -half), (half, 0.0), (-half, 0.0)];
        let ok = corners.iter().all(|&(a, b)| {
            w.water_level_local(cu + a, cv + b).map_or(true, |(lvl, _)| w.height_local(cu + a, cv + b) > lvl + 0.4)
                && (w.height_local(cu + a, cv + b) - h).abs() < max_rise
        });
        if !ok {
            continue;
        }
        let mut cyls = Vec::new();
        let p = OpenWorld::to_world(cu, cv, h);
        w.colliders_near(p.x, p.z, half + 3.0, &mut cyls);
        if cyls.iter().any(|c| c.pushout_circle(p.x, p.y + 0.5, p.z, half + 1.0).is_some()) {
            continue;
        }
        return (cu, cv, h);
    }
    (u, v, w.height_local(u, v))
}

/// Planned vault and cache spots (cached).
pub struct TreasurePlan {
    pub vaults: Vec<Vec3>,
    pub caches: Vec<Vec3>,
}

pub fn treasure_plan() -> &'static TreasurePlan {
    static P: std::sync::OnceLock<TreasurePlan> = std::sync::OnceLock::new();
    P.get_or_init(|| TreasurePlan {
        vaults: VAULTS
            .iter()
            .map(|s| {
                let (u, v, h) = find_spot(s.u, s.v, 5.0, 1.6);
                OpenWorld::to_world(u, v, h)
            })
            .collect(),
        caches: CACHES
            .iter()
            .map(|s| {
                let (u, v, h) = find_spot(s.u, s.v, 2.5, 1.2);
                OpenWorld::to_world(u, v, h)
            })
            .collect(),
    })
}

/// An illusory wall of the open world (indices from [`FIRST_OW_WALL`]).
pub(crate) fn secret_wall(b: &mut WorldBuilder, min: Vec3, max: Vec3, color: Rgb, hint: &'static str) -> usize {
    let idx = FIRST_OW_WALL + b.extra_walls.len();
    let center = (min + max) * 0.5;
    b.push_toggle_mesh(
        build_destroyable_wall((max.x - min.x).max(0.4), (max.y - min.y).max(0.4), (max.z - min.z).max(0.4), color),
        Mat4::from_translation(Vec3::new(center.x, min.y, center.z)),
        ToggleCond::WallIntact(idx),
    );
    b.walls.push(WallAabb {
        min,
        max,
        blocks_while_shortcut_locked: None,
        fog_gate_boss: None,
        blocks_while_wall_intact: Some(idx),
        blocks_while_tavern_room_locked: None,
        blocks_camera_only: false,
    });
    b.extra_walls.push(DestroyableWallPoint { index: idx, zone: zone_at(center), center, radius: 2.8, hint });
    idx
}

fn push_chest(b: &mut WorldBuilder, name: &'static str, pos: Vec3, yaw: f32, rarity: LootRarity, reward: L, bonus: Option<L>) {
    b.extra_chests.push(WorldChest { id: 0, zone: zone_at(pos), pos, yaw, name, rarity, reward, bonus_reward: bonus });
}

/// Builds the secret vaults and the hidden caches (dungeon chests are placed by the
/// dungeon builder).
pub(crate) fn build_treasures(b: &mut WorldBuilder) {
    let plan = treasure_plan();
    for (spec, &c) in VAULTS.iter().zip(&plan.vaults) {
        build_vault(b, spec, c);
    }
    for (spec, &c) in CACHES.iter().zip(&plan.caches) {
        build_cache(b, spec, c);
    }
}

/// A squat stone mausoleum (7 x 7 m) whose front wall is an illusion: strike it to open.
fn build_vault(b: &mut WorldBuilder, spec: &VaultSpec, c: Vec3) {
    let zone = zone_at(c);
    let mut rng = kit::Rng::new(spec.name);
    let stone = Rgb::new(104 + rng.range(20) as u8, 100 + rng.range(14) as u8, 96);
    let moss = Rgb::new(70, 96, 52);
    let (hx, t, h) = (3.5f32, 0.7f32, 4.2f32);
    let low = [(-hx, -hx), (hx, -hx), (-hx, hx), (hx, hx)].iter().map(|&(a, bb)| kit::ground(c.x + a, c.z + bb)).fold(f32::INFINITY, f32::min);
    let high = [(-hx, -hx), (hx, -hx), (-hx, hx), (hx, hx), (0.0, 0.0)].iter().map(|&(a, bb)| kit::ground(c.x + a, c.z + bb)).fold(f32::NEG_INFINITY, f32::max);
    let y = high + 0.12;
    let (x0, x1, z0, z1) = (c.x - hx, c.x + hx, c.z - hx, c.z + hx);
    // Plinth and floor.
    kit::wall(b, x0 - 0.4, x1 + 0.4, low - 1.5, y - 0.02, z0 - 0.4, z1 + 0.4, stone.scale(0.85), MAT_STONE);
    b.add_floor_flat(x0 - 0.4, x1 + 0.4, z0 - 0.4, z1 + 0.4, y, zone, stone.scale(0.9), MAT_STONE, None, None, MASK_STATIC);
    // Back and side walls; the front (+z) is the illusion.
    kit::wall(b, x0, x1, y, y + h, z0, z0 + t, stone, MAT_STONE);
    kit::wall(b, x0, x0 + t, y, y + h, z0, z1, stone, MAT_STONE);
    kit::wall(b, x1 - t, x1, y, y + h, z0, z1, stone, MAT_STONE);
    // Front: two jambs and the false wall between them.
    kit::wall(b, x0, x0 + 1.6, y, y + h, z1 - t, z1, stone, MAT_STONE);
    kit::wall(b, x1 - 1.6, x1, y, y + h, z1 - t, z1, stone, MAT_STONE);
    kit::wall(b, x0 + 1.6, x1 - 1.6, y + 3.2, y + h, z1 - t, z1, stone, MAT_STONE);
    secret_wall(b, Vec3::new(x0 + 1.6, y, z1 - t), Vec3::new(x1 - 1.6, y + 3.2, z1), stone.scale(0.95), spec.hint);
    // Roof: slab, cornice and a pyramidion.
    b.add_ceiling_slab(x0 - 0.3, x1 + 0.3, y + h, y + h + 0.5, z0 - 0.3, z1 + 0.3, stone.scale(0.8));
    b.push_mesh(build_rubble_pile(0.7, stone), Mat4::from_translation(Vec3::new(c.x + hx + 1.2, kit::ground(c.x + hx + 1.2, c.z - 1.0), c.z - 1.0)), MASK_STATIC);
    b.push_mesh(build_mossy_boulder(1.0, 0.7, 0.9, stone, moss), Mat4::from_translation(Vec3::new(c.x - hx - 1.4, kit::ground(c.x - hx - 1.4, c.z + 1.5) - 0.2, c.z + 1.5)), MASK_STATIC);
    b.add_statue_collided(Vec3::new(c.x, y + h + 0.5, c.z), 0.0, 0.7, stone.scale(1.2));
    // Inside: the chest against the back wall, candles, bones, an ossuary shelf.
    let chest_pos = Vec3::new(c.x, y, z0 + t + 1.1);
    push_chest(b, spec.name, chest_pos, 0.0, spec.rarity, spec.reward, spec.bonus);
    b.push_mesh(build_candle_cluster(5), Mat4::from_translation(Vec3::new(x0 + t + 0.5, y, z0 + t + 0.5)), MASK_STATIC);
    b.push_mesh(build_candle_cluster(4), Mat4::from_translation(Vec3::new(x1 - t - 0.5, y, z0 + t + 0.5)), MASK_STATIC);
    b.push_mesh(build_bone_pile(0.7), Mat4::from_translation(Vec3::new(x1 - t - 0.9, y, z1 - t - 1.2)) * Mat4::from_rotation_y(1.2), MASK_STATIC);
    b.push_mesh(build_ossuary_shelf(2.4), Mat4::from_translation(Vec3::new(x0 + t, y + 1.2, c.z)) * Mat4::from_rotation_y(PI * 0.5), MASK_STATIC);
    b.push_mesh(build_rug(3.0, 2.0, Rgb::new(90, 30, 34), Rgb::new(150, 120, 70)), Mat4::from_translation(Vec3::new(c.x, y, c.z + 0.4)), MASK_STATIC);
    b.static_lights.push(PointLight::new(Vec3::new(c.x, y + 2.6, c.z), Rgb::new(255, 200, 130), 7.0, 1.0));
    b.locations.push(Location {
        name: spec.name,
        min: Vec3::new(x0 - 3.0, low - 3.0, z0 - 3.0),
        max: Vec3::new(x1 + 3.0, y + h + 4.0, z1 + 3.0),
        levels: (crate::game::world_roads::level_near(c), crate::game::world_roads::level_near(c) + 2),
    });
}

/// A chest by a stone cairn under a dead tree.
fn build_cache(b: &mut WorldBuilder, spec: &CacheSpec, c: Vec3) {
    let mut rng = kit::Rng::new(spec.name);
    let stone = Rgb::new(120, 116, 108);
    let yaw = rng.f() * PI * 2.0;
    let chest = Vec3::new(c.x, kit::ground(c.x, c.z), c.z);
    push_chest(b, spec.name, chest, yaw, spec.rarity, spec.reward, spec.bonus);
    // Cairn of stacked stones behind the chest.
    let back = Vec3::new(-yaw.sin(), 0.0, -yaw.cos()) * 1.6;
    let cp = chest + back;
    let gy = kit::ground(cp.x, cp.z);
    let mut cairn = Vec::new();
    for (k, r) in [0.55f32, 0.45, 0.36, 0.26, 0.18].iter().enumerate() {
        crate::engine::mesh::push_octahedron(&mut cairn, Vec3::new((k as f32 * 1.7).sin() * 0.06, 0.18 + k as f32 * 0.3, (k as f32 * 2.3).cos() * 0.06), *r, 0.17, stone.scale(0.9 + 0.05 * k as f32), MAT_STONE, 0.0);
    }
    b.add_prop_cyl_collided("Cairn", cairn, Vec3::new(cp.x, gy, cp.z), yaw, 0.5, 1.6);
    let tp = chest - back * 1.6 + Vec3::new(back.z, 0.0, -back.x) * 1.4;
    b.add_dead_tree_collided(Vec3::new(tp.x, kit::ground(tp.x, tp.z) - 0.1, tp.z), 3.8, yaw);
    b.static_lights.push(PointLight::new(chest + Vec3::Y * 1.4, Rgb::GOLD, 4.5, 0.5));
}

/// Plain-text summary of every planned treasure (tests).
#[cfg(test)]
pub fn describe() -> Vec<(String, Vec2)> {
    let p = treasure_plan();
    let mut out = Vec::new();
    for (s, c) in VAULTS.iter().zip(&p.vaults) {
        let (u, v) = OpenWorld::to_local(c.x, c.z);
        out.push((s.name.to_string(), Vec2::new(u, v)));
    }
    for (s, c) in CACHES.iter().zip(&p.caches) {
        let (u, v) = OpenWorld::to_local(c.x, c.z);
        out.push((s.name.to_string(), Vec2::new(u, v)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treasure_spots_are_found_near_their_targets() {
        for (name, p) in describe() {
            println!("TREASURE {name} at ({:.0}, {:.0})", p.x, p.y);
        }
        let p = treasure_plan();
        for (s, c) in VAULTS.iter().zip(&p.vaults) {
            let (u, v) = OpenWorld::to_local(c.x, c.z);
            assert!(Vec2::new(u, v).distance(Vec2::new(s.u, s.v)) < 200.0, "{} drifted", s.name);
            assert!(ow().water_surface_at(c.x, c.z).is_none(), "{} is under water", s.name);
        }
        for (s, c) in CACHES.iter().zip(&p.caches) {
            assert!(ow().water_surface_at(c.x, c.z).is_none(), "{} is under water", s.name);
        }
    }
}
