//! Wanderers of the reaches (NPC ids 29..=33) and their quests: a hermit on the
//! Drowned Isle, a road cleric, a cartographer, a legend hunter and a vault seeker.
//! Their progress is counted from the save (visited places, slain Legends, opened
//! vault chests) instead of boss kills.

use crate::engine::terminal::Rgb;
use crate::game::armors::CapeId;
use crate::game::items::ItemId;
use crate::game::loot::LootReward as L;
use crate::game::magic::SpellId;
use crate::game::npcs::{NpcDef, ShopOffer as O};
use crate::game::shields::ShieldId;
use crate::game::weapons::SmithingMaterial as M;
use crate::game::world_kit as kit;
use crate::game::world_legends::LEGENDS;
use crate::game::world_regions::{town_plans, zone_at};
use crate::game::world_treasure::VAULTS;
use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI};

pub const FIRST_EXTRA_NPC: usize = 29;
pub const EXTRA_NPC_COUNT: usize = 5;
pub const BRAM: usize = 29;
pub const ALDIS: usize = 30;
pub const VESK: usize = 31;
pub const ILSE: usize = 32;
pub const TOMAS: usize = 33;

/// Index of the Drowned King in [`LEGENDS`].
pub const DROWNED_KING: u32 = 4;
/// Wayside shrines to visit for Aldis (stage II, stage III).
pub const SHRINE_GOAL: (usize, usize) = (3, 6);
/// Places to chart for Vesk.
pub const LOCATION_GOAL: (usize, usize) = (20, 45);
/// Legends to slay for Ilse.
pub const LEGEND_GOAL: (usize, usize) = (3, LEGENDS.len());
/// Sealed vaults to open for Tomas.
pub const VAULT_GOAL: (usize, usize) = (3, VAULTS.len());

/// What the save says about the wanderers' quests.
pub struct QuestProgress<'a> {
    pub shrines: usize,
    pub locations: usize,
    pub slain_legends: &'a [u32],
    pub vaults: usize,
}

impl<'a> QuestProgress<'a> {
    pub fn new(visited: &[String], slain_legends: &'a [u32], vaults: usize) -> Self {
        let shrines = crate::game::world_roads::roadside()
            .shrines
            .iter()
            .filter(|s| visited.iter().any(|v| v == s.name))
            .count();
        Self { shrines, locations: visited.len(), slain_legends, vaults }
    }
}

/// Whether the chest named `name` sits in one of the sealed vaults.
pub fn is_vault_chest(name: &str) -> bool {
    VAULTS.iter().any(|v| v.name == name)
}

/// Outcome of talking to a wanderer: the new stage, rewards and the message.
pub struct QuestStep {
    pub stage: u8,
    pub rewards: Vec<L>,
    pub message: String,
}

fn step(stage: u8, rewards: &[L], message: &str) -> Option<QuestStep> {
    Some(QuestStep { stage, rewards: rewards.to_vec(), message: message.to_string() })
}

/// Advances wanderer `nid` from `stage`, or `None` when nothing changed.
pub fn advance(nid: usize, stage: u8, p: &QuestProgress) -> Option<QuestStep> {
    let king = p.slain_legends.contains(&DROWNED_KING);
    let legends = p.slain_legends.len();
    match (nid, stage) {
        (BRAM, 0) => step(1, &[L::Item(ItemId::RimeResin, 1)], "Quest Accepted: The Drowned Bell (+1 Rime Resin)"),
        (BRAM, 1 | 2) if king => step(
            3,
            &[L::Cape(CapeId::TidalWater), L::Item(ItemId::RimeResin, 3)],
            "Quest Completed! The bell is quiet: Bram gives you the Tidal Water cape & 3 Rime Resins.",
        ),
        (ALDIS, 0) => step(1, &[L::Item(ItemId::AshenVial, 1)], "Quest Accepted: Lights Along the Road (+1 Ashen Vial)"),
        (ALDIS, 1) if p.shrines >= SHRINE_GOAL.0 && p.shrines < SHRINE_GOAL.1 => step(
            2,
            &[L::Item(ItemId::AshenManaPhial, 1), L::AshBundle(800)],
            "Quest Stage II: Three lights rekindled. +1 Mana Phial & 800 Ash!",
        ),
        (ALDIS, 1 | 2) if p.shrines >= SHRINE_GOAL.1 => step(
            3,
            &[L::Spell(SpellId::SacredHeal), L::Item(ItemId::AshenManaPhial, 2)],
            "Quest Completed! Aldis teaches you Sacred Heal (+2 Mana Phials).",
        ),
        (VESK, 0) => step(1, &[L::AshBundle(300)], "Quest Accepted: Uncharted Reaches (+300 Ash)"),
        (VESK, 1) if p.locations >= LOCATION_GOAL.0 && p.locations < LOCATION_GOAL.1 => step(
            2,
            &[L::SmithingMat(M::LargeIronShard, 3), L::AshBundle(1500)],
            "Quest Stage II: Vesk copies your notes. +3 Large Iron Shards & 1500 Ash!",
        ),
        (VESK, 1 | 2) if p.locations >= LOCATION_GOAL.1 => step(
            3,
            &[L::Cape(CapeId::RadiantLight), L::AshBundle(6000)],
            "Quest Completed! The map is whole: Vesk gives you the Radiant Light cape & 6000 Ash.",
        ),
        (ILSE, 0) => step(1, &[L::Item(ItemId::ThrowingDagger, 6)], "Quest Accepted: Legends of the Reaches (+6 Throwing Daggers)"),
        (ILSE, 1) if legends >= LEGEND_GOAL.0 && legends < LEGEND_GOAL.1 => step(
            2,
            &[L::SmithingMat(M::BlackIronChunk, 2), L::AshBundle(4000)],
            "Quest Stage II: Three trophies! +2 Black Iron Chunks & 4000 Ash.",
        ),
        (ILSE, 1 | 2) if legends >= LEGEND_GOAL.1 => step(
            3,
            &[L::Spell(SpellId::WrathOfAsh), L::SmithingMat(M::PaleAshSlab, 1)],
            "Quest Completed! Every Legend is slain: Ilse gives you Wrath of Ash & a Pale Ash Slab.",
        ),
        (TOMAS, 0) => step(1, &[L::Item(ItemId::LumenFlashbang, 2)], "Quest Accepted: Sealed Vaults (+2 Lumen Flashbangs)"),
        (TOMAS, 1) if p.vaults >= VAULT_GOAL.0 && p.vaults < VAULT_GOAL.1 => step(
            2,
            &[L::Item(ItemId::ThrowingDagger, 10), L::AshBundle(2500)],
            "Quest Stage II: Three vaults cracked! +10 Throwing Daggers & 2500 Ash.",
        ),
        (TOMAS, 1 | 2) if p.vaults >= VAULT_GOAL.1 => step(
            3,
            &[L::Shield(ShieldId::SilverCrestShield), L::AshBundle(8000)],
            "Quest Completed! Every vault lies open: Tomas gives you the Silver Crest Shield & 8000 Ash.",
        ),
        _ => None,
    }
}

/// Progress line shown when a wanderer has nothing new to give.
pub fn hint(nid: usize, p: &QuestProgress) -> String {
    match nid {
        BRAM => "Slay the Drowned King near the Sunken Belfry, then speak with Bram.".to_string(),
        ALDIS => format!("Wayside shrines visited: {}/{}. Pray at {} for the final blessing.", p.shrines, SHRINE_GOAL.1, SHRINE_GOAL.1),
        VESK => format!("Places charted: {}/{} (next reward at {}).", p.locations, LOCATION_GOAL.1, next_goal(p.locations, LOCATION_GOAL)),
        ILSE => {
            let next = LEGENDS.iter().enumerate().find(|(i, _)| !p.slain_legends.contains(&(*i as u32)));
            match next {
                Some((_, l)) => format!(
                    "Legends slain {}/{}. Rumour: {}{}",
                    p.slain_legends.len(),
                    LEGENDS.len(),
                    l.rumour,
                    l.time.label()
                ),
                None => format!("Legends slain {}/{}. The reaches are quiet.", p.slain_legends.len(), LEGENDS.len()),
            }
        }
        TOMAS => format!("Sealed vaults opened: {}/{}. Look for cracked, false walls in old tombs.", p.vaults, VAULT_GOAL.1),
        _ => String::new(),
    }
}

fn next_goal(n: usize, goal: (usize, usize)) -> usize {
    if n < goal.0 {
        goal.0
    } else {
        goal.1
    }
}

/// Cleric's post: beside the wayside shrine closest to Ashenvale.
pub fn aldis_spot() -> (Vec3, f32) {
    let ash = town_plans()[0].plaza;
    let shrines = &crate::game::world_roads::roadside().shrines;
    let s = shrines
        .iter()
        .min_by(|a, b| a.pos.distance_squared(ash).total_cmp(&b.pos.distance_squared(ash)))
        .expect("wayside shrines");
    let (sn, cs) = s.yaw.sin_cos();
    let (x, z) = (-2.4f32, 1.6f32);
    let q = s.pos + Vec3::new(x * cs + z * sn, 0.0, -x * sn + z * cs);
    (Vec3::new(q.x, kit::ground(q.x, q.z), q.z), s.yaw)
}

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
    drop: L,
    quest: &'static str,
    text: [&'static str; 4],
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
        tavern_room_idx: None,
        death_drop: drop,
        quest_name: quest,
        dialogue_intro: text[0],
        dialogue_mid: text[1],
        dialogue_done: text[2],
        quest_hint: text[3],
        offers,
    }
}

/// The five wanderers, ids 29..=33.
pub fn extra_npcs() -> Vec<NpcDef> {
    let towns = town_plans();
    let (aldis, aldis_yaw) = aldis_spot();
    vec![
        npc(BRAM, "Bram", "Hermit of the Drowned Isle", crate::game::world_isle::bram_pos(), FRAC_PI_2,
            Rgb::new(70, 96, 104), 7, 22, L::Item(ItemId::RimeResin, 3), "The Drowned Bell",
            ["You walked the Tidewalk? Brave or mad. Few come to the isle since the bell sank.",
             "Every high tide the sunken bell tolls, and the Drowned King wades ashore to answer it.",
             "The bell is silent at last. I can sleep. Take my old sea-cloak.",
             "Slay the Drowned King near the Sunken Belfry, then speak with Bram."],
            vec![O { label: "Rime Resin x2", cost_ash: 170, reward: L::Item(ItemId::RimeResin, 2) },
                 O { label: "Throwing Dagger x8", cost_ash: 110, reward: L::Item(ItemId::ThrowingDagger, 8) },
                 O { label: "Ashen Vial x1", cost_ash: 520, reward: L::Item(ItemId::AshenVial, 1) }]),
        npc(ALDIS, "Sister Aldis", "Wandering Cleric", aldis, aldis_yaw,
            Rgb::new(200, 190, 160), 6, 20, L::Spell(SpellId::SacredHeal), "Lights Along the Road",
            ["Peace, traveler. The wayside shrines are going dark one by one, and the roads with them.",
             "Three shrines burn again. The pilgrims notice. Keep walking, keep praying.",
             "Six lights along the road! The old way is blessed once more. Go in grace.",
             "Visit six wayside shrines along the roads, then return to Sister Aldis."],
            vec![O { label: "Ashen Mana Phial x1", cost_ash: 480, reward: L::Item(ItemId::AshenManaPhial, 1) },
                 O { label: "Lumen Flashbang x2", cost_ash: 120, reward: L::Item(ItemId::LumenFlashbang, 2) }]),
        npc(VESK, "Vesk", "Cartographer", towns[1].plaza + Vec3::new(-3.5, 0.0, -2.5), 0.5,
            Rgb::new(120, 100, 70), 2, 18, L::AshBundle(2500), "Uncharted Reaches",
            ["Half my map is blank, and blank maps get people killed. Walk the reaches for me.",
             "Twenty places! Good. The east and the far south are still white on my vellum.",
             "The map is whole. Every ford, every ruin, every shrine. You have my thanks, and my best cloak.",
             "Discover new places across the reaches, then return to Vesk in Greystone."],
            vec![O { label: "Traveler's Wool Cape", cost_ash: 240, reward: L::Cape(CapeId::TravelerWool) },
                 O { label: "Pitch Firebomb x3", cost_ash: 130, reward: L::Item(ItemId::PitchFirebomb, 3) }]),
        npc(ILSE, "Ilse", "Legend Hunter", towns[0].plaza + Vec3::new(-3.2, 0.0, -2.4), -2.2,
            Rgb::new(110, 40, 36), 4, 28, L::SmithingMat(M::BlackIronChunk, 1), "Legends of the Reaches",
            ["Bounties? No. I hunt Legends: knights who will not die, wyrms, kings under the sea.",
             "Three trophies! The taverns sing about you now. The rest are worse, mind.",
             "Seven Legends, all slain. There is nothing left to hunt, so I will drink instead.",
             "Hunt the Legends of the reaches. Ilse in Ashenvale knows where they walk."],
            vec![O { label: "Throwing Dagger x10", cost_ash: 150, reward: L::Item(ItemId::ThrowingDagger, 10) },
                 O { label: "Cinder Resin x2", cost_ash: 170, reward: L::Item(ItemId::CinderResin, 2) },
                 O { label: "Large Iron Shard x1", cost_ash: 540, reward: L::SmithingMat(M::LargeIronShard, 1) }]),
        npc(TOMAS, "Tomas", "Treasure Seeker", towns[2].plaza + Vec3::new(-3.5, 0.0, -2.0), PI * 0.25,
            Rgb::new(130, 110, 40), 8, 20, L::Item(ItemId::LumenFlashbang, 3), "Sealed Vaults",
            ["Old families sealed their gold behind false walls. Strike the right stone and it crumbles.",
             "Three vaults! I knew it. The others are colder, higher and nastier.",
             "Every vault cracked open. Keep the gold. I only wanted to know I was right.",
             "Find and open the sealed vaults hidden behind false walls, then see Tomas."],
            vec![O { label: "Lumen Flashbang x2", cost_ash: 120, reward: L::Item(ItemId::LumenFlashbang, 2) },
                 O { label: "Pitch Firebomb x2", cost_ash: 90, reward: L::Item(ItemId::PitchFirebomb, 2) },
                 O { label: "Iron Shard x3", cost_ash: 300, reward: L::SmithingMat(M::IronShard, 3) }]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wanderer_quests_are_reachable() {
        assert!(crate::game::world_roads::roadside().shrines.len() >= SHRINE_GOAL.1);
        let world = crate::game::world3d::World3D::build();
        let mut names: Vec<&str> = world.locations.iter().map(|l| l.name).collect();
        names.sort_unstable();
        names.dedup();
        assert!(names.len() >= LOCATION_GOAL.1 + 10, "only {} places to chart", names.len());
        let vaults = world.chests.iter().filter(|c| is_vault_chest(c.name)).count();
        assert_eq!(vaults, VAULTS.len());
        let npcs = extra_npcs();
        assert_eq!(npcs.len(), EXTRA_NPC_COUNT);
        for (k, n) in npcs.iter().enumerate() {
            assert_eq!(n.id, FIRST_EXTRA_NPC + k);
        }
        let none = QuestProgress { shrines: 0, locations: 0, slain_legends: &[], vaults: 0 };
        for nid in BRAM..=TOMAS {
            assert_eq!(advance(nid, 0, &none).map(|s| s.stage), Some(1));
            assert!(advance(nid, 1, &none).is_none());
            assert!(hint(nid, &none).is_ascii());
        }
        let all: Vec<u32> = (0..LEGENDS.len() as u32).collect();
        let full = QuestProgress { shrines: 99, locations: 99, slain_legends: &all, vaults: VAULTS.len() };
        for nid in BRAM..=TOMAS {
            assert_eq!(advance(nid, 1, &full).map(|s| s.stage), Some(3));
            assert!(advance(nid, 3, &full).is_none());
        }
    }
}
