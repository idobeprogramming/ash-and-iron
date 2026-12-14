//! Encounters of the open world: seven Legends (unique field bosses, some of whom only
//! walk at night or in a thunderstorm) guarding unique weapons, and ambush points where
//! brigands burst out of hiding around the traveller.
//!
//! Legends are spawned on demand by the game state when the player comes near (see
//! `GameState::step_legends`); slain ones are remembered in the save forever.

use crate::engine::terminal::Rgb;
use crate::game::armors::ArmorId;
use crate::game::enemies::{Enemy, EnemyArchetype as A};
use crate::game::items::ItemId;
use crate::game::loot::LootReward as L;
use crate::game::open_world::OpenWorld;
use crate::game::weapons::{SmithingMaterial as M, WeaponId};
use crate::game::world_kit::{self as kit, ow};
use crate::game::world_regions::zone_at;
use crate::game::world_roads::level_near;
use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// When a Legend walks the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegendTime {
    Always,
    /// Between dusk and dawn.
    Night,
    /// Only while a thunderstorm rages.
    Storm,
}

impl LegendTime {
    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "",
            Self::Night => " (walks by night)",
            Self::Storm => " (walks in storms)",
        }
    }
}

pub struct LegendSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub archetype: A,
    /// Levels above the surrounding region.
    pub level_bonus: u32,
    pub scale: f32,
    pub power: f32,
    pub tint: Rgb,
    pub time: LegendTime,
    pub reward: L,
    pub bonus: Option<L>,
    /// Escorts: `(archetype, name, count)`.
    pub escort: (A, &'static str, usize),
    /// Rumour told by the bounty hunter.
    pub rumour: &'static str,
}

pub const LEGENDS: &[LegendSpec] = &[
    LegendSpec {
        name: "The Gallows Knight",
        u: 800.0, v: 1575.0, archetype: A::BlackIronKnight, level_bonus: 4, scale: 1.35, power: 5.0,
        tint: Rgb::new(70, 60, 74), time: LegendTime::Night,
        reward: L::Weapon(WeaponId::GallowsropeLash), bonus: Some(L::AshBundle(6000)),
        escort: (A::HollowHusk, "Hanged Man", 2),
        rumour: "A knight with a noose for a sword rides out of the Gallows Chapel after dark.",
    },
    LegendSpec {
        name: "Cindermaw, the Ash-Wyrm Knight",
        u: 1560.0, v: 1690.0, archetype: A::ForgeGolem, level_bonus: 4, scale: 1.5, power: 5.5,
        tint: Rgb::new(255, 110, 50), time: LegendTime::Always,
        reward: L::Weapon(WeaponId::EmberwyrmFang), bonus: Some(L::Item(ItemId::CinderShard, 4)),
        escort: (A::AshHound, "Cinder Hound", 2),
        rumour: "Cindermaw prowls the Ashen Wastes below the caldera, a knight wearing a wyrm's skull.",
    },
    LegendSpec {
        name: "The Mire Witch",
        u: 650.0, v: 1220.0, archetype: A::PlagueAcolyte, level_bonus: 4, scale: 1.4, power: 4.5,
        tint: Rgb::new(150, 220, 120), time: LegendTime::Night,
        reward: L::Weapon(WeaponId::MirewitchKris), bonus: Some(L::Item(ItemId::RimeResin, 4)),
        escort: (A::CanopySporeling, "Bog Bloom", 2),
        rumour: "When the moon is up, the Mire Witch stirs her cauldron in the fens east of Mirewatch.",
    },
    LegendSpec {
        name: "The Storm Herald",
        u: 1610.0, v: 520.0, archetype: A::FrostRevenant, level_bonus: 5, scale: 1.5, power: 5.0,
        tint: Rgb::new(150, 190, 255), time: LegendTime::Storm,
        reward: L::Weapon(WeaponId::StormcallerGlaive), bonus: Some(L::SmithingMat(M::BlackIronChunk, 2)),
        escort: (A::FrostRevenant, "Storm Thrall", 2),
        rumour: "The Storm Herald comes down onto the tundra only when thunder splits the sky.",
    },
    LegendSpec {
        name: "The Drowned King",
        u: -330.0, v: 1235.0, archetype: A::BlackIronKnight, level_bonus: 5, scale: 1.6, power: 5.0,
        tint: Rgb::new(80, 140, 150), time: LegendTime::Always,
        reward: L::Weapon(WeaponId::DrownedKingsAnchor), bonus: Some(L::AshBundle(9000)),
        escort: (A::HollowHusk, "Drowned Sailor", 3),
        rumour: "Out on the Drowned Isle, a king in a crown of barnacles still holds court by his sunken bell.",
    },
    LegendSpec {
        name: "Old Greymane",
        u: 440.0, v: 520.0, archetype: A::AshHound, level_bonus: 5, scale: 1.9, power: 4.0,
        tint: Rgb::new(190, 190, 200), time: LegendTime::Night,
        reward: L::Item(ItemId::AshenVial, 1), bonus: Some(L::AshBundle(8000)),
        escort: (A::AshHound, "Greymane's Pack", 3),
        rumour: "Old Greymane leads his pack through the northern woods at night. Big as a horse, they say.",
    },
    LegendSpec {
        name: "The Hollow Colossus",
        u: 1890.0, v: 1240.0, archetype: A::ClockworkSentinel, level_bonus: 4, scale: 1.8, power: 6.0,
        tint: Rgb::new(210, 180, 120), time: LegendTime::Always,
        reward: L::Armor(ArmorId::AshenKnightPlate), bonus: Some(L::SmithingMat(M::PaleAshSlab, 1)),
        escort: (A::ClockworkSentinel, "Colossus Drone", 1),
        rumour: "East of Ironhearth a forgotten war-engine still marches its rounds, waiting for orders.",
    },
];

/// Legend spawn points (cached; dry, flat ground near the spec).
pub fn legend_spots() -> &'static [Vec3] {
    static S: std::sync::OnceLock<Vec<Vec3>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        LEGENDS
            .iter()
            .map(|l| {
                let (u, v, h) = crate::game::world_treasure::find_spot(l.u, l.v, 3.0, 2.0);
                OpenWorld::to_world(u, v, h)
            })
            .collect()
    })
}

/// Whether the Legend's hour has come.
pub fn legend_active(time: LegendTime, hour: f32, storm: f32) -> bool {
    match time {
        LegendTime::Always => true,
        LegendTime::Night => !(6.0..19.5).contains(&hour),
        LegendTime::Storm => storm > 0.45,
    }
}

/// The Legend `i` and its escorts, freshly spawned.
pub fn spawn_legend(i: usize) -> Vec<Enemy> {
    let l = &LEGENDS[i];
    let c = legend_spots()[i];
    let lv = level_near(c) + l.level_bonus;
    let mut out = Vec::new();
    let mut boss = Enemy::spawn_scaled(&format!("Legend_{i}"), l.archetype, zone_at(c), c, lv, false).with_variant(l.name, l.tint, l.scale, l.power);
    boss.legend_idx = Some(i);
    boss.title = Some(l.name);
    boss.aggro_range = boss.aggro_range.max(20.0);
    boss.ash_reward = crate::game::balance::legend_bounty(lv);
    out.push(boss);
    let (kind, name, n) = l.escort;
    for k in 0..n {
        let a = k as f32 * TAU / n as f32 + 0.6;
        let q = c + Vec3::new(a.cos(), 0.0, a.sin()) * 4.5;
        if ow().water_surface_at(q.x, q.z).is_some() {
            continue;
        }
        let q = Vec3::new(q.x, kit::ground(q.x, q.z), q.z);
        out.push(Enemy::spawn_scaled(&format!("LegendEscort_{i}_{k}"), kind, zone_at(q), q, lv.saturating_sub(3), false).with_variant(name, l.tint, 1.05, 1.4));
    }
    out
}

/// A spot where brigands lie in wait.
pub struct AmbushSpec {
    pub name: &'static str,
    pub u: f32,
    pub v: f32,
    pub kinds: &'static [A],
    pub names: &'static [&'static str],
    pub count: usize,
    pub tint: Rgb,
    pub night_only: bool,
}

const BRIGAND: Rgb = Rgb::new(150, 110, 90);
pub const AMBUSHES: &[AmbushSpec] = &[
    AmbushSpec { name: "Woodland Ambush", u: 610.0, v: 655.0, kinds: &[A::HollowHusk, A::BoneCrossbowman], names: &["Forest Cutthroat", "Treetop Archer"], count: 4, tint: BRIGAND, night_only: false },
    AmbushSpec { name: "King's Road Ambush", u: 1190.0, v: 960.0, kinds: &[A::BloodFlagellant, A::BoneCrossbowman], names: &["Road Raider", "Ditch Archer"], count: 4, tint: BRIGAND, night_only: false },
    AmbushSpec { name: "Iron Road Ambush", u: 1480.0, v: 810.0, kinds: &[A::BlackIronKnight, A::HollowHusk], names: &["Deserter Captain", "Deserter"], count: 3, tint: Rgb::new(140, 140, 150), night_only: false },
    AmbushSpec { name: "Marsh Road Ambush", u: 760.0, v: 1450.0, kinds: &[A::PlagueAcolyte, A::HollowHusk], names: &["Bog Cultist", "Fen Brigand"], count: 4, tint: Rgb::new(130, 150, 90), night_only: false },
    AmbushSpec { name: "Wastes Ambush", u: 1220.0, v: 1630.0, kinds: &[A::AshHound, A::BloodFlagellant], names: &["Ash Jackal", "Cinder Zealot"], count: 4, tint: Rgb::new(200, 120, 80), night_only: false },
    AmbushSpec { name: "Tundra Road Ambush", u: 1530.0, v: 600.0, kinds: &[A::FrostRevenant, A::AshHound], names: &["Frostbitten Raider", "White Wolf"], count: 3, tint: Rgb::new(200, 220, 240), night_only: false },
    AmbushSpec { name: "Shadows of the West Road", u: 440.0, v: 735.0, kinds: &[A::ShadowStalker], names: &["Night Stalker"], count: 3, tint: Rgb::new(60, 60, 80), night_only: true },
    AmbushSpec { name: "Shadows of the Valley", u: 1080.0, v: 760.0, kinds: &[A::ShadowStalker, A::AshHound], names: &["Night Stalker", "Night Hound"], count: 3, tint: Rgb::new(60, 60, 80), night_only: true },
];

/// Ambush trigger points, snapped onto their nearest road.
pub fn ambush_spots() -> &'static [Vec3] {
    static S: std::sync::OnceLock<Vec<Vec3>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let w = ow();
        let roads = w.road_polylines();
        AMBUSHES
            .iter()
            .map(|a| {
                let p = Vec2::new(a.u, a.v);
                let mut best = (f32::INFINITY, p);
                for (pts, _) in &roads {
                    for seg in pts.windows(2) {
                        let ab = seg[1] - seg[0];
                        let t = ((p - seg[0]).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                        let q = seg[0] + ab * t;
                        let d = q.distance(p);
                        if d < best.0 {
                            best = (d, q);
                        }
                    }
                }
                let q = if best.0 < 80.0 { best.1 } else { p };
                OpenWorld::to_world(q.x, q.y, w.height_local(q.x, q.y))
            })
            .collect()
    })
}

/// Brigands of ambush `i` bursting out around `player` (ground positions on a ring).
pub fn spawn_ambush(i: usize, player: Vec3, seed: u32) -> Vec<Enemy> {
    let a = &AMBUSHES[i];
    let lv = level_near(player) + 1;
    let mut out = Vec::new();
    for k in 0..a.count {
        let ang = k as f32 * TAU / a.count as f32 + seed as f32 * 0.37;
        let r = 9.0 + (k % 2) as f32 * 3.0;
        let mut q = player + Vec3::new(ang.cos(), 0.0, ang.sin()) * r;
        if ow().water_surface_at(q.x, q.z).is_some() {
            q = player + Vec3::new(ang.cos(), 0.0, ang.sin()) * 5.0;
            if ow().water_surface_at(q.x, q.z).is_some() {
                continue;
            }
        }
        let q = Vec3::new(q.x, kit::ground(q.x, q.z), q.z);
        let ki = k % a.kinds.len();
        let mut e = Enemy::spawn_scaled(&format!("Ambush_{i}_{k}"), a.kinds[ki], zone_at(q), q, lv, false).with_variant(a.names[ki.min(a.names.len() - 1)], a.tint, 1.0, 1.15);
        e.brain.alerted = true;
        e.aggro_range = e.aggro_range.max(26.0);
        out.push(e);
    }
    out
}

/// Whether an enemy belongs to the on-demand encounters (cleared when the player rests).
pub fn is_encounter_enemy(e: &Enemy) -> bool {
    e.legend_idx.is_some() || e.id.starts_with("LegendEscort_") || e.id.starts_with("Ambush_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legends_and_ambushes_stand_on_dry_land() {
        for (l, p) in LEGENDS.iter().zip(legend_spots()) {
            let (u, v) = OpenWorld::to_local(p.x, p.z);
            println!("LEGEND {} at ({u:.0}, {v:.0}) lv {}", l.name, level_near(*p) + l.level_bonus);
            assert!(ow().water_surface_at(p.x, p.z).is_none(), "{} under water", l.name);
            let pack = spawn_legend(LEGENDS.iter().position(|x| x.name == l.name).unwrap());
            assert!(pack[0].legend_idx.is_some() && pack[0].max_hp > 300.0, "{} too weak: {}", l.name, pack[0].max_hp);
            assert!(l.name.is_ascii() && l.rumour.is_ascii());
        }
        for (a, p) in AMBUSHES.iter().zip(ambush_spots()) {
            let (u, v) = OpenWorld::to_local(p.x, p.z);
            println!("AMBUSH {} at ({u:.0}, {v:.0})", a.name);
            let foes = spawn_ambush(0, *p, 3);
            assert!(foes.len() >= 2, "{} spawns {}", a.name, foes.len());
        }
        assert!(legend_active(LegendTime::Night, 23.0, 0.0) && !legend_active(LegendTime::Night, 12.0, 0.0));
        assert!(legend_active(LegendTime::Storm, 12.0, 0.9) && !legend_active(LegendTime::Storm, 12.0, 0.0));
    }
}
