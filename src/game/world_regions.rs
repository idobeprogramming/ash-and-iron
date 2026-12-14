//! Phases D-H of `docs/PLAN_MONDE.md`: every settlement, dungeon, castle and endgame
//! site of the open world beyond Mont Hiemal, with their bosses, taverns and NPCs.
//!
//! Layouts are pure functions of [`crate::game::open_world::SITE_SPECS`], so the world
//! geometry, the enemy spawns and the NPC placements are computed independently and
//! always agree.

use crate::engine::mesh::{build_castle_tower, build_iron_gate, build_obsidian_spire, build_wall_block};
use crate::engine::props_mesh::*;
use crate::engine::renderer3d::{PointLight, MAT_EMISSIVE, MAT_ICE, MAT_METAL, MAT_STONE, MAT_WET_STONE, MAT_WOOD};
use crate::engine::terminal::Rgb;
use crate::game::enemies::{Enemy, EnemyArchetype as A};
use crate::game::items::ItemId;
use crate::game::open_world::LAKE_LEVEL;
use crate::game::weapons::WeaponId;
use crate::game::armors::ArmorId;
use crate::game::world3d::{
    DungeonTrap, FogGatePoint, Location, PickupReward as R, ShortcutPoint, SpikeTombPoint, ToggleCond, TrapKind as T,
    WallAabb, WorldBuilder, WorldPickup, ZoneId, MASK_STATIC,
};
use crate::game::world_kit::{self as kit, ow, BossSpec, Ctx, DungeonPlan, DungeonSpec, Pad, RoomKind as Room, Side, Theme};
use glam::{Mat4, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// First boss slot used by this module (0..=5 legacy, 6 Syrith of the Pass).
pub const FIRST_REGION_BOSS: usize = 7;
/// Boss slots of the two Great Rune holders (they seal the Iron Spire).
pub const HIVERNELLE_SLOT: usize = 10;
pub const ASHCROWN_IGNIS_SLOT: usize = 11;
pub const NECROPOLIS_SLOT: usize = 22;
pub const STARLESS_PRINCE_SLOT: usize = 28;
pub const FIRST_FORGER_SLOT: usize = 29;

// -----------------------------------------------------------------------------
// Themes
// -----------------------------------------------------------------------------

const fn theme(wall: Rgb, floor: Rgb, wall_mat: u8, floor_mat: u8, light: Rgb, props: &'static [u8], rooms: &'static [Room]) -> Theme {
    Theme { wall, floor, wall_mat, floor_mat, light, props, rooms }
}

const TORCH: Rgb = Rgb::new(255, 170, 90);
const TH_CISTERN: Theme = theme(Rgb::new(92, 98, 104), Rgb::new(70, 80, 86), MAT_WET_STONE, MAT_WET_STONE, Rgb::new(140, 190, 255), &[0, 6, 7, 5, 13, 22], &[Room::Storeroom, Room::Crypt]);
const TH_FORT: Theme = theme(Rgb::new(124, 114, 100), Rgb::new(96, 88, 78), MAT_STONE, MAT_STONE, TORCH, &[7, 6, 1, 5, 15, 23, 14], &[Room::Armory, Room::Storeroom, Room::Torture]);
const TH_SLUICE: Theme = theme(Rgb::new(104, 112, 108), Rgb::new(78, 90, 88), MAT_WET_STONE, MAT_WET_STONE, Rgb::new(150, 220, 200), &[0, 5, 7, 22, 13], &[Room::Storeroom, Room::Alchemy]);
const TH_FROST: Theme = theme(Rgb::new(190, 205, 222), Rgb::new(164, 180, 196), MAT_STONE, MAT_ICE, Rgb::new(170, 210, 255), &[8, 4, 0, 1, 16, 23], &[Room::Armory, Room::Crypt, Room::Chapel]);
const TH_ASH: Theme = theme(Rgb::new(56, 46, 44), Rgb::new(64, 42, 36), MAT_STONE, MAT_STONE, Rgb::new(255, 120, 50), &[9, 1, 5, 4, 20, 15], &[Room::Armory, Room::Torture, Room::Alchemy]);
const TH_WOOD: Theme = theme(Rgb::new(92, 74, 52), Rgb::new(72, 60, 40), MAT_WOOD, MAT_WOOD, Rgb::new(180, 236, 140), &[10, 6, 7, 1, 13, 20], &[Room::Alchemy, Room::Storeroom]);
const TH_COAST: Theme = theme(Rgb::new(150, 148, 140), Rgb::new(112, 110, 104), MAT_STONE, MAT_STONE, Rgb::new(255, 220, 150), &[6, 7, 0, 1, 22, 15], &[Room::Storeroom, Room::Armory]);
const TH_SHIP: Theme = theme(Rgb::new(86, 66, 48), Rgb::new(70, 54, 40), MAT_WOOD, MAT_WOOD, Rgb::new(120, 255, 200), &[6, 7, 22, 14], &[Room::Storeroom, Room::Torture]);
const TH_PRISON: Theme = theme(Rgb::new(72, 72, 78), Rgb::new(58, 58, 62), MAT_STONE, MAT_STONE, TORCH, &[5, 0, 1, 14, 18, 19, 13], &[Room::Torture, Room::Storeroom, Room::Armory]);
const TH_BARROW: Theme = theme(Rgb::new(80, 86, 62), Rgb::new(62, 66, 48), MAT_STONE, MAT_STONE, Rgb::new(170, 255, 150), &[11, 3, 10, 13, 16, 12], &[Room::Crypt, Room::Chapel]);
const TH_GARDEN: Theme = theme(Rgb::new(98, 112, 72), Rgb::new(70, 80, 50), MAT_STONE, MAT_STONE, Rgb::new(200, 255, 120), &[10, 11, 4, 1, 22, 20], &[Room::Alchemy, Room::Crypt]);
const TH_CATHEDRAL: Theme = theme(Rgb::new(204, 198, 186), Rgb::new(150, 146, 138), MAT_STONE, MAT_WET_STONE, Rgb::new(255, 236, 200), &[4, 0, 3, 1, 12, 21, 23], &[Room::Chapel, Room::Library, Room::Crypt]);
const TH_MINE: Theme = theme(Rgb::new(72, 62, 54), Rgb::new(56, 48, 42), MAT_STONE, MAT_STONE, TORCH, &[7, 6, 5, 1, 22, 13], &[Room::Storeroom, Room::Armory]);
const TH_CLOCK: Theme = theme(Rgb::new(122, 106, 82), Rgb::new(92, 80, 62), MAT_METAL, MAT_STONE, Rgb::new(255, 210, 130), &[0, 2, 7, 1, 21, 12], &[Room::Library, Room::Storeroom, Room::Alchemy]);
const TH_PALACE: Theme = theme(Rgb::new(214, 194, 146), Rgb::new(170, 150, 110), MAT_STONE, MAT_STONE, Rgb::new(255, 226, 150), &[4, 0, 1, 2, 12, 23, 21], &[Room::Library, Room::Chapel, Room::Armory]);
const TH_NECRO: Theme = theme(Rgb::new(92, 88, 98), Rgb::new(64, 60, 70), MAT_STONE, MAT_STONE, Rgb::new(170, 150, 255), &[3, 11, 4, 1, 16, 13, 12], &[Room::Crypt, Room::Chapel, Room::Torture]);
const TH_COLISEUM: Theme = theme(Rgb::new(172, 152, 122), Rgb::new(150, 128, 96), MAT_STONE, MAT_STONE, TORCH, &[0, 4, 1, 15, 23, 13], &[Room::Armory, Room::Torture]);
const TH_MANOR: Theme = theme(Rgb::new(112, 72, 82), Rgb::new(76, 52, 46), MAT_STONE, MAT_WOOD, Rgb::new(255, 140, 160), &[2, 4, 1, 6, 12, 17, 21], &[Room::Library, Room::Alchemy, Room::Chapel]);
const TH_OBSERV: Theme = theme(Rgb::new(142, 152, 184), Rgb::new(100, 106, 130), MAT_STONE, MAT_STONE, Rgb::new(160, 180, 255), &[2, 0, 1, 17, 21, 12], &[Room::Library, Room::Alchemy]);
const TH_ABYSS: Theme = theme(Rgb::new(62, 60, 72), Rgb::new(46, 44, 54), MAT_STONE, MAT_STONE, Rgb::new(150, 120, 255), &[5, 9, 1, 13, 14], &[Room::Torture, Room::Crypt]);
const TH_UNDER: Theme = theme(Rgb::new(42, 38, 50), Rgb::new(34, 30, 40), MAT_STONE, MAT_STONE, Rgb::new(150, 110, 255), &[9, 3, 5, 1, 13, 16, 18], &[Room::Crypt, Room::Torture, Room::Alchemy]);
const TH_SPIRE: Theme = theme(Rgb::new(84, 84, 92), Rgb::new(66, 64, 70), MAT_METAL, MAT_METAL, Rgb::new(255, 150, 70), &[0, 1, 9, 15, 20], &[Room::Armory, Room::Alchemy]);

// -----------------------------------------------------------------------------
// Dungeons (one boss each, in boss-slot order)
// -----------------------------------------------------------------------------

const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[allow(clippy::too_many_arguments)]
const fn dungeon(
    name: &'static str,
    site: &'static str,
    sub: [f32; 4],
    depth: f32,
    levels: (u32, u32),
    theme: Theme,
    entrance: Side,
    cell: f32,
    height: f32,
    enemies: &'static [A],
    elite: A,
    boss: BossSpec,
    tomb: Option<&'static str>,
    traps: &'static [T],
    loot: &'static [R],
) -> DungeonSpec {
    DungeonSpec { name, site, sub, depth, levels, theme, entrance, cell, height, enemies, elite, boss: Some(boss), tomb, traps, loot }
}

const fn boss(slot: usize, archetype: A, title: &'static str, level: u32, open_air: bool) -> BossSpec {
    BossSpec { slot, archetype, title, level, open_air }
}

/// Every boss dungeon of phases D-H, sorted by boss slot (7..=29).
pub const DUNGEONS: &[DungeonSpec] = &[
    // --- Phase D: Ashenvale valley ---
    dungeon("Ashenvale Cisterns", "Ashenvale Cisterns", FULL, 0.0, (6, 10), TH_CISTERN, Side::West, 12.0, 7.0,
        &[A::HollowHusk, A::AshHound, A::BoneCrossbowman], A::BlackIronKnight,
        boss(7, A::Malakor, "The Cistern Beast", 11, false), Some("Cistern Gate"),
        &[T::DartSlit, T::FloorSpikes], &[R::Item(ItemId::AshenVial, 2), R::Weapon(WeaponId::ParryingMisericorde)]),
    dungeon("Black Ford Fort", "Black Ford Fort", FULL, 0.0, (9, 13), TH_FORT, Side::North, 12.0, 8.0,
        &[A::HollowHusk, A::BoneCrossbowman, A::BloodFlagellant], A::BlackIronKnight,
        boss(8, A::Vaelor, "Lord of the Ford", 14, true), Some("Black Ford Barbican"),
        &[T::TripwireArrowVolley, T::PendulumBlade], &[R::Armor(ArmorId::RustedSentinelMail), R::Item(ItemId::PitchFirebomb, 3)]),
    dungeon("Aqueduct Sluices", "Aqueduct Sluices", FULL, 0.0, (8, 12), TH_SLUICE, Side::North, 10.0, 7.0,
        &[A::HollowHusk, A::PlagueAcolyte, A::AshHound], A::RootboundWraith,
        boss(9, A::Malakor, "Hydra of the Sluices", 13, true), Some("Sluice Keeper's Niche"),
        &[T::CrushingBlock, T::PoisonVent], &[R::Item(ItemId::RimeResin, 3), R::Weapon(WeaponId::HuntersShortbow)]),
    // --- Phase F: the two signature castles (Great Runes) ---
    dungeon("Frost Citadel", "Frost Citadel", FULL, 0.0, (18, 23), TH_FROST, Side::South, 14.0, 10.0,
        &[A::FrostRevenant, A::BlackIronKnight, A::BoneCrossbowman], A::FrostRevenant,
        boss(HIVERNELLE_SLOT, A::Aurelia, "Hivernelle, Queen of Rime", 24, true), Some("Citadel Gatehouse"),
        &[T::FrostGeyser, T::PendulumBlade, T::FrostGeyser], &[R::Armor(ArmorId::FrostfangIceplate), R::Weapon(WeaponId::GlacialIcepick), R::Weapon(WeaponId::FrostpeakLongbow)]),
    dungeon("Ashcrown Fortress", "Ashcrown Fortress", FULL, 0.0, (26, 31), TH_ASH, Side::West, 13.0, 10.0,
        &[A::ForgeGolem, A::BlackIronKnight, A::AshHound], A::ForgeGolem,
        boss(ASHCROWN_IGNIS_SLOT, A::Ignis, "Ignis, Lord of Ashcrown", 32, true), Some("Ashcrown Inner Gate"),
        &[T::LavaJet, T::FlameSweeper, T::LavaJet], &[R::Armor(ArmorId::CalderaObsidianPlate), R::Weapon(WeaponId::ObsidianKris), R::Weapon(WeaponId::VolcanicSiegeArbalest)]),
    // --- Phase G: the rest of the world ---
    dungeon("Canopy Hollow", "World Tree", FULL, 0.0, (11, 15), TH_WOOD, Side::East, 12.0, 9.0,
        &[A::CanopySporeling, A::RootboundWraith, A::AshHound], A::CanopySporeling,
        boss(12, A::Malakor, "Mother of Spores", 16, true), Some("Hollow Root Door"),
        &[T::PoisonVent, T::DropCageTrap], &[R::Weapon(WeaponId::ThornedBloodWhip), R::Item(ItemId::BloodResin, 3)]),
    dungeon("Greystone Lighthouse", "Greystone Lighthouse", FULL, 0.0, (12, 15), TH_COAST, Side::North, 8.0, 7.0,
        &[A::BoneCrossbowman, A::HollowHusk], A::BlackIronKnight,
        boss(13, A::Syrith, "Lantern Warden", 15, true), None,
        &[T::DartSlit], &[R::Item(ItemId::LumenFlashbang, 3)]),
    dungeon("Ghost Ship", "Ghost Ship", FULL, 0.0, (14, 18), TH_SHIP, Side::East, 8.0, 5.0,
        &[A::HollowHusk, A::BloodFlagellant, A::ShadowStalker], A::BlackIronKnight,
        boss(14, A::Vaelor, "The Drowned Captain", 18, true), None,
        &[T::SawbladeTrack], &[R::Weapon(WeaponId::SawCleaver)]),
    dungeon("Oblivion Prison", "Oblivion Prison", FULL, 0.0, (16, 20), TH_PRISON, Side::North, 10.0, 7.0,
        &[A::BloodFlagellant, A::ShadowStalker, A::HollowHusk], A::BlackIronKnight,
        boss(15, A::Ferrum, "The Jailer", 20, false), Some("Prison Warden's Desk"),
        &[T::DropCageTrap, T::FloorSpikes], &[R::Weapon(WeaponId::ThreadedIronCane), R::Item(ItemId::ThrowingDagger, 8)]),
    dungeon("Root Barrow", "Root Barrow", FULL, 0.0, (15, 18), TH_BARROW, Side::North, 10.0, 6.0,
        &[A::RootboundWraith, A::PlagueAcolyte, A::HollowHusk], A::RootboundWraith,
        boss(16, A::Malakor, "The Root King", 18, false), Some("Barrow Mouth"),
        &[T::PoisonVent], &[R::Armor(ArmorId::WeepingCryptRobes)]),
    dungeon("Rotting Gardens", "Rotting Gardens", FULL, 0.0, (16, 20), TH_GARDEN, Side::West, 10.0, 6.0,
        &[A::PlagueAcolyte, A::CanopySporeling, A::RootboundWraith], A::CanopySporeling,
        boss(17, A::Aurelia, "The Gardener", 20, true), None,
        &[T::PoisonVent, T::PoisonVent], &[R::Item(ItemId::BloodResin, 4)]),
    dungeon("Sunken Cathedral", "Sunken Cathedral", FULL, 0.0, (19, 24), TH_CATHEDRAL, Side::North, 12.0, 13.0,
        &[A::CathedralCantor, A::PlagueAcolyte, A::BlackIronKnight], A::CathedralCantor,
        boss(18, A::Vaelor, "Vaelor, the Pale Flame", 25, false), Some("Cathedral Narthex"),
        &[T::PendulumBlade, T::FlameSweeper], &[R::Armor(ArmorId::PaleScholarRobes), R::Weapon(WeaponId::PenitentsScythe)]),
    dungeon("Noirfer Mines", "Noirfer Mines", FULL, 0.0, (19, 23), TH_MINE, Side::West, 10.0, 6.0,
        &[A::ForgeGolem, A::HollowHusk, A::AshHound], A::ForgeGolem,
        boss(19, A::Malakor, "Malakor, Lord of the Deep Shaft", 23, false), Some("Mine Lift Station"),
        &[T::RollingBoulder, T::CrushingBlock], &[R::Weapon(WeaponId::SepulcherBreaker), R::Item(ItemId::CinderShard, 4)]),
    dungeon("Clockwork Belfry", "Clockwork Belfry", FULL, 0.0, (22, 26), TH_CLOCK, Side::North, 10.0, 9.0,
        &[A::ClockworkSentinel, A::BoneCrossbowman], A::ClockworkSentinel,
        boss(20, A::Ferrum, "Ferrum, the Bell Keeper", 27, true), Some("Belfry Gear Room"),
        &[T::SawbladeTrack, T::PendulumBlade], &[R::Weapon(WeaponId::RepeatingCrossbow)]),
    dungeon("Gilded Palace", "Aurelia", [0.18, 0.0, 0.82, 0.48], 0.0, (28, 33), TH_PALACE, Side::South, 13.0, 12.0,
        &[A::CathedralCantor, A::BlackIronKnight, A::ClockworkSentinel], A::BlackIronKnight,
        boss(21, A::Aurelia, "Aurelia, the Gilded Queen", 35, false), Some("Palace Antechamber"),
        &[T::FlameSweeper, T::DartSlit], &[R::Armor(ArmorId::SepulcherLordRegalia), R::Weapon(WeaponId::BurialScythe)]),
    dungeon("Necropolis of Aurelia", "Aurelia", [0.0, 0.56, 0.44, 1.0], 0.0, (28, 33), TH_NECRO, Side::North, 12.0, 8.0,
        &[A::HollowHusk, A::PlagueAcolyte, A::ShadowStalker, A::BoneCrossbowman], A::BlackIronKnight,
        boss(NECROPOLIS_SLOT, A::Ferrum, "The Crownless King", 34, false), Some("Necropolis Gate"),
        &[T::FloorSpikes, T::DropCageTrap], &[R::Weapon(WeaponId::TombstoneHammer)]),
    dungeon("Ash Coliseum", "Ash Coliseum", FULL, 0.0, (26, 30), TH_COLISEUM, Side::North, 14.0, 9.0,
        &[A::BlackIronKnight, A::BloodFlagellant, A::AshHound], A::BlackIronKnight,
        boss(23, A::Vaelor, "The Eternal Champion", 31, true), Some("Coliseum Gate"),
        &[T::FlameSweeper], &[R::Weapon(WeaponId::AshCleaver)]),
    dungeon("Vesper Manor", "Vesper Manor", FULL, 0.0, (22, 26), TH_MANOR, Side::South, 10.0, 7.0,
        &[A::ShadowStalker, A::BloodFlagellant, A::PlagueAcolyte], A::ShadowStalker,
        boss(24, A::Syrith, "Lady Vesper", 27, false), Some("Manor Vestibule"),
        &[T::DartSlit, T::PendulumBlade], &[R::Weapon(WeaponId::ExecutionersFangs)]),
    dungeon("High Star Observatory", "High Star Observatory", FULL, 0.0, (20, 24), TH_OBSERV, Side::South, 8.0, 9.0,
        &[A::CathedralCantor, A::ShadowStalker], A::AbyssalStarborn,
        boss(25, A::Aurelia, "The Dreaming Astronomer", 25, true), Some("Observatory Stair"),
        &[T::DartSlit], &[R::Weapon(WeaponId::CursedCenser), R::Item(ItemId::AshenManaPhial, 3)]),
    dungeon("Fang Abyss", "Fang Abyss", FULL, 0.0, (18, 22), TH_ABYSS, Side::West, 10.0, 8.0,
        &[A::AbyssalStarborn, A::ShadowStalker, A::AshHound], A::AbyssalStarborn,
        boss(26, A::Malakor, "Fang of the Abyss", 22, false), Some("Abyss Ledge"),
        &[T::DropCageTrap, T::RollingBoulder], &[R::Weapon(WeaponId::BlackIronGreatbow)]),
    dungeon("Ember Trench", "Ember Trench", FULL, 0.0, (24, 28), TH_ASH, Side::North, 10.0, 7.0,
        &[A::ForgeGolem, A::AshHound, A::BloodFlagellant], A::ForgeGolem,
        boss(27, A::Ignis, "Warden of the Trench", 29, true), Some("Trench Overlook"),
        &[T::LavaJet, T::LavaJet], &[R::Weapon(WeaponId::CinderFlameWhip), R::Item(ItemId::CinderResin, 4)]),
    // --- Phase H: endgame ---
    dungeon("Ashen Underdark", "Aurelia", FULL, -50.0, (32, 38), TH_UNDER, Side::North, 14.0, 9.0,
        &[A::AbyssalStarborn, A::ShadowStalker, A::FrostRevenant, A::ForgeGolem], A::AbyssalStarborn,
        boss(STARLESS_PRINCE_SLOT, A::Aurelia, "The Starless Prince", 40, false), Some("Underdark Landing"),
        &[T::FloorSpikes, T::PendulumBlade, T::FlameSweeper, T::DropCageTrap], &[R::Item(ItemId::AshenVial, 3), R::Weapon(WeaponId::PaleAbyssalLash), R::ShardsAndFlashbang { shards: 6, flashbangs: 3 }]),
    dungeon("Iron Spire", "Iron Spire", FULL, 0.0, (36, 42), TH_SPIRE, Side::South, 11.0, 10.0,
        &[A::ClockworkSentinel, A::ForgeGolem, A::BlackIronKnight], A::ForgeGolem,
        boss(FIRST_FORGER_SLOT, A::Ignis, "The First Forger", 44, true), Some("Spire Threshold"),
        &[T::SawbladeTrack, T::LavaJet, T::CrushingBlock], &[R::Ash(30_000)]),
];

/// The planned layout of every dungeon (cached).
pub fn dungeon_plans() -> &'static [DungeonPlan] {
    static PLANS: std::sync::OnceLock<Vec<DungeonPlan>> = std::sync::OnceLock::new();
    PLANS.get_or_init(|| DUNGEONS.iter().map(kit::plan_dungeon).collect())
}

fn plan_named(name: &str) -> &'static DungeonPlan {
    dungeon_plans().iter().find(|p| p.spec.name == name).expect("dungeon plan")
}

// -----------------------------------------------------------------------------
// Towns
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct TownSpec {
    pub name: &'static str,
    pub site: &'static str,
    pub sub: [f32; 4],
    pub taverns: &'static [(usize, &'static str)],
    pub wall: Rgb,
    pub roof: Rgb,
    pub levels: (u32, u32),
    pub smithy: bool,
}

pub const TAVERN_W: f32 = 22.0;
pub const TAVERN_D: f32 = 16.0;

pub const TOWNS: &[TownSpec] = &[
    TownSpec {
        name: "Ashenvale",
        site: "Ashenvale",
        sub: FULL,
        taverns: &[(4, "The Gilded Sheaf"), (5, "The Miller's Rest")],
        wall: Rgb::new(196, 184, 160),
        roof: Rgb::new(150, 70, 52),
        levels: (5, 8),
        smithy: true,
    },
    TownSpec {
        name: "Greystone Hamlet",
        site: "Greystone Hamlet",
        sub: FULL,
        taverns: &[(6, "The Salt & Lantern")],
        wall: Rgb::new(150, 150, 146),
        roof: Rgb::new(70, 78, 92),
        levels: (11, 14),
        smithy: false,
    },
    TownSpec {
        name: "Mirewatch",
        site: "Mirewatch",
        sub: FULL,
        taverns: &[(7, "The Heron's Stilts")],
        wall: Rgb::new(112, 96, 72),
        roof: Rgb::new(84, 92, 60),
        levels: (14, 18),
        smithy: false,
    },
    TownSpec {
        name: "Ironhearth",
        site: "Ironhearth",
        sub: FULL,
        taverns: &[(8, "The Anvil & Ale")],
        wall: Rgb::new(120, 110, 104),
        roof: Rgb::new(64, 60, 62),
        levels: (19, 23),
        smithy: true,
    },
    TownSpec {
        name: "Aurelia Lower City",
        site: "Aurelia",
        sub: [0.52, 0.56, 1.0, 1.0],
        taverns: &[(9, "The Crown & Candle")],
        wall: Rgb::new(220, 206, 172),
        roof: Rgb::new(120, 60, 50),
        levels: (26, 30),
        smithy: false,
    },
];

/// Pure layout of a town: tavern and house footprints `(x0, z0)`, plaza centre.
#[derive(Debug, Clone)]
pub struct TownPlan {
    pub pad: Pad,
    pub taverns: Vec<(f32, f32)>,
    pub houses: Vec<(f32, f32, Side)>,
    pub plaza: Vec3,
    pub plaza_half_depth: f32,
    pub smithy: Option<Vec3>,
}

pub const HOUSE_W: f32 = 11.0;
pub const HOUSE_D: f32 = 9.0;

pub fn plan_town(t: &TownSpec) -> TownPlan {
    let full = Pad::named(t.site);
    let (w, d) = (full.x1 - full.x0, full.z1 - full.z0);
    let pad = Pad {
        x0: full.x0 + w * t.sub[0],
        x1: full.x0 + w * t.sub[2],
        z0: full.z0 + d * t.sub[1],
        z1: full.z0 + d * t.sub[3],
        y: full.y,
    };
    let pw = pad.x1 - pad.x0;
    let mut taverns = Vec::new();
    let n = t.taverns.len() as f32;
    let gap = (pw - n * TAVERN_W) / (n + 1.0);
    for k in 0..t.taverns.len() {
        taverns.push((pad.x0 + gap + k as f32 * (TAVERN_W + gap), pad.z0 + 3.0));
    }
    // South row of houses facing north onto the plaza.
    let mut houses = Vec::new();
    let count = ((pw - 4.0) / (HOUSE_W + 4.0)).floor().max(1.0) as usize;
    let hgap = (pw - count as f32 * HOUSE_W) / (count as f32 + 1.0);
    let south_z0 = pad.z1 - 3.0 - HOUSE_D;
    for k in 0..count {
        houses.push((pad.x0 + hgap + k as f32 * (HOUSE_W + hgap), south_z0, Side::North));
    }
    // Side houses when the plaza is deep enough.
    let plaza_z0 = pad.z0 + 3.0 + TAVERN_D + 3.0;
    let plaza_z1 = south_z0 - 3.0;
    if plaza_z1 - plaza_z0 > HOUSE_W + 8.0 {
        let hz = (plaza_z0 + plaza_z1) * 0.5 - HOUSE_W * 0.5;
        houses.push((pad.x0 + 2.0, hz, Side::East));
        houses.push((pad.x1 - 2.0 - HOUSE_D, hz, Side::West));
    }
    let plaza = Vec3::new(pad.cx(), pad.y, (plaza_z0 + plaza_z1) * 0.5);
    let plaza_half_depth = ((plaza_z1 - plaza_z0) * 0.5 - 0.5).clamp(3.0, 7.0);
    let smithy = t.smithy.then(|| plaza + Vec3::new(-15.0, 0.0, 0.0));
    TownPlan { pad, taverns, houses, plaza, plaza_half_depth, smithy }
}

pub fn town_plans() -> &'static [TownPlan] {
    static PLANS: std::sync::OnceLock<Vec<TownPlan>> = std::sync::OnceLock::new();
    PLANS.get_or_init(|| TOWNS.iter().map(plan_town).collect())
}

/// Barkeep spot of tavern `k` of town `town` (see [`kit::tavern`]).
pub fn keeper_pos(town: usize, k: usize) -> Vec3 {
    let p = &town_plans()[town];
    let (x0, z0) = p.taverns[k];
    Vec3::new(x0 + (TAVERN_W - 6.4) * 0.5, p.pad.y, z0 + 2.9)
}

/// Terrain zone of the open world at `pos` (towns and roads).
pub fn zone_at(pos: Vec3) -> ZoneId {
    ow().sample(pos.x, pos.z).map_or(ZoneId::AshenSanctuary, |s| s.region.zone())
}

fn build_town(b: &mut WorldBuilder, ctx: &mut Ctx, t: &TownSpec, p: &TownPlan) {
    let zone = zone_at(p.plaza);
    let y = p.pad.y;
    b.locations.push(Location {
        name: t.name,
        min: Vec3::new(p.pad.x0, y - 6.0, p.pad.z0),
        max: Vec3::new(p.pad.x1, y + 20.0, p.pad.z1),
        levels: t.levels,
    });
    for (k, &(x0, z0)) in p.taverns.iter().enumerate() {
        let (room, name) = t.taverns[k];
        kit::tavern(b, ctx, x0, z0, TAVERN_W, TAVERN_D, y, room, name, t.wall, t.roof, zone);
        // Hanging sign by the door.
        b.push_mesh(
            build_hanging_banner(1.0, 1.4, t.roof, Rgb::GOLD),
            Mat4::from_translation(Vec3::new(x0 + TAVERN_W * 0.5 + 2.6, y + 3.4, z0 + TAVERN_D + 0.5)),
            MASK_STATIC,
        );
    }
    for (k, &(x0, z0, side)) in p.houses.iter().enumerate() {
        let (w, d) = match side {
            Side::East | Side::West => (HOUSE_D, HOUSE_W),
            _ => (HOUSE_W, HOUSE_D),
        };
        kit::house(b, x0, z0, w, d, y, side, t.wall.scale(0.95 + 0.03 * (k % 3) as f32), t.roof, zone, k as u64);
    }
    // Plaza: well, stalls, lanterns, signpost, cobbles.
    let hd = p.plaza_half_depth;
    b.add_floor_flat(
        p.plaza.x - 10.0,
        p.plaza.x + 10.0,
        p.plaza.z - hd,
        p.plaza.z + hd,
        y + 0.02,
        zone,
        Rgb::new(128, 120, 108),
        MAT_STONE,
        None,
        None,
        MASK_STATIC,
    );
    b.add_prop_cyl_collided("TownWell", build_stone_well(), p.plaza, 0.0, 1.2, 1.4);
    for (k, dx) in [-6.0f32, 6.0].into_iter().enumerate() {
        b.add_prop_box_collided(
            "MarketStall",
            build_market_stall(Rgb::new(160, 50, 44), Rgb::new(220, 200, 150)),
            p.plaza + Vec3::new(dx, 0.0, (hd - 2.5).max(1.5)),
            if k == 0 { 0.2 } else { -0.2 },
            1.3,
            2.6,
            0.9,
        );
    }
    for &(dx, dz) in &[(-10.0, -hd), (10.0, -hd), (-10.0, hd), (10.0, hd)] {
        let lp = p.plaza + Vec3::new(dx, 0.0, dz);
        b.add_prop_cyl_collided("Lantern", build_street_lantern_post(3.4, Rgb::IRON), lp, 0.0, 0.15, 3.4);
        b.static_lights.push(PointLight::new(lp + Vec3::new(0.0, 3.3, 0.0), Rgb::new(255, 200, 130), 12.0, 1.1));
    }
    b.add_prop_cyl_collided("Signpost", build_signpost(), p.plaza + Vec3::new(3.0, 0.0, -(hd - 2.0).max(1.5)), 0.4, 0.15, 2.4);
    if let Some(sp) = p.smithy {
        b.add_prop_box_collided("Smithy", build_blacksmith_smithy(), sp, 0.0, 2.2, 3.0, 1.6);
        b.static_lights.push(PointLight::new(sp + Vec3::new(0.0, 1.2, 0.0), Rgb::EMBER, 10.0, 1.6));
    }
    for k in 0..4 {
        let a = k as f32 * 1.7;
        b.add_prop_cyl_collided(
            "TownBarrel",
            build_oak_barrel(0.9),
            p.plaza + Vec3::new(13.0 + (a.sin() * 0.8), 0.0, -1.4 + k as f32 * 0.9),
            0.0,
            0.36,
            0.95,
        );
    }
}

// -----------------------------------------------------------------------------
// World build
// -----------------------------------------------------------------------------

/// Builds phases D-H onto the open world. Called right after Mont Hiemal.
pub(crate) fn build_regions(
    b: &mut WorldBuilder,
    tombs: &mut Vec<SpikeTombPoint>,
    shortcuts: &mut Vec<ShortcutPoint>,
    fog_gates: &mut Vec<FogGatePoint>,
    pickups: &mut Vec<WorldPickup>,
    traps: &mut Vec<DungeonTrap>,
) {
    assert_eq!(fog_gates.len(), FIRST_REGION_BOSS, "region bosses start after Syrith of the Pass");
    let mut ctx = Ctx { tombs, shortcuts, fog_gates: Vec::new(), pickups, traps, next_pickup: 200 };

    for (t, p) in TOWNS.iter().zip(town_plans()) {
        build_town(b, &mut ctx, t, p);
    }
    build_valley_extras(b, &mut ctx);
    for plan in dungeon_plans() {
        kit::build_dungeon(b, &mut ctx, plan);
        if plan.spec.depth >= 0.0 {
            dress_dungeon(b, plan);
        }
    }
    crate::game::world_treasure::build_treasures(b);
    crate::game::world_isle::build_isle(b, &mut ctx);
    for camp in camps() {
        build_camp(b, camp);
    }
    build_frost_citadel_walls(b);
    build_ashcrown(b, &mut ctx);
    build_world_tree_and_coast(b, &mut ctx);
    build_lake_viaduct(b);
    build_endgame(b, &mut ctx);
    build_mechanics(b, &mut ctx);
    crate::game::world_roads::build_roadside(b, &mut ctx);
    build_world_edges(b);
    // Last: the manor's shortcuts, tomb and chests come after every other one.
    crate::game::world_manor::build_manor(b, &mut ctx);
    crate::game::world_overhaul::build_overhaul(b, &mut ctx);
    kit::flush_room_furniture(b);

    let mut gates = std::mem::take(&mut ctx.fog_gates);
    gates.sort_by_key(|g| g.boss_idx);
    for (k, g) in gates.iter().enumerate() {
        assert_eq!(g.boss_idx, FIRST_REGION_BOSS + k, "every region boss slot needs one fog gate");
    }
    fog_gates.extend(gates);
}

/// Mills, the valley watchtower, the woodcutters' camp and the rim gate.
fn build_valley_extras(b: &mut WorldBuilder, ctx: &mut Ctx) {
    for (k, name) in ["Ashenvale East Mill", "Ashenvale South Mill"].into_iter().enumerate() {
        let p = Pad::named(name);
        kit::windmill(b, p.cx(), p.cz(), p.y, 17 + k as u64 * 40);
        b.locations.push(Location {
            name: if k == 0 { "East Mill" } else { "South Mill" },
            min: Vec3::new(p.x0, p.y - 4.0, p.z0),
            max: Vec3::new(p.x1, p.y + 16.0, p.z1),
            levels: (5, 8),
        });
    }
    let wt = Pad::named("Valley Watchtower");
    let zone = zone_at(wt.at(wt.cx(), wt.cz()));
    kit::watchtower(b, wt.cx(), wt.cz(), wt.y, 3.2, 14.0, Rgb::new(150, 140, 126), zone);
    ctx.tomb(
        b,
        "Valley Watchtower",
        zone,
        wt.at(wt.cx() - 4.5, wt.cz() + 1.0),
        wt.at(wt.cx() - 4.5, wt.cz() + 3.8),
        0.0,
    );
    b.locations.push(Location {
        name: "Valley Watchtower",
        min: Vec3::new(wt.x0, wt.y - 4.0, wt.z0),
        max: Vec3::new(wt.x1, wt.y + 30.0, wt.z1),
        levels: (6, 9),
    });

    let camp = Pad::named("Woodcutters' Camp");
    let zone = zone_at(camp.at(camp.cx(), camp.cz()));
    kit::house(b, camp.x0 + 2.0, camp.z0 + 2.0, HOUSE_W, HOUSE_D, camp.y, Side::South, Rgb::new(120, 92, 62), Rgb::new(80, 62, 44), zone, 3);
    for k in 0..6 {
        b.add_prop_cyl_collided(
            "LogPile",
            build_oak_barrel(0.8),
            camp.at(camp.x1 - 4.0 - (k % 3) as f32 * 1.0, camp.z1 - 4.0 - (k / 3) as f32 * 1.0),
            0.0,
            0.36,
            0.85,
        );
    }
    b.add_brazier_collided(camp.at(camp.cx() + 3.0, camp.cz() + 5.0), true, Rgb::EMBER, 12.0, 1.4);
    b.locations.push(Location {
        name: "Woodcutters' Camp",
        min: Vec3::new(camp.x0, camp.y - 4.0, camp.z0),
        max: Vec3::new(camp.x1, camp.y + 12.0, camp.z1),
        levels: (10, 13),
    });
}

/// Curtain walls, corner towers and a gatehouse around the Frost Citadel keep.
fn build_frost_citadel_walls(b: &mut WorldBuilder) {
    let plan = plan_named("Frost Citadel");
    let ice = Rgb::new(200, 216, 232);
    let y = plan.pad.y;
    let s = plan.spec.cell;
    let gx1 = plan.gx0 + plan.cols as f32 * s;
    let gz1 = plan.gz0 + plan.rows as f32 * s;
    for &(x, z) in &[(plan.gx0, plan.gz0), (gx1, plan.gz0), (plan.gx0, gz1), (gx1, gz1)] {
        b.add_prop_cyl_collided("CitadelTower", build_castle_tower(3.9, 22.0, ice), Vec3::new(x, y, z), 0.0, 3.9, 22.0);
        b.static_lights.push(PointLight::new(Vec3::new(x, y + 23.0, z), Rgb::new(170, 210, 255), 20.0, 1.4));
    }
    let out = plan.outside_entrance();
    for dx in [-4.6f32, 4.6] {
        b.add_prop_cyl_collided("CitadelGateTower", build_castle_tower(2.4, 15.0, ice), out + Vec3::new(dx, 0.0, -1.5), 0.0, 2.4, 15.0);
    }
    for k in 0..8 {
        let a = k as f32 * 0.8;
        let p = Vec3::new(plan.pad.cx() + 78.0 * a.cos(), 0.0, plan.pad.cz() + 68.0 * a.sin());
        let gy = kit::ground(p.x, p.z);
        b.add_prop_cyl_collided("IceCluster", crate::engine::mesh::build_ice_crystal_cluster(4.0, 1.4), Vec3::new(p.x, gy, p.z), a, 1.4, 4.0);
    }
    b.locations.push(Location {
        name: "Frost Citadel",
        min: Vec3::new(plan.pad.x0 - 10.0, y - 6.0, plan.pad.z0 - 10.0),
        max: Vec3::new(plan.pad.x1 + 10.0, y + 30.0, plan.pad.z1 + 10.0),
        levels: plan.spec.levels,
    });
    let _ = MAT_ICE;
}

/// Ashcrown: the rim gate (tomb), the great bridge across the lava, obsidian spires.
fn build_ashcrown(b: &mut WorldBuilder, ctx: &mut Ctx) {
    let rim = Pad::named("Ashcrown Rim Gate");
    let plan = plan_named("Ashcrown Fortress");
    let zone = zone_at(rim.at(rim.cx(), rim.cz()));
    let dark = Rgb::new(60, 48, 46);
    // Gatehouse arch and tomb.
    b.add_ruined_archway(rim.at(rim.cx() + 6.0, rim.cz() + 6.0), -PI * 0.25, 6.0, 7.0, dark);
    ctx.tomb(b, "Ashcrown Rim Gate", zone, rim.at(rim.cx() - 4.0, rim.cz() - 3.0), rim.at(rim.cx() - 1.6, rim.cz() - 1.0), PI * 0.75);
    // Bridge: from the rim pad edge toward the fortress west door.
    let target = plan.outside_entrance() - Vec3::new(2.0, 0.0, 0.0);
    let start = rim.at(rim.cx() + 7.0, rim.cz() + 7.0);
    let dir = (target - start).normalize();
    let a = start + dir * 2.0;
    let mut pts = kit::line(a, target, 8.0);
    pts[0].y = start.y;
    let n = pts.len();
    for (i, p) in pts.iter_mut().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        p.y = start.y + (target.y - start.y) * t;
    }
    kit::viaduct(b, &pts, 5.0, crate::game::open_world::LAVA_LEVEL - 6.0, zone, dark);
    for (i, p) in pts.iter().enumerate().step_by(4) {
        let side = Vec3::new(-dir.z, 0.0, dir.x) * 2.2;
        if i > 0 && i + 1 < n {
            b.push_mesh(build_standing_iron_torch(2.0), Mat4::from_translation(*p + side), MASK_STATIC);
            b.static_lights.push(PointLight::new(*p + side + Vec3::new(0.0, 2.2, 0.0), Rgb::EMBER, 12.0, 1.2));
        }
    }
    b.locations.push(Location {
        name: "Bridge of Cinders",
        min: Vec3::new(a.x.min(target.x) - 4.0, a.y.min(target.y) - 10.0, a.z.min(target.z) - 4.0),
        max: Vec3::new(a.x.max(target.x) + 4.0, a.y.max(target.y) + 10.0, a.z.max(target.z) + 4.0),
        levels: (24, 28),
    });
    // Obsidian spires on the fortress corners.
    for &(dx, dz) in &[(-38.0, -38.0), (38.0, -38.0), (-38.0, 38.0), (38.0, 38.0)] {
        let p = Vec3::new(plan.pad.cx() + dx, plan.pad.y, plan.pad.cz() + dz);
        b.add_prop_cyl_collided("AshcrownSpire", build_obsidian_spire(18.0, 3.0), p, 0.0, 3.0, 18.0);
        b.static_lights.push(PointLight::new(p + Vec3::new(0.0, 19.0, 0.0), Rgb::new(255, 110, 40), 22.0, 1.5));
    }
}

/// Trees, wrecks and the lighthouse lantern.
fn build_world_tree_and_coast(b: &mut WorldBuilder, ctx: &mut Ctx) {
    // The World Tree trunk rises over the Canopy Hollow (purely visual above the roof).
    let wt = plan_named("Canopy Hollow");
    let top = wt.pad.y + wt.spec.height;
    b.add_prop_cyl_collided(
        "WorldTreeTrunk",
        build_weeping_willow_tree(6.0, Rgb::new(110, 150, 70)),
        Vec3::new(wt.pad.cx(), top, wt.pad.cz()),
        0.0,
        2.0,
        30.0,
    );
    b.locations.push(Location {
        name: "The World Tree",
        min: Vec3::new(wt.pad.x0 - 30.0, wt.pad.y - 10.0, wt.pad.z0 - 30.0),
        max: Vec3::new(wt.pad.x1 + 30.0, wt.pad.y + 80.0, wt.pad.z1 + 30.0),
        levels: wt.spec.levels,
    });
    // Ghost ship hull flanks and mast.
    let gs = plan_named("Ghost Ship");
    let hull = Rgb::new(70, 54, 42);
    let gx1 = gs.gx0 + gs.cols as f32 * gs.spec.cell;
    let gz1 = gs.gz0 + gs.rows as f32 * gs.spec.cell;
    for z in [gs.gz0 - 0.8, gz1 + 0.8] {
        b.push_mesh(
            build_wall_block(gx1 - gs.gx0 + 6.0, 4.0, 0.6, hull, MAT_WOOD),
            Mat4::from_translation(Vec3::new((gs.gx0 + gx1) * 0.5, gs.pad.y - 4.0, z)),
            MASK_STATIC,
        );
    }
    b.push_mesh(
        build_wall_block(0.6, 18.0, 0.6, hull, MAT_WOOD),
        Mat4::from_translation(Vec3::new((gs.gx0 + gx1) * 0.5, gs.pad.y + gs.spec.height, (gs.gz0 + gz1) * 0.5)),
        MASK_STATIC,
    );
    b.push_mesh(
        build_hanging_banner(6.0, 8.0, Rgb::new(200, 210, 200), Rgb::new(80, 255, 200)),
        Mat4::from_translation(Vec3::new((gs.gx0 + gx1) * 0.5, gs.pad.y + gs.spec.height + 6.0, (gs.gz0 + gz1) * 0.5 + 0.4)),
        MASK_STATIC,
    );
    // Marsh: willows and reeds around Mirewatch and the barrow.
    let mut rng = kit::Rng::new("mirewatch reeds");
    for site in ["Mirewatch", "Root Barrow", "Rotting Gardens"] {
        let p = Pad::named(site);
        for _ in 0..10 {
            let a = rng.f() * PI * 2.0;
            let r = (p.x1 - p.x0) * 0.5 + 6.0 + rng.f() * 14.0;
            let (x, z) = (p.cx() + a.cos() * r, p.cz() + a.sin() * r);
            let gy = kit::ground(x, z).max(crate::game::open_world::SWAMP_LEVEL - 0.4);
            b.push_mesh(build_tall_reeds(1.8, Rgb::new(110, 120, 60)), Mat4::from_translation(Vec3::new(x, gy, z)), MASK_STATIC);
        }
    }
    let _ = ctx;
}

/// Grand Viaduct across the lake to the Sunken Cathedral.
fn build_lake_viaduct(b: &mut WorldBuilder) {
    let pier = Pad::named("Viaduct North Pier");
    let cat = plan_named("Sunken Cathedral");
    let start = pier.at(pier.cx(), pier.z1 - 1.0);
    let end = cat.outside_entrance() - Vec3::new(0.0, 0.0, 1.0);
    let mut pts = kit::line(start, end, 8.0);
    let n = pts.len();
    for (i, p) in pts.iter_mut().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        // Arched profile: rises 6 m mid-span.
        p.y = start.y + (end.y - start.y) * t + 6.0 * (t * PI).sin();
    }
    let zone = zone_at(start);
    kit::viaduct(b, &pts, 6.0, LAKE_LEVEL - 8.0, zone, Rgb::new(186, 180, 168));
    for p in pts.iter().step_by(3).skip(1) {
        b.push_mesh(build_street_lantern_post(3.0, Rgb::IRON), Mat4::from_translation(*p + Vec3::new(2.6, 0.0, 0.0)), MASK_STATIC);
        b.static_lights.push(PointLight::new(*p + Vec3::new(2.6, 3.0, 0.0), Rgb::new(255, 220, 160), 12.0, 1.0));
    }
    b.locations.push(Location {
        name: "Grand Viaduct",
        min: Vec3::new(start.x - 6.0, LAKE_LEVEL - 10.0, start.z),
        max: Vec3::new(start.x + 6.0, start.y.max(end.y) + 14.0, end.z),
        levels: (18, 22),
    });
}

/// Invisible walls along the open world's footprint: nobody walks, swims or rides off the
/// edge of the map into the void.
fn build_world_edges(b: &mut WorldBuilder) {
    use crate::game::open_world::{OW_ORIGIN_X, OW_ORIGIN_Z, OW_SEA_MARGIN, OW_SIZE};
    let (x0, x1) = (OW_ORIGIN_X - OW_SEA_MARGIN + 6.0, OW_ORIGIN_X + OW_SIZE - 6.0);
    let (z0, z1) = (OW_ORIGIN_Z + 6.0, OW_ORIGIN_Z + OW_SIZE - 6.0);
    let (y0, y1) = (-200.0, 1200.0);
    for (min, max) in [
        (Vec3::new(x0 - 4.0, y0, z0 - 4.0), Vec3::new(x1 + 4.0, y1, z0)),
        (Vec3::new(x0 - 4.0, y0, z1), Vec3::new(x1 + 4.0, y1, z1 + 4.0)),
        (Vec3::new(x0 - 4.0, y0, z0), Vec3::new(x0, y1, z1)),
        (Vec3::new(x1, y0, z0), Vec3::new(x1 + 4.0, y1, z1)),
    ] {
        b.walls.push(WallAabb {
            min,
            max,
            blocks_while_shortcut_locked: None,
            fog_gate_boss: None,
            blocks_while_wall_intact: None,
            blocks_while_tavern_room_locked: None,
            blocks_camera_only: false,
        });
    }
}

/// Round tower with a walkable top, climbed by `kind` on its `+x` face.
fn climb_tower(b: &mut WorldBuilder, base: Vec3, r: f32, h: f32, col: Rgb, kind: crate::game::world3d::ClimbKind, zone: ZoneId) {
    b.add_prop_cyl_collided("ClimbTower", build_castle_tower(r, h, col), base, 0.0, r, h);
    let s = r * 0.75;
    b.add_floor_flat(base.x - s, base.x + s, base.z - s, base.z + s, base.y + h, zone, col, MAT_STONE, None, None, MASK_STATIC);
    b.add_climb_ladder_or_net(zone, base + Vec3::new(r, 0.0, 0.0), Vec3::X, 1.2, base.y, base.y + h, kind);
}

/// Phase E: the minecart line, the gear yard, wind, springboards, ice, chains, tides.
fn build_mechanics(b: &mut WorldBuilder, ctx: &mut Ctx) {
    use crate::game::mechanics::{launch_for_height, MechanicKind, MechanicZone, Tide};
    use crate::game::world3d::{ClimbKind, MovingPlatform};

    // --- Minecart: Ironhearth (north-east corner) to the Noirfer Mines door ---
    let ih = Pad::named("Ironhearth");
    let mines = plan_named("Noirfer Mines");
    let a = ih.at(ih.x1 - 3.0, ih.z0 + 9.0);
    let bdoor = mines.outside_entrance() - Vec3::new(3.0, 0.0, 0.0);
    let pts = kit::line(a, bdoor, 6.0);
    let lowest = pts.iter().map(|p| kit::ground(p.x, p.z)).fold(f32::INFINITY, f32::min);
    let zone = zone_at(a);
    kit::viaduct(b, &pts, 3.6, lowest - 2.0, zone, Rgb::new(92, 70, 50));
    let dir = (bdoor - a).normalize();
    let up = Vec3::new(0.0, 0.4, 0.0);
    b.platforms.push(MovingPlatform {
        id: 0,
        zone,
        pos_a: a + dir * 3.0 + up,
        pos_b: bdoor - dir * 3.0 + up,
        half_extents: Vec3::new(1.1, 0.45, 1.1),
        speed: 0.07,
        phase_offset: 0.0,
        color: Rgb::new(110, 84, 56),
        orbit_radius: 0.0,
    });
    b.locations.push(Location {
        name: "Noirfer Ore Line",
        min: Vec3::new(a.x.min(bdoor.x) - 3.0, lowest - 4.0, a.z.min(bdoor.z) - 3.0),
        max: Vec3::new(a.x.max(bdoor.x) + 3.0, a.y.max(bdoor.y) + 8.0, a.z.max(bdoor.z) + 3.0),
        levels: (19, 23),
    });

    // --- Gear yard west of the Clockwork Belfry: orbiting platforms ---
    let bel = Pad::named("Clockwork Belfry");
    let (gx, gz) = (bel.x0 - 16.0, bel.cz());
    let gy = kit::ground(gx, gz);
    let gzone = zone_at(Vec3::new(gx, gy, gz));
    let brass = Rgb::new(150, 120, 70);
    let h = 6.0;
    b.add_prop_cyl_collided("GearPillar", build_castle_tower(1.4, h, brass), Vec3::new(gx, gy, gz), 0.0, 1.4, h);
    b.add_floor_flat(gx - 1.1, gx + 1.1, gz - 1.1, gz + 1.1, gy + h, gzone, brass, MAT_METAL, None, None, MASK_STATIC);
    ctx.pickup(b, "Gear Yard Cache", gzone, Vec3::new(gx, gy + h, gz), R::Weapon(WeaponId::RepeatingCrossbow));
    climb_tower(b, Vec3::new(gx + 9.0, kit::ground(gx + 9.0, gz), gz), 1.6, h, brass, ClimbKind::IronLadder, gzone);
    for k in 0..2 {
        b.platforms.push(MovingPlatform {
            id: 0,
            zone: gzone,
            pos_a: Vec3::new(gx, gy + h, gz),
            pos_b: Vec3::new(gx, gy + h, gz),
            half_extents: Vec3::new(1.4, 0.3, 1.4),
            speed: 0.45,
            phase_offset: k as f32 * PI,
            color: Rgb::new(170, 140, 80),
            orbit_radius: 5.0,
        });
    }
    b.static_lights.push(PointLight::new(Vec3::new(gx, gy + h + 2.0, gz), Rgb::new(255, 210, 130), 14.0, 1.2));
    b.locations.push(Location {
        name: "Belfry Gear Yard",
        min: Vec3::new(gx - 12.0, gy - 4.0, gz - 12.0),
        max: Vec3::new(gx + 12.0, gy + 14.0, gz + 12.0),
        levels: (22, 26),
    });

    // --- Wind: the Bridge of Cinders, the Spire top, the citadel approach ---
    let rim = Pad::named("Ashcrown Rim Gate");
    let ash = plan_named("Ashcrown Fortress");
    let (p0, p1) = (rim.at(rim.cx(), rim.cz()), ash.outside_entrance());
    let bdir = (p1 - p0).normalize();
    b.mechanics.push(MechanicZone {
        name: "Bridge of Cinders gusts",
        kind: MechanicKind::Wind { dir: Vec3::new(-bdir.z, 0.0, bdir.x).normalize(), strength: 3.2, period: 7.0 },
        min: p0.min(p1) - Vec3::new(6.0, 4.0, 6.0) + Vec3::new(0.0, 0.0, 0.0),
        max: p0.max(p1) + Vec3::new(6.0, 12.0, 6.0),
    });
    let sp = plan_named("Iron Spire");
    b.mechanics.push(MechanicZone {
        name: "Spire winds",
        kind: MechanicKind::Wind { dir: Vec3::NEG_Z, strength: 2.6, period: 5.0 },
        min: Vec3::new(sp.pad.x0, sp.pad.y - 1.0, sp.pad.z0),
        max: Vec3::new(sp.pad.x1, sp.pad.y + 20.0, sp.pad.z1),
    });
    let fc = plan_named("Frost Citadel");
    let fo = fc.outside_entrance();
    b.mechanics.push(MechanicZone {
        name: "Citadel blizzard",
        kind: MechanicKind::Wind { dir: Vec3::new(1.0, 0.0, 0.0), strength: 2.4, period: 6.0 },
        min: fo - Vec3::new(30.0, 4.0, 4.0),
        max: fo + Vec3::new(30.0, 16.0, 30.0),
    });
    // Ice sheet on the citadel approach (slippery, like its keep floors).
    b.add_floor_flat(fo.x - 8.0, fo.x + 8.0, fo.z - 1.0, fo.z + 10.0, fc.pad.y + 0.02, zone_at(fo), Rgb::new(200, 226, 240), MAT_ICE, None, None, MASK_STATIC);

    // --- Springboards: valley watchtower lookout, Fang Rock ---
    let wt = Pad::named("Valley Watchtower");
    let sb = wt.at(wt.cx(), wt.cz() - 4.6);
    let springboard = |b: &mut WorldBuilder, at: Vec3, rise: f32, name: &'static str| {
        b.push_mesh(build_wall_block(1.8, 0.2, 1.8, Rgb::new(220, 180, 80), MAT_METAL), Mat4::from_translation(at - Vec3::new(0.0, 0.16, 0.0)), MASK_STATIC);
        b.static_lights.push(PointLight::new(at + Vec3::new(0.0, 0.6, 0.0), Rgb::GOLD, 5.0, 0.9));
        b.mechanics.push(MechanicZone {
            name,
            kind: MechanicKind::Springboard { launch: launch_for_height(rise) },
            min: at - Vec3::new(0.8, 0.4, 0.8),
            max: at + Vec3::new(0.8, 0.5, 0.8),
        });
    };
    springboard(b, sb, 15.5, "Watchtower springboard");
    let fa = Pad::named("Fang Abyss");
    let rock = Vec3::new(fa.x1 + 12.0, 0.0, fa.cz());
    let rock = Vec3::new(rock.x, kit::ground(rock.x, rock.z), rock.z);
    let rzone = zone_at(rock);
    b.add_prop_cyl_collided("FangRock", build_castle_tower(2.6, 10.0, Rgb::new(70, 66, 80)), rock, 0.0, 2.6, 10.0);
    b.add_floor_flat(rock.x - 2.0, rock.x + 2.0, rock.z - 2.0, rock.z + 2.0, rock.y + 10.0, rzone, Rgb::new(70, 66, 80), MAT_STONE, None, None, MASK_STATIC);
    ctx.pickup(b, "Fang Rock Cache", rzone, rock + Vec3::new(0.0, 10.0, 0.0), R::Item(ItemId::AshenVial, 1));
    let sb2 = Vec3::new(rock.x - 3.8, 0.0, rock.z);
    springboard(b, Vec3::new(sb2.x, kit::ground(sb2.x, sb2.z), sb2.z), 11.5, "Fang Rock springboard");

    // --- Chains: the lighthouse beside its keep ---
    let lh = plan_named("Greystone Lighthouse");
    let lx = lh.pad.x1 + 6.0;
    let lbase = Vec3::new(lx, kit::ground(lx, lh.pad.cz()), lh.pad.cz());
    let lzone = zone_at(lbase);
    climb_tower(b, lbase, 3.0, 18.0, Rgb::new(220, 214, 200), ClimbKind::IronChainNet, lzone);
    b.push_mesh(build_wall_block(2.0, 1.6, 2.0, Rgb::new(255, 230, 160), MAT_EMISSIVE), Mat4::from_translation(lbase + Vec3::new(0.0, 18.0, -1.0)), MASK_STATIC);
    b.static_lights.push(PointLight::new(lbase + Vec3::new(0.0, 20.0, 0.0), Rgb::new(255, 230, 160), 60.0, 2.4));
    ctx.pickup(b, "Lantern Gallery Cache", lzone, lbase + Vec3::new(0.8, 18.0, 1.0), R::Item(ItemId::LumenFlashbang, 3));

    // --- Tides: the sluices flood, the trench boils ---
    for (name, lava) in [("Aqueduct Sluices", false), ("Ember Trench", true)] {
        let plan = plan_named(name);
        for (i, c) in plan.cells.iter().enumerate() {
            if c.arena || i == plan.entrance || i % 3 != 1 {
                continue;
            }
            let (x0, x1, z0, z1) = plan.cell_rect(i);
            let y = plan.pad.y;
            b.tides.push(Tide {
                name,
                min_x: x0 + 0.5,
                max_x: x1 - 0.5,
                min_z: z0 + 0.5,
                max_z: z1 - 0.5,
                low: y - 1.4,
                high: if lava { y + 0.2 } else { y + 0.9 },
                period: if lava { 11.0 } else { 16.0 },
                phase: i as f32 * 0.21,
                lava,
                dps: if lava { 34.0 } else { 0.0 },
            });
        }
    }
}

/// Rune-sealed lift to the Iron Spire and the necropolis descent to the Underdark.
fn build_endgame(b: &mut WorldBuilder, ctx: &mut Ctx) {
    // --- Iron Spire base: a sealed lift room ---
    let base = Pad::named("Spire Base");
    let zone = zone_at(base.at(base.cx(), base.cz()));
    let iron = Rgb::new(78, 76, 84);
    let (x0, x1, z0, z1) = (base.x0 + 1.5, base.x1 - 1.5, base.z0 + 1.0, base.z1 - 1.0);
    kit::shell(b, x0, x1, z0, z1, base.y, 7.0, Side::North, 3.6, iron, None, zone);
    // Two rune seals stacked in the doorway: Frost (Hivernelle) then Ember (Ignis).
    for (k, (slot, col)) in [(HIVERNELLE_SLOT, Rgb::new(150, 210, 255)), (ASHCROWN_IGNIS_SLOT, Rgb::new(255, 120, 50))].into_iter().enumerate() {
        let z = z0 + 0.6 + k as f32 * 0.5;
        b.push_toggle_mesh(
            build_wall_block(3.6, 3.4, 0.2, col, MAT_EMISSIVE),
            Mat4::from_translation(Vec3::new(base.cx(), base.y, z)),
            ToggleCond::BossAlive(slot),
        );
        b.walls.push(WallAabb {
            min: Vec3::new(base.cx() - 1.9, base.y, z - 0.15),
            max: Vec3::new(base.cx() + 1.9, base.y + 3.5, z + 0.15),
            blocks_while_shortcut_locked: None,
            fog_gate_boss: Some(slot),
            blocks_while_wall_intact: None,
            blocks_while_tavern_room_locked: None,
            blocks_camera_only: false,
        });
    }
    b.add_brazier_collided(base.at(base.cx() - 4.0, z0 - 2.0), true, Rgb::new(150, 210, 255), 10.0, 1.2);
    b.add_brazier_collided(base.at(base.cx() + 4.0, z0 - 2.0), true, Rgb::new(255, 120, 50), 10.0, 1.2);
    b.locations.push(Location {
        name: "Foot of the Iron Spire",
        min: Vec3::new(base.x0, base.y - 4.0, base.z0),
        max: Vec3::new(base.x1, base.y + 12.0, base.z1),
        levels: (34, 38),
    });
    let spire = plan_named("Iron Spire");
    let spire_out = spire.outside_entrance();
    ctx.lift(
        b,
        "Spire Lift",
        "The Great Runes blaze: the Spire lift wakes!",
        (base.at(base.cx(), z1 - 2.6), zone),
        (spire_out + Vec3::new(3.0, 0.0, 0.0), zone_at(spire_out)),
    );

    // --- Underdark: from the Crownless King's arena down below Aurelia ---
    let necro = plan_named("Necropolis of Aurelia");
    let under = plan_named("Ashen Underdark");
    let ac = necro.arena_center().expect("necropolis arena");
    let landing = under.cells[under.entrance].center + Vec3::new(3.5, 0.0, 2.5);
    ctx.lift(
        b,
        "Ossuary Descent",
        "The bone lift groans into the dark below the capital.",
        (ac + Vec3::new(-6.0, 0.0, 6.0), ZoneId::BossArena),
        (landing, ZoneId::OwDungeon),
    );
    let _ = build_iron_gate;
    let _ = FRAC_PI_2;
}

// -----------------------------------------------------------------------------
// Inhabitants
// -----------------------------------------------------------------------------

/// Region enemies: every dungeon's garrison and boss plus sentries outside each door.
pub fn region_enemies(defeated_bosses: &[bool], out: &mut Vec<Enemy>) {
    for plan in dungeon_plans() {
        let before = out.len();
        kit::dungeon_enemies(plan, defeated_bosses, out);
        if let Some(bs) = plan.spec.boss {
            if let Some(e) = out[before..].iter_mut().find(|e| e.boss_slot == Some(bs.slot)) {
                *e = e.clone().with_boss_level(bs.level);
            }
        }
        if let Some(r) = ROSTERS.iter().find(|r| r.dungeon == plan.spec.name) {
            let mut rng = kit::Rng::new(r.dungeon);
            for e in out[before..].iter_mut().filter(|e| e.boss_slot.is_none()) {
                let elite = e.id.ends_with("_Elite");
                let (name, scale, power) = if elite {
                    (r.elite, 1.25, 1.6)
                } else {
                    let k = plan.spec.enemies.iter().position(|&a| a == e.archetype).unwrap_or(0);
                    (r.names[k.min(r.names.len() - 1)], 0.92 + rng.f() * 0.16, 1.0)
                };
                *e = e.clone().with_variant(name, r.tint, scale, power);
            }
        }
        // No sentries underground, nor where the ore line lands by the mines door.
        if plan.spec.depth < 0.0 || plan.spec.name == "Noirfer Mines" {
            continue;
        }
        let door = plan.outside_entrance();
        let zone = zone_at(door);
        let outward = match plan.spec.entrance {
            Side::North => Vec3::NEG_Z,
            Side::South => Vec3::Z,
            Side::West => Vec3::NEG_X,
            Side::East => Vec3::X,
        };
        let side = Vec3::new(-outward.z, 0.0, outward.x);
        for k in 0..2 {
            let off = outward * 4.0 + side * if k == 0 { -4.5 } else { 4.5 };
            let mut p = door + off;
            let gy = kit::ground(p.x, p.z);
            if (gy - plan.pad.y).abs() > 1.5 || ow().water_surface_at(p.x, p.z).is_some_and(|(lv, _)| lv > gy) {
                continue; // no dry ground by the door (bridges, ships)
            }
            p.y = gy;
            out.push(Enemy::spawn_scaled(
                &format!("{}_Sentry{}", plan.spec.site.replace(' ', ""), k),
                plan.spec.enemies[k % plan.spec.enemies.len()],
                zone,
                p,
                plan.spec.levels.0,
                false,
            ));
        }
    }
    camp_enemies(out);
    crate::game::world_roads::roadside_enemies(out);
    crate::game::world_manor::manor_enemies(defeated_bosses, out);
    crate::game::world_overhaul::overhaul_enemies(out);
}

/// Themed inhabitants of a dungeon: one unique name per archetype of its roster.
pub struct Roster {
    pub dungeon: &'static str,
    pub tint: Rgb,
    pub names: &'static [&'static str],
    pub elite: &'static str,
}

const fn roster(dungeon: &'static str, tint: Rgb, names: &'static [&'static str], elite: &'static str) -> Roster {
    Roster { dungeon, tint, names, elite }
}

pub const ROSTERS: &[Roster] = &[
    roster("Ashenvale Cisterns", Rgb::new(110, 150, 170), &["Drowned Husk", "Sewer Hound", "Bilge Crossbowman"], "Cistern Sentinel"),
    roster("Black Ford Fort", Rgb::new(170, 120, 90), &["Ford Brigand", "Tollgate Archer", "Ford Flagellant"], "Black Ford Captain"),
    roster("Aqueduct Sluices", Rgb::new(90, 170, 150), &["Sluice Drudge", "Silt Acolyte", "Weir Hound"], "Lock Wraith"),
    roster("Frost Citadel", Rgb::new(170, 210, 255), &["Rime Revenant", "Hoarfrost Knight", "Icicle Archer"], "Winter Guard"),
    roster("Ashcrown Fortress", Rgb::new(255, 120, 60), &["Magma Golem", "Ashcrown Knight", "Cinder Hound"], "Crucible Colossus"),
    roster("Canopy Hollow", Rgb::new(140, 210, 110), &["Spore Bearer", "Root Wraith", "Moss Hound"], "Canopy Brute"),
    roster("Greystone Lighthouse", Rgb::new(220, 200, 150), &["Lamplight Archer", "Salt-Crusted Husk"], "Lantern Knight"),
    roster("Ghost Ship", Rgb::new(110, 255, 200), &["Drowned Deckhand", "Bosun Flagellant", "Bilge Shade"], "Ghost Quartermaster"),
    roster("Oblivion Prison", Rgb::new(150, 140, 160), &["Shackled Penitent", "Cell Shade", "Forgotten Inmate"], "Iron Turnkey"),
    roster("Root Barrow", Rgb::new(120, 160, 90), &["Barrow Wight", "Rot Priest", "Mound Husk"], "Root Warden"),
    roster("Rotting Gardens", Rgb::new(180, 200, 80), &["Blight Gardener", "Bloom Sporeling", "Thorn Wraith"], "Compost Giant"),
    roster("Sunken Cathedral", Rgb::new(230, 220, 200), &["Drowned Cantor", "Pale Acolyte", "Choir Knight"], "Hymn Warden"),
    roster("Noirfer Mines", Rgb::new(140, 120, 100), &["Ore Golem", "Hollow Miner", "Tunnel Hound"], "Deep Shaft Golem"),
    roster("Clockwork Belfry", Rgb::new(220, 180, 100), &["Brass Sentinel", "Belfry Bolter"], "Great Gear Sentinel"),
    roster("Gilded Palace", Rgb::new(255, 215, 120), &["Gilded Cantor", "Palace Guard", "Golden Automaton"], "Queen's Champion"),
    roster("Necropolis of Aurelia", Rgb::new(160, 140, 220), &["Crypt Husk", "Grave Acolyte", "Tomb Shade", "Ossuary Archer"], "Crownless Guard"),
    roster("Ash Coliseum", Rgb::new(200, 150, 110), &["Arena Gladiator", "Pit Flagellant", "War Hound"], "Coliseum Champion"),
    roster("Vesper Manor", Rgb::new(200, 90, 130), &["Manor Shade", "Blood Servant", "Vesper Acolyte"], "Vesper Butler"),
    roster("High Star Observatory", Rgb::new(150, 170, 255), &["Star Cantor", "Void Shade"], "Fallen Star"),
    roster("Fang Abyss", Rgb::new(130, 100, 220), &["Abyss Spawn", "Fang Shade", "Abyss Hound"], "Abyssal Fang"),
    roster("Ember Trench", Rgb::new(255, 140, 60), &["Trench Golem", "Ember Hound", "Pyre Flagellant"], "Slag Titan"),
    roster("Ashen Underdark", Rgb::new(120, 90, 200), &["Starless Spawn", "Deep Shade", "Rimebound Dead", "Underforge Golem"], "Starless Herald"),
    roster("Iron Spire", Rgb::new(200, 200, 210), &["Spire Sentinel", "Forge Thrall", "Iron Knight"], "Forger's Hand"),
];

// -----------------------------------------------------------------------------
// Overworld monster camps (hotspots)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct CampSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub level: u32,
    pub count: usize,
    pub kinds: &'static [A],
    pub names: &'static [&'static str],
    pub tint: Rgb,
}

const fn camp(name: &'static str, u: f32, v: f32, level: u32, count: usize, kinds: &'static [A], names: &'static [&'static str], tint: Rgb) -> CampSpec {
    CampSpec { name, u, v, level, count, kinds, names, tint }
}

const BANDIT: Rgb = Rgb::new(170, 130, 100);
pub const CAMPS: &[CampSpec] = &[
    // Valley and the mountain foot.
    camp("Hollow Bandit Camp", 820.0, 520.0, 5, 4, &[A::HollowHusk, A::BoneCrossbowman], &["Valley Bandit", "Bandit Archer"], BANDIT),
    camp("Ash Hound Den", 1010.0, 700.0, 6, 4, &[A::AshHound], &["Valley Hound"], Rgb::new(150, 120, 110)),
    camp("Ransacked Farm", 700.0, 700.0, 7, 4, &[A::HollowHusk, A::BloodFlagellant], &["Famished Farmer", "Ash Zealot"], BANDIT),
    camp("Riverside Ambush", 1150.0, 700.0, 8, 4, &[A::BoneCrossbowman, A::HollowHusk], &["Reed Archer", "River Brigand"], BANDIT),
    camp("Highland Watchfire", 900.0, 350.0, 10, 4, &[A::BlackIronKnight, A::HollowHusk], &["Pass Deserter", "Highland Husk"], Rgb::new(150, 150, 170)),
    camp("Shepherd's Ruin", 1100.0, 420.0, 12, 4, &[A::AshHound, A::BloodFlagellant], &["Wild Hound", "Hermit Flagellant"], BANDIT),
    // Woods.
    camp("Sporing Glade", 420.0, 600.0, 11, 5, &[A::CanopySporeling, A::RootboundWraith], &["Glade Sporeling", "Bramble Wraith"], Rgb::new(140, 210, 110)),
    camp("Hanged Oak", 380.0, 800.0, 12, 4, &[A::RootboundWraith, A::ShadowStalker], &["Hanged Wraith", "Oak Shade"], Rgb::new(110, 150, 90)),
    camp("Poachers' Hide", 540.0, 760.0, 12, 4, &[A::BoneCrossbowman, A::AshHound], &["Poacher", "Poacher's Hound"], BANDIT),
    // Coast.
    camp("Wreckers' Beach", 340.0, 1060.0, 13, 5, &[A::HollowHusk, A::BloodFlagellant], &["Wrecker", "Tide Zealot"], Rgb::new(120, 170, 180)),
    camp("Gull Cliff Nest", 330.0, 1200.0, 14, 4, &[A::BoneCrossbowman, A::ShadowStalker], &["Cliff Archer", "Fog Shade"], Rgb::new(170, 190, 200)),
    // Marsh.
    camp("Leech Hollow", 500.0, 1250.0, 15, 5, &[A::PlagueAcolyte, A::RootboundWraith], &["Leech Priest", "Bog Wraith"], Rgb::new(150, 170, 80)),
    camp("Drowned Shrine", 360.0, 1380.0, 16, 4, &[A::PlagueAcolyte, A::HollowHusk], &["Shrine Acolyte", "Bog Husk"], Rgb::new(130, 160, 90)),
    camp("Fen Witch Circle", 600.0, 1380.0, 17, 5, &[A::PlagueAcolyte, A::CanopySporeling], &["Fen Witch", "Swamp Bloom"], Rgb::new(170, 200, 70)),
    // Lake shore.
    camp("Pilgrim Choir Ruins", 1180.0, 1000.0, 18, 4, &[A::CathedralCantor, A::PlagueAcolyte], &["Lost Cantor", "Lake Pilgrim"], Rgb::new(220, 210, 190)),
    camp("Fishers' Graves", 820.0, 1150.0, 18, 4, &[A::HollowHusk, A::BoneCrossbowman], &["Drowned Fisher", "Shore Archer"], Rgb::new(100, 140, 160)),
    // Iron plateau.
    camp("Broken Assembly Yard", 1560.0, 950.0, 20, 4, &[A::ClockworkSentinel], &["Rogue Sentinel"], Rgb::new(200, 170, 110)),
    camp("Slag Heap", 1800.0, 1080.0, 21, 4, &[A::ForgeGolem, A::AshHound], &["Slag Golem", "Furnace Hound"], Rgb::new(220, 130, 80)),
    camp("Iron Road Toll", 1620.0, 820.0, 20, 4, &[A::BlackIronKnight, A::BoneCrossbowman], &["Iron Tollman", "Toll Archer"], Rgb::new(160, 160, 170)),
    // Tundra.
    camp("Frozen Vanguard", 1560.0, 380.0, 18, 5, &[A::FrostRevenant, A::BlackIronKnight], &["Frozen Soldier", "Rime Knight"], Rgb::new(170, 210, 255)),
    camp("Glacier Grave", 1820.0, 300.0, 20, 4, &[A::FrostRevenant], &["Glacier Revenant"], Rgb::new(190, 220, 255)),
    camp("Snowblind Ridge", 1500.0, 250.0, 19, 4, &[A::FrostRevenant, A::AshHound], &["Snow Revenant", "White Wolf"], Rgb::new(220, 230, 240)),
    camp("Abyss Rift", 1450.0, 600.0, 20, 4, &[A::AbyssalStarborn, A::ShadowStalker], &["Rift Spawn", "Rift Shade"], Rgb::new(130, 100, 220)),
    // Ash lands.
    camp("Cinder Pack", 1400.0, 1550.0, 24, 5, &[A::AshHound, A::ForgeGolem], &["Cinder Hound", "Ember Golem"], Rgb::new(255, 140, 70)),
    camp("Obsidian Shrine", 1550.0, 1700.0, 26, 4, &[A::BloodFlagellant, A::ForgeGolem], &["Pyre Zealot", "Obsidian Golem"], Rgb::new(255, 110, 60)),
    camp("Ash Dunes Raiders", 1300.0, 1900.0, 27, 4, &[A::BlackIronKnight, A::AshHound], &["Ash Raider", "Dune Hound"], Rgb::new(200, 130, 90)),
    // Capital outskirts.
    camp("Fallen Checkpoint", 1100.0, 1450.0, 26, 4, &[A::BlackIronKnight, A::BoneCrossbowman], &["Crown Deserter", "Crown Archer"], Rgb::new(230, 200, 130)),
    camp("Beggars' Field", 800.0, 1450.0, 26, 5, &[A::HollowHusk, A::PlagueAcolyte], &["Gilded Beggar", "Plague Preacher"], Rgb::new(210, 190, 140)),
    camp("Southern Gallows", 950.0, 1700.0, 28, 4, &[A::BlackIronKnight, A::ShadowStalker], &["Gallows Knight", "Hangman's Shade"], Rgb::new(180, 170, 150)),
];

/// Dry, open camp centre near the spec point (world space), or `None` when flooded/built.
pub fn camp_center(c: &CampSpec) -> Option<Vec3> {
    use crate::game::open_world::OpenWorld;
    let w = ow();
    for k in 0..12 {
        let a = k as f32 * 2.4;
        let r = if k == 0 { 0.0 } else { 6.0 + k as f32 * 4.0 };
        let (u, v) = (c.u + a.cos() * r, c.v + a.sin() * r);
        if w.water_level_local(u, v).is_some() {
            continue;
        }
        let p2 = glam::Vec2::new(u, v);
        if w.sites().iter().any(|s| s.dist(p2) < s.margin + 8.0) {
            continue;
        }
        let h = w.height_local(u, v);
        // Reasonably flat.
        let slope = (w.height_local(u + 4.0, v) - h).abs().max((w.height_local(u, v + 4.0) - h).abs());
        if slope > 1.6 {
            continue;
        }
        return Some(OpenWorld::to_world(u, v, h));
    }
    None
}

pub fn camps() -> impl Iterator<Item = (&'static CampSpec, Vec3)> {
    static C: std::sync::OnceLock<Vec<(usize, Vec3)>> = std::sync::OnceLock::new();
    C.get_or_init(|| CAMPS.iter().enumerate().filter_map(|(i, c)| camp_center(c).map(|p| (i, p))).collect())
        .iter()
        .map(|&(i, p)| (&CAMPS[i], p))
}

fn build_camp(b: &mut WorldBuilder, (c, p): (&CampSpec, Vec3)) {
    let mut rng = kit::Rng::new(c.name);
    b.add_brazier_collided(p, true, Rgb::EMBER, 14.0, 1.6);
    let a0 = rng.f() * PI * 2.0;
    for k in 0..2 {
        let a = a0 + k as f32 * PI;
        let q = p + Vec3::new(a.cos() * 10.5, 0.0, a.sin() * 10.5);
        let q = Vec3::new(q.x, kit::ground(q.x, q.z), q.z);
        b.add_prop_box_collided("CampTent", build_market_stall(c.tint.scale(0.6), Rgb::new(140, 120, 90)), q, a + k as f32, 1.3, 2.6, 0.9);
    }
    for k in 0..3 {
        let a = rng.f() * PI * 2.0;
        let q = p + Vec3::new(a.cos() * 3.2, 0.0, a.sin() * 3.2);
        let q = Vec3::new(q.x, kit::ground(q.x, q.z), q.z);
        if k == 0 {
            b.add_prop_cyl_collided("CampBarrel", build_oak_barrel(0.9), q, 0.0, 0.36, 0.95);
        } else {
            b.push_mesh(build_wooden_crate(0.8), Mat4::from_translation(q) * Mat4::from_rotation_y(a), MASK_STATIC);
        }
    }
    b.push_mesh(
        build_hanging_banner(1.0, 2.2, c.tint.scale(0.7), Rgb::new(30, 24, 20)),
        Mat4::from_translation(p + Vec3::new(0.0, 0.0, -11.0) + Vec3::new(0.0, kit::ground(p.x, p.z - 11.0) - p.y + 2.4, 0.0)),
        MASK_STATIC,
    );
    b.locations.push(Location {
        name: c.name,
        min: p - Vec3::new(14.0, 8.0, 14.0),
        max: p + Vec3::new(14.0, 14.0, 14.0),
        levels: (c.level, c.level + 2),
    });
}

/// Camp monsters, placed on a ring around the campfire.
pub fn camp_enemies(out: &mut Vec<Enemy>) {
    for (c, p) in camps() {
        let mut rng = kit::Rng::new(c.name);
        for k in 0..c.count {
            let a = k as f32 / c.count as f32 * PI * 2.0 + rng.f() * 0.6;
            let r = 4.5 + rng.f() * 1.8;
            let (x, z) = (p.x + a.cos() * r, p.z + a.sin() * r);
            if ow().water_surface_at(x, z).is_some() {
                continue;
            }
            let pos = Vec3::new(x, kit::ground(x, z), z);
            let mut cyls = Vec::new();
            ow().colliders_near(x, z, 2.0, &mut cyls);
            if cyls.iter().any(|cy| cy.pushout_circle(pos.x, pos.y, pos.z, 0.7).is_some()) {
                continue; // a tree stands there
            }
            let ki = k % c.kinds.len();
            let e = Enemy::spawn_scaled(&format!("Camp{}_{}", c.name.replace(' ', ""), k), c.kinds[ki], zone_at(pos), pos, c.level, false)
                .with_variant(c.names[ki.min(c.names.len() - 1)], c.tint, 0.95 + rng.f() * 0.12, 1.0);
            out.push(e);
        }
    }
}

/// Exterior of a dungeon block: foundations down the slope, corner towers, buttresses,
/// banners by the door, and a dome or pitched roof by theme.
fn dress_dungeon(b: &mut WorldBuilder, plan: &DungeonPlan) {
    let s = plan.spec.cell;
    let (x0, z0) = (plan.gx0, plan.gz0);
    let (x1, z1) = (x0 + plan.cols as f32 * s, z0 + plan.rows as f32 * s);
    let (y, h) = (plan.pad.y, plan.spec.height);
    let wall = plan.spec.theme.wall;
    let mat = plan.spec.theme.wall_mat;
    let (cx, cz) = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
    // Foundations: the block never floats above the pad margin.
    let foot = 12.0;
    for (w, d, px, pz) in [(x1 - x0 + 2.0, 1.4, cx, z0), (x1 - x0 + 2.0, 1.4, cx, z1), (1.4, z1 - z0 + 2.0, x0, cz), (1.4, z1 - z0 + 2.0, x1, cz)] {
        b.push_mesh(build_wall_block(w, foot, d, wall.scale(0.7), mat), Mat4::from_translation(Vec3::new(px, y - foot, pz)), MASK_STATIC);
    }
    if matches!(plan.spec.name, "Frost Citadel" | "Ghost Ship" | "Ashcrown Fortress") {
        return;
    }
    // Gateway, parapet and plinth, or a rocky mound over the cave-like dungeons (which then
    // need no towers, buttresses or roof).
    if crate::game::world_dungeon_arch::exterior(b, plan) {
        return;
    }
    // Corner towers, set just outside the corners.
    let tr = (s * 0.2).clamp(1.8, 2.8);
    for &(px, pz, dx, dz) in &[(x0, z0, -1.0, -1.0), (x1, z0, 1.0, -1.0), (x0, z1, -1.0, 1.0), (x1, z1, 1.0, 1.0)] {
        let p = Vec3::new(px + dx * 1.2, y, pz + dz * 1.2);
        b.add_prop_cyl_collided("DungeonTower", build_castle_tower(tr, h + 5.0, wall.scale(1.05)), p, 0.0, tr, h + 5.0);
        b.static_lights.push(PointLight::new(p + Vec3::new(0.0, h + 6.0, 0.0), plan.spec.theme.light, 14.0, 1.0));
    }
    // Buttresses along the long walls (skipping the door).
    let door = plan.outside_entrance();
    let mut k = 1.0;
    while k * 12.0 < (x1 - x0) - 4.0 {
        for z in [z0 - 0.9, z1 + 0.9] {
            let p = Vec3::new(x0 + k * 12.0, y, z);
            if p.distance(door) > 5.5 {
                b.add_pillar_collided(p, 0.55, h + 1.5, wall.scale(0.9));
            }
        }
        k += 1.0;
    }
    let mut k = 1.0;
    while k * 12.0 < (z1 - z0) - 4.0 {
        for x in [x0 - 0.9, x1 + 0.9] {
            let p = Vec3::new(x, y, z0 + k * 12.0);
            if p.distance(door) > 5.5 {
                b.add_pillar_collided(p, 0.55, h + 1.5, wall.scale(0.9));
            }
        }
        k += 1.0;
    }
    // Banners flanking the door.
    let side = match plan.spec.entrance {
        Side::North | Side::South => Vec3::X,
        _ => Vec3::Z,
    };
    let inward = (plan.cells[plan.entrance].center - door).normalize_or_zero();
    for sgn in [-1.0f32, 1.0] {
        let p = door + inward * 2.2 + side * (sgn * 3.4) + Vec3::new(0.0, 2.2, 0.0);
        let yaw = if side == Vec3::X { 0.0 } else { FRAC_PI_2 };
        b.push_mesh(
            build_hanging_banner(1.2, 3.0, plan.spec.theme.light.scale(0.7), Rgb::new(40, 30, 26)),
            Mat4::from_translation(p) * Mat4::from_rotation_y(yaw),
            MASK_STATIC,
        );
    }
    // Roofs by theme.
    let top = y + h + 0.8;
    match plan.spec.name {
        "Sunken Cathedral" | "High Star Observatory" | "Gilded Palace" | "Canopy Hollow" => {
            let r = ((x1 - x0).min(z1 - z0) * 0.42).max(4.0);
            b.push_mesh(
                crate::engine::mesh_curves::build_dome_roof(Vec3::new(cx, top, cz), r, r * 0.7, 0.0, 8, 24, wall.scale(1.1), MAT_STONE),
                Mat4::IDENTITY,
                MASK_STATIC,
            );
        }
        "Vesper Manor" | "Oblivion Prison" | "Black Ford Fort" | "Noirfer Mines" | "Greystone Lighthouse" | "Ashenvale Cisterns" => {
            b.push_mesh(
                build_pitched_roof_and_details(x1 - x0 + 1.0, z1 - z0 + 1.0, 0.0, ((z1 - z0).min(x1 - x0) * 0.3).min(8.0), wall.scale(0.6), Rgb::new(70, 56, 44), plan.spec.name == "Vesper Manor", false),
                Mat4::from_translation(Vec3::new(cx, top, cz)),
                MASK_STATIC,
            );
        }
        _ => {}
    }
}

/// Quest of region NPC `npc`: (boss slot to defeat, reward, message).
pub fn npc_quest(npc: usize) -> Option<(usize, crate::game::loot::LootReward, &'static str)> {
    use crate::game::loot::LootReward as L;
    Some(match npc {
        16 => (7, L::Item(ItemId::AshenVial, 2), "Quest Completed! The cisterns run clean: Maren gives you 2 Ashen Vials."),
        17 => (9, L::Weapon(WeaponId::RepeatingCrossbow), "Quest Completed! The sluices flow again: Oswin gives you his Repeating Crossbow."),
        18 => (8, L::SmithingMat(crate::game::weapons::SmithingMaterial::IronShard, 6), "Quest Completed! The ford is free: Gerda forges you 6 Iron Shards."),
        19 => (12, L::Item(ItemId::BloodResin, 4), "Quest Completed! The spores wither: Pell brews you 4 Blood Resins."),
        20 => (13, L::Item(ItemId::LumenFlashbang, 4), "Quest Completed! The lantern shines true: Ysolde gives you 4 Lumen Flashbangs."),
        21 => (16, L::Armor(ArmorId::WeepingCryptRobes), "Quest Completed! The Root King sleeps: Hask gives you the Weeping Crypt Robes."),
        22 => (19, L::Weapon(WeaponId::SepulcherBreaker), "Quest Completed! The deep shaft is quiet: Brannoc gives you the Sepulcher Breaker."),
        23 => (20, L::SmithingMat(crate::game::weapons::SmithingMaterial::IronShard, 10), "Quest Completed! The bells are silent: Dagna gives you 10 Iron Shards."),
        24 => (21, L::Item(ItemId::AshenManaPhial, 3), "Quest Completed! The Gilded Queen falls: Celestine gives you 3 Mana Phials."),
        25 => (25, L::Weapon(WeaponId::CursedCenser), "Quest Completed! The Astronome wakes no more: Quill gives you the Cursed Censer."),
        26 => (14, L::Weapon(WeaponId::HuntersShortbow), "Quest Completed! The Drowned Captain is gone: Ferris gives you his Shortbow."),
        27 => (15, L::Item(ItemId::ThrowingDagger, 12), "Quest Completed! The Jailer is dead: Rook gives you 12 Throwing Daggers."),
        28 => (FIRST_FORGER_SLOT, L::AshBundle(50_000), "Quest Completed! The First Forger is unmade. The Last Forgehand bows: 50000 Ash."),
        _ => return None,
    })
}

/// NPCs of phases D-H (ids 16..=28): six barkeeps renting rooms, two smiths, and
/// townsfolk with a boss-hunting quest each (see [`npc_quest`]).
pub fn region_npcs() -> Vec<crate::game::npcs::NpcDef> {
    use crate::game::armors::CapeId;
    use crate::game::loot::LootReward as L;
    use crate::game::npcs::{NpcDef, ShopOffer as O};
    use crate::game::shields::ShieldId;
    use crate::game::weapons::SmithingMaterial as M;
    #[allow(clippy::too_many_arguments)]
    fn npc(
        id: usize,
        name: &'static str,
        title: &'static str,
        pos: Vec3,
        yaw: f32,
        cloak: Rgb,
        role: u8,
        level: u32,
        room: Option<usize>,
        drop: L,
        quest: &'static str,
        intro: &'static str,
        mid: &'static str,
        done: &'static str,
        hint: &'static str,
        offers: Vec<O>,
    ) -> NpcDef {
        NpcDef {
            id,
            name,
            title,
            zone: zone_at(pos),
            pos,
            yaw,
            cloak_color: cloak,
            role_style: role,
            combat_level: level,
            tavern_room_idx: room,
            death_drop: drop,
            quest_name: quest,
            dialogue_intro: intro,
            dialogue_mid: mid,
            dialogue_done: done,
            quest_hint: hint,
            offers,
        }
    }
    let room = |r: usize, cost: u32| O { label: "Rent Private Room (Unlock Tomb)", cost_ash: cost, reward: L::TavernRoomKey(r) };
    let towns = town_plans();
    let ash = &towns[0];
    let grey = &towns[1];
    let aur = &towns[4];
    let smith_a = ash.smithy.unwrap_or(ash.plaza) + Vec3::new(0.0, 0.0, 2.6);
    let smith_i = towns[3].smithy.unwrap_or(towns[3].plaza) + Vec3::new(0.0, 0.0, 2.6);
    let camp = Pad::named("Woodcutters' Camp");
    let base = Pad::named("Spire Base");
    vec![
        npc(16, "Maren", "Keeper of the Gilded Sheaf", keeper_pos(0, 0), 0.0, Rgb::new(150, 110, 60), 5, 14, Some(4),
            L::TavernRoomKey(4), "Water Under the Valley",
            "Welcome to Ashenvale, traveler! 120 Ash buys the room upstairs and the coffin tomb inside it.",
            "Something howls in the cisterns east of town. The wells taste of rust and blood since it woke.",
            "The water runs clean again. Drink, it's on the house!",
            "Defeat the Cistern Beast below Ashenvale, then speak with Maren.",
            vec![room(4, 120), O { label: "Ashen Vial x1", cost_ash: 420, reward: L::Item(ItemId::AshenVial, 1) },
                 O { label: "Pitch Firebomb x3", cost_ash: 120, reward: L::Item(ItemId::PitchFirebomb, 3) }]),
        npc(17, "Oswin", "Keeper of the Miller's Rest", keeper_pos(0, 1), 0.0, Rgb::new(90, 110, 70), 5, 14, Some(5),
            L::TavernRoomKey(5), "The Choked Sluices",
            "The Miller's Rest, best ale this side of the pass. Our room and its tomb are yours for 120 Ash.",
            "The aqueduct sluices to the south-west are choked by a many-headed thing. The mills stand still.",
            "Hear that? The wheels turn again! Take my old crossbow, I won't need it.",
            "Defeat the Hydra of the Sluices, then speak with Oswin.",
            vec![room(5, 120), O { label: "Throwing Dagger x6", cost_ash: 90, reward: L::Item(ItemId::ThrowingDagger, 6) },
                 O { label: "Traveler's Wool Cape", cost_ash: 240, reward: L::Cape(CapeId::TravelerWool) }]),
        npc(18, "Gerda", "Smith of Ashenvale", smith_a, PI, Rgb::new(110, 70, 50), 1, 16, None,
            L::SmithingMat(M::LargeIronShard, 2), "Steel for the Ford",
            "Need an edge? Gerda's anvil never cools. Bring Ash, take steel.",
            "The Lord of the Ford taxes every cart with blood. Black Ford Fort lies south-east, past the river.",
            "The carts roll again. Here, shards from the fort's own armory.",
            "Defeat the Lord of the Ford, then speak with Gerda.",
            vec![O { label: "Iron Shard x3", cost_ash: 300, reward: L::SmithingMat(M::IronShard, 3) },
                 O { label: "Large Iron Shard x1", cost_ash: 520, reward: L::SmithingMat(M::LargeIronShard, 1) },
                 O { label: "Shield: Ashwood Round Shield", cost_ash: 380, reward: L::Shield(ShieldId::AshwoodRoundShield) }]),
        npc(19, "Pell", "Herbalist of the Valley", ash.plaza + Vec3::new(3.0, 0.0, 2.4), -0.6, Rgb::new(96, 130, 70), 7, 12, None,
            L::Item(ItemId::BloodResin, 2), "Spores on the Wind",
            "Herbs, resins, poultices! The valley gives, if you know where to look.",
            "Spores drift from the World Tree in the west woods. Something in its hollow is breeding them.",
            "The air is sweet again. Take these resins, fresh-brewed.",
            "Defeat the Mother of Spores in the Canopy Hollow, then speak with Pell.",
            vec![O { label: "Blood Resin x2", cost_ash: 160, reward: L::Item(ItemId::BloodResin, 2) },
                 O { label: "Rime Resin x2", cost_ash: 160, reward: L::Item(ItemId::RimeResin, 2) }]),
        npc(20, "Ysolde", "Keeper of the Salt & Lantern", keeper_pos(1, 0), 0.0, Rgb::new(70, 90, 120), 5, 18, Some(6),
            L::TavernRoomKey(6), "The Dark Lighthouse",
            "Salt, smoke and a warm bed. Greystone's room costs 160 Ash, tomb included.",
            "The lighthouse went dark and its warden went mad. Ships break on the rocks every night.",
            "The lantern burns! Take these flashbangs, sailors swear by them.",
            "Defeat the Lantern Warden, then speak with Ysolde.",
            vec![room(6, 160), O { label: "Lumen Flashbang x2", cost_ash: 120, reward: L::Item(ItemId::LumenFlashbang, 2) }]),
        npc(21, "Hask", "Keeper of the Heron's Stilts", keeper_pos(2, 0), 0.0, Rgb::new(90, 100, 60), 5, 20, Some(7),
            L::TavernRoomKey(7), "Roots in the Barrow",
            "Mind the planks, the marsh eats the clumsy. Room's 180 Ash, tomb and all.",
            "The Root King stirs in the barrow south-west. His roots crack our stilts.",
            "The stilts hold! Here, robes from the old crypt-keepers.",
            "Defeat the Root King, then speak with Hask.",
            vec![room(7, 180), O { label: "Blood Resin x3", cost_ash: 220, reward: L::Item(ItemId::BloodResin, 3) }]),
        npc(22, "Brannoc", "Keeper of the Anvil & Ale", keeper_pos(3, 0), 0.0, Rgb::new(120, 80, 50), 5, 24, Some(8),
            L::TavernRoomKey(8), "The Deep Shaft",
            "Ironhearth's finest swill. A room with a tomb? 220 Ash.",
            "Malakor took the Noirfer mines. No ore, no forges, no Ironhearth.",
            "Ore carts rumble again! Take this hammer, the miners insisted.",
            "Defeat Malakor in the Noirfer Mines, then speak with Brannoc.",
            vec![room(8, 220), O { label: "Cinder Shard x2", cost_ash: 260, reward: L::Item(ItemId::CinderShard, 2) }]),
        npc(23, "Dagna", "Forgemistress of Ironhearth", smith_i, PI, Rgb::new(90, 80, 90), 1, 26, None,
            L::SmithingMat(M::BlackIronChunk, 3), "Silence the Bells",
            "My forge eats ore and spits out legends. Pay and pick.",
            "The Clockwork Belfry tolls every night. Ferrum winds its gears with stolen iron.",
            "Blessed silence. Take these shards, you earned them.",
            "Defeat Ferrum in the Clockwork Belfry, then speak with Dagna.",
            vec![O { label: "Large Iron Shard x2", cost_ash: 980, reward: L::SmithingMat(M::LargeIronShard, 2) },
                 O { label: "Black Iron Chunk x1", cost_ash: 1400, reward: L::SmithingMat(M::BlackIronChunk, 1) },
                 O { label: "Shield: Tower Greatshield", cost_ash: 2400, reward: L::Shield(ShieldId::TowerGreatshield) }]),
        npc(24, "Celestine", "Keeper of the Crown & Candle", keeper_pos(4, 0), 0.0, Rgb::new(170, 140, 70), 5, 30, Some(9),
            L::TavernRoomKey(9), "A Queen of Gold",
            "Aurelia's last honest inn. 300 Ash for the room and its tomb.",
            "The Gilded Queen rules the palace north of here. The capital rots under her gold.",
            "The palace bells ring for a funeral, not a coronation. Thank you.",
            "Defeat Aurelia in the Gilded Palace, then speak with Celestine.",
            vec![room(9, 300), O { label: "Ashen Mana Phial x1", cost_ash: 500, reward: L::Item(ItemId::AshenManaPhial, 1) }]),
        npc(25, "Quill", "Scholar of the Star Charts", aur.plaza + Vec3::new(-3.0, 0.0, 2.0), 0.6, Rgb::new(70, 80, 140), 2, 28, None,
            L::Item(ItemId::AshenManaPhial, 2), "The Dreaming Astronomer",
            "The stars are wrong, wanderer. The observatory on the northern heights saw it first.",
            "The Astronomer dreams the sky into new shapes. End the dream at the High Star Observatory.",
            "The constellations settle. Take my censer, it hums with starlight.",
            "Defeat the Dreaming Astronomer, then speak with Quill.",
            vec![O { label: "Ashen Mana Phial x1", cost_ash: 480, reward: L::Item(ItemId::AshenManaPhial, 1) },
                 O { label: "Radiant Light Cape", cost_ash: 1800, reward: L::Cape(CapeId::RadiantLight) }]),
        npc(26, "Ferris", "Woodcutter of the West Woods", camp.at(camp.cx() + 2.0, camp.cz() + 3.0), -1.2, Rgb::new(80, 100, 60), 4, 18, None,
            L::Weapon(WeaponId::HuntersShortbow), "The Drowned Captain",
            "Mind my logs. Folk say a ship of the dead sails the coast at dusk.",
            "The Drowned Captain's ship ran aground south of Greystone. My brother never came back from it.",
            "You found him? Then he can rest. Take my bow.",
            "Defeat the Drowned Captain on the Ghost Ship, then speak with Ferris.",
            vec![O { label: "Throwing Dagger x5", cost_ash: 80, reward: L::Item(ItemId::ThrowingDagger, 5) }]),
        npc(27, "Rook", "Smuggler of Greystone", grey.plaza + Vec3::new(-4.0, 0.0, 1.5), 0.8, Rgb::new(50, 50, 60), 8, 20, None,
            L::Item(ItemId::ThrowingDagger, 10), "Keys of the Oblivion Prison",
            "Psst. Want goods the Crown doesn't know about?",
            "The Jailer of the Oblivion Prison holds my crew. North of the hamlet, on the cliffs.",
            "The cells are open. My crew owes you, and so do I.",
            "Defeat the Jailer in the Oblivion Prison, then speak with Rook.",
            vec![O { label: "Pitch Firebomb x4", cost_ash: 150, reward: L::Item(ItemId::PitchFirebomb, 4) },
                 O { label: "Tidal Water Cape", cost_ash: 1100, reward: L::Cape(CapeId::TidalWater) }]),
        npc(28, "The Last Forgehand", "Keeper of the Spire Gate", { let (x, z) = (base.cx() + 5.5, base.z0 - 0.4); Vec3::new(x, kit::ground(x, z), z) }, PI, Rgb::new(150, 60, 30), 3, 40, None,
            L::Item(ItemId::CinderShard, 6), "The First Forger",
            "Two runes seal this lift: Frost from the Citadel, Ember from Ashcrown. Bring both down.",
            "The First Forger waits atop the Iron Spire. He made the world's iron. Unmake him.",
            "It is done. The forges of the world are free.",
            "Defeat Hivernelle and Ignis of Ashcrown, then the First Forger atop the Iron Spire.",
            vec![O { label: "Ashen Vial x1", cost_ash: 900, reward: L::Item(ItemId::AshenVial, 1) },
                 O { label: "Molten Magma Cape", cost_ash: 3200, reward: L::Cape(CapeId::MoltenMagma) }]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dungeon_plans_are_connected_and_have_arenas() {
        for plan in dungeon_plans() {
            assert!(plan.fog_edge.is_some(), "{} has no fog gate", plan.spec.name);
            assert_eq!(plan.cells.iter().filter(|c| c.arena).count(), 4, "{}", plan.spec.name);
            // BFS over links reaches every cell.
            let mut seen = vec![false; plan.cells.len()];
            let mut q = vec![plan.entrance];
            seen[plan.entrance] = true;
            while let Some(i) = q.pop() {
                for &n in &plan.cells[i].links {
                    if !seen[n] {
                        seen[n] = true;
                        q.push(n);
                    }
                }
            }
            assert!(seen.iter().all(|&s| s), "{} has unreachable cells", plan.spec.name);
        }
    }

    #[test]
    fn region_bosses_cover_every_slot_once() {
        let mut slots: Vec<usize> = DUNGEONS.iter().filter_map(|d| d.boss.map(|b| b.slot)).collect();
        slots.push(crate::game::world_manor::MANOR_BOSS_SLOT);
        slots.sort_unstable();
        let want: Vec<usize> = (FIRST_REGION_BOSS..FIRST_REGION_BOSS + slots.len()).collect();
        assert_eq!(slots, want);
        assert_eq!(FIRST_REGION_BOSS + slots.len(), crate::game::save::BOSS_COUNT);
    }

    use crate::game::world3d::World3D;

    /// Straight-leg walk with the real player movement and gravity. Panics when stuck.
    fn walk(world: &World3D, start: Vec3, pts: &[Vec3], label: &str) -> Vec3 {
        let unlocked = [false; crate::game::save::SHORTCUT_COUNT];
        let defeated = [false; crate::game::save::BOSS_COUNT];
        let dt = 1.0f32 / 60.0;
        let mut p = start;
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
                let (np, _z, _hit, walked_off) = world.move_actor_player(p, step, 0.4, &unlocked, &defeated, &[], t);
                p = np;
                match world.sample_ground_normal_range(p.x, p.y, p.z, -60.0, 0.82, &unlocked, &[], Some(t)) {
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
                    None => panic!("{label}: no ground under {p:?} (leg {wi})"),
                }
                t += dt;
                if d < best - 0.02 {
                    best = d;
                    stuck = 0;
                } else {
                    stuck += 1;
                    assert!(stuck < 240, "{label}: stuck at {p:?} heading to leg {wi} {goal:?}");
                }
            }
        }
        p
    }

    fn cell_path(plan: &DungeonPlan, to: usize) -> Vec<usize> {
        let mut prev = vec![usize::MAX; plan.cells.len()];
        let mut q = std::collections::VecDeque::from([plan.entrance]);
        prev[plan.entrance] = plan.entrance;
        while let Some(i) = q.pop_front() {
            for &n in &plan.cells[i].links {
                if prev[n] == usize::MAX && !plan.cells[n].arena {
                    prev[n] = i;
                    q.push_back(n);
                }
            }
        }
        let mut path = vec![to];
        let mut c = to;
        while c != plan.entrance {
            c = prev[c];
            path.push(c);
        }
        path.reverse();
        path
    }

    #[test]
    fn region_routes_are_walkable() {
        let world = World3D::build();
        for plan in dungeon_plans() {
            let label = plan.spec.name;
            let (maze, _) = plan.fog_edge.expect("fog edge");
            let mut start = plan.outside_entrance();
            if plan.spec.depth >= 0.0 {
                start.y = kit::ground(start.x, start.z).max(plan.pad.y);
            } else {
                start += Vec3::new(1.0, 0.0, 1.5);
            }
            let mut pts = Vec::new();
            let path = cell_path(plan, maze);
            pts.push(plan.cells[plan.entrance].center);
            for w in path.windows(2) {
                pts.push(plan.door_between(w[0], w[1]));
                pts.push(plan.cells[w[1]].center);
            }
            let end = walk(&world, start, &pts, label);
            assert!((end.y - plan.pad.y).abs() < 0.3, "{label}: ended at {end:?}");
            // The fog gate holds while its boss lives.
            let unlocked = [false; crate::game::save::SHORTCUT_COUNT];
            let alive = [false; crate::game::save::BOSS_COUNT];
            let (_, arena) = plan.fog_edge.unwrap();
            let door = plan.door_between(maze, arena);
            assert!(world.point_intersects_solid_wall(door, 0.4, &unlocked, &alive, &[]), "{label}: fog gate open");
        }
        // Every lift landing and tomb stands on a floor (no falling off spires or ships).
        let unlocked = [true; crate::game::save::SHORTCUT_COUNT];
        for sc in &world.shortcuts {
            if let Some((a, _, b, _)) = sc.lift_endpoints {
                for p in [a, b] {
                    let g = world.sample_ground_full(p.x, p.y + 0.5, p.z, &unlocked, &[]);
                    assert!(g.is_some_and(|(gy, _)| (gy - p.y).abs() < 0.6), "lift {} endpoint {p:?} floats: {g:?}", sc.name);
                }
            }
        }
        for t in &world.tombs {
            let p = t.stand_pos;
            let g = world.sample_ground_full(p.x, p.y + 0.5, p.z, &unlocked, &[]);
            assert!(g.is_some_and(|(gy, _)| (gy - p.y).abs() < 0.6), "tomb {} stand {p:?} floats: {g:?}", t.name);
        }
        // Taverns: from the plaza through the door to the bar.
        for (ti, tp) in town_plans().iter().enumerate() {
            for (k, &(x0, z0)) in tp.taverns.iter().enumerate() {
                let door = Vec3::new(x0 + TAVERN_W * 0.5, tp.pad.y, z0 + TAVERN_D);
                let bar = keeper_pos(ti, k) + Vec3::new(0.0, 0.0, 3.4);
                let start = Vec3::new(door.x, tp.pad.y, door.z + 3.0);
                walk(&world, start, &[door, door - Vec3::new(0.0, 0.0, 3.0), Vec3::new(bar.x, tp.pad.y, door.z - 3.0), bar], TOWNS[ti].name);
            }
        }
        // The Bridge of Cinders reaches Ashcrown, the Grand Viaduct the cathedral.
        let rim = Pad::named("Ashcrown Rim Gate");
        let ash = plan_named("Ashcrown Fortress");
        let end = walk(&world, rim.at(rim.cx(), rim.cz()), &[rim.at(rim.cx() + 7.0, rim.cz() + 7.0), ash.cells[ash.entrance].center], "Bridge of Cinders");
        assert!((end.y - ash.pad.y).abs() < 0.3, "bridge ended at {end:?}");
        let pier = Pad::named("Viaduct North Pier");
        let cat = plan_named("Sunken Cathedral");
        let end = walk(&world, pier.at(pier.cx(), pier.cz()), &[cat.cells[cat.entrance].center], "Grand Viaduct");
        assert!((end.y - cat.pad.y).abs() < 0.3, "viaduct ended at {end:?}");
    }

    #[test]
    fn underdark_is_dry() {
        let p = plan_named("Ashen Underdark");
        for c in &p.cells {
            let w = ow().water_surface_at(c.center.x, c.center.z);
            assert!(w.map_or(true, |(lv, _)| lv < p.pad.y - 1.0), "underdark cell under water {:?}", w);
        }
    }
}
