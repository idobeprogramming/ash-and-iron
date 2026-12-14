//! Tactical enemy AI brain + data-driven Souls-like movesets.
//!
//! Every archetype and boss owns a table of `MoveSpec`s (windup / delayed hold / recovery,
//! range envelope, hit shape, lunge & leap, tracking rate, combo chains, phase gates, effects).
//! The brain layered on top handles perception (sight cone, hearing, line of sight, memory),
//! leashing back to spawn, pack alerts, attack tokens (max 2 melee attackers at once), spacing
//! and strafing, dodging the player's swings, punishing heals / whiffs / turtling, guard
//! counters, anti-backstab rear attacks, invader vial drinking and boss phase roars.
//!
//! Headless scripts that force `EnemyAiState::Windup { kind, .. }` directly still resolve
//! exactly like the legacy FSM (omni-directional reach by attack kind), so E2E fixtures keep
//! their deterministic timing.

use crate::engine::input::RumbleKind;
use crate::engine::mesh::ActorPose;
use crate::engine::particles3d::ParticleSystem3D;
use crate::engine::terminal::Rgb;
use crate::game::combat::{
    resolve_enemy_hit_on_player, ActiveFirePatch, CombatOutcomes, Projectile3D, ProjectileKind,
};
use crate::game::enemies::{Enemy, EnemyAiState, EnemyArchetype, EnemyAttackKind};
use crate::game::player::{Player, PlayerAction};
use crate::game::weapons::{DamageType, ElementKind};
use crate::game::world3d::{World3D, ZoneId};
use glam::Vec3;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU32, Ordering};

// ---------------------------------------------------------------------------------------------
// Moves
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum MoveId {
    // Hollow Husk
    HuskSlash,
    HuskBackhand,
    HuskStumbleLunge,
    HuskDelayedChop,
    // Ash Hound
    HoundBite,
    HoundDoubleBite,
    HoundPounce,
    HoundFlankSnap,
    // Bone Crossbowman
    XbowQuickShot,
    XbowPiercingShot,
    XbowVolley,
    XbowStockBash,
    // Blood Flagellant
    FlagFlail1,
    FlagFlail2,
    FlagFlail3,
    FlagLeapSlam,
    FlagSelfFlagellate,
    // Black Iron Knight
    KnightThrust,
    KnightCut,
    KnightOverhead,
    KnightShieldBash,
    KnightShieldCharge,
    KnightGuardCounter,
    // Shadow Stalker
    StalkerFlurry1,
    StalkerFlurry2,
    StalkerFlurry3,
    StalkerDashStab,
    StalkerDelayedLunge,
    // Syrith
    SyrithTwinSlash,
    SyrithCrossCut,
    SyrithLunge,
    SyrithShadowStep,
    SyrithAmbushThrust,
    SyrithUmbralWhirl,
    // Malakor
    MalakorSweep,
    MalakorSlam,
    MalakorDelayedSlam,
    MalakorRearStomp,
    MalakorLeapSlam,
    MalakorDoubleSweep,
    // Vaelor
    VaelorCut,
    VaelorRisingSlash,
    VaelorOverhead,
    VaelorDelayedCleave,
    VaelorThrustRush,
    VaelorDarknessCast,
    VaelorPaleWave,
    // Ignis
    IgnisCleave,
    IgnisBackswing,
    IgnisMagmaSlam,
    IgnisChargeRush,
    IgnisDelayedExecution,
    IgnisMeteorLeap,
    IgnisLavaWave,
    IgnisEruption,
    // Shared
    InvaderSoulBolt,
    InvaderDrinkVial,
    BossPhaseRoar,
}

impl MoveId {
    pub const COUNT: usize = MoveId::BossPhaseRoar as usize + 1;
}

/// Shape tested against the player at the instant the move releases.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HitShape {
    /// Frontal sweep: within `reach` (horizontal) and within `half_angle_deg` of facing.
    Arc { reach: f32, half_angle_deg: f32 },
    /// Radial burst centred `offset` meters in front of the attacker.
    Circle { radius: f32, offset: f32 },
    /// Straight lane in front of the attacker (thrusts, lava waves).
    Line { length: f32, half_width: f32 },
    /// Fires `count` projectiles fanned over `spread_deg`.
    Projectile {
        shot: ShotKind,
        count: u8,
        spread_deg: f32,
        speed: f32,
    },
    /// Utility move without a direct hit (buff, heal, teleport).
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotKind {
    Bolt,
    PaleWave,
    SoulBolt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveEffect {
    None,
    /// Ground shockwave ring + camera shake.
    Shockwave,
    /// Lingering enemy fire patch at the impact point.
    FireAtImpact,
    /// Ring of four fire patches around the landing point.
    FireRing,
    /// Row of fire patches marching along the attack lane.
    LavaWave,
    /// Pale-flame darkness patch under the player (Vaelor, flashbang-interruptible).
    DarknessAtPlayer,
    /// Teleport behind the player (Syrith phase 2).
    ShadowStep,
    /// Self-inflicted blood frenzy: faster windups & movement for a while.
    Frenzy,
    /// Invader drinks an Ashen Vial (consumes `invader_heals_left`).
    DrinkVial,
    /// Boss phase-transition roar.
    PhaseRoar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTag {
    Normal,
    /// Closes distance with a lunge / leap / rush.
    GapCloser,
    /// Breaks turtling (unparryable, heavy guard damage).
    AntiGuard,
    /// Punishes a player standing behind the attacker.
    AntiRear,
    /// Fast reaction move (guard counter, punish).
    Punish,
    /// Ranged attack.
    Ranged,
    /// Buff / heal / teleport.
    Utility,
}

#[derive(Debug, Clone, Copy)]
pub struct MoveSpec {
    pub id: MoveId,
    pub name: &'static str,
    /// Legacy hit kind: drives parryability, guard stamina cost, poise damage, elemental defense.
    pub kind: EnemyAttackKind,
    pub windup_ms: u32,
    /// Delayed-attack hold: the weapon stays cocked this long inside the windup.
    pub hold_ms: u32,
    pub recovery_ms: u32,
    pub min_range: f32,
    pub max_range: f32,
    pub shape: HitShape,
    pub dmg_mult: f32,
    /// Meters travelled toward the target during the final `lunge_ms` of the windup.
    pub lunge: f32,
    pub lunge_ms: u32,
    /// Peak visual height of a leaping attack.
    pub leap_height: f32,
    /// Max turn speed (rad/s) while winding up: low values can be rolled around.
    pub track_rate: f32,
    /// Swing style for the rig: 0 = diagonal, 1 = reverse horizontal, 2 = overhead.
    pub swing: u8,
    pub combo: Option<(MoveId, f32)>,
    pub weight: f32,
    /// Minimum boss phase required.
    pub phase: u8,
    /// Personal cooldown before this move can be picked again.
    pub cooldown_sec: f32,
    pub effect: MoveEffect,
    /// Poise breaks do not interrupt this move.
    pub hyper_armor: bool,
    pub tag: MoveTag,
}

impl MoveSpec {
    #[allow(clippy::too_many_arguments)]
    const fn new(
        id: MoveId,
        name: &'static str,
        kind: EnemyAttackKind,
        windup_ms: u32,
        recovery_ms: u32,
        min_range: f32,
        max_range: f32,
        shape: HitShape,
        dmg_mult: f32,
    ) -> Self {
        Self {
            id,
            name,
            kind,
            windup_ms,
            hold_ms: 0,
            recovery_ms,
            min_range,
            max_range,
            shape,
            dmg_mult,
            lunge: 0.0,
            lunge_ms: 0,
            leap_height: 0.0,
            track_rate: 4.0,
            swing: 0,
            combo: None,
            weight: 1.0,
            phase: 1,
            cooldown_sec: 0.0,
            effect: MoveEffect::None,
            hyper_armor: false,
            tag: MoveTag::Normal,
        }
    }
    const fn hold(self, ms: u32) -> Self {
        Self {
            hold_ms: ms,
            ..self
        }
    }
    const fn lunge(self, meters: f32, ms: u32) -> Self {
        Self {
            lunge: meters,
            lunge_ms: ms,
            ..self
        }
    }
    const fn leap(self, height: f32) -> Self {
        Self {
            leap_height: height,
            ..self
        }
    }
    const fn track(self, rate: f32) -> Self {
        Self {
            track_rate: rate,
            ..self
        }
    }
    const fn swing(self, s: u8) -> Self {
        Self { swing: s, ..self }
    }
    const fn combo(self, next: MoveId, chance: f32) -> Self {
        Self {
            combo: Some((next, chance)),
            ..self
        }
    }
    const fn weight(self, w: f32) -> Self {
        Self { weight: w, ..self }
    }
    const fn phase(self, p: u8) -> Self {
        Self { phase: p, ..self }
    }
    const fn cd(self, sec: f32) -> Self {
        Self {
            cooldown_sec: sec,
            ..self
        }
    }
    const fn effect(self, e: MoveEffect) -> Self {
        Self { effect: e, ..self }
    }
    const fn hyper(self) -> Self {
        Self {
            hyper_armor: true,
            ..self
        }
    }
    const fn tag(self, t: MoveTag) -> Self {
        Self { tag: t, ..self }
    }

    /// Unparryable moves get a crimson weapon glow during their windup.
    #[inline]
    pub fn is_perilous(&self) -> bool {
        !self.kind.is_parryable() && !matches!(self.shape, HitShape::None)
    }

    #[inline]
    pub fn is_ranged(&self) -> bool {
        matches!(self.shape, HitShape::Projectile { .. })
    }
}

use EnemyAttackKind as K;
use HitShape as S;
use MoveId as M;

const fn arc(reach: f32, half_angle_deg: f32) -> HitShape {
    S::Arc {
        reach,
        half_angle_deg,
    }
}
const fn circle(radius: f32, offset: f32) -> HitShape {
    S::Circle { radius, offset }
}
const fn line(length: f32, half_width: f32) -> HitShape {
    S::Line { length, half_width }
}
const fn shot(shot: ShotKind, count: u8, spread_deg: f32, speed: f32) -> HitShape {
    S::Projectile {
        shot,
        count,
        spread_deg,
        speed,
    }
}

/// Master move table, indexed by `MoveId as usize`.
#[rustfmt::skip]
pub static MOVES: [MoveSpec; MoveId::COUNT] = [
    // ----- Hollow Husk: clumsy undead swordsman -----
    MoveSpec::new(M::HuskSlash, "Rusted Slash", K::Melee, 560, 640, 0.0, 2.3, arc(2.3, 55.0), 1.0)
        .track(4.5)
        .combo(M::HuskBackhand, 0.35)
        .weight(3.0),
    MoveSpec::new(M::HuskBackhand, "Backhand Sweep", K::Horizontal, 400, 720, 0.0, 2.3, arc(2.3, 75.0), 0.9)
        .swing(1)
        .track(3.0)
        .weight(0.0),
    MoveSpec::new(M::HuskStumbleLunge, "Stumbling Lunge", K::Melee, 700, 820, 2.6, 4.8, arc(1.9, 45.0), 1.15)
        .lunge(2.4, 260)
        .swing(2)
        .track(2.6)
        .cd(3.0)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::HuskDelayedChop, "Delayed Chop", K::Melee, 980, 700, 0.0, 2.2, arc(2.2, 40.0), 1.35)
        .hold(420)
        .swing(2)
        .track(3.0)
        .weight(0.9)
        .cd(4.0),
    // ----- Ash Hound: fast flanking pack beast -----
    MoveSpec::new(M::HoundBite, "Snapping Bite", K::Melee, 300, 460, 0.0, 2.0, arc(2.0, 45.0), 1.0)
        .track(7.0)
        .combo(M::HoundDoubleBite, 0.30)
        .weight(3.0),
    MoveSpec::new(M::HoundDoubleBite, "Frenzied Bite", K::Melee, 240, 520, 0.0, 2.2, arc(2.1, 50.0), 0.85)
        .lunge(0.8, 160)
        .track(6.0)
        .weight(0.0),
    MoveSpec::new(M::HoundPounce, "Pounce", K::Melee, 480, 720, 3.2, 7.2, arc(1.8, 55.0), 1.25)
        .lunge(4.6, 300)
        .leap(0.9)
        .track(3.2)
        .cd(2.4)
        .weight(2.0)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::HoundFlankSnap, "Flank Snap", K::Horizontal, 260, 420, 0.0, 2.2, arc(2.2, 95.0), 0.9)
        .swing(1)
        .track(8.0)
        .tag(MoveTag::AntiRear),
    // ----- Bone Crossbowman: kiting marksman -----
    MoveSpec::new(M::XbowQuickShot, "Quick Shot", K::Bolt, 560, 720, 3.0, 20.0, shot(ShotKind::Bolt, 1, 0.0, 18.0), 1.0)
        .track(5.0)
        .weight(3.0)
        .tag(MoveTag::Ranged),
    MoveSpec::new(M::XbowPiercingShot, "Piercing Shot", K::Bolt, 1150, 820, 6.0, 24.0, shot(ShotKind::Bolt, 1, 0.0, 30.0), 1.6)
        .hold(420)
        .track(6.0)
        .weight(1.2)
        .cd(5.0)
        .tag(MoveTag::Ranged),
    MoveSpec::new(M::XbowVolley, "Bone Volley", K::Bolt, 820, 900, 4.0, 16.0, shot(ShotKind::Bolt, 3, 9.0, 19.0), 0.7)
        .track(4.0)
        .weight(1.0)
        .cd(6.0)
        .tag(MoveTag::Ranged),
    MoveSpec::new(M::XbowStockBash, "Stock Bash", K::Melee, 380, 520, 0.0, 2.0, arc(1.9, 60.0), 0.75)
        .swing(1)
        .track(6.0)
        .weight(2.0),
    // ----- Blood Flagellant: frenzied combo cultist -----
    MoveSpec::new(M::FlagFlail1, "Penitent Flail", K::Melee, 440, 460, 0.0, 2.4, arc(2.4, 60.0), 1.0)
        .track(4.5)
        .combo(M::FlagFlail2, 0.70)
        .weight(3.0),
    MoveSpec::new(M::FlagFlail2, "Return Lash", K::Horizontal, 300, 460, 0.0, 2.5, arc(2.4, 80.0), 0.95)
        .swing(1)
        .lunge(0.6, 150)
        .track(4.0)
        .combo(M::FlagFlail3, 0.50)
        .weight(0.0),
    MoveSpec::new(M::FlagFlail3, "Blood Rite Chop", K::Melee, 520, 820, 0.0, 2.6, arc(2.3, 45.0), 1.3)
        .hold(160)
        .swing(2)
        .lunge(0.8, 180)
        .track(3.0)
        .weight(0.0),
    MoveSpec::new(M::FlagLeapSlam, "Martyr Leap", K::Slam, 760, 900, 3.4, 8.0, circle(2.2, 0.4), 1.3)
        .lunge(5.0, 360)
        .leap(1.6)
        .swing(2)
        .track(2.2)
        .cd(4.5)
        .effect(MoveEffect::Shockwave)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::FlagSelfFlagellate, "Self-Flagellation", K::Melee, 1000, 400, 5.0, 30.0, S::None, 0.0)
        .swing(2)
        .cd(14.0)
        .effect(MoveEffect::Frenzy)
        .tag(MoveTag::Utility),
    // ----- Black Iron Knight: shield wall duelist -----
    MoveSpec::new(M::KnightThrust, "Iron Thrust", K::Melee, 500, 620, 0.0, 3.0, line(2.9, 0.55), 1.0)
        .lunge(0.9, 180)
        .track(3.2)
        .combo(M::KnightCut, 0.45)
        .weight(2.5),
    MoveSpec::new(M::KnightCut, "Rising Cut", K::Horizontal, 440, 640, 0.0, 2.8, arc(2.7, 80.0), 1.05)
        .swing(1)
        .track(3.0)
        .combo(M::KnightOverhead, 0.30)
        .weight(2.0),
    MoveSpec::new(M::KnightOverhead, "Executioner Overhead", K::Melee, 1050, 820, 0.0, 2.8, arc(2.8, 35.0), 1.5)
        .hold(460)
        .swing(2)
        .track(2.4)
        .weight(1.0)
        .cd(3.5),
    MoveSpec::new(M::KnightShieldBash, "Shield Bash", K::Slam, 520, 560, 0.0, 3.0, arc(2.0, 55.0), 0.75)
        .lunge(1.1, 180)
        .track(4.0)
        .combo(M::KnightThrust, 0.60)
        .weight(0.4)
        .cd(3.0)
        .tag(MoveTag::AntiGuard),
    MoveSpec::new(M::KnightShieldCharge, "Shield Charge", K::Slam, 680, 900, 3.6, 7.5, arc(1.9, 60.0), 1.1)
        .lunge(4.2, 300)
        .track(2.0)
        .cd(5.0)
        .hyper()
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::KnightGuardCounter, "Guard Counter", K::Horizontal, 260, 600, 0.0, 2.8, arc(2.6, 85.0), 1.1)
        .swing(1)
        .track(6.0)
        .weight(0.0)
        .tag(MoveTag::Punish),
    // ----- Shadow Stalker: hit-and-fade assassin -----
    MoveSpec::new(M::StalkerFlurry1, "Umbral Flurry", K::Melee, 280, 360, 0.0, 2.2, arc(2.1, 55.0), 0.8)
        .track(7.0)
        .combo(M::StalkerFlurry2, 0.75)
        .weight(2.5),
    MoveSpec::new(M::StalkerFlurry2, "Reverse Cut", K::Horizontal, 200, 360, 0.0, 2.3, arc(2.1, 70.0), 0.75)
        .swing(1)
        .lunge(0.5, 120)
        .track(6.0)
        .combo(M::StalkerFlurry3, 0.55)
        .weight(0.0),
    MoveSpec::new(M::StalkerFlurry3, "Heartseeker", K::Melee, 260, 620, 0.0, 2.4, line(2.4, 0.5), 1.05)
        .swing(2)
        .lunge(0.7, 140)
        .track(5.0)
        .weight(0.0),
    MoveSpec::new(M::StalkerDashStab, "Shadow Dash", K::Melee, 380, 700, 3.2, 8.5, line(2.0, 0.6), 1.4)
        .lunge(5.6, 220)
        .track(3.5)
        .cd(2.8)
        .weight(2.0)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::StalkerDelayedLunge, "Patient Fang", K::Melee, 820, 700, 2.0, 5.0, line(2.2, 0.55), 1.3)
        .hold(380)
        .lunge(2.6, 200)
        .swing(2)
        .track(3.0)
        .cd(4.0)
        .weight(1.0),
    // ----- Boss #0 Syrith, Matron of the Weeping Crypt -----
    MoveSpec::new(M::SyrithTwinSlash, "Twin Umbral Slash", K::Melee, 460, 520, 0.0, 3.0, arc(2.9, 60.0), 1.0)
        .track(4.0)
        .combo(M::SyrithCrossCut, 0.60)
        .weight(3.0),
    MoveSpec::new(M::SyrithCrossCut, "Cross Cut", K::Horizontal, 360, 600, 0.0, 3.1, arc(3.0, 95.0), 1.05)
        .swing(1)
        .lunge(0.8, 160)
        .track(3.5)
        .weight(0.0),
    MoveSpec::new(M::SyrithLunge, "Weeping Lunge", K::Melee, 540, 760, 3.0, 8.5, line(2.6, 0.7), 1.2)
        .lunge(4.6, 260)
        .swing(2)
        .track(3.0)
        .cd(3.0)
        .weight(1.5)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::SyrithShadowStep, "Shadow Step", K::Melee, 460, 120, 2.0, 12.0, S::None, 0.0)
        .phase(2)
        .cd(6.0)
        .weight(1.6)
        .effect(MoveEffect::ShadowStep)
        .combo(M::SyrithAmbushThrust, 1.0)
        .tag(MoveTag::Utility),
    MoveSpec::new(M::SyrithAmbushThrust, "Ambush Thrust", K::Melee, 440, 700, 0.0, 3.0, line(2.8, 0.6), 1.35)
        .swing(2)
        .track(5.0)
        .phase(2)
        .weight(0.0),
    MoveSpec::new(M::SyrithUmbralWhirl, "Umbral Whirl", K::Slam, 780, 900, 0.0, 3.4, circle(3.3, 0.0), 1.2)
        .swing(1)
        .phase(2)
        .cd(5.0)
        .weight(1.0)
        .hyper()
        .effect(MoveEffect::Shockwave)
        .tag(MoveTag::AntiRear),
    // ----- Boss #1 Malakor, the Iron Ossuary -----
    MoveSpec::new(M::MalakorSweep, "Ossuary Sweep", K::Horizontal, 640, 760, 0.0, 3.8, arc(3.7, 75.0), 1.0)
        .swing(1)
        .track(2.6)
        .combo(M::MalakorSlam, 0.40)
        .weight(3.0),
    MoveSpec::new(M::MalakorSlam, "Hammerfall", K::Slam, 760, 900, 0.0, 3.8, circle(2.6, 2.2), 1.25)
        .swing(2)
        .track(2.0)
        .hyper()
        .effect(MoveEffect::Shockwave)
        .weight(2.0),
    MoveSpec::new(M::MalakorDelayedSlam, "Bone-Crusher Feint", K::Slam, 1300, 980, 0.0, 3.6, circle(2.6, 2.2), 1.45)
        .hold(620)
        .swing(2)
        .track(1.8)
        .hyper()
        .effect(MoveEffect::Shockwave)
        .cd(5.0)
        .weight(1.2),
    MoveSpec::new(M::MalakorRearStomp, "Rear Stomp", K::Slam, 440, 700, 0.0, 3.2, circle(2.9, -0.4), 0.8)
        .swing(2)
        .track(0.0)
        .hyper()
        .effect(MoveEffect::Shockwave)
        .cd(3.0)
        .tag(MoveTag::AntiRear),
    MoveSpec::new(M::MalakorLeapSlam, "Ossuary Meteor", K::Slam, 1150, 1100, 4.0, 11.0, circle(3.6, 0.6), 1.4)
        .lunge(8.5, 420)
        .leap(2.6)
        .swing(2)
        .track(2.4)
        .phase(2)
        .cd(7.0)
        .hyper()
        .effect(MoveEffect::Shockwave)
        .weight(1.6)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::MalakorDoubleSweep, "Iron Cyclone", K::Horizontal, 520, 400, 0.0, 3.8, arc(3.7, 90.0), 1.0)
        .swing(1)
        .track(2.8)
        .phase(2)
        .combo(M::MalakorSweep, 0.80)
        .weight(1.6),
    // ----- Boss #2 Vaelor, Keeper of the Extinguished Flame -----
    MoveSpec::new(M::VaelorCut, "Extinguished Cut", K::Horizontal, 460, 560, 0.0, 3.4, arc(3.3, 80.0), 1.0)
        .swing(1)
        .track(3.4)
        .combo(M::VaelorRisingSlash, 0.50)
        .weight(3.0),
    MoveSpec::new(M::VaelorRisingSlash, "Rising Ember", K::Melee, 380, 600, 0.0, 3.4, arc(3.2, 55.0), 1.05)
        .lunge(0.8, 160)
        .track(3.2)
        .combo(M::VaelorOverhead, 0.35)
        .weight(0.0),
    MoveSpec::new(M::VaelorOverhead, "Ash Sovereign Slam", K::Slam, 600, 860, 0.0, 3.5, circle(2.4, 2.0), 1.25)
        .swing(2)
        .track(2.4)
        .hyper()
        .effect(MoveEffect::Shockwave)
        .weight(1.5),
    MoveSpec::new(M::VaelorDelayedCleave, "Dying Flame Cleave", K::Melee, 1180, 820, 0.0, 3.4, arc(3.3, 40.0), 1.5)
        .hold(540)
        .swing(2)
        .track(2.2)
        .cd(4.5)
        .weight(1.2),
    MoveSpec::new(M::VaelorThrustRush, "Pale Rush", K::Melee, 580, 820, 4.0, 11.0, line(2.8, 0.7), 1.2)
        .lunge(6.0, 300)
        .track(2.8)
        .cd(3.5)
        .weight(1.5)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::VaelorDarknessCast, "Extinguishing Dark", K::DarknessCast, 760, 900, 0.0, 14.0, circle(6.8, 0.0), 1.0)
        .swing(2)
        .track(6.0)
        .phase(2)
        .cd(7.0)
        .effect(MoveEffect::DarknessAtPlayer)
        .weight(1.4),
    MoveSpec::new(M::VaelorPaleWave, "Pale Flame Wave", K::Bolt, 640, 760, 4.0, 18.0, shot(ShotKind::PaleWave, 1, 0.0, 15.0), 1.1)
        .swing(1)
        .track(4.0)
        .phase(2)
        .cd(3.5)
        .weight(1.4)
        .tag(MoveTag::Ranged),
    // ----- Boss #3 Ignis, Sovereign of the Ashcrown Caldera -----
    MoveSpec::new(M::IgnisCleave, "Obsidian Cleave", K::Horizontal, 540, 620, 0.0, 4.0, arc(3.9, 80.0), 1.0)
        .swing(1)
        .track(3.0)
        .combo(M::IgnisBackswing, 0.60)
        .weight(3.0),
    MoveSpec::new(M::IgnisBackswing, "Caldera Backswing", K::Horizontal, 420, 640, 0.0, 4.0, arc(3.8, 85.0), 1.0)
        .lunge(0.9, 180)
        .track(3.0)
        .combo(M::IgnisMagmaSlam, 0.40)
        .weight(0.0),
    MoveSpec::new(M::IgnisMagmaSlam, "Magma Slam", K::Slam, 780, 980, 0.0, 4.0, circle(2.8, 2.4), 1.3)
        .swing(2)
        .track(2.2)
        .hyper()
        .effect(MoveEffect::FireAtImpact)
        .weight(1.8),
    MoveSpec::new(M::IgnisChargeRush, "Sovereign Charge", K::Melee, 700, 920, 5.0, 15.0, line(3.2, 0.9), 1.2)
        .lunge(8.0, 360)
        .track(2.6)
        .cd(4.0)
        .hyper()
        .weight(1.5)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::IgnisDelayedExecution, "Crown Execution", K::Melee, 1320, 900, 0.0, 3.9, arc(3.8, 45.0), 1.7)
        .hold(660)
        .swing(2)
        .track(2.0)
        .cd(5.0)
        .weight(1.2),
    MoveSpec::new(M::IgnisMeteorLeap, "Caldera Meteor", K::Slam, 1300, 1200, 4.0, 14.0, circle(4.6, 0.4), 1.45)
        .lunge(11.0, 460)
        .leap(4.0)
        .swing(2)
        .track(2.6)
        .phase(2)
        .cd(8.0)
        .hyper()
        .effect(MoveEffect::FireRing)
        .weight(1.8)
        .tag(MoveTag::GapCloser),
    MoveSpec::new(M::IgnisLavaWave, "Lava Wave", K::Slam, 900, 900, 3.0, 13.0, line(11.0, 1.1), 1.15)
        .swing(2)
        .track(3.0)
        .phase(2)
        .cd(6.0)
        .effect(MoveEffect::LavaWave)
        .weight(1.6),
    MoveSpec::new(M::IgnisEruption, "Ashcrown Eruption", K::Slam, 1000, 1000, 0.0, 5.5, circle(5.6, 0.0), 1.2)
        .swing(2)
        .track(0.0)
        .phase(2)
        .cd(7.0)
        .hyper()
        .effect(MoveEffect::FireRing)
        .weight(0.8)
        .tag(MoveTag::AntiRear),
    // ----- Shared -----
    MoveSpec::new(M::InvaderSoulBolt, "Dark Soul Bolt", K::Bolt, 620, 720, 6.0, 18.0, shot(ShotKind::SoulBolt, 1, 0.0, 22.0), 0.9)
        .swing(1)
        .track(5.0)
        .cd(4.0)
        .weight(1.2)
        .tag(MoveTag::Ranged),
    MoveSpec::new(M::InvaderDrinkVial, "Ashen Vial", K::Melee, 1150, 500, 0.0, 99.0, S::None, 0.0)
        .track(1.0)
        .weight(0.0)
        .effect(MoveEffect::DrinkVial)
        .tag(MoveTag::Utility),
    MoveSpec::new(M::BossPhaseRoar, "Phase Roar", K::Slam, 900, 700, 0.0, 99.0, circle(3.8, 0.0), 0.6)
        .swing(2)
        .track(0.0)
        .weight(0.0)
        .hyper()
        .effect(MoveEffect::PhaseRoar)
        .tag(MoveTag::Utility),
];

#[inline]
pub fn spec(id: MoveId) -> &'static MoveSpec {
    &MOVES[id as usize]
}

/// Moves an archetype can pick on its own (combo follow-ups are reached through chains).
pub fn moveset(arch: EnemyArchetype) -> &'static [MoveId] {
    match arch {
        EnemyArchetype::HollowHusk => &[M::HuskSlash, M::HuskStumbleLunge, M::HuskDelayedChop],
        EnemyArchetype::AshHound => &[M::HoundBite, M::HoundPounce, M::HoundFlankSnap],
        EnemyArchetype::BoneCrossbowman => &[
            M::XbowQuickShot,
            M::XbowPiercingShot,
            M::XbowVolley,
            M::XbowStockBash,
        ],
        EnemyArchetype::BloodFlagellant => &[M::FlagFlail1, M::FlagLeapSlam, M::FlagSelfFlagellate],
        EnemyArchetype::BlackIronKnight => &[
            M::KnightThrust,
            M::KnightCut,
            M::KnightOverhead,
            M::KnightShieldBash,
            M::KnightShieldCharge,
        ],
        EnemyArchetype::ShadowStalker => &[
            M::StalkerFlurry1,
            M::StalkerDashStab,
            M::StalkerDelayedLunge,
        ],
        EnemyArchetype::RootboundWraith => &[
            M::StalkerDashStab,
            M::KnightCut,
            M::StalkerDelayedLunge,
        ],
        EnemyArchetype::PlagueAcolyte => &[
            M::FlagFlail1,
            M::FlagLeapSlam,
            M::HuskStumbleLunge,
        ],
        EnemyArchetype::ClockworkSentinel => &[
            M::KnightOverhead,
            M::KnightCut,
            M::KnightShieldBash,
            M::KnightShieldCharge,
        ],
        EnemyArchetype::CanopySporeling => &[
            M::HuskDelayedChop,
            M::FlagLeapSlam,
            M::KnightOverhead,
        ],
        EnemyArchetype::ForgeGolem => &[
            M::MalakorSweep,
            M::MalakorSlam,
            M::MalakorDelayedSlam,
        ],
        EnemyArchetype::FrostRevenant => &[
            M::StalkerFlurry1,
            M::KnightThrust,
            M::StalkerDashStab,
        ],
        EnemyArchetype::CathedralCantor => &[
            M::XbowQuickShot,
            M::XbowPiercingShot,
            M::XbowVolley,
            M::XbowStockBash,
        ],
        EnemyArchetype::AbyssalStarborn => &[
            M::SyrithTwinSlash,
            M::StalkerDashStab,
            M::SyrithLunge,
            M::StalkerDelayedLunge,
        ],
        EnemyArchetype::Syrith => &[
            M::SyrithTwinSlash,
            M::SyrithLunge,
            M::SyrithShadowStep,
            M::SyrithUmbralWhirl,
        ],
        EnemyArchetype::Malakor => &[
            M::MalakorSweep,
            M::MalakorSlam,
            M::MalakorDelayedSlam,
            M::MalakorRearStomp,
            M::MalakorLeapSlam,
            M::MalakorDoubleSweep,
        ],
        EnemyArchetype::Vaelor => &[
            M::VaelorCut,
            M::VaelorOverhead,
            M::VaelorDelayedCleave,
            M::VaelorThrustRush,
            M::VaelorDarknessCast,
            M::VaelorPaleWave,
        ],
        EnemyArchetype::Ignis => &[
            M::IgnisCleave,
            M::IgnisMagmaSlam,
            M::IgnisChargeRush,
            M::IgnisDelayedExecution,
            M::IgnisMeteorLeap,
            M::IgnisLavaWave,
            M::IgnisEruption,
        ],
        EnemyArchetype::Ferrum => &[
            M::MalakorDelayedSlam,
            M::MalakorRearStomp,
            M::MalakorLeapSlam,
            M::MalakorDoubleSweep,
            M::IgnisChargeRush,
        ],
        EnemyArchetype::Aurelia => &[
            M::VaelorCut,
            M::VaelorOverhead,
            M::VaelorDelayedCleave,
            M::VaelorThrustRush,
            M::VaelorDarknessCast,
            M::VaelorPaleWave,
        ],
    }
}

/// Default move used when a windup of `kind` was forced externally (headless scripts).
pub fn default_move_for_kind(arch: EnemyArchetype, kind: EnemyAttackKind) -> MoveId {
    moveset(arch)
        .iter()
        .copied()
        .find(|&m| spec(m).kind == kind)
        .unwrap_or(moveset(arch)[0])
}

// ---------------------------------------------------------------------------------------------
// Archetype behaviour profiles
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DodgeStyle {
    None,
    Backstep,
    Roll,
}

#[derive(Debug, Clone, Copy)]
pub struct AiProfile {
    /// Turn speed (rad/s) outside of attacks.
    pub turn_rate: f32,
    /// 0..1 eagerness to start an attack when one is available.
    pub aggression: f32,
    /// Chance to dodge a player swing that is about to connect.
    pub dodge_chance: f32,
    pub dodge_style: DodgeStyle,
    /// Reaction delay (ms into the player's windup) before a dodge can trigger.
    pub reaction_ms: u32,
    /// Preferred spacing band while waiting for an opening.
    pub keep_min: f32,
    pub keep_max: f32,
    /// Movement speed multiplier while strafing / backing off.
    pub strafe_mult: f32,
    pub fov_deg: f32,
    pub hearing: f32,
    /// Distance from spawn before giving up the chase (0 = never).
    pub leash: f32,
    pub punish_items: bool,
    /// Chance to punish a whiffed player swing during its recovery.
    pub punish_whiff: f32,
    /// HP fraction under which the enemy briefly disengages.
    pub retreat_hp: f32,
    /// Exempt from the shared attack-token limit.
    pub token_exempt: bool,
    /// Reads charges and guard counters (backs off) instead of trading blindly.
    pub reads_player: bool,
}

pub fn profile(e: &Enemy) -> AiProfile {
    let base = match e.archetype {
        EnemyArchetype::HollowHusk => AiProfile {
            turn_rate: 3.6,
            aggression: 0.75,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 999,
            keep_min: 0.0,
            keep_max: 1.8,
            strafe_mult: 0.5,
            fov_deg: 120.0,
            hearing: 3.5,
            leash: 24.0,
            punish_items: false,
            punish_whiff: 0.0,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: false,
        },
        EnemyArchetype::AshHound => AiProfile {
            turn_rate: 7.5,
            aggression: 0.85,
            dodge_chance: 0.15,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 160,
            keep_min: 3.0,
            keep_max: 5.2,
            strafe_mult: 0.8,
            fov_deg: 170.0,
            hearing: 7.0,
            leash: 32.0,
            punish_items: true,
            punish_whiff: 0.45,
            retreat_hp: 0.25,
            token_exempt: false,
            reads_player: false,
        },
        EnemyArchetype::BoneCrossbowman => AiProfile {
            turn_rate: 4.0,
            aggression: 0.7,
            dodge_chance: 0.25,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 200,
            keep_min: 6.5,
            keep_max: 13.0,
            strafe_mult: 0.6,
            fov_deg: 140.0,
            hearing: 4.0,
            leash: 26.0,
            punish_items: true,
            punish_whiff: 0.0,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: true,
        },
        EnemyArchetype::BloodFlagellant => AiProfile {
            turn_rate: 4.6,
            aggression: 0.9,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 999,
            keep_min: 2.4,
            keep_max: 3.8,
            strafe_mult: 0.6,
            fov_deg: 130.0,
            hearing: 4.5,
            leash: 26.0,
            punish_items: true,
            punish_whiff: 0.35,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: false,
        },
        EnemyArchetype::BlackIronKnight => AiProfile {
            turn_rate: 2.8,
            aggression: 0.6,
            dodge_chance: 0.12,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 220,
            keep_min: 2.6,
            keep_max: 4.0,
            strafe_mult: 0.45,
            fov_deg: 120.0,
            hearing: 3.5,
            leash: 26.0,
            punish_items: true,
            punish_whiff: 0.55,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::ShadowStalker => AiProfile {
            turn_rate: 8.0,
            aggression: 0.7,
            dodge_chance: 0.55,
            dodge_style: DodgeStyle::Roll,
            reaction_ms: 120,
            keep_min: 3.8,
            keep_max: 6.0,
            strafe_mult: 0.75,
            fov_deg: 150.0,
            hearing: 3.0,
            leash: 28.0,
            punish_items: true,
            punish_whiff: 0.65,
            retreat_hp: 0.25,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::RootboundWraith => AiProfile {
            turn_rate: 5.5,
            aggression: 0.68,
            dodge_chance: 0.28,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 180,
            keep_min: 2.8,
            keep_max: 5.2,
            strafe_mult: 0.65,
            fov_deg: 160.0,
            hearing: 6.0,
            leash: 26.0,
            punish_items: true,
            punish_whiff: 0.45,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::PlagueAcolyte => AiProfile {
            turn_rate: 4.8,
            aggression: 0.74,
            dodge_chance: 0.18,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 210,
            keep_min: 2.4,
            keep_max: 4.8,
            strafe_mult: 0.52,
            fov_deg: 150.0,
            hearing: 6.0,
            leash: 24.0,
            punish_items: false,
            punish_whiff: 0.35,
            retreat_hp: 0.15,
            token_exempt: false,
            reads_player: false,
        },
        EnemyArchetype::ClockworkSentinel => AiProfile {
            turn_rate: 2.8,
            aggression: 0.64,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 260,
            keep_min: 2.4,
            keep_max: 4.6,
            strafe_mult: 0.38,
            fov_deg: 140.0,
            hearing: 7.0,
            leash: 26.0,
            punish_items: true,
            punish_whiff: 0.40,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::CanopySporeling => AiProfile {
            turn_rate: 3.4,
            aggression: 0.72,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 240,
            keep_min: 2.0,
            keep_max: 4.2,
            strafe_mult: 0.35,
            fov_deg: 150.0,
            hearing: 6.0,
            leash: 24.0,
            punish_items: false,
            punish_whiff: 0.30,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: false,
        },
        EnemyArchetype::ForgeGolem => AiProfile {
            turn_rate: 2.2,
            aggression: 0.68,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 320,
            keep_min: 2.8,
            keep_max: 5.5,
            strafe_mult: 0.30,
            fov_deg: 160.0,
            hearing: 8.0,
            leash: 28.0,
            punish_items: true,
            punish_whiff: 0.35,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: false,
        },
        EnemyArchetype::FrostRevenant => AiProfile {
            turn_rate: 6.8,
            aggression: 0.78,
            dodge_chance: 0.38,
            dodge_style: DodgeStyle::Roll,
            reaction_ms: 150,
            keep_min: 2.6,
            keep_max: 5.2,
            strafe_mult: 0.70,
            fov_deg: 165.0,
            hearing: 7.0,
            leash: 28.0,
            punish_items: true,
            punish_whiff: 0.55,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::CathedralCantor => AiProfile {
            turn_rate: 5.2,
            aggression: 0.62,
            dodge_chance: 0.25,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 190,
            keep_min: 7.5,
            keep_max: 13.5,
            strafe_mult: 0.60,
            fov_deg: 170.0,
            hearing: 8.0,
            leash: 28.0,
            punish_items: true,
            punish_whiff: 0.40,
            retreat_hp: 0.30,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::AbyssalStarborn => AiProfile {
            turn_rate: 7.8,
            aggression: 0.84,
            dodge_chance: 0.48,
            dodge_style: DodgeStyle::Roll,
            reaction_ms: 125,
            keep_min: 3.0,
            keep_max: 5.8,
            strafe_mult: 0.78,
            fov_deg: 180.0,
            hearing: 10.0,
            leash: 32.0,
            punish_items: true,
            punish_whiff: 0.65,
            retreat_hp: 0.0,
            token_exempt: false,
            reads_player: true,
        },
        EnemyArchetype::Syrith => AiProfile {
            turn_rate: 5.0,
            aggression: 0.8,
            dodge_chance: 0.35,
            dodge_style: DodgeStyle::Roll,
            reaction_ms: 150,
            keep_min: 2.8,
            keep_max: 5.5,
            strafe_mult: 0.65,
            fov_deg: 360.0,
            hearing: 30.0,
            leash: 0.0,
            punish_items: true,
            punish_whiff: 0.5,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: true,
        },
        EnemyArchetype::Malakor => AiProfile {
            turn_rate: 2.2,
            aggression: 0.7,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 999,
            keep_min: 2.4,
            keep_max: 5.0,
            strafe_mult: 0.45,
            fov_deg: 360.0,
            hearing: 30.0,
            leash: 0.0,
            punish_items: true,
            punish_whiff: 0.3,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: false,
        },
        EnemyArchetype::Vaelor => AiProfile {
            turn_rate: 3.4,
            aggression: 0.75,
            dodge_chance: 0.2,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 180,
            keep_min: 2.8,
            keep_max: 6.0,
            strafe_mult: 0.55,
            fov_deg: 360.0,
            hearing: 30.0,
            leash: 0.0,
            punish_items: true,
            punish_whiff: 0.5,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: true,
        },
        EnemyArchetype::Ignis => AiProfile {
            turn_rate: 3.0,
            aggression: 0.8,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 999,
            keep_min: 3.0,
            keep_max: 6.5,
            strafe_mult: 0.5,
            fov_deg: 360.0,
            hearing: 30.0,
            leash: 0.0,
            punish_items: true,
            punish_whiff: 0.45,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: false,
        },
        EnemyArchetype::Ferrum => AiProfile {
            turn_rate: 2.6,
            aggression: 0.78,
            dodge_chance: 0.0,
            dodge_style: DodgeStyle::None,
            reaction_ms: 999,
            keep_min: 2.8,
            keep_max: 6.2,
            strafe_mult: 0.42,
            fov_deg: 360.0,
            hearing: 28.0,
            leash: 0.0,
            punish_items: true,
            punish_whiff: 0.4,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: false,
        },
        EnemyArchetype::Aurelia => AiProfile {
            turn_rate: 4.2,
            aggression: 0.84,
            dodge_chance: 0.32,
            dodge_style: DodgeStyle::Backstep,
            reaction_ms: 170,
            keep_min: 3.2,
            keep_max: 7.5,
            strafe_mult: 0.65,
            fov_deg: 360.0,
            hearing: 30.0,
            leash: 0.0,
            punish_items: true,
            punish_whiff: 0.55,
            retreat_hp: 0.0,
            token_exempt: true,
            reads_player: true,
        },
    };
    if e.invader_idx.is_some() {
        // Dark Spirits play like players: roll-happy, punishing, relentless, never leash.
        AiProfile {
            dodge_chance: base.dodge_chance.max(0.5),
            dodge_style: DodgeStyle::Roll,
            reaction_ms: base.reaction_ms.min(140),
            punish_items: true,
            punish_whiff: base.punish_whiff.max(0.6),
            leash: 0.0,
            fov_deg: 360.0,
            hearing: 24.0,
            token_exempt: true,
            reads_player: true,
            turn_rate: base.turn_rate.max(5.0),
            ..base
        }
    } else {
        base
    }
}

/// Moves available to this specific enemy (invaders gain a soul bolt + vial).
fn available_moves(e: &Enemy) -> impl Iterator<Item = MoveId> + '_ {
    let extra: &'static [MoveId] = if e.invader_idx.is_some() {
        &[M::InvaderSoulBolt]
    } else {
        &[]
    };
    moveset(e.archetype)
        .iter()
        .copied()
        .chain(extra.iter().copied())
}

// ---------------------------------------------------------------------------------------------
// Brain state (lives inside `Enemy`)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Intent {
    #[default]
    Approach,
    Strafe,
    BackOff,
    Hold,
}

/// Short-lived 3D weapon trail drawn right after a melee release.
#[derive(Debug, Clone, Copy)]
pub struct EnemyTrail {
    pub pts: [Vec3; 9],
    pub width: f32,
    pub color: Rgb,
    pub ttl: f32,
}

#[derive(Debug, Clone)]
pub struct EnemyBrain {
    pub rng: u32,
    pub alerted: bool,
    pub just_alerted: bool,
    pub has_los: bool,
    pub los_timer: f32,
    pub memory_sec: f32,
    pub last_known_player: Vec3,
    pub last_player_pos: Vec3,
    pub player_vel: Vec3,
    pub player_guard_sec: f32,
    pub home_yaw: f32,
    pub intent: Intent,
    pub intent_timer: f32,
    pub strafe_dir: f32,
    pub think_timer: f32,
    /// Move currently winding up (None = externally forced windup).
    pub current_move: Option<MoveId>,
    pub windup_total: u32,
    pub queued_move: Option<MoveId>,
    pub combo_depth: u8,
    pub recover_total: u32,
    pub lunge_dir: Vec3,
    pub air_height: f32,
    pub dodge_vel: Vec3,
    pub dodge_total: u32,
    pub dodge_roll: bool,
    pub dodge_cd: f32,
    pub reacted_to_swing: bool,
    pub punished_item: bool,
    pub frenzy_sec: f32,
    pub retreat_sec: f32,
    pub retreated_once: bool,
    pub guard_cd: f32,
    pub was_guarding: bool,
    pub counter_ready: bool,
    pub last_hp: f32,
    pub seen_phase: u8,
    pub move_cd: [f32; MoveId::COUNT],
    pub shot_stamp: u32,
    pub shot_dmg_mult: f32,
    pub idle_time: f32,
    pub trail: Option<EnemyTrail>,
}

static SHOT_COUNTER: AtomicU32 = AtomicU32::new(1);

impl EnemyBrain {
    pub fn new(id: &str, spawn_pos: Vec3, hp: f32) -> Self {
        // FNV-1a over the id + spawn coords: deterministic, distinct per enemy.
        let mut h: u32 = 0x811C_9DC5;
        for b in id.bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
        h ^= spawn_pos.x.to_bits().rotate_left(7) ^ spawn_pos.z.to_bits().rotate_left(13);
        if h == 0 {
            h = 0x9E37_79B9;
        }
        Self {
            rng: h,
            alerted: false,
            just_alerted: false,
            has_los: false,
            los_timer: (h % 25) as f32 / 100.0,
            memory_sec: 0.0,
            last_known_player: spawn_pos,
            last_player_pos: spawn_pos,
            player_vel: Vec3::ZERO,
            player_guard_sec: 0.0,
            home_yaw: PI,
            intent: Intent::Approach,
            intent_timer: 0.0,
            strafe_dir: if h & 1 == 0 { 1.0 } else { -1.0 },
            think_timer: 0.0,
            current_move: None,
            windup_total: 0,
            queued_move: None,
            combo_depth: 0,
            recover_total: 560,
            lunge_dir: Vec3::ZERO,
            air_height: 0.0,
            dodge_vel: Vec3::ZERO,
            dodge_total: 1,
            dodge_roll: false,
            dodge_cd: 0.0,
            reacted_to_swing: false,
            punished_item: false,
            frenzy_sec: 0.0,
            retreat_sec: 0.0,
            retreated_once: false,
            guard_cd: 0.0,
            was_guarding: false,
            counter_ready: false,
            last_hp: hp,
            seen_phase: 1,
            move_cd: [0.0; MoveId::COUNT],
            shot_stamp: 0,
            shot_dmg_mult: 1.0,
            idle_time: 0.0,
            trail: None,
        }
    }

    /// Clears combat memory (respawn / boss reset) while keeping the RNG stream.
    pub fn reset_combat(&mut self, hp: f32) {
        let rng = self.rng;
        let home_yaw = self.home_yaw;
        let lk = self.last_known_player;
        *self = Self::new("", lk, hp);
        self.rng = rng;
        self.home_yaw = home_yaw;
    }

    /// xorshift32 in `[0, 1)`.
    #[inline]
    pub fn roll(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    #[inline]
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.roll()
    }
}

// ---------------------------------------------------------------------------------------------
// Inputs / outputs of one AI tick
// ---------------------------------------------------------------------------------------------

/// What the enemies can "read" from the player this frame.
#[derive(Debug, Clone, Copy)]
pub struct PlayerRead {
    pub pos: Vec3,
    pub zone: ZoneId,
    pub forward: Vec3,
    pub hp_frac: f32,
    pub using_item: bool,
    pub guarding: bool,
    pub rolling: bool,
    pub sprinting: bool,
    /// `(elapsed_ms, windup_ms)` while the player's swing has not released yet.
    pub swing: Option<(u32, u32)>,
    /// Player is stuck in the recovery frames of a swing.
    pub in_recovery: bool,
    /// Rough reach of the player's current weapon.
    pub threat_reach: f32,
    /// Hold-to-charge in progress: `(elapsed_ms, max_charge_ms, is_magic)`.
    pub charging: Option<(u32, u32, bool)>,
    /// A shield is strapped to the off hand (turtling is cheaper for the player).
    pub shield_equipped: bool,
    /// The player just blocked a hit and can fire an instant guard counter.
    pub guard_counter_ready: bool,
    /// The player wields a bow / crossbow / catalyst-style ranged weapon.
    pub ranged_weapon: bool,
    /// Mid-jump (plunge attacks incoming).
    pub airborne: bool,
}

impl PlayerRead {
    /// 0..1 fraction of the current hold-to-charge (0 when not charging).
    #[inline]
    pub fn charge_ratio(&self) -> f32 {
        self.charging.map_or(0.0, |(e, m, _)| {
            (e as f32 / m.max(1) as f32).clamp(0.0, 1.0)
        })
    }
}

impl PlayerRead {
    pub fn from_player(p: &Player) -> Self {
        let (swing, in_recovery) = match p.action {
            PlayerAction::Attacking {
                elapsed_ms,
                windup_ms,
                active_ms,
                ..
            } => {
                if elapsed_ms < windup_ms {
                    (Some((elapsed_ms, windup_ms)), false)
                } else {
                    (None, elapsed_ms > windup_ms + active_ms)
                }
            }
            _ => (None, false),
        };
        let stats = p.active_weapon().stats();
        // Hold-to-charge heavy / spell, off-hand shield and guard-counter window.
        let charging = match p.action {
            PlayerAction::Charging {
                elapsed_ms,
                max_charge_ms,
                is_magic,
                ..
            } => Some((elapsed_ms, max_charge_ms, is_magic)),
            _ => None,
        };
        let shield_equipped = p.equipped_shield().is_some();
        let guard_counter_ready = p.guard_counter_window > 0.0;
        Self {
            pos: p.pos,
            zone: p.zone,
            forward: p.forward(),
            hp_frac: if p.max_hp > 0.0 { p.hp / p.max_hp } else { 1.0 },
            using_item: matches!(p.action, PlayerAction::UsingItem { .. }),
            guarding: p.is_guarding || p.is_shield_bash_guarding(),
            rolling: matches!(p.action, PlayerAction::Rolling { .. }),
            sprinting: p.is_sprinting,
            swing,
            in_recovery,
            threat_reach: if stats.is_ranged {
                0.0
            } else {
                stats.range + 0.6
            },
            charging,
            shield_equipped,
            guard_counter_ready,
            ranged_weapon: stats.is_ranged,
            airborne: !p.is_grounded,
        }
    }
}

/// Lightweight per-frame snapshot of every enemy, used for spacing and attack tokens.
#[derive(Debug, Clone, Copy)]
pub struct AllySnap {
    pub pos: Vec3,
    pub zone: ZoneId,
    pub alive: bool,
    pub melee_committed: bool,
    pub radius: f32,
}

impl AllySnap {
    pub fn of(e: &Enemy) -> Self {
        let melee_committed = match e.ai_state {
            EnemyAiState::Windup { kind, .. } => {
                kind != EnemyAttackKind::Bolt && !e.archetype.is_boss()
            }
            _ => false,
        };
        Self {
            pos: e.pos,
            zone: e.zone,
            alive: e.alive,
            melee_committed,
            radius: e.collision_radius,
        }
    }
}

pub fn snapshot_allies(enemies: &[Enemy]) -> Vec<AllySnap> {
    enemies.iter().map(AllySnap::of).collect()
}

/// Read-only world access for navigation and line of sight.
pub struct Nav<'a> {
    pub world: &'a World3D,
    pub unlocked_shortcuts: &'a [bool],
    pub defeated_bosses: &'a [bool],
    pub destroyed_walls: &'a [bool],
    pub rt_scene: Option<&'a crate::engine::raytracer::RtScene>,
    pub active_mask: u64,
}

impl Nav<'_> {
    fn move_actor(&self, pos: Vec3, delta: Vec3, radius: f32) -> (Vec3, bool) {
        let (p, _, hit) = self.world.move_actor_full(
            pos,
            delta,
            radius,
            self.unlocked_shortcuts,
            self.defeated_bosses,
            self.destroyed_walls,
        );
        (p, hit)
    }

    fn line_of_sight(&self, from: Vec3, to: Vec3) -> bool {
        let d = to - from;
        let len = d.length();
        if len < 1e-3 {
            return true;
        }
        let dir = d / len;
        if self
            .world
            .raycast_walls_complete(
                from,
                dir,
                len,
                self.unlocked_shortcuts,
                self.defeated_bosses,
                self.destroyed_walls,
            )
            .is_some()
        {
            return false;
        }
        if let Some(rt) = self.rt_scene {
            if rt
                .raycast_static_solid(from, dir, len, self.active_mask)
                .is_some()
            {
                return false;
            }
        }
        true
    }
}

/// Mutable sinks the AI writes its effects into.
pub struct Fx<'a> {
    pub player: &'a mut Player,
    pub particles: &'a mut ParticleSystem3D,
    pub projectiles: &'a mut Vec<Projectile3D>,
    pub fire_patches: &'a mut Vec<ActiveFirePatch>,
    pub out: &'a mut CombatOutcomes,
}

// ---------------------------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------------------------

#[inline]
fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

#[inline]
fn yaw_of(dir: Vec3) -> f32 {
    dir.x.atan2(dir.z)
}

#[inline]
fn dir_of(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, yaw.cos())
}

#[inline]
fn wrap_angle(a: f32) -> f32 {
    let mut x = (a + PI).rem_euclid(TAU) - PI;
    if x < -PI {
        x += TAU;
    }
    x
}

/// Rotates `yaw` toward `target` by at most `max_step` radians.
#[inline]
pub fn turn_towards(yaw: f32, target: f32, max_step: f32) -> f32 {
    let diff = wrap_angle(target - yaw);
    if diff.abs() <= max_step {
        target
    } else {
        wrap_angle(yaw + diff.signum() * max_step)
    }
}

/// True when `target` is hit by `shape` cast from `origin` facing `forward` (XZ plane).
pub fn shape_hits(shape: HitShape, origin: Vec3, forward: Vec3, target: Vec3) -> bool {
    const BODY: f32 = 0.35;
    let dy = (target.y - origin.y).abs();
    let fwd = flat(forward).normalize_or_zero();
    let to_t = flat(target - origin);
    let dist = to_t.length();
    match shape {
        HitShape::Arc {
            reach,
            half_angle_deg,
        } => {
            if dy > 2.2 || dist > reach + BODY {
                return false;
            }
            if dist < 0.9 {
                return true;
            }
            let cos_half = half_angle_deg.to_radians().cos();
            to_t.normalize_or_zero().dot(fwd) >= cos_half
        }
        HitShape::Circle { radius, offset } => {
            let c = origin + fwd * offset;
            dy <= 2.6 && flat(target - c).length() <= radius + BODY
        }
        HitShape::Line { length, half_width } => {
            if dy > 2.2 {
                return false;
            }
            let along = to_t.dot(fwd);
            let lateral = (to_t - fwd * along).length();
            along >= -0.4 && along <= length + BODY && lateral <= half_width + BODY
        }
        HitShape::Projectile { .. } | HitShape::None => false,
    }
}

// ---------------------------------------------------------------------------------------------
// The tick
// ---------------------------------------------------------------------------------------------

/// Advances one enemy's brain, movement and attacks for this frame.
#[allow(clippy::too_many_arguments)]
pub fn tick_enemy(
    e: &mut Enemy,
    self_idx: usize,
    pr: &PlayerRead,
    allies: &[AllySnap],
    nav: &Nav,
    fx: &mut Fx,
    dt: f32,
    dt_ms: u32,
) {
    let prof = profile(e);
    bookkeeping(e, pr, dt);

    // Damage taken -> instant aggro (and Knight guard counter if it was blocked).
    let took_damage = e.hp < e.brain.last_hp - 0.01;
    e.brain.last_hp = e.hp;
    if took_damage {
        alert(e, pr.pos);
        if e.archetype == EnemyArchetype::BlackIronKnight && e.guarding && !e.is_staggered() {
            e.brain.counter_ready = true;
        }
    }
    // Shield got knocked away -> keep it lowered for a while.
    if e.brain.was_guarding && !e.guarding && e.is_staggered() {
        e.brain.guard_cd = 3.2;
    }

    // Boss phase transition -> queue a hyper-armored roar.
    if e.archetype.is_boss() && e.phase > e.brain.seen_phase {
        e.brain.seen_phase = e.phase;
        e.brain.queued_move = Some(M::BossPhaseRoar);
        e.brain.combo_depth = 0;
    }

    perceive(e, &prof, pr, nav, dt, took_damage);

    match e.ai_state {
        EnemyAiState::Staggered { remaining_ms, .. } => {
            e.brain.air_height = 0.0;
            if e.brain.queued_move != Some(M::BossPhaseRoar) {
                e.brain.queued_move = None;
            }
            e.brain.combo_depth = 0;
            let rem = remaining_ms.saturating_sub(dt_ms);
            if rem == 0 {
                e.ai_state = EnemyAiState::Idle;
            } else if let EnemyAiState::Staggered { remaining_ms, .. } = &mut e.ai_state {
                *remaining_ms = rem;
            }
        }
        EnemyAiState::Recover { remaining_ms } => {
            let rem = remaining_ms.saturating_sub(dt_ms);
            e.ai_state = EnemyAiState::Recover { remaining_ms: rem };
            if rem == 0 {
                finish_recovery(e, &prof, pr);
            }
        }
        EnemyAiState::Dodge {
            remaining_ms,
            total_ms,
        } => {
            let step = e.brain.dodge_vel * dt;
            let (np, _) = nav.move_actor(e.pos, step, e.collision_radius);
            e.pos = np;
            face(e, pr.pos, prof.turn_rate * 1.5, dt);
            let rem = remaining_ms.saturating_sub(dt_ms);
            e.ai_state = if rem == 0 {
                EnemyAiState::Chase
            } else {
                EnemyAiState::Dodge {
                    remaining_ms: rem,
                    total_ms,
                }
            };
            if rem == 0 {
                // Agile fighters counter right out of a dodge.
                let d = flat(pr.pos - e.pos).length();
                if matches!(
                    e.archetype,
                    EnemyArchetype::ShadowStalker | EnemyArchetype::Syrith
                ) && d <= 3.0
                    && e.brain.roll() < 0.5
                {
                    let first = moveset(e.archetype)[0];
                    start_move(e, first);
                }
            }
        }
        EnemyAiState::Windup {
            kind,
            remaining_ms,
            total_ms,
        } => {
            tick_windup(e, kind, remaining_ms, total_ms, pr, nav, fx, dt, dt_ms);
        }
        EnemyAiState::Returning => {
            tick_return(e, &prof, nav, dt);
        }
        EnemyAiState::Idle | EnemyAiState::Chase => {
            let in_reach =
                e.zone == pr.zone || (!e.archetype.is_boss() && e.pos.distance(pr.pos) <= 20.0);
            if e.brain.alerted && !e.blinded && in_reach {
                engage(e, self_idx, &prof, pr, allies, nav, dt);
            } else {
                e.ai_state = EnemyAiState::Idle;
                idle_sentry(e, dt);
            }
        }
    }

    e.brain.was_guarding = e.guarding;
}

fn bookkeeping(e: &mut Enemy, pr: &PlayerRead, dt: f32) {
    let b = &mut e.brain;
    if dt > 1e-5 {
        let v = (pr.pos - b.last_player_pos) / dt;
        // Teleports (warps, headless repositioning) must not register as velocity.
        b.player_vel = if v.length() < 14.0 {
            b.player_vel.lerp(flat(v), (dt * 8.0).min(1.0))
        } else {
            Vec3::ZERO
        };
    }
    b.last_player_pos = pr.pos;
    b.player_guard_sec = if pr.guarding {
        b.player_guard_sec + dt
    } else {
        0.0
    };
    if pr.swing.is_none() {
        b.reacted_to_swing = false;
    }
    if !pr.using_item {
        b.punished_item = false;
    }
    b.dodge_cd = (b.dodge_cd - dt).max(0.0);
    b.guard_cd = (b.guard_cd - dt).max(0.0);
    b.frenzy_sec = (b.frenzy_sec - dt).max(0.0);
    b.retreat_sec = (b.retreat_sec - dt).max(0.0);
    b.intent_timer -= dt;
    b.think_timer -= dt;
    b.los_timer -= dt;
    for cd in b.move_cd.iter_mut() {
        if *cd > 0.0 {
            *cd = (*cd - dt).max(0.0);
        }
    }
    if let Some(t) = &mut b.trail {
        t.ttl -= dt;
        if t.ttl <= 0.0 {
            b.trail = None;
        }
    }
    if !matches!(e.ai_state, EnemyAiState::Windup { .. }) {
        b.air_height = (b.air_height - dt * 6.0).max(0.0);
    }
}

fn alert(e: &mut Enemy, player_pos: Vec3) {
    if !e.brain.alerted {
        e.brain.just_alerted = true;
    }
    e.brain.alerted = true;
    e.brain.memory_sec = 0.0;
    e.brain.last_known_player = player_pos;
    if e.ai_state == EnemyAiState::Returning {
        e.ai_state = EnemyAiState::Chase;
    }
}

fn perceive(
    e: &mut Enemy,
    prof: &AiProfile,
    pr: &PlayerRead,
    nav: &Nav,
    dt: f32,
    took_damage: bool,
) {
    if e.blinded {
        return;
    }
    let to_p = pr.pos - e.pos;
    let dist = to_p.length();
    let same_zone = e.zone == pr.zone;
    // Bosses never sense the player through their fog gate.
    let reachable = same_zone || (dist <= 20.0 && !e.archetype.is_boss());
    let eye = e.pos + Vec3::new(0.0, 1.5, 0.0);
    let target_eye = pr.pos + Vec3::new(0.0, 1.3, 0.0);

    if !e.brain.alerted {
        if !reachable {
            return;
        }
        // Concealed stalkers wait in ambush until the player is right on top of them.
        let stalking_ambush = e.archetype == EnemyArchetype::ShadowStalker && !e.illuminated;
        let hearing = if stalking_ambush {
            3.0
        } else if pr.sprinting || pr.rolling {
            prof.hearing * 1.8
        } else {
            prof.hearing
        };
        let heard = dist <= hearing && to_p.y.abs() < 3.0;
        let mut seen = false;
        if !stalking_ambush && dist <= e.aggro_range {
            let ang = flat(to_p)
                .normalize_or_zero()
                .dot(e.forward())
                .clamp(-1.0, 1.0)
                .acos();
            if ang.to_degrees() <= prof.fov_deg * 0.5 && e.brain.los_timer <= 0.0 {
                e.brain.los_timer = 0.25;
                e.brain.has_los = nav.line_of_sight(eye, target_eye);
                seen = e.brain.has_los;
            } else if ang.to_degrees() <= prof.fov_deg * 0.5 {
                seen = e.brain.has_los;
            }
        }
        if heard || seen || took_damage {
            alert(e, pr.pos);
        }
        return;
    }

    // Already hunting: refresh line of sight a few times per second.
    if e.brain.los_timer <= 0.0 {
        e.brain.los_timer = 0.25;
        e.brain.has_los = reachable && nav.line_of_sight(eye, target_eye);
    }
    if reachable && (e.brain.has_los || dist <= 4.0) && dist <= e.aggro_range * 1.8 {
        e.brain.memory_sec = 0.0;
        e.brain.last_known_player = pr.pos;
    } else {
        e.brain.memory_sec += dt;
    }

    // Leash: ordinary enemies give up when dragged too far or after losing the player.
    if prof.leash > 0.0 {
        let from_home = flat(e.pos - e.spawn_pos).length();
        let busy = matches!(
            e.ai_state,
            EnemyAiState::Windup { .. }
                | EnemyAiState::Staggered { .. }
                | EnemyAiState::Dodge { .. }
        );
        if !busy && (from_home > prof.leash || e.brain.memory_sec > 6.0 || !reachable) {
            e.brain.alerted = false;
            e.brain.queued_move = None;
            e.ai_state = EnemyAiState::Returning;
        }
    }
}

/// Pack behaviour: a freshly alerted enemy rouses its nearby kin.
pub fn propagate_alerts(enemies: &mut [Enemy]) {
    let callers: Vec<(Vec3, ZoneId, Vec3, f32)> = enemies
        .iter_mut()
        .filter(|e| e.alive && e.brain.just_alerted)
        .map(|e| {
            e.brain.just_alerted = false;
            let radius = if e.archetype == EnemyArchetype::AshHound {
                14.0
            } else {
                9.0
            };
            (e.pos, e.zone, e.brain.last_known_player, radius)
        })
        .collect();
    if callers.is_empty() {
        return;
    }
    for e in enemies.iter_mut() {
        if !e.alive || e.brain.alerted || e.archetype.is_boss() {
            continue;
        }
        for &(pos, zone, target, radius) in &callers {
            if e.zone == zone && e.pos.distance(pos) <= radius {
                e.brain.alerted = true;
                e.brain.memory_sec = 0.0;
                e.brain.last_known_player = target;
                if e.ai_state == EnemyAiState::Returning || e.ai_state == EnemyAiState::Idle {
                    e.ai_state = EnemyAiState::Chase;
                }
                break;
            }
        }
    }
}

fn face(e: &mut Enemy, target: Vec3, rate: f32, dt: f32) {
    let to_t = flat(target - e.pos);
    if to_t.length_squared() > 0.0004 {
        e.yaw = turn_towards(e.yaw, yaw_of(to_t), rate * dt);
    }
}

fn idle_sentry(e: &mut Enemy, dt: f32) {
    e.brain.idle_time += dt;
    // Slow look-around sway so sentries are not perfectly static.
    let sway = (e.brain.idle_time * 0.45).sin() * 0.35;
    e.yaw = turn_towards(e.yaw, wrap_angle(e.brain.home_yaw + sway), 0.8 * dt);
    if !e.archetype.is_boss() && e.invader_idx.is_none() && flat(e.pos - e.spawn_pos).length() > 1.5
    {
        e.ai_state = EnemyAiState::Returning;
    }
}

fn tick_return(e: &mut Enemy, prof: &AiProfile, nav: &Nav, dt: f32) {
    let to_home = flat(e.spawn_pos - e.pos);
    let d = to_home.length();
    if d <= 0.5 {
        e.ai_state = EnemyAiState::Idle;
        e.yaw = turn_towards(e.yaw, e.brain.home_yaw, 3.0 * dt);
        if !e.archetype.is_boss() {
            e.hp = e.max_hp;
            e.poise = e.max_poise;
            e.brain.last_hp = e.hp;
        }
        return;
    }
    // Leashed enemies regenerate on the way home (no chip-and-run cheese).
    if !e.archetype.is_boss() {
        e.hp = (e.hp + e.max_hp * 0.15 * dt).min(e.max_hp);
        e.brain.last_hp = e.hp;
    }
    let dir = to_home / d;
    e.yaw = turn_towards(e.yaw, yaw_of(dir), prof.turn_rate * dt);
    let step = dir * (e.move_speed * dt).min(d);
    let (np, _) = nav.move_actor(e.pos, step, e.collision_radius);
    if np.distance(e.pos) < 1e-4 {
        // Stuck on geometry: snap home rather than grinding into a wall forever.
        e.pos = e.spawn_pos;
    } else {
        e.pos = np;
    }
    e.walk_phase += dt * e.move_speed * 2.2;
    if e.archetype == EnemyArchetype::BlackIronKnight {
        e.guarding = e.brain.guard_cd <= 0.0;
    }
}

/// Picks a weighted move whose range envelope fits `dist`.
fn select_move(
    e: &mut Enemy,
    prof: &AiProfile,
    pr: &PlayerRead,
    dist: f32,
    behind: bool,
) -> Option<MoveId> {
    let guard_pressure = e.brain.player_guard_sec > if pr.shield_equipped { 0.6 } else { 1.0 };
    let low_hp = e.hp < e.max_hp * 0.6;
    // A player who has turtled for 2.5s straight eats the guard-break as soon as it is ready.
    if e.brain.player_guard_sec > 2.5 {
        let breaker = available_moves(e).find(|&m| {
            let s = spec(m);
            s.tag == MoveTag::AntiGuard
                && s.phase <= e.phase
                && e.brain.move_cd[m as usize] <= 0.0
                && dist >= s.min_range
                && dist <= s.max_range
        });
        if breaker.is_some() {
            return breaker;
        }
    }
    let mut total = 0.0f32;
    let mut picks: [(MoveId, f32); 12] = [(M::HuskSlash, 0.0); 12];
    let mut n = 0usize;
    for m in available_moves(e) {
        let s = spec(m);
        if s.weight <= 0.0 || s.phase > e.phase || e.brain.move_cd[m as usize] > 0.0 {
            continue;
        }
        if dist < s.min_range || dist > s.max_range {
            continue;
        }
        let mut w = s.weight;
        match s.tag {
            MoveTag::AntiGuard if guard_pressure => w *= 6.0,
            MoveTag::AntiGuard => w *= 0.5,
            MoveTag::AntiRear if behind => w *= 5.0,
            MoveTag::AntiRear => w *= 0.25,
            MoveTag::GapCloser if dist > 3.5 => {
                w *= if pr.ranged_weapon || pr.charging.is_some() {
                    2.6
                } else {
                    1.6
                }
            }
            MoveTag::Ranged if !e.brain.has_los => w = 0.0,
            _ => {}
        }
        if s.effect == MoveEffect::Frenzy && (!low_hp || e.brain.frenzy_sec > 0.0) {
            w = 0.0;
        }
        // Delayed swings are favoured against players who panic-roll.
        if s.hold_ms > 0 && pr.rolling {
            w *= 2.0;
        }
        if w <= 0.0 || n >= picks.len() {
            continue;
        }
        picks[n] = (m, w);
        total += w;
        n += 1;
    }
    let _ = prof;
    if n == 0 || total <= 0.0 {
        return None;
    }
    let mut r = e.brain.roll() * total;
    for &(m, w) in &picks[..n] {
        if r < w {
            return Some(m);
        }
        r -= w;
    }
    Some(picks[n - 1].0)
}

/// Enters the windup of `id`.
fn start_move(e: &mut Enemy, id: MoveId) {
    let s = spec(id);
    let haste =
        if e.brain.frenzy_sec > 0.0 { 0.8 } else { 1.0 } * if e.phase >= 2 { 0.9 } else { 1.0 };
    let total = ((s.windup_ms as f32 * haste) as u32).max(120);
    e.ai_state = EnemyAiState::Windup {
        kind: s.kind,
        remaining_ms: total,
        total_ms: total,
    };
    e.brain.current_move = Some(id);
    e.brain.windup_total = total;
    e.brain.lunge_dir = e.forward();
    if s.cooldown_sec > 0.0 {
        e.brain.move_cd[id as usize] = s.cooldown_sec;
    }
    // Knights drop the shield to swing (except the bash itself).
    if e.archetype == EnemyArchetype::BlackIronKnight {
        e.guarding = matches!(id, M::KnightShieldBash | M::KnightShieldCharge);
    }
}

fn start_dodge(e: &mut Enemy, prof: &AiProfile, pr: &PlayerRead, away: bool) {
    let to_p = flat(pr.pos - e.pos).normalize_or_zero();
    let side = Vec3::new(to_p.z, 0.0, -to_p.x) * if e.brain.roll() < 0.5 { 1.0 } else { -1.0 };
    let (dir, dist, ms, roll) = match prof.dodge_style {
        DodgeStyle::Roll if !away => (
            (side * 0.85 - to_p * 0.35).normalize_or_zero(),
            3.0,
            380u32,
            true,
        ),
        DodgeStyle::Roll => (
            (-to_p * 0.8 + side * 0.4).normalize_or_zero(),
            3.4,
            420u32,
            true,
        ),
        _ => (-to_p, 2.6, 320u32, false),
    };
    e.brain.dodge_vel = dir * (dist / (ms as f32 / 1000.0));
    e.brain.dodge_total = ms;
    e.brain.dodge_roll = roll;
    e.brain.dodge_cd = e.brain.range(1.4, 2.4);
    e.brain.queued_move = None;
    e.ai_state = EnemyAiState::Dodge {
        remaining_ms: ms,
        total_ms: ms,
    };
}

fn melee_tokens_in_use(self_idx: usize, allies: &[AllySnap], pr: &PlayerRead) -> u32 {
    allies
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            *i != self_idx
                && a.alive
                && a.melee_committed
                && a.zone == pr.zone
                && a.pos.distance(pr.pos) <= 6.5
        })
        .count() as u32
}

const MAX_MELEE_TOKENS: u32 = 2;

#[allow(clippy::too_many_arguments)]
fn engage(
    e: &mut Enemy,
    self_idx: usize,
    prof: &AiProfile,
    pr: &PlayerRead,
    allies: &[AllySnap],
    nav: &Nav,
    dt: f32,
) {
    if e.brain.queued_move == Some(M::BossPhaseRoar) {
        e.brain.queued_move = None;
        start_move(e, M::BossPhaseRoar);
        return;
    }
    e.ai_state = EnemyAiState::Chase;
    let target = if e.brain.memory_sec > 0.4 {
        e.brain.last_known_player
    } else {
        pr.pos
    };
    let to_p = flat(target - e.pos);
    let dist = to_p.length();
    let dir_p = to_p.normalize_or_zero();
    let behind = dist < 3.2 && dist > 0.2 && dir_p.dot(e.forward()) < -0.35;
    face(e, target, prof.turn_rate, dt);

    // Knights keep the shield up while manoeuvring.
    if e.archetype == EnemyArchetype::BlackIronKnight {
        e.guarding = e.brain.guard_cd <= 0.0;
    }

    let sees_player = e.brain.memory_sec <= 0.4;
    let in_front = dir_p.dot(e.forward()) > 0.55;

    // --- Reactions (bypass the attack cooldown) ---------------------------------------------
    if sees_player {
        // 1) Dodge an incoming swing.
        if let Some((elapsed, windup)) = pr.swing {
            if !e.brain.reacted_to_swing
                && prof.dodge_chance > 0.0
                && e.brain.dodge_cd <= 0.0
                && elapsed >= prof.reaction_ms.min(windup.saturating_sub(60))
                && dist <= pr.threat_reach + e.collision_radius + 0.5
            {
                e.brain.reacted_to_swing = true;
                if e.brain.roll() < prof.dodge_chance {
                    start_dodge(e, prof, pr, false);
                    return;
                }
            }
        }
        // 2) Guard counter after soaking a blow on the shield.
        if e.brain.counter_ready {
            e.brain.counter_ready = false;
            if dist <= spec(M::KnightGuardCounter).max_range {
                start_move(e, M::KnightGuardCounter);
                return;
            }
        }
        // 3) Invader drinks a vial once it has created space.
        if e.invader_idx.is_some() && e.invader_heals_left > 0 && e.hp < e.max_hp * 0.35 {
            if dist < 5.0 && e.brain.dodge_cd <= 0.0 {
                start_dodge(e, prof, pr, true);
                return;
            }
            if dist >= 5.0 {
                start_move(e, M::InvaderDrinkVial);
                return;
            }
        }
        // 4) Punish a heal / item use, or a whiffed swing.
        let punish_item =
            prof.punish_items && pr.using_item && !e.brain.punished_item && dist <= 8.0;
        let punish_whiff = pr.in_recovery && dist <= 3.2 && e.attack_cooldown < 0.6;
        if punish_item || punish_whiff {
            let wants = if punish_item {
                e.brain.punished_item = true;
                true
            } else {
                e.brain.think_timer <= 0.0 && e.brain.roll() < prof.punish_whiff
            };
            if wants && in_front {
                if let Some(m) = select_move(e, prof, pr, dist, false) {
                    if !spec(m).is_ranged() || punish_item {
                        start_move(e, m);
                        return;
                    }
                }
            }
        }
        // 5) Hold-to-charge reads: interrupt slow charges, respect full ones, stop casters.
        if let Some((_, _, magic)) = pr.charging {
            let ratio = pr.charge_ratio();
            let careful = prof.reads_player;
            if magic && e.attack_cooldown < 0.8 && e.brain.think_timer <= 0.0 {
                // A caster channelling a spell is a sitting duck: shoot or rush them.
                e.brain.think_timer = 0.25;
                if let Some(m) = select_move(e, prof, pr, dist, false) {
                    if spec(m).is_ranged()
                        || spec(m).tag == MoveTag::GapCloser
                        || dist <= spec(m).max_range
                    {
                        start_move(e, m);
                        return;
                    }
                }
            } else if !magic && ratio >= 0.55 && careful && dist <= pr.threat_reach + 1.2 {
                // A fully coiled heavy is about to explode: step out of its reach.
                if e.brain.dodge_cd <= 0.0 && prof.dodge_chance > 0.0 {
                    start_dodge(e, prof, pr, true);
                    return;
                }
                e.brain.retreat_sec = e.brain.retreat_sec.max(0.5);
            } else if !magic
                && ratio < 0.45
                && e.attack_cooldown < 0.8
                && e.brain.think_timer <= 0.0
                && e.brain.roll() < prof.aggression
            {
                // Early in the charge: punish it before it lands.
                e.brain.think_timer = 0.3;
                if let Some(m) = select_move(e, prof, pr, dist, behind) {
                    if !spec(m).is_ranged() || dist > 5.0 {
                        start_move(e, m);
                        return;
                    }
                }
            }
        }
        // 6) Wounded skirmishers disengage briefly once.
        if prof.retreat_hp > 0.0 && !e.brain.retreated_once && e.hp < e.max_hp * prof.retreat_hp {
            e.brain.retreated_once = true;
            e.brain.retreat_sec = 1.6;
        }
    }

    // --- Regular attack decision ---------------------------------------------------------------
    let ranged_unit = e.archetype == EnemyArchetype::BoneCrossbowman;
    let tokens_full =
        !prof.token_exempt && melee_tokens_in_use(self_idx, allies, pr) >= MAX_MELEE_TOKENS;
    if sees_player
        && e.attack_cooldown <= 0.0
        && e.brain.think_timer <= 0.0
        && e.brain.retreat_sec <= 0.0
    {
        e.brain.think_timer = e.brain.range(0.12, 0.30);
        let aggression = if e.brain.frenzy_sec > 0.0 {
            1.0
        } else if e.phase >= 2 {
            (prof.aggression + 0.15).min(1.0)
        } else {
            prof.aggression
        };
        if (in_front || behind) && e.brain.roll() < aggression {
            if let Some(m) = select_move(e, prof, pr, dist, behind) {
                let blocked_by_tokens = tokens_full && !spec(m).is_ranged();
                if !blocked_by_tokens {
                    start_move(e, m);
                    return;
                }
            }
        }
    }

    // --- Movement ------------------------------------------------------------------------------
    let (mut keep_min, mut keep_max) = (prof.keep_min, prof.keep_max);
    // Spacing is for waiting: once an attack is ready, close to striking distance and commit.
    let attack_ready =
        sees_player && e.attack_cooldown <= 0.0 && e.brain.retreat_sec <= 0.0 && !tokens_full;
    if attack_ready && !ranged_unit {
        let strike = spec(moveset(e.archetype)[0]).max_range;
        keep_min = 0.0;
        keep_max = (strike * 0.8).max(1.2);
    }
    if tokens_full {
        keep_min = keep_min.max(3.2);
        keep_max = keep_max.max(5.0);
    }
    // Turtling player: press in close so guard-break moves come into range.
    let turtle_limit = if pr.shield_equipped { 0.6 } else { 1.0 };
    if e.brain.player_guard_sec > turtle_limit && !ranged_unit {
        keep_min = keep_min.min(1.2);
        keep_max = keep_max.min(2.4);
    }
    if e.brain.retreat_sec > 0.0 {
        keep_min = keep_min.max(6.0);
        keep_max = keep_max.max(8.0);
    }
    if ranged_unit && !e.brain.has_los {
        keep_max = keep_max.min(6.0);
    }
    if e.brain.intent_timer <= 0.0 {
        e.brain.intent_timer = e.brain.range(0.8, 2.2);
        if e.brain.roll() < 0.35 {
            e.brain.strafe_dir = -e.brain.strafe_dir;
        }
    }
    e.brain.intent = if dist > keep_max {
        Intent::Approach
    } else if dist < keep_min {
        Intent::BackOff
    } else if keep_max - keep_min > 0.6 {
        Intent::Strafe
    } else {
        Intent::Hold
    };

    let frenzy = if e.brain.frenzy_sec > 0.0 { 1.2 } else { 1.0 };
    let phase_mult = if e.phase >= 2 { 1.15 } else { 1.0 };
    let base = e.move_speed * frenzy * phase_mult;
    let side = Vec3::new(dir_p.z, 0.0, -dir_p.x) * e.brain.strafe_dir;
    let (mut desired, speed, backwards) = match e.brain.intent {
        Intent::Approach => {
            // Hounds approach on a flanking arc instead of a straight line.
            let mut d = dir_p;
            if e.archetype == EnemyArchetype::AshHound && dist > 3.0 {
                d = (dir_p + side * 0.55).normalize_or_zero();
            }
            // Weave in a zig-zag when the player is aiming a bow at us.
            if pr.ranged_weapon && dist > 4.0 && e.archetype != EnemyArchetype::BoneCrossbowman {
                let weave = (e.walk_phase * 0.35).sin() * 0.7;
                d = (d + Vec3::new(dir_p.z, 0.0, -dir_p.x) * weave).normalize_or_zero();
            }
            let sprint = if dist > 9.0 { 1.2 } else { 1.0 };
            (d, base * sprint, false)
        }
        Intent::BackOff => (
            (-dir_p + side * 0.35).normalize_or_zero(),
            base * prof.strafe_mult,
            true,
        ),
        Intent::Strafe => {
            let mid = (keep_min + keep_max) * 0.5;
            let radial = ((dist - mid) * 0.6).clamp(-0.6, 0.6);
            (
                (side + dir_p * radial).normalize_or_zero(),
                base * prof.strafe_mult,
                false,
            )
        }
        Intent::Hold => (Vec3::ZERO, 0.0, false),
    };

    // Separation from allies so packs fan out instead of stacking.
    let mut push = Vec3::ZERO;
    for (i, a) in allies.iter().enumerate() {
        if i == self_idx || !a.alive || a.zone != e.zone {
            continue;
        }
        let d = flat(e.pos - a.pos);
        let len = d.length();
        let min_gap = e.collision_radius + a.radius + 0.6;
        if len > 1e-3 && len < min_gap {
            push += d / len * ((min_gap - len) / min_gap);
        }
    }
    if push.length_squared() > 1e-6 {
        desired = (desired + push * 1.2).normalize_or_zero();
    }

    // Never walk into the player, and step out if the player ended up inside us.
    if dist < e.collision_radius + 0.75 && desired.dot(dir_p) > 0.0 {
        desired -= dir_p * desired.dot(dir_p);
    }
    let mut speed = speed;
    if dist < e.collision_radius + 0.3 {
        desired = if dist > 1e-3 { -dir_p } else { -e.forward() };
        speed = speed.max(e.move_speed * 0.8);
    }

    if desired.length_squared() > 1e-6 && speed > 0.0 {
        let step = desired.normalize_or_zero() * speed * dt;
        let (np, collided) = nav.move_actor(e.pos, step, e.collision_radius);
        let moved = np.distance(e.pos);
        if collided && moved < step.length() * 0.4 && e.brain.intent == Intent::Strafe {
            e.brain.strafe_dir = -e.brain.strafe_dir;
        }
        e.pos = np;
        let sign = if backwards { -1.0 } else { 1.0 };
        e.walk_phase += sign * dt * speed * 2.2;
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_windup(
    e: &mut Enemy,
    kind: EnemyAttackKind,
    remaining_ms: u32,
    total_ms: u32,
    pr: &PlayerRead,
    nav: &Nav,
    fx: &mut Fx,
    dt: f32,
    dt_ms: u32,
) {
    let forced = match e.brain.current_move {
        Some(m) => spec(m).kind != kind || e.brain.windup_total != total_ms,
        None => true,
    };
    let s: &MoveSpec = if forced {
        spec(default_move_for_kind(e.archetype, kind))
    } else {
        spec(e.brain.current_move.unwrap_or(M::HuskSlash))
    };

    // Tracking: legacy forced windups snap, real moves turn at their own (often slow) rate.
    let to_p = flat(pr.pos - e.pos);
    if forced {
        if to_p.length_squared() > 0.01 {
            e.yaw = yaw_of(to_p);
        }
    } else if s.track_rate > 0.0 {
        let hold_lock = s.hold_ms > 0 && remaining_ms <= s.hold_ms / 2;
        let rate = if hold_lock {
            s.track_rate * 0.5
        } else {
            s.track_rate
        };
        face(e, pr.pos, rate, dt);
    }

    // Lunge / leap through the final window of the windup.
    if !forced && s.lunge > 0.0 && s.lunge_ms > 0 && remaining_ms <= s.lunge_ms {
        let progress_before = 1.0 - remaining_ms as f32 / s.lunge_ms as f32;
        let speed = s.lunge / (s.lunge_ms as f32 / 1000.0);
        let dir = e.forward();
        let dist = to_p.length();
        let stop_gap = e.collision_radius + 0.55;
        let max_step = (dist - stop_gap).max(0.0);
        let step_len = (speed * dt).min(max_step);
        if step_len > 1e-4 {
            let (np, _) = nav.move_actor(e.pos, dir * step_len, e.collision_radius);
            e.pos = np;
        }
        if s.leap_height > 0.0 {
            let p = (progress_before + dt_ms as f32 / s.lunge_ms as f32).clamp(0.0, 1.0);
            e.brain.air_height = s.leap_height * (p * PI).sin();
        }
    }

    let rem = remaining_ms.saturating_sub(dt_ms);
    if rem > 0 {
        e.ai_state = EnemyAiState::Windup {
            kind,
            remaining_ms: rem,
            total_ms,
        };
        return;
    }

    // ---- Release ----
    e.brain.air_height = 0.0;
    let id = s.id;
    let recover_ms = if forced {
        560
    } else if e.brain.frenzy_sec > 0.0 {
        (s.recovery_ms as f32 * 0.8) as u32
    } else {
        s.recovery_ms
    };
    e.ai_state = EnemyAiState::Recover {
        remaining_ms: recover_ms,
    };
    e.brain.recover_total = recover_ms.max(1);
    e.brain.current_move = Some(id);
    e.attack_cooldown = if forced {
        if e.phase >= 2 {
            0.85
        } else {
            1.35
        }
    } else {
        let base = if e.archetype.is_boss() { 0.7 } else { 1.0 };
        let p2 = if e.phase >= 2 { 0.7 } else { 1.0 };
        let fr = if e.brain.frenzy_sec > 0.0 { 0.6 } else { 1.0 };
        base * p2 * fr * e.brain.range(0.8, 1.4)
    };

    // Combo continuation.
    e.brain.queued_move = None;
    if !forced {
        if let Some((next, chance)) = s.combo {
            let pressure = if pr.guarding { 0.15 } else { 0.0 };
            let p = (chance + pressure + if e.phase >= 2 { 0.15 } else { 0.0 }).min(1.0);
            if e.brain.combo_depth < 4 && e.brain.roll() < p {
                e.brain.queued_move = Some(next);
            }
        }
    }

    apply_release(e, s, forced, pr, nav, fx);
}

fn finish_recovery(e: &mut Enemy, prof: &AiProfile, pr: &PlayerRead) {
    e.brain.current_move = None;
    // Smart fighters do not feed a blocked combo into a guard counter: they back off instead.
    if pr.guard_counter_ready && prof.reads_player && e.brain.queued_move != Some(M::BossPhaseRoar) {
        e.brain.queued_move = None;
        e.brain.combo_depth = 0;
        if prof.dodge_chance > 0.0 && e.brain.dodge_cd <= 0.0 && flat(pr.pos - e.pos).length() < 3.5
        {
            start_dodge(e, prof, pr, true);
        } else {
            e.ai_state = EnemyAiState::Chase;
            e.brain.retreat_sec = 0.8;
        }
        return;
    }
    if let Some(next) = e.brain.queued_move.take() {
        let s = spec(next);
        let dist = flat(pr.pos - e.pos).length();
        // Follow-ups only fire if the player is still within a generous envelope.
        if s.id == M::BossPhaseRoar
            || s.effect == MoveEffect::ShadowStep
            || dist <= s.max_range + 1.5
        {
            e.brain.combo_depth = e.brain.combo_depth.saturating_add(1);
            start_move(e, next);
            return;
        }
    }
    e.brain.combo_depth = 0;
    e.ai_state = EnemyAiState::Chase;
    // Post-attack habits.
    match e.archetype {
        EnemyArchetype::AshHound | EnemyArchetype::ShadowStalker if e.brain.roll() < 0.45 => {
            e.brain.retreat_sec = 0.9;
        }
        EnemyArchetype::BlackIronKnight | EnemyArchetype::Vaelor
            if prof.dodge_chance > 0.0
                && e.brain.dodge_cd <= 0.0
                && flat(pr.pos - e.pos).length() < 2.4
                && e.brain.roll() < 0.3 =>
        {
            start_dodge(e, prof, pr, true);
        }
        _ => {}
    }
}

/// Hit test + effects at the instant a move releases.
fn apply_release(
    e: &mut Enemy,
    s: &MoveSpec,
    forced: bool,
    pr: &PlayerRead,
    nav: &Nav,
    fx: &mut Fx,
) {
    let fwd = e.forward();
    let player_pos = fx.player.pos;

    // Legacy-forced windups: omni-directional reach by attack kind (headless fixtures).
    if forced {
        legacy_release(e, s.kind, fx);
        return;
    }

    match s.effect {
        MoveEffect::Shockwave => shockwave(e, fx, if e.archetype.is_boss() { 4.6 } else { 3.2 }),
        MoveEffect::FireAtImpact => {
            shockwave(e, fx, 4.2);
            let impact = e.pos + fwd * 2.4;
            push_fire(fx, impact, e.zone, 2.6, 4.5, Rgb::EMBER);
        }
        MoveEffect::FireRing => {
            shockwave(e, fx, 5.4);
            let c = e.pos + fwd * 0.4;
            for k in 0..4 {
                let a = k as f32 * TAU / 4.0 + e.yaw;
                push_fire(fx, c + dir_of(a) * 3.2, e.zone, 2.0, 5.0, Rgb::EMBER);
            }
        }
        MoveEffect::LavaWave => {
            if let HitShape::Line { length, .. } = s.shape {
                let mut d = 2.0;
                while d <= length {
                    let p = e.pos + fwd * d;
                    push_fire(fx, p, e.zone, 1.6, 3.5, Rgb::EMBER);
                    fx.particles.spawn_shockwave_ring(p, 1.4, Rgb::EMBER, 8);
                    d += 2.2;
                }
            }
            fx.out.shake_intensity = fx.out.shake_intensity.max(0.26);
            fx.out.shake_duration = fx.out.shake_duration.max(0.32);
        }
        MoveEffect::DarknessAtPlayer => {
            fx.particles
                .spawn_shockwave_ring(e.pos, 5.2, Rgb::PALE_FLAME, 26);
            push_fire(fx, player_pos, e.zone, 2.5, 4.0, Rgb::PALE_FLAME);
        }
        MoveEffect::ShadowStep => {
            shadow_step(e, pr, nav, fx);
            return;
        }
        MoveEffect::Frenzy => {
            e.brain.frenzy_sec = 8.0;
            e.hp = (e.hp - e.max_hp * 0.05).max(1.0);
            e.brain.last_hp = e.hp;
            fx.particles
                .spawn_blood_burst(e.pos + Vec3::new(0.0, 1.2, 0.0), e.pos.y, 18, true);
            fx.out.events.push(format!(
                "{} entered a blood frenzy",
                e.archetype.code_name()
            ));
            return;
        }
        MoveEffect::DrinkVial => {
            if e.invader_heals_left > 0 {
                e.invader_heals_left -= 1;
                e.hp = (e.hp + e.max_hp * 0.45).min(e.max_hp);
                e.brain.last_hp = e.hp;
                fx.particles.spawn_sparks(e.pos + Vec3::Y, Rgb::GOLD, 18);
                fx.out
                    .events
                    .push("Dark Spirit drank an Ashen Vial".to_string());
            }
            return;
        }
        MoveEffect::PhaseRoar => {
            let col = match e.archetype {
                EnemyArchetype::Syrith => Rgb::UMBRAL,
                EnemyArchetype::Malakor | EnemyArchetype::Ignis | EnemyArchetype::Ferrum => Rgb::EMBER,
                _ => Rgb::PALE_FLAME,
            };
            fx.particles.spawn_shockwave_ring(e.pos, 6.0, col, 32);
            fx.out.shake_intensity = fx.out.shake_intensity.max(0.4);
            fx.out.shake_duration = fx.out.shake_duration.max(0.5);
            fx.out.flash_tint = Some((col, 0.3));
            fx.out.add_rumble(RumbleKind::BossShockwave);
        }
        MoveEffect::None => {}
    }

    match s.shape {
        HitShape::Projectile {
            shot,
            count,
            spread_deg,
            speed,
        } => fire_shots(e, s, shot, count, spread_deg, speed, fx),
        HitShape::None => {}
        shape => {
            spawn_trail(e, s);
            if !e.blinded && shape_hits(shape, e.pos, fwd, player_pos) {
                hit_player_scaled(e, s.kind, s.dmg_mult, fx);
            }
        }
    }
}

fn legacy_release(e: &mut Enemy, kind: EnemyAttackKind, fx: &mut Fx) {
    let player_pos = fx.player.pos;
    if kind == EnemyAttackKind::Bolt {
        let origin = e.pos + Vec3::new(0.0, 1.25, 0.0);
        let dir = ((player_pos + Vec3::new(0.0, 1.0, 0.0)) - origin).normalize_or_zero();
        e.brain.shot_stamp = SHOT_COUNTER.fetch_add(1, Ordering::Relaxed);
        e.brain.shot_dmg_mult = 1.0;
        fx.projectiles.push(Projectile3D {
            kind: ProjectileKind::EnemyCrossbowBolt,
            pos: origin + dir * 0.6,
            vel: dir * 18.0,
            gravity: -0.6,
            damage: e.base_damage,
            poise_damage: 18.0,
            damage_type: DamageType::Thrust,
            element: ElementKind::Physical,
            color: Rgb::GOLD,
            life: 2.0,
            from_player: false,
            zone: e.zone,
        });
        return;
    }
    if kind == EnemyAttackKind::Slam {
        fx.particles
            .spawn_shockwave_ring(e.pos, 4.2, Rgb::EMBER, 22);
        fx.out.shake_intensity = fx.out.shake_intensity.max(0.30);
        fx.out.shake_duration = fx.out.shake_duration.max(0.30);
        fx.out.add_rumble(RumbleKind::BossShockwave);
    } else if kind == EnemyAttackKind::DarknessCast {
        fx.particles
            .spawn_shockwave_ring(e.pos, 5.2, Rgb::PALE_FLAME, 26);
        push_fire(fx, player_pos, e.zone, 2.5, 4.0, Rgb::PALE_FLAME);
    }
    let reach = match kind {
        EnemyAttackKind::Slam => e.attack_range + 1.4,
        EnemyAttackKind::DarknessCast => e.attack_range + 3.5,
        _ => e.attack_range + 0.65,
    };
    if e.pos.distance(player_pos) <= reach && !e.blinded {
        resolve_enemy_hit_on_player(e, kind, fx.player, fx.particles, fx.out);
    }
}

/// Resolves a hit with a per-move damage multiplier on top of the enemy's level-scaled damage.
fn hit_player_scaled(e: &mut Enemy, kind: EnemyAttackKind, dmg_mult: f32, fx: &mut Fx) {
    let base = e.base_damage;
    e.base_damage = base * dmg_mult;
    resolve_enemy_hit_on_player(e, kind, fx.player, fx.particles, fx.out);
    e.base_damage = base;
}

fn shockwave(e: &Enemy, fx: &mut Fx, radius: f32) {
    let col = match e.archetype {
        EnemyArchetype::Syrith => Rgb::UMBRAL,
        EnemyArchetype::Vaelor => Rgb::PALE_FLAME,
        EnemyArchetype::BloodFlagellant => Rgb::BLOOD,
        _ => Rgb::EMBER,
    };
    fx.particles.spawn_shockwave_ring(e.pos, radius, col, 22);
    let strength = if e.archetype.is_boss() { 0.34 } else { 0.22 };
    fx.out.shake_intensity = fx.out.shake_intensity.max(strength);
    fx.out.shake_duration = fx.out.shake_duration.max(0.30);
    fx.out.add_rumble(RumbleKind::BossShockwave);
}

fn push_fire(fx: &mut Fx, pos: Vec3, zone: ZoneId, radius: f32, secs: f32, color: Rgb) {
    fx.particles.spawn_fire_patch(pos, pos.y);
    fx.fire_patches.push(ActiveFirePatch {
        pos,
        zone,
        radius,
        remaining_sec: secs,
        tick_acc: 0.0,
        color,
        from_player: false,
    });
}

#[allow(clippy::too_many_arguments)]
fn fire_shots(
    e: &mut Enemy,
    s: &MoveSpec,
    shot: ShotKind,
    count: u8,
    spread_deg: f32,
    speed: f32,
    fx: &mut Fx,
) {
    let origin = e.pos + Vec3::new(0.0, 1.25, 0.0);
    let target = fx.player.pos + Vec3::new(0.0, 1.0, 0.0);
    // Lead the target: aim where a strafing player will be when the shot arrives.
    let travel = origin.distance(target) / speed.max(1.0);
    let lead = e.brain.player_vel * travel * 0.75;
    let aim = (target + lead - origin).normalize_or_zero();
    e.brain.shot_stamp = SHOT_COUNTER.fetch_add(1, Ordering::Relaxed);
    e.brain.shot_dmg_mult = s.dmg_mult;
    let (kind, color, gravity, life, height) = match shot {
        ShotKind::Bolt => (ProjectileKind::EnemyCrossbowBolt, Rgb::GOLD, -0.6, 2.2, 0.0),
        ShotKind::PaleWave => (
            ProjectileKind::PaleFlameWave,
            Rgb::PALE_FLAME,
            0.0,
            2.4,
            -0.35,
        ),
        ShotKind::SoulBolt => (ProjectileKind::ArcaneBolt, Rgb::UMBRAL, 0.0, 2.2, 0.0),
    };
    let n = count.max(1) as i32;
    for k in 0..n {
        let off = if n == 1 {
            0.0
        } else {
            spread_deg.to_radians() * (k as f32 - (n - 1) as f32 * 0.5)
        };
        let (sy, cy) = off.sin_cos();
        let dir =
            Vec3::new(aim.x * cy + aim.z * sy, aim.y, -aim.x * sy + aim.z * cy).normalize_or_zero();
        fx.projectiles.push(Projectile3D {
            kind,
            pos: origin + dir * 0.6 + Vec3::new(0.0, height, 0.0),
            vel: dir * speed,
            gravity,
            damage: e.base_damage * s.dmg_mult,
            poise_damage: 18.0,
            damage_type: DamageType::Thrust,
            element: if shot == ShotKind::Bolt {
                ElementKind::Physical
            } else {
                ElementKind::Frost
            },
            color,
            life,
            from_player: false,
            zone: e.zone,
        });
    }
    fx.particles.spawn_sparks(origin + aim * 0.6, color, 6);
}

fn shadow_step(e: &mut Enemy, pr: &PlayerRead, nav: &Nav, fx: &mut Fx) {
    let from = e.pos;
    // Re-materialise behind the player (collision-safe, sliding along walls if needed).
    let behind = flat(-pr.forward).normalize_or_zero();
    let desired = behind * 2.2;
    let (dest, _) = nav.move_actor(pr.pos, desired, e.collision_radius);
    let dest = if flat(dest - pr.pos).length() < 1.2 {
        from
    } else {
        dest
    };
    fx.particles.spawn_invader_smoke_vortex(from, 0.0);
    fx.particles.spawn_sparks(from + Vec3::Y, Rgb::UMBRAL, 18);
    e.pos = dest;
    let to_p = flat(pr.pos - e.pos);
    if to_p.length_squared() > 0.01 {
        e.yaw = yaw_of(to_p);
    }
    fx.particles.spawn_sparks(e.pos + Vec3::Y, Rgb::UMBRAL, 22);
    fx.out
        .events
        .push("Syrith shadow-stepped behind you".to_string());
}

fn spawn_trail(e: &mut Enemy, s: &MoveSpec) {
    let (reach, half) = match s.shape {
        HitShape::Arc {
            reach,
            half_angle_deg,
        } => (reach, half_angle_deg.to_radians()),
        HitShape::Line { length, .. } => (length, 0.12),
        HitShape::Circle { radius, offset } => (
            (radius + offset).max(1.5),
            if radius > 3.0 { PI } else { 0.5 },
        ),
        _ => return,
    };
    let color = match e.archetype {
        EnemyArchetype::Syrith | EnemyArchetype::ShadowStalker => Rgb::UMBRAL,
        EnemyArchetype::Vaelor => Rgb::PALE_FLAME,
        EnemyArchetype::Ignis | EnemyArchetype::Malakor => Rgb::EMBER,
        EnemyArchetype::BloodFlagellant => Rgb::BLOOD,
        _ => Rgb::IRON,
    };
    let mut pts = [Vec3::ZERO; 9];
    let base_y = e.pos.y + 1.1;
    for (i, p) in pts.iter_mut().enumerate() {
        let t = i as f32 / 8.0;
        *p = if s.swing == 2 {
            // Vertical overhead arc: from above the head down to the ground in front.
            let a = PI * 0.5 * (1.0 - t);
            let r = reach * 0.85;
            e.pos + e.forward() * (r * a.cos()) + Vec3::new(0.0, 0.25 + r * 0.9 * a.sin(), 0.0)
        } else {
            let sweep = if s.swing == 1 { -1.0 } else { 1.0 };
            let a = e.yaw + sweep * half * (1.0 - 2.0 * t);
            Vec3::new(e.pos.x, base_y, e.pos.z) + dir_of(a) * (reach * 0.85)
        };
    }
    e.brain.trail = Some(EnemyTrail {
        pts,
        width: if e.archetype.is_boss() { 0.32 } else { 0.18 },
        color,
        ttl: 0.16,
    });
}

/// Attributes an enemy projectile hit to the shooter that fired most recently in `zone`
/// and resolves it with that shot's damage multiplier.
pub fn resolve_enemy_projectile_hit(
    enemies: &mut [Enemy],
    zone: ZoneId,
    player: &mut Player,
    particles: &mut ParticleSystem3D,
    out: &mut CombatOutcomes,
) {
    let src = enemies
        .iter_mut()
        .filter(|e| e.alive && e.zone == zone)
        .max_by_key(|e| e.brain.shot_stamp);
    if let Some(src) = src {
        let base = src.base_damage;
        src.base_damage = base * src.brain.shot_dmg_mult;
        resolve_enemy_hit_on_player(src, EnemyAttackKind::Bolt, player, particles, out);
        src.base_damage = base;
    }
}

/// Enemy fire / pale-flame patches burn a player standing in them.
pub fn apply_enemy_hazards(
    fire_patches: &[ActiveFirePatch],
    player: &mut Player,
    out: &mut CombatOutcomes,
    dt: f32,
) {
    if player.hp <= 0.0 {
        return;
    }
    let mut dps = 0.0f32;
    for fp in fire_patches {
        if fp.from_player || fp.zone != player.zone || fp.remaining_sec <= 0.0 {
            continue;
        }
        let d = flat(player.pos - fp.pos).length();
        if d <= fp.radius && (player.pos.y - fp.pos.y).abs() < 1.6 {
            let (lo, hi) = fp.zone.recommended_level();
            let lv = ((lo + hi) / 2) as f32;
            dps = dps.max(6.0 + lv * 1.1);
        }
    }
    if dps <= 0.0 {
        return;
    }
    // Armor elemental defense stacked with the FTH-derived fire mitigation.
    let elem_def = player.combined_armor_stats().elem_def.clamp(0.0, 0.9);
    let (_, _, fire_def) = player.stat_defense_bonus();
    let taken = (1.0 - elem_def) * (1.0 - fire_def);
    player.hp = (player.hp - dps * taken * dt).max(0.0);
    player.hit_flash_timer = player.hit_flash_timer.max(0.06);
    if out.flash_tint.is_none() {
        out.flash_tint = Some((Rgb::EMBER, 0.12));
    }
    if player.hp <= 0.0 {
        out.player_died = true;
        out.add_rumble(RumbleKind::Death);
    }
}

/// True while the enemy's current move ignores poise breaks.
pub fn has_hyper_armor(e: &Enemy) -> bool {
    match (e.ai_state, e.brain.current_move) {
        (EnemyAiState::Windup { total_ms, .. }, Some(m)) => {
            spec(m).hyper_armor && e.brain.windup_total == total_ms
        }
        _ => false,
    }
}

/// Visual telegraphs: cocked delayed swings, crimson glow on unparryable moves, rolls, leaps.
pub fn decorate_pose(e: &Enemy, pose: &mut ActorPose) {
    let cur = e.brain.current_move.map(spec);
    match e.ai_state {
        EnemyAiState::Windup {
            kind,
            remaining_ms,
            total_ms,
        } => {
            let s = match cur {
                Some(s) if s.kind == kind && e.brain.windup_total == total_ms => s,
                _ => spec(default_move_for_kind(e.archetype, kind)),
            };
            pose.attack_combo = s.swing;
            let elapsed = total_ms.saturating_sub(remaining_ms) as f32;
            let total = total_ms.max(1) as f32;
            let strike_ms = 90.0f32.min(total * 0.3);
            let hold = (s.hold_ms as f32).min(total - strike_ms).max(0.0);
            let draw_end = (total - strike_ms - hold).max(1.0);
            pose.attack_t = if elapsed < draw_end {
                0.28 * (elapsed / draw_end)
            } else if elapsed < draw_end + hold {
                // Cocked and trembling: the classic delayed-attack bait.
                0.28 + 0.012 * ((elapsed * 0.05).sin())
            } else {
                0.28 + 0.14 * ((elapsed - draw_end - hold) / strike_ms).clamp(0.0, 1.0)
            };
            if s.effect == MoveEffect::DrinkVial {
                pose.attack_t = 0.18;
                pose.resin_color = Some(Rgb::GOLD);
            } else if s.is_perilous() {
                pose.resin_color = Some(Rgb::BLOOD);
                if remaining_ms <= 220 {
                    pose.hit_flash = true;
                }
            } else if remaining_ms <= 160 {
                pose.hit_flash = true;
            }
        }
        EnemyAiState::Recover { remaining_ms } => {
            if let Some(s) = cur {
                pose.attack_combo = s.swing;
            }
            let total = e.brain.recover_total.max(1) as f32;
            let elapsed = total - remaining_ms as f32;
            let follow = 140.0f32.min(total * 0.4);
            pose.attack_t = if elapsed < follow {
                0.42 + 0.23 * (elapsed / follow)
            } else {
                0.65 + 0.35 * ((elapsed - follow) / (total - follow).max(1.0))
            };
        }
        EnemyAiState::Dodge {
            remaining_ms,
            total_ms,
        } => {
            let t = 1.0 - remaining_ms as f32 / total_ms.max(1) as f32;
            if e.brain.dodge_roll {
                pose.roll_t = t.clamp(0.02, 0.98);
            } else {
                pose.stagger_t = 0.22 * (t * PI).sin();
            }
        }
        EnemyAiState::Staggered { remaining_ms, .. } => {
            pose.stagger_t = (remaining_ms as f32 / 1400.0).clamp(0.2, 1.0);
        }
        _ => {}
    }
    if pose.resin_color.is_none() && e.brain.frenzy_sec > 0.0 {
        pose.resin_color = Some(Rgb::BLOOD);
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::input::FrameInput;
    use crate::engine::raytracer::RtMode;
    use crate::game::state::{AppState, GameState};

    const ALL_ARCH: [EnemyArchetype; 10] = [
        EnemyArchetype::HollowHusk,
        EnemyArchetype::AshHound,
        EnemyArchetype::BoneCrossbowman,
        EnemyArchetype::BloodFlagellant,
        EnemyArchetype::BlackIronKnight,
        EnemyArchetype::ShadowStalker,
        EnemyArchetype::Syrith,
        EnemyArchetype::Malakor,
        EnemyArchetype::Vaelor,
        EnemyArchetype::Ignis,
    ];

    fn mk(arch: EnemyArchetype) -> Enemy {
        Enemy::spawn_scaled(
            "t",
            arch,
            ZoneId::WindsweptGraveyard,
            Vec3::new(0.0, 12.0, 180.0),
            5,
            false,
        )
    }

    #[test]
    fn move_table_is_indexed_and_sane() {
        for (i, m) in MOVES.iter().enumerate() {
            assert_eq!(m.id as usize, i, "MOVES[{}] is {:?}", i, m.id);
            assert!(m.windup_ms >= 200, "{:?} windup too short", m.id);
            assert!(
                m.hold_ms < m.windup_ms,
                "{:?} hold must sit inside windup",
                m.id
            );
            assert!(
                m.lunge_ms <= m.windup_ms,
                "{:?} lunge longer than windup",
                m.id
            );
            assert!(m.min_range <= m.max_range, "{:?} bad range", m.id);
            assert!(m.swing <= 2);
            if let Some((next, p)) = m.combo {
                assert!(p > 0.0 && p <= 1.0);
                assert_ne!(next, m.id, "{:?} combos into itself", m.id);
            }
        }
    }

    #[test]
    fn every_archetype_has_a_real_moveset_with_variety() {
        for arch in ALL_ARCH {
            let set = moveset(arch);
            assert!(set.len() >= 3, "{:?} needs >= 3 moves", arch);
            let timings: std::collections::HashSet<u32> =
                set.iter().map(|&m| spec(m).windup_ms).collect();
            assert!(timings.len() >= 3, "{:?} needs varied windup timings", arch);
            assert!(
                set.iter()
                    .any(|&m| spec(m).tag == MoveTag::GapCloser || spec(m).is_ranged()),
                "{:?} needs a way to reach a distant player",
                arch
            );
            assert!(
                set.iter()
                    .any(|&m| spec(m).hold_ms > 0 || spec(m).combo.is_some()),
                "{:?} needs a delayed swing or a combo",
                arch
            );
            // Every chain target is a legal move for the same fighter.
            for &m in set {
                let mut cur = m;
                for _ in 0..6 {
                    match spec(cur).combo {
                        Some((n, _)) => cur = n,
                        None => break,
                    }
                }
            }
        }
        // Bosses own phase-2 exclusive moves.
        for arch in [
            EnemyArchetype::Syrith,
            EnemyArchetype::Malakor,
            EnemyArchetype::Vaelor,
            EnemyArchetype::Ignis,
        ] {
            assert!(
                moveset(arch).iter().any(|&m| spec(m).phase >= 2),
                "{:?} lacks phase-2 moves",
                arch
            );
            assert!(
                moveset(arch).iter().any(|&m| spec(m).is_perilous()),
                "{:?} lacks unparryable moves",
                arch
            );
            assert!(moveset(arch)
                .iter()
                .any(|&m| spec(m).hold_ms > 0 || spec(m).lunge > 0.0));
        }
    }

    #[test]
    fn phase_one_never_selects_phase_two_moves() {
        let mut e = mk(EnemyArchetype::Ignis);
        let pr = dummy_read(e.pos + Vec3::new(0.0, 0.0, 6.0));
        for _ in 0..400 {
            e.brain.move_cd = [0.0; MoveId::COUNT];
            for d in [1.0, 3.0, 6.0, 10.0] {
                if let Some(m) = {
                    let prof = profile(&e);
                    select_move(&mut e, &prof, &pr, d, false)
                } {
                    assert_eq!(spec(m).phase, 1, "phase 1 Ignis picked {:?}", m);
                }
            }
        }
        e.phase = 2;
        let mut saw_p2 = false;
        for _ in 0..400 {
            e.brain.move_cd = [0.0; MoveId::COUNT];
            if let Some(m) = {
                let prof = profile(&e);
                select_move(&mut e, &prof, &pr, 8.0, false)
            } {
                saw_p2 |= spec(m).phase == 2;
            }
        }
        assert!(saw_p2);
    }

    fn dummy_read(pos: Vec3) -> PlayerRead {
        PlayerRead {
            pos,
            zone: ZoneId::WindsweptGraveyard,
            forward: Vec3::Z,
            hp_frac: 1.0,
            using_item: false,
            guarding: false,
            rolling: false,
            sprinting: false,
            swing: None,
            in_recovery: false,
            threat_reach: 2.6,
            charging: None,
            shield_equipped: false,
            guard_counter_ready: false,
            ranged_weapon: false,
            airborne: false,
        }
    }

    #[test]
    fn hit_shapes_respect_facing_and_lanes() {
        let o = Vec3::ZERO;
        let f = Vec3::Z;
        let arc_shape = arc(2.5, 50.0);
        assert!(shape_hits(arc_shape, o, f, Vec3::new(0.0, 0.0, 2.0)));
        assert!(
            !shape_hits(arc_shape, o, f, Vec3::new(0.0, 0.0, -2.0)),
            "arc must miss behind"
        );
        assert!(
            !shape_hits(arc_shape, o, f, Vec3::new(0.0, 0.0, 3.5)),
            "arc must miss out of reach"
        );
        let ring = circle(3.0, 0.0);
        assert!(
            shape_hits(ring, o, f, Vec3::new(0.0, 0.0, -2.5)),
            "circle hits behind"
        );
        let lane = line(6.0, 0.5);
        assert!(shape_hits(lane, o, f, Vec3::new(0.2, 0.0, 5.5)));
        assert!(
            !shape_hits(lane, o, f, Vec3::new(1.5, 0.0, 3.0)),
            "lane must miss to the side"
        );
        assert!(
            !shape_hits(arc_shape, o, f, Vec3::new(0.0, 4.0, 1.5)),
            "different floor"
        );
    }

    #[test]
    fn turning_is_rate_limited() {
        let y = turn_towards(0.0, PI, 0.1);
        assert!((y - 0.1).abs() < 1e-5 || (y + 0.1).abs() < 1e-5);
        assert!(
            (turn_towards(3.1, -3.1, 0.2) - -3.1).abs() < 1e-4,
            "wraps across +-PI"
        );
    }

    #[test]
    fn brain_rng_is_deterministic_per_enemy() {
        let mut a = EnemyBrain::new("HollowHusk_01", Vec3::new(1.0, 0.0, 2.0), 10.0);
        let mut b = EnemyBrain::new("HollowHusk_01", Vec3::new(1.0, 0.0, 2.0), 10.0);
        let mut c = EnemyBrain::new("HollowHusk_02", Vec3::new(1.0, 0.0, 2.0), 10.0);
        let sa: Vec<f32> = (0..16).map(|_| a.roll()).collect();
        let sb: Vec<f32> = (0..16).map(|_| b.roll()).collect();
        let sc: Vec<f32> = (0..16).map(|_| c.roll()).collect();
        assert_eq!(sa, sb);
        assert_ne!(sa, sc);
        assert!(sa.iter().all(|v| (0.0..1.0).contains(v)));
    }

    #[test]
    fn delayed_attacks_hold_the_cocked_pose() {
        let mut e = mk(EnemyArchetype::BlackIronKnight);
        start_move(&mut e, M::KnightOverhead);
        let EnemyAiState::Windup { total_ms, .. } = e.ai_state else {
            panic!()
        };
        let s = spec(M::KnightOverhead);
        let sample = |e: &mut Enemy, elapsed: u32| {
            if let EnemyAiState::Windup { remaining_ms, .. } = &mut e.ai_state {
                *remaining_ms = total_ms - elapsed;
            }
            e.build_pose().attack_t
        };
        let draw_end = total_ms - 90 - s.hold_ms;
        let a = sample(&mut e, draw_end + 20);
        let b = sample(&mut e, draw_end + s.hold_ms - 20);
        assert!(
            (a - b).abs() < 0.03,
            "pose should hold during the delay ({} vs {})",
            a,
            b
        );
        assert!(
            e.build_pose().resin_color.is_none(),
            "parryable overhead is not perilous"
        );
        start_move(&mut e, M::KnightShieldBash);
        assert_eq!(
            e.build_pose().resin_color,
            Some(Rgb::BLOOD),
            "unparryable bash glows crimson"
        );
    }

    fn arena(arch_id: &str) -> (GameState, usize) {
        let tmp = std::env::temp_dir().join(format!("ash_iron_ai_{}.json", arch_id));
        let mut st = GameState::new(Some(tmp), Some(RtMode::Off), None, 80, 24);
        st.app_state = AppState::Playing;
        let idx = st
            .enemies
            .iter()
            .position(|e| e.id == arch_id)
            .expect("enemy id");
        let e = &st.enemies[idx];
        st.player.zone = e.zone;
        st.player.pos = e.pos + Vec3::new(0.0, 0.0, -2.0);
        st.player.hp = st.player.max_hp * 50.0;
        st.player.max_hp *= 50.0;
        (st, idx)
    }

    fn run(st: &mut GameState, secs: f32) {
        let input = FrameInput::default();
        let steps = (secs / 0.016) as usize;
        for _ in 0..steps {
            st.step_simulation(0.016, &input, None);
        }
    }

    #[test]
    fn husk_engages_and_lands_hits_on_an_idle_player() {
        let (mut st, idx) = arena("HollowHusk_01");
        let hp0 = st.player.hp;
        let mut used = std::collections::HashSet::new();
        let input = FrameInput::default();
        for _ in 0..(8.0 / 0.016) as usize {
            st.step_simulation(0.016, &input, None);
            if let Some(m) = st.enemies[idx].brain.current_move {
                used.insert(m);
            }
        }
        assert!(st.enemies[idx].brain.alerted);
        assert!(st.player.hp < hp0, "husk should hurt an idle player");
        assert!(!used.is_empty());
    }

    #[test]
    fn knight_switches_to_guard_break_against_a_turtling_player() {
        let (mut st, idx) = arena("BlackIronKnight_01");
        let mut used = std::collections::HashSet::new();
        let input = FrameInput {
            guard_held: true,
            ..Default::default()
        };
        for _ in 0..(20.0 / 0.016) as usize {
            st.player.stamina = st.player.max_stamina;
            st.step_simulation(0.016, &input, None);
            if let Some(m) = st.enemies[idx].brain.current_move {
                used.insert(m);
            }
        }
        assert!(used.contains(&M::KnightShieldBash), "used: {:?}", used);
    }

    #[test]
    fn enemies_leash_back_home_when_dragged_too_far() {
        let (mut st, idx) = arena("HollowHusk_02");
        run(&mut st, 0.5);
        assert!(st.enemies[idx].brain.alerted);
        // Drag the husk far away from home and hide the player.
        let home = st.enemies[idx].spawn_pos;
        st.enemies[idx].pos = home + Vec3::new(-30.0, 0.0, 0.0);
        st.player.pos = home + Vec3::new(-30.0, 0.0, 30.0);
        st.enemies[idx].hp = st.enemies[idx].max_hp * 0.5;
        run(&mut st, 0.2);
        assert_eq!(st.enemies[idx].ai_state, EnemyAiState::Returning);
        run(&mut st, 20.0);
        assert!(
            st.enemies[idx].pos.distance(home) < 2.0,
            "husk should walk back home"
        );
        assert!(
            (st.enemies[idx].hp - st.enemies[idx].max_hp).abs() < 1.0,
            "and reset its health"
        );
    }

    #[test]
    fn attack_tokens_cap_simultaneous_melee_attackers() {
        let mut e = mk(EnemyArchetype::HollowHusk);
        let pr = dummy_read(e.pos + Vec3::new(0.0, 0.0, 1.5));
        let committed = AllySnap {
            pos: pr.pos + Vec3::new(1.0, 0.0, 0.0),
            zone: pr.zone,
            alive: true,
            melee_committed: true,
            radius: 0.5,
        };
        let allies = vec![AllySnap::of(&e), committed, committed];
        assert_eq!(melee_tokens_in_use(0, &allies, &pr), 2);
        assert!(!profile(&e).token_exempt);
        e.brain.alerted = true;
        e.attack_cooldown = 0.0;
        e.yaw = 0.0;
        let tmp = std::env::temp_dir().join("ash_iron_ai_tokens.json");
        let st = GameState::new(Some(tmp), Some(RtMode::Off), None, 80, 24);
        let nav = Nav {
            world: &st.world,
            unlocked_shortcuts: &st.unlocked_shortcuts,
            defeated_bosses: &st.defeated_bosses,
            destroyed_walls: &st.destroyed_walls,
            rt_scene: Some(&st.rt_scene),
            active_mask: crate::game::world3d::World3D::compute_rt_mask_full(
                &st.unlocked_shortcuts,
                &st.defeated_bosses,
                &st.destroyed_walls,
            ),
        };
        for _ in 0..200 {
            e.brain.think_timer = 0.0;
            e.attack_cooldown = 0.0;
            let prof = profile(&e);
            engage(&mut e, 0, &prof, &pr, &allies, &nav, 0.016);
            assert!(
                !matches!(e.ai_state, EnemyAiState::Windup { .. }),
                "third attacker must wait"
            );
        }
    }

    #[test]
    fn stalkers_dodge_incoming_swings_but_husks_do_not() {
        let tmp = std::env::temp_dir().join("ash_iron_ai_dodge.json");
        let st = GameState::new(Some(tmp), Some(RtMode::Off), None, 80, 24);
        let nav = Nav {
            world: &st.world,
            unlocked_shortcuts: &st.unlocked_shortcuts,
            defeated_bosses: &st.defeated_bosses,
            destroyed_walls: &st.destroyed_walls,
            rt_scene: Some(&st.rt_scene),
            active_mask: crate::game::world3d::World3D::compute_rt_mask_full(
                &st.unlocked_shortcuts,
                &st.defeated_bosses,
                &st.destroyed_walls,
            ),
        };
        let mut dodges = [0u32; 2];
        for (slot, arch) in [EnemyArchetype::ShadowStalker, EnemyArchetype::HollowHusk]
            .into_iter()
            .enumerate()
        {
            for seed in 0..60u32 {
                let mut e = mk(arch);
                e.brain.rng = 0x1234_5678 ^ seed.wrapping_mul(2_654_435_761);
                e.brain.alerted = true;
                e.illuminated = true;
                e.attack_cooldown = 5.0;
                let mut pr = dummy_read(e.pos + Vec3::new(0.0, 0.0, 1.8));
                pr.swing = Some((200, 400));
                let allies = vec![AllySnap::of(&e)];
                let prof = profile(&e);
                engage(&mut e, 0, &prof, &pr, &allies, &nav, 0.016);
                if matches!(e.ai_state, EnemyAiState::Dodge { .. }) {
                    dodges[slot] += 1;
                }
            }
        }
        assert!(dodges[0] >= 20, "stalker dodged only {}/60", dodges[0]);
        assert_eq!(dodges[1], 0, "husks never dodge");
    }

    #[test]
    fn forced_headless_windups_keep_legacy_semantics() {
        let mut e = mk(EnemyArchetype::BoneCrossbowman);
        e.ai_state = EnemyAiState::Windup {
            kind: EnemyAttackKind::Bolt,
            remaining_ms: 48,
            total_ms: 48,
        };
        let pose = e.build_pose();
        assert!(pose.attack_t >= 0.0);
        assert_eq!(
            default_move_for_kind(EnemyArchetype::BoneCrossbowman, EnemyAttackKind::Bolt),
            M::XbowQuickShot
        );
        assert_eq!(
            default_move_for_kind(EnemyArchetype::Vaelor, EnemyAttackKind::DarknessCast),
            M::VaelorDarknessCast
        );
        assert_eq!(
            default_move_for_kind(EnemyArchetype::HollowHusk, EnemyAttackKind::Slam),
            M::HuskSlash
        );
    }

    fn nav_fixture() -> GameState {
        let tmp = std::env::temp_dir().join("ash_iron_ai_nav.json");
        GameState::new(Some(tmp), Some(RtMode::Off), None, 80, 24)
    }

    fn count_outcomes(
        arch: EnemyArchetype,
        pr: PlayerRead,
        setup: impl Fn(&mut Enemy),
        pred: impl Fn(&Enemy) -> bool,
    ) -> u32 {
        let st = nav_fixture();
        let nav = Nav {
            world: &st.world,
            unlocked_shortcuts: &st.unlocked_shortcuts,
            defeated_bosses: &st.defeated_bosses,
            destroyed_walls: &st.destroyed_walls,
            rt_scene: Some(&st.rt_scene),
            active_mask: crate::game::world3d::World3D::compute_rt_mask_full(
                &st.unlocked_shortcuts,
                &st.defeated_bosses,
                &st.destroyed_walls,
            ),
        };
        let mut hits = 0;
        for seed in 0..60u32 {
            let mut e = mk(arch);
            e.brain.rng = 0x0BAD_5EED ^ seed.wrapping_mul(2_654_435_761);
            e.brain.alerted = true;
            e.brain.has_los = true;
            e.illuminated = true;
            e.yaw = 0.0;
            setup(&mut e);
            let mut pr = pr;
            pr.pos = e.pos + (pr.pos - Vec3::ZERO);
            let allies = vec![AllySnap::of(&e)];
            let prof = profile(&e);
            engage(&mut e, 0, &prof, &pr, &allies, &nav, 0.016);
            if pred(&e) {
                hits += 1;
            }
        }
        hits
    }

    #[test]
    fn early_heavy_charges_get_punished_through_the_attack_cooldown() {
        let mut pr = dummy_read(Vec3::new(0.0, 0.0, 1.8));
        pr.charging = Some((120, 900, false));
        let punished = count_outcomes(
            EnemyArchetype::BloodFlagellant,
            pr,
            |e| e.attack_cooldown = 0.5,
            |e| matches!(e.ai_state, EnemyAiState::Windup { .. }),
        );
        assert!(punished >= 30, "flagellant punished only {}/60 slow charges", punished);
        // Without a charge the same cooldown holds them back.
        let calm = count_outcomes(
            EnemyArchetype::BloodFlagellant,
            dummy_read(Vec3::new(0.0, 0.0, 1.8)),
            |e| e.attack_cooldown = 0.5,
            |e| matches!(e.ai_state, EnemyAiState::Windup { .. }),
        );
        assert_eq!(calm, 0);
    }

    #[test]
    fn fully_coiled_heavies_make_careful_fighters_step_out() {
        let mut pr = dummy_read(Vec3::new(0.0, 0.0, 2.0));
        pr.charging = Some((800, 900, false));
        let fled = count_outcomes(
            EnemyArchetype::ShadowStalker,
            pr,
            |e| e.attack_cooldown = 3.0,
            |e| matches!(e.ai_state, EnemyAiState::Dodge { .. }),
        );
        assert_eq!(fled, 60, "stalkers always leave the reach of a full charge");
        let brave = count_outcomes(
            EnemyArchetype::HollowHusk,
            pr,
            |e| e.attack_cooldown = 3.0,
            |e| matches!(e.ai_state, EnemyAiState::Dodge { .. }),
        );
        assert_eq!(brave, 0, "mindless husks do not read charges");
    }

    #[test]
    fn channelled_spells_draw_fire_from_marksmen() {
        let mut pr = dummy_read(Vec3::new(0.0, 0.0, 9.0));
        pr.charging = Some((200, 1200, true));
        let shots = count_outcomes(
            EnemyArchetype::BoneCrossbowman,
            pr,
            |e| e.attack_cooldown = 0.5,
            |e| matches!(e.ai_state, EnemyAiState::Windup { kind: EnemyAttackKind::Bolt, .. }),
        );
        assert!(shots >= 50, "crossbowmen shot only {}/60 casters", shots);
    }

    #[test]
    fn careful_fighters_abort_combos_into_a_guard_counter() {
        let mut pr = dummy_read(Vec3::new(0.0, 0.0, 1.6));
        pr.guard_counter_ready = true;
        let mut knight = mk(EnemyArchetype::BlackIronKnight);
        knight.yaw = 0.0;
        pr.pos += knight.pos;
        knight.brain.queued_move = Some(M::KnightCut);
        let kp = profile(&knight);
        finish_recovery(&mut knight, &kp, &pr);
        assert!(knight.brain.queued_move.is_none());
        assert!(!matches!(knight.ai_state, EnemyAiState::Windup { .. }));
        let mut husk = mk(EnemyArchetype::HollowHusk);
        husk.yaw = 0.0;
        husk.brain.queued_move = Some(M::HuskBackhand);
        let hp = profile(&husk);
        finish_recovery(&mut husk, &hp, &pr);
        assert!(
            matches!(husk.ai_state, EnemyAiState::Windup { .. }),
            "husks keep swinging into the block"
        );
    }

    #[test]
    fn player_read_tracks_charges_shields_and_guard_counters() {
        use crate::game::shields::{HandEquipment, ShieldId};
        let mut st = nav_fixture();
        st.player.action = PlayerAction::Charging {
            elapsed_ms: 300,
            max_charge_ms: 900,
            is_left: false,
            is_magic: false,
        };
        st.player.equip_left_hand(HandEquipment::Shield(ShieldId::TowerGreatshield));
        st.player.guard_counter_window = 0.4;
        let pr = PlayerRead::from_player(&st.player);
        assert_eq!(pr.charging, Some((300, 900, false)));
        assert!((pr.charge_ratio() - 1.0 / 3.0).abs() < 1e-3);
        assert!(pr.shield_equipped);
        assert!(pr.guard_counter_ready);
        st.player.equip_left_hand(HandEquipment::Empty);
        st.player.action = PlayerAction::Idle;
        st.player.guard_counter_window = 0.0;
        let pr = PlayerRead::from_player(&st.player);
        assert!(pr.charging.is_none() && !pr.shield_equipped && !pr.guard_counter_ready);
    }

    #[test]
    fn bosses_roar_on_phase_two_and_gain_hyper_armor_on_big_swings() {
        let (mut st, idx) = arena("Malakor");
        run(&mut st, 0.3);
        st.enemies[idx].phase = 2;
        let input = FrameInput::default();
        let mut roared = false;
        for _ in 0..(4.0 / 0.016) as usize {
            st.step_simulation(0.016, &input, None);
            if st.enemies[idx].brain.current_move == Some(M::BossPhaseRoar)
                && matches!(st.enemies[idx].ai_state, EnemyAiState::Windup { .. })
            {
                assert!(has_hyper_armor(&st.enemies[idx]));
                roared = true;
                break;
            }
        }
        assert!(roared, "Malakor should roar when entering phase 2");
    }
}

#[cfg(test)]
mod behaviour_report {
    use super::*;
    use crate::engine::input::FrameInput;
    use crate::engine::raytracer::RtMode;
    use crate::game::state::{AppState, GameState};

    #[test]
    #[ignore]
    fn report() {
        let ids: Vec<String> = {
            let st = GameState::new(
                Some(std::env::temp_dir().join("aai_rep0.json")),
                Some(RtMode::Off),
                None,
                80,
                24,
            );
            st.enemies.iter().map(|e| e.id.clone()).collect()
        };
        for attack in [false, true] {
            println!(
                "=== player {} ===",
                if attack {
                    "ATTACKING every 1.1s"
                } else {
                    "IDLE"
                }
            );
            for id in &ids {
                let tmp = std::env::temp_dir().join(format!("aai_rep_{}.json", id));
                let _ = std::fs::remove_file(&tmp);
                let mut st = GameState::new(Some(tmp), Some(RtMode::Off), None, 80, 24);
                st.app_state = AppState::Playing;
                let idx = st.enemies.iter().position(|e| &e.id == id).unwrap();
                let e = &st.enemies[idx];
                st.player.zone = e.zone;
                st.player.pos = e.pos + e.forward() * 3.0;
                st.player.max_hp *= 200.0;
                st.player.hp = st.player.max_hp;
                let mut used: std::collections::BTreeMap<String, u32> = Default::default();
                let mut last = None;
                let mut dodges = 0;
                let mut prev_dodge = false;
                let mut idle_frames = 0u32;
                let mut max_idle = 0u32;
                let hp0 = st.player.hp;
                let t0 = std::time::Instant::now();
                let frames = (20.0 / 0.016) as usize;
                for f in 0..frames {
                    let mut input = FrameInput::default();
                    if attack && f % 69 == 0 {
                        input.light_attack = true;
                    }
                    if attack {
                        // keep facing the enemy
                        let to = st.enemies[idx].pos - st.player.pos;
                        st.player.yaw = to.x.atan2(to.z);
                    }
                    let before = st.enemies[idx].pos;
                    st.step_simulation(0.016, &input, None);
                    if st.app_state != AppState::Playing {
                        st.app_state = AppState::Playing;
                    }
                    let e = &st.enemies[idx];
                    if !e.alive {
                        break;
                    }
                    let cur = e.brain.current_move;
                    if let Some(m) = cur.filter(|_| cur != last) {
                        *used.entry(spec(m).name.to_string()).or_default() += 1;
                    }
                    last = cur;
                    let dodging = matches!(e.ai_state, EnemyAiState::Dodge { .. });
                    if dodging && !prev_dodge {
                        dodges += 1;
                    }
                    prev_dodge = dodging;
                    let still = e.pos.distance(before) < 1e-4;
                    if e.brain.alerted && still && matches!(e.ai_state, EnemyAiState::Chase) {
                        idle_frames += 1;
                        max_idle = max_idle.max(idle_frames);
                    } else {
                        idle_frames = 0;
                    }
                }
                let e = &st.enemies[idx];
                println!(
                    "{:<22} lv{:<2} alive={} alerted={} dmg_to_player={:>7.1} dodges={} max_stuck_s={:.2} dist={:.1} ms={:.1} moves={:?}",
                    id, e.level, e.alive, e.brain.alerted, hp0 - st.player.hp, dodges,
                    max_idle as f32 * 0.016, e.pos.distance(st.player.pos), t0.elapsed().as_secs_f32() * 1000.0, used
                );
            }
        }
    }
}

#[cfg(test)]
mod phase2_report {
    use super::*;
    use crate::engine::input::FrameInput;
    use crate::engine::raytracer::RtMode;
    use crate::game::state::{AppState, GameState};

    #[test]
    #[ignore]
    fn report_phase2() {
        for id in ["Syrith", "Malakor", "Vaelor", "Ignis"] {
            for kite in [false, true] {
                let tmp = std::env::temp_dir().join(format!("aai_p2_{}.json", id));
                let _ = std::fs::remove_file(&tmp);
                let mut st = GameState::new(Some(tmp), Some(RtMode::Off), None, 80, 24);
                st.app_state = AppState::Playing;
                let idx = st.enemies.iter().position(|e| e.id == id).unwrap();
                st.player.zone = st.enemies[idx].zone;
                st.player.pos = st.enemies[idx].pos + st.enemies[idx].forward() * 3.0;
                st.player.max_hp *= 500.0;
                st.player.hp = st.player.max_hp;
                st.enemies[idx].hp = st.enemies[idx].max_hp * 0.45;
                st.enemies[idx].phase = 2;
                let mut used: std::collections::BTreeMap<&str, u32> = Default::default();
                let mut last = None;
                let mut max_air = 0.0f32;
                let mut fires = 0usize;
                let center = st.player.pos;
                for f in 0..(30.0 / 0.016) as usize {
                    if kite {
                        // circle-strafe at ~7m to provoke gap closers and ranged moves
                        let a = f as f32 * 0.016 * 0.6;
                        let target = center + Vec3::new(a.cos() * 7.0, 0.0, a.sin() * 7.0);
                        let d = target - st.player.pos;
                        if d.length() > 0.05 {
                            let (np, _, _) = st.world.move_actor(
                                st.player.pos,
                                d.normalize() * (4.0f32 * 0.016).min(d.length()),
                                0.4,
                                &st.unlocked_shortcuts,
                                &st.defeated_bosses,
                            );
                            st.player.pos = np;
                        }
                    }
                    st.step_simulation(0.016, &FrameInput::default(), None);
                    if st.app_state != AppState::Playing {
                        st.app_state = AppState::Playing;
                    }
                    let e = &st.enemies[idx];
                    max_air = max_air.max(e.brain.air_height);
                    fires = fires.max(st.fire_patches.iter().filter(|p| !p.from_player).count());
                    let cur = e.brain.current_move;
                    if let Some(m) = cur.filter(|_| cur != last) {
                        *used.entry(spec(m).name).or_default() += 1;
                    }
                    last = cur;
                }
                println!(
                    "{:<8} {} max_leap={:.1}m max_fire_patches={} moves={:?}",
                    id,
                    if kite { "KITE" } else { "IDLE" },
                    max_air,
                    fires,
                    used
                );
            }
        }
    }
}
