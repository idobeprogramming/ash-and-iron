//! 16 Physical 3D NPCs across the Pantheon, Frostpeak, 3 Living Towns/Taverns,
//! Whispering Woods, Sunken Basin, Graveyard, and Cinder Trench.
//!
//! Classic Souls-like NPC Rules:
//! - All NPCs start friendly.
//! - Attacking an NPC 1–3 times triggers spoken warning barks without turning hostile.
//! - Attacking an NPC > 3 times turns them permanently hostile (full Souls combat AI).
//! - If an NPC dies, they drop their signature gear/key and NEVER respawn.

use crate::engine::terminal::Rgb;
use crate::game::armors::CapeId;
use crate::game::items::ItemId;
use crate::game::loot::LootReward;
use crate::game::magic::SpellId;
use crate::game::shields::{CatalystId, ShieldId};
use crate::game::weapons::{SmithingMaterial, WeaponId};
use crate::game::world3d::ZoneId;
use glam::Vec3;

pub const NPC_COUNT: usize = crate::game::world_quests::FIRST_EXTRA_NPC + crate::game::world_quests::EXTRA_NPC_COUNT;

#[derive(Debug, Clone, Copy)]
pub struct ShopOffer {
    pub label: &'static str,
    pub cost_ash: u32,
    pub reward: LootReward,
}

#[derive(Debug, Clone)]
pub struct NpcDef {
    pub id: usize,
    pub name: &'static str,
    pub title: &'static str,
    pub zone: ZoneId,
    pub pos: Vec3,
    pub yaw: f32,
    pub cloak_color: Rgb,
    /// 0=Keeper, 1=Blacksmith, 2=Scholar, 3=CalderaKnight, 4=Hunter,
    /// 5=Barkeep, 6=Cleric, 7=Herbalist, 8=Smuggler
    pub role_style: u8,
    pub combat_level: u32,
    pub tavern_room_idx: Option<usize>,
    pub death_drop: LootReward,
    pub quest_name: &'static str,
    pub dialogue_intro: &'static str,
    pub dialogue_mid: &'static str,
    pub dialogue_done: &'static str,
    pub quest_hint: &'static str,
    pub offers: Vec<ShopOffer>,
}

/// Builds all 15 physical 3D NPCs placed cleanly on verified walkable plazas & tavern floors.
pub fn build_world_npcs() -> Vec<NpcDef> {
    let mut v = vec![
        // 0: Veyra, Keeper of the Reflecting Pool (Pantheon starting hub!)
        NpcDef {
            id: 0,
            name: "Veyra",
            title: "Keeper of the Reflecting Pool",
            zone: ZoneId::AshenSanctuary,
            pos: Vec3::new(4.8, 28.35, 3.0),
            yaw: -2.4,
            cloak_color: Rgb::PALE_FLAME,
            role_style: 0,
            combat_level: 16,
            tavern_room_idx: None,
            death_drop: LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1),
            quest_name: "Echoes of the Four Crowns",
            dialogue_intro: "Walk the Alley of Torches to Frostpeak Summit. Below lies Ashenvale Crossroads and its tavern -- and four Lords beyond.",
            dialogue_mid: "Two Crowns have fallen. Take these forged shards and press toward Ashcrown Volcano Citadel and the Altar of Ash.",
            dialogue_done: "All Four Crowns rest silent. Accept this Pale Ash Slab -- the Pantheon's waters reflect a true Sovereign.",
            quest_hint: "Defeat 2 Bosses for Stage II, and all 4 Bosses for Stage III.",
            offers: vec![
                ShopOffer { label: "Lumen Flashbang x2", cost_ash: 120, reward: LootReward::Item(ItemId::LumenFlashbang, 2) },
                ShopOffer { label: "Pitch Firebomb x2", cost_ash: 90, reward: LootReward::Item(ItemId::PitchFirebomb, 2) },
                ShopOffer { label: "Blood Resin x1", cost_ash: 150, reward: LootReward::Item(ItemId::BloodResin, 1) },
                ShopOffer { label: "Cinder Resin x1", cost_ash: 150, reward: LootReward::Item(ItemId::CinderResin, 1) },
                ShopOffer { label: "Rime Resin x1", cost_ash: 150, reward: LootReward::Item(ItemId::RimeResin, 1) },
                ShopOffer { label: "Traveler's Wool Cape", cost_ash: 250, reward: LootReward::Cape(CapeId::TravelerWool) },
                ShopOffer { label: "Crimson Knight Mantle", cost_ash: 450, reward: LootReward::Cape(CapeId::CrimsonMantle) },
            ],
        },
        // 1: Doran, Forgemaster of Frostpeak
        NpcDef {
            id: 1,
            name: "Doran",
            title: "Forgemaster of Frostpeak",
            zone: ZoneId::FrostpeakOverlook,
            pos: Vec3::new(-3.2, 28.0, 96.5),
            yaw: 0.6,
            cloak_color: Rgb::EMBER,
            role_style: 1,
            combat_level: 18,
            tavern_room_idx: None,
            death_drop: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2),
            quest_name: "Temper of the Kiln",
            dialogue_intro: "Fine steel sings in cold mountain air! Temper a weapon to +3 or crush Malakor on Ossuary Span and I'll share my masterwork.",
            dialogue_mid: "Good swing on that blade! Here -- take these Large Iron Shards and my Ash Cleaver. Bring down Malakor next!",
            dialogue_done: "Malakor's kiln hammer is silenced! Take my Black Iron Chunks and Tower Greatshield, blacksmith to blacksmith.",
            quest_hint: "Temper any weapon to +3 (Stage II), then slay Boss Malakor (Stage III).",
            offers: vec![
                ShopOffer { label: "Iron Shard x1", cost_ash: 160, reward: LootReward::SmithingMat(SmithingMaterial::IronShard, 1) },
                ShopOffer { label: "Large Iron Shard x1", cost_ash: 480, reward: LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 1) },
                ShopOffer { label: "Black Iron Chunk x1", cost_ash: 1200, reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 1) },
                ShopOffer { label: "Ashwood Round Shield", cost_ash: 320, reward: LootReward::Shield(ShieldId::AshwoodRoundShield) },
                ShopOffer { label: "Iron Kite Shield", cost_ash: 550, reward: LootReward::Shield(ShieldId::IronKiteShield) },
                ShopOffer { label: "Rusted Claymore", cost_ash: 600, reward: LootReward::Weapon(WeaponId::RustedClaymore) },
            ],
        },
        // 2: Selen, Drowned Archive Scholar
        NpcDef {
            id: 2,
            name: "Selen",
            title: "Drowned Archive Scholar",
            zone: ZoneId::SunkenBasin,
            pos: Vec3::new(-94.2, 2.35, 190.5),
            yaw: 2.6,
            cloak_color: Rgb::PALE_FLAME,
            role_style: 2,
            combat_level: 20,
            tavern_room_idx: None,
            death_drop: LootReward::Catalyst(CatalystId::PaleGlintStaff),
            quest_name: "Starlight Beneath the Flood",
            dialogue_intro: "Hold your casting focus [G] to overcharge spells into blinding brilliance! Slay Syrith in the Crypt Sanctum so I may study her umbral glass.",
            dialogue_mid: "Syrith's shadow veil is broken! Accept this Pale Glint Staff and Homing Crystal Orbs.",
            dialogue_done: "You have mastered the drowned starlight. Take Comet Spear and this Pale Ash Slab -- may your rays never dim.",
            quest_hint: "Slay Boss Syrith (Stage II), then defeat Vaelor or reach INT/FTH 18 (Stage III).",
            offers: vec![
                ShopOffer { label: "Spell: Pale Soul Bolt", cost_ash: 300, reward: LootReward::Spell(SpellId::PaleSoulBolt) },
                ShopOffer { label: "Spell: Soul Greatsword", cost_ash: 650, reward: LootReward::Spell(SpellId::SoulGreatsword) },
                ShopOffer { label: "Spell: Homing Crystal Orbs", cost_ash: 550, reward: LootReward::Spell(SpellId::HomingCrystalOrbs) },
                ShopOffer { label: "Spell: Volcanic Fireball", cost_ash: 450, reward: LootReward::Spell(SpellId::VolcanicFireball) },
                ShopOffer { label: "Spell: Flame Combustion", cost_ash: 380, reward: LootReward::Spell(SpellId::FlameCombustion) },
                ShopOffer { label: "Spell: Sacred Heal", cost_ash: 400, reward: LootReward::Spell(SpellId::SacredHeal) },
                ShopOffer { label: "Spell: Lightning Spear", cost_ash: 600, reward: LootReward::Spell(SpellId::LightningSpear) },
                ShopOffer { label: "Spell: Iron Flesh Vow", cost_ash: 550, reward: LootReward::Spell(SpellId::IronFleshVow) },
                ShopOffer { label: "Catalyst: Pale Glint Staff", cost_ash: 450, reward: LootReward::Catalyst(CatalystId::PaleGlintStaff) },
                ShopOffer { label: "Catalyst: Ember Ash Talisman", cost_ash: 450, reward: LootReward::Catalyst(CatalystId::EmberAshTalisman) },
            ],
        },
        // 3: Kael, Caldera Oath-Knight
        NpcDef {
            id: 3,
            name: "Kael",
            title: "Caldera Oath-Knight",
            zone: ZoneId::CinderTrench,
            pos: Vec3::new(-110.2, -12.0, 95.5),
            yaw: 2.5,
            cloak_color: Rgb::EMBER,
            role_style: 3,
            combat_level: 28,
            tavern_room_idx: None,
            death_drop: LootReward::Shield(ShieldId::ObsidianCalderaGreatshield),
            quest_name: "Crown of the Volcano",
            dialogue_intro: "Beyond the lava bridge rises Ashcrown Volcano Citadel. Lord Ignis waits on the Caldera Throne -- only high-level warriors survive.",
            dialogue_mid: "Take these Cinder Resins and steel your shield. Cross the obsidian span and topple the Caldera Sovereign!",
            dialogue_done: "Ignis has fallen! The volcano bows to you. Take Chaos Lava Surge, a Pale Ash Slab, and 3500 Ash!",
            quest_hint: "Speak to accept the oath (Stage II), then slay Boss Ignis in Caldera Throne (Stage III).",
            offers: vec![
                ShopOffer { label: "Weapon: Obsidian Kris", cost_ash: 950, reward: LootReward::Weapon(WeaponId::ObsidianKris) },
                ShopOffer { label: "Weapon: Cinder Flame Whip", cost_ash: 1100, reward: LootReward::Weapon(WeaponId::CinderFlameWhip) },
                ShopOffer { label: "Shield: Obsidian Caldera Greatshield", cost_ash: 1800, reward: LootReward::Shield(ShieldId::ObsidianCalderaGreatshield) },
                ShopOffer { label: "Black Iron Chunk x1", cost_ash: 1200, reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 1) },
            ],
        },
        // 4: Marrow, Hunter of Smoke Phantoms
        NpcDef {
            id: 4,
            name: "Marrow",
            title: "Hunter of the Abyssal Gaol",
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(-1.5, 12.0, 174.5),
            yaw: 0.2,
            cloak_color: Rgb::UMBRAL,
            role_style: 4,
            combat_level: 22,
            tavern_room_idx: None,
            death_drop: LootReward::Weapon(WeaponId::SawCleaver),
            quest_name: "Hunt of the Smoke Phantoms",
            dialogue_intro: "Dark Spirit Invaders condense from crimson smoke in the deep dungeons. Press [T] mid-combo with a Trick Weapon to break them!",
            dialogue_mid: "You felled your first smoke phantom! Take this Bloodletting Dirk and 500 Ash. Hunt three phantoms for my rarest prize.",
            dialogue_done: "Three phantoms banished back to the void! Accept the Pale Abyssal Lash and the Oblivion Black-Hole Cape!",
            quest_hint: "Slay 1 Invading NPC (Stage II), then slay 3+ Invading NPCs (Stage III).",
            offers: vec![
                ShopOffer { label: "Trick: Saw Cleaver", cost_ash: 750, reward: LootReward::Weapon(WeaponId::SawCleaver) },
                ShopOffer { label: "Trick: Threaded Iron Cane", cost_ash: 900, reward: LootReward::Weapon(WeaponId::ThreadedIronCane) },
                ShopOffer { label: "Bow: Hunter's Shortbow", cost_ash: 420, reward: LootReward::Weapon(WeaponId::HuntersShortbow) },
                ShopOffer { label: "Bow: Repeating Crossbow", cost_ash: 680, reward: LootReward::Weapon(WeaponId::RepeatingCrossbow) },
                ShopOffer { label: "Throwing Dagger x5", cost_ash: 80, reward: LootReward::Item(ItemId::ThrowingDagger, 5) },
            ],
        },
        // 5: Bram, Barkeep of The Cinder & Tankard (Ashenvale Crossroads Tavern!)
        NpcDef {
            id: 5,
            name: "Bram",
            title: "Barkeep of The Cinder & Tankard",
            zone: ZoneId::AshenvaleTown,
            pos: Vec3::new(9.5, 12.0, 136.5),
            yaw: std::f32::consts::PI,
            cloak_color: Rgb::new(148, 86, 46),
            role_style: 5,
            combat_level: 14,
            tavern_room_idx: Some(0),
            death_drop: LootReward::TavernRoomKey(0),
            quest_name: "Ale & Warm Beds",
            dialogue_intro: "Welcome to The Cinder & Tankard! Warm hearth, cold ale, and a locked private room with an Iron Spike Tomb for 250 Ash.",
            dialogue_mid: "The room is yours whenever you need rest. Watch for crumbling floors in the catacombs east of town!",
            dialogue_done: "A legend drinks at my bar! Raise a tankard to Ashenvale!",
            quest_hint: "Pay 250 Ash to unlock the Private Tavern Room & its Iron Spike Tomb.",
            offers: vec![
                ShopOffer { label: "Rent Private Room (Unlock Tomb)", cost_ash: 250, reward: LootReward::TavernRoomKey(0) },
                ShopOffer { label: "Pitch Firebomb x3", cost_ash: 110, reward: LootReward::Item(ItemId::PitchFirebomb, 3) },
                ShopOffer { label: "Lumen Flashbang x2", cost_ash: 130, reward: LootReward::Item(ItemId::LumenFlashbang, 2) },
                ShopOffer { label: "Cinder Resin x1", cost_ash: 140, reward: LootReward::Item(ItemId::CinderResin, 1) },
            ],
        },
        // 6: Garrick, Weary Sun-Knight (Seated inside The Cinder & Tankard)
        NpcDef {
            id: 6,
            name: "Garrick",
            title: "Weary Sun-Knight",
            zone: ZoneId::AshenvaleTown,
            pos: Vec3::new(6.0, 12.0, 132.5),
            yaw: 0.8,
            cloak_color: Rgb::GOLD,
            role_style: 3,
            combat_level: 18,
            tavern_room_idx: None,
            death_drop: LootReward::Weapon(WeaponId::RustedClaymore),
            quest_name: "Toast to the Fallen",
            dialogue_intro: "Hah! Another wanderer off Frostpeak! Try climbing the tavern ivy or jumping off the cart to reach our belltower pole.",
            dialogue_mid: "Still breathing? Good! Climb the chain-nets in Rust Cloister and watch out for the tripwires.",
            dialogue_done: "You've outlasted half the knights I ever drank with. Cheers!",
            quest_hint: "Speak with Garrick for traversal & dungeon rumors.",
            offers: vec![
                ShopOffer { label: "Iron Shard x2", cost_ash: 300, reward: LootReward::SmithingMat(SmithingMaterial::IronShard, 2) },
                ShopOffer { label: "Throwing Dagger x6", cost_ash: 90, reward: LootReward::Item(ItemId::ThrowingDagger, 6) },
            ],
        },
        // 7: Mira, Ashenvale Herbalist (Market Stall)
        NpcDef {
            id: 7,
            name: "Mira",
            title: "Ashenvale Herbalist",
            zone: ZoneId::AshenvaleTown,
            pos: Vec3::new(-9.5, 12.0, 146.5),
            yaw: 1.5,
            cloak_color: Rgb::new(56, 122, 64),
            role_style: 7,
            combat_level: 10,
            tavern_room_idx: None,
            death_drop: LootReward::Item(ItemId::BloodResin, 3),
            quest_name: "Roots of Whispering Woods",
            dialogue_intro: "Fresh resins and herbs gathered along the stone bridge to Whispering Woods! Stock up before descending into the crypts.",
            dialogue_mid: "The mist is thick in the woods tonight -- carry a firebomb or two.",
            dialogue_done: "May the pale blossoms guard your footsteps.",
            quest_hint: "Browse Mira's market stall for resins & consumables.",
            offers: vec![
                ShopOffer { label: "Blood Resin x2", cost_ash: 260, reward: LootReward::Item(ItemId::BloodResin, 2) },
                ShopOffer { label: "Rime Resin x2", cost_ash: 260, reward: LootReward::Item(ItemId::RimeResin, 2) },
                ShopOffer { label: "Cinder Resin x2", cost_ash: 260, reward: LootReward::Item(ItemId::CinderResin, 2) },
            ],
        },
        // 8: Brother Aldous, Chapel of the Pale Ember (Ashenvale Crossroads)
        NpcDef {
            id: 8,
            name: "Aldous",
            title: "Chapel Keeper of the Pale Ember",
            zone: ZoneId::AshenvaleTown,
            pos: Vec3::new(-9.0, 12.0, 130.5),
            yaw: 0.0,
            cloak_color: Rgb::PALE_FLAME,
            role_style: 6,
            combat_level: 15,
            tavern_room_idx: None,
            death_drop: LootReward::Spell(SpellId::SacredHeal),
            quest_name: "Vigil of the Chapel",
            dialogue_intro: "Peace be upon you, wanderer. Strike no friend in anger -- even the gentlest soul will defend themselves after three blows.",
            dialogue_mid: "Keep your faith bright when crossing the Sunken Basin.",
            dialogue_done: "The Pale Ember shines brightly within you.",
            quest_hint: "Learn sacred miracles and talismans from Brother Aldous.",
            offers: vec![
                ShopOffer { label: "Spell: Sacred Heal", cost_ash: 360, reward: LootReward::Spell(SpellId::SacredHeal) },
                ShopOffer { label: "Spell: Iron Flesh Vow", cost_ash: 520, reward: LootReward::Spell(SpellId::IronFleshVow) },
                ShopOffer { label: "Catalyst: Ember Ash Talisman", cost_ash: 420, reward: LootReward::Catalyst(CatalystId::EmberAshTalisman) },
            ],
        },
        // 9: Vesper, The Cartographer (Inside The Cinder & Tankard)
        NpcDef {
            id: 9,
            name: "Vesper",
            title: "Cartographer of the Ash",
            zone: ZoneId::AshenvaleTown,
            pos: Vec3::new(5.5, 12.0, 136.5),
            yaw: -0.6,
            cloak_color: Rgb::new(72, 92, 146),
            role_style: 2,
            combat_level: 14,
            tavern_room_idx: None,
            death_drop: LootReward::Cape(CapeId::TravelerWool),
            quest_name: "Charting the Intertwined World",
            dialogue_intro: "Every valley loops back if you look closely: Ashenvale's bridge leads to Whispering Woods, and Mirewatch guards Sunken Basin.",
            dialogue_mid: "Found any illusory walls yet? Strike suspicious stonework or roll right through!",
            dialogue_done: "My atlas is complete thanks to your travels.",
            quest_hint: "Trade with Vesper for explorer gear and shards.",
            offers: vec![
                ShopOffer { label: "Traveler's Wool Cape", cost_ash: 220, reward: LootReward::Cape(CapeId::TravelerWool) },
                ShopOffer { label: "Large Iron Shard x1", cost_ash: 460, reward: LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 1) },
            ],
        },
        // 10: Fenn, Barkeep of The Drowned Anchor (Mirewatch Landing!)
        NpcDef {
            id: 10,
            name: "Fenn",
            title: "Barkeep of The Drowned Anchor",
            zone: ZoneId::MirewatchHamlet,
            pos: Vec3::new(-88.2, 2.35, 137.2),
            yaw: 0.0,
            cloak_color: Rgb::new(48, 102, 118),
            role_style: 5,
            combat_level: 19,
            tavern_room_idx: Some(1),
            death_drop: LootReward::TavernRoomKey(1),
            quest_name: "Dry Bunk Over Deep Water",
            dialogue_intro: "Mind the wet planks! For 600 Ash I'll unlock our dry back room with a private Iron Spike Tomb overlooking Sunken Basin.",
            dialogue_mid: "The room's yours. Mind the weeping willows and the swaying bridge out to Bell Island.",
            dialogue_done: "Best customer Mirewatch has seen in ten winters!",
            quest_hint: "Pay 600 Ash to unlock The Drowned Anchor's Private Room & Tomb.",
            offers: vec![
                ShopOffer { label: "Rent Private Room (Unlock Tomb)", cost_ash: 600, reward: LootReward::TavernRoomKey(1) },
                ShopOffer { label: "Rime Resin x2", cost_ash: 250, reward: LootReward::Item(ItemId::RimeResin, 2) },
                ShopOffer { label: "Lumen Flashbang x3", cost_ash: 170, reward: LootReward::Item(ItemId::LumenFlashbang, 3) },
            ],
        },
        // 11: Tamsin, Mirewatch Smuggler (Mirewatch Landing Docks)
        NpcDef {
            id: 11,
            name: "Tamsin",
            title: "Mirewatch Dock Smuggler",
            zone: ZoneId::MirewatchHamlet,
            pos: Vec3::new(-98.0, 2.35, 148.0),
            yaw: 0.8,
            cloak_color: Rgb::UMBRAL,
            role_style: 8,
            combat_level: 20,
            tavern_room_idx: None,
            death_drop: LootReward::Weapon(WeaponId::RepeatingCrossbow),
            quest_name: "Contraband of the Basin",
            dialogue_intro: "Keep your voice low. Need bolts, knives, or a fast trick blade for Rust Cloister? I don't ask where you got the Ash.",
            dialogue_mid: "Slide down the dock pole if trouble follows you off the roof.",
            dialogue_done: "Pleasure doing shadowy business with you.",
            quest_hint: "Buy ranged weapons and throwing knives from Tamsin.",
            offers: vec![
                ShopOffer { label: "Bow: Repeating Crossbow", cost_ash: 640, reward: LootReward::Weapon(WeaponId::RepeatingCrossbow) },
                ShopOffer { label: "Throwing Dagger x8", cost_ash: 110, reward: LootReward::Item(ItemId::ThrowingDagger, 8) },
                ShopOffer { label: "Blood Resin x2", cost_ash: 260, reward: LootReward::Item(ItemId::BloodResin, 2) },
            ],
        },
        // 12: Krag, Barkeep of The Brimstone Flagon (Ironhearth Outpost!)
        NpcDef {
            id: 12,
            name: "Krag",
            title: "Barkeep of The Brimstone Flagon",
            zone: ZoneId::IronhearthCamp,
            pos: Vec3::new(-60.0, -12.0, 82.0),
            yaw: -std::f32::consts::FRAC_PI_2,
            cloak_color: Rgb::EMBER,
            role_style: 5,
            combat_level: 28,
            tavern_room_idx: Some(2),
            death_drop: LootReward::TavernRoomKey(2),
            quest_name: "Shelter at the Caldera's Edge",
            dialogue_intro: "Last bar before Ashcrown Volcano Citadel! Pay 1200 Ash for our iron-doored back room and its private Iron Spike Tomb.",
            dialogue_mid: "Rest up before crossing the magma causeway -- Ignis shows no mercy.",
            dialogue_done: "You survived the Caldera! Drinks are on the house!",
            quest_hint: "Pay 1200 Ash to unlock The Brimstone Flagon's Private Room & Tomb.",
            offers: vec![
                ShopOffer { label: "Rent Private Room (Unlock Tomb)", cost_ash: 1200, reward: LootReward::TavernRoomKey(2) },
                ShopOffer { label: "Black Iron Chunk x1", cost_ash: 1150, reward: LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 1) },
                ShopOffer { label: "Cinder Resin x3", cost_ash: 380, reward: LootReward::Item(ItemId::CinderResin, 3) },
            ],
        },
        // 13: Ser Isolde, Oathsworn of Whispering Woods
        NpcDef {
            id: 13,
            name: "Isolde",
            title: "Oathsworn of Whispering Woods",
            zone: ZoneId::WhisperingWoods,
            pos: Vec3::new(56.0, 12.0, 138.0),
            yaw: -1.4,
            cloak_color: Rgb::new(62, 128, 86),
            role_style: 3,
            combat_level: 16,
            tavern_room_idx: None,
            death_drop: LootReward::Shield(ShieldId::IronKiteShield),
            quest_name: "Watch of the Ancient Canopy",
            dialogue_intro: "These ancient oaks remember when Ashcrown was still green. Climb the ivy ruins to test your footing, wanderer.",
            dialogue_mid: "Take heed of the crumbling stones beyond the camp.",
            dialogue_done: "The Whispering Woods salute your blade.",
            quest_hint: "Trade with Ser Isolde in Whispering Woods.",
            offers: vec![
                ShopOffer { label: "Shield: Iron Kite Shield", cost_ash: 520, reward: LootReward::Shield(ShieldId::IronKiteShield) },
                ShopOffer { label: "Large Iron Shard x1", cost_ash: 460, reward: LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 1) },
            ],
        },
        // 14: Old Man Corvus, Graveyard Sexton (Windswept Graveyard)
        NpcDef {
            id: 14,
            name: "Corvus",
            title: "Sexton of the Windswept Graves",
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(20.0, 12.0, 186.0),
            yaw: -2.2,
            cloak_color: Rgb::new(72, 64, 78),
            role_style: 0,
            combat_level: 12,
            tavern_room_idx: None,
            death_drop: LootReward::Item(ItemId::LumenFlashbang, 4),
            quest_name: "Lanterns for the Dead",
            dialogue_intro: "Heh heh... the graves stay quieter when the lamps are lit. Mind the crumbling crypt tiles in Weeping Catacombs.",
            dialogue_mid: "Hear that shuddering stone? Jump before it gives way!",
            dialogue_done: "Even the dead rest easier now.",
            quest_hint: "Trade with Old Man Corvus in Windswept Graveyard.",
            offers: vec![
                ShopOffer { label: "Lumen Flashbang x2", cost_ash: 115, reward: LootReward::Item(ItemId::LumenFlashbang, 2) },
                ShopOffer { label: "Pitch Firebomb x3", cost_ash: 115, reward: LootReward::Item(ItemId::PitchFirebomb, 3) },
            ],
        },
        // 15: Brother Anselm, keeper of the Pilgrim's Refectory (Hautcol Monastery, Mont Hiemal)
        NpcDef {
            id: 15,
            name: "Anselm",
            title: "Keeper of the Pilgrim's Refectory",
            zone: ZoneId::HautcolMonastery,
            pos: Vec3::new(6750.0, 150.0, -719.2),
            yaw: std::f32::consts::PI,
            cloak_color: Rgb::new(110, 92, 70),
            role_style: 5,
            combat_level: 12,
            tavern_room_idx: Some(3),
            death_drop: LootReward::TavernRoomKey(3),
            quest_name: "Bread for the Pilgrims",
            dialogue_intro: "Welcome to Hautcol, pilgrim. The Fort of the Pass bars the road below -- 100 Ash buys you our quiet room and its coffin tomb.",
            dialogue_mid: "Syrith's blade holds the pass. Rest here, then climb the west rampart: the gate guards never watch the wall-walk.",
            dialogue_done: "The pass is open again! The valley road is yours, and the soup is on the house.",
            quest_hint: "Pay 100 Ash to unlock the Pilgrim's Refectory room & tomb.",
            offers: vec![
                ShopOffer { label: "Rent Private Room (Unlock Tomb)", cost_ash: 100, reward: LootReward::TavernRoomKey(3) },
                ShopOffer { label: "Lumen Flashbang x2", cost_ash: 110, reward: LootReward::Item(ItemId::LumenFlashbang, 2) },
                ShopOffer { label: "Pitch Firebomb x2", cost_ash: 90, reward: LootReward::Item(ItemId::PitchFirebomb, 2) },
                ShopOffer { label: "Traveler's Wool Cape", cost_ash: 240, reward: LootReward::Cape(CapeId::TravelerWool) },
            ],
        },
    ];
    v.extend(crate::game::world_regions::region_npcs());
    v.extend(crate::game::world_quests::extra_npcs());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_npcs_and_offers_are_valid_ascii() {
        let npcs = build_world_npcs();
        assert_eq!(npcs.len(), NPC_COUNT);
        for (i, n) in npcs.iter().enumerate() {
            assert_eq!(n.id, i);
            assert!(n.name.is_ascii() && !n.name.is_empty());
            assert!(n.title.is_ascii() && !n.title.is_empty());
            assert!(n.quest_name.is_ascii() && !n.quest_name.is_empty());
            assert!(n.dialogue_intro.is_ascii() && n.dialogue_mid.is_ascii() && n.dialogue_done.is_ascii());
            assert!(!n.offers.is_empty());
            for o in &n.offers {
                assert!(o.label.is_ascii() && o.cost_ash > 0);
            }
        }
    }
}
