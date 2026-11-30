//! 32 Physical 3D Treasure Chests across all 19 open-world zones and
//! rarity-tiered Enemy Loot Drop tables (`Common / Uncommon / Rare / Ultra-Rare`)
//! scaled by the player's Luck (`LCK`) Item Discovery rating.

use crate::engine::terminal::Rgb;
use crate::game::armors::{ArmorId, CapeId};
use crate::game::enemies::EnemyArchetype;
use crate::game::items::ItemId;
use crate::game::magic::SpellId;
use crate::game::shields::{CatalystId, ShieldId};
use crate::game::weapons::{SmithingMaterial, WeaponId};
use crate::game::world3d::ZoneId;
use glam::Vec3;

pub const CHEST_COUNT: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootRarity {
    Common,
    Uncommon,
    Rare,
    UltraRare,
}

impl LootRarity {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Common => "COMMON",
            Self::Uncommon => "UNCOMMON",
            Self::Rare => "RARE",
            Self::UltraRare => "ULTRA-RARE",
        }
    }

    pub const fn orb_color(self) -> Rgb {
        match self {
            Self::Common => Rgb::ASH,
            Self::Uncommon => Rgb::GOLD,
            Self::Rare => Rgb::PALE_FLAME,
            Self::UltraRare => Rgb::UMBRAL,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootReward {
    Weapon(WeaponId),
    Shield(ShieldId),
    Catalyst(CatalystId),
    Armor(ArmorId),
    Cape(CapeId),
    Spell(SpellId),
    Item(ItemId, u16),
    SmithingMat(SmithingMaterial, u32),
    AshBundle(u32),
}

impl LootReward {
    pub fn describe(self) -> String {
        match self {
            Self::Weapon(w) => format!("Weapon: {}", w.stats().name),
            Self::Shield(s) => format!("Shield: {}", s.stats().name),
            Self::Catalyst(c) => format!("Catalyst: {}", c.name()),
            Self::Armor(a) => format!("Armor Set: {}", a.stats().name),
            Self::Cape(c) => format!("Cape: {} ({})", c.stats().name, c.stats().rarity),
            Self::Spell(s) => format!("Spell: {}", s.stats().name),
            Self::Item(i, qty) => format!("{} x{}", i.name(), qty),
            Self::SmithingMat(m, qty) => format!("{} x{}", m.label(), qty),
            Self::AshBundle(amt) => format!("{} Ash", amt),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorldChest {
    pub id: usize,
    pub zone: ZoneId,
    pub pos: Vec3,
    pub yaw: f32,
    pub name: &'static str,
    pub rarity: LootRarity,
    pub reward: LootReward,
    pub bonus_reward: Option<LootReward>,
}

#[derive(Debug, Clone)]
pub struct WorldDrop {
    pub pos: Vec3,
    pub zone: ZoneId,
    pub rarity: LootRarity,
    pub reward: LootReward,
    pub label: String,
    pub age_sec: f32,
}

/// Builds all 22 physical 3D Treasure Chests positioned cleanly on walkable plazas
/// across all 19 open-world zones (holding Legendary Capes, Trick Weapons, Whips,
/// Shields, Ranged Weapons, Spells, Shiny Armor Sets, and Pale Ash Slabs).
pub fn build_world_chests() -> Vec<WorldChest> {
    vec![
        // 0: Pantheon of the Reflecting Pool -> Tidal Water Cape (right beside the mirror water!)
        WorldChest {
            id: 0,
            zone: ZoneId::AshenSanctuary,
            pos: Vec3::new(-4.8, 28.35, 3.2),
            yaw: 0.7,
            name: "Reflecting Pool Coffer",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::TidalWater),
            bonus_reward: Some(LootReward::Cape(CapeId::TravelerWool)),
        },
        // 1: Alley of Torches -> Hunter's Shortbow (Light Ranged)
        WorldChest {
            id: 1,
            zone: ZoneId::TorchProcessional,
            pos: Vec3::new(3.2, 28.0, 38.0),
            yaw: -1.57,
            name: "Processional Scout Chest",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Weapon(WeaponId::HuntersShortbow),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 2)),
        },
        // 2: Frostpeak Summit -> Frostwoven Fur Cape
        WorldChest {
            id: 2,
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(-4.5, 28.0, 102.5),
            yaw: 0.5,
            name: "Summit Pilgrim Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Cape(CapeId::FrostwovenFur),
            bonus_reward: Some(LootReward::Item(ItemId::AshenManaPhial, 1)),
        },
        // 3: Frostpeak Summit -> Saw Cleaver (Bloodborne Trick Weapon!)
        WorldChest {
            id: 3,
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(5.2, 28.0, 104.0),
            yaw: -0.6,
            name: "Hunter's Reliquary Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::SawCleaver),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 2)),
        },
        // 4: Windswept Graveyard -> Crimson Knight Mantle
        WorldChest {
            id: 4,
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(-8.2, 12.0, 179.0),
            yaw: 0.9,
            name: "Warden's Grave Chest",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Cape(CapeId::CrimsonMantle),
            bonus_reward: Some(LootReward::Weapon(WeaponId::ParryingMisericorde)),
        },
        // 5: Windswept Graveyard -> Silver Crest Shield (gleaming RT shield!)
        WorldChest {
            id: 5,
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(4.2, 12.0, 180.5),
            yaw: -0.8,
            name: "Knight's Silver Strongbox",
            rarity: LootRarity::Rare,
            reward: LootReward::Shield(ShieldId::SilverCrestShield),
            bonus_reward: Some(LootReward::Spell(SpellId::PaleSoulBolt)),
        },
        // 6: Weeping Catacombs -> Thorned Blood Whip
        WorldChest {
            id: 6,
            zone: ZoneId::WeepingCatacombs,
            pos: Vec3::new(64.5, 12.0, 180.0),
            yaw: -1.2,
            name: "Flagellant Scourge Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::ThornedBloodWhip),
            bonus_reward: Some(LootReward::Shield(ShieldId::SpikedBoneShield)),
        },
        // 7: Crypt Sanctum -> Soul Greatsword Spell
        WorldChest {
            id: 7,
            zone: ZoneId::CryptSanctum,
            pos: Vec3::new(81.5, 2.0, 236.0),
            yaw: -1.5,
            name: "Umbral Matron Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::SoulGreatsword),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 2)),
        },
        // 8: The Blighted Warrens -> Threaded Iron Cane (Trick Weapon!)
        WorldChest {
            id: 8,
            zone: ZoneId::BlightedHollow,
            pos: Vec3::new(35.0, 4.0, 238.5),
            yaw: -1.0,
            name: "Scholar's Hidden Trunk",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::ThreadedIronCane),
            bonus_reward: Some(LootReward::Weapon(WeaponId::RepeatingCrossbow)),
        },
        // 9: Sunken Basin -> Pale Scholar Robes + Pale Glint Staff
        WorldChest {
            id: 9,
            zone: ZoneId::SunkenBasin,
            pos: Vec3::new(-94.0, 2.35, 196.0),
            yaw: -1.1,
            name: "Flooded Archive Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Armor(ArmorId::PaleScholarRobes),
            bonus_reward: Some(LootReward::Catalyst(CatalystId::PaleGlintStaff)),
        },
        // 10: Rust Cloister -> LEGENDARY Scorched Fire Cape (STILL ON FIRE + RT LIGHT!)
        WorldChest {
            id: 10,
            zone: ZoneId::RustCloister,
            pos: Vec3::new(-94.5, 12.0, 250.5),
            yaw: -1.3,
            name: "Kiln-Scorched Reliquary",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::ScorchedFire),
            bonus_reward: Some(LootReward::Spell(SpellId::VolcanicFireball)),
        },
        // 11: Ossuary Span -> Tombstone Hammer (Kirkhammer Trick Weapon!)
        WorldChest {
            id: 11,
            zone: ZoneId::OssuarySpan,
            pos: Vec3::new(-94.5, 16.0, 304.5),
            yaw: -1.4,
            name: "Inquisitor's Monolith Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::TombstoneHammer),
            bonus_reward: Some(LootReward::Shield(ShieldId::TowerGreatshield)),
        },
        // 12: Drowned Archive (Sunken Vaults) -> Comet Spear + Homing Crystal Orbs
        WorldChest {
            id: 12,
            zone: ZoneId::SunkenVaults,
            pos: Vec3::new(121.0, 12.0, 184.5),
            yaw: -1.2,
            name: "Starlight Archive Vault",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::CometSpear),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 3)),
        },
        // 13: Frostfang Abyss -> Gleaming Mirror Frostfang Iceplate!
        WorldChest {
            id: 13,
            zone: ZoneId::FrostfangAbyss,
            pos: Vec3::new(89.5, 24.0, 104.5),
            yaw: -1.2,
            name: "Glacial Mirror Armory Chest",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Armor(ArmorId::FrostfangIceplate),
            bonus_reward: Some(LootReward::Weapon(WeaponId::GlacialIcepick)),
        },
        // 14: Frostfang Abyss -> Burial Scythe (Trick Weapon!) + Frostpeak Longbow
        WorldChest {
            id: 14,
            zone: ZoneId::FrostfangAbyss,
            pos: Vec3::new(82.5, 24.0, 105.0),
            yaw: 1.1,
            name: "Rime Warden's Cache",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::BurialScythe),
            bonus_reward: Some(LootReward::Weapon(WeaponId::FrostpeakLongbow)),
        },
        // 15: Obsidian Cinder Trench -> Cinder Flame Whip (Blazing RT Light Whip!)
        WorldChest {
            id: 15,
            zone: ZoneId::CinderTrench,
            pos: Vec3::new(-110.5, -12.0, 100.0),
            yaw: -1.2,
            name: "Brazier Chain Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::CinderFlameWhip),
            bonus_reward: Some(LootReward::Spell(SpellId::FlameWhip)),
        },
        // 16: Altar of Ash -> LEGENDARY Radiant Light Cape (Illuminates dark caves!)
        WorldChest {
            id: 16,
            zone: ZoneId::AltarOfAsh,
            pos: Vec3::new(-8.5, 16.0, 331.5),
            yaw: -1.0,
            name: "Reliquary of First Dawn",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::RadiantLight),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1)),
        },
        // 17: Grand Viaduct -> Black Iron Greatbow (Heavy Siege Bow!)
        WorldChest {
            id: 17,
            zone: ZoneId::GrandViaduct,
            pos: Vec3::new(-8.2, 12.0, 263.0),
            yaw: -1.4,
            name: "Viaduct Siege Arsenal",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::BlackIronGreatbow),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2)),
        },
        // 18: Sepulcher Nave -> Wrath of Ash + Lightning Spear
        WorldChest {
            id: 18,
            zone: ZoneId::SepulcherNave,
            pos: Vec3::new(-8.5, 12.0, 284.5),
            yaw: -1.3,
            name: "High Templar Reliquary",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::WrathOfAsh),
            bonus_reward: Some(LootReward::Spell(SpellId::LightningSpear)),
        },
        // 19: Ashcrown Volcano Citadel -> LEGENDARY Molten Magma Cape!
        WorldChest {
            id: 19,
            zone: ZoneId::CalderaCastle,
            pos: Vec3::new(-116.5, -8.0, 16.5),
            yaw: -1.2,
            name: "Caldera Sovereign Chest",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::MoltenMagma),
            bonus_reward: Some(LootReward::Weapon(WeaponId::VolcanicSiegeArbalest)),
        },
        // 20: Ashcrown Volcano Citadel -> Caldera Obsidian Plate + Magma Greatshield!
        WorldChest {
            id: 20,
            zone: ZoneId::CalderaCastle,
            pos: Vec3::new(-124.0, -8.0, 16.5),
            yaw: 1.2,
            name: "Obsidian Crucible Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Armor(ArmorId::CalderaObsidianPlate),
            bonus_reward: Some(LootReward::Shield(ShieldId::ObsidianCalderaGreatshield)),
        },
        // 21: The Abyssal Gaol -> MYTHIC Oblivion Black-Hole Cape + Pale Ash Slab!
        WorldChest {
            id: 21,
            zone: ZoneId::AbyssalGaol,
            pos: Vec3::new(-152.5, 12.0, 254.0),
            yaw: -1.2,
            name: "Event-Horizon Sarcophagus",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::OblivionVoid),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1)),
        },
        // 22: Pantheon East Trial Gauntlet Hall (past the 3 early explorer traps!)
        WorldChest {
            id: 22,
            zone: ZoneId::AshenSanctuary,
            pos: Vec3::new(38.0, 28.0, -34.2),
            yaw: 0.0,
            name: "Trial Gauntlet Reliquary",
            rarity: LootRarity::Rare,
            reward: LootReward::Shield(ShieldId::AshwoodRoundShield),
            bonus_reward: Some(LootReward::AshBundle(600)),
        },
        // 23: Frostpeak West High Watchtower Peak
        WorldChest {
            id: 23,
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(-74.0, 34.0, 114.0),
            yaw: 1.57,
            name: "Watchtower Lookout Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Catalyst(CatalystId::EmberAshTalisman),
            bonus_reward: Some(LootReward::Spell(SpellId::SacredHeal)),
        },
        // 24: Windswept Graveyard Hidden Crypt Cellar
        WorldChest {
            id: 24,
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(-45.5, 6.0, 131.8),
            yaw: 0.0,
            name: "Cellar Ossuary Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::FlameCombustion),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 4)),
        },
        // 25: Sunken Basin West Bell-Tower Island Summit
        WorldChest {
            id: 25,
            zone: ZoneId::SunkenBasin,
            pos: Vec3::new(-197.5, 8.0, 196.0),
            yaw: 1.57,
            name: "Bell-Tower Sovereign Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::IronFleshVow),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 3)),
        },
        // 26: Weeping Catacombs Secret Deep Ossuary Reliquary (behind Illusory Wall #6!)
        WorldChest {
            id: 26,
            zone: ZoneId::WeepingCatacombs,
            pos: Vec3::new(160.0, -4.0, 259.0),
            yaw: -1.57,
            name: "Sealed Ossuary Reliquary",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Weapon(WeaponId::ObsidianKris),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 3)),
        },
        // 27: Blighted Hollow Secret Toxic Alchemist Vault (behind Illusory Wall #7!)
        WorldChest {
            id: 27,
            zone: ZoneId::BlightedHollow,
            pos: Vec3::new(67.0, -2.0, 321.0),
            yaw: 3.14,
            name: "Venom Alchemist Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Weapon(WeaponId::PaleAbyssalLash),
            bonus_reward: Some(LootReward::Item(ItemId::BloodResin, 3)),
        },
        // 28: Rust Cloister Upper East Belfry Catwalk
        WorldChest {
            id: 28,
            zone: ZoneId::RustCloister,
            pos: Vec3::new(-48.0, 18.0, 282.5),
            yaw: -2.4,
            name: "Belfry Armory Strongbox",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3),
            bonus_reward: Some(LootReward::AshBundle(2500)),
        },
        // 29: Drowned Archive Secret Forbidden Grimoire Vault (behind Illusory Wall #8!)
        WorldChest {
            id: 29,
            zone: ZoneId::SunkenVaults,
            pos: Vec3::new(226.0, 2.0, 187.0),
            yaw: -1.57,
            name: "Forbidden Grimoire Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Spell(SpellId::HomingCrystalOrbs),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3)),
        },
        // 30: Ashcrown Volcano Citadel Secret Forgemaster Vault (behind Illusory Wall #9!)
        WorldChest {
            id: 30,
            zone: ZoneId::CalderaCastle,
            pos: Vec3::new(-56.0, 0.0, -25.0),
            yaw: -1.57,
            name: "Forgemaster's Caldera Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Spell(SpellId::ChaosLavaSurge),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1)),
        },
        // 31: Abyssal Gaol Upper Warden's Catwalk overlooking Executioner's Deep Pit
        WorldChest {
            id: 31,
            zone: ZoneId::AbyssalGaol,
            pos: Vec3::new(-206.0, 4.0, 244.0),
            yaw: -1.57,
            name: "Executioner's Warden Chest",
            rarity: LootRarity::UltraRare,
            reward: LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1),
            bonus_reward: Some(LootReward::AshBundle(8000)),
        },
    ]
}

/// Deterministic fast hash in `[0.0, 1.0)` for rarity-tiered enemy loot drop rolls.
#[inline]
fn loot_hash01(seed: u64) -> f32 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    ((x >> 40) as f32) / ((1u32 << 24) as f32)
}

/// Rolls an enemy loot drop scaled by `discovery` (100 base + LCK bonus).
/// Higher-level zones & tougher enemy archetypes drop higher smithing tiers and Ultra-Rare chase gear!
pub fn roll_enemy_loot_drop(
    archetype: EnemyArchetype,
    zone: ZoneId,
    discovery: u32,
    seed: u64,
) -> Option<(LootRarity, LootReward, String)> {
    let disc_mult = (discovery.max(50) as f32 / 100.0).clamp(0.5, 3.0);
    let r = loot_hash01(seed);
    let r_pick = loot_hash01(seed.wrapping_mul(31).wrapping_add(17));
    let (min_lv, _) = zone.recommended_level();

    // Bosses always guarantee a high-tier smithing drop in addition to their unique weapon!
    if archetype.is_boss() {
        let reward = if min_lv >= 25 {
            LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1)
        } else if min_lv >= 14 {
            LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2)
        } else {
            LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 2)
        };
        let label = format!("[ULTRA-RARE] {}", reward.describe());
        return Some((LootRarity::UltraRare, reward, label));
    }

    // Ultra-Rare chase drop (2.2% base * discovery multiplier!)
    let ultra_chance = (0.022 * disc_mult).min(0.12);
    if r < ultra_chance {
        let reward = if min_lv >= 22 {
            match (r_pick * 4.0) as u32 {
                0 => LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1),
                1 => LootReward::Weapon(WeaponId::ObsidianKris),
                2 => LootReward::Weapon(WeaponId::PaleAbyssalLash),
                _ => LootReward::Spell(SpellId::ChaosLavaSurge),
            }
        } else if min_lv >= 12 {
            match (r_pick * 3.0) as u32 {
                0 => LootReward::Weapon(WeaponId::GlacialIcepick),
                1 => LootReward::Spell(SpellId::IronFleshVow),
                _ => LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2),
            }
        } else {
            match (r_pick * 3.0) as u32 {
                0 => LootReward::Weapon(WeaponId::ParryingMisericorde),
                1 => LootReward::Shield(ShieldId::SpikedBoneShield),
                _ => LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 2),
            }
        };
        let label = format!("[ULTRA-RARE] {}", reward.describe());
        return Some((LootRarity::UltraRare, reward, label));
    }

    // Rare drop (6.0% base * discovery multiplier)
    let rare_chance = ultra_chance + (0.060 * disc_mult).min(0.22);
    if r < rare_chance {
        let reward = if min_lv >= 18 {
            LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 1)
        } else if min_lv >= 8 {
            LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 1)
        } else {
            LootReward::SmithingMat(SmithingMaterial::IronShard, 2)
        };
        let label = format!("[RARE] {}", reward.describe());
        return Some((LootRarity::Rare, reward, label));
    }

    // Uncommon drop (16% base * discovery multiplier)
    let unc_chance = rare_chance + (0.16 * disc_mult).min(0.32);
    if r < unc_chance {
        let reward = match (r_pick * 4.0) as u32 {
            0 => LootReward::Item(ItemId::LumenFlashbang, 1),
            1 => LootReward::Item(ItemId::CinderResin, 1),
            2 => LootReward::Item(ItemId::BloodResin, 1),
            _ => LootReward::SmithingMat(SmithingMaterial::IronShard, 1),
        };
        let label = format!("[UNCOMMON] {}", reward.describe());
        return Some((LootRarity::Uncommon, reward, label));
    }

    // Common drop (36% base)
    if r < unc_chance + 0.36 {
        let reward = match (r_pick * 3.0) as u32 {
            0 => LootReward::Item(ItemId::ThrowingDagger, 3),
            1 => LootReward::Item(ItemId::PitchFirebomb, 1),
            _ => LootReward::Item(ItemId::CinderShard, 1),
        };
        let label = format!("[COMMON] {}", reward.describe());
        return Some((LootRarity::Common, reward, label));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_32_chests_are_valid_ascii_and_cover_legendary_capes() {
        let chests = build_world_chests();
        assert_eq!(chests.len(), CHEST_COUNT);
        let mut capes = Vec::new();
        for (i, c) in chests.iter().enumerate() {
            assert_eq!(c.id, i);
            assert!(c.name.is_ascii() && !c.name.is_empty());
            assert!(c.pos.is_finite());
            if let LootReward::Cape(cid) = c.reward {
                capes.push(cid);
            }
        }
        assert!(capes.contains(&CapeId::TidalWater));
        assert!(capes.contains(&CapeId::ScorchedFire));
        assert!(capes.contains(&CapeId::RadiantLight));
        assert!(capes.contains(&CapeId::MoltenMagma));
        assert!(capes.contains(&CapeId::OblivionVoid));
    }

    #[test]
    fn higher_item_discovery_increases_rare_and_ultra_rare_drop_rates() {
        let mut rare_low = 0usize;
        let mut rare_high = 0usize;
        for seed in 0..2000u64 {
            if let Some((rar, _, _)) =
                roll_enemy_loot_drop(EnemyArchetype::BlackIronKnight, ZoneId::CalderaCastle, 100, seed)
            {
                if matches!(rar, LootRarity::Rare | LootRarity::UltraRare) {
                    rare_low += 1;
                }
            }
            if let Some((rar, _, _)) =
                roll_enemy_loot_drop(EnemyArchetype::BlackIronKnight, ZoneId::CalderaCastle, 250, seed)
            {
                if matches!(rar, LootRarity::Rare | LootRarity::UltraRare) {
                    rare_high += 1;
                }
            }
        }
        assert!(
            rare_high > rare_low * 2,
            "High LCK discovery must significantly boost Rare/Ultra-Rare drops: low={} high={}",
            rare_low,
            rare_high
        );
    }
}
