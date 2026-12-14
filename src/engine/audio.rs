//! Real-time 44.1kHz Stereo 3D Procedural Audio Synthesizer & Mixer.
//!
//! Synthesizes all sound effects and continuous environmental ambience in pure Rust
//! with zero external asset files and zero extra Cargo dependencies (uses native
//! Win32 `winmm.dll` `waveOut` streaming on Windows, with a headless mixer for tests).
//!
//! Features:
//! - True 3D stereo panning & inverse-square distance attenuation
//! - Continuous multi-layer environmental ambience (wind gusts, crackling fires/torches,
//!   rushing water & cave drips, clockwork gears, forge furnace, cathedral choir, void drone)
//! - Surface-aware footsteps, jumps, landings & armor weight foley (11 surface materials)
//! - Bespoke vocal synthesizer profiles for all 20 enemy & boss archetypes (Idle/Attack/Hurt/Death/PhaseRoar)
//! - Comprehensive weapon & combat SFX (swings, charge hum + full chime, flesh/pierce/blunt/critical hits,
//!   wall spark clangs, shield blocks, guard breaks, Souls-like parry gong, bows/crossbows, spells, items)

use glam::Vec3;
use std::f32::consts::{PI as PI_F, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

pub const SAMPLE_RATE: f32 = 44_100.0;
pub const SAMPLE_RATE_U32: u32 = 44_100;
const MAX_VOICES: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
    Stone,
    WetStone,
    Metal,
    Wood,
    Water,
    Snow,
    Ice,
    Grass,
    Ash,
    Lava,
    Cloth,
}

impl SurfaceKind {
    pub fn from_material(mat: u8) -> Self {
        use crate::engine::renderer3d::*;
        match mat {
            MAT_WET_STONE | MAT_MOSSY_STONE | MAT_CARVED_MARBLE => Self::WetStone,
            MAT_METAL | MAT_POLISHED_METAL | MAT_RUSTED_IRON => Self::Metal,
            MAT_WOOD => Self::Wood,
            MAT_WATER => Self::Water,
            MAT_SNOW => Self::Snow,
            MAT_ICE | MAT_GLASS => Self::Ice,
            MAT_GRASS | MAT_FOLIAGE => Self::Grass,
            MAT_LAVA => Self::Lava,
            MAT_CLOTH => Self::Cloth,
            MAT_VOID => Self::Ash,
            MAT_STONE | MAT_DIRT_PATH | MAT_CRACKED_STONE | MAT_VOLCANIC_BASALT
            | MAT_SCORCHED_STONE | MAT_COBBLE_ROAD => Self::Stone,
            _ => Self::Stone,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitSoundKind {
    Slash,
    Thrust,
    Strike,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementSoundKind {
    Physical,
    Fire,
    Frost,
    Arcane,
    Bleed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterVoiceIntent {
    Idle,
    Attack,
    Hurt,
    Death,
    PhaseRoar,
}

#[derive(Debug, Clone, Copy)]
pub enum SoundEvent {
    Footstep {
        surface: SurfaceKind,
        sprinting: bool,
        armor_weight: f32,
    },
    Jump {
        surface: SurfaceKind,
    },
    Land {
        surface: SurfaceKind,
        impact: f32,
    },
    DodgeRoll {
        armor_weight: f32,
    },
    ClimbStep {
        is_metal: bool,
    },
    WeaponSwing {
        weight: f32,
        is_heavy: bool,
        is_unarmed: bool,
        is_thrust: bool,
    },
    WeaponChargeFull {
        is_magic: bool,
    },
    WeaponHitEnemy {
        damage_type: HitSoundKind,
        is_heavy: bool,
        is_critical: bool,
        element: ElementSoundKind,
    },
    WeaponHitWall {
        is_metal_surface: bool,
    },
    ShieldBlock {
        is_heavy_shield: bool,
        is_two_hand_weapon: bool,
    },
    GuardBreak,
    ParryClang,
    PlayerHurt {
        heavy: bool,
    },
    BowRelease {
        is_crossbow: bool,
        is_greatbow: bool,
    },
    SpellCast {
        element: ElementSoundKind,
    },
    ProjectileImpact {
        is_explosive: bool,
        is_flashbang: bool,
        is_firebomb: bool,
    },
    WeaponTransform,
    TwoHandToggle {
        two_handing: bool,
    },
    MonsterVoice {
        archetype_id: u8,
        intent: MonsterVoiceIntent,
    },
    DrinkFlask,
    ThrowItem,
    ChestOpen,
    LootPickup,
    TombRest,
    DoorUnlock,
    WallShatter,
    TrapSpikeSnap,
    TrapBladeWhoosh,
    TrapFireVent,
    TrapPoisonHiss,
    TrapBoulderRoll,
    TrapCageDrop,
    TrapCrushSlam,
    TrapDartFire,
    TrapCrumbleCrack,
    TrapLeverPull,
    UiClick,
    UiConfirm,
    BossDefeated,
    PlayerDeath,
    // --- Open world, weather & travel ---
    /// Lightning crack + rolling rumble; `distance` in km (0 = overhead, 3 = far away).
    Thunder {
        distance: f32,
    },
    HorseHoof {
        gallop: bool,
        surface: SurfaceKind,
    },
    HorseNeigh,
    HorseSnort,
    WaterSplash {
        big: bool,
    },
    SwimStroke,
    LanternToggle {
        raise: bool,
    },
    MapPaper {
        open: bool,
    },
    LocationDiscovered,
    Springboard,
    FogGateWhoosh,
    LiftChain,
    LevelUp,
    EnemyStep {
        heavy: bool,
    },
    /// Town bell toll (`distant`: heard from outside the town, muffled).
    HourBell {
        distant: bool,
    },
    NpcGreet,
    IceSkid,
}

/// Continuous per-frame environmental & charge parameters smoothly interpolated by the mixer.
#[derive(Debug, Clone, Copy, Default)]
pub struct AmbienceState {
    pub wind_intensity: f32,
    pub wind_pitch: f32,
    pub fire_proximity: f32,
    pub fire_pan: f32,
    pub water_proximity: f32,
    pub water_pan: f32,
    pub cave_drip_rate: f32,
    pub clockwork_intensity: f32,
    pub forge_intensity: f32,
    pub cathedral_choir: f32,
    pub void_hum: f32,
    pub charge_level: f32,
    pub charge_is_magic: bool,
    /// Rain loudness `[0, 1]`.
    pub rain: f32,
    /// `[0, 1]`: 1 = sheltered under a roof (rain drums, muffled).
    pub rain_indoor: f32,
    /// Daytime birdsong `[0, 1]`.
    pub birds: f32,
    /// Night crickets & owls `[0, 1]`.
    pub crickets: f32,
    /// Sea surf on a nearby shore `[0, 1]` and its pan.
    pub surf: f32,
    pub surf_pan: f32,
}

enum AudioCommand {
    Play {
        event: SoundEvent,
        world_pos: Option<Vec3>,
    },
    UpdateListener {
        pos: Vec3,
        right: Vec3,
    },
    UpdateAmbience(AmbienceState),
    SetMasterVolume(f32),
    SetMuted(bool),
}

/// Public handle owned by `GameState`. Thread-safe, non-blocking, and safe in headless/test mode.
pub struct AudioEngine {
    tx: Option<Sender<AudioCommand>>,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    pub master_volume: f32,
    pub muted: bool,
}

impl AudioEngine {
    /// Creates an audio engine. When `start_hardware` is false (e.g. headless mode or unit tests),
    /// no OS audio device is opened and calls are zero-cost no-ops.
    pub fn new(start_hardware: bool, master_volume: f32) -> Self {
        let vol = master_volume.clamp(0.0, 1.0);
        let running = Arc::new(AtomicBool::new(false));
        if !start_hardware || cfg!(test) {
            return Self {
                tx: None,
                running,
                worker: None,
                master_volume: vol,
                muted: false,
            };
        }

        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::channel();
            running.store(true, Ordering::SeqCst);
            let run_flag = Arc::clone(&running);
            let worker = thread::Builder::new()
                .name("ash-iron-audio".to_string())
                .spawn(move || {
                    winmm_audio_loop(rx, run_flag, vol);
                })
                .ok();
            if worker.is_some() {
                return Self {
                    tx: Some(tx),
                    running,
                    worker,
                    master_volume: vol,
                    muted: false,
                };
            }
        }

        Self {
            tx: None,
            running,
            worker: None,
            master_volume: vol,
            muted: false,
        }
    }

    #[inline]
    pub fn play(&self, event: SoundEvent, world_pos: Option<Vec3>) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(AudioCommand::Play { event, world_pos });
        }
    }

    #[inline]
    pub fn update_listener(&self, pos: Vec3, right: Vec3) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(AudioCommand::UpdateListener { pos, right });
        }
    }

    #[inline]
    pub fn update_ambience(&self, ambience: AmbienceState) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(AudioCommand::UpdateAmbience(ambience));
        }
    }

    pub fn set_master_volume(&mut self, vol: f32) {
        self.master_volume = vol.clamp(0.0, 1.0);
        if let Some(ref tx) = self.tx {
            let _ = tx.send(AudioCommand::SetMasterVolume(self.master_volume));
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(ref tx) = self.tx {
            let _ = tx.send(AudioCommand::SetMuted(muted));
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.tx.take();
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

// ---------------------------------------------------------------------------
// Fast Deterministic Audio PRNG & Simple Filters
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct AudioRng(u64);

impl AudioRng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }

    /// White noise in `[-1.0, 1.0]`.
    #[inline]
    fn white(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Uniform float in `[0.0, 1.0]`.
    #[inline]
    fn unit(&mut self) -> f32 {
        self.next_u32() as f32 / u32::MAX as f32
    }
}

#[derive(Clone, Copy, Default)]
struct StateVarFilter {
    low: f32,
    band: f32,
}

impl StateVarFilter {
    /// Returns `(lowpass, bandpass, highpass)` for `freq_hz` and damping `q_inv` (`0.05..=2.0`).
    #[inline]
    fn process(&mut self, input: f32, freq_hz: f32, q_inv: f32) -> (f32, f32, f32) {
        let f = (2.0 * (std::f32::consts::PI * freq_hz.clamp(25.0, 16_000.0) / SAMPLE_RATE).sin())
            .clamp(0.001, 1.85);
        self.low += f * self.band;
        let high = input - self.low - q_inv.clamp(0.05, 2.0) * self.band;
        self.band += f * high;
        // Guard against blowups
        if !self.low.is_finite() || !self.band.is_finite() {
            self.low = 0.0;
            self.band = 0.0;
        }
        (self.low, self.band, high)
    }
}

// ---------------------------------------------------------------------------
// Bespoke Monster Vocal Profiles (All 20 Archetypes!)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct MonsterVoiceProfile {
    pub base_hz: f32,
    pub end_hz: f32,
    pub formant_hz: f32,
    pub fm_rate_hz: f32,
    pub fm_depth: f32,
    pub noise_mix: f32,
    pub metallic_ring: f32,
    pub harmonic_grit: f32,
    pub duration_sec: f32,
}

pub fn monster_voice_profile(archetype_id: u8) -> MonsterVoiceProfile {
    match archetype_id {
        // 0: HollowHusk — raspy hollow zombie groan
        0 => MonsterVoiceProfile {
            base_hz: 118.0, end_hz: 82.0, formant_hz: 520.0, fm_rate_hz: 24.0, fm_depth: 0.25,
            noise_mix: 0.45, metallic_ring: 0.0, harmonic_grit: 0.55, duration_sec: 0.52,
        },
        // 1: AshHound — snarling feral canine growl / bark
        1 => MonsterVoiceProfile {
            base_hz: 195.0, end_hz: 130.0, formant_hz: 980.0, fm_rate_hz: 42.0, fm_depth: 0.40,
            noise_mix: 0.35, metallic_ring: 0.0, harmonic_grit: 0.75, duration_sec: 0.32,
        },
        // 2: BoneCrossbowman — dry clattering bone rattle & hollow jaw click
        2 => MonsterVoiceProfile {
            base_hz: 310.0, end_hz: 210.0, formant_hz: 1650.0, fm_rate_hz: 58.0, fm_depth: 0.55,
            noise_mix: 0.65, metallic_ring: 0.15, harmonic_grit: 0.40, duration_sec: 0.28,
        },
        // 3: BloodFlagellant — manic shrieking zealot wail
        3 => MonsterVoiceProfile {
            base_hz: 360.0, end_hz: 265.0, formant_hz: 1420.0, fm_rate_hz: 16.0, fm_depth: 0.30,
            noise_mix: 0.32, metallic_ring: 0.0, harmonic_grit: 0.80, duration_sec: 0.48,
        },
        // 4: BlackIronKnight — deep helm-echoed armored war bark
        4 => MonsterVoiceProfile {
            base_hz: 105.0, end_hz: 84.0, formant_hz: 680.0, fm_rate_hz: 18.0, fm_depth: 0.18,
            noise_mix: 0.20, metallic_ring: 0.55, harmonic_grit: 0.60, duration_sec: 0.46,
        },
        // 5: ShadowStalker — eerie whispered hiss & predatory chitter
        5 => MonsterVoiceProfile {
            base_hz: 580.0, end_hz: 410.0, formant_hz: 2600.0, fm_rate_hz: 65.0, fm_depth: 0.35,
            noise_mix: 0.72, metallic_ring: 0.10, harmonic_grit: 0.30, duration_sec: 0.38,
        },
        // 6: RootboundWraith — haunting spectral wail with ghostly vibrato
        6 => MonsterVoiceProfile {
            base_hz: 490.0, end_hz: 350.0, formant_hz: 1180.0, fm_rate_hz: 7.5, fm_depth: 0.18,
            noise_mix: 0.42, metallic_ring: 0.20, harmonic_grit: 0.22, duration_sec: 0.72,
        },
        // 7: PlagueAcolyte — wet raspy choking cough & bubbling rasp
        7 => MonsterVoiceProfile {
            base_hz: 155.0, end_hz: 108.0, formant_hz: 740.0, fm_rate_hz: 34.0, fm_depth: 0.48,
            noise_mix: 0.58, metallic_ring: 0.0, harmonic_grit: 0.65, duration_sec: 0.50,
        },
        // 8: ClockworkSentinel — resonant brass servo whir & steam hiss
        8 => MonsterVoiceProfile {
            base_hz: 245.0, end_hz: 320.0, formant_hz: 1950.0, fm_rate_hz: 28.0, fm_depth: 0.22,
            noise_mix: 0.40, metallic_ring: 0.85, harmonic_grit: 0.45, duration_sec: 0.44,
        },
        // 9: CanopySporeling — alien warbling fungal chirp & spore puff
        9 => MonsterVoiceProfile {
            base_hz: 420.0, end_hz: 640.0, formant_hz: 1500.0, fm_rate_hz: 21.0, fm_depth: 0.52,
            noise_mix: 0.38, metallic_ring: 0.05, harmonic_grit: 0.25, duration_sec: 0.36,
        },
        // 10: ForgeGolem — colossal grinding stone-and-iron furnace groan
        10 => MonsterVoiceProfile {
            base_hz: 66.0, end_hz: 52.0, formant_hz: 380.0, fm_rate_hz: 14.0, fm_depth: 0.30,
            noise_mix: 0.35, metallic_ring: 0.65, harmonic_grit: 0.85, duration_sec: 0.68,
        },
        // 11: FrostRevenant — icy crystalline shriek with glassy overtones
        11 => MonsterVoiceProfile {
            base_hz: 680.0, end_hz: 520.0, formant_hz: 2800.0, fm_rate_hz: 11.0, fm_depth: 0.22,
            noise_mix: 0.30, metallic_ring: 0.90, harmonic_grit: 0.35, duration_sec: 0.58,
        },
        // 12: CathedralCantor — dissonant haunting choral hymn drone
        12 => MonsterVoiceProfile {
            base_hz: 293.66, end_hz: 277.18, formant_hz: 960.0, fm_rate_hz: 5.5, fm_depth: 0.08,
            noise_mix: 0.14, metallic_ring: 0.35, harmonic_grit: 0.18, duration_sec: 0.78,
        },
        // 13: AbyssalStarborn — cosmic FM-modulated alien warble + void sub
        13 => MonsterVoiceProfile {
            base_hz: 180.0, end_hz: 390.0, formant_hz: 1350.0, fm_rate_hz: 9.0, fm_depth: 0.78,
            noise_mix: 0.25, metallic_ring: 0.55, harmonic_grit: 0.40, duration_sec: 0.66,
        },
        // 14: Boss Syrith — terrifying dual-harmonic banshee screech
        14 => MonsterVoiceProfile {
            base_hz: 540.0, end_hz: 760.0, formant_hz: 2100.0, fm_rate_hz: 15.0, fm_depth: 0.32,
            noise_mix: 0.40, metallic_ring: 0.30, harmonic_grit: 0.70, duration_sec: 0.92,
        },
        // 15: Boss Malakor — iron ossuary colossus bellow
        15 => MonsterVoiceProfile {
            base_hz: 74.0, end_hz: 54.0, formant_hz: 440.0, fm_rate_hz: 19.0, fm_depth: 0.34,
            noise_mix: 0.28, metallic_ring: 0.72, harmonic_grit: 0.88, duration_sec: 0.95,
        },
        // 16: Boss Vaelor — noble hollow warlord roar with steel resonance
        16 => MonsterVoiceProfile {
            base_hz: 112.0, end_hz: 78.0, formant_hz: 620.0, fm_rate_hz: 13.0, fm_depth: 0.22,
            noise_mix: 0.24, metallic_ring: 0.45, harmonic_grit: 0.72, duration_sec: 0.88,
        },
        // 17: Boss Ignis — volcanic hellfire dragon-sovereign roar
        17 => MonsterVoiceProfile {
            base_hz: 86.0, end_hz: 58.0, formant_hz: 540.0, fm_rate_hz: 28.0, fm_depth: 0.42,
            noise_mix: 0.52, metallic_ring: 0.25, harmonic_grit: 0.95, duration_sec: 1.05,
        },
        // 18: Boss Ferrum — steam-driven iron-titan horn blast & hammer clang
        18 => MonsterVoiceProfile {
            base_hz: 98.0, end_hz: 92.0, formant_hz: 1200.0, fm_rate_hz: 10.0, fm_depth: 0.16,
            noise_mix: 0.36, metallic_ring: 0.95, harmonic_grit: 0.80, duration_sec: 0.98,
        },
        // 19: Boss Aurelia — radiant seraphic golden-bell chord shriek
        _ => MonsterVoiceProfile {
            base_hz: 440.0, end_hz: 554.37, formant_hz: 1850.0, fm_rate_hz: 6.2, fm_depth: 0.14,
            noise_mix: 0.16, metallic_ring: 0.88, harmonic_grit: 0.32, duration_sec: 1.02,
        },
    }
}

// ---------------------------------------------------------------------------
// Active Voice Synthesizer
// ---------------------------------------------------------------------------

struct ActiveVoice {
    event: SoundEvent,
    age: f32,
    duration: f32,
    gain_l: f32,
    gain_r: f32,
    phase1: f32,
    phase2: f32,
    phase3: f32,
    pitch_jitter: f32,
    filter: StateVarFilter,
    filter2: StateVarFilter,
}

impl ActiveVoice {
    fn new(event: SoundEvent, gain_l: f32, gain_r: f32, rng: &mut AudioRng) -> Self {
        let jitter = 0.94 + rng.unit() * 0.12;
        let duration = match event {
            SoundEvent::Footstep { surface, .. } => match surface {
                SurfaceKind::Water => 0.24,
                SurfaceKind::Metal => 0.22,
                SurfaceKind::Snow | SurfaceKind::Ash | SurfaceKind::Grass => 0.16,
                SurfaceKind::Lava => 0.28,
                _ => 0.13,
            },
            SoundEvent::Jump { .. } => 0.16,
            SoundEvent::Land { .. } => 0.26,
            SoundEvent::DodgeRoll { .. } => 0.34,
            SoundEvent::ClimbStep { .. } => 0.14,
            SoundEvent::WeaponSwing { weight, is_heavy, .. } => {
                (0.16 + (weight / 20.0) * 0.18 + if is_heavy { 0.10 } else { 0.0 }).clamp(0.14, 0.48)
            }
            SoundEvent::WeaponChargeFull { .. } => 0.45,
            SoundEvent::WeaponHitEnemy { is_critical, is_heavy, .. } => {
                if is_critical { 0.48 } else if is_heavy { 0.34 } else { 0.22 }
            }
            SoundEvent::WeaponHitWall { .. } => 0.36,
            SoundEvent::ShieldBlock { is_heavy_shield, .. } => if is_heavy_shield { 0.36 } else { 0.28 },
            SoundEvent::GuardBreak => 0.52,
            SoundEvent::ParryClang => 0.95,
            SoundEvent::PlayerHurt { heavy } => if heavy { 0.36 } else { 0.24 },
            SoundEvent::BowRelease { is_greatbow, .. } => if is_greatbow { 0.38 } else { 0.24 },
            SoundEvent::SpellCast { .. } => 0.55,
            SoundEvent::ProjectileImpact { is_explosive, is_flashbang, is_firebomb } => {
                if is_flashbang { 0.85 } else if is_explosive || is_firebomb { 0.65 } else { 0.24 }
            }
            SoundEvent::WeaponTransform => 0.32,
            SoundEvent::TwoHandToggle { .. } => 0.20,
            SoundEvent::MonsterVoice { archetype_id, intent } => {
                let base = monster_voice_profile(archetype_id).duration_sec;
                match intent {
                    MonsterVoiceIntent::Idle => base * 0.85,
                    MonsterVoiceIntent::Attack => base * 0.92,
                    MonsterVoiceIntent::Hurt => base * 0.55,
                    MonsterVoiceIntent::Death => base * 1.25,
                    MonsterVoiceIntent::PhaseRoar => base * 1.55,
                }
            }
            SoundEvent::DrinkFlask => 0.58,
            SoundEvent::ThrowItem => 0.18,
            SoundEvent::ChestOpen => 0.62,
            SoundEvent::LootPickup => 0.42,
            SoundEvent::TombRest => 1.15,
            SoundEvent::DoorUnlock => 0.72,
            SoundEvent::WallShatter => 0.78,
            SoundEvent::TrapSpikeSnap => 0.24,
            SoundEvent::TrapBladeWhoosh => 0.34,
            SoundEvent::TrapFireVent => 0.62,
            SoundEvent::TrapPoisonHiss => 0.56,
            SoundEvent::TrapBoulderRoll => 0.48,
            SoundEvent::TrapCageDrop => 0.52,
            SoundEvent::TrapCrushSlam => 0.58,
            SoundEvent::TrapDartFire => 0.20,
            SoundEvent::TrapCrumbleCrack => 0.36,
            SoundEvent::TrapLeverPull => 0.42,
            SoundEvent::UiClick => 0.055,
            SoundEvent::UiConfirm => 0.14,
            SoundEvent::BossDefeated => 1.85,
            SoundEvent::PlayerDeath => 1.60,
            SoundEvent::Thunder { distance } => 3.2 + distance.clamp(0.0, 3.0) * 0.9,
            SoundEvent::HorseHoof { .. } => 0.13,
            SoundEvent::HorseNeigh => 1.35,
            SoundEvent::HorseSnort => 0.45,
            SoundEvent::WaterSplash { big } => if big { 0.95 } else { 0.50 },
            SoundEvent::SwimStroke => 0.55,
            SoundEvent::LanternToggle { .. } => 0.42,
            SoundEvent::MapPaper { .. } => 0.34,
            SoundEvent::LocationDiscovered => 1.7,
            SoundEvent::Springboard => 0.55,
            SoundEvent::FogGateWhoosh => 1.15,
            SoundEvent::LiftChain => 1.6,
            SoundEvent::LevelUp => 1.4,
            SoundEvent::EnemyStep { heavy } => if heavy { 0.26 } else { 0.12 },
            SoundEvent::HourBell { .. } => 3.4,
            SoundEvent::NpcGreet => 0.55,
            SoundEvent::IceSkid => 0.38,
        };
        Self {
            event,
            age: 0.0,
            duration: duration.max(0.03),
            gain_l,
            gain_r,
            phase1: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            pitch_jitter: jitter,
            filter: StateVarFilter::default(),
            filter2: StateVarFilter::default(),
        }
    }

    #[inline]
    fn step(&mut self, rng: &mut AudioRng) -> (f32, f32) {
        let dt = 1.0 / SAMPLE_RATE;
        let t = self.age;
        let u = (t / self.duration).clamp(0.0, 1.0);
        self.age += dt;
        let n = rng.white();
        let j = self.pitch_jitter;

        let sample = match self.event {
            SoundEvent::Footstep { surface, sprinting, armor_weight } => {
                let sprint_boost = if sprinting { 1.32 } else { 0.92 };
                let s = synth_surface_step(surface, u, n, j, &mut self.phase1, &mut self.phase2, &mut self.filter);
                // Subtle armor clink / leather rustle layer
                let armor_clink = if armor_weight > 18.0 {
                    self.phase3 += TAU * (2150.0 * j) * dt;
                    let env = (-u * 26.0).exp() * ((armor_weight - 18.0) / 30.0).clamp(0.0, 0.25);
                    (self.phase3.sin() + (self.phase3 * 1.63).sin() * 0.5) * env * 0.22
                } else {
                    0.0
                };
                (s + armor_clink) * sprint_boost * 0.36
            }
            SoundEvent::Jump { surface } => {
                let s = synth_surface_step(surface, u, n, j * 1.15, &mut self.phase1, &mut self.phase2, &mut self.filter);
                let whoosh_env = (u * std::f32::consts::PI).sin() * (1.0 - u);
                let (_, bp, _) = self.filter2.process(n, 480.0 + u * 620.0, 0.55);
                (s * 0.65 + bp * whoosh_env * 0.35) * 0.38
            }
            SoundEvent::Land { surface, impact } => {
                let imp = impact.clamp(0.4, 1.6);
                let s = synth_surface_step(surface, u, n, j * 0.82, &mut self.phase1, &mut self.phase2, &mut self.filter);
                self.phase3 += TAU * (95.0 - 50.0 * u).max(32.0) * dt;
                let thud = self.phase3.sin() * (-u * 16.0).exp() * 0.65;
                (s * 0.85 + thud) * imp * 0.46
            }
            SoundEvent::DodgeRoll { armor_weight } => {
                let env = (u * std::f32::consts::PI).sin();
                let (_, cloth, _) = self.filter.process(n, 420.0 + 380.0 * env, 0.45);
                let clank = if armor_weight > 16.0 {
                    self.phase1 += TAU * 1450.0 * j * dt;
                    let c_env = (-((u - 0.35).abs()) * 14.0).exp();
                    self.phase1.sin() * c_env * 0.16
                } else {
                    0.0
                };
                (cloth * env * 0.42 + clank) * 0.52
            }
            SoundEvent::ClimbStep { is_metal } => {
                let surf = if is_metal { SurfaceKind::Metal } else { SurfaceKind::Wood };
                synth_surface_step(surf, u, n, j * 1.18, &mut self.phase1, &mut self.phase2, &mut self.filter) * 0.30
            }
            SoundEvent::WeaponSwing { weight, is_heavy, is_unarmed, is_thrust } => {
                let w_norm = (weight / 18.0).clamp(0.0, 1.0);
                let env = (u * std::f32::consts::PI).sin().powf(1.3);
                let base_freq = if is_unarmed {
                    820.0
                } else if is_thrust {
                    1150.0 - w_norm * 450.0
                } else {
                    920.0 - w_norm * 560.0
                };
                let sweep = base_freq * (1.35 - 0.72 * u) * j;
                let (_, bp, _) = self.filter.process(n, sweep, if is_thrust { 0.25 } else { 0.42 });
                let sub = if is_heavy && !is_unarmed {
                    self.phase1 += TAU * (140.0 - 75.0 * u).max(45.0) * dt;
                    self.phase1.sin() * env * 0.28
                } else {
                    0.0
                };
                (bp * env * (0.55 + if is_heavy { 0.25 } else { 0.0 }) + sub) * 0.58
            }
            SoundEvent::WeaponChargeFull { is_magic } => {
                let f1 = if is_magic { 880.0 } else { 740.0 } * j;
                let f2 = f1 * 1.498; // radiant fifth
                self.phase1 += TAU * f1 * dt;
                self.phase2 += TAU * f2 * dt;
                let env = (u * 18.0).min(1.0) * (-u * 6.5).exp();
                (self.phase1.sin() * 0.6 + self.phase2.sin() * 0.4) * env * 0.38
            }
            SoundEvent::WeaponHitEnemy { damage_type, is_heavy, is_critical, element } => {
                let env = (-u * if is_critical { 7.5 } else { 13.0 }).exp();
                // Low-end meaty body thump
                let thump_hz = (if is_critical { 125.0 } else { 155.0 } - 95.0 * u).max(38.0);
                self.phase1 += TAU * thump_hz * dt;
                let thump = self.phase1.sin() * (-u * 16.0).exp() * if is_heavy || is_critical { 0.85 } else { 0.55 };

                // Damage-type texture
                let tex = match damage_type {
                    HitSoundKind::Slash => {
                        let (_, bp, _) = self.filter.process(n, 2200.0 - 1100.0 * u, 0.35);
                        bp * (-u * 18.0).exp() * 0.62
                    }
                    HitSoundKind::Thrust => {
                        let (_, bp, _) = self.filter.process(n, 1600.0 - 600.0 * u, 0.25);
                        self.phase2 += TAU * 620.0 * (1.0 - 0.5 * u) * dt;
                        (bp * 0.50 + self.phase2.sin() * 0.35) * (-u * 20.0).exp()
                    }
                    HitSoundKind::Strike => {
                        let (lp, _, _) = self.filter.process(n, 640.0 - 340.0 * u, 0.55);
                        lp * (-u * 15.0).exp() * 0.85
                    }
                };

                // Critical/backstab metallic sting + elemental accent
                let crit_ring = if is_critical {
                    self.phase3 += TAU * 520.0 * j * dt;
                    (self.phase3.sin() + (self.phase3 * 2.41).sin() * 0.45) * (-u * 5.2).exp() * 0.42
                } else {
                    0.0
                };
                let elem_fx = match element {
                    ElementSoundKind::Fire => {
                        let (_, _, hp) = self.filter2.process(n, 2800.0, 0.6);
                        hp * (-u * 9.0).exp() * 0.32
                    }
                    ElementSoundKind::Frost => {
                        let (_, bp, _) = self.filter2.process(n, 4200.0, 0.18);
                        bp * (-u * 12.0).exp() * 0.35
                    }
                    ElementSoundKind::Arcane => {
                        self.phase2 += TAU * (980.0 - 320.0 * u) * dt;
                        self.phase2.sin() * (-u * 9.0).exp() * 0.25
                    }
                    ElementSoundKind::Bleed => {
                        let (_, bp, _) = self.filter2.process(n, 1100.0, 0.4);
                        bp * (-u * 11.0).exp() * 0.30
                    }
                    ElementSoundKind::Physical => 0.0,
                };
                (thump + tex + crit_ring + elem_fx) * (0.58 + 0.2 * env)
            }
            SoundEvent::WeaponHitWall { is_metal_surface } => {
                // Bright metallic blade-on-stone / iron spark clang!
                let f0 = if is_metal_surface { 920.0 } else { 1380.0 } * j;
                self.phase1 += TAU * f0 * dt;
                self.phase2 += TAU * (f0 * 1.71) * dt;
                self.phase3 += TAU * (f0 * 2.83) * dt;
                let ring = (self.phase1.sin() * 0.50 + self.phase2.sin() * 0.35 + self.phase3.sin() * 0.25)
                    * (-u * if is_metal_surface { 7.5 } else { 11.0 }).exp();
                let (_, spark, _) = self.filter.process(n, 3600.0, 0.35);
                let spark_burst = spark * (-u * 28.0).exp() * 0.55;
                (ring * 0.62 + spark_burst) * 0.65
            }
            SoundEvent::ShieldBlock { is_heavy_shield, is_two_hand_weapon } => {
                let f0 = if is_two_hand_weapon {
                    880.0
                } else if is_heavy_shield {
                    310.0
                } else {
                    460.0
                } * j;
                self.phase1 += TAU * f0 * dt;
                self.phase2 += TAU * (f0 * 2.17) * dt;
                self.phase3 += TAU * (110.0 - 55.0 * u).max(40.0) * dt;
                let clang = (self.phase1.sin() * 0.55 + self.phase2.sin() * 0.35) * (-u * 10.5).exp();
                let thud = self.phase3.sin() * (-u * 18.0).exp() * 0.72;
                let (_, grit, _) = self.filter.process(n, 2200.0, 0.45);
                (clang * 0.55 + thud + grit * (-u * 24.0).exp() * 0.30) * 0.68
            }
            SoundEvent::GuardBreak => {
                // Dramatic iron shatter + heavy stagger bass drop
                self.phase1 += TAU * (140.0 - 95.0 * u).max(32.0) * dt;
                self.phase2 += TAU * (780.0 * j) * dt;
                self.phase3 += TAU * (1290.0 * j) * dt;
                let boom = self.phase1.sin() * (-u * 6.0).exp() * 0.80;
                let crack = (self.phase2.sin() + self.phase3.sin() * 0.7) * (-u * 10.0).exp() * 0.45;
                let (_, shat, _) = self.filter.process(n, 2900.0 - 1400.0 * u, 0.30);
                (boom + crack + shat * (-u * 11.0).exp() * 0.50) * 0.72
            }
            SoundEvent::ParryClang => {
                // Iconic Souls-like deep resonant golden parry gong!
                self.phase1 += TAU * (220.0 * j) * dt;
                self.phase2 += TAU * (330.0 * j) * dt;
                self.phase3 += TAU * (880.0 * j) * dt;
                let gong = (self.phase1.sin() * 0.58 + self.phase2.sin() * 0.36 + self.phase3.sin() * 0.28)
                    * (-u * 4.2).exp();
                let sub = (self.phase1 * 0.5).sin() * (-u * 6.5).exp() * 0.55;
                let (_, transient, _) = self.filter.process(n, 3400.0, 0.25);
                (gong + sub + transient * (-u * 35.0).exp() * 0.40) * 0.78
            }
            SoundEvent::PlayerHurt { heavy } => {
                self.phase1 += TAU * (130.0 - 80.0 * u).max(36.0) * dt;
                let thud = self.phase1.sin() * (-u * 14.0).exp() * if heavy { 0.85 } else { 0.55 };
                let (lp, _, _) = self.filter.process(n, 950.0, 0.5);
                (thud + lp * (-u * 18.0).exp() * 0.45) * 0.62
            }
            SoundEvent::BowRelease { is_crossbow, is_greatbow } => {
                if is_crossbow {
                    // Crisp mechanical trigger latch + taut string snap
                    self.phase1 += TAU * (520.0 * j) * dt;
                    let latch = self.phase1.sin() * (-u * 34.0).exp() * 0.65;
                    let (_, snap, _) = self.filter.process(n, 2400.0 - 1200.0 * u, 0.32);
                    (latch + snap * (-u * 20.0).exp() * 0.55) * 0.60
                } else {
                    // Bowstring twang + arrow whoosh
                    let f0 = if is_greatbow { 115.0 } else { 195.0 } * j;
                    self.phase1 += TAU * (f0 * (1.0 + 0.15 * (-u * 12.0).exp())) * dt;
                    self.phase2 += TAU * (f0 * 2.02) * dt;
                    let twang = (self.phase1.sin() * 0.65 + self.phase2.sin() * 0.35) * (-u * 9.5).exp();
                    let (_, whoosh, _) = self.filter.process(n, 1600.0 - 900.0 * u, 0.40);
                    (twang * 0.62 + whoosh * (-u * 16.0).exp() * 0.38) * 0.60
                }
            }
            SoundEvent::SpellCast { element } => {
                let (f_start, f_end) = match element {
                    ElementSoundKind::Fire => (220.0, 520.0),
                    ElementSoundKind::Frost => (740.0, 1480.0),
                    ElementSoundKind::Arcane => (360.0, 960.0),
                    _ => (300.0, 680.0),
                };
                let f = (f_start + (f_end - f_start) * u) * j;
                self.phase1 += TAU * f * dt;
                self.phase2 += TAU * (f * 1.5) * dt;
                let env = (u * 12.0).min(1.0) * (-u * 4.5).exp();
                let (_, air, _) = self.filter.process(n, f * 2.2, 0.30);
                ((self.phase1.sin() * 0.45 + self.phase2.sin() * 0.30) * env + air * env * 0.40) * 0.55
            }
            SoundEvent::ProjectileImpact { is_explosive, is_flashbang, is_firebomb } => {
                if is_flashbang {
                    // Sharp deafening flashbang pop + high-pitched ring
                    self.phase1 += TAU * 2850.0 * dt;
                    self.phase2 += TAU * (140.0 - 100.0 * u).max(35.0) * dt;
                    let bang = (self.phase2.sin() * 0.7 + n * 0.6) * (-u * 14.0).exp();
                    let ring = self.phase1.sin() * (-u * 3.8).exp() * 0.25;
                    (bang + ring) * 0.72
                } else if is_explosive || is_firebomb {
                    self.phase1 += TAU * (110.0 - 75.0 * u).max(28.0) * dt;
                    let boom = self.phase1.sin() * (-u * 5.5).exp() * 0.85;
                    let (lp, _, _) = self.filter.process(n, 1400.0 - 1000.0 * u, 0.45);
                    (boom + lp * (-u * 6.5).exp() * 0.75) * 0.72
                } else {
                    let (_, hit, _) = self.filter.process(n, 1800.0 * j, 0.35);
                    hit * (-u * 22.0).exp() * 0.45
                }
            }
            SoundEvent::WeaponTransform => {
                // Bloodborne-style two-stage mechanical steel clack-slide!
                self.phase1 += TAU * (1120.0 * j) * dt;
                self.phase2 += TAU * (1680.0 * j) * dt;
                let click1 = (-u * 26.0).exp();
                let click2 = (-((u - 0.42).max(0.0)) * 22.0).exp() * if u >= 0.42 { 1.0 } else { 0.0 };
                let (_, scrape, _) = self.filter.process(n, 2600.0, 0.28);
                ((self.phase1.sin() * click1 + self.phase2.sin() * click2) * 0.55 + scrape * (click1 + click2) * 0.30) * 0.58
            }
            SoundEvent::TwoHandToggle { two_handing } => {
                let f = if two_handing { 520.0 } else { 380.0 } * j;
                self.phase1 += TAU * f * dt;
                let env = (-u * 18.0).exp();
                let (_, slide, _) = self.filter.process(n, 1400.0, 0.4);
                (self.phase1.sin() * 0.40 + slide * 0.45) * env * 0.42
            }
            SoundEvent::MonsterVoice { archetype_id, intent } => {
                synth_monster_voice(
                    archetype_id,
                    intent,
                    u,
                    n,
                    j,
                    dt,
                    &mut self.phase1,
                    &mut self.phase2,
                    &mut self.phase3,
                    &mut self.filter,
                )
            }
            SoundEvent::DrinkFlask => {
                // Liquid glug-glug + warm golden restoration shimmer
                let glug = ((u * 22.0).sin().max(0.0)) * (1.0 - u);
                let (_, liq, _) = self.filter.process(n, 620.0 + 480.0 * glug, 0.22);
                self.phase1 += TAU * (523.25 + 260.0 * u) * dt;
                let chime = self.phase1.sin() * (u * 3.0).min(1.0) * (1.0 - u) * 0.28;
                (liq * glug * 0.48 + chime) * 0.52
            }
            SoundEvent::ThrowItem => {
                let env = (u * std::f32::consts::PI).sin();
                let (_, bp, _) = self.filter.process(n, 1200.0 - 600.0 * u, 0.45);
                bp * env * 0.40
            }
            SoundEvent::ChestOpen => {
                // Creaking wooden lid + iron latch click
                self.phase1 += TAU * (180.0 + 160.0 * (u * 9.0).sin().abs()) * dt;
                let creak = (self.phase1.sin() * 0.5 + (self.phase1 * 2.3).sin() * 0.3) * (u * std::f32::consts::PI).sin();
                let latch = if u < 0.12 { n * (-u * 45.0).exp() * 0.6 } else { 0.0 };
                (creak * 0.35 + latch) * 0.50
            }
            SoundEvent::LootPickup => {
                // Crisp ascending two-note arpeggio sparkle
                let f = if u < 0.38 { 659.25 } else { 987.77 };
                self.phase1 += TAU * f * dt;
                self.phase2 += TAU * (f * 2.0) * dt;
                let env = (-u * 6.0).exp();
                (self.phase1.sin() * 0.65 + self.phase2.sin() * 0.25) * env * 0.34
            }
            SoundEvent::TombRest => {
                // Warm solemn bonfire / tomb harmonic chord swell
                self.phase1 += TAU * 196.0 * dt;
                self.phase2 += TAU * 293.66 * dt;
                self.phase3 += TAU * 392.0 * dt;
                let env = (u * 4.5).min(1.0) * (-u * 2.6).exp();
                (self.phase1.sin() * 0.45 + self.phase2.sin() * 0.35 + self.phase3.sin() * 0.25) * env * 0.48
            }
            SoundEvent::DoorUnlock => {
                // Heavy iron gate grind + bolt clunk
                self.phase1 += TAU * (110.0 + 35.0 * (u * 14.0).sin()) * dt;
                let (_, grind, _) = self.filter.process(n, 420.0 + 200.0 * u, 0.35);
                let env = (u * std::f32::consts::PI).sin();
                (self.phase1.sin() * 0.35 + grind * 0.55) * env * 0.56
            }
            SoundEvent::WallShatter => {
                // Crashing stone rubble + deep collapse thud
                self.phase1 += TAU * (95.0 - 65.0 * u).max(26.0) * dt;
                let boom = self.phase1.sin() * (-u * 5.0).exp() * 0.85;
                let (lp, bp, _) = self.filter.process(n, 1100.0 - 700.0 * u, 0.50);
                let crumble = (lp * 0.5 + bp * 0.5) * (-u * 4.2).exp() * (0.6 + 0.4 * (u * 38.0).sin().abs());
                (boom + crumble) * 0.72
            }
            SoundEvent::TrapSpikeSnap => {
                // Sharp iron latch click + high steel pierce chirp
                self.phase1 += TAU * (1450.0 - 920.0 * u) * dt;
                self.phase2 += TAU * (380.0 - 160.0 * u) * dt;
                let metal = self.phase1.sin() * (-u * 24.0).exp() * 0.55;
                let clack = self.phase2.sin() * (-u * 14.0).exp() * 0.60;
                let (_, bp, _) = self.filter.process(n, 3100.0, 0.35);
                (metal + clack + bp * (-u * 18.0).exp() * 0.45) * 0.65
            }
            SoundEvent::TrapBladeWhoosh => {
                // Heavy air-shearing pendulum/saw sweep
                let swell = (std::f32::consts::PI * u).sin();
                let (_, bp, _) = self.filter.process(n, 380.0 + 950.0 * swell, 0.42);
                self.phase1 += TAU * (145.0 + 70.0 * swell) * dt;
                let hum = self.phase1.sin() * 0.25 * swell;
                (bp * 0.95 + hum) * swell * 0.62
            }
            SoundEvent::TrapFireVent => {
                // Pressurized roaring flame jet ignition
                let env = (1.0 - (-u * 16.0).exp()) * (-u * 2.8).exp();
                let (lp, bp, _) = self.filter.process(n, 680.0 + 520.0 * (1.0 - u), 0.55);
                self.phase1 += TAU * 84.0 * dt;
                (lp * 0.65 + bp * 0.75 + self.phase1.sin() * 0.20) * env * 0.68
            }
            SoundEvent::TrapPoisonHiss => {
                // Sibilant alchemical gas vent hiss
                let env = (1.0 - (-u * 18.0).exp()) * (-u * 3.1).exp();
                let (_, _, hp) = self.filter.process(n, 2900.0 - 900.0 * u, 0.48);
                hp * env * 0.62
            }
            SoundEvent::TrapBoulderRoll => {
                // Deep grinding stone rumble
                let env = (std::f32::consts::PI * u).sin().powf(0.45);
                self.phase1 += TAU * (48.0 + 16.0 * (u * 14.0).sin()) * dt;
                let (lp, _, _) = self.filter.process(n, 260.0 + 120.0 * (u * 22.0).sin().abs(), 0.62);
                (self.phase1.sin() * 0.55 + lp * 0.85) * env * 0.68
            }
            SoundEvent::TrapCageDrop => {
                // Rattling iron chain release + metallic gate slam
                self.phase1 += TAU * (220.0 - 95.0 * u).max(80.0) * dt;
                let impact = (-((u - 0.55).abs()) * 26.0).exp();
                let (_, bp, _) = self.filter.process(n, 1650.0, 0.30);
                let chain = bp * (-u * 4.5).exp() * 0.55;
                let slam = (self.phase1.sin() + bp * 0.6) * impact * 0.90;
                (chain + slam) * 0.68
            }
            SoundEvent::TrapCrushSlam => {
                // Massive granite thud with low sub-drop
                self.phase1 += TAU * (82.0 - 52.0 * u).max(24.0) * dt;
                let thud = self.phase1.sin() * (-u * 6.5).exp() * 0.95;
                let (lp, _, _) = self.filter.process(n, 420.0 - 240.0 * u, 0.55);
                (thud + lp * (-u * 5.2).exp() * 0.65) * 0.76
            }
            SoundEvent::TrapDartFire => {
                // Snapping bowstring / pneumatic slit twang
                self.phase1 += TAU * (780.0 - 460.0 * u) * dt;
                let (_, _, hp) = self.filter.process(n, 2400.0, 0.40);
                (self.phase1.sin() * (-u * 16.0).exp() * 0.70 + hp * (-u * 22.0).exp() * 0.45) * 0.64
            }
            SoundEvent::TrapCrumbleCrack => {
                // Splitting masonry fissure crackle
                let crack_a = (-u * 18.0).exp();
                let crack_b = (-((u - 0.38).max(0.0)) * 16.0).exp();
                let (_, bp, _) = self.filter.process(n, 1800.0 - 950.0 * u, 0.38);
                self.phase1 += TAU * 130.0 * dt;
                (bp * (crack_a + crack_b * 0.85) + self.phase1.sin() * crack_a * 0.35) * 0.66
            }
            SoundEvent::TrapLeverPull => {
                // Heavy ratchet lever throw + detent lock clunk
                self.phase1 += TAU * (310.0 - 140.0 * u) * dt;
                let detent = (-((u - 0.68).abs()) * 32.0).exp();
                let (_, bp, _) = self.filter.process(n, 980.0, 0.40);
                ((bp * 0.55 + self.phase1.sin() * 0.45) * (-u * 6.0).exp() + self.phase1.sin() * detent * 0.80) * 0.64
            }
            SoundEvent::UiClick => {
                self.phase1 += TAU * 920.0 * j * dt;
                self.phase1.sin() * (-u * 45.0).exp() * 0.20
            }
            SoundEvent::UiConfirm => {
                let f = if u < 0.45 { 520.0 } else { 780.0 };
                self.phase1 += TAU * f * dt;
                self.phase1.sin() * (-u * 16.0).exp() * 0.24
            }
            SoundEvent::BossDefeated => {
                // Majestic dark-fantasy victory brass/bell chord
                self.phase1 += TAU * 146.83 * dt; // D3
                self.phase2 += TAU * 220.00 * dt; // A3
                self.phase3 += TAU * 293.66 * dt; // D4
                let env = (u * 6.0).min(1.0) * (-u * 2.0).exp();
                (self.phase1.sin() * 0.48 + self.phase2.sin() * 0.34 + self.phase3.sin() * 0.28) * env * 0.62
            }
            SoundEvent::PlayerDeath => {
                // Low ominous descending toll
                let f = 130.81 * (1.0 - 0.28 * u);
                self.phase1 += TAU * f * dt;
                self.phase2 += TAU * (f * 1.498) * dt;
                let env = (u * 5.0).min(1.0) * (-u * 2.2).exp();
                (self.phase1.sin() * 0.60 + self.phase2.sin() * 0.32) * env * 0.62
            }
            SoundEvent::Thunder { distance } => {
                let near = (1.0 - distance / 3.0).clamp(0.0, 1.0);
                // Sharp crack for close strikes.
                let (_, _, hp) = self.filter2.process(n, 1800.0, 0.5);
                let crack = hp * (-t * (26.0 - 10.0 * near)).exp() * near * near * 1.6;
                // Rolling rumble: low noise with slow random-ish swells.
                self.phase1 += TAU * (0.7 + 0.5 * j) * dt;
                let roll = 0.55 + 0.45 * self.phase1.sin() * (self.phase1 * 2.3 + 1.0).sin();
                let (lp, _, _) = self.filter.process(n, 95.0 + 140.0 * near, 0.75);
                let attack = 0.04 + 0.45 * (1.0 - near);
                let env = (t / attack).min(1.0) * (-u * 3.2).exp();
                (crack + lp * 3.2 * roll * env) * (0.45 + 0.55 * near)
            }
            SoundEvent::HorseHoof { gallop, surface } => {
                let soft = matches!(
                    surface,
                    SurfaceKind::Grass | SurfaceKind::Snow | SurfaceKind::Ash | SurfaceKind::Cloth | SurfaceKind::Water
                );
                self.phase1 += TAU * 420.0 * j * dt;
                self.phase2 += TAU * 690.0 * j * dt;
                self.phase3 += TAU * 92.0 * dt;
                let knock = (self.phase1.sin() * 0.6 + self.phase2.sin() * 0.4) * (-u * 11.0).exp();
                let (lp, bp, _) = self.filter.process(n, if soft { 520.0 } else { 2300.0 }, 0.5);
                let tex = if soft { lp * 1.3 } else { bp } * (-u * 12.0).exp();
                let thud = self.phase3.sin() * (-u * 7.0).exp();
                let water = if surface == SurfaceKind::Water {
                    let (_, w, _) = self.filter2.process(n, 900.0 - 400.0 * u, 0.4);
                    w * (u * PI_F).sin() * 0.8
                } else {
                    0.0
                };
                (knock * if soft { 0.3 } else { 0.75 } + tex * 0.55 + thud * 0.55 + water)
                    * if gallop { 0.55 } else { 0.42 }
            }
            SoundEvent::HorseNeigh => {
                // Whinny: bright nasal voice, falling pitch with a widening vibrato.
                let vib = (t * TAU * 11.0).sin() * (0.03 + 0.11 * u);
                let f0 = (640.0 - 300.0 * u + 160.0 * (u * PI_F * 0.8).sin()) * j * (1.0 + vib);
                self.phase1 = (self.phase1 + TAU * f0 * dt) % TAU;
                let saw = self.phase1 / PI_F - 1.0;
                let (_, bp, _) = self.filter.process(saw + n * 0.12, 1450.0 - 500.0 * u, 0.35);
                let (_, bp2, _) = self.filter2.process(saw, 2700.0, 0.5);
                let env = (u * 12.0).min(1.0) * (1.0 - u).powf(1.4);
                (bp * 0.62 + bp2 * 0.30) * env * 0.62
            }
            SoundEvent::HorseSnort => {
                self.phase1 += TAU * 27.0 * dt;
                let flutter = 0.55 + 0.45 * self.phase1.sin();
                let (lp, bp, _) = self.filter.process(n, 650.0 - 250.0 * u, 0.6);
                let env = (u * 20.0).min(1.0) * (-u * 4.0).exp();
                (lp * 0.7 + bp * 0.5) * flutter * env * 0.75
            }
            SoundEvent::WaterSplash { big } => {
                let (_, bp, _) = self.filter.process(n, 1900.0 - 1300.0 * u, 0.45);
                // Bubbly chirps.
                self.phase1 += TAU * (380.0 + 900.0 * (1.0 - u) * j) * dt;
                let bubbles = self.phase1.sin() * (u * 60.0).sin().abs() * (-u * 5.0).exp() * 0.25;
                let plunge = if big {
                    self.phase2 += TAU * (120.0 - 70.0 * u).max(35.0) * dt;
                    self.phase2.sin() * (-u * 7.0).exp() * 0.6
                } else {
                    0.0
                };
                (bp * (-u * 4.5).exp() * 1.1 + bubbles + plunge) * if big { 0.7 } else { 0.45 }
            }
            SoundEvent::SwimStroke => {
                let swell = (u * PI_F).sin();
                let (lp, bp, _) = self.filter.process(n, 480.0 + 500.0 * swell, 0.5);
                (lp * 0.6 + bp * 0.5) * swell * swell * 0.42
            }
            SoundEvent::LanternToggle { raise } => {
                // Iron handle creak + (when raised) the flame catching.
                self.phase1 += TAU * (1250.0 + 140.0 * (t * TAU * 23.0).sin()) * j * dt;
                let creak = self.phase1.sin() * (-u * 9.0).exp() * 0.16;
                self.phase2 += TAU * 3100.0 * j * dt;
                let clink = self.phase2.sin() * (-((u - 0.05).abs()) * 40.0).exp() * 0.22;
                let fwump = if raise {
                    let (lp, _, _) = self.filter.process(n, 300.0 + 500.0 * u, 0.6);
                    lp * (u * PI_F).sin() * 0.9
                } else {
                    0.0
                };
                (creak + clink + fwump) * 0.6
            }
            SoundEvent::MapPaper { open } => {
                let crinkle = ((t * TAU * 37.0).sin() + (t * TAU * 53.0 + 1.3).sin() + (t * TAU * 91.0).sin()).abs() / 3.0;
                let (_, _, hp) = self.filter.process(n, if open { 2600.0 } else { 3200.0 }, 0.5);
                hp * crinkle * (u * PI_F).sin() * 0.55
            }
            SoundEvent::LocationDiscovered => {
                // Soft bell arpeggio D4 - A4 - D5.
                let notes = [293.66f32, 440.0, 587.33];
                let k = ((u * 3.6) as usize).min(2);
                let nu = (u * 3.6 - k as f32).max(0.0);
                let f = notes[k];
                self.phase1 += TAU * f * dt;
                self.phase2 += TAU * f * 2.76 * dt;
                let env = (nu * 30.0).min(1.0) * (-nu * 2.2).exp() * (1.0 - u * 0.4);
                (self.phase1.sin() * 0.7 + self.phase2.sin() * 0.18) * env * 0.22
            }
            SoundEvent::Springboard => {
                let f = (170.0 + 300.0 * u) * (1.0 + 0.08 * (t * TAU * 18.0).sin() * (1.0 - u));
                self.phase1 += TAU * f * dt;
                let boing = self.phase1.sin() * (-u * 4.0).exp() * 0.5;
                let (_, bp, _) = self.filter.process(n, 500.0 + 1600.0 * u, 0.5);
                (boing + bp * (u * PI_F).sin() * 0.45) * 0.6
            }
            SoundEvent::FogGateWhoosh => {
                let sweep = (u * PI_F).sin();
                let (_, bp, _) = self.filter.process(n, 300.0 + 2100.0 * sweep, 0.35);
                self.phase1 += TAU * 220.0 * dt;
                self.phase2 += TAU * 226.0 * dt;
                let eerie = (self.phase1.sin() + self.phase2.sin()) * 0.12 * sweep;
                (bp * 0.8 + eerie) * sweep * 0.6
            }
            SoundEvent::LiftChain => {
                let clicks = (t * TAU * 17.0).sin().max(0.0).powi(6);
                let (_, bp, _) = self.filter.process(n, 2500.0, 0.3);
                self.phase1 += TAU * (88.0 + 6.0 * (t * TAU * 0.8).sin()) * dt;
                let creak = self.phase1.sin() * 0.18;
                let env = (u * 8.0).min(1.0) * ((1.0 - u) * 5.0).min(1.0);
                (bp * clicks * 0.9 + creak) * env * 0.6
            }
            SoundEvent::LevelUp => {
                // Rising A major arpeggio and a shimmer.
                let notes = [220.0f32, 277.18, 329.63, 440.0];
                let k = ((u * 5.0) as usize).min(3);
                let nu = (u * 5.0 - k as f32).max(0.0);
                self.phase1 += TAU * notes[k] * dt;
                self.phase2 += TAU * notes[k] * 2.0 * dt;
                self.phase3 += TAU * 1760.0 * dt;
                let env = (nu * 25.0).min(1.0) * (-nu * if k == 3 { 1.2 } else { 3.0 }).exp();
                let shimmer = self.phase3.sin() * (t * TAU * 9.0).sin().abs() * u * (1.0 - u) * 0.3;
                (self.phase1.sin() * 0.55 + self.phase2.sin() * 0.2) * env * 0.4 + shimmer * 0.2
            }
            SoundEvent::EnemyStep { heavy } => {
                self.phase1 += TAU * (if heavy { 62.0 } else { 120.0 } * j) * dt;
                let thud = self.phase1.sin() * (-u * 7.0).exp();
                let (lp, _, _) = self.filter.process(n, if heavy { 380.0 } else { 900.0 }, 0.6);
                let clank = if heavy {
                    self.phase2 += TAU * 1650.0 * j * dt;
                    self.phase2.sin() * (-u * 20.0).exp() * 0.12
                } else {
                    0.0
                };
                (thud * if heavy { 0.8 } else { 0.25 } + lp * (-u * 9.0).exp() * 0.5 + clank) * 0.55
            }
            SoundEvent::HourBell { distant } => {
                let f0 = 196.0 * j;
                self.phase1 += TAU * f0 * dt;
                self.phase2 += TAU * f0 * 2.0 * dt;
                self.phase3 += TAU * f0 * 2.76 * dt;
                let hum = (t * TAU * 1.9).sin() * 0.08 + 1.0;
                let tone = self.phase1.sin() * 0.55 + self.phase2.sin() * 0.28 + self.phase3.sin() * 0.20 * (-u * 4.0).exp();
                let strike = (t * 40.0).min(1.0) * (-u * 2.6).exp();
                let raw = tone * strike * hum;
                if distant {
                    let (lp, _, _) = self.filter.process(raw, 700.0, 0.7);
                    lp * 0.22
                } else {
                    raw * 0.36
                }
            }
            SoundEvent::NpcGreet => {
                // "Hm-hm": a low murmured voice.
                let hump = if u < 0.45 { (u / 0.45 * PI_F).sin() } else { ((u - 0.5) / 0.5 * PI_F).sin().max(0.0) };
                let f0 = (if u < 0.45 { 150.0 } else { 132.0 }) * j;
                self.phase1 = (self.phase1 + TAU * f0 * dt) % TAU;
                let saw = self.phase1 / PI_F - 1.0;
                let (_, bp, _) = self.filter.process(saw, if u < 0.45 { 620.0 } else { 520.0 }, 0.5);
                let (_, bp2, _) = self.filter2.process(saw, 1150.0, 0.6);
                (bp * 0.7 + bp2 * 0.3) * hump * 0.42
            }
            SoundEvent::IceSkid => {
                let (_, _, hp) = self.filter.process(n, 3400.0 - 1200.0 * u, 0.4);
                self.phase1 += TAU * 2100.0 * j * dt;
                let squeal = self.phase1.sin() * 0.08;
                (hp * 0.6 + squeal) * (u * PI_F).sin() * 0.45
            }
        };

        (sample * self.gain_l, sample * self.gain_r)
    }
}

#[inline]
fn synth_surface_step(
    surface: SurfaceKind,
    u: f32,
    n: f32,
    jitter: f32,
    phase1: &mut f32,
    phase2: &mut f32,
    filter: &mut StateVarFilter,
) -> f32 {
    let dt = 1.0 / SAMPLE_RATE;
    match surface {
        SurfaceKind::Stone => {
            *phase1 += TAU * (210.0 * jitter * (1.0 - 0.55 * u)) * dt;
            let tap = phase1.sin() * (-u * 32.0).exp() * 0.55;
            let (_, grit, _) = filter.process(n, 1450.0 * jitter, 0.55);
            tap + grit * (-u * 24.0).exp() * 0.60
        }
        SurfaceKind::WetStone => {
            *phase1 += TAU * (280.0 * jitter * (1.0 - 0.45 * u)) * dt;
            let tap = phase1.sin() * (-u * 30.0).exp() * 0.50;
            let (_, slap, _) = filter.process(n, 2300.0 * jitter, 0.32);
            tap + slap * (-u * 20.0).exp() * 0.68
        }
        SurfaceKind::Metal => {
            let f = 540.0 * jitter;
            *phase1 += TAU * f * dt;
            *phase2 += TAU * (f * 2.31) * dt;
            let clank = (phase1.sin() * 0.55 + phase2.sin() * 0.38) * (-u * 14.0).exp();
            let (_, hit, _) = filter.process(n, 3100.0, 0.30);
            clank * 0.68 + hit * (-u * 30.0).exp() * 0.35
        }
        SurfaceKind::Wood => {
            *phase1 += TAU * (145.0 * jitter * (1.0 - 0.38 * u)) * dt;
            *phase2 += TAU * (310.0 * jitter) * dt;
            let thud = (phase1.sin() * 0.72 + phase2.sin() * 0.25) * (-u * 22.0).exp();
            let (_, dry, _) = filter.process(n, 820.0, 0.60);
            thud * 0.72 + dry * (-u * 26.0).exp() * 0.35
        }
        SurfaceKind::Water => {
            let env = (u * 14.0).min(1.0) * (-u * 7.5).exp();
            let (_, splash, _) = filter.process(n, 920.0 + 1400.0 * (-u * 6.0).exp(), 0.28);
            *phase1 += TAU * (340.0 + 260.0 * (u * 18.0).sin()) * dt;
            let bubble = phase1.sin() * (-u * 14.0).exp() * 0.22;
            (splash * env * 0.85 + bubble) * 0.95
        }
        SurfaceKind::Snow => {
            let env = (u * std::f32::consts::PI).sin().powf(0.8);
            let (_, crunch, _) = filter.process(n, 2600.0 * jitter, 0.35);
            crunch * env * (0.65 + 0.35 * (u * 42.0).sin().abs()) * 0.65
        }
        SurfaceKind::Ice => {
            *phase1 += TAU * (1650.0 * jitter) * dt;
            let ping = phase1.sin() * (-u * 22.0).exp() * 0.42;
            let (_, scrape, _) = filter.process(n, 3800.0 * jitter, 0.20);
            ping + scrape * (-u * 18.0).exp() * 0.55
        }
        SurfaceKind::Grass => {
            let env = (u * std::f32::consts::PI).sin();
            let (_, rustle, _) = filter.process(n, 1950.0 * jitter, 0.45);
            *phase1 += TAU * 95.0 * dt;
            rustle * env * 0.55 + phase1.sin() * (-u * 28.0).exp() * 0.32
        }
        SurfaceKind::Ash => {
            let env = (u * std::f32::consts::PI).sin();
            let (_, grit, _) = filter.process(n, 1180.0 * jitter, 0.42);
            grit * env * 0.62
        }
        SurfaceKind::Lava => {
            let (_, _, sizzle) = filter.process(n, 3200.0, 0.45);
            *phase1 += TAU * 120.0 * dt;
            sizzle * (-u * 7.0).exp() * 0.68 + phase1.sin() * (-u * 24.0).exp() * 0.42
        }
        SurfaceKind::Cloth => {
            let (lp, _, _) = filter.process(n, 480.0, 0.65);
            lp * (-u * 24.0).exp() * 0.55
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn synth_monster_voice(
    archetype_id: u8,
    intent: MonsterVoiceIntent,
    u: f32,
    n: f32,
    jitter: f32,
    dt: f32,
    phase1: &mut f32,
    phase2: &mut f32,
    phase3: &mut f32,
    filter: &mut StateVarFilter,
) -> f32 {
    let p = monster_voice_profile(archetype_id);
    let (pitch_mult, vol_mult, contour) = match intent {
        MonsterVoiceIntent::Idle => (0.94, 0.44, 0.0),
        MonsterVoiceIntent::Attack => (1.16, 0.68, 0.22),
        MonsterVoiceIntent::Hurt => (1.28, 0.62, -0.35),
        MonsterVoiceIntent::Death => (0.78, 0.72, -0.45),
        MonsterVoiceIntent::PhaseRoar => (0.88, 0.90, 0.15),
    };
    let freq = (p.base_hz + (p.end_hz - p.base_hz) * u + p.base_hz * contour * (1.0 - u))
        * pitch_mult
        * jitter;
    // FM growl / vibrato modulator
    *phase2 += TAU * (p.fm_rate_hz * jitter) * dt;
    let fm = phase2.sin() * p.fm_depth * freq * 0.35;
    *phase1 += TAU * (freq + fm).max(24.0) * dt;

    // Harmonic vocal cord wave (saw-like grit blended with fundamental)
    let fund = phase1.sin();
    let overtone = (*phase1 * 2.0).sin() * 0.45 + (*phase1 * 3.0).sin() * 0.22;
    let raw_voice = fund * (1.0 - p.harmonic_grit * 0.35)
        + (fund + overtone).clamp(-0.85, 0.85) * p.harmonic_grit * 0.65;

    // Metallic / crystalline / choral ring layer
    let ring = if p.metallic_ring > 0.01 {
        *phase3 += TAU * (freq * 2.47) * dt;
        phase3.sin() * p.metallic_ring * 0.42
    } else {
        0.0
    };

    // Formant bandpass filter shapes the monster's throat/resonator
    let mixed = raw_voice * (1.0 - p.noise_mix * 0.55) + n * p.noise_mix * 0.72 + ring;
    let (_, formant_out, _) = filter.process(mixed, p.formant_hz * (0.92 + 0.16 * (1.0 - u)), 0.34);

    // Smooth attack-sustain-decay envelope
    let atk = (u * 10.0).min(1.0);
    let rel = ((1.0 - u) * 3.2).min(1.0);
    (formant_out * 0.78 + raw_voice * 0.22) * atk * rel * vol_mult
}

// ---------------------------------------------------------------------------
// Core Stereo 3D Mixer (Hardware-Independent & Directly Unit-Testable!)
// ---------------------------------------------------------------------------

pub struct AudioMixer {
    voices: Vec<ActiveVoice>,
    listener_pos: Vec3,
    listener_right: Vec3,
    ambience: AmbienceState,
    smoothed_amb: AmbienceState,
    master_volume: f32,
    muted: bool,
    rng: AudioRng,
    clock_sec: f32,
    // Continuous environmental synth states
    wind_lfo_phase: f32,
    wind_filt_l: StateVarFilter,
    wind_filt_r: StateVarFilter,
    fire_rumble_filt: StateVarFilter,
    fire_crackle_filt: StateVarFilter,
    water_filt: StateVarFilter,
    drip_phase: f32,
    drip_env: f32,
    drip_freq: f32,
    drip_pan: f32,
    clockwork_tick_acc: f32,
    clockwork_tick_env: f32,
    clockwork_tick_phase: f32,
    forge_phase: f32,
    choir_p1: f32,
    choir_p2: f32,
    void_p1: f32,
    charge_p1: f32,
    charge_p2: f32,
    // Weather & open-world nature layers
    rain_hp_l: StateVarFilter,
    rain_hp_r: StateVarFilter,
    rain_body: StateVarFilter,
    rain_roof: StateVarFilter,
    rain_drop: StateVarFilter,
    bird_notes_left: u32,
    bird_base: f32,
    bird_sweep: f32,
    bird_note_t: f32,
    bird_note_dur: f32,
    bird_gap: f32,
    bird_phase: f32,
    bird_pan: f32,
    cricket_t: f32,
    cricket_p: [f32; 2],
    owl_t: f32,
    owl_phase: f32,
    owl_pan: f32,
    surf_phase: f32,
    surf_lp: StateVarFilter,
    surf_bp: StateVarFilter,
}

impl AudioMixer {
    pub fn new(master_volume: f32) -> Self {
        Self {
            voices: Vec::with_capacity(MAX_VOICES),
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            ambience: AmbienceState::default(),
            smoothed_amb: AmbienceState::default(),
            master_volume: master_volume.clamp(0.0, 1.0),
            muted: false,
            rng: AudioRng::new(0xA541_1204),
            clock_sec: 0.0,
            wind_lfo_phase: 0.0,
            wind_filt_l: StateVarFilter::default(),
            wind_filt_r: StateVarFilter::default(),
            fire_rumble_filt: StateVarFilter::default(),
            fire_crackle_filt: StateVarFilter::default(),
            water_filt: StateVarFilter::default(),
            drip_phase: 0.0,
            drip_env: 0.0,
            drip_freq: 1400.0,
            drip_pan: 0.0,
            clockwork_tick_acc: 0.0,
            clockwork_tick_env: 0.0,
            clockwork_tick_phase: 0.0,
            forge_phase: 0.0,
            choir_p1: 0.0,
            choir_p2: 0.0,
            void_p1: 0.0,
            charge_p1: 0.0,
            charge_p2: 0.0,
            rain_hp_l: StateVarFilter::default(),
            rain_hp_r: StateVarFilter::default(),
            rain_body: StateVarFilter::default(),
            rain_roof: StateVarFilter::default(),
            rain_drop: StateVarFilter::default(),
            bird_notes_left: 0,
            bird_base: 3000.0,
            bird_sweep: 0.0,
            bird_note_t: 0.0,
            bird_note_dur: 0.1,
            bird_gap: 0.0,
            bird_phase: 0.0,
            bird_pan: 0.0,
            cricket_t: 0.0,
            cricket_p: [0.0; 2],
            owl_t: 99.0,
            owl_phase: 0.0,
            owl_pan: 0.0,
            surf_phase: 0.0,
            surf_lp: StateVarFilter::default(),
            surf_bp: StateVarFilter::default(),
        }
    }

    pub fn set_listener(&mut self, pos: Vec3, right: Vec3) {
        self.listener_pos = pos;
        let r = right.normalize_or_zero();
        if r.length_squared() > 0.1 {
            self.listener_right = r;
        }
    }

    pub fn set_ambience(&mut self, amb: AmbienceState) {
        self.ambience = amb;
    }

    pub fn set_master_volume(&mut self, vol: f32) {
        self.master_volume = vol.clamp(0.0, 1.0);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Computes `(left_gain, right_gain)` from a 3D world position using equal-power panning
    /// and smooth inverse-distance attenuation.
    pub fn spatial_gains(&self, world_pos: Option<Vec3>) -> (f32, f32) {
        let Some(p) = world_pos else {
            return (1.0, 1.0);
        };
        let delta = p - self.listener_pos;
        let dist = delta.length();
        if dist > 48.0 {
            return (0.0, 0.0);
        }
        let atten = 1.0 / (1.0 + (dist / 7.5).powi(2));
        let pan = if dist > 0.05 {
            (delta / dist).dot(self.listener_right).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        // Equal-power stereo pan law
        let angle = (pan + 1.0) * 0.25 * std::f32::consts::PI;
        (angle.cos() * 1.4142 * atten, angle.sin() * 1.4142 * atten)
    }

    pub fn trigger(&mut self, event: SoundEvent, world_pos: Option<Vec3>) {
        let (gl, gr) = self.spatial_gains(world_pos);
        if gl < 0.008 && gr < 0.008 {
            return;
        }
        if self.voices.len() >= MAX_VOICES {
            // Evict oldest voice
            self.voices.remove(0);
        }
        let voice = ActiveVoice::new(event, gl, gr, &mut self.rng);
        self.voices.push(voice);
    }

    /// Renders `frames` interleaved stereo f32 samples into `out_lr` (`len == frames * 2`).
    pub fn render_stereo(&mut self, out_lr: &mut [f32]) {
        let frames = out_lr.len() / 2;
        if self.muted || self.master_volume <= 0.001 {
            out_lr.fill(0.0);
            self.voices.clear();
            return;
        }

        let dt = 1.0 / SAMPLE_RATE;
        let smooth = 0.0008;

        for f in 0..frames {
            // Smooth continuous ambience parameters to prevent zipper noise
            self.smoothed_amb.wind_intensity +=
                (self.ambience.wind_intensity - self.smoothed_amb.wind_intensity) * smooth;
            self.smoothed_amb.wind_pitch +=
                (self.ambience.wind_pitch - self.smoothed_amb.wind_pitch) * smooth;
            self.smoothed_amb.fire_proximity +=
                (self.ambience.fire_proximity - self.smoothed_amb.fire_proximity) * smooth;
            self.smoothed_amb.fire_pan +=
                (self.ambience.fire_pan - self.smoothed_amb.fire_pan) * smooth;
            self.smoothed_amb.water_proximity +=
                (self.ambience.water_proximity - self.smoothed_amb.water_proximity) * smooth;
            self.smoothed_amb.water_pan +=
                (self.ambience.water_pan - self.smoothed_amb.water_pan) * smooth;
            self.smoothed_amb.cave_drip_rate +=
                (self.ambience.cave_drip_rate - self.smoothed_amb.cave_drip_rate) * smooth;
            self.smoothed_amb.clockwork_intensity +=
                (self.ambience.clockwork_intensity - self.smoothed_amb.clockwork_intensity) * smooth;
            self.smoothed_amb.forge_intensity +=
                (self.ambience.forge_intensity - self.smoothed_amb.forge_intensity) * smooth;
            self.smoothed_amb.cathedral_choir +=
                (self.ambience.cathedral_choir - self.smoothed_amb.cathedral_choir) * smooth;
            self.smoothed_amb.void_hum +=
                (self.ambience.void_hum - self.smoothed_amb.void_hum) * smooth;
            self.smoothed_amb.charge_level +=
                (self.ambience.charge_level - self.smoothed_amb.charge_level) * 0.004;
            self.smoothed_amb.charge_is_magic = self.ambience.charge_is_magic;
            self.smoothed_amb.rain += (self.ambience.rain - self.smoothed_amb.rain) * smooth * 0.5;
            self.smoothed_amb.rain_indoor += (self.ambience.rain_indoor - self.smoothed_amb.rain_indoor) * smooth;
            self.smoothed_amb.birds += (self.ambience.birds - self.smoothed_amb.birds) * smooth * 0.3;
            self.smoothed_amb.crickets += (self.ambience.crickets - self.smoothed_amb.crickets) * smooth * 0.3;
            self.smoothed_amb.surf += (self.ambience.surf - self.smoothed_amb.surf) * smooth * 0.5;
            self.smoothed_amb.surf_pan += (self.ambience.surf_pan - self.smoothed_amb.surf_pan) * smooth;

            self.clock_sec += dt;
            let (mut sum_l, mut sum_r) = self.step_ambience(dt);

            // Step all active one-shot voices
            let mut vi = 0;
            while vi < self.voices.len() {
                let (vl, vr) = self.voices[vi].step(&mut self.rng);
                sum_l += vl;
                sum_r += vr;
                if self.voices[vi].age >= self.voices[vi].duration {
                    self.voices.swap_remove(vi);
                } else {
                    vi += 1;
                }
            }

            // Soft-clipping master limiter so dense boss fights never clip!
            let mv = self.master_volume;
            out_lr[f * 2] = (sum_l * mv).tanh();
            out_lr[f * 2 + 1] = (sum_r * mv).tanh();
        }
    }

    #[inline]
    fn step_ambience(&mut self, dt: f32) -> (f32, f32) {
        let a = self.smoothed_amb;
        let mut l = 0.0f32;
        let mut r = 0.0f32;

        // 1. Wind layer: dual-channel resonant filtered noise with slow natural gust LFO
        if a.wind_intensity > 0.005 {
            self.wind_lfo_phase += TAU * 0.16 * dt;
            let gust = 0.58 + 0.42 * self.wind_lfo_phase.sin() * (self.wind_lfo_phase * 0.43).cos();
            let base_f = (210.0 + a.wind_pitch * 420.0) * (0.78 + 0.42 * gust);
            let n1 = self.rng.white();
            let n2 = self.rng.white();
            let (_, wl, _) = self.wind_filt_l.process(n1, base_f, 0.24);
            let (_, wr, _) = self.wind_filt_r.process(n2, base_f * 1.07, 0.26);
            let gain = a.wind_intensity * gust * 0.14;
            l += wl * gain;
            r += wr * gain;
        }

        // 2. Crackling Fire / Torches / Braziers / Lava (spatialized stereo!)
        if a.fire_proximity > 0.005 {
            let n = self.rng.white();
            let (rumble, _, _) = self.fire_rumble_filt.process(n, 165.0, 0.65);
            // Random crisp ember crackle pops
            let pop_imp = if self.rng.unit() < 0.0022 * a.fire_proximity {
                self.rng.white() * 3.8
            } else {
                0.0
            };
            let (_, crackle, _) = self.fire_crackle_filt.process(pop_imp + n * 0.08, 2950.0, 0.22);
            let fire_s = (rumble * 0.34 + crackle * 0.42) * a.fire_proximity * 0.26;
            let pan = a.fire_pan.clamp(-1.0, 1.0);
            l += fire_s * (1.0 - pan * 0.45);
            r += fire_s * (1.0 + pan * 0.45);
        }

        // 3. Rushing Water / Aqueduct + Subterranean Cave Drips
        if a.water_proximity > 0.005 {
            let n = self.rng.white();
            let (_, rush, _) = self.water_filt.process(n, 680.0 + 180.0 * (self.clock_sec * 0.8).sin(), 0.42);
            let w_s = rush * a.water_proximity * 0.14;
            let pan = a.water_pan.clamp(-1.0, 1.0);
            l += w_s * (1.0 - pan * 0.45);
            r += w_s * (1.0 + pan * 0.45);
        }
        if a.cave_drip_rate > 0.01 {
            if self.drip_env <= 0.001 && self.rng.unit() < (0.000018 * a.cave_drip_rate) {
                self.drip_env = 1.0;
                self.drip_freq = 950.0 + self.rng.unit() * 1100.0;
                self.drip_pan = self.rng.white() * 0.75;
                self.drip_phase = 0.0;
            }
            if self.drip_env > 0.001 {
                self.drip_phase += TAU * (self.drip_freq * (1.0 + (1.0 - self.drip_env) * 0.38)) * dt;
                let plink = self.drip_phase.sin() * self.drip_env * 0.085;
                self.drip_env *= 0.9982;
                l += plink * (1.0 - self.drip_pan * 0.5);
                r += plink * (1.0 + self.drip_pan * 0.5);
            }
        }

        // 4. Clockwork Spire rhythmic mechanical tick-tock & gear hum
        if a.clockwork_intensity > 0.01 {
            self.clockwork_tick_acc += dt;
            if self.clockwork_tick_acc >= 0.50 {
                self.clockwork_tick_acc -= 0.50;
                self.clockwork_tick_env = 1.0;
                self.clockwork_tick_phase = 0.0;
            }
            if self.clockwork_tick_env > 0.001 {
                self.clockwork_tick_phase += TAU * 1420.0 * dt;
                let tick = self.clockwork_tick_phase.sin() * self.clockwork_tick_env * a.clockwork_intensity * 0.09;
                self.clockwork_tick_env *= 0.992;
                l += tick;
                r += tick * 0.92;
            }
        }

        // 5. Blackiron Mines / Caldera deep furnace rumble
        if a.forge_intensity > 0.01 {
            self.forge_phase += TAU * 56.0 * dt;
            let hum = (self.forge_phase.sin() * 0.65 + (self.forge_phase * 1.5).sin() * 0.35)
                * a.forge_intensity
                * 0.075;
            l += hum;
            r += hum;
        }

        // 6. Sunken Cathedral haunting fifth organ/choir drone
        if a.cathedral_choir > 0.01 {
            self.choir_p1 += TAU * 146.83 * dt; // D3
            self.choir_p2 += TAU * 220.00 * dt; // A3
            let swell = 0.65 + 0.35 * (self.clock_sec * 0.35).sin();
            let drone = (self.choir_p1.sin() * 0.55 + self.choir_p2.sin() * 0.45)
                * swell
                * a.cathedral_choir
                * 0.065;
            l += drone;
            r += drone;
        }

        // 7. Ashen Underdark abyssal void pulse
        if a.void_hum > 0.01 {
            self.void_p1 += TAU * 44.0 * dt;
            let pulse = 0.55 + 0.45 * (self.clock_sec * 0.6).sin();
            let sub = self.void_p1.sin() * pulse * a.void_hum * 0.09;
            l += sub;
            r += sub;
        }

        // 8. Live Hold-to-Charge Weapon / Spell rising tension hum!
        if a.charge_level > 0.02 {
            let c = a.charge_level.clamp(0.0, 1.0);
            let f1 = if a.charge_is_magic {
                240.0 + c * 520.0
            } else {
                120.0 + c * 240.0
            };
            self.charge_p1 += TAU * f1 * dt;
            self.charge_p2 += TAU * (f1 * 1.502) * dt;
            let hum = (self.charge_p1.sin() * 0.6 + self.charge_p2.sin() * 0.4) * c * 0.16;
            l += hum;
            r += hum;
        }

        let (nl, nr) = self.step_nature(a, dt);
        (l + nl, r + nr)
    }

    /// Rain, birdsong, crickets & owls, and sea surf.
    #[inline]
    fn step_nature(&mut self, a: AmbienceState, dt: f32) -> (f32, f32) {
        let mut l = 0.0f32;
        let mut r = 0.0f32;

        // 9. Rain: high hiss + body + droplet ticks outdoors, a muffled drumming under a roof.
        if a.rain > 0.004 {
            let indoor = a.rain_indoor.clamp(0.0, 1.0);
            let n1 = self.rng.white();
            let n2 = self.rng.white();
            let (_, _, hl) = self.rain_hp_l.process(n1, 3300.0, 0.7);
            let (_, _, hr) = self.rain_hp_r.process(n2, 3100.0, 0.7);
            let (body, _, _) = self.rain_body.process((n1 + n2) * 0.5, 1100.0, 0.8);
            let tick = if self.rng.unit() < 0.006 * a.rain { self.rng.white() * 2.2 } else { 0.0 };
            let (_, drop, _) = self.rain_drop.process(tick, 2900.0, 0.18);
            let roof_hit = if self.rng.unit() < 0.012 * a.rain { self.rng.white() * 3.0 } else { 0.0 };
            let (roof, _, _) = self.rain_roof.process((n1 + n2) * 0.3 + roof_hit, 420.0, 0.6);
            let g = a.rain * 0.6;
            let pan_drop = self.rng.white() * 0.6;
            l += g * ((1.0 - indoor) * (hl * 0.10 + body * 0.20 + drop * 0.22 * (1.0 - pan_drop)) + indoor * roof * 0.32);
            r += g * ((1.0 - indoor) * (hr * 0.10 + body * 0.20 + drop * 0.22 * (1.0 + pan_drop)) + indoor * roof * 0.32);
        }

        // 10. Birdsong by day: short phrases of whistled, sweeping notes.
        if a.birds > 0.01 {
            if self.bird_notes_left == 0 && self.rng.unit() < 0.000014 * a.birds {
                self.bird_notes_left = 2 + (self.rng.unit() * 5.0) as u32;
                self.bird_base = 2300.0 + self.rng.unit() * 2400.0;
                self.bird_pan = self.rng.white() * 0.85;
                self.bird_note_t = 0.0;
                self.bird_note_dur = 0.05 + self.rng.unit() * 0.10;
                self.bird_sweep = self.rng.white() * 0.5;
                self.bird_gap = 0.0;
            }
            if self.bird_notes_left > 0 {
                if self.bird_gap > 0.0 {
                    self.bird_gap -= dt;
                } else {
                    let un = (self.bird_note_t / self.bird_note_dur).min(1.0);
                    let f = self.bird_base * (1.0 + self.bird_sweep * un) * (1.0 + 0.03 * (TAU * 45.0 * self.bird_note_t).sin());
                    self.bird_phase = (self.bird_phase + TAU * f * dt) % TAU;
                    let s = self.bird_phase.sin() * (un * PI_F).sin() * 0.045 * a.birds;
                    l += s * (1.0 - self.bird_pan * 0.6);
                    r += s * (1.0 + self.bird_pan * 0.6);
                    self.bird_note_t += dt;
                    if self.bird_note_t >= self.bird_note_dur {
                        self.bird_notes_left -= 1;
                        self.bird_note_t = 0.0;
                        self.bird_note_dur = 0.05 + self.rng.unit() * 0.10;
                        self.bird_sweep = self.rng.white() * 0.6;
                        self.bird_gap = 0.03 + self.rng.unit() * 0.09;
                        self.bird_base *= 0.9 + self.rng.unit() * 0.2;
                    }
                }
            }
        }

        // 11. Night: two crickets chirping in bursts, and now and then an owl.
        if a.crickets > 0.01 {
            self.cricket_t += dt;
            for k in 0..2 {
                let rate = [0.58f32, 0.73][k];
                let ph = (self.cricket_t / rate + k as f32 * 0.37).fract();
                let burst = if ph < 0.2 { (ph / 0.2 * PI_F).sin() } else { 0.0 };
                if burst > 0.0 {
                    let pulse = (TAU * 34.0 * self.cricket_t + k as f32).sin().max(0.0);
                    self.cricket_p[k] = (self.cricket_p[k] + TAU * (4300.0 + k as f32 * 380.0) * dt) % TAU;
                    let s = self.cricket_p[k].sin() * pulse * pulse * burst * 0.022 * a.crickets;
                    let pan = if k == 0 { -0.6 } else { 0.55 };
                    l += s * (1.0 - pan * 0.7);
                    r += s * (1.0 + pan * 0.7);
                }
            }
            if self.owl_t > 6.0 && self.rng.unit() < 0.0000025 * a.crickets {
                self.owl_t = 0.0;
                self.owl_pan = self.rng.white() * 0.8;
            }
            if self.owl_t < 1.4 {
                let (f, env) = if self.owl_t < 0.38 {
                    (395.0, (self.owl_t / 0.38 * PI_F).sin())
                } else if self.owl_t > 0.55 {
                    (372.0, ((self.owl_t - 0.55) / 0.85 * PI_F).sin())
                } else {
                    (380.0, 0.0)
                };
                self.owl_phase = (self.owl_phase + TAU * f * dt) % TAU;
                let s = self.owl_phase.sin() * env * env * 0.05 * a.crickets;
                l += s * (1.0 - self.owl_pan * 0.6);
                r += s * (1.0 + self.owl_pan * 0.6);
            }
            self.owl_t += dt;
        }

        // 12. Sea surf: slow swells of low noise, a hiss as each wave breaks.
        if a.surf > 0.01 {
            self.surf_phase += TAU * 0.085 * dt;
            let w = 0.5 + 0.5 * self.surf_phase.sin();
            let swell = 0.25 + 0.75 * w * w;
            let n = self.rng.white();
            let (lp, _, _) = self.surf_lp.process(n, 380.0 + 300.0 * w, 0.7);
            let (_, bp, _) = self.surf_bp.process(n, 1500.0, 0.5);
            let s = (lp * 0.55 + bp * 0.25 * w * w) * swell * a.surf * 0.30;
            let pan = a.surf_pan.clamp(-1.0, 1.0);
            l += s * (1.0 - pan * 0.5);
            r += s * (1.0 + pan * 0.5);
        }
        (l, r)
    }
}

// ---------------------------------------------------------------------------
// Native Windows `winmm.dll` Low-Latency Stereo PCM Streaming Backend
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod winmm {
    use std::ffi::c_void;

    pub type HWAVEOUT = *mut c_void;
    pub const WAVE_FORMAT_PCM: u16 = 1;
    pub const WAVE_MAPPER: u32 = u32::MAX;
    pub const WHDR_DONE: u32 = 0x0000_0001;

    #[repr(C)]
    pub struct WAVEFORMATEX {
        pub w_format_tag: u16,
        pub n_channels: u16,
        pub n_samples_per_sec: u32,
        pub n_avg_bytes_per_sec: u32,
        pub n_block_align: u16,
        pub w_bits_per_sample: u16,
        pub cb_size: u16,
    }

    #[repr(C)]
    pub struct WAVEHDR {
        pub lp_data: *mut i8,
        pub dw_buffer_length: u32,
        pub dw_bytes_recorded: u32,
        pub dw_user: usize,
        pub dw_flags: u32,
        pub dw_loops: u32,
        pub lp_next: *mut WAVEHDR,
        pub reserved: usize,
    }

    #[link(name = "winmm")]
    extern "system" {
        pub fn waveOutOpen(
            phwo: *mut HWAVEOUT,
            u_device_id: u32,
            pwfx: *const WAVEFORMATEX,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        pub fn waveOutPrepareHeader(hwo: HWAVEOUT, pwh: *mut WAVEHDR, cbwh: u32) -> u32;
        pub fn waveOutUnprepareHeader(hwo: HWAVEOUT, pwh: *mut WAVEHDR, cbwh: u32) -> u32;
        pub fn waveOutWrite(hwo: HWAVEOUT, pwh: *mut WAVEHDR, cbwh: u32) -> u32;
        pub fn waveOutReset(hwo: HWAVEOUT) -> u32;
        pub fn waveOutClose(hwo: HWAVEOUT) -> u32;
    }
}

#[cfg(windows)]
fn winmm_audio_loop(rx: Receiver<AudioCommand>, running: Arc<AtomicBool>, init_vol: f32) {
    use std::mem::size_of;
    use std::ptr::null_mut;
    use std::time::Duration;
    use winmm::*;

    const NUM_BUFS: usize = 4;
    const FRAMES_PER_BUF: usize = 1024; // ~23ms per buffer at 44.1kHz
    const SAMPLES_PER_BUF: usize = FRAMES_PER_BUF * 2;

    let fmt = WAVEFORMATEX {
        w_format_tag: WAVE_FORMAT_PCM,
        n_channels: 2,
        n_samples_per_sec: SAMPLE_RATE_U32,
        n_avg_bytes_per_sec: SAMPLE_RATE_U32 * 4,
        n_block_align: 4,
        w_bits_per_sample: 16,
        cb_size: 0,
    };

    let mut hwo: HWAVEOUT = null_mut();
    let open_res = unsafe { waveOutOpen(&mut hwo, WAVE_MAPPER, &fmt, 0, 0, 0) };
    if open_res != 0 || hwo.is_null() {
        return; // No audio device available — fail silently without disturbing gameplay
    }

    let mut pcm_bufs: Vec<Vec<i16>> = (0..NUM_BUFS)
        .map(|_| vec![0i16; SAMPLES_PER_BUF])
        .collect();
    let mut headers: Vec<WAVEHDR> = (0..NUM_BUFS)
        .map(|i| WAVEHDR {
            lp_data: pcm_bufs[i].as_mut_ptr() as *mut i8,
            dw_buffer_length: (SAMPLES_PER_BUF * size_of::<i16>()) as u32,
            dw_bytes_recorded: 0,
            dw_user: 0,
            dw_flags: 0,
            dw_loops: 0,
            lp_next: null_mut(),
            reserved: 0,
        })
        .collect();

    let mut mixer = AudioMixer::new(init_vol);
    let mut float_buf = vec![0.0f32; SAMPLES_PER_BUF];

    // Prime all 4 buffers
    for i in 0..NUM_BUFS {
        mixer.render_stereo(&mut float_buf);
        for (dst, &src) in pcm_bufs[i].iter_mut().zip(float_buf.iter()) {
            *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
        }
        unsafe {
            waveOutPrepareHeader(hwo, &mut headers[i], size_of::<WAVEHDR>() as u32);
            waveOutWrite(hwo, &mut headers[i], size_of::<WAVEHDR>() as u32);
        }
    }

    while running.load(Ordering::Relaxed) {
        // Drain all queued game audio commands
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                AudioCommand::Play { event, world_pos } => mixer.trigger(event, world_pos),
                AudioCommand::UpdateListener { pos, right } => mixer.set_listener(pos, right),
                AudioCommand::UpdateAmbience(amb) => mixer.set_ambience(amb),
                AudioCommand::SetMasterVolume(v) => mixer.set_master_volume(v),
                AudioCommand::SetMuted(m) => mixer.set_muted(m),
            }
        }

        let mut filled_any = false;
        for i in 0..NUM_BUFS {
            if (headers[i].dw_flags & WHDR_DONE) != 0 {
                mixer.render_stereo(&mut float_buf);
                for (dst, &src) in pcm_bufs[i].iter_mut().zip(float_buf.iter()) {
                    *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                }
                unsafe {
                    waveOutWrite(hwo, &mut headers[i], size_of::<WAVEHDR>() as u32);
                }
                filled_any = true;
            }
        }
        if !filled_any {
            thread::sleep(Duration::from_millis(4));
        }
    }

    unsafe {
        waveOutReset(hwo);
        for i in 0..NUM_BUFS {
            waveOutUnprepareHeader(hwo, &mut headers[i], size_of::<WAVEHDR>() as u32);
        }
        waveOutClose(hwo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(buf: &[f32]) -> f32 {
        let sum: f32 = buf.iter().map(|&x| x * x).sum();
        (sum / buf.len().max(1) as f32).sqrt()
    }

    #[test]
    fn all_20_monster_archetypes_have_distinct_audible_voices() {
        let mut profiles = Vec::new();
        for id in 0..20u8 {
            let p = monster_voice_profile(id);
            let mut mixer = AudioMixer::new(1.0);
            mixer.trigger(
                SoundEvent::MonsterVoice {
                    archetype_id: id,
                    intent: MonsterVoiceIntent::Attack,
                },
                None,
            );
            let mut buf = vec![0.0f32; 4096];
            mixer.render_stereo(&mut buf);
            let energy = rms(&buf);
            assert!(
                energy > 0.01 && energy.is_finite(),
                "Monster archetype {id} must synthesize audible non-NaN audio (rms={energy})"
            );
            profiles.push((p.base_hz.round() as i32, p.formant_hz.round() as i32));
        }
        // Verify each monster has a distinct vocal signature
        for i in 0..profiles.len() {
            for j in (i + 1)..profiles.len() {
                assert_ne!(
                    profiles[i], profiles[j],
                    "Monster archetypes {i} and {j} must have distinct vocal pitch/formant signatures"
                );
            }
        }
    }

    #[test]
    fn footsteps_spatial_panning_and_ambience_render_cleanly() {
        let mut mixer = AudioMixer::new(1.0);
        mixer.set_listener(Vec3::ZERO, Vec3::X);

        // Sound to the right (+X) must be louder in right channel than left channel
        mixer.trigger(
            SoundEvent::WeaponHitWall { is_metal_surface: true },
            Some(Vec3::new(6.0, 0.0, 0.0)),
        );
        let mut buf = vec![0.0f32; 2048];
        mixer.render_stereo(&mut buf);
        let left_e: f32 = buf.iter().step_by(2).map(|x| x * x).sum();
        let right_e: f32 = buf.iter().skip(1).step_by(2).map(|x| x * x).sum();
        assert!(right_e > left_e * 3.0, "Right-side sound must pan strongly right ({right_e} vs {left_e})");

        // All 11 footstep surfaces must produce clean finite audio
        let surfaces = [
            SurfaceKind::Stone,
            SurfaceKind::WetStone,
            SurfaceKind::Metal,
            SurfaceKind::Wood,
            SurfaceKind::Water,
            SurfaceKind::Snow,
            SurfaceKind::Ice,
            SurfaceKind::Grass,
            SurfaceKind::Ash,
            SurfaceKind::Lava,
            SurfaceKind::Cloth,
        ];
        for s in surfaces {
            let mut m = AudioMixer::new(1.0);
            m.trigger(
                SoundEvent::Footstep {
                    surface: s,
                    sprinting: false,
                    armor_weight: 22.0,
                },
                None,
            );
            let mut b = vec![0.0f32; 2048];
            m.render_stereo(&mut b);
            assert!(rms(&b) > 0.005, "Footstep on {s:?} must be audible");
        }

        // Environmental ambience (wind + fire + water + charge) must synthesize smoothly
        let mut amb_mixer = AudioMixer::new(1.0);
        amb_mixer.set_ambience(AmbienceState {
            wind_intensity: 0.8,
            wind_pitch: 0.6,
            fire_proximity: 0.9,
            fire_pan: -0.5,
            water_proximity: 0.5,
            water_pan: 0.4,
            cave_drip_rate: 0.7,
            charge_level: 0.6,
            ..Default::default()
        });
        let mut abuf = vec![0.0f32; 8192];
        amb_mixer.render_stereo(&mut abuf);
        let ae = rms(&abuf);
        assert!(ae > 0.01 && ae < 0.95, "Ambience must be audible and non-clipping (rms={ae})");
    }

    #[test]
    fn world_and_weather_sounds_are_audible_finite_and_bounded() {
        let events = [
            SoundEvent::Thunder { distance: 0.2 },
            SoundEvent::Thunder { distance: 2.8 },
            SoundEvent::HorseHoof { gallop: true, surface: SurfaceKind::Stone },
            SoundEvent::HorseHoof { gallop: false, surface: SurfaceKind::Grass },
            SoundEvent::HorseHoof { gallop: true, surface: SurfaceKind::Water },
            SoundEvent::HorseNeigh,
            SoundEvent::HorseSnort,
            SoundEvent::WaterSplash { big: true },
            SoundEvent::WaterSplash { big: false },
            SoundEvent::SwimStroke,
            SoundEvent::LanternToggle { raise: true },
            SoundEvent::LanternToggle { raise: false },
            SoundEvent::MapPaper { open: true },
            SoundEvent::LocationDiscovered,
            SoundEvent::Springboard,
            SoundEvent::FogGateWhoosh,
            SoundEvent::LiftChain,
            SoundEvent::LevelUp,
            SoundEvent::EnemyStep { heavy: true },
            SoundEvent::EnemyStep { heavy: false },
            SoundEvent::HourBell { distant: false },
            SoundEvent::HourBell { distant: true },
            SoundEvent::NpcGreet,
            SoundEvent::IceSkid,
        ];
        for ev in events {
            let mut mixer = AudioMixer::new(1.0);
            mixer.trigger(ev, None);
            let mut buf = vec![0.0f32; 2 * 44_100];
            mixer.render_stereo(&mut buf);
            let e = rms(&buf[..buf.len() / 4]);
            let peak = buf.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
            assert!(buf.iter().all(|x| x.is_finite()), "{ev:?} produced NaN");
            assert!(e > 0.004, "{ev:?} must be audible (rms={e})");
            assert!(peak < 0.99, "{ev:?} clips (peak={peak})");
        }
    }

    #[test]
    fn nature_ambience_layers_render() {
        for (rain, indoor, birds, crickets, surf) in [
            (1.0, 0.0, 0.0, 0.0, 0.0),
            (1.0, 1.0, 0.0, 0.0, 0.0),
            (0.0, 0.0, 1.0, 0.0, 0.0),
            (0.0, 0.0, 0.0, 1.0, 0.0),
            (0.0, 0.0, 0.0, 0.0, 1.0),
        ] {
            let mut mixer = AudioMixer::new(1.0);
            mixer.set_ambience(AmbienceState { rain, rain_indoor: indoor, birds, crickets, surf, ..Default::default() });
            // Let the smoothed parameters settle, then measure.
            let mut buf = vec![0.0f32; 2 * 44_100 * 6];
            mixer.render_stereo(&mut buf);
            let tail = &buf[buf.len() / 2..];
            let e = rms(tail);
            assert!(tail.iter().all(|x| x.is_finite()));
            assert!(e > 0.0015 && e < 0.6, "layer rain {rain} indoor {indoor} birds {birds} crickets {crickets} surf {surf}: rms {e}");
        }
    }
}
