//! 5 Physical 3D NPCs with unique merchant/spell/smithing services and
//! 5 multi-stage Souls-like quests persisted in `SaveData::quest_stages`.

use crate::engine::terminal::Rgb;
use crate::game::armors::CapeId;
use crate::game::items::ItemId;
use crate::game::loot::LootReward;
use crate::game::magic::SpellId;
use crate::game::shields::{CatalystId, ShieldId};
use crate::game::weapons::{SmithingMaterial, WeaponId};
use crate::game::world3d::ZoneId;
use glam::Vec3;

pub const NPC_COUNT: usize = 5;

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
    pub role_style: u8, // 0=Keeper, 1=Blacksmith, 2=Scholar, 3=CalderaKnight, 4=Hunter
    pub quest_name: &'static str,
    pub dialogue_intro: &'static str,
    pub dialogue_mid: &'static str,
    pub dialogue_done: &'static str,
    pub quest_hint: &'static str,
    pub offers: Vec<ShopOffer>,
}

/// Builds all 5 physical 3D NPCs placed cleanly on verified walkable plazas.
pub fn build_world_npcs() -> Vec<NpcDef> {
    vec![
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
            quest_name: "Echoes of the Four Crowns",
            dialogue_intro: "Walk the Alley of Torches to the snowy peaks. Four Lords bar the ash: Syrith, Malakor, Vaelor, and Ignis inside the volcano.",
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
        // 2: Selen, Drowned Archive Scholar (Spell & Catalyst Vendor!)
        NpcDef {
            id: 2,
            name: "Selen",
            title: "Drowned Archive Scholar",
            zone: ZoneId::SunkenBasin,
            pos: Vec3::new(-94.2, 2.35, 190.5),
            yaw: 2.6,
            cloak_color: Rgb::PALE_FLAME,
            role_style: 2,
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
        // 3: Kael, Caldera Oath-Knight (Volcano Castle Quest!)
        NpcDef {
            id: 3,
            name: "Kael",
            title: "Caldera Oath-Knight",
            zone: ZoneId::CinderTrench,
            pos: Vec3::new(-110.2, -12.0, 95.5),
            yaw: 2.5,
            cloak_color: Rgb::EMBER,
            role_style: 3,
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
        // 4: Marrow, Hunter of Smoke Phantoms (Trick Weapons & Invader Quest!)
        NpcDef {
            id: 4,
            name: "Marrow",
            title: "Hunter of the Abyssal Gaol",
            zone: ZoneId::WindsweptGraveyard,
            pos: Vec3::new(-1.5, 12.0, 174.5),
            yaw: 0.2,
            cloak_color: Rgb::UMBRAL,
            role_style: 4,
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
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_npcs_and_offers_are_valid_ascii() {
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
