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

/// Hand-placed chests of the legacy zones.
pub const BASE_CHEST_COUNT: usize = 64;
/// Every chest: the legacy ones, then the open world's (see `world_treasure`).
pub const CHEST_COUNT: usize = BASE_CHEST_COUNT + crate::game::world_treasure::EXTRA_CHEST_COUNT;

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
    TavernRoomKey(usize),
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
            Self::TavernRoomKey(room_idx) => match room_idx {
                0 => "Cinder & Tankard Room Key (Unlocks Private Tomb)".to_string(),
                1 => "Drowned Anchor Room Key (Unlocks Private Tomb)".to_string(),
                3 => "Pilgrim's Refectory Room Key (Unlocks Private Tomb)".to_string(),
                4 => "Gilded Sheaf Room Key (Unlocks Private Tomb)".to_string(),
                5 => "Miller's Rest Room Key (Unlocks Private Tomb)".to_string(),
                6 => "Salt & Lantern Room Key (Unlocks Private Tomb)".to_string(),
                7 => "Heron's Stilts Room Key (Unlocks Private Tomb)".to_string(),
                8 => "Anvil & Ale Room Key (Unlocks Private Tomb)".to_string(),
                9 => "Crown & Candle Room Key (Unlocks Private Tomb)".to_string(),
                _ => "Brimstone Flagon Room Key (Unlocks Private Tomb)".to_string(),
            },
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
        // =====================================================================
        // TIER 1 STARTER ZONES (Lv 1–6): Strictly Common & Uncommon supplies!
        // =====================================================================
        // 0: Pantheon of the Reflecting Pool -> Starter Traveler Wool Cape + Firebombs
        WorldChest {
            id: 0,
            zone: ZoneId::AshenSanctuary,
            pos: Vec3::new(-4.8, 28.35, 3.2),
            yaw: 0.7,
            name: "Reflecting Pool Coffer",
            rarity: LootRarity::Common,
            reward: LootReward::Cape(CapeId::TravelerWool),
            bonus_reward: Some(LootReward::Item(ItemId::PitchFirebomb, 2)),
        },
        // 1: Alley of Torches -> Throwing Daggers + Iron Shard
        WorldChest {
            id: 1,
            zone: ZoneId::TorchProcessional,
            pos: Vec3::new(3.2, 28.0, 38.0),
            yaw: -1.57,
            name: "Processional Scout Chest",
            rarity: LootRarity::Common,
            reward: LootReward::Item(ItemId::ThrowingDagger, 6),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 1)),
        },
        // 2: Frostpeak Summit -> Starter Mana Phial + Modest Ash
        WorldChest {
            id: 2,
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(-4.5, 28.0, 102.5),
            yaw: 0.5,
            name: "Summit Pilgrim Chest",
            rarity: LootRarity::Common,
            reward: LootReward::Item(ItemId::AshenManaPhial, 1),
            bonus_reward: Some(LootReward::AshBundle(120)),
        },
        // 3: Frostpeak Summit -> Hunter's Shortbow (Starter Ranged)
        WorldChest {
            id: 3,
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(5.2, 28.0, 104.0),
            yaw: -0.6,
            name: "Hunter's Supply Chest",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Weapon(WeaponId::HuntersShortbow),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 2)),
        },
        // =====================================================================
        // TIER 2 EARLY OPEN WORLD (Lv 8–22): Common -> Uncommon (Boss Crypt = Rare)
        // =====================================================================
        // 4: Windswept Graveyard -> Parrying Misericorde + Throwing Daggers
        WorldChest {
            id: 4,
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(-8.2, 12.0, 179.0),
            yaw: 0.9,
            name: "Warden's Grave Chest",
            rarity: LootRarity::Common,
            reward: LootReward::Weapon(WeaponId::ParryingMisericorde),
            bonus_reward: Some(LootReward::Item(ItemId::ThrowingDagger, 4)),
        },
        // 5: Windswept Graveyard -> Crimson Knight Mantle + Pale Soul Bolt
        WorldChest {
            id: 5,
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(4.2, 12.0, 180.5),
            yaw: -0.8,
            name: "Knight's Strongbox",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Cape(CapeId::CrimsonMantle),
            bonus_reward: Some(LootReward::Spell(SpellId::PaleSoulBolt)),
        },
        // 6: Weeping Catacombs -> Spiked Bone Shield + Blood Resin
        WorldChest {
            id: 6,
            zone: ZoneId::WeepingCatacombs,
            pos: Vec3::new(64.5, 12.0, 180.0),
            yaw: -1.2,
            name: "Flagellant Scourge Chest",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Shield(ShieldId::SpikedBoneShield),
            bonus_reward: Some(LootReward::Item(ItemId::BloodResin, 2)),
        },
        // 7: Crypt Sanctum (Boss Syrith Lv 20!) -> Soul Greatsword Spell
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
        // =====================================================================
        // TIER 3 MID-EARLY REGIONS (Lv 22–36): Uncommon -> Rare
        // =====================================================================
        // 8: The Blighted Warrens -> Repeating Crossbow + Blood Resin
        WorldChest {
            id: 8,
            zone: ZoneId::BlightedHollow,
            pos: Vec3::new(35.0, 4.0, 238.5),
            yaw: -1.0,
            name: "Scholar's Hidden Trunk",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Weapon(WeaponId::RepeatingCrossbow),
            bonus_reward: Some(LootReward::Item(ItemId::BloodResin, 2)),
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
        // =====================================================================
        // TIER 4 MID-GAME LEGACY REGIONS (Lv 38–55): Rare Gear & Trick Weapons
        // =====================================================================
        // 10: Rust Cloister -> Saw Cleaver (Trick Weapon) + Volcanic Fireball
        WorldChest {
            id: 10,
            zone: ZoneId::RustCloister,
            pos: Vec3::new(-94.5, 12.0, 250.5),
            yaw: -1.3,
            name: "Kiln-Scorched Reliquary",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::SawCleaver),
            bonus_reward: Some(LootReward::Spell(SpellId::VolcanicFireball)),
        },
        // 11: Ossuary Span (Boss Malakor Lv 46!) -> Tombstone Hammer + Tower Greatshield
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
        // 12: Drowned Archive -> Comet Spear + Large Iron Shards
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
        // =====================================================================
        // TIER 5–7 LATE-MID & ENDGAME (Lv 56–120): Rare & Ultra-Rare Treasures!
        // =====================================================================
        // 13: Frostfang Abyss (Lv 62–72!) -> Frostfang Iceplate + Glacial Icepick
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
        // 14: Frostfang Abyss -> Frostwoven Fur Cape + Burial Scythe
        WorldChest {
            id: 14,
            zone: ZoneId::FrostfangAbyss,
            pos: Vec3::new(82.5, 24.0, 105.0),
            yaw: 1.1,
            name: "Rime Warden's Cache",
            rarity: LootRarity::Rare,
            reward: LootReward::Cape(CapeId::FrostwovenFur),
            bonus_reward: Some(LootReward::Weapon(WeaponId::BurialScythe)),
        },
        // 15: Obsidian Cinder Trench (Lv 68–78!) -> Cinder Flame Whip + Obsidian Kris
        WorldChest {
            id: 15,
            zone: ZoneId::CinderTrench,
            pos: Vec3::new(-110.5, -12.0, 100.0),
            yaw: -1.2,
            name: "Brazier Chain Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::CinderFlameWhip),
            bonus_reward: Some(LootReward::Weapon(WeaponId::ObsidianKris)),
        },
        // 16: Altar of Ash (Boss Vaelor Lv 90!) -> LEGENDARY Radiant Light Cape + Pale Ash Slab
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
        // 17: Grand Viaduct (Lv 56–64!) -> Black Iron Greatbow + Black Iron Chunks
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
        // 18: Sepulcher Nave (Lv 80–88!) -> Wrath of Ash + Lightning Spear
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
        // 19: Ashcrown Volcano Citadel (Lv 88–100!) -> LEGENDARY Scorched Fire Cape + Siege Arbalest
        WorldChest {
            id: 19,
            zone: ZoneId::CalderaCastle,
            pos: Vec3::new(-116.5, -8.0, 16.5),
            yaw: -1.2,
            name: "Caldera Sovereign Chest",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::ScorchedFire),
            bonus_reward: Some(LootReward::Weapon(WeaponId::VolcanicSiegeArbalest)),
        },
        // 20: Ashcrown Volcano Citadel -> Caldera Obsidian Plate + Magma Greatshield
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
        // 21: The Abyssal Gaol (Lv 105–120!) -> MYTHIC Oblivion Black-Hole Cape + Pale Abyssal Lash
        WorldChest {
            id: 21,
            zone: ZoneId::AbyssalGaol,
            pos: Vec3::new(-152.5, 12.0, 254.0),
            yaw: -1.2,
            name: "Event-Horizon Sarcophagus",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::OblivionVoid),
            bonus_reward: Some(LootReward::Weapon(WeaponId::PaleAbyssalLash)),
        },
        // 22: Pantheon East Trial Gauntlet Hall (past wall-to-wall spikes!) -> Uncommon starter shield + 180 Ash
        WorldChest {
            id: 22,
            zone: ZoneId::AshenSanctuary,
            pos: Vec3::new(38.0, 28.0, -34.2),
            yaw: 0.0,
            name: "Trial Gauntlet Reliquary",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Shield(ShieldId::AshwoodRoundShield),
            bonus_reward: Some(LootReward::AshBundle(180)),
        },
        // 23: Frostpeak West High Watchtower Peak -> Uncommon Talisman + Iron Shards
        WorldChest {
            id: 23,
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(-74.0, 34.0, 114.0),
            yaw: 1.57,
            name: "Watchtower Lookout Coffer",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Catalyst(CatalystId::EmberAshTalisman),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 2)),
        },
        // 24: Windswept Graveyard Hidden Crypt Cellar -> Uncommon Flame Combustion + Iron Shards
        WorldChest {
            id: 24,
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(-45.5, 6.0, 131.8),
            yaw: 0.0,
            name: "Cellar Ossuary Coffer",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Spell(SpellId::FlameCombustion),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::IronShard, 3)),
        },
        // 25: Sunken Basin West Bell-Tower Island Summit (Lv 26–34!) -> Tidal Water Cape + Iron Flesh Vow
        WorldChest {
            id: 25,
            zone: ZoneId::SunkenBasin,
            pos: Vec3::new(-197.5, 8.0, 196.0),
            yaw: 1.57,
            name: "Bell-Tower Sovereign Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Cape(CapeId::TidalWater),
            bonus_reward: Some(LootReward::Spell(SpellId::IronFleshVow)),
        },
        // 26: Weeping Catacombs Secret Deep Ossuary (behind Illusory Wall #6) -> Uncommon Thorned Blood Whip
        WorldChest {
            id: 26,
            zone: ZoneId::WeepingCatacombs,
            pos: Vec3::new(160.0, -4.0, 259.0),
            yaw: -1.57,
            name: "Sealed Ossuary Reliquary",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Weapon(WeaponId::ThornedBloodWhip),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 1)),
        },
        // 27: Blighted Hollow Secret Toxic Alchemist Vault (behind Illusory Wall #7) -> Rare Threaded Iron Cane
        WorldChest {
            id: 27,
            zone: ZoneId::BlightedHollow,
            pos: Vec3::new(67.0, -2.0, 321.0),
            yaw: 3.14,
            name: "Venom Alchemist Vault",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::ThreadedIronCane),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 2)),
        },
        // 28: Rust Cloister Upper East Belfry Catwalk (Lv 38–46!) -> Silver Crest Shield + Black Iron Chunk
        WorldChest {
            id: 28,
            zone: ZoneId::RustCloister,
            pos: Vec3::new(-48.0, 18.0, 282.5),
            yaw: -2.4,
            name: "Belfry Armory Strongbox",
            rarity: LootRarity::Rare,
            reward: LootReward::Shield(ShieldId::SilverCrestShield),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2)),
        },
        // 29: Drowned Archive Secret Forbidden Grimoire Vault (Lv 44–54!) -> Homing Crystal Orbs + Chunks
        WorldChest {
            id: 29,
            zone: ZoneId::SunkenVaults,
            pos: Vec3::new(226.0, 2.0, 187.0),
            yaw: -1.57,
            name: "Forbidden Grimoire Vault",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::HomingCrystalOrbs),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3)),
        },
        // 30: Ashcrown Volcano Citadel Secret Forgemaster Vault (Lv 88–100!) -> Molten Magma Cape + Chaos Lava Surge
        WorldChest {
            id: 30,
            zone: ZoneId::CalderaCastle,
            pos: Vec3::new(-56.0, 0.0, -25.0),
            yaw: -1.57,
            name: "Forgemaster's Caldera Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::MoltenMagma),
            bonus_reward: Some(LootReward::Spell(SpellId::ChaosLavaSurge)),
        },
        // 31: Abyssal Gaol Upper Warden's Catwalk (Lv 105–120!) -> Pale Ash Slab + 8000 Ash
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
        // =====================================================================
        // PHASE 5 CHESTS (#32..=63): Towns, Woods & 7 Interconnected Dungeons!
        // =====================================================================
        // 32-34: Ashenvale Town & Whispering Woods (Starter / Early — strictly Common/Uncommon!)
        WorldChest {
            id: 32,
            zone: ZoneId::AshenvaleTown,
            pos: Vec3::new(14.0, 12.0, 148.0),
            yaw: 3.14,
            name: "Ashenvale Market Crate",
            rarity: LootRarity::Common,
            reward: LootReward::AshBundle(120),
            bonus_reward: Some(LootReward::Item(ItemId::PitchFirebomb, 2)),
        },
        WorldChest {
            id: 33,
            zone: ZoneId::WhisperingWoods,
            pos: Vec3::new(56.0, 12.0, 148.0),
            yaw: 0.0,
            name: "Forester's Hollow Cache",
            rarity: LootRarity::Uncommon,
            reward: LootReward::SmithingMat(SmithingMaterial::IronShard, 2),
            bonus_reward: Some(LootReward::Item(ItemId::BloodResin, 2)),
        },
        WorldChest {
            id: 34,
            zone: ZoneId::WhisperingWoods,
            pos: Vec3::new(80.0, 12.0, 128.0),
            yaw: -1.57,
            name: "Bandit Ruin Strongbox",
            rarity: LootRarity::Uncommon,
            reward: LootReward::AshBundle(260),
            bonus_reward: Some(LootReward::Item(ItemId::ThrowingDagger, 5)),
        },
        // 35-38: Rootbound Barrow (Dungeon #10, Lv 10-16 -> Uncommon)
        WorldChest {
            id: 35,
            zone: ZoneId::RootboundBarrow,
            pos: Vec3::new(128.0, 6.0, 127.0),
            yaw: 3.14,
            name: "Rootbound Gallery Coffer",
            rarity: LootRarity::Uncommon,
            reward: LootReward::SmithingMat(SmithingMaterial::IronShard, 3),
            bonus_reward: Some(LootReward::AshBundle(320)),
        },
        WorldChest {
            id: 36,
            zone: ZoneId::RootboundBarrow,
            pos: Vec3::new(102.0, 2.0, 129.0),
            yaw: 0.0,
            name: "Burial Crypt Reliquary",
            rarity: LootRarity::Uncommon,
            reward: LootReward::Weapon(WeaponId::HuntersShortbow),
            bonus_reward: Some(LootReward::AshBundle(350)),
        },
        WorldChest {
            id: 37,
            zone: ZoneId::RootboundBarrow,
            pos: Vec3::new(120.0, 2.0, 146.0),
            yaw: -1.57,
            name: "Sexton's Sealed Chest",
            rarity: LootRarity::Uncommon,
            reward: LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 1),
            bonus_reward: Some(LootReward::Item(ItemId::LumenFlashbang, 2)),
        },
        WorldChest {
            id: 38,
            zone: ZoneId::RootboundBarrow,
            pos: Vec3::new(116.0, 6.0, 138.0),
            yaw: 3.14,
            name: "Gnarled Root Offering",
            rarity: LootRarity::Uncommon,
            reward: LootReward::AshBundle(420),
            bonus_reward: Some(LootReward::Item(ItemId::CinderResin, 2)),
        },
        // 39-42: Sunken Aqueduct & Cisterns (Dungeon #11, Lv 18-26 -> Uncommon / Rare)
        WorldChest {
            id: 39,
            zone: ZoneId::SunkenAqueduct,
            pos: Vec3::new(-60.0, 2.0, 144.0),
            yaw: 0.0,
            name: "Sluice-Keeper's Locker",
            rarity: LootRarity::Uncommon,
            reward: LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 2),
            bonus_reward: Some(LootReward::AshBundle(520)),
        },
        WorldChest {
            id: 40,
            zone: ZoneId::SunkenAqueduct,
            pos: Vec3::new(-44.0, 2.0, 144.0),
            yaw: 3.14,
            name: "Flooded Cistern Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::SacredHeal),
            bonus_reward: Some(LootReward::AshBundle(640)),
        },
        WorldChest {
            id: 41,
            zone: ZoneId::SunkenAqueduct,
            pos: Vec3::new(-10.0, 2.0, 144.0),
            yaw: 0.0,
            name: "Aqueduct Smuggler's Cache",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::RepeatingCrossbow),
            bonus_reward: Some(LootReward::Item(ItemId::PitchFirebomb, 3)),
        },
        WorldChest {
            id: 42,
            zone: ZoneId::SunkenAqueduct,
            pos: Vec3::new(14.0, 2.0, 142.0),
            yaw: -1.57,
            name: "Drain-Gate Armory Box",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 3),
            bonus_reward: Some(LootReward::AshBundle(750)),
        },
        // 43-47: Clockwork Spire & Belfry Apex (Dungeon #12, Lv 42-56 -> Rare)
        WorldChest {
            id: 43,
            zone: ZoneId::ClockworkSpire,
            pos: Vec3::new(-40.0, 14.0, 234.0),
            yaw: 0.0,
            name: "Pendulum Gear-Room Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 1),
            bonus_reward: Some(LootReward::AshBundle(1100)),
        },
        WorldChest {
            id: 44,
            zone: ZoneId::ClockworkSpire,
            pos: Vec3::new(-40.0, 22.0, 266.0),
            yaw: 3.14,
            name: "Rafter Artificer's Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::Shield(ShieldId::SilverCrestShield),
            bonus_reward: Some(LootReward::AshBundle(1300)),
        },
        WorldChest {
            id: 45,
            zone: ZoneId::ClockworkSpire,
            pos: Vec3::new(-60.0, 22.0, 234.0),
            yaw: 0.0,
            name: "Clockwork Machinist Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2),
            bonus_reward: Some(LootReward::Item(ItemId::CinderResin, 3)),
        },
        WorldChest {
            id: 46,
            zone: ZoneId::ClockworkSpire,
            pos: Vec3::new(-39.0, 30.0, 264.0),
            yaw: 3.14,
            name: "Belfry Sky-Cage Vault",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::SawCleaver),
            bonus_reward: Some(LootReward::AshBundle(1600)),
        },
        WorldChest {
            id: 47,
            zone: ZoneId::BelfryApex,
            pos: Vec3::new(-50.0, 42.0, 302.0),
            yaw: 3.14,
            name: "Ferrum's Sovereign Reliquary",
            rarity: LootRarity::UltraRare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3),
            bonus_reward: Some(LootReward::AshBundle(2600)),
        },
        // 48-51: Emerald Canopy Hollow (Dungeon #13, Lv 48-58 -> Rare)
        WorldChest {
            id: 48,
            zone: ZoneId::CanopyHollow,
            pos: Vec3::new(60.0, 12.0, 112.0),
            yaw: 0.0,
            name: "Upper Bough Cache",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2),
            bonus_reward: Some(LootReward::AshBundle(1400)),
        },
        WorldChest {
            id: 49,
            zone: ZoneId::CanopyHollow,
            pos: Vec3::new(60.0, 4.0, 90.0),
            yaw: 1.57,
            name: "Emerald Sap Reliquary",
            rarity: LootRarity::Rare,
            reward: LootReward::Spell(SpellId::CometSpear),
            bonus_reward: Some(LootReward::AshBundle(1600)),
        },
        WorldChest {
            id: 50,
            zone: ZoneId::CanopyHollow,
            pos: Vec3::new(78.0, -4.0, 110.0),
            yaw: -1.57,
            name: "Hollowed Heartwood Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::FrostpeakLongbow),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2)),
        },
        WorldChest {
            id: 51,
            zone: ZoneId::CanopyHollow,
            pos: Vec3::new(70.0, -14.0, 88.0),
            yaw: 0.0,
            name: "World-Tree Deep Root Vault",
            rarity: LootRarity::Rare,
            reward: LootReward::Armor(ArmorId::PaleScholarRobes),
            bonus_reward: Some(LootReward::AshBundle(2200)),
        },
        // 52-55: Blackiron Mines (Dungeon #14, Lv 58-68 -> Rare / UltraRare)
        WorldChest {
            id: 52,
            zone: ZoneId::BlackironMines,
            pos: Vec3::new(-42.0, 12.0, 114.0),
            yaw: 1.57,
            name: "Upper Shaft Ore Coffer",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2),
            bonus_reward: Some(LootReward::AshBundle(1900)),
        },
        WorldChest {
            id: 53,
            zone: ZoneId::BlackironMines,
            pos: Vec3::new(-24.0, 2.0, 86.0),
            yaw: -1.57,
            name: "Mid-Gallery Ore Seam Chest",
            rarity: LootRarity::Rare,
            reward: LootReward::Weapon(WeaponId::BlackIronGreatbow),
            bonus_reward: Some(LootReward::AshBundle(2400)),
        },
        WorldChest {
            id: 54,
            zone: ZoneId::BlackironMines,
            pos: Vec3::new(-42.0, -12.0, 114.0),
            yaw: 0.0,
            name: "Smelter Pit Strongbox",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3),
            bonus_reward: Some(LootReward::Item(ItemId::CinderResin, 3)),
        },
        WorldChest {
            id: 55,
            zone: ZoneId::BlackironMines,
            pos: Vec3::new(-24.0, -12.0, 90.0),
            yaw: -1.57,
            name: "Foreman's Obsidian Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Weapon(WeaponId::CinderFlameWhip),
            bonus_reward: Some(LootReward::AshBundle(3200)),
        },
        // 56-59: Sunken Cathedral & Aurelia Sanctum (Dungeon #15, Lv 74-92 -> Rare / UltraRare)
        WorldChest {
            id: 56,
            zone: ZoneId::SunkenCathedral,
            pos: Vec3::new(-90.0, -10.0, 184.0),
            yaw: -1.57,
            name: "Flooded Nave Reliquary",
            rarity: LootRarity::Rare,
            reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3),
            bonus_reward: Some(LootReward::AshBundle(3600)),
        },
        WorldChest {
            id: 57,
            zone: ZoneId::SunkenCathedral,
            pos: Vec3::new(-98.0, -4.0, 191.0),
            yaw: 0.0,
            name: "High Rafter Choir Coffer",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::RadiantLight),
            bonus_reward: Some(LootReward::AshBundle(4200)),
        },
        WorldChest {
            id: 58,
            zone: ZoneId::SunkenCathedral,
            pos: Vec3::new(-104.0, -10.0, 200.0),
            yaw: -1.57,
            name: "Sunken Cloister Strongbox",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Armor(ArmorId::FrostfangIceplate),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 3)),
        },
        WorldChest {
            id: 59,
            zone: ZoneId::AureliaSanctum,
            pos: Vec3::new(-160.0, -10.0, 192.0),
            yaw: 1.57,
            name: "Matriarch's Stained-Glass Vault",
            rarity: LootRarity::UltraRare,
            reward: LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1),
            bonus_reward: Some(LootReward::AshBundle(5500)),
        },
        // 60-63: The Ashen Underdark (Dungeon #16, Lv 100-120 -> UltraRare Endgame!)
        WorldChest {
            id: 60,
            zone: ZoneId::AshenUnderdark,
            pos: Vec3::new(-5.5, -22.0, 24.0),
            yaw: 1.57,
            name: "Starlight Monolith Coffer",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Weapon(WeaponId::PaleAbyssalLash),
            bonus_reward: Some(LootReward::AshBundle(6500)),
        },
        WorldChest {
            id: 61,
            zone: ZoneId::AshenUnderdark,
            pos: Vec3::new(5.5, -22.0, 24.0),
            yaw: -1.57,
            name: "Veiled Star-Vault Reliquary",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Cape(CapeId::OblivionVoid),
            bonus_reward: Some(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1)),
        },
        WorldChest {
            id: 62,
            zone: ZoneId::AshenUnderdark,
            pos: Vec3::new(-5.5, -22.0, 33.0),
            yaw: 0.0,
            name: "Deep Pantheon Sentinel Chest",
            rarity: LootRarity::UltraRare,
            reward: LootReward::Armor(ArmorId::CalderaObsidianPlate),
            bonus_reward: Some(LootReward::AshBundle(7500)),
        },
        WorldChest {
            id: 63,
            zone: ZoneId::AshenUnderdark,
            pos: Vec3::new(5.5, -22.0, 33.0),
            yaw: 0.0,
            name: "Abyssal Sovereign Treasury",
            rarity: LootRarity::UltraRare,
            reward: LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 2),
            bonus_reward: Some(LootReward::AshBundle(10000)),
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
        assert_eq!(chests.len(), BASE_CHEST_COUNT);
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
        // Starter zones must never contain Rare or UltraRare chests!
        for c in &chests {
            if matches!(
                c.zone,
                ZoneId::AshenSanctuary
                    | ZoneId::TorchProcessional
                    | ZoneId::FrostpeakOverlook
                    | ZoneId::AshenvaleTown
            ) {
                assert!(
                    matches!(c.rarity, LootRarity::Common | LootRarity::Uncommon),
                    "Starter chest {} in {:?} must be Common/Uncommon, got {:?}",
                    c.name,
                    c.zone,
                    c.rarity
                );
            }
        }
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
