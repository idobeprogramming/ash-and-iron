//! Elden-Ring-style progression tuning shared by the player, the enemies and the HUD.
//!
//! - Levelling costs Ash on a cubic curve (cheap early, steep late): a level-up takes
//!   about twenty kills in a region that matches the player's level, whatever the level.
//! - Enemy levels are *area* levels (`1..=44` across the open world). An area of level
//!   `A` is meant for a player of level [`recommended_player_level`]`(A)`; well beyond the
//!   player's level, enemies hit very hard (a lvl 40 knight two-shots a lvl 30 player).
//! - Bosses are worth several level-ups, field Legends about one and a half.

/// Player level an area of enemy level `area` is balanced for.
#[inline]
pub fn recommended_player_level(area: u32) -> u32 {
    (area as f32 * 2.2 + 4.0).round() as u32
}

/// Ash needed to go from `level` to `level + 1` (Elden Ring's rune curve, with a floor
/// for the first levels).
#[inline]
pub fn level_up_cost(level: u32) -> u32 {
    let x = level.min(400) as f64 + 1.0;
    let er = 0.02 * x * x * x + 3.06 * x * x + 105.6 * x - 895.0;
    let floor = 420.0 + 32.0 * level as f64;
    er.max(floor).round() as u32
}

/// Ash bounty multiplier of a regular enemy of level `lv`.
#[inline]
pub fn enemy_ash_mult(lv: u32) -> f32 {
    let d = lv.saturating_sub(1) as f32;
    0.4 + 0.003 * d + 0.01425 * d * d
}

/// Damage multiplier of a regular enemy of level `lv` (steeper than its health growth:
/// high areas are lethal for under-levelled players).
#[inline]
pub fn enemy_damage_mult(lv: u32) -> f32 {
    let d = lv.saturating_sub(1) as f32;
    1.0 + 0.07 * d + 0.0022 * d * d
}

/// Health multiplier of a regular enemy of level `lv`.
#[inline]
pub fn enemy_hp_mult(lv: u32) -> f32 {
    let d = lv.saturating_sub(1) as f32;
    1.0 + 0.14 * d + 0.004 * d * d
}

/// Health multiplier of a boss fought at `level`.
#[inline]
pub fn boss_hp_mult(level: u32) -> f32 {
    0.8 + 0.16 * level as f32
}

/// Damage multiplier of a boss fought at `level`.
#[inline]
pub fn boss_damage_mult(level: u32) -> f32 {
    0.7 + 0.055 * level as f32
}

/// Ash dropped by a boss of `level`: about four level-ups for the player it is meant for.
#[inline]
pub fn boss_bounty(level: u32) -> u32 {
    level_up_cost(recommended_player_level(level)).saturating_mul(4)
}

/// Ash dropped by a field Legend of `level`: about a level and a half.
#[inline]
pub fn legend_bounty(level: u32) -> u32 {
    level_up_cost(recommended_player_level(level)) * 3 / 2
}

/// How dangerous an area of enemy levels `levels` is for a player of `player_level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Danger {
    Trivial,
    Fair,
    Risky,
    Deadly,
}

impl Danger {
    pub fn of(levels: (u32, u32), player_level: u32) -> Self {
        let rec = recommended_player_level(levels.1.max(levels.0)) as i64;
        let gap = rec - player_level as i64;
        if gap > 22 {
            Danger::Deadly
        } else if gap > 8 {
            Danger::Risky
        } else if gap > -20 {
            Danger::Fair
        } else {
            Danger::Trivial
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Danger::Trivial => "Trivial",
            Danger::Fair => "Fair",
            Danger::Risky => "Risky",
            Danger::Deadly => "DEADLY",
        }
    }

    pub fn color(self) -> crate::engine::terminal::Rgb {
        use crate::engine::terminal::Rgb;
        match self {
            Danger::Trivial => Rgb::new(150, 150, 150),
            Danger::Fair => Rgb::new(150, 220, 140),
            Danger::Risky => Rgb::new(255, 196, 90),
            Danger::Deadly => Rgb::new(255, 70, 60),
        }
    }
}

/// Banner line for an area: "Rec. Lv 38-46 - Risky".
pub fn area_banner(levels: (u32, u32), player_level: u32) -> String {
    let lo = recommended_player_level(levels.0);
    let hi = recommended_player_level(levels.1.max(levels.0));
    format!("Rec. Lv {lo}-{hi} - {}", Danger::of(levels, player_level).label())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levelling_is_slow_and_steady() {
        // Monotonic and steep late.
        let mut prev = 0;
        for lv in 1..200 {
            let c = level_up_cost(lv);
            assert!(c >= prev, "cost must not drop at {lv}");
            prev = c;
        }
        assert!(level_up_cost(1) >= 400 && level_up_cost(1) < 600);
        assert!(level_up_cost(50) > 12_000 && level_up_cost(100) > 55_000);
        // About 12-35 regular kills per level in an area of the player's level.
        for area in [1u32, 5, 10, 20, 30, 40, 44] {
            let p = recommended_player_level(area);
            let kill = 110.0 * enemy_ash_mult(area);
            let kills = level_up_cost(p) as f32 / kill;
            assert!((12.0..36.0).contains(&kills), "area {area}: {kills:.1} kills per level");
        }
        // A boss is worth several levels, a legend more than one.
        assert!(boss_bounty(20) > 3 * level_up_cost(recommended_player_level(20)));
        assert!(legend_bounty(20) > level_up_cost(recommended_player_level(20)));
    }

    #[test]
    fn every_class_wields_its_starting_weapons() {
        use crate::game::classes::CharacterClass;
        use crate::game::weapons::meets_requirements;
        for c in CharacterClass::ALL {
            let s = c.spec();
            for w in [s.primary_weapon, s.secondary_weapon] {
                let two_hand = ((s.str_stat * 3) / 2).min(99);
                assert!(
                    meets_requirements(w, s.str_stat, s.dex, s.int, s.fth) || meets_requirements(w, two_hand, s.dex, s.int, s.fth),
                    "{} cannot wield {}",
                    s.name,
                    w.stats().name
                );
            }
            assert!(
                meets_requirements(s.primary_weapon, s.str_stat, s.dex, s.int, s.fth),
                "{} cannot one-hand {}",
                s.name,
                s.primary_weapon.stats().name
            );
        }
    }

    #[test]
    fn danger_reads_the_level_gap() {
        assert_eq!(Danger::of((5, 8), 20), Danger::Fair);
        assert_eq!(Danger::of((30, 34), 20), Danger::Deadly);
        assert_eq!(Danger::of((14, 18), 30), Danger::Risky);
        assert_eq!(Danger::of((1, 3), 60), Danger::Trivial);
        assert!(area_banner((5, 8), 12).is_ascii());
    }
}
