//! Master game state orchestrator for Ash & Iron:
//! drives the 240 Hz fixed simulation, Iron Spike Tomb ritual, 3D ray-traced
//! rendering, boss arenas, Tomb-to-Tomb warping, and auto-save persistence.

use crate::engine::audio::{AmbienceState, AudioEngine, MonsterVoiceIntent, SoundEvent, SurfaceKind};
use crate::engine::input::{BufferedAction, FrameInput, InputManager, RumbleKind};
use crate::engine::mesh::{
    build_boss_mesh, build_enemy_mesh, build_loot_drop_orb, build_player_mesh, build_slash_ribbon,
    build_wall_block,
};
use crate::engine::particles3d::ParticleSystem3D;
use crate::engine::raytracer::{
    RtConfig, RtMode, RtQuality, RtScene, RtStats, RT_MASK_PLAYER_BODY,
};
use crate::engine::renderer3d::{
    PointLight, RenderEnv, Renderer3D, WaterRipple, MAT_EMISSIVE, MAX_WATER_RIPPLES,
};
use crate::engine::terminal::{Rgb, TerminalBuffer};
use crate::game::armors::RollTier;
use crate::game::camera::{wrap_angle, Camera3D, CameraMode};
use crate::game::classes::CharacterClass;
use crate::game::combat::{
    collect_combat_lights, resolve_player_attack_release,
    tick_projectiles, ActiveFirePatch, ActiveFlashbang, CombatOutcomes, Projectile3D,
    ProjectileKind,
};
use crate::game::enemy_ai;
use crate::game::world_stream::{
    render_distance_for_level, render_distance_label, StreamSettings, WorldStreamer,
    RENDER_DISTANCE_PRESETS, SYNC_RADIUS,
};
use crate::game::projectile_fx;
use crate::game::enemies::{
    spawn_world_enemies, Enemy, EnemyArchetype, INVADER_TRIGGERS,
};
use crate::game::items::{
    ItemId, ResinBuff, ASHEN_VIAL_HEAL_AMOUNT, ASHEN_VIAL_HEAL_RATIO, CINDER_SHARD_ASH_VALUE,
    FLASHBANG_THROW_SPEED, PITCH_FIREBOMB_THROW_SPEED, THROWING_DAGGER_DAMAGE,
    THROWING_DAGGER_POISE_DAMAGE, THROWING_DAGGER_SPEED,
};
use crate::game::loot::{roll_enemy_loot_drop, LootReward, WorldDrop};
use crate::game::player::{AttackKind, Player, PlayerAction};
use crate::game::save::{
    default_save_path, delete_profile_at, list_profile_summaries, load_or_default_at_path,
    profile_save_path, profiles_dir, save_to_path, BloodstainData, ProfileSummary, SaveData,
    SaveLoadStatus, BOSS_COUNT, CHEST_COUNT, DESTROYABLE_WALL_COUNT, INVADER_COUNT, MAX_PROFILES,
    NPC_COUNT, SHORTCUT_COUNT, TOMB_COUNT,
};
use crate::game::weapons::{DamageType, ElementKind, SmithingMaterial};
use crate::game::world3d::{
    InteractableKind, InteractablePrompt, PickupReward, TrapKind, World3D, ZoneId,
};
use glam::{Mat4, Vec3};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Title,
    ProfileSelect,
    CharacterCreation,
    Playing,
    SpikeTombAnim,
    SpikeTombMenu,
    Inventory,
    NpcDialogue,
    Dead,
    Victory,
}

impl AppState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::ProfileSelect => "ProfileSelect",
            Self::CharacterCreation => "CharacterCreation",
            Self::Playing => "Playing",
            Self::SpikeTombAnim => "SpikeTombAnim",
            Self::SpikeTombMenu => "SpikeTombMenu",
            Self::Inventory => "Inventory",
            Self::NpcDialogue => "NpcDialogue",
            Self::Dead => "Dead",
            Self::Victory => "Victory",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TombWarpResult {
    None,
    Warped,
    RejectedNotAtTomb,
    RejectedUndiscovered,
    RejectedSameTomb,
}

impl TombWarpResult {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Warped => "Warped",
            Self::RejectedNotAtTomb => "RejectedNotAtTomb",
            Self::RejectedUndiscovered => "RejectedUndiscovered",
            Self::RejectedSameTomb => "RejectedSameTomb",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PendingInvader {
    pub index: usize,
    pub timer: f32,
    pub pos: Vec3,
    pub zone: ZoneId,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TrapRuntimeState {
    pub hit_cooldown: f32,
    pub trigger_cooldown: f32,
    pub prev_active: bool,
    pub disabled: bool,
}

/// Settings tab rows: RT Mode, RT Quality, ASCII Style, Render Resolution, UI Scale, Camera View,
/// Preview Spin, Audio Volume, Render Distance, Return to Main Menu.
pub const SETTINGS_ROWS: usize = 10;

/// Radius (m) of static geometry built synchronously at startup; the rest streams in.
const STARTUP_PRIME_RADIUS: f32 = 128.0;

/// Bounding radius used to cull enemy meshes (covers big weapons and wide stances).
const ENEMY_CULL_RADIUS: f32 = 3.2;
/// Extra frustum padding so dynamic meshes just off-screen still cast shadows into view.
const ENEMY_SHADOW_PAD: f32 = 4.0;
/// Enemies whose projected body radius is below this many character rows are not meshed.
const ENEMY_LOD_MIN_ROWS: f32 = 0.3;
/// Optical depth (density x distance) past which distance fog hides a body: ln(1/0.08) = 92% fog.
const ENEMY_FOG_CULL_OPTICAL_DEPTH: f32 = 2.53;

pub struct GameState {
    pub app_state: AppState,
    pub save_path: PathBuf,
    pub save_data: SaveData,
    pub has_existing_save: bool,

    pub world: World3D,
    pub rt_scene: RtScene,
    /// Tile streaming of static geometry (automatic load/unload around the camera).
    pub streamer: WorldStreamer,
    /// GPU memory budget for streamed geometry (set once the GPU device exists).
    pub gpu_pool_budget: Option<crate::engine::gpu_rt::GpuPoolBudget>,
    /// RAM cache budget for built tiles (40% of system memory, computed once).
    pub stream_cache_budget: usize,
    pub renderer: Renderer3D,
    pub rt_config: RtConfig,
    pub last_rt_stats: RtStats,

    pub player: Player,
    pub camera: Camera3D,
    pub enemies: Vec<Enemy>,
    pub particles: ParticleSystem3D,
    pub projectiles: Vec<Projectile3D>,
    pub flashbangs: Vec<ActiveFlashbang>,
    pub fire_patches: Vec<ActiveFirePatch>,

    // World progression
    pub discovered_tombs: [bool; TOMB_COUNT],
    pub last_tomb: usize,
    pub at_tomb_index: Option<usize>,
    pub tomb_warp_result: TombWarpResult,
    pub unlocked_shortcuts: [bool; SHORTCUT_COUNT],
    pub defeated_bosses: [bool; BOSS_COUNT],
    pub destroyed_walls: [bool; DESTROYABLE_WALL_COUNT],
    pub defeated_invaders: [bool; INVADER_COUNT],
    pub opened_chests: [bool; CHEST_COUNT],
    pub quest_stages: [u8; NPC_COUNT],
    pub unlocked_tavern_rooms: [bool; crate::game::save::TAVERN_ROOM_COUNT],
    pub npc_hits: [u8; NPC_COUNT],
    pub npc_hostile: [bool; NPC_COUNT],
    pub npc_dead: [bool; NPC_COUNT],
    pub active_npc_idx: Option<usize>,
    pub npc_cursor: usize,
    pub world_drops: Vec<WorldDrop>,
    pub loot_roll_counter: u64,
    pub pending_invader: Option<PendingInvader>,
    /// Seconds before each ambush point (see `world_legends::AMBUSHES`) can spring again.
    pub ambush_cooldown: Vec<f32>,
    /// Whether each Legend's banner was shown since it last appeared.
    pub legend_announced: Vec<bool>,
    pub trap_hit_cooldown: f32,
    pub trap_states: Vec<TrapRuntimeState>,
    pub pulled_levers: Vec<bool>,
    pub collected_pickups: Vec<u32>,
    pub active_boss_idx: Option<usize>,

    // Lock-on & interaction
    pub locked_target_idx: Option<usize>,
    pub lock_los_lost_timer: f32,
    pub nearest_prompt: Option<InteractablePrompt>,
    pub last_interaction_message: String,

    // Spike Tomb ritual animation
    pub tomb_anim_elapsed: f32,
    pub tomb_lid_slammed: bool,

    // Visual juice & banners
    pub time: f32,
    pub hitstop_timer: f32,
    pub screen_flash_tint: Rgb,
    pub screen_flash_strength: f32,
    pub zone_banner: Option<(String, f32)>,
    /// Open-world location the player stands in (for banners).
    pub current_location: Option<usize>,
    /// Sideways body lean into turns (radians, smoothed) and the yaw it was measured from.
    pub body_lean: f32,
    lean_prev_yaw: f32,
    /// Hollowmere's secret levers the hand lantern has shown this session.
    pub lantern_lever_seen: [bool; crate::game::world_manor::LANTERN_LEVER_COUNT],
    pub boss_banner: Option<(String, f32)>,
    pub event_log: Vec<String>,

    // Menu cursors & multi-profile / character creation state
    pub title_cursor: usize,
    pub profile_cursor: usize,
    pub active_profile_slot: usize,
    pub profile_summaries: Vec<ProfileSummary>,
    pub create_class_idx: usize,
    pub create_name: String,
    pub create_slot: usize,
    pub auto_save_flash_timer: f32,
    pub tomb_menu_cursor: usize,
    pub tomb_sub_cursor: usize,
    pub inv_tab: usize,
    pub inv_cursor: usize,
    pub inv_preview_yaw: f32,
    pub inv_auto_spin: bool,
    /// Character Creation live 3D preview: `(class index, starting-loadout Player)`.
    pub creation_preview: Option<(usize, Box<Player>)>,

    // Runtime metrics & controls
    pub fps_smoothed: f32,
    pub frame_ms_smoothed: f32,
    pub ticks_simulated: u64,
    pub frames_rendered: u64,
    pub using_gamepad: bool,
    pub gamepad_name: String,
    pub quit_requested: bool,

    // Reusable per-frame lights scratch buffer & smooth eye-adaptation atmosphere state
    pub lights_scratch: Vec<PointLight>,
    pub cur_ambient: f32,
    pub cur_fog_rgb: [f32; 3],
    pub cur_fog_density: f32,
    pub cur_outdoor_factor: f32,
    pub last_ambient_luminance: f32,
    pub last_flash_intensity: f32,
    pub pending_rumbles: Vec<RumbleKind>,
    pub gpu_adapter_label: Option<String>,
    pub water_ripples: [WaterRipple; MAX_WATER_RIPPLES],
    pub water_ripple_cursor: usize,
    pub water_ripple_count: u32,
    pub water_step_timer: f32,
    /// Hour of the day in `[0, 24)` (open-world day/night cycle).
    pub time_of_day: f32,
    /// Riding the horse (open world).
    pub mounted: bool,
    /// World map overlay (M): the game is paused while it is open.
    pub show_map: bool,
    /// Rain, thunderstorms and lightning (open world).
    pub weather: crate::game::weather::Weather,
    /// `[0, 1]`: 1 when a roof shelters the player from the rain (smoothed).
    pub rain_shelter: f32,
    /// Nearest sea shore / river: `(proximity, world direction)` (refreshed a few times a second).
    sea_ambience: (f32, Vec3),
    river_ambience: (f32, Vec3),
    water_ambience_timer: f32,
    enemy_step_half: Vec<i32>,
    prev_swimming: bool,
    swim_stroke_cd: f32,
    hoof_acc: f32,
    prev_hour: i32,
    /// Town bell: tolls left, time to the next toll, heard from afar.
    bell: (u32, f32, bool),
    ice_skid_cd: f32,
    rain_ripple_cd: f32,
    /// Smoothed horse speed (m/s) for the gallop animation.
    pub horse_speed: f32,

    // Real-time 3D Procedural Audio Synthesizer & trackers
    pub audio: AudioEngine,
    /// F1 debug / cheat menu state (teleport, give gear, god mode...).
    pub debug: crate::game::debug_menu::DebugMenu,
    pub last_footstep_half: i32,
    pub last_climb_half: i32,
    pub prev_grounded: bool,
    pub monster_idle_voice_cd: f32,
    pub enemy_windup_voiced: Vec<bool>,
}

/// Most lights sent to the GPU per frame (see `budget_lights`).
pub const MAX_GPU_LIGHTS: usize = 40;

/// Horse speeds (m/s): trot when walking, gallop when sprinting.
pub const HORSE_TROT: f32 = 9.5;
pub const HORSE_GALLOP: f32 = 16.0;

/// Real seconds for a full open-world day (24 minutes: one game hour per real minute).
pub const DAY_LENGTH_SEC: f32 = 1440.0;

/// Direction toward the sun at `hour` (toward the moon at night). Rises in the east (+x).
pub fn sun_direction(hour: f32) -> Vec3 {
    let phi = (hour - 6.0) / 12.0 * std::f32::consts::PI;
    let (sx, sy) = (phi.cos(), phi.sin());
    if sy >= -0.05 {
        Vec3::new(sx * 0.85, sy.max(0.0) * 0.95 + 0.02, 0.38).normalize()
    } else {
        // Moon: opposite arc.
        Vec3::new(-sx * 0.6, (-sy) * 0.8 + 0.1, -0.7).normalize()
    }
}

/// Daylight in `[0, 1]`: 0 at night, ramps through dawn (~5h-8h) and dusk (~17h-19h).
pub fn daylight_at(hour: f32) -> f32 {
    let phi = (hour - 6.0) / 12.0 * std::f32::consts::PI;
    let y = phi.sin();
    let t = ((y + 0.08) / 0.38).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Idle enemies farther than this are not simulated (open world and shared dungeon zones).
pub const ENEMY_SIM_RADIUS: f32 = 110.0;

/// Water deeper than this (surface to bed, m) is swum instead of waded.
pub const SWIM_DEPTH: f32 = 1.35;
/// Depth of the player's feet below the surface while swimming (head above water).
pub const SWIM_FLOAT: f32 = 1.25;

impl GameState {
    pub fn new(
        save_path: Option<PathBuf>,
        rt_mode_override: Option<RtMode>,
        rt_quality_override: Option<RtQuality>,
        viewport_w: usize,
        viewport_h: usize,
    ) -> Self {
        let path = save_path.unwrap_or_else(default_save_path);
        let (mut save_data, load_status) = load_or_default_at_path(&path);
        let has_existing_save = matches!(load_status, SaveLoadStatus::Loaded);

        if let Some(m) = rt_mode_override {
            save_data.rt_mode = m;
        }
        if let Some(q) = rt_quality_override {
            save_data.rt_quality = q;
        }

        let mut event_log = Vec::new();
        if let SaveLoadStatus::RecoveredFromCorrupt(msg) = load_status {
            event_log.push(format!("Corrupted save recovered: {}", msg));
        }

        let mut world = World3D::build();
        // Static geometry is streamed per tile; the monolithic triangle list is no longer needed.
        let mut streamer = WorldStreamer::from_static_tris(&world.static_rt_tris);
        world.static_rt_tris = Vec::new();
        if let Some(ow) = world.open_world.clone() {
            let layer = crate::game::open_world_tiles::open_world_layer(ow);
            streamer.add_layer(
                layer.source,
                layer.origin_x,
                layer.origin_z,
                layer.cols,
                layer.rows,
                layer.bounds,
            );
        }
        let mut rt_scene = RtScene::new_streaming(256);
        let renderer = Renderer3D::new(viewport_w.max(40), viewport_h.max(16));
        let rt_config = RtConfig {
            mode: save_data.rt_mode,
            quality: save_data.rt_quality,
            threads: 0,
            ascii_style: save_data.ascii_style,
        };

        let mut player = Player::from_save(&save_data);
        if crate::game::open_world::start_in_open_world() && world.open_world.is_some() {
            let (pos, zone) = Self::open_world_spawn(&world);
            player.pos = pos;
            player.zone = zone;
            player.last_safe_pos = pos;
        }
        let enemies = spawn_world_enemies(&save_data.defeated_bosses);
        let discovered_tombs = save_data.discovered_tombs;
        let last_tomb = save_data.last_tomb.min(TOMB_COUNT - 1);
        let unlocked_shortcuts = save_data.unlocked_shortcuts;
        let defeated_bosses = save_data.defeated_bosses;
        let destroyed_walls = save_data.destroyed_walls;
        let defeated_invaders = save_data.defeated_invaders;
        let opened_chests = save_data.opened_chests;
        let quest_stages = save_data.quest_stages;
        let unlocked_tavern_rooms = save_data.unlocked_tavern_rooms;
        let npc_hits = save_data.npc_hits;
        let npc_hostile = save_data.npc_hostile;
        let npc_dead = save_data.npc_dead;
        let mut world = world;
        world.unlocked_tavern_rooms = unlocked_tavern_rooms;
        for i in 0..NPC_COUNT {
            world.npc_hidden[i] = npc_dead[i] || npc_hostile[i];
        }
        if has_existing_save {
            player.validate_loaded_position(
                &world,
                &unlocked_shortcuts,
                &defeated_bosses,
                &destroyed_walls,
                last_tomb,
            );
        }
        let mut enemies = enemies;
        for npc in &world.npcs {
            if npc_hostile[npc.id] && !npc_dead[npc.id] {
                enemies.push(Enemy::spawn_hostile_npc(npc));
            }
        }
        for (i, &opened) in opened_chests.iter().enumerate() {
            if opened && i < world.chest_open_t.len() {
                world.chest_open_t[i] = 1.0;
            }
        }
        let collected_pickups = save_data.collected_pickups.clone();

        // Make the start area resident before the first frame (the rest streams in async).
        streamer.ensure_resident_near(&mut rt_scene, player.pos, STARTUP_PRIME_RADIUS);

        let init_zone = player.zone;
        let init_fog = init_zone.fog_color();
        let init_audio_vol = save_data.audio_volume.clamp(0.0, 1.0);
        let enemy_count = enemies.len();
        let trap_count = world.traps.len();
        let lever_count = world.trap_levers.len();
        Self {
            app_state: AppState::Title,
            save_path: path,
            save_data,
            has_existing_save,
            world,
            rt_scene,
            streamer,
            gpu_pool_budget: None,
            stream_cache_budget: crate::game::world_stream::default_cache_budget_bytes(),
            renderer,
            rt_config,
            last_rt_stats: RtStats::default(),
            player,
            camera: Camera3D::default(),
            enemies,
            particles: ParticleSystem3D::new(),
            projectiles: Vec::new(),
            flashbangs: Vec::new(),
            fire_patches: Vec::new(),
            discovered_tombs,
            last_tomb,
            at_tomb_index: None,
            tomb_warp_result: TombWarpResult::None,
            unlocked_shortcuts,
            defeated_bosses,
            destroyed_walls,
            defeated_invaders,
            opened_chests,
            quest_stages,
            unlocked_tavern_rooms,
            npc_hits,
            npc_hostile,
            npc_dead,
            active_npc_idx: None,
            npc_cursor: 0,
            world_drops: Vec::new(),
            loot_roll_counter: 1,
            pending_invader: None,
            ambush_cooldown: vec![0.0; crate::game::world_legends::AMBUSHES.len()],
            legend_announced: vec![false; crate::game::world_legends::LEGENDS.len()],
            trap_hit_cooldown: 0.0,
            trap_states: vec![TrapRuntimeState::default(); trap_count],
            pulled_levers: vec![false; lever_count],
            collected_pickups,
            active_boss_idx: None,
            locked_target_idx: None,
            lock_los_lost_timer: 0.0,
            nearest_prompt: None,
            last_interaction_message: String::new(),
            tomb_anim_elapsed: 0.0,
            tomb_lid_slammed: false,
            time: 0.0,
            hitstop_timer: 0.0,
            screen_flash_tint: Rgb::BLACK,
            screen_flash_strength: 0.0,
            zone_banner: None,
            current_location: None,
            lantern_lever_seen: [false; crate::game::world_manor::LANTERN_LEVER_COUNT],
            body_lean: 0.0,
            lean_prev_yaw: 0.0,
            boss_banner: None,
            event_log,
            title_cursor: 0,
            profile_cursor: 0,
            active_profile_slot: 0,
            profile_summaries: list_profile_summaries(&profiles_dir()),
            create_class_idx: 0,
            create_name: "AshenOne".to_string(),
            create_slot: 0,
            auto_save_flash_timer: 0.0,
            tomb_menu_cursor: 0,
            tomb_sub_cursor: 0,
            inv_tab: 0,
            inv_cursor: 0,
            inv_preview_yaw: std::f32::consts::PI,
            inv_auto_spin: true,
            creation_preview: None,
            fps_smoothed: 144.0,
            frame_ms_smoothed: 6.9,
            ticks_simulated: 0,
            frames_rendered: 0,
            using_gamepad: false,
            gamepad_name: String::new(),
            quit_requested: false,
            lights_scratch: Vec::with_capacity(48),
            cur_ambient: init_zone.base_ambient(),
            cur_fog_rgb: [init_fog.r as f32, init_fog.g as f32, init_fog.b as f32],
            cur_fog_density: init_zone.fog_density(),
            cur_outdoor_factor: if init_zone.is_outdoor() { 1.0 } else { 0.0 },
            last_ambient_luminance: init_zone.base_ambient(),
            last_flash_intensity: 0.0,
            pending_rumbles: Vec::new(),
            gpu_adapter_label: None,
            water_ripples: [WaterRipple::default(); MAX_WATER_RIPPLES],
            water_ripple_cursor: 0,
            water_ripple_count: 0,
            water_step_timer: 0.0,
            time_of_day: 8.5,
            mounted: false,
            show_map: false,
            weather: crate::game::weather::Weather::default(),
            rain_shelter: 0.0,
            sea_ambience: (0.0, Vec3::X),
            river_ambience: (0.0, Vec3::X),
            water_ambience_timer: 0.0,
            enemy_step_half: Vec::new(),
            prev_swimming: false,
            swim_stroke_cd: 0.0,
            hoof_acc: 0.0,
            prev_hour: -1,
            bell: (0, 0.0, false),
            ice_skid_cd: 0.0,
            rain_ripple_cd: 0.0,
            horse_speed: 0.0,
            audio: AudioEngine::new(true, init_audio_vol),
            debug: Default::default(),
            last_footstep_half: 0,
            last_climb_half: 0,
            prev_grounded: true,
            monster_idle_voice_cd: 2.5,
            enemy_windup_voiced: vec![false; enemy_count],
        }
    }

    fn atmosphere_target_zone(&self) -> ZoneId {
        if matches!(
            self.app_state,
            AppState::Title | AppState::ProfileSelect | AppState::CharacterCreation
        ) {
            ZoneId::AshenSanctuary
        } else {
            self.player.zone
        }
    }

    /// Target atmosphere `(ambient, fog rgb, fog density, outdoor, height fog)`: the open
    /// world blends per-region settings by position, the legacy world uses the zone table.
    fn atmosphere_targets(&self) -> (f32, [f32; 3], f32, f32, (f32, f32, f32, Rgb)) {
        let in_menu = matches!(
            self.app_state,
            AppState::Title | AppState::ProfileSelect | AppState::CharacterCreation
        );
        if !in_menu {
            if let Some(ow) = self.world.ow_at(self.player.pos.x, self.player.pos.z) {
                // Under a roof (refectory, great hall, Pantheon wings): the zone's interior
                // lighting, no sky fill.
                let pos = self.player.pos;
                if self.world.ceiling_height_above(pos).is_some_and(|c| c - pos.y < 12.0) {
                    let z = self.player.zone;
                    let fc = z.fog_color();
                    return (z.base_ambient(), [fc.r as f32, fc.g as f32, fc.b as f32], z.fog_density(), 0.0, z.height_fog());
                }
                let a = ow.atmosphere(self.player.pos);
                let fc = a.fog_color;
                // Day/night: brighter ambient and a pale haze by day.
                let day = daylight_at(self.time_of_day);
                let dusk = (1.0 - (sun_direction(self.time_of_day).y.abs() * 3.2)).clamp(0.0, 1.0) * (day * 3.0).min(1.0);
                let haze = [150.0 + 60.0 * dusk, 166.0 + 4.0 * dusk, 190.0 - 70.0 * dusk];
                let fog = [
                    fc.r as f32 + (haze[0] - fc.r as f32) * day,
                    fc.g as f32 + (haze[1] - fc.g as f32) * day,
                    fc.b as f32 + (haze[2] - fc.b as f32) * day,
                ];
                // Rain: grey, darker and foggier (snowstorms whiten the tundra instead).
                let wet = self.weather.rain.clamp(0.0, 1.0) * if self.player.zone.is_volcanic() { 0.0 } else { 1.0 };
                let grey = if self.player.zone.is_snowy() { 200.0 } else { 112.0 } * (0.35 + 0.65 * day);
                let fog = [
                    fog[0] + (grey - fog[0]) * wet * 0.75,
                    fog[1] + (grey * 1.03 - fog[1]) * wet * 0.75,
                    fog[2] + (grey * 1.10 - fog[2]) * wet * 0.75,
                ];
                return (
                    (a.ambient + 0.22 * day) * (1.0 - 0.30 * wet),
                    fog,
                    a.fog_density * (1.0 - 0.45 * day) * (1.0 + 1.7 * wet),
                    1.0,
                    a.height_fog,
                );
            }
        }
        let z = self.atmosphere_target_zone();
        let fc = z.fog_color();
        (
            z.base_ambient(),
            [fc.r as f32, fc.g as f32, fc.b as f32],
            z.fog_density(),
            if z.is_outdoor() { 1.0 } else { 0.0 },
            z.height_fog(),
        )
    }

    /// Immediately aligns smoothed atmosphere (ambient, fog, sky fill) to the active zone
    /// on teleports, tomb warps, respawns, or save loads.
    pub fn snap_atmosphere_to_zone(&mut self) {
        let (amb, fog_rgb, fog_den, outdoor, _) = self.atmosphere_targets();
        self.cur_ambient = amb;
        self.cur_fog_rgb = fog_rgb;
        self.cur_fog_density = fog_den;
        self.cur_outdoor_factor = outdoor;
        self.last_ambient_luminance = self.cur_ambient;
    }

    fn update_smooth_atmosphere(&mut self, dt: f32) {
        let (target_amb, target_fog_rgb, target_fog_den, target_out, _) = self.atmosphere_targets();
        // Smooth eye-adaptation time constant (~0.9s) so walking across any zone seam
        // never causes a harsh single-frame brightness flash or fog pop.
        let alpha = (1.0 - (-dt.max(0.0) * 2.4).exp()).clamp(0.0, 1.0);
        self.cur_ambient += (target_amb - self.cur_ambient) * alpha;
        for c in 0..3 {
            self.cur_fog_rgb[c] += (target_fog_rgb[c] - self.cur_fog_rgb[c]) * alpha;
        }
        self.cur_fog_density += (target_fog_den - self.cur_fog_density) * alpha;
        self.cur_outdoor_factor += (target_out - self.cur_outdoor_factor) * alpha;
    }

    /// Rain intensity that actually falls on the player's region (none in the ash lands,
    /// snow instead of rain in the tundra).
    pub fn rain_here(&self) -> f32 {
        if self.world.open_world.is_none() || self.world.ow_at(self.player.pos.x, self.player.pos.z).is_none() {
            return 0.0;
        }
        let z = self.player.zone;
        if z.is_volcanic() || z.is_snowy() {
            0.0
        } else {
            self.weather.rain
        }
    }

    /// Weather clock, lightning & thunder, rain shelter, and the rain particles.
    fn step_weather(&mut self, dt: f32) {
        let in_ow = self.world.open_world.is_some() && self.world.ow_at(self.player.pos.x, self.player.pos.z).is_some();
        let pos = self.player.pos;
        let sheltered = in_ow && self.world.ceiling_height_above(pos).is_some_and(|c| c - pos.y < 12.0);
        let underground = in_ow
            && self.world.open_world.as_deref().and_then(|ow| ow.sample(pos.x, pos.z)).is_some_and(|s| pos.y < s.height - 6.0);
        let target_shelter = if sheltered || underground { 1.0 } else { 0.0 };
        self.rain_shelter += (target_shelter - self.rain_shelter) * (1.0 - (-dt * 3.0).exp());
        let exposed = in_ow && !underground && !self.player.zone.is_volcanic();
        for distance in self.weather.update(dt, self.time, exposed) {
            self.audio.play(SoundEvent::Thunder { distance }, None);
            if distance < 0.8 {
                self.camera.add_shake(0.10 * (1.0 - distance), 0.6);
            }
        }
        if !exposed {
            self.weather.flash = 0.0;
        }
        let rain = self.rain_here();
        if rain <= 0.02 || underground {
            return;
        }
        // Rain streaks around the camera; none under a roof.
        let Some(ow) = self.world.open_world.clone() else { return };
        let cam = self.camera.pos;
        let mut rng = rand::thread_rng();
        use rand::Rng;
        let n = (rain * 55.0 * (dt * 60.0).min(3.0)) as usize;
        let wind = Vec3::new(1.6, 0.0, 0.7) * (0.5 + self.weather.storm);
        for _ in 0..n {
            let a = rng.gen_range(0.0..std::f32::consts::TAU);
            let r = rng.gen_range(1.5f32..22.0).sqrt() * 22.0f32.sqrt() * 0.9;
            let (x, z) = (cam.x + a.cos() * r, cam.z + a.sin() * r);
            let Some(ground) = ow.sample(x, z).map(|s| s.height) else { continue };
            let ground = ground.max(ow.water_surface_at(x, z).map_or(f32::MIN, |w| w.0));
            if self.world.ceiling_height_above(Vec3::new(x, ground + 0.3, z)).is_some() {
                continue;
            }
            let top = cam.y + rng.gen_range(2.0..13.0);
            if top <= ground + 0.5 {
                continue;
            }
            let speed = rng.gen_range(17.0..22.0);
            let life = (top - ground) / speed;
            self.particles.spawn_rain_drop(Vec3::new(x, top, z), Vec3::new(wind.x, -speed, wind.z), life);
        }
        // Splashes on the ground, ripples on water.
        let splashes = (rain * 14.0 * (dt * 60.0).min(3.0)) as usize;
        for _ in 0..splashes {
            let a = rng.gen_range(0.0..std::f32::consts::TAU);
            let r = rng.gen_range(1.0f32..14.0);
            let (x, z) = (cam.x + a.cos() * r, cam.z + a.sin() * r);
            let Some(ground) = ow.sample(x, z).map(|s| s.height) else { continue };
            let water = ow.water_surface_at(x, z).map(|w| w.0).filter(|&w| w > ground);
            let y = water.unwrap_or(ground);
            if self.world.ceiling_height_above(Vec3::new(x, y + 0.3, z)).is_some() {
                continue;
            }
            self.particles.spawn_rain_splash(Vec3::new(x, y + 0.03, z));
        }
        self.rain_ripple_cd -= dt;
        if self.rain_ripple_cd <= 0.0 {
            self.rain_ripple_cd = 0.35 / rain.max(0.2);
            let a = rng.gen_range(0.0..std::f32::consts::TAU);
            let r = rng.gen_range(2.0f32..12.0);
            let (x, z) = (cam.x + a.cos() * r, cam.z + a.sin() * r);
            if let Some((w, _)) = ow.water_surface_at(x, z) {
                self.emit_water_ripple(Vec3::new(x, w, z), 0.25);
            }
        }
    }

    pub fn emit_water_ripple(&mut self, pos: Vec3, amp: f32) {
        let idx = self.water_ripple_cursor % MAX_WATER_RIPPLES;
        self.water_ripples[idx] = WaterRipple {
            pos_x: pos.x,
            pos_z: pos.z,
            start_time: self.time,
            amp: amp.clamp(0.1, 2.0),
        };
        self.water_ripple_cursor = self.water_ripple_cursor.wrapping_add(1);
        self.water_ripple_count = (self.water_ripple_count + 1).min(MAX_WATER_RIPPLES as u32);
    }

    pub fn push_event(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        self.event_log.push(s);
        if self.event_log.len() > 64 {
            self.event_log.remove(0);
        }
    }

    pub fn auto_save(&mut self) {
        self.player.sync_to_save(&mut self.save_data);
        self.save_data.discovered_tombs = self.discovered_tombs;
        self.save_data.last_tomb = self.last_tomb;
        self.save_data.unlocked_shortcuts = self.unlocked_shortcuts;
        self.save_data.defeated_bosses = self.defeated_bosses;
        self.save_data.destroyed_walls = self.destroyed_walls;
        self.save_data.defeated_invaders = self.defeated_invaders;
        self.save_data.opened_chests = self.opened_chests;
        self.save_data.quest_stages = self.quest_stages;
        self.save_data.unlocked_tavern_rooms = self.unlocked_tavern_rooms;
        self.save_data.npc_hits = self.npc_hits;
        self.save_data.npc_hostile = self.npc_hostile;
        self.save_data.npc_dead = self.npc_dead;
        self.save_data.collected_pickups = self.collected_pickups.clone();
        self.save_data.rt_mode = self.rt_config.mode;
        self.save_data.rt_quality = self.rt_config.quality;
        let _ = save_to_path(&self.save_path, &self.save_data);
        self.has_existing_save = true;
        self.auto_save_flash_timer = 1.25;
    }

    pub fn refresh_profiles(&mut self) {
        self.profile_summaries = list_profile_summaries(&profiles_dir());
    }

    pub fn begin_character_creation(&mut self, slot: usize) {
        self.refresh_profiles();
        self.create_slot = slot.min(MAX_PROFILES - 1);
        self.create_class_idx = 0;
        self.create_name = format!("AshKnight{}", self.create_slot + 1);
        self.app_state = AppState::CharacterCreation;
        self.creation_preview = None;
        self.ensure_creation_preview();
        if let Some((_, p)) = &self.creation_preview {
            // Start facing the camera (which looks back along -forward).
            self.inv_preview_yaw = p.yaw;
        }
    }

    /// Builds (or reuses) the exact starting character of the highlighted class.
    pub fn ensure_creation_preview(&mut self) {
        let idx = self.create_class_idx;
        if self.creation_preview.as_ref().map(|(i, _)| *i) != Some(idx) {
            let save = CharacterClass::from_index(idx).build_new_save(&self.create_name);
            self.creation_preview = Some((idx, Box::new(Player::from_save(&save))));
        }
    }

    /// Turntable + camera framing for the Character Creation preview (character on the left half).
    fn update_creation_preview(&mut self, dt: f32, input: &FrameInput) {
        self.ensure_creation_preview();
        let spin = input.camera_vec.x;
        if spin.abs() > 0.05 {
            self.inv_preview_yaw += spin * dt * 2.6;
        } else {
            self.inv_preview_yaw += dt * 0.35;
        }
        let Some((_, p)) = &self.creation_preview else {
            return;
        };
        // Shoot from the Torch Processional side so the Spike Tomb and the reflecting pool
        // form the backdrop instead of standing between the camera and the character.
        let cam_yaw = p.yaw + std::f32::consts::PI;
        let cam_fwd = Vec3::new(cam_yaw.sin(), 0.0, cam_yaw.cos());
        let screen_right = Vec3::new(-cam_yaw.cos(), 0.0, cam_yaw.sin());
        let focus = p.pos + Vec3::new(0.0, 1.0, 0.0) + screen_right * 1.55;
        self.camera.pos = focus - cam_fwd * 3.3 + Vec3::new(0.0, 0.35, 0.0);
        self.camera.target = focus;
    }

    pub fn start_profile_with_class(&mut self, slot: usize, class: CharacterClass, name: &str) {
        let rt_mode = self.rt_config.mode;
        let rt_quality = self.rt_config.quality;
        let mut save = class.build_new_save(name);
        save.rt_mode = rt_mode;
        save.rt_quality = rt_quality;
        self.active_profile_slot = slot.min(MAX_PROFILES - 1);
        self.save_path = profile_save_path(self.active_profile_slot);
        self.load_from_save_data(save);
        self.app_state = AppState::Playing;
        self.zone_banner = Some((self.player.zone.display_name().to_string(), 3.2));
        self.push_event(format!(
            "Created {} ({}) in Profile Slot {}",
            self.save_data.profile_name,
            class.spec().name,
            self.active_profile_slot + 1
        ));
        self.auto_save();
        self.refresh_profiles();
    }

    pub fn load_profile_slot(&mut self, slot: usize) {
        let s = slot.min(MAX_PROFILES - 1);
        let path = profile_save_path(s);
        let (save, status) = load_or_default_at_path(&path);
        if matches!(status, SaveLoadStatus::Loaded) {
            self.active_profile_slot = s;
            self.save_path = path;
            self.load_from_save_data(save);
            self.continue_game();
        } else {
            self.begin_character_creation(s);
        }
    }

    fn load_from_save_data(&mut self, save: SaveData) {
        self.save_data = save;
        self.player = Player::from_save(&self.save_data);
        self.discovered_tombs = self.save_data.discovered_tombs;
        self.last_tomb = self.save_data.last_tomb.min(TOMB_COUNT - 1);
        self.at_tomb_index = None;
        self.unlocked_shortcuts = self.save_data.unlocked_shortcuts;
        self.defeated_bosses = self.save_data.defeated_bosses;
        self.destroyed_walls = self.save_data.destroyed_walls;
        self.defeated_invaders = self.save_data.defeated_invaders;
        self.opened_chests = self.save_data.opened_chests;
        self.quest_stages = self.save_data.quest_stages;
        self.unlocked_tavern_rooms = self.save_data.unlocked_tavern_rooms;
        self.npc_hits = self.save_data.npc_hits;
        self.npc_hostile = self.save_data.npc_hostile;
        self.npc_dead = self.save_data.npc_dead;
        self.world.unlocked_tavern_rooms = self.unlocked_tavern_rooms;
        for i in 0..NPC_COUNT {
            self.world.npc_hidden[i] = self.npc_dead[i] || self.npc_hostile[i];
        }
        self.player.validate_loaded_position(
            &self.world,
            &self.unlocked_shortcuts,
            &self.defeated_bosses,
            &self.destroyed_walls,
            self.last_tomb,
        );
        // `--open-world`: a save made in the legacy map wakes up at the Pantheon of the Mirror.
        if crate::game::open_world::start_in_open_world()
            && self.world.open_world.is_some()
            && self.world.ow_at(self.player.pos.x, self.player.pos.z).is_none()
        {
            let (pos, zone) = Self::open_world_spawn(&self.world);
            self.player.pos = pos;
            self.player.zone = zone;
            self.player.last_safe_pos = pos;
            let t = crate::game::world_hiemal::PANTHEON_TOMB;
            self.discovered_tombs[t] = true;
            self.save_data.discovered_tombs[t] = true;
            self.last_tomb = t;
            self.save_data.last_tomb = t;
        }
        self.active_npc_idx = None;
        self.npc_cursor = 0;
        for (i, &opened) in self.opened_chests.iter().enumerate() {
            if i < self.world.chest_open_t.len() {
                self.world.chest_open_t[i] = if opened { 1.0 } else { 0.0 };
            }
        }
        self.world_drops.clear();
        self.pending_invader = None;
        self.trap_hit_cooldown = 0.0;
        self.trap_states = vec![TrapRuntimeState::default(); self.world.traps.len()];
        self.pulled_levers = vec![false; self.world.trap_levers.len()];
        self.collected_pickups = self.save_data.collected_pickups.clone();
        self.enemies = spawn_world_enemies(&self.defeated_bosses);
        for npc in &self.world.npcs {
            if self.npc_hostile[npc.id] && !self.npc_dead[npc.id] {
                self.enemies.push(Enemy::spawn_hostile_npc(npc));
            }
        }
        self.projectiles.clear();
        self.flashbangs.clear();
        self.fire_patches.clear();
        self.particles.clear_decals();
        self.active_boss_idx = None;
        self.locked_target_idx = None;
        self.snap_atmosphere_to_zone();
    }

    pub fn start_new_game(&mut self) {
        let rt_mode = self.rt_config.mode;
        let rt_quality = self.rt_config.quality;
        self.save_data = SaveData {
            rt_mode,
            rt_quality,
            ..SaveData::default()
        };
        self.player = Player::from_save(&self.save_data);
        self.discovered_tombs = self.save_data.discovered_tombs;
        self.last_tomb = 0;
        self.at_tomb_index = None;
        self.unlocked_shortcuts = [false; SHORTCUT_COUNT];
        self.lantern_lever_seen = [false; crate::game::world_manor::LANTERN_LEVER_COUNT];
        self.defeated_bosses = [false; BOSS_COUNT];
        self.destroyed_walls = [false; DESTROYABLE_WALL_COUNT];
        self.defeated_invaders = [false; INVADER_COUNT];
        self.opened_chests = [false; CHEST_COUNT];
        self.quest_stages = [0; NPC_COUNT];
        self.unlocked_tavern_rooms = [false; crate::game::save::TAVERN_ROOM_COUNT];
        self.npc_hits = [0; NPC_COUNT];
        self.npc_hostile = [false; NPC_COUNT];
        self.npc_dead = [false; NPC_COUNT];
        self.world.unlocked_tavern_rooms = self.unlocked_tavern_rooms;
        self.world.npc_hidden = [false; NPC_COUNT];
        self.world.reset_crumbling_floors();
        self.active_npc_idx = None;
        self.npc_cursor = 0;
        for t in &mut self.world.chest_open_t {
            *t = 0.0;
        }
        self.world_drops.clear();
        self.pending_invader = None;
        self.trap_hit_cooldown = 0.0;
        self.trap_states = vec![TrapRuntimeState::default(); self.world.traps.len()];
        self.pulled_levers = vec![false; self.world.trap_levers.len()];
        self.collected_pickups.clear();
        self.enemies = spawn_world_enemies(&self.defeated_bosses);
        self.projectiles.clear();
        self.flashbangs.clear();
        self.fire_patches.clear();
        self.particles.clear_decals();
        self.active_boss_idx = None;
        self.locked_target_idx = None;
        self.app_state = AppState::Playing;
        let mut awakened = "Awakened at Ashen Sanctuary";
        if crate::game::open_world::start_in_open_world() && self.world.open_world.is_some() {
            let (pos, zone) = Self::open_world_spawn(&self.world);
            self.player.pos = pos;
            self.player.zone = zone;
            self.player.last_safe_pos = pos;
            // The Pantheon tomb is the first rest point of the open world.
            let t = crate::game::world_hiemal::PANTHEON_TOMB;
            self.discovered_tombs[t] = true;
            self.save_data.discovered_tombs[t] = true;
            self.last_tomb = t;
            self.save_data.last_tomb = t;
            awakened = "Awakened in the Pantheon of the Mirror";
        }
        self.snap_atmosphere_to_zone();
        self.zone_banner = Some((self.player.zone.display_name().to_string(), 3.2));
        self.push_event(awakened);
        self.auto_save();
    }

    /// Open-world start: in front of the Pantheon of the Mirror's tomb.
    fn open_world_spawn(world: &World3D) -> (Vec3, ZoneId) {
        if let Some(t) = world.tombs.get(crate::game::world_hiemal::PANTHEON_TOMB) {
            return (t.stand_pos, t.zone);
        }
        let ow = world.open_world.as_deref().expect("open world");
        let pos = ow.spawn_point();
        let zone = ow
            .sample(pos.x, pos.z)
            .map_or(ZoneId::FrostpeakOverlook, |s| s.region.zone());
        (pos, zone)
    }

    pub fn continue_game(&mut self) {
        self.app_state = AppState::Playing;
        self.snap_atmosphere_to_zone();
        self.zone_banner = Some((self.player.zone.display_name().to_string(), 3.0));
        self.push_event(format!("Returned to {}", self.player.zone.display_name()));
    }

    /// Fixed-timestep simulation step (`dt` typically 1/240s in live mode or `dt_ms/1000` in headless).
    pub fn step_simulation(
        &mut self,
        dt: f32,
        input: &FrameInput,
        mut input_mgr: Option<&mut InputManager>,
    ) {
        self.ticks_simulated += 1;
        self.time += dt;
        // Gameplay raycasts (camera, melee, line of sight) need the player's surroundings
        // resident even if no frame was rendered since a teleport.
        self.streamer
            .ensure_resident_near(&mut self.rt_scene, self.player.pos, SYNC_RADIUS);
        self.update_smooth_atmosphere(dt);
        self.using_gamepad = input.using_gamepad;
        if input.gamepad_connected {
            self.gamepad_name = input.gamepad_name.clone();
        }
        if input.quit_requested {
            self.auto_save();
            self.quit_requested = true;
            return;
        }
        // F1 debug menu: while open it takes the input and the game stays paused.
        if self.handle_debug_menu(input) {
            return;
        }
        // World map (M): open only in the open world while playing; pauses the game.
        if self.app_state == AppState::Playing && self.world.open_world.is_some() && input.map_toggle {
            self.show_map = !self.show_map;
            self.audio.play(SoundEvent::MapPaper { open: self.show_map }, None);
            return;
        }
        if self.show_map {
            if self.app_state != AppState::Playing || input.menu_toggle {
                self.show_map = false;
                self.audio.play(SoundEvent::MapPaper { open: false }, None);
            }
            return;
        }

        // Decay screen flash, auto-save badge & banners
        if self.auto_save_flash_timer > 0.0 {
            self.auto_save_flash_timer = (self.auto_save_flash_timer - dt).max(0.0);
        }
        if self.app_state == AppState::Playing {
            self.save_data.playtime_sec += dt;
        }
        if self.screen_flash_strength > 0.0 {
            self.screen_flash_strength = (self.screen_flash_strength - dt * 2.1).max(0.0);
        }
        if let Some((_, ref mut t)) = self.zone_banner {
            *t -= dt;
            if *t <= 0.0 {
                self.zone_banner = None;
            }
        }
        if let Some((_, ref mut t)) = self.boss_banner {
            *t -= dt;
            if *t <= 0.0 {
                self.boss_banner = None;
            }
        }

        // Hitstop micro-freeze for meaty Souls-like impact
        if self.hitstop_timer > 0.0 {
            self.hitstop_timer = (self.hitstop_timer - dt).max(0.0);
            self.particles.update(dt * 0.25);
            return;
        }

        // Tick world shortcut animations, flashbang lighting decay & ambient ash particles
        self.world.tick_animations(dt, &self.unlocked_shortcuts);
        for fb in &mut self.flashbangs {
            fb.elapsed_sec += dt;
        }
        self.flashbangs.retain(|fb| fb.elapsed_sec < fb.duration_sec);
        self.particles.update(dt);
        self.step_weather(dt);
        if self.player.zone.is_snowy() {
            self.particles.spawn_snow_ambient(self.player.pos);
            // Snowstorm when a shower passes over the tundra.
            let extra = (self.weather.rain * 3.0) as usize;
            for _ in 0..extra {
                self.particles.spawn_snow_ambient(self.player.pos);
            }
        } else if self.player.zone.is_volcanic() {
            self.particles.spawn_volcano_ember(self.player.pos);
        } else {
            self.particles
                .spawn_ambient_ash(self.player.pos, self.player.zone.is_outdoor());
        }
        for tomb in &self.world.tombs {
            if tomb.zone == self.player.zone {
                self.particles
                    .spawn_ember(tomb.pos + Vec3::new(0.0, 0.8, 0.0), Rgb::BLOOD);
            }
        }
        // Rising town/tavern chimney smoke (visible from Frostpeak Summit!), hearth sparks & biome ambience
        if (self.time * 4.5).fract() < dt * 4.5 {
            for &ch_pos in &self.world.chimney_positions {
                if (ch_pos - self.player.pos).length_squared() <= 135.0 * 135.0 {
                    self.particles.spawn_chimney_smoke(ch_pos);
                }
            }
        }
        if (self.time * 6.0).fract() < dt * 6.0 {
            for &hp in &self.world.hearth_positions {
                if (hp - self.player.pos).length_squared() <= 32.0 * 32.0 {
                    self.particles.spawn_hearth_sparks(hp);
                }
            }
            if matches!(
                self.player.zone,
                ZoneId::WindsweptGraveyard | ZoneId::SunkenBasin | ZoneId::MirewatchHamlet | ZoneId::BlightedHollow
            ) {
                let (_, _, _, hcol) = self.player.zone.height_fog();
                self.particles.spawn_ground_fog_wisp(self.player.pos, 16.0, hcol);
            }
            if matches!(self.player.zone, ZoneId::WhisperingWoods | ZoneId::AshenvaleTown) {
                self.particles.spawn_firefly(self.player.pos, 16.0);
                self.particles.spawn_falling_leaf(self.player.pos, 14.0, Rgb::new(164, 118, 52));
            }
        }

        match self.app_state {
            AppState::Title => {
                self.camera.update_title_orbit(self.time);
                self.handle_title_input(input);
            }
            AppState::ProfileSelect => {
                self.camera.update_title_orbit(self.time);
                self.handle_profile_select_input(input);
            }
            AppState::CharacterCreation => {
                self.handle_character_creation_input(input);
                if self.app_state == AppState::CharacterCreation {
                    self.update_creation_preview(dt, input);
                }
            }
            AppState::SpikeTombAnim => {
                self.step_spike_tomb_ritual(dt);
            }
            AppState::SpikeTombMenu => {
                if let Some(tidx) = self.at_tomb_index {
                    let tomb = &self.world.tombs[tidx];
                    self.camera
                        .update_tomb_ritual(tomb.pos, tomb.yaw, 1.0, self.time);
                }
                self.handle_tomb_menu_input(input);
            }
            AppState::Inventory => {
                self.handle_inventory_input(dt, input);
            }
            AppState::NpcDialogue => {
                self.handle_npc_dialogue_input(input);
            }
            AppState::Dead => {
                if input.confirm || input.interact {
                    self.respawn_at_last_tomb();
                }
            }
            AppState::Victory => {
                if input.confirm || input.interact || input.cancel || input.menu_toggle {
                    self.app_state = AppState::Playing;
                    self.push_event("Continued exploring with Greatsword of the Pale Flame");
                }
            }
            AppState::Playing => {
                self.step_playing(dt, input, input_mgr.as_deref_mut());
            }
        }

        // Flush haptic rumbles if InputManager is attached (interactive mode)
        if let Some(mgr) = input_mgr {
            for r in self.pending_rumbles.drain(..) {
                mgr.trigger_rumble(r);
            }
        } else {
            self.pending_rumbles.clear();
        }
    }

    fn handle_title_input(&mut self, input: &FrameInput) {
        let max_items = 6usize; // New Journey (Create), Load Profile, Continue, RT Mode, RT Quality, Quit
        if input.nav_up {
            self.title_cursor = (self.title_cursor + max_items - 1) % max_items;
        }
        if input.nav_down {
            self.title_cursor = (self.title_cursor + 1) % max_items;
        }
        if input.nav_left || input.nav_right {
            if self.title_cursor == 3 {
                self.cycle_rt_mode(if input.nav_right { 1 } else { -1 });
            } else if self.title_cursor == 4 {
                self.cycle_rt_quality(if input.nav_right { 1 } else { -1 });
            }
        }
        if input.confirm {
            match self.title_cursor {
                0 => {
                    self.refresh_profiles();
                    let next_free = self
                        .profile_summaries
                        .iter()
                        .position(|p| !p.exists)
                        .unwrap_or(0);
                    self.begin_character_creation(next_free);
                }
                1 => {
                    self.refresh_profiles();
                    self.profile_cursor = 0;
                    self.app_state = AppState::ProfileSelect;
                }
                2 => {
                    if self.has_existing_save {
                        self.continue_game();
                    } else {
                        self.begin_character_creation(0);
                    }
                }
                3 => self.cycle_rt_mode(1),
                4 => self.cycle_rt_quality(1),
                5 => self.quit_requested = true,
                _ => {}
            }
        }
    }

    fn handle_profile_select_input(&mut self, input: &FrameInput) {
        if input.nav_up {
            self.profile_cursor = (self.profile_cursor + MAX_PROFILES - 1) % MAX_PROFILES;
        }
        if input.nav_down {
            self.profile_cursor = (self.profile_cursor + 1) % MAX_PROFILES;
        }
        if input.confirm {
            self.load_profile_slot(self.profile_cursor);
        } else if input.use_item || input.backspace_pressed {
            // Delete selected profile slot cleanly
            if let Some(p) = self.profile_summaries.get(self.profile_cursor) {
                if p.exists {
                    let _ = delete_profile_at(&p.path);
                    self.refresh_profiles();
                }
            }
        } else if input.cancel {
            self.app_state = AppState::Title;
        }
    }

    fn handle_character_creation_input(&mut self, input: &FrameInput) {
        let cc = CharacterClass::ALL.len();
        if input.nav_left || input.nav_up {
            self.create_class_idx = (self.create_class_idx + cc - 1) % cc;
        }
        if input.nav_right || input.nav_down {
            self.create_class_idx = (self.create_class_idx + 1) % cc;
        }
        for &ch in &input.typed_chars {
            if self.create_name.len() < 16 {
                self.create_name.push(ch);
            }
        }
        if input.backspace_pressed {
            self.create_name.pop();
        }
        if input.confirm {
            let class = CharacterClass::from_index(self.create_class_idx);
            let slot = self.create_slot;
            let name = self.create_name.clone();
            self.start_profile_with_class(slot, class, &name);
        } else if input.cancel {
            self.app_state = AppState::Title;
        }
    }

    pub fn cycle_rt_mode(&mut self, dir: i32) {
        let modes = [RtMode::Off, RtMode::Hybrid, RtMode::Full];
        let idx = modes.iter().position(|&m| m == self.rt_config.mode).unwrap_or(1);
        let next = (idx as i32 + dir).rem_euclid(3) as usize;
        self.rt_config.mode = modes[next];
        self.save_data.rt_mode = self.rt_config.mode;
    }

    pub fn cycle_rt_quality(&mut self, dir: i32) {
        let quals = [RtQuality::Low, RtQuality::Medium, RtQuality::High];
        let idx = quals
            .iter()
            .position(|&q| q == self.rt_config.quality)
            .unwrap_or(1);
        let next = (idx as i32 + dir).rem_euclid(3) as usize;
        self.rt_config.quality = quals[next];
        self.save_data.rt_quality = self.rt_config.quality;
    }

    pub fn cycle_ascii_style(&mut self, dir: i32) {
        use crate::engine::raytracer::AsciiStyle;
        let styles = AsciiStyle::ALL;
        let idx = styles
            .iter()
            .position(|&s| s == self.rt_config.ascii_style)
            .unwrap_or(0);
        let next = (idx as i32 + dir).rem_euclid(styles.len() as i32) as usize;
        self.rt_config.ascii_style = styles[next];
        self.save_data.ascii_style = self.rt_config.ascii_style;
        self.last_interaction_message = format!("ASCII Style: {}", self.rt_config.ascii_style.label());
    }

    /// Steps the 3D render resolution (scene cell size). `+`/`-` hotkeys stop at the ends.
    pub fn cycle_resolution_level(&mut self, dir: i32) {
        self.step_resolution_level(dir, false);
    }

    /// `wrap`: the settings menu wraps around (like every other option) so Enter alone can
    /// reach every preset and R steps back.
    fn step_resolution_level(&mut self, dir: i32, wrap: bool) {
        let n = crate::engine::raytracer::RESOLUTION_PRESETS.len() as i32;
        let cur = self.save_data.resolution_level as i32 + dir;
        let next = if wrap { cur.rem_euclid(n) } else { cur.clamp(0, n - 1) } as u8;
        self.save_data.resolution_level = next;
        let (cw, ch) = crate::engine::raytracer::resolution_cell_px(next);
        let lbl = crate::engine::raytracer::resolution_label(next);
        self.last_interaction_message = format!("Resolution: {} ({}x{} px/cell)", lbl, cw, ch);
        self.audio.play(SoundEvent::UiClick, None);
    }

    /// Steps the HUD / menu text size (UI scale), independent of the 3D render resolution.
    pub fn cycle_ui_scale(&mut self, dir: i32, wrap: bool) {
        let n = crate::engine::raytracer::UI_SCALE_PRESETS.len() as i32;
        let cur = self.save_data.ui_scale_level as i32 + dir;
        let next = if wrap { cur.rem_euclid(n) } else { cur.clamp(0, n - 1) } as u8;
        self.save_data.ui_scale_level = next;
        let (cw, ch) = crate::engine::raytracer::ui_scale_cell_px(next);
        let lbl = crate::engine::raytracer::ui_scale_label(next);
        self.last_interaction_message = format!("UI Scale: {} ({}x{} px/char)", lbl, cw, ch);
        self.audio.play(SoundEvent::UiClick, None);
    }

    /// Saves and returns to the title screen; "Continue" resumes this character.
    pub fn return_to_title(&mut self) {
        self.auto_save();
        self.has_existing_save = true;
        self.locked_target_idx = None;
        self.title_cursor = 2; // Continue
        self.app_state = AppState::Title;
        self.audio.play(SoundEvent::UiClick, None);
    }

    pub fn cycle_audio_volume(&mut self, dir: i32) {
        const STEPS: [f32; 5] = [0.0, 0.25, 0.50, 0.75, 1.0];
        let cur = STEPS
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (*a - self.audio.master_volume)
                    .abs()
                    .partial_cmp(&(*b - self.audio.master_volume).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
            .unwrap_or(3);
        let next = (cur as i32 + dir).rem_euclid(STEPS.len() as i32) as usize;
        let v = STEPS[next];
        self.audio.set_master_volume(v);
        self.audio.set_muted(v <= 0.001);
        self.save_data.audio_volume = v;
        if v > 0.001 {
            self.audio.play(SoundEvent::UiConfirm, None);
            self.last_interaction_message = format!("Master Audio Volume: {}%", (v * 100.0).round() as u32);
        } else {
            self.last_interaction_message = "Master Audio Volume: MUTED".to_string();
        }
    }

    pub fn begin_spike_tomb_ritual(&mut self, tomb_idx: usize) {
        let idx = tomb_idx.min(TOMB_COUNT - 1);
        self.at_tomb_index = Some(idx);
        self.discovered_tombs[idx] = true;
        self.last_tomb = idx;
        self.tomb_anim_elapsed = 0.0;
        self.tomb_lid_slammed = false;
        self.tomb_menu_cursor = 0;
        self.tomb_sub_cursor = 0;
        self.world.tomb_lid_close[idx] = 0.0;
        self.player.pos = self.world.tombs[idx].pos;
        self.player.zone = self.world.tombs[idx].zone;
        self.player.action = PlayerAction::Idle;
        self.locked_target_idx = None;
        self.app_state = AppState::SpikeTombAnim;
        self.last_interaction_message = format!("Entered {}", self.world.tombs[idx].name);
    }

    fn step_spike_tomb_ritual(&mut self, dt: f32) {
        let Some(tidx) = self.at_tomb_index else {
            self.app_state = AppState::Playing;
            return;
        };
        self.tomb_anim_elapsed += dt;
        let t = self.tomb_anim_elapsed;

        // 0.0..0.32s lid begins creaking; 0.32..0.52s spiked lid slams violently shut!
        let close_t = if t < 0.32 {
            (t / 0.32) * 0.22
        } else {
            let slam = ((t - 0.32) / 0.20).clamp(0.0, 1.0);
            0.22 + slam * slam * 0.78
        };
        self.world.tomb_lid_close[tidx] = close_t;

        if close_t >= 0.99 && !self.tomb_lid_slammed {
            self.complete_spike_tomb_slam(tidx);
        }

        let tomb = &self.world.tombs[tidx];
        self.camera
            .update_tomb_ritual(tomb.pos, tomb.yaw, (t / 1.05).clamp(0.0, 1.0), self.time);

        if t >= 1.05 {
            self.app_state = AppState::SpikeTombMenu;
        }
    }

    pub fn complete_spike_tomb_slam(&mut self, tidx: usize) {
        if self.tomb_lid_slammed {
            return;
        }
        self.tomb_lid_slammed = true;
        self.world.tomb_lid_close[tidx] = 1.0;
        let tomb_pos = self.world.tombs[tidx].pos;

        // Visceral crimson impact: spikes seal the tomb, restoring life & refilling flasks
        self.screen_flash_tint = Rgb::BLOOD;
        self.screen_flash_strength = 0.80;
        self.camera.add_shake(0.45, 0.42);
        self.pending_rumbles.push(RumbleKind::SpikeTombSlam);
        self.particles
            .spawn_blood_burst(tomb_pos + Vec3::new(0.0, 0.85, 0.0), tomb_pos.y, 34, true);

        self.player.rest_at_tomb();
        self.world.reset_crumbling_floors();
        self.particles.clear_decals();
        self.clear_encounters();
        for e in &mut self.enemies {
            e.respawn_standard();
        }
        self.auto_save();
        self.push_event(format!("Iron Spike Tomb #{} ritual completed", tidx + 1));
    }

    fn handle_tomb_menu_input(&mut self, input: &FrameInput) {
        const MENU_ROWS: usize = 7;
        if input.nav_up {
            self.tomb_menu_cursor = (self.tomb_menu_cursor + MENU_ROWS - 1) % MENU_ROWS;
            self.tomb_sub_cursor = 0;
        }
        if input.nav_down {
            self.tomb_menu_cursor = (self.tomb_menu_cursor + 1) % MENU_ROWS;
            self.tomb_sub_cursor = 0;
        }

        match self.tomb_menu_cursor {
            0 => {
                // Detailed 8-Stat Souls-like Ascension: VIG, MND, END, STR, DEX, INT, FTH, LCK
                if input.nav_left {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 7) % 8;
                }
                if input.nav_right {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 1) % 8;
                }
                if input.confirm {
                    let stat = Player::STAT_NAMES[self.tomb_sub_cursor % 8];
                    match self.player.ascend_stat(stat) {
                        Ok(msg) => {
                            self.audio.play(SoundEvent::LevelUp, None);
                            self.last_interaction_message = msg.clone();
                            self.push_event(msg);
                            self.auto_save();
                        }
                        Err(e) => self.last_interaction_message = e.to_string(),
                    }
                }
            }
            1 => {
                // Temper Weapon (+0..+10 across 4 material tiers!)
                let count = self.player.unlocked_weapons.len().max(1);
                if input.nav_left {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + count - 1) % count;
                }
                if input.nav_right {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 1) % count;
                }
                if input.confirm {
                    let wid = self.player.unlocked_weapons[self.tomb_sub_cursor % count];
                    match self.player.temper_weapon(wid) {
                        Ok(lvl) => {
                            let msg = format!("Tempered {} to +{}", wid.stats().name, lvl);
                            self.last_interaction_message = msg.clone();
                            self.push_event(msg);
                            self.auto_save();
                        }
                        Err(err) => {
                            self.last_interaction_message = match err {
                                crate::game::weapons::TemperError::MaxLevelReached => {
                                    format!("{} is fully reinforced (+{})", wid.stats().name, wid.max_temper())
                                }
                                crate::game::weapons::TemperError::InsufficientShards => {
                                    "Insufficient smithing materials".to_string()
                                }
                                crate::game::weapons::TemperError::InsufficientAsh => {
                                    "Insufficient Ash to Temper".to_string()
                                }
                            };
                        }
                    }
                }
            }
            2 => {
                // Infuse Active Weapon (Standard / Heavy / Keen / Pale / Flame / Blood)
                let infs = crate::game::weapons::WeaponInfusion::ALL;
                if input.nav_left {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + infs.len() - 1) % infs.len();
                }
                if input.nav_right {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 1) % infs.len();
                }
                if input.confirm {
                    let wid = self.player.active_weapon();
                    let inf = infs[self.tomb_sub_cursor % infs.len()];
                    match self.player.infuse_weapon(wid, inf) {
                        Ok(()) => {
                            let msg = format!("Infused {} with {}", wid.stats().name, inf.label());
                            self.last_interaction_message = msg.clone();
                            self.push_event(msg);
                            self.auto_save();
                        }
                        Err(e) => self.last_interaction_message = e.to_string(),
                    }
                }
            }
            3 => {
                // Temper Shield (+0..+10!)
                let scount = self.player.unlocked_shields.len().max(1);
                if input.nav_left {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + scount - 1) % scount;
                }
                if input.nav_right {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 1) % scount;
                }
                if input.confirm && !self.player.unlocked_shields.is_empty() {
                    let sid = self.player.unlocked_shields[self.tomb_sub_cursor % scount];
                    match self.player.temper_shield(sid) {
                        Ok(lvl) => {
                            let msg = format!("Tempered {} to +{}", sid.stats().name, lvl);
                            self.last_interaction_message = msg.clone();
                            self.push_event(msg);
                            self.auto_save();
                        }
                        Err(err) => {
                            self.last_interaction_message = match err {
                                crate::game::weapons::TemperError::MaxLevelReached => {
                                    "Shield already at maximum +10".to_string()
                                }
                                crate::game::weapons::TemperError::InsufficientShards => {
                                    "Insufficient smithing materials".to_string()
                                }
                                crate::game::weapons::TemperError::InsufficientAsh => {
                                    "Insufficient Ash".to_string()
                                }
                            };
                        }
                    }
                }
            }
            4 => {
                // Attune Magic Spells up to Mind slot limit
                let sp_count = self.player.unlocked_spells.len().max(1);
                if input.nav_left {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + sp_count - 1) % sp_count;
                }
                if input.nav_right {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 1) % sp_count;
                }
                if input.confirm && !self.player.unlocked_spells.is_empty() {
                    let sp = self.player.unlocked_spells[self.tomb_sub_cursor % sp_count];
                    match self.player.toggle_attune_spell(sp) {
                        Ok(added) => {
                            self.last_interaction_message = if added {
                                format!("Attuned {}", sp.stats().name)
                            } else {
                                format!("Unattuned {}", sp.stats().name)
                            };
                            self.auto_save();
                        }
                        Err(e) => self.last_interaction_message = e.to_string(),
                    }
                }
            }
            5 => {
                // Tomb Warp across all discovered Iron Spike Tombs
                let tc = self.world.tombs.len().max(1);
                if input.nav_left {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + tc - 1) % tc;
                } else if input.nav_right {
                    self.tomb_sub_cursor = (self.tomb_sub_cursor + 1) % tc;
                }
                if input.confirm {
                    self.try_tomb_warp(self.tomb_sub_cursor % tc);
                }
            }
            6 => {
                // Emerge from Spike Tomb
                if input.confirm {
                    self.emerge_from_tomb();
                }
            }
            _ => {}
        }

        if input.cancel {
            self.emerge_from_tomb();
        }
    }

    pub fn try_tomb_warp(&mut self, target_tomb: usize) -> TombWarpResult {
        if self.app_state != AppState::SpikeTombMenu || self.at_tomb_index.is_none() {
            self.tomb_warp_result = TombWarpResult::RejectedNotAtTomb;
            self.last_interaction_message = "Must be inside an Iron Spike Tomb to warp".to_string();
            return self.tomb_warp_result;
        }
        if target_tomb >= self.world.tombs.len() {
            self.tomb_warp_result = TombWarpResult::RejectedUndiscovered;
            self.last_interaction_message = "Invalid Iron Spike Tomb destination".to_string();
            return self.tomb_warp_result;
        }
        if Some(target_tomb) == self.at_tomb_index {
            self.tomb_warp_result = TombWarpResult::RejectedSameTomb;
            self.last_interaction_message = "Already at selected Iron Spike Tomb".to_string();
            return self.tomb_warp_result;
        }
        if !self.discovered_tombs[target_tomb] {
            self.tomb_warp_result = TombWarpResult::RejectedUndiscovered;
            self.last_interaction_message = "Target Iron Spike Tomb not discovered".to_string();
            return self.tomb_warp_result;
        }

        if let Some(old) = self.at_tomb_index {
            self.world.tomb_lid_close[old] = 0.0;
        }
        self.at_tomb_index = Some(target_tomb);
        self.last_tomb = target_tomb;
        self.world.tomb_lid_close[target_tomb] = 1.0;
        let (dest_pos, dest_zone) = (self.world.tombs[target_tomb].pos, self.world.tombs[target_tomb].zone);
        self.player.pos = dest_pos;
        self.player.zone = dest_zone;
        self.snap_atmosphere_to_zone();
        self.tomb_warp_result = TombWarpResult::Warped;
        self.last_interaction_message = format!("Warped to {}", dest_zone.code_name());
        self.push_event(format!("Tomb Warp -> {}", dest_zone.code_name()));
        self.auto_save();
        self.tomb_warp_result
    }

    pub fn emerge_from_tomb(&mut self) {
        let tidx = self.at_tomb_index.unwrap_or(self.last_tomb).min(TOMB_COUNT - 1);
        self.world.tomb_lid_close[tidx] = 0.0;
        let tomb = &self.world.tombs[tidx];
        self.player.pos = tomb.stand_pos;
        self.player.zone = tomb.zone;
        self.at_tomb_index = None;
        self.app_state = AppState::Playing;
        self.auto_save();
    }

    pub const INV_TABS: [&'static str; 12] = [
        "R-HAND", "L-HAND", "HEAD", "TORSO", "GLOVES", "LEGS", "BOOTS", "CAPES", "SPELLS",
        "ITEMS", "STATUS", "SETTINGS",
    ];

    /// Builds the unified Left-Hand equipment list (Shields + Catalysts + Weapons + Bare Fist).
    pub fn left_hand_inventory_options(&self) -> Vec<crate::game::shields::HandEquipment> {
        use crate::game::shields::HandEquipment;
        let mut out = Vec::new();
        for &s in &self.player.unlocked_shields {
            out.push(HandEquipment::Shield(s));
        }
        for &c in &self.player.unlocked_catalysts {
            out.push(HandEquipment::Catalyst(c));
        }
        for &w in &self.player.unlocked_weapons {
            out.push(HandEquipment::Weapon(w));
        }
        out.push(HandEquipment::Empty);
        out
    }

    fn handle_inventory_input(&mut self, dt: f32, input: &FrameInput) {
        use crate::game::armors::{ArmorSlot, CapeId};

        // Preview controls: V flips 180 deg, T toggles turntable auto-spin, Gamepad Right Stick spins smoothly.
        // Note: A/D and Left/Right are strictly reserved for switching tabs so they never conflict!
        if input.toggle_camera {
            self.inv_preview_yaw += std::f32::consts::PI;
        }
        if input.trick_transform {
            self.inv_auto_spin = !self.inv_auto_spin;
        }
        if input.using_gamepad && input.camera_vec.x.abs() > 0.05 {
            self.inv_preview_yaw += input.camera_vec.x * dt * 2.6;
        } else if self.inv_auto_spin {
            self.inv_preview_yaw += dt * 0.22; // gentle live showcase turntable
        }

        // Frame the player cleanly on the LEFT half of the 3D ray-traced viewport!
        let cam_yaw = self.player.yaw;
        let cam_fwd = Vec3::new(cam_yaw.sin(), 0.0, cam_yaw.cos());
        // Screen-right when looking along `cam_fwd` (+X maps to screen-left in this renderer):
        // aiming right of the character puts it on the open LEFT half, clear of the panel.
        let screen_right = Vec3::new(-cam_yaw.cos(), 0.0, cam_yaw.sin());
        let focus = self.player.pos + Vec3::new(0.0, 1.02, 0.0) + screen_right * 1.45;
        self.camera.pos = focus - cam_fwd * 2.85 + Vec3::new(0.0, 0.28, 0.0);
        self.camera.target = focus;

        // Emit live animated cape particles in the 3D character preview!
        let back_dir = Vec3::new(-self.inv_preview_yaw.sin(), 0.0, -self.inv_preview_yaw.cos());
        let cape_origin = self.player.pos + Vec3::new(0.0, 0.95, 0.0) + back_dir * 0.35;
        let cape_tick = ((self.time * 12.0) as u32) != (((self.time - dt).max(0.0) * 12.0) as u32);
        if cape_tick {
            match self.player.armor_loadout.cape {
                CapeId::ScorchedFire => self.particles.spawn_cape_fire(cape_origin, false),
                CapeId::MoltenMagma => self.particles.spawn_cape_fire(cape_origin, true),
                CapeId::TidalWater => self.particles.spawn_water_splash(cape_origin, 0.45),
                CapeId::RadiantLight => self.particles.spawn_ember(cape_origin, Rgb::FLASH_WHITE),
                CapeId::OblivionVoid => self.particles.spawn_void_motes(cape_origin),
                CapeId::SpectralShroud => self.particles.spawn_ember(cape_origin, Rgb::new(150, 225, 255)),
                CapeId::Stormcloud if (self.time * 3.7).sin() > 0.82 => {
                    self.particles.spawn_sparks(cape_origin, Rgb::new(170, 215, 255), 3)
                }
                CapeId::Bloodmoon => self.particles.spawn_ember(cape_origin, Rgb::new(255, 50, 60)),
                _ => {}
            }
        }

        // Switch tabs consistently across ALL tabs (including SETTINGS) with A/D, Left/Right, 1/2, or Tab!
        let tab_count = Self::INV_TABS.len();
        let prev_tab = self.inv_tab;
        if input.swap_primary || input.nav_left {
            self.inv_tab = (self.inv_tab + tab_count - 1) % tab_count;
            self.inv_cursor = 0;
        } else if input.swap_secondary || input.nav_right || input.lock_on {
            self.inv_tab = (self.inv_tab + 1) % tab_count;
            self.inv_cursor = 0;
        }
        // Automatically face the character's back toward the camera when entering CAPES tab!
        if prev_tab != self.inv_tab && self.inv_tab == 7 {
            self.inv_preview_yaw = cam_yaw;
        } else if prev_tab != self.inv_tab && prev_tab == 7 {
            self.inv_preview_yaw = cam_yaw + std::f32::consts::PI;
        }

        let lh_opts = self.left_hand_inventory_options();
        let row_count = match self.inv_tab {
            0 => self.player.unlocked_weapons.len() + 1, // +1 for Bare Fists (Unarmed)
            1 => lh_opts.len().max(1),
            2..=6 => self.player.unlocked_armors.len().max(1),
            7 => self.player.unlocked_capes.len().max(1),
            8 => self.player.unlocked_spells.len().max(1),
            9 => self.player.item_belt.slots.len().max(1),
            10 => 1, // Status sheet (read-only)
            11 => SETTINGS_ROWS,
            _ => 1,
        };
        if self.inv_cursor >= row_count {
            self.inv_cursor = 0;
        }
        if input.nav_up {
            self.inv_cursor = (self.inv_cursor + row_count - 1) % row_count;
        }
        if input.nav_down {
            self.inv_cursor = (self.inv_cursor + 1) % row_count;
        }

        match self.inv_tab {
            0 => {
                // Right-Hand Weapons + Bare Fists (Unarmed) at the last row (Enter = Primary, R/Use = Secondary)
                if self.inv_cursor == self.player.unlocked_weapons.len() {
                    if input.confirm {
                        self.player.right_hand_unarmed = true;
                        self.player.two_handing = false;
                        self.player.weapon_transformed = false;
                        self.player.is_aiming_ranged = false;
                        self.player.aim_dir = None;
                        self.last_interaction_message = "Right Hand: Bare Fists (Unarmed)".to_string();
                    }
                } else if let Some(&wid) = self.player.unlocked_weapons.get(self.inv_cursor) {
                    if input.confirm {
                        self.player.primary_weapon = wid;
                        self.player.active_slot = 0;
                        self.player.right_hand_unarmed = false;
                        self.player.weapon_transformed = false;
                        self.last_interaction_message = format!("Right Hand: {}", wid.stats().name);
                    } else if input.use_item {
                        self.player.secondary_weapon = Some(wid);
                        self.last_interaction_message = format!("Right Alt: {}", wid.stats().name);
                    }
                }
            }
            1 => {
                // Symmetrical Left-Hand (Shields, Catalysts, Weapons, or Bare Fist)
                if let Some(&eq) = lh_opts.get(self.inv_cursor) {
                    if input.confirm {
                        self.player.equip_left_hand(eq);
                        self.last_interaction_message = format!("Left Hand: {}", eq.label());
                    } else if input.use_item {
                        self.player.left_hand_alt = eq;
                        self.last_interaction_message = format!("Left Alt: {}", eq.label());
                    }
                }
            }
            2..=6 => {
                // Mix-and-Match Armor Piece Slots: Head / Torso / Gloves / Legs / Boots!
                let slot = ArmorSlot::ALL[self.inv_tab - 2];
                if !self.player.unlocked_armors.is_empty() {
                    let aid = self.player.unlocked_armors[self.inv_cursor % self.player.unlocked_armors.len()];
                    if input.confirm {
                        self.player.equip_armor_piece(slot, aid);
                        self.last_interaction_message = format!(
                            "{}: {} [{} ROLL]",
                            slot.label(),
                            aid.stats().name,
                            self.player.roll_tier().label()
                        );
                    } else if input.use_item {
                        // Equip entire matching set at once with R!
                        self.player.equip_armor(aid);
                        self.last_interaction_message = format!(
                            "Full Set: {} [{} ROLL]",
                            aid.stats().name,
                            self.player.roll_tier().label()
                        );
                    }
                }
            }
            7 => {
                // Cosmetic Capes (Basic up to Animated & Light-Emitting Legendary Capes!)
                if !self.player.unlocked_capes.is_empty() {
                    let cid = self.player.unlocked_capes[self.inv_cursor % self.player.unlocked_capes.len()];
                    if input.confirm {
                        self.player.equip_cape(cid);
                        self.last_interaction_message = format!("Cape: {} (Cosmetic)", cid.stats().name);
                    }
                }
            }
            8 => {
                // Spells Attunement
                if !self.player.unlocked_spells.is_empty() {
                    let sid = self.player.unlocked_spells[self.inv_cursor % self.player.unlocked_spells.len()];
                    if input.confirm {
                        match self.player.toggle_attune_spell(sid) {
                            Ok(att) => {
                                self.last_interaction_message = if att {
                                    format!("Attuned {}", sid.stats().name)
                                } else {
                                    format!("Removed {}", sid.stats().name)
                                };
                            }
                            Err(e) => self.last_interaction_message = e.to_string(),
                        }
                    }
                }
            }
            9 => {
                // Quick-Item Belt selection
                if self.inv_cursor < self.player.item_belt.slots.len() && input.confirm {
                    self.player.item_belt.active_slot = self.inv_cursor;
                    let item = self.player.item_belt.slots[self.inv_cursor];
                    self.last_interaction_message = format!("Active Belt Item: {}", item.id.name());
                }
            }
            10 => {
                // Character Status Sheet (read-only)
            }
            11 => {
                // Settings: Enter/Space/E cycles forward, R cycles backward (A/D & Left/Right ALWAYS switch tabs!)
                let dir: i32 = if input.confirm {
                    1
                } else if input.use_item {
                    -1
                } else {
                    0
                };
                if dir != 0 {
                    match self.inv_cursor {
                        0 => self.cycle_rt_mode(dir),
                        1 => self.cycle_rt_quality(dir),
                        2 => self.cycle_ascii_style(dir),
                        3 => self.step_resolution_level(dir, true),
                        4 => self.cycle_ui_scale(dir, true),
                        5 => {
                            self.camera.mode = self.camera.mode.toggle();
                            self.last_interaction_message = format!("Camera: {}", self.camera.mode.as_str());
                        }
                        6 => {
                            self.inv_auto_spin = !self.inv_auto_spin;
                            self.last_interaction_message = format!(
                                "Preview Turntable: {}",
                                if self.inv_auto_spin { "Auto-Spin ON" } else { "Static" }
                            );
                        }
                        7 => self.cycle_audio_volume(dir),
                        8 => self.cycle_render_distance(dir),
                        9 if input.confirm => {
                            self.return_to_title();
                            return;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }

        if input.cancel || input.menu_toggle {
            self.app_state = AppState::Playing;
            self.auto_save();
        }
    }

    fn handle_npc_dialogue_input(&mut self, input: &FrameInput) {
        let Some(nid) = self.active_npc_idx else {
            self.app_state = AppState::Playing;
            return;
        };
        let offer_count = self.world.npcs.get(nid).map_or(0, |n| n.offers.len());
        let total_rows = offer_count + 2; // Row 0 = Quest Advance/Claim, 1..=offer_count = Shop, Last = Leave
        if self.npc_cursor >= total_rows {
            self.npc_cursor = 0;
        }
        if input.nav_up {
            self.npc_cursor = (self.npc_cursor + total_rows - 1) % total_rows;
        }
        if input.nav_down {
            self.npc_cursor = (self.npc_cursor + 1) % total_rows;
        }
        if input.confirm {
            if self.npc_cursor == 0 {
                self.advance_npc_quest(nid);
            } else if self.npc_cursor <= offer_count {
                let offer = self.world.npcs[nid].offers[self.npc_cursor - 1];
                if self.player.ash < offer.cost_ash {
                    self.last_interaction_message = format!("Need {} Ash to buy {}", offer.cost_ash, offer.label);
                } else {
                    self.player.ash -= offer.cost_ash;
                    let desc = self.grant_loot_reward(offer.reward);
                    let msg = format!("Purchased {} (-{} Ash)", desc, offer.cost_ash);
                    self.last_interaction_message = msg.clone();
                    self.push_event(msg);
                    self.auto_save();
                }
            } else {
                self.app_state = AppState::Playing;
                self.active_npc_idx = None;
                self.auto_save();
            }
        }
        if input.cancel || input.menu_toggle {
            self.app_state = AppState::Playing;
            self.active_npc_idx = None;
            self.auto_save();
        }
    }

    /// Evaluates & advances one of the 5 NPC multi-stage quests, awarding milestone items + auto-saving!
    pub fn advance_npc_quest(&mut self, nid: usize) {
        use crate::game::armors::CapeId;
        use crate::game::magic::SpellId;
        use crate::game::shields::{CatalystId, ShieldId};
        use crate::game::weapons::WeaponId;

        if nid >= NPC_COUNT {
            return;
        }
        let stage = self.quest_stages[nid];
        if nid >= crate::game::world_quests::FIRST_EXTRA_NPC {
            self.advance_extra_quest(nid, stage);
            return;
        }
        let bosses_killed = self.defeated_bosses.iter().filter(|&&b| b).count();
        let invaders_killed = self.defeated_invaders.iter().filter(|&&b| b).count();
        let max_temper = self.player.temper_levels.iter().copied().max().unwrap_or(0);

        let reward_msg: Option<&str> = match (nid, stage) {
            // 0: Veyra - Echoes of the Four Crowns
            (0, 0) => {
                self.quest_stages[0] = 1;
                self.grant_loot_reward(LootReward::AshBundle(350));
                Some("Quest Accepted: Echoes of the Four Crowns (+350 Ash)")
            }
            (0, 1) if bosses_killed >= 2 => {
                self.quest_stages[0] = 2;
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 3));
                self.grant_loot_reward(LootReward::AshBundle(1500));
                Some("Quest Stage II: +3 Large Iron Shards & 1500 Ash!")
            }
            (0, 1 | 2) if bosses_killed >= 4 => {
                self.quest_stages[0] = 3;
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1));
                self.grant_loot_reward(LootReward::AshBundle(4000));
                Some("Quest Completed! Received Pale Ash Slab & 4000 Ash!")
            }
            // 1: Doran - Temper of the Kiln
            (1, 0) => {
                self.quest_stages[1] = 1;
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::IronShard, 2));
                Some("Quest Accepted: Temper of the Kiln (+2 Iron Shards)")
            }
            (1, 1) if max_temper >= 3 || self.defeated_bosses[1] => {
                self.quest_stages[1] = 2;
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::LargeIronShard, 3));
                self.grant_loot_reward(LootReward::Weapon(WeaponId::AshCleaver));
                Some("Quest Stage II: Received Ash Cleaver & 3 Large Shards!")
            }
            (1, 2) if self.defeated_bosses[1] => {
                self.quest_stages[1] = 3;
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::BlackIronChunk, 2));
                self.grant_loot_reward(LootReward::Shield(ShieldId::TowerGreatshield));
                Some("Quest Completed! Received Tower Greatshield & 2 Iron Chunks!")
            }
            // 2: Selen - Starlight Beneath the Flood
            (2, 0) => {
                self.quest_stages[2] = 1;
                self.grant_loot_reward(LootReward::Spell(SpellId::PaleSoulBolt));
                Some("Quest Accepted: Received Spell Pale Soul Bolt!")
            }
            (2, 1) if self.defeated_bosses[0] => {
                self.quest_stages[2] = 2;
                self.grant_loot_reward(LootReward::Catalyst(CatalystId::PaleGlintStaff));
                self.grant_loot_reward(LootReward::Spell(SpellId::HomingCrystalOrbs));
                Some("Quest Stage II: Received Pale Glint Staff & Homing Crystal Orbs!")
            }
            (2, 2) if self.defeated_bosses[2] || self.player.int >= 18 || self.player.fth >= 18 => {
                self.quest_stages[2] = 3;
                self.grant_loot_reward(LootReward::Spell(SpellId::CometSpear));
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1));
                Some("Quest Completed! Received Comet Spear & Pale Ash Slab!")
            }
            // 3: Kael - Crown of the Volcano
            (3, 0) => {
                self.quest_stages[3] = 1;
                self.grant_loot_reward(LootReward::Item(ItemId::CinderResin, 2));
                Some("Quest Accepted: Crown of the Volcano (+2 Cinder Resins)")
            }
            (3, 1 | 2) if self.defeated_bosses[3] => {
                self.quest_stages[3] = 3;
                self.grant_loot_reward(LootReward::Spell(SpellId::ChaosLavaSurge));
                self.grant_loot_reward(LootReward::SmithingMat(SmithingMaterial::PaleAshSlab, 1));
                self.grant_loot_reward(LootReward::AshBundle(3500));
                Some("Quest Completed! Received Chaos Lava Surge, Slab & 3500 Ash!")
            }
            // 4: Marrow - Hunt of the Smoke Phantoms
            (4, 0) => {
                self.quest_stages[4] = 1;
                self.grant_loot_reward(LootReward::Item(ItemId::ThrowingDagger, 5));
                Some("Quest Accepted: Hunt of the Smoke Phantoms (+5 Daggers)")
            }
            (4, 1) if invaders_killed >= 1 => {
                self.quest_stages[4] = 2;
                self.grant_loot_reward(LootReward::Weapon(WeaponId::BloodlettingDirk));
                self.grant_loot_reward(LootReward::AshBundle(500));
                Some("Quest Stage II: Received Bloodletting Dirk & 500 Ash!")
            }
            (4, 2) if invaders_killed >= 3 => {
                self.quest_stages[4] = 3;
                self.grant_loot_reward(LootReward::Weapon(WeaponId::PaleAbyssalLash));
                self.grant_loot_reward(LootReward::Cape(CapeId::OblivionVoid));
                Some("Quest Completed! Received Pale Abyssal Lash & Oblivion Cape!")
            }
            _ if stage >= 3 => Some("Quest already completed."),
            (n, _) if crate::game::world_regions::npc_quest(n)
                .is_some_and(|(slot, _, _)| self.defeated_bosses.get(slot).copied().unwrap_or(false)) =>
            {
                let (_, reward, msg) = crate::game::world_regions::npc_quest(n).expect("quest");
                self.grant_loot_reward(reward);
                self.quest_stages[n] = 3;
                Some(msg)
            }
            _ => None,
        };

        if let Some(msg) = reward_msg {
            self.last_interaction_message = msg.to_string();
            self.push_event(msg);
            self.auto_save();
        } else {
            self.last_interaction_message = self.world.npcs[nid].quest_hint.to_string();
        }
    }

    /// Quests of the wanderers (see [`crate::game::world_quests`]).
    fn advance_extra_quest(&mut self, nid: usize, stage: u8) {
        use crate::game::world_quests as wq;
        let vaults = self
            .world
            .chests
            .iter()
            .filter(|c| wq::is_vault_chest(c.name) && self.opened_chests.get(c.id).copied().unwrap_or(false))
            .count();
        let progress = wq::QuestProgress::new(&self.save_data.visited_locations, &self.save_data.slain_legends, vaults);
        if stage >= 3 {
            self.last_interaction_message = "Quest already completed.".to_string();
            return;
        }
        match wq::advance(nid, stage, &progress) {
            Some(step) => {
                self.quest_stages[nid] = step.stage;
                for r in step.rewards {
                    self.grant_loot_reward(r);
                }
                self.last_interaction_message = step.message.clone();
                self.push_event(&step.message);
                self.auto_save();
            }
            None => self.last_interaction_message = wq::hint(nid, &progress),
        }
    }

    pub fn respawn_at_last_tomb(&mut self) {
        self.mounted = false;
        self.horse_speed = 0.0;
        let tidx = self.last_tomb.min(TOMB_COUNT - 1);
        let tomb = &self.world.tombs[tidx];
        self.player.pos = tomb.stand_pos;
        self.player.zone = tomb.zone;
        self.player.rest_at_tomb();
        self.world.reset_crumbling_floors();
        self.trap_hit_cooldown = 0.0;
        self.trap_states = vec![TrapRuntimeState::default(); self.world.traps.len()];
        self.pulled_levers = vec![false; self.world.trap_levers.len()];
        self.active_boss_idx = None;
        self.locked_target_idx = None;
        self.projectiles.clear();
        self.fire_patches.clear();
        self.clear_encounters();
        for e in &mut self.enemies {
            e.respawn_standard();
            e.reset_boss_after_player_death();
        }
        self.app_state = AppState::Playing;
        self.snap_atmosphere_to_zone();
        self.zone_banner = Some((self.player.zone.display_name().to_string(), 3.0));
        self.auto_save();
    }

    #[allow(clippy::too_many_lines)]
    fn step_playing(
        &mut self,
        dt: f32,
        input: &FrameInput,
        mut input_mgr: Option<&mut InputManager>,
    ) {
        let dt_ms = (dt * 1000.0).round().max(1.0) as u32;
        self.world.set_clock(self.time);
        self.time_of_day = (self.time_of_day + dt * 24.0 / DAY_LENGTH_SEC).rem_euclid(24.0);
        let mut outcomes = CombatOutcomes::default();
        self.snapshot_enemy_hp_for_debug();

        // Menu / quick-slot toggles
        if input.menu_toggle {
            self.app_state = AppState::Inventory;
            return;
        }
        if input.toggle_camera {
            self.camera.mode = self.camera.mode.toggle();
        }
        if input.lantern_toggle {
            self.player.hand_lantern = !self.player.hand_lantern;
            self.audio.play(SoundEvent::LanternToggle { raise: self.player.hand_lantern }, None);
            self.last_interaction_message =
                if self.player.hand_lantern { "Lantern raised".into() } else { "Lantern lowered".into() };
        }
        // Horse: B calls or dismounts; any combat action, a hit, water or a climb dismounts.
        if input.mount_toggle {
            self.toggle_mount();
        } else if self.mounted
            && (input.dodge_pressed
                || input.light_attack
                || input.heavy_attack
                || input.parry_or_art
                || input.cast_spell
                || input.use_item
                || self.player.swimming
                || self.player.hit_flash_timer > 0.0
                || self.world.ceiling_height_above(self.player.pos).is_some_and(|c| c - self.player.pos.y < 4.5)
                || !matches!(self.player.climb_state, crate::game::player::PlayerClimbState::None))
        {
            self.dismount("You leap from the saddle.");
        }
        if input.swap_primary {
            self.player.swap_weapon_slot(None);
        } else if input.swap_secondary {
            self.player.swap_weapon_slot(None);
        }
        if input.cycle_item {
            self.player.item_belt.next_slot();
        }
        if input.lock_on {
            self.toggle_lock_on();
        } else if input.switch_target_dir != 0 && self.locked_target_idx.is_some() {
            self.switch_lock_on_target(input.switch_target_dir);
        }

        // Validate locked target
        if let Some(ti) = self.locked_target_idx {
            let valid = ti < self.enemies.len()
                && self.enemies[ti].alive
                && self.enemies[ti].targetable
                && self.enemies[ti].pos.distance(self.player.pos) <= 28.0;
            if !valid {
                self.locked_target_idx = None;
            }
        }

        // Timers
        if self.player.iframe_timer > 0.0 {
            self.player.iframe_timer = (self.player.iframe_timer - dt).max(0.0);
        }
        if self.player.hit_flash_timer > 0.0 {
            self.player.hit_flash_timer = (self.player.hit_flash_timer - dt).max(0.0);
        }
        if self.player.combo_reset_timer > 0.0 {
            self.player.combo_reset_timer = (self.player.combo_reset_timer - dt).max(0.0);
            if self.player.combo_reset_timer <= 0.0 {
                self.player.combo_step = 0;
            }
        }
        ResinBuff::tick_slot(&mut self.player.active_resin, dt);
        if self.player.guard_counter_window > 0.0 {
            self.player.guard_counter_window = (self.player.guard_counter_window - dt).max(0.0);
        }
        if self.player.iron_vow_timer > 0.0 {
            self.player.iron_vow_timer = (self.player.iron_vow_timer - dt).max(0.0);
        }
        if self.player.bleed_buildup > 0.0 {
            self.player.bleed_buildup = (self.player.bleed_buildup - dt * 5.0).max(0.0);
        }

        // Tick active Fire Patches (Flashbangs already ticked globally in step_simulation)
        for fp in &mut self.fire_patches {
            fp.remaining_sec -= dt;
            fp.tick_acc += dt;
            if fp.tick_acc >= 0.45 {
                fp.tick_acc -= 0.45;
                self.particles.spawn_ember(fp.pos, fp.color);
                if fp.from_player {
                    for e in &mut self.enemies {
                        if e.alive && e.zone == fp.zone && e.pos.distance(fp.pos) <= fp.radius {
                            crate::game::combat::apply_damage_to_enemy(
                                e,
                                &mut self.player,
                                12.0,
                                6.0,
                                DamageType::Arcane,
                                ElementKind::Fire,
                                None,
                                false,
                                false,
                                1.0,
                                &mut self.defeated_bosses,
                                &mut self.particles,
                                &mut outcomes,
                            );
                        }
                    }
                }
            }
        }
        self.fire_patches.retain(|fp| fp.remaining_sec > 0.0);

        // Compute world movement vector relative to camera
        let cam_fwd = self.camera.forward_xz();
        let cam_right = self.camera.right_xz();
        let raw_move = cam_fwd * input.move_vec.y + cam_right * input.move_vec.x;
        let move_mag = input.move_vec.length().min(1.0);
        let move_dir = if raw_move.length_squared() > 1e-4 {
            raw_move.normalize()
        } else {
            Vec3::ZERO
        };

        // Advance active player action state machine
        let mut released_attack: Option<AttackKind> = None;
        let mut triggered_item: Option<ItemId> = None;
        let mut lunge_delta = Vec3::ZERO;
        let player_fwd = self.player.forward();
        let cur_roll_tier = self.player.roll_tier();
        let active_w_stats = self.player.active_weapon().stats();
        let mut fat_roll_landed = false;
        let mut release_heavy_charge = false;
        let mut release_magic_charge = false;
        let mut charge_spark_ready = false;

        match &mut self.player.action {
            PlayerAction::Idle => {}
            PlayerAction::Charging {
                elapsed_ms,
                max_charge_ms,
                is_magic,
                ..
            } => {
                let prev_full = *elapsed_ms >= *max_charge_ms;
                *elapsed_ms += dt_ms;
                if !prev_full && *elapsed_ms >= *max_charge_ms {
                    charge_spark_ready = true;
                }
                if *is_magic {
                    if !input.cast_held || *elapsed_ms >= *max_charge_ms + 240 {
                        release_magic_charge = true;
                    }
                } else if !input.heavy_held || *elapsed_ms >= *max_charge_ms + 240 {
                    release_heavy_charge = true;
                }
            }
            PlayerAction::Rolling {
                elapsed,
                duration_ms,
            } => {
                *elapsed += dt_ms;
                let progress = (*elapsed as f32 / (*duration_ms).max(1) as f32).clamp(0.0, 1.0);
                let speed = 10.5 * cur_roll_tier.speed_multiplier() * (1.0 - progress * 0.35);
                lunge_delta = self.player.roll_dir * speed * dt;
                if *elapsed >= *duration_ms {
                    self.player.action = PlayerAction::Idle;
                    if cur_roll_tier == RollTier::Fat {
                        fat_roll_landed = true;
                    }
                }
            }
            PlayerAction::Attacking {
                kind,
                elapsed_ms,
                windup_ms,
                active_ms,
                recovery_ms,
                hit_emitted,
            } => {
                *elapsed_ms += dt_ms;
                if !*hit_emitted && *elapsed_ms >= *windup_ms {
                    *hit_emitted = true;
                    released_attack = Some(*kind);
                }
                if *elapsed_ms >= *windup_ms && *elapsed_ms <= *windup_ms + *active_ms {
                    let lunge = if active_w_stats.is_ranged {
                        0.0
                    } else if matches!(kind, AttackKind::WeaponArt(_)) {
                        7.0
                    } else if matches!(kind, AttackKind::Heavy) {
                        3.6 - ((active_w_stats.weight - 4.0) / 18.0).clamp(0.0, 1.0) * 1.1
                    } else {
                        2.9 - ((active_w_stats.weight - 4.0) / 18.0).clamp(0.0, 1.0) * 0.9
                    };
                    lunge_delta = player_fwd * lunge * dt;
                }
                if *elapsed_ms >= *windup_ms + *active_ms + *recovery_ms {
                    self.player.action = PlayerAction::Idle;
                }
            }
            PlayerAction::Parrying {
                elapsed_ms,
                window_ms,
                recovery_ms,
            } => {
                *elapsed_ms += dt_ms;
                if *elapsed_ms >= *window_ms + *recovery_ms {
                    self.player.action = PlayerAction::Idle;
                }
            }
            PlayerAction::UsingItem {
                item,
                elapsed_ms,
                trigger_ms,
                total_ms,
                triggered,
            } => {
                *elapsed_ms += dt_ms;
                if !*triggered && *elapsed_ms >= *trigger_ms {
                    *triggered = true;
                    triggered_item = Some(*item);
                }
                if *elapsed_ms >= *total_ms {
                    self.player.action = PlayerAction::Idle;
                }
            }
            PlayerAction::Staggered { remaining_ms } => {
                *remaining_ms = remaining_ms.saturating_sub(dt_ms);
                if *remaining_ms == 0 {
                    self.player.action = PlayerAction::Idle;
                }
            }
        }

        // Fat roll heavy landing thump
        if fat_roll_landed {
            self.particles
                .spawn_shockwave_ring(self.player.pos, 1.4, Rgb::STONE, 10);
            outcomes.shake_intensity = outcomes.shake_intensity.max(0.11);
            outcomes.shake_duration = outcomes.shake_duration.max(0.14);
        }

        // Fire melee / weapon art release + check destroyable / illusory walls & friendly NPC hits!
        if let Some(kind) = released_attack {
            let shattered = self.try_shatter_nearby_walls(&mut outcomes);
            if shattered {
                self.audio.play(SoundEvent::WallShatter, None);
            }
            self.try_hit_nearby_npcs(&mut outcomes);
            let w_stats = self.player.active_weapon().stats();
            let is_ranged_shot = !self.player.right_hand_unarmed
                && w_stats.is_ranged
                && !matches!(kind, crate::game::player::AttackKind::WeaponArt(_) | crate::game::player::AttackKind::CastSpell { .. });
            let is_heavy = matches!(
                kind,
                crate::game::player::AttackKind::Heavy
                    | crate::game::player::AttackKind::ChargedHeavy { .. }
                    | crate::game::player::AttackKind::JumpHeavy
                    | crate::game::player::AttackKind::GuardCounter
                    | crate::game::player::AttackKind::TransformAttack
            );
            if !is_ranged_shot && !matches!(kind, crate::game::player::AttackKind::CastSpell { .. }) {
                self.audio.play(
                    SoundEvent::WeaponSwing {
                        weight: if self.player.right_hand_unarmed { 1.0 } else { w_stats.weight },
                        is_heavy,
                        is_unarmed: self.player.right_hand_unarmed,
                        is_thrust: !self.player.right_hand_unarmed
                            && w_stats.active_damage_type(self.player.weapon_transformed)
                                == crate::game::weapons::DamageType::Thrust,
                    },
                    None,
                );
            }
            let pre_sounds = outcomes.sounds.len();
            resolve_player_attack_release(
                &mut self.player,
                kind,
                &mut self.enemies,
                &mut self.projectiles,
                &mut self.flashbangs,
                &mut self.fire_patches,
                &mut self.particles,
                &mut self.defeated_bosses,
                self.locked_target_idx,
                false,
                &mut outcomes,
            );
            // Detect melee weapon clanging against solid stone/metal walls or BVH masonry!
            if !is_ranged_shot
                && !self.player.right_hand_unarmed
                && !matches!(kind, crate::game::player::AttackKind::CastSpell { .. })
                && outcomes.sounds.len() == pre_sounds
                && !shattered
            {
                let swing_origin = self.player.pos + Vec3::new(0.0, 1.15, 0.0);
                let fwd = self.player.forward();
                let reach = w_stats.active_range(self.player.weapon_transformed).min(3.2);
                let hit_wall = self.world.raycast_walls_complete(
                    swing_origin,
                    fwd,
                    reach,
                    &self.unlocked_shortcuts,
                    &self.defeated_bosses,
                    &self.destroyed_walls,
                );
                let active_mask = self.current_rt_mask();
                let hit_bvh = self
                    .rt_scene
                    .raycast_static_solid(swing_origin, fwd, reach, active_mask);
                let best_hit = match (hit_wall, hit_bvh) {
                    (Some(wt), Some((bt, _, bm))) => {
                        if bt < wt {
                            Some((bt, Some(bm)))
                        } else {
                            Some((wt, None))
                        }
                    }
                    (Some(wt), None) => Some((wt, None)),
                    (None, Some((bt, _, bm))) => Some((bt, Some(bm))),
                    (None, None) => None,
                };
                if let Some((hit_t, hit_mat)) = best_hit {
                    let hit_pt = swing_origin + fwd * hit_t;
                    self.particles.spawn_sparks(hit_pt, Rgb::GOLD, 10);
                    let is_metal_surface = matches!(
                        hit_mat,
                        Some(crate::engine::renderer3d::MAT_METAL)
                            | Some(crate::engine::renderer3d::MAT_POLISHED_METAL)
                            | Some(crate::engine::renderer3d::MAT_RUSTED_IRON)
                    ) || matches!(
                        self.player.zone,
                        ZoneId::ClockworkSpire
                            | ZoneId::BelfryApex
                            | ZoneId::RustCloister
                            | ZoneId::BlackironMines
                    );
                    self.audio.play(SoundEvent::WeaponHitWall { is_metal_surface }, Some(hit_pt));
                }
            }
        }

        // Fire item activation
        if let Some(item) = triggered_item {
            let is_throw = matches!(
                item,
                ItemId::LumenFlashbang | ItemId::PitchFirebomb | ItemId::ThrowingDagger
            );
            self.audio.play(
                if is_throw { SoundEvent::ThrowItem } else { SoundEvent::DrinkFlask },
                None,
            );
            self.activate_item_effect(item, &mut outcomes);
        }

        if charge_spark_ready {
            self.particles.spawn_sparks(
                self.player.pos + Vec3::new(0.0, 1.3, 0.0) + self.player.forward() * 0.45,
                Rgb::GOLD,
                16,
            );
            let is_magic = matches!(self.player.action, PlayerAction::Charging { is_magic: true, .. });
            self.audio.play(SoundEvent::WeaponChargeFull { is_magic }, None);
            self.last_interaction_message = "FULL CHARGE READY!".to_string();
        }
        if release_heavy_charge {
            if let Some(pct) = self.player.release_charge_attack() {
                self.orient_player_toward_lock_target();
                if pct >= 35 {
                    self.push_event(format!("Released {}% Charged Heavy Attack", pct));
                }
            }
        }
        if release_magic_charge {
            if let Some((spell, pct)) = self.player.release_spell_cast() {
                self.orient_player_toward_lock_target();
                if pct >= 35 {
                    self.push_event(format!("Released {}% Charged {}", pct, spell.stats().name));
                }
            }
        }
        if input.cycle_spell {
            if let Some(sp) = self.player.cycle_spell() {
                self.last_interaction_message = format!("Active Spell: {}", sp.stats().name);
            }
        }

        // Trick Weapon Transform (`T` / Y) works both Idle AND mid-combo (Transform Attack!)
        if input.trick_transform {
            match self.player.try_trick_transform() {
                Ok((form_name, is_attack)) => {
                    self.audio.play(SoundEvent::WeaponTransform, None);
                    self.particles.spawn_sparks(
                        self.player.pos + Vec3::new(0.0, 1.15, 0.0) + self.player.forward() * 0.5,
                        Rgb::GOLD,
                        14,
                    );
                    if is_attack {
                        self.orient_player_toward_lock_target();
                        self.last_interaction_message = format!("Transform Attack -> {}!", form_name);
                        self.push_event(format!("Trick Transform Attack: {}", form_name));
                    } else {
                        self.last_interaction_message = format!("Transformed: {}", form_name);
                        self.push_event(format!("Trick Transformed: {}", form_name));
                    }
                }
                Err(msg) if msg != "Busy" => {
                    self.last_interaction_message = msg.to_string();
                }
                _ => {}
            }
        }

        // Two-Handing toggle (`X`): grip any right-hand weapon with both hands (+50% STR, +25% Poise)!
        if input.two_hand_toggle {
            let label = self.player.toggle_two_hand();
            self.audio.play(
                SoundEvent::TwoHandToggle {
                    two_handing: self.player.is_two_handing_weapon(),
                },
                None,
            );
            self.last_interaction_message = label.clone();
            self.push_event(label);
        }

        // First-Person Bow/Crossbow Aiming (hold Guard / RMB / L1 while wielding any ranged weapon)
        let wants_fp_aim = !self.player.right_hand_unarmed
            && self.player.active_weapon().stats().is_ranged
            && input.guard_held
            && !matches!(
                self.player.action,
                PlayerAction::Rolling { .. } | PlayerAction::Staggered { .. }
            );
        self.player.is_aiming_ranged = wants_fp_aim;
        if wants_fp_aim {
            self.locked_target_idx = None;
            let look_dir = Vec3::new(
                self.camera.yaw.sin() * self.camera.pitch.cos(),
                -self.camera.pitch.sin(),
                self.camera.yaw.cos() * self.camera.pitch.cos(),
            )
            .normalize_or_zero();
            self.player.aim_dir = Some(look_dir);
            self.player.yaw = self.camera.yaw;
        } else {
            self.player.aim_dir = None;
        }

        // Consume Souls-like input actions (or buffered actions when Idle)
        if self.player.can_act() {
            let want_interact = input.interact
                || input_mgr
                    .as_deref_mut()
                    .map_or(false, |m| m.consume_buffered(BufferedAction::Interact));
            let want_dodge = input.dodge_pressed
                || input_mgr
                    .as_deref_mut()
                    .map_or(false, |m| m.consume_buffered(BufferedAction::Dodge));
            let want_parry = input.parry_or_art
                || input_mgr
                    .as_deref_mut()
                    .map_or(false, |m| m.consume_buffered(BufferedAction::ParryOrArt));
            let want_heavy = input.heavy_attack
                || input_mgr
                    .as_deref_mut()
                    .map_or(false, |m| m.consume_buffered(BufferedAction::HeavyAttack));
            let want_light = input.light_attack
                || input_mgr
                    .as_deref_mut()
                    .map_or(false, |m| m.consume_buffered(BufferedAction::LightAttack));
            let want_item = input.use_item
                || input_mgr
                    .as_deref_mut()
                    .map_or(false, |m| m.consume_buffered(BufferedAction::UseItem));

            if want_interact {
                if self.nearest_prompt.is_some() {
                    self.try_interact(&mut outcomes);
                } else if input.using_gamepad && self.player.try_start_jump() {
                    self.push_event("Player jumped");
                }
            } else if input.jump_pressed {
                if self.player.try_start_jump() {
                    let surf = self.world.sample_surface_kind(
                        self.player.pos,
                        &self.unlocked_shortcuts,
                        &self.destroyed_walls,
                    );
                    self.audio.play(SoundEvent::Jump { surface: surf }, None);
                    self.push_event("Player jumped");
                }
            } else if want_dodge {
                if self.player.try_start_dodge(move_dir) {
                    self.audio.play(
                        SoundEvent::DodgeRoll {
                            armor_weight: self.player.combined_armor_stats().weight,
                        },
                        None,
                    );
                    self.push_event("Player performed dodge roll");
                }
            } else if want_parry {
                if let Err(msg) = self.player.try_start_parry_or_art(input.guard_held) {
                    if msg != "Busy" {
                        self.last_interaction_message = msg.to_string();
                    }
                } else {
                    self.orient_player_toward_lock_target();
                }
            } else if input.cast_spell {
                match self.player.try_start_charge_spell() {
                    Ok(_) => self.orient_player_toward_lock_target(),
                    Err(msg) if msg != "Busy" => {
                        self.last_interaction_message = msg.to_string();
                    }
                    _ => {}
                }
            } else if input.left_attack {
                match self.player.try_start_left_hand_attack() {
                    Ok(label) => {
                        self.orient_player_toward_lock_target();
                        self.push_event(format!("Player used {}", label));
                    }
                    Err(msg) if msg != "Busy" => {
                        self.last_interaction_message = msg.to_string();
                    }
                    _ => {}
                }
            } else if want_heavy {
                if let Err(msg) = self.player.try_start_charge_heavy() {
                    if msg != "Busy" {
                        self.last_interaction_message = msg.to_string();
                    }
                } else {
                    self.orient_player_toward_lock_target();
                }
            } else if want_light {
                if let Err(msg) = self.player.try_start_attack(false) {
                    if msg != "Busy" {
                        self.last_interaction_message = msg.to_string();
                    }
                } else {
                    self.orient_player_toward_lock_target();
                }
            } else if want_item {
                if let Err(msg) = self.player.try_start_use_item() {
                    if msg != "Busy" {
                        self.last_interaction_message = msg.to_string();
                    }
                }
            }
        }

        // Guarding & free movement when Idle (or slow walk while drinking / FP aiming)
        let mut walk_delta = Vec3::ZERO;
        if self.player.can_act() {
            self.player.is_guarding = input.guard_held && !self.player.is_aiming_ranged;
            let sprinting = input.sprint_held
                && move_mag > 0.25
                && !self.player.is_guarding
                && !self.player.is_aiming_ranged
                && self.player.stamina > 1.0;
            self.player.is_sprinting = sprinting;
            self.player.is_moving = move_mag > 0.08;

            if self.player.is_moving {
                let speed = if sprinting {
                    self.player.stamina = (self.player.stamina - 18.0 * dt).max(0.0);
                    self.player.stamina_regen_delay = 0.35;
                    7.4
                } else if self.player.is_guarding || self.player.is_aiming_ranged {
                    2.6
                } else {
                    4.8 * move_mag
                };
                walk_delta = move_dir * speed * dt;
                self.player.walk_phase += dt * speed * 2.1;

                if self.locked_target_idx.is_none() && !self.player.is_aiming_ranged {
                    let target_yaw = move_dir.x.atan2(move_dir.z);
                    let diff = wrap_angle(target_yaw - self.player.yaw);
                    self.player.yaw = wrap_angle(self.player.yaw + diff * (dt * 14.0).min(1.0));
                }
            }
        } else {
            self.player.is_sprinting = false;
            self.player.is_moving = false;
            if matches!(self.player.action, PlayerAction::UsingItem { .. }) && move_mag > 0.1 {
                walk_delta = move_dir * 1.4 * dt;
            }
        }

        if let Some(ti) = self.locked_target_idx {
            let to_t = self.enemies[ti].pos - self.player.pos;
            if to_t.length_squared() > 0.01 {
                self.player.yaw = to_t.x.atan2(to_t.z);
            }
        }

        // Smoothly blend locomotion / sprint / landing / climbing animation channels
        let move_target = if self.player.is_moving { 1.0 } else { 0.0 };
        let sprint_target = if self.player.is_moving && self.player.is_sprinting {
            1.0
        } else {
            0.0
        };
        let blend_k = (dt * 11.0).min(1.0);
        self.player.move_blend += (move_target - self.player.move_blend) * blend_k;
        self.player.sprint_blend += (sprint_target - self.player.sprint_blend) * (dt * 9.0).min(1.0);
        self.player.land_squash = (self.player.land_squash - dt * 4.5).max(0.0);
        if !matches!(
            self.player.climb_state,
            crate::game::player::PlayerClimbState::None
        ) {
            let climb_in = input.move_vec.y.abs() + input.move_vec.x.abs() * 0.7;
            if climb_in > 0.1 {
                self.player.climb_phase += dt * climb_in * 7.5;
            }
        }

        // Tick climb cooldown & jump buffer
        self.player.climb_cooldown = (self.player.climb_cooldown - dt).max(0.0);
        self.player.jump_buffer_timer = (self.player.jump_buffer_timer - dt).max(0.0);

        // Active vertical traversal state machine: LedgeHang / PoleClimb / SurfaceClimb
        let handled_climbing = match self.player.climb_state {
            crate::game::player::PlayerClimbState::None => false,
            crate::game::player::PlayerClimbState::LedgeHang { ledge_y, edge_normal } => {
                self.player.vel_y = 0.0;
                self.player.is_grounded = false;
                let fwd_in = input.move_vec.y;
                let side_in = input.move_vec.x;
                let right = Vec3::Y.cross(edge_normal).normalize_or_zero();
                if side_in.abs() > 0.15 {
                    let shimmy = right * (side_in * 1.85 * dt);
                    self.player.pos.x += shimmy.x;
                    self.player.pos.z += shimmy.z;
                }
                if input.jump_pressed && fwd_in < -0.25 {
                    // Wall-kick back-leap away from ledge!
                    self.player.climb_state = crate::game::player::PlayerClimbState::None;
                    self.player.climb_cooldown = 0.35;
                    self.player.vel_y = 8.0;
                    self.player.pos += edge_normal * 0.65;
                    self.push_event("Ledge wall-kick back-leap");
                } else if input.jump_pressed || fwd_in > 0.35 {
                    // Pull up / Mantle smoothly onto ledge top
                    self.player.pos.y = ledge_y;
                    self.player.pos -= edge_normal * 0.72;
                    self.player.is_grounded = true;
                    self.player.climb_state = crate::game::player::PlayerClimbState::None;
                    self.player.climb_cooldown = 0.25;
                    self.push_event("Mantled up onto ledge");
                } else if input.dodge_pressed || fwd_in < -0.35 {
                    self.player.climb_state = crate::game::player::PlayerClimbState::None;
                    self.player.climb_cooldown = 0.35;
                    self.player.vel_y = -1.0;
                }
                true
            }
            crate::game::player::PlayerClimbState::PoleClimb {
                pole_id,
                mut y,
                mut angle,
                sliding: _,
            } => {
                self.player.vel_y = 0.0;
                self.player.is_grounded = false;
                if let Some(pole) = self.world.climb_poles.get(pole_id).cloned() {
                    angle += input.move_vec.x * 2.6 * dt;
                    let want_slide = input.sprint_held && input.move_vec.y < -0.2;
                    let sliding = want_slide;
                    if want_slide {
                        y -= 9.5 * dt;
                        if (self.time * 18.0).fract() < dt * 18.0 {
                            self.particles.spawn_sparks(
                                Vec3::new(pole.x, y + 0.8, pole.z),
                                Rgb::new(195, 175, 130),
                                2,
                            );
                        }
                    } else if input.move_vec.y.abs() > 0.12 {
                        y += input.move_vec.y * 3.4 * dt;
                    }
                    if input.jump_pressed {
                        // Directional pole-vault leap off!
                        let dir = Vec3::new(angle.sin(), 0.0, angle.cos());
                        self.player.climb_state = crate::game::player::PlayerClimbState::None;
                        self.player.climb_cooldown = 0.32;
                        self.player.vel_y = 7.8;
                        self.player.jump_sprint_boost = 1.22;
                        self.player.pos += dir * 0.65;
                        self.player.yaw = dir.x.atan2(dir.z);
                        self.push_event("Pole-vaulted off climb pole");
                    } else if y <= pole.bottom_y + 0.05 && input.move_vec.y < -0.1 {
                        self.player.pos.y = pole.bottom_y;
                        self.player.is_grounded = true;
                        self.player.climb_state = crate::game::player::PlayerClimbState::None;
                        self.player.climb_cooldown = 0.30;
                    } else if y >= pole.top_y && input.move_vec.y > 0.1 {
                        self.player.pos.y = pole.top_y;
                        self.player.is_grounded = true;
                        self.player.climb_state = crate::game::player::PlayerClimbState::None;
                        self.player.climb_cooldown = 0.30;
                    } else {
                        y = y.clamp(pole.bottom_y, pole.top_y);
                        let off = pole.radius + 0.36;
                        self.player.pos = Vec3::new(
                            pole.x + angle.sin() * off,
                            y,
                            pole.z + angle.cos() * off,
                        );
                        self.player.yaw = (-angle.sin()).atan2(-angle.cos());
                        self.player.climb_state =
                            crate::game::player::PlayerClimbState::PoleClimb {
                                pole_id,
                                y,
                                angle,
                                sliding,
                            };
                    }
                } else {
                    self.player.climb_state = crate::game::player::PlayerClimbState::None;
                }
                true
            }
            crate::game::player::PlayerClimbState::SurfaceClimb {
                surface_id,
                mut u_offset,
                mut y,
                sliding: _,
            } => {
                self.player.vel_y = 0.0;
                self.player.is_grounded = false;
                if let Some(cs) = self.world.climb_surfaces.get(surface_id).cloned() {
                    let want_slide = cs.kind.is_ladder() && input.sprint_held && input.move_vec.y < -0.2;
                    let sliding = want_slide;
                    if want_slide {
                        y -= 8.8 * dt;
                    } else if input.move_vec.y.abs() > 0.12 {
                        y += input.move_vec.y * 3.1 * dt;
                    }
                    if !cs.kind.is_ladder() && input.move_vec.x.abs() > 0.12 {
                        let half_w = (cs.width * 0.5 - 0.25).max(0.0);
                        u_offset = (u_offset + input.move_vec.x * 2.4 * dt).clamp(-half_w, half_w);
                    }
                    if input.jump_pressed {
                        // Wall-leap off climbable surface!
                        self.player.climb_state = crate::game::player::PlayerClimbState::None;
                        self.player.climb_cooldown = 0.32;
                        self.player.vel_y = 7.6;
                        self.player.pos += cs.normal * 0.65;
                        self.push_event("Leaped off climbable wall");
                    } else if y <= cs.bottom_y + 0.05 && input.move_vec.y < -0.1 {
                        self.player.pos = cs.world_pos(u_offset, cs.bottom_y);
                        self.player.is_grounded = true;
                        self.player.climb_state = crate::game::player::PlayerClimbState::None;
                        self.player.climb_cooldown = 0.30;
                    } else if y >= cs.top_y && input.move_vec.y > 0.1 {
                        // Step cleanly onto top ledge!
                        let top_p = cs.world_pos(u_offset, cs.top_y) - cs.normal * 0.85;
                        self.player.pos = top_p;
                        self.player.is_grounded = true;
                        self.player.climb_state = crate::game::player::PlayerClimbState::None;
                        self.player.climb_cooldown = 0.30;
                    } else {
                        y = y.clamp(cs.bottom_y, cs.top_y);
                        self.player.pos = cs.world_pos(u_offset, y);
                        self.player.yaw = (-cs.normal.x).atan2(-cs.normal.z);
                        self.player.climb_state =
                            crate::game::player::PlayerClimbState::SurfaceClimb {
                                surface_id,
                                u_offset,
                                y,
                                sliding,
                            };
                    }
                } else {
                    self.player.climb_state = crate::game::player::PlayerClimbState::None;
                }
                true
            }
        };

        // Apply swept zero-clip movement + real vertical Jump/Gravity physics & Moving Platform carry!
        let boost = if !self.player.is_grounded && self.player.jump_sprint_boost > 1.0 {
            self.player.jump_sprint_boost
        } else {
            1.0
        };
        let lava_move_mult = if self.world.lava_damage_at(self.player.pos).is_some() {
            0.55
        } else {
            1.0
        };
        let total_delta = (walk_delta * boost + lunge_delta) * lava_move_mult;
        // Galloping: the horse carries the player much faster than on foot.
        let total_delta = if self.mounted {
            let want = if walk_delta.length_squared() > 1e-8 {
                if input.sprint_held { HORSE_GALLOP } else { HORSE_TROT * move_mag.clamp(0.3, 1.0) }
            } else {
                0.0
            };
            self.horse_speed += (want - self.horse_speed) * (1.0 - (-3.0 * dt).exp());
            self.player.stamina_regen_delay = 0.0;
            if walk_delta.length_squared() > 1e-8 {
                walk_delta.normalize() * self.horse_speed * dt * lava_move_mult
            } else {
                Vec3::ZERO
            }
        } else {
            total_delta
        };
        // Phase E: wind gusts shove the player (on the ground and in the air).
        let wind = crate::game::mechanics::wind_at(&self.world.mechanics, self.player.pos, self.time);
        let total_delta = if handled_climbing { total_delta } else { total_delta + wind * dt };
        if self.player.is_grounded {
            self.player.coyote_timer = 0.10;
            self.player.jump_sprint_boost = 1.0;
            self.player.last_safe_pos = self.player.pos;
            self.player.fall_start_y = None;
            // Consume buffered jump on landing frame!
            if self.player.jump_buffer_timer > 0.0 && self.player.try_start_jump() {
                self.player.fall_start_y = Some(self.player.pos.y);
                self.push_event("Buffered jump executed");
            }
        } else {
            self.player.coyote_timer = (self.player.coyote_timer - dt).max(0.0);
            let peak = self
                .player
                .fall_start_y
                .unwrap_or(self.player.pos.y)
                .max(self.player.pos.y);
            self.player.fall_start_y = Some(peak);
        }

        let old_zone = self.player.zone;
        let was_airborne = !self.player.is_grounded || self.player.vel_y > 0.01;
        // Deep water: float at the surface and swim instead of sinking to the bed.
        let swim = if handled_climbing {
            None
        } else {
            self.world.water_height_at(self.player.pos + Vec3::Y * 0.2).and_then(|wy| {
                let gy = self
                    .world
                    .sample_ground_normal_range(
                        self.player.pos.x,
                        wy,
                        self.player.pos.z,
                        -200.0,
                        0.3,
                        &self.unlocked_shortcuts,
                        &self.destroyed_walls,
                        Some(self.time),
                    )
                    .map_or(wy - 60.0, |g| g.0);
                (wy - gy > SWIM_DEPTH && self.player.pos.y < wy - 0.9).then_some((wy, gy))
            })
        };
        self.player.swimming = swim.is_some();
        if handled_climbing {
            self.player.fall_start_y = None;
            // Movement handled by active LedgeHang / PoleClimb / SurfaceClimb
        } else if let Some((wy, gy)) = swim {
            let (p, _) = self.world.move_actor_airborne(
                self.player.pos,
                total_delta * 0.55,
                0.48,
                &self.unlocked_shortcuts,
                &self.defeated_bosses,
                &self.destroyed_walls,
            );
            self.player.pos = p;
            let target = (wy - SWIM_FLOAT).max(gy);
            self.player.pos.y += (target - self.player.pos.y) * (1.0 - (-5.0 * dt).exp());
            self.player.vel_y = 0.0;
            self.player.is_grounded = false;
            self.player.fall_start_y = None;
            self.player.ice_vel = Vec3::ZERO;
            self.water_step_timer -= dt;
            if self.water_step_timer <= 0.0 && total_delta.length_squared() > 1e-6 {
                self.water_step_timer = 0.45;
                let sp = Vec3::new(self.player.pos.x, wy, self.player.pos.z);
                self.emit_water_ripple(sp, 0.9);
                self.particles.spawn_water_splash(sp, 0.6);
            }
        } else if was_airborne {
            let (air_pos, _) = self.world.move_actor_airborne(
                self.player.pos,
                total_delta,
                0.48,
                &self.unlocked_shortcuts,
                &self.defeated_bosses,
                &self.destroyed_walls,
            );
            self.player.pos = air_pos;
            self.player.vel_y -= 22.5 * dt;
            self.player.pos.y += self.player.vel_y * dt;
            if let Some(sy) = self.player.fall_start_y {
                if self.player.pos.y > sy {
                    self.player.fall_start_y = Some(self.player.pos.y);
                }
            } else {
                self.player.fall_start_y = Some(self.player.pos.y);
            }

            // Mid-air catch: ClimbPole, ClimbSurface, or Ledge Grab / Auto-Mantle!
            if self.player.climb_cooldown <= 0.0 && self.player.vel_y <= 2.2 {
                if let Some(pid) = self.world.find_nearby_climb_pole(self.player.pos, 0.72) {
                    let pole = &self.world.climb_poles[pid];
                    let ang = (self.player.pos.x - pole.x).atan2(self.player.pos.z - pole.z);
                    self.player.climb_state = crate::game::player::PlayerClimbState::PoleClimb {
                        pole_id: pid,
                        y: self.player.pos.y.clamp(pole.bottom_y, pole.top_y),
                        angle: ang,
                        sliding: false,
                    };
                    self.player.vel_y = 0.0;
                    self.player.fall_start_y = None;
                    self.push_event("Grabbed climbable pole mid-air");
                } else if let Some((sid, u_off)) = self.world.find_nearby_climb_surface(
                    self.player.pos,
                    0.75,
                    &self.unlocked_shortcuts,
                ) {
                    let cs = &self.world.climb_surfaces[sid];
                    self.player.climb_state = crate::game::player::PlayerClimbState::SurfaceClimb {
                        surface_id: sid,
                        u_offset: u_off,
                        y: self.player.pos.y.clamp(cs.bottom_y, cs.top_y),
                        sliding: false,
                    };
                    self.player.vel_y = 0.0;
                    self.player.fall_start_y = None;
                    self.push_event("Latched onto climbable wall mid-air");
                } else if self.player.vel_y <= 1.2 {
                    let fwd = Vec3::new(self.player.yaw.sin(), 0.0, self.player.yaw.cos());
                    if let Some((ledge_y, normal, snap, auto_mantle)) =
                        self.world.find_grabbable_ledge(
                            self.player.pos,
                            fwd,
                            &self.unlocked_shortcuts,
                            &self.destroyed_walls,
                        )
                    {
                        if auto_mantle {
                            self.player.pos.y = ledge_y;
                            self.player.pos += fwd * 0.65;
                            self.player.vel_y = 0.0;
                            self.player.is_grounded = true;
                            self.player.fall_start_y = None;
                            self.player.climb_cooldown = 0.25;
                            self.push_event("Auto-mantled ledge");
                        } else {
                            self.player.pos = snap;
                            self.player.vel_y = 0.0;
                            self.player.fall_start_y = None;
                            self.player.climb_state =
                                crate::game::player::PlayerClimbState::LedgeHang {
                                    ledge_y,
                                    edge_normal: normal,
                                };
                            self.push_event("Grabbed ledge");
                        }
                    }
                }
            }

            // Prevent jumping through cavern / dungeon ceilings
            if self.player.vel_y > 0.0 {
                if let Some(ceil_y) = self.world.ceiling_height_above(self.player.pos) {
                    if self.player.pos.y + 1.85 > ceil_y {
                        self.player.pos.y = ceil_y - 1.85;
                        self.player.vel_y = 0.0;
                    }
                }
            }

            if self.player.vel_y <= 0.0
                && matches!(
                    self.player.climb_state,
                    crate::game::player::PlayerClimbState::None
                )
            {
                if let Some((gy, nz, _)) = self.world.sample_ground_with_platforms(
                    self.player.pos.x,
                    self.player.pos.y,
                    self.player.pos.z,
                    &self.unlocked_shortcuts,
                    &self.destroyed_walls,
                    self.time,
                ) {
                    if self.player.pos.y <= gy + 0.04 {
                        let impact_v = (-self.player.vel_y).max(0.0);
                        let drop_h = (self.player.fall_start_y.unwrap_or(gy) - gy).max(0.0);
                        if !self.player.is_grounded && impact_v > 2.2 {
                            self.player.land_squash = (impact_v / 11.5).clamp(0.32, 1.0);
                        }
                        self.player.pos.y = gy;
                        self.player.vel_y = 0.0;
                        self.player.is_grounded = true;
                        self.player.fall_start_y = None;
                        self.player.zone = nz;
                        // Classic Souls fall damage (> 4.5m)
                        if drop_h > 4.5 {
                            let fall_dmg = if drop_h > 16.5 {
                                self.player.max_hp + 50.0
                            } else {
                                let frac = ((drop_h - 4.5) / 12.0).clamp(0.0, 1.0);
                                self.player.max_hp * (0.12 + 0.78 * frac.powf(1.35))
                            };
                            if !self.debug.god_mode {
                                self.player.hp = (self.player.hp - fall_dmg).max(0.0);
                                self.player.hit_flash_timer = 0.25;
                            }
                            self.particles.spawn_stone_debris(self.player.pos, 18);
                            outcomes.shake_intensity = outcomes.shake_intensity.max((0.18 + drop_h * 0.025).min(0.55));
                            outcomes.shake_duration = outcomes.shake_duration.max(0.28);
                            outcomes.flash_tint = Some((Rgb::BLOOD, 0.38));
                            outcomes.events.push(format!("Fall impact (-{:.0} HP)", fall_dmg));
                            if self.player.hp <= 0.0 {
                                outcomes.player_died = true;
                            }
                        }
                        if let Some(wy) = self.world.water_height_at(self.player.pos) {
                            let sp = Vec3::new(self.player.pos.x, wy, self.player.pos.z);
                            self.emit_water_ripple(sp, 1.65);
                            self.particles.spawn_water_splash(sp, 1.55);
                        }
                    }
                }

                // Void Kill-Plane: eliminates eternal void-fall soft-locks!
                let fall_span = self
                    .player
                    .fall_start_y
                    .map(|sy| sy - self.player.pos.y)
                    .unwrap_or(0.0);
                if self.player.pos.y < -42.0 || fall_span > 28.0 {
                    if self.debug.god_mode {
                        self.player.pos = self.player.last_safe_pos;
                        self.player.vel_y = 0.0;
                        self.player.is_grounded = true;
                        self.player.fall_start_y = None;
                    } else {
                        self.player.hp = 0.0;
                        outcomes.player_died = true;
                        outcomes.events.push("Fell into the abyss".to_string());
                    }
                }
            }
        } else {
            // Ride moving platform cleanly if standing on one!
            if let Some((_, _, Some(mp_id))) = self.world.sample_ground_with_platforms(
                self.player.pos.x,
                self.player.pos.y,
                self.player.pos.z,
                &self.unlocked_shortcuts,
                &self.destroyed_walls,
                self.time - dt,
            ) {
                if let Some(mp) = self.world.moving_platforms.get(mp_id) {
                    let prev_p = mp.pos_at((self.time - dt).max(0.0));
                    let cur_p = mp.pos_at(self.time);
                    self.player.pos += cur_p - prev_p;
                }
            }

            // Phase E: springboards launch, ice keeps momentum.
            if let Some(launch) = crate::game::mechanics::springboard_at(&self.world.mechanics, self.player.pos) {
                self.player.vel_y = launch;
                self.player.is_grounded = false;
                self.player.fall_start_y = None;
                self.camera.add_shake(0.10, 0.18);
                self.audio.play(SoundEvent::Springboard, None);
                self.push_event("Springboard launch!");
            }
            let on_ice = self
                .world
                .sample_ground_normal_range(
                    self.player.pos.x,
                    self.player.pos.y,
                    self.player.pos.z,
                    -0.4,
                    0.4,
                    &self.unlocked_shortcuts,
                    &self.destroyed_walls,
                    Some(self.time),
                )
                .is_some_and(|g| g.3 == crate::engine::renderer3d::MAT_ICE);
            let wanted_vel = total_delta / dt.max(1e-4);
            self.player.ice_vel = if on_ice {
                crate::game::mechanics::ice_slide(self.player.ice_vel, wanted_vel, 1.7, dt)
            } else {
                wanted_vel
            };
            self.ice_skid_cd -= dt;
            if on_ice && (self.player.ice_vel - wanted_vel).length() > 3.0 && self.ice_skid_cd <= 0.0 {
                self.ice_skid_cd = 0.45;
                self.audio.play(SoundEvent::IceSkid, None);
            }
            let total_delta = if on_ice { self.player.ice_vel * dt } else { total_delta };
            let slope_slide = self.world.slope_slide_delta(
                self.player.pos,
                dt,
                &self.unlocked_shortcuts,
                &self.destroyed_walls,
                self.time,
            );
            let effective_delta = total_delta + slope_slide;
            if effective_delta.length_squared() > 1e-8 {
                let (new_pos, new_zone, _, walked_off) = self.world.move_actor_player(
                    self.player.pos,
                    effective_delta,
                    0.48,
                    &self.unlocked_shortcuts,
                    &self.defeated_bosses,
                    &self.destroyed_walls,
                    self.time,
                );
                self.player.pos = new_pos;
                self.player.zone = new_zone;
                if walked_off {
                    self.player.is_grounded = false;
                    self.player.fall_start_y = Some(self.player.pos.y);
                } else if let Some(wy) = self.world.water_height_at(self.player.pos) {
                    self.water_step_timer -= dt;
                    let rolling = matches!(self.player.action, PlayerAction::Rolling { .. });
                    let interval = if rolling {
                        0.13
                    } else if self.player.is_sprinting {
                        0.16
                    } else {
                        0.24
                    };
                    if self.water_step_timer <= 0.0 {
                        self.water_step_timer = interval;
                        let amp = if rolling {
                            1.55
                        } else if self.player.is_sprinting {
                            1.10
                        } else {
                            0.78
                        };
                        let splash_pos = Vec3::new(self.player.pos.x, wy, self.player.pos.z);
                        self.emit_water_ripple(splash_pos, amp);
                        self.particles.spawn_water_splash(splash_pos, amp);
                    }
                }
            } else if self
                .world
                .sample_ground_full_at_time(
                    self.player.pos.x,
                    self.player.pos.y,
                    self.player.pos.z,
                    &self.unlocked_shortcuts,
                    &self.destroyed_walls,
                    Some(self.time),
                )
                .is_none()
            {
                self.player.is_grounded = false;
                self.player.fall_start_y = Some(self.player.pos.y);
            }
        }
        if self.player.zone != old_zone {
            self.on_zone_entered(self.player.zone);
        }
        let loc = self.world.location_at(self.player.pos);
        if loc != self.current_location {
            self.current_location = loc;
            if let Some(l) = loc.and_then(|i| self.world.locations.get(i)) {
                if !self.save_data.visited_locations.iter().any(|v| v == l.name) {
                    self.save_data.visited_locations.push(l.name.to_string());
                    if self.world.open_world.is_some() {
                        self.audio.play(SoundEvent::LocationDiscovered, None);
                    }
                }
                let banner = if l.levels.1 > 1 {
                    format!("{}  [{}]", l.name, crate::game::balance::area_banner(l.levels, self.player.level))
                } else {
                    l.name.to_string()
                };
                self.zone_banner = Some((banner, 3.2));
            }
        }

        // Classic Souls molten lava hazard basin rapid DoT (jumping out grants a brief escape window)
        if let Some((ly, dps)) = self.world.lava_damage_at(self.player.pos) {
            self.player.lava_tick_timer += dt;
            while self.player.lava_tick_timer >= 0.25 {
                self.player.lava_tick_timer -= 0.25;
                let tick_dmg = dps * 0.25;
                if !self.debug.god_mode {
                    self.player.hp = (self.player.hp - tick_dmg).max(0.0);
                    self.player.hit_flash_timer = 0.14;
                }
                self.particles
                    .spawn_fire_patch(Vec3::new(self.player.pos.x, ly, self.player.pos.z), ly);
                outcomes.shake_intensity = outcomes.shake_intensity.max(0.14);
                outcomes.shake_duration = outcomes.shake_duration.max(0.15);
                outcomes.flash_tint = Some((Rgb::EMBER, 0.28));
                outcomes
                    .events
                    .push(format!("Scorched by molten lava (-{:.0} HP)", tick_dmg));
                if self.player.hp <= 0.0 {
                    outcomes.player_died = true;
                    break;
                }
            }
        } else {
            self.player.lava_tick_timer = 0.0;
        }

        // Stamina & poise regeneration
        if self.player.stamina_regen_delay > 0.0 {
            self.player.stamina_regen_delay = (self.player.stamina_regen_delay - dt).max(0.0);
        } else if !self.player.is_sprinting && self.player.can_act() {
            let rate = if self.player.is_guarding { 12.0 } else { 36.0 };
            self.player.stamina = (self.player.stamina + rate * dt).min(self.player.max_stamina);
        }
        if self.player.hit_flash_timer <= 0.0 && self.player.can_act() {
            self.player.poise = (self.player.poise + 18.0 * dt).min(self.player.max_poise);
        }

        // Rolling directly into a destroyable/illusory wall shatters it too (classic Souls!)
        if matches!(self.player.action, PlayerAction::Rolling { .. }) {
            self.try_shatter_nearby_walls(&mut outcomes);
        }

        // Tick active dungeon traps & smoke-spawning invading NPCs
        self.step_dungeon_traps(dt, &mut outcomes);
        self.step_invaders(dt, &mut outcomes);
        self.step_encounters(dt, &mut outcomes);

        // Emit Legendary Animated Cosmetic Cape particles (Fire, Water, Light, Magma, Black Hole!)
        let cape_origin = self.player.pos + Vec3::new(0.0, 0.95, 0.0) - self.player.forward() * 0.35;
        let cape_tick = ((self.time * 12.0) as u32) != (((self.time - dt).max(0.0) * 12.0) as u32);
        if cape_tick {
            use crate::game::armors::CapeId;
            match self.player.armor_loadout.cape {
                CapeId::ScorchedFire => self.particles.spawn_cape_fire(cape_origin, false),
                CapeId::MoltenMagma => self.particles.spawn_cape_fire(cape_origin, true),
                CapeId::TidalWater => self.particles.spawn_water_splash(cape_origin, 0.45),
                CapeId::RadiantLight => self.particles.spawn_ember(cape_origin, Rgb::FLASH_WHITE),
                CapeId::OblivionVoid => self.particles.spawn_void_motes(cape_origin),
                CapeId::SpectralShroud => self.particles.spawn_ember(cape_origin, Rgb::new(150, 225, 255)),
                CapeId::Stormcloud if (self.time * 3.7).sin() > 0.82 => {
                    self.particles.spawn_sparks(cape_origin, Rgb::new(170, 215, 255), 3)
                }
                CapeId::Bloodmoon => self.particles.spawn_ember(cape_origin, Rgb::new(255, 50, 60)),
                _ => {}
            }
        }

        // Snapshot alive enemies so newly killed enemies roll rarity-tiered Loot Drop Orbs!
        let alive_before: Vec<bool> = self.enemies.iter().map(|e| e.alive).collect();

        // Debug one-hit kills finish anything the player damaged this frame (before loot rolls).
        self.apply_debug_one_hit_kills(&mut outcomes);

        // Update enemies & AI FSM (debug "freeze enemies" skips them entirely)
        if !self.debug.freeze_enemies {
            self.step_enemies(dt, dt_ms, &mut outcomes);
        }
        self.update_lantern_levers(dt);
        self.update_body_lean(dt);

        // Glowing particle trails behind every arrow, bolt and spell
        projectile_fx::emit_trail_particles(&self.projectiles, &mut self.particles, self.time, dt);

        let active_mask = self.current_rt_mask();
        // Update flying 3D projectiles
        tick_projectiles(
            dt,
            &mut self.projectiles,
            &mut self.flashbangs,
            &mut self.fire_patches,
            &mut self.player,
            &mut self.enemies,
            &self.world,
            &self.unlocked_shortcuts,
            &mut self.defeated_bosses,
            &self.destroyed_walls,
            Some(&self.rt_scene),
            active_mask,
            &mut self.particles,
            &mut outcomes,
        );

        // (again for projectile / spell hits resolved above)
        self.apply_debug_one_hit_kills(&mut outcomes);

        // Spawn rarity-tiered 3D Loot Drop Orbs on every newly slain enemy (scaled by LCK Discovery!)
        let disc = self.player.item_discovery();
        for (idx, e) in self.enemies.iter().enumerate() {
            let was_alive = alive_before.get(idx).copied().unwrap_or(false);
            if was_alive && !e.alive {
                self.loot_roll_counter = self.loot_roll_counter.wrapping_add(1);
                let seed = self.loot_roll_counter ^ ((idx as u64) << 16) ^ (self.ticks_simulated << 3);
                if let Some((rarity, reward, label)) =
                    roll_enemy_loot_drop(e.archetype, e.zone, disc, seed)
                {
                    let drop_pos = e.pos + Vec3::new(0.0, 0.05, 0.0);
                    self.particles.spawn_sparks(drop_pos + Vec3::Y * 0.6, rarity.orb_color(), 14);
                    self.world_drops.push(WorldDrop {
                        pos: drop_pos,
                        zone: e.zone,
                        rarity,
                        reward,
                        label: label.clone(),
                        age_sec: 0.0,
                    });
                    outcomes.events.push(format!("Enemy dropped {}", label));
                }
            }
        }
        // Animate opened Treasure Chest lids & age WorldDrops
        for (i, &opened) in self.opened_chests.iter().enumerate() {
            if opened && i < self.world.chest_open_t.len() && self.world.chest_open_t[i] < 1.0 {
                self.world.chest_open_t[i] = (self.world.chest_open_t[i] + dt * 2.4).min(1.0);
            }
        }
        for d in &mut self.world_drops {
            d.age_sec += dt;
        }

        // Apply combat outcomes (hitstop, shake, flash, rumble, boss drop banner, death)
        self.apply_outcomes(outcomes);
        self.apply_debug_cheats();

        // Update nearest interactable prompt (Tombs, Shortcuts, Pickups, Chests & Loot Drops!)
        self.refresh_nearest_prompt();

        // Break lock-on gracefully if line-of-sight is obstructed for > 0.75s or distance > 28m
        if let Some(ti) = self.locked_target_idx {
            let p_eye = self.player.pos + Vec3::new(0.0, 1.45, 0.0);
            let e_pos = self.enemies[ti].pos;
            let e_eye = e_pos + Vec3::new(0.0, 1.15, 0.0);
            let dist = e_pos.distance(self.player.pos);
            if dist <= 28.0 && self.has_clear_los(p_eye, e_eye) {
                self.lock_los_lost_timer = 0.0;
            } else {
                self.lock_los_lost_timer += dt;
                if self.lock_los_lost_timer > 0.75 {
                    self.locked_target_idx = None;
                    self.lock_los_lost_timer = 0.0;
                }
            }
        } else {
            self.lock_los_lost_timer = 0.0;
        }

        // Update 3D orbital camera with spring-arm + BVH whisker collision
        let lock_pos = self.locked_target_idx.map(|i| self.enemies[i].pos);
        self.camera.update_with_rt(
            dt,
            input.camera_vec,
            self.player.pos,
            lock_pos,
            &self.world,
            &self.unlocked_shortcuts,
            &self.defeated_bosses,
            &self.destroyed_walls,
            Some(&self.rt_scene),
            active_mask,
            self.time,
        );
        // First-Person Bow/Crossbow Aiming: eye-level zoomed camera & exact 3D aim vector!
        let target_fov = if self.player.is_aiming_ranged {
            44.0_f32.to_radians()
        } else {
            62.0_f32.to_radians()
        };
        self.camera.fov_y_rad += (target_fov - self.camera.fov_y_rad) * (dt * 12.0).min(1.0);
        if self.player.is_aiming_ranged {
            let look_dir = Vec3::new(
                self.camera.yaw.sin() * self.camera.pitch.cos(),
                -self.camera.pitch.sin(),
                self.camera.yaw.cos() * self.camera.pitch.cos(),
            )
            .normalize_or_zero();
            self.player.aim_dir = Some(look_dir);
            self.player.yaw = self.camera.yaw;
            self.camera.clamped_dist = 0.0;
            self.camera.pos = self.player.pos + Vec3::new(0.0, 1.56, 0.0) + look_dir * 0.14;
            self.camera.target = self.camera.pos + look_dir * 8.0;
        }

        // Update 3D spatial audio listener, footsteps, monster voices, & environmental ambience
        self.update_audio_frame(dt);
    }

    fn update_audio_frame(&mut self, dt: f32) {
        let listener_pos = self.camera.pos;
        let listener_right = self.camera.right_xz();
        self.audio.update_listener(listener_pos, listener_right);

        // 1. Surface-aware footsteps, climb steps, and landings
        let surface = self.world.sample_surface_kind(
            self.player.pos,
            &self.unlocked_shortcuts,
            &self.destroyed_walls,
        );
        // Wet ground underfoot in the rain.
        let raining = self.rain_here() > 0.3 && self.rain_shelter < 0.5;
        let surface = match surface {
            SurfaceKind::Stone if raining => SurfaceKind::WetStone,
            SurfaceKind::Ash if raining => SurfaceKind::Grass,
            s => s,
        };
        let armor_weight = self.player.combined_armor_stats().weight;
        if !self.prev_grounded && self.player.is_grounded && !self.mounted {
            let impact = (self.player.land_squash * 1.4).clamp(0.45, 1.5);
            self.audio.play(SoundEvent::Land { surface, impact }, None);
        }
        self.prev_grounded = self.player.is_grounded;

        let step_half = (self.player.walk_phase / std::f32::consts::PI).floor() as i32;
        if self.player.is_grounded
            && self.player.is_moving
            && !self.mounted
            && !self.player.swimming
            && step_half != self.last_footstep_half
        {
            self.last_footstep_half = step_half;
            self.audio.play(
                SoundEvent::Footstep {
                    surface,
                    sprinting: self.player.is_sprinting,
                    armor_weight,
                },
                None,
            );
        }

        let climb_half = (self.player.climb_phase / std::f32::consts::PI).floor() as i32;
        if !matches!(self.player.climb_state, crate::game::player::PlayerClimbState::None)
            && climb_half != self.last_climb_half
        {
            self.last_climb_half = climb_half;
            let is_metal = matches!(
                self.player.zone,
                ZoneId::ClockworkSpire | ZoneId::BelfryApex | ZoneId::RustCloister | ZoneId::BlackironMines
            );
            self.audio.play(SoundEvent::ClimbStep { is_metal }, None);
        }

        // 1b. Horse hooves: trot two beats, gallop four.
        if self.mounted && self.horse_speed > 0.6 {
            let gallop = self.horse_speed > HORSE_TROT + 1.0;
            self.hoof_acc += dt * self.horse_speed * if gallop { 0.52 } else { 0.40 };
            if self.hoof_acc >= 1.0 {
                self.hoof_acc -= self.hoof_acc.floor();
                self.audio.play(SoundEvent::HorseHoof { gallop, surface }, None);
            }
        } else {
            self.hoof_acc = 0.0;
        }

        // 1c. Water: a splash on entering, strokes while swimming.
        if self.player.swimming && !self.prev_swimming {
            self.audio.play(SoundEvent::WaterSplash { big: self.player.vel_y < -6.0 }, None);
            self.emit_water_ripple(self.player.pos, 0.8);
        }
        self.prev_swimming = self.player.swimming;
        self.swim_stroke_cd -= dt;
        if self.player.swimming && self.player.is_moving && self.swim_stroke_cd <= 0.0 {
            self.swim_stroke_cd = 0.85;
            self.audio.play(SoundEvent::SwimStroke, None);
        }

        // 1d. Town bells toll the hours in the open world.
        self.step_town_bells(dt);

        // 2. Monster Attack Telegraph Voices & Periodic 3D Ambient Monster Noises
        if self.enemy_windup_voiced.len() != self.enemies.len() {
            self.enemy_windup_voiced.resize(self.enemies.len(), false);
        }
        let mut nearest_idle_enemy: Option<(f32, u8, Vec3)> = None;
        for (i, e) in self.enemies.iter().enumerate() {
            if !e.alive {
                self.enemy_windup_voiced[i] = false;
                continue;
            }
            let dist = e.pos.distance(self.player.pos);
            let in_windup = matches!(e.ai_state, crate::game::enemies::EnemyAiState::Windup { .. });
            if in_windup && !self.enemy_windup_voiced[i] {
                self.enemy_windup_voiced[i] = true;
                if dist < 32.0 {
                    self.audio.play(
                        SoundEvent::MonsterVoice {
                            archetype_id: e.archetype.audio_id(),
                            intent: MonsterVoiceIntent::Attack,
                        },
                        Some(e.pos),
                    );
                }
            } else if !in_windup {
                self.enemy_windup_voiced[i] = false;
            }
            if dist < 26.0 && nearest_idle_enemy.map_or(true, |(d, _, _)| dist < d) {
                nearest_idle_enemy = Some((dist, e.archetype.audio_id(), e.pos));
            }
        }
        // Footsteps of nearby monsters (heavy ones shake the ground).
        if self.enemy_step_half.len() != self.enemies.len() {
            self.enemy_step_half = self.enemies.iter().map(|e| (e.walk_phase / std::f32::consts::PI).floor() as i32).collect();
        }
        for (i, e) in self.enemies.iter().enumerate() {
            let half = (e.walk_phase / std::f32::consts::PI).floor() as i32;
            if half == self.enemy_step_half[i] {
                continue;
            }
            self.enemy_step_half[i] = half;
            if !e.alive || e.pos.distance_squared(self.player.pos) > 24.0 * 24.0 {
                continue;
            }
            let heavy = e.archetype.is_boss()
                || matches!(
                    e.archetype,
                    crate::game::enemies::EnemyArchetype::BlackIronKnight
                        | crate::game::enemies::EnemyArchetype::ForgeGolem
                        | crate::game::enemies::EnemyArchetype::ClockworkSentinel
                );
            self.audio.play(SoundEvent::EnemyStep { heavy }, Some(e.pos));
        }
        self.monster_idle_voice_cd -= dt;
        if self.monster_idle_voice_cd <= 0.0 {
            self.monster_idle_voice_cd = 3.2 + ((self.time * 1.73).sin().abs()) * 2.4;
            if let Some((_, aid, pos)) = nearest_idle_enemy {
                self.audio.play(
                    SoundEvent::MonsterVoice {
                        archetype_id: aid,
                        intent: MonsterVoiceIntent::Idle,
                    },
                    Some(pos),
                );
            }
        }

        // 3. Continuous 3D Environmental Ambience (Wind, Fires/Torches, Water, Cave Drips, Biome Drones, Charge)
        let zone = self.player.zone;
        let (wind_intensity, wind_pitch) = match zone {
            ZoneId::BelfryApex | ZoneId::OssuarySpan => (0.92, 0.85),
            ZoneId::AshenSanctuary | ZoneId::CanopyHollow | ZoneId::CalderaThrone => {
                (0.68, 0.58)
            }
            ZoneId::RustCloister | ZoneId::ClockworkSpire => (0.45, 0.50),
            _ if zone.is_outdoor() => (0.62, 0.55),
            _ => (0.20, 0.22), // eerie subterranean draft
        };

        // Nearest warm fire/torch/brazier light OR active fire patch
        let mut fire_prox = 0.0f32;
        let mut fire_pan = 0.0f32;
        for lt in &self.world.static_lights {
            let is_warm_fire = lt.color.r > 155 && lt.color.r > lt.color.b.saturating_add(45);
            if !is_warm_fire {
                continue;
            }
            let d = lt.pos.distance(listener_pos);
            if d < 18.0 {
                let p = (1.0 - d / 18.0).powi(2);
                if p > fire_prox {
                    fire_prox = p;
                    let dir = (lt.pos - listener_pos).normalize_or_zero();
                    fire_pan = dir.dot(listener_right).clamp(-1.0, 1.0);
                }
            }
        }
        for fp in &self.fire_patches {
            let d = fp.pos.distance(listener_pos);
            if d < 16.0 {
                let p = (1.0 - d / 16.0).powi(2) * 1.15;
                if p > fire_prox {
                    fire_prox = p.min(1.0);
                    let dir = (fp.pos - listener_pos).normalize_or_zero();
                    fire_pan = dir.dot(listener_right).clamp(-1.0, 1.0);
                }
            }
        }
        if matches!(zone, ZoneId::CalderaThrone) {
            fire_prox = fire_prox.max(0.55);
        }

        let in_water = self.world.water_height_at(self.player.pos).is_some();
        self.refresh_water_ambience(dt);
        let pan_of = |dir: Vec3| dir.normalize_or_zero().dot(listener_right).clamp(-1.0, 1.0);
        let (river_prox, river_dir) = self.river_ambience;
        let (sea_prox, sea_dir) = self.sea_ambience;
        let (water_proximity, water_pan) = if in_water {
            (0.85, 0.0)
        } else if matches!(zone, ZoneId::SunkenAqueduct | ZoneId::SunkenCathedral | ZoneId::AureliaSanctum) {
            (0.55, 0.0)
        } else {
            (river_prox * 0.6, pan_of(river_dir))
        };
        let cave_drip_rate = match zone {
            ZoneId::WeepingCatacombs
            | ZoneId::SunkenAqueduct
            | ZoneId::RootboundBarrow
            | ZoneId::BlackironMines
            | ZoneId::AshenUnderdark => 0.80,
            ZoneId::SunkenCathedral => 0.45,
            _ => 0.0,
        };
        let clockwork_intensity = match zone {
            ZoneId::ClockworkSpire => 0.85,
            ZoneId::BelfryApex => 0.55,
            _ => 0.0,
        };
        let forge_intensity = match zone {
            ZoneId::BlackironMines => 0.80,
            ZoneId::CalderaThrone => 0.65,
            _ => 0.0,
        };
        let cathedral_choir = match zone {
            ZoneId::SunkenCathedral => 0.72,
            ZoneId::AureliaSanctum => 0.95,
            _ => 0.0,
        };
        let void_hum = match zone {
            ZoneId::AshenUnderdark => 0.88,
            _ => 0.0,
        };
        // Open-world nature (birds by day, crickets and owls at night) away from roofs.
        let in_ow = self.world.ow_at(self.player.pos.x, self.player.pos.z).is_some();
        let nature = if in_ow && zone.is_outdoor() { 1.0 - self.rain_shelter } else { 0.0 };
        let day = self.daylight();

        let (charge_level, charge_is_magic) = match self.player.action {
            PlayerAction::Charging {
                elapsed_ms,
                max_charge_ms,
                is_magic,
                ..
            } => (
                (elapsed_ms as f32 / max_charge_ms.max(1) as f32).clamp(0.05, 1.0),
                is_magic,
            ),
            _ => (0.0, false),
        };

        self.audio.update_ambience(AmbienceState {
            wind_intensity,
            wind_pitch,
            fire_proximity: fire_prox,
            fire_pan,
            water_proximity,
            water_pan,
            cave_drip_rate,
            clockwork_intensity,
            forge_intensity,
            cathedral_choir,
            void_hum,
            charge_level,
            charge_is_magic,
            rain: self.rain_here() * (1.0 - 0.45 * self.rain_shelter),
            rain_indoor: self.rain_shelter,
            birds: nature * day * (1.0f32 - self.weather.rain).max(0.0) * if zone.is_snowy() || zone.is_volcanic() { 0.25 } else { 1.0 },
            crickets: nature * (1.0 - day) * (1.0f32 - self.weather.rain).max(0.0) * if zone.is_snowy() || zone.is_volcanic() { 0.0 } else { 1.0 },
            surf: sea_prox * (1.0 - 0.5 * self.rain_shelter),
            surf_pan: pan_of(sea_dir),
        });
    }

    /// Distance to the sea shore and to rivers / lakes around the player (open world).
    fn refresh_water_ambience(&mut self, dt: f32) {
        self.water_ambience_timer -= dt;
        if self.water_ambience_timer > 0.0 {
            return;
        }
        self.water_ambience_timer = 0.4;
        self.sea_ambience.0 = 0.0;
        self.river_ambience.0 = 0.0;
        let Some(ow) = self.world.open_world.clone() else { return };
        let p = self.player.pos;
        if self.world.ow_at(p.x, p.z).is_none() {
            return;
        }
        use crate::game::open_world::WaterKind;
        for ring in [8.0f32, 22.0, 45.0, 80.0] {
            for k in 0..12 {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                let dir = Vec3::new(a.cos(), 0.0, a.sin());
                let q = p + dir * ring;
                if let Some((_, kind)) = ow.water_surface_at(q.x, q.z) {
                    let (slot, reach) = match kind {
                        WaterKind::Sea => (&mut self.sea_ambience, 90.0),
                        WaterKind::River | WaterKind::Lake => (&mut self.river_ambience, 50.0),
                        _ => continue,
                    };
                    let prox = (1.0 - ring / reach).clamp(0.0, 1.0);
                    if prox > slot.0 {
                        *slot = (prox, dir);
                    }
                }
            }
        }
    }

    /// Bells of the open-world towns ring the hours (once per hour, up to 12 tolls).
    fn step_town_bells(&mut self, dt: f32) {
        let hour = self.time_of_day.floor() as i32;
        if self.prev_hour < 0 {
            self.prev_hour = hour;
        }
        if hour != self.prev_hour {
            self.prev_hour = hour;
            if self.world.open_world.is_some() && self.app_state == AppState::Playing {
                let p = self.player.pos;
                let mut best = f32::MAX;
                for t in crate::game::world_regions::TOWNS {
                    if let Some(l) = self.world.locations.iter().find(|l| l.name == t.name) {
                        let c = (l.min + l.max) * 0.5;
                        best = best.min(Vec3::new(c.x - p.x, 0.0, c.z - p.z).length());
                    }
                }
                if best < 320.0 {
                    let tolls = ((hour + 11) % 12 + 1) as u32;
                    self.bell = (tolls, 0.0, best > 70.0);
                }
            }
        }
        if self.bell.0 > 0 {
            self.bell.1 -= dt;
            if self.bell.1 <= 0.0 {
                self.bell.0 -= 1;
                self.bell.1 = 2.3;
                self.audio.play(SoundEvent::HourBell { distant: self.bell.2 }, None);
            }
        }
    }

    pub fn on_zone_entered(&mut self, zone: ZoneId) {
        let (min_lv, max_lv) = zone.recommended_level();
        let banner = if max_lv > 1 {
            format!("{}  [LV {}-{}]", zone.display_name(), min_lv, max_lv)
        } else {
            zone.display_name().to_string()
        };
        self.zone_banner = Some((banner, 3.2));
        self.active_boss_idx = match zone {
            ZoneId::CryptSanctum if !self.defeated_bosses[0] => Some(0),
            ZoneId::OssuarySpan if !self.defeated_bosses[1] => Some(1),
            ZoneId::AltarOfAsh if !self.defeated_bosses[2] => Some(2),
            ZoneId::CalderaThrone if !self.defeated_bosses[3] => Some(3),
            ZoneId::BelfryApex if !self.defeated_bosses[4] => Some(4),
            ZoneId::AureliaSanctum if !self.defeated_bosses[5] => Some(5),
            ZoneId::PassFortKeep if !self.defeated_bosses[6] => Some(6),
            _ => None,
        };
    }

    /// Checks whether a melee strike, jump slam, or dodge roll shatters an adjacent destroyable wall.
    pub fn try_shatter_nearby_walls(&mut self, out: &mut CombatOutcomes) -> bool {
        let mut shattered_any = false;
        let ppos = self.player.pos + Vec3::new(0.0, 1.0, 0.0);
        for dw in &self.world.destroyable_walls {
            if self.destroyed_walls[dw.index] || dw.zone != self.player.zone {
                continue;
            }
            if ppos.distance(dw.center) <= dw.radius + 1.25 {
                self.destroyed_walls[dw.index] = true;
                shattered_any = true;
                self.particles.spawn_stone_debris(dw.center, 40);
                self.camera.add_shake(0.28, 0.32);
                out.add_rumble(RumbleKind::HeavyHit);
                self.last_interaction_message = format!("Shattered {}!", dw.hint);
                self.zone_banner = Some(("=== ILLUSORY WALL SHATTERED ===".to_string(), 2.8));
                out.events.push(format!("Destroyed wall {}: {}", dw.index, dw.hint));
            }
        }
        if shattered_any {
            self.auto_save();
        }
        shattered_any
    }

    /// Evaluates active dungeon traps (Floor Spikes, Pendulum Blades, Lava Jets, Dart Slits, etc.)
    /// with universal i-frame immunity, per-trap cooldowns, physical darts, armor/bleed scaling, and spatial SFX.
    fn step_dungeon_traps(&mut self, dt: f32, out: &mut CombatOutcomes) {
        if self.trap_hit_cooldown > 0.0 {
            self.trap_hit_cooldown = (self.trap_hit_cooldown - dt).max(0.0);
        }
        if self.trap_states.len() != self.world.traps.len() {
            self.trap_states
                .resize(self.world.traps.len(), TrapRuntimeState::default());
        }
        for st in &mut self.trap_states {
            st.hit_cooldown = (st.hit_cooldown - dt).max(0.0);
            st.trigger_cooldown = (st.trigger_cooldown - dt).max(0.0);
        }
        if self.player.hp <= 0.0 {
            return;
        }
        let global_invuln = self.player.iframe_timer > 0.0 || self.trap_hit_cooldown > 0.0;
        let traps = self.world.traps.clone();
        let mut trap_enemy_hits: Vec<(Vec3, f32, f32, f32)> = Vec::new();
        for tr in &traps {
            if tr.zone != self.player.zone {
                continue;
            }
            if self.trap_states.get(tr.id).map_or(false, |s| s.disabled) {
                continue;
            }
            let st_hit_cd = self
                .trap_states
                .get(tr.id)
                .map_or(0.0, |s| s.hit_cooldown);
            let st_trig_cd = self
                .trap_states
                .get(tr.id)
                .map_or(0.0, |s| s.trigger_cooldown);
            let prev_active = self
                .trap_states
                .get(tr.id)
                .map_or(false, |s| s.prev_active);
            let invuln = global_invuln || st_hit_cd > 0.0;
            let near_player = (tr.pos - self.player.pos).length_squared() <= 24.0 * 24.0;
            let cycle = ((self.time + tr.phase_offset) / tr.period).fract();
            let mut active_now = false;
            match tr.kind {
                TrapKind::FloorSpikes => {
                    active_now = cycle >= 0.14 && cycle <= 0.54;
                    if active_now {
                        if !prev_active && near_player {
                            out.add_sound(SoundEvent::TrapSpikeSnap, Some(tr.pos));
                        }
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        // Players can jump cleanly OVER active floor spikes!
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 0.85 {
                            self.apply_trap_hit(tr.damage, 30.0, false, tr.id, "Impaled by Floor Spike Trap!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage * 0.9, 1.0));
                    }
                }
                TrapKind::PendulumBlade => {
                    let swing = (cycle * std::f32::consts::TAU).sin() * 4.6;
                    active_now = swing.abs() < 1.3;
                    if active_now && !prev_active && near_player {
                        out.add_sound(SoundEvent::TrapBladeWhoosh, Some(tr.pos));
                    }
                    let bob_pos = if tr.axis_z {
                        tr.pos + Vec3::new(0.0, 1.0, swing)
                    } else {
                        tr.pos + Vec3::new(swing, 1.0, 0.0)
                    };
                    let dist = (self.player.pos + Vec3::Y - bob_pos).length();
                    if !invuln && dist <= 1.38 {
                        self.apply_trap_hit(tr.damage, 22.0, false, tr.id, "Struck by Iron Pendulum Blade!", out);
                    }
                    trap_enemy_hits.push((bob_pos, 1.45, tr.damage * 1.15, 2.5));
                }
                TrapKind::CrushingBlock => {
                    active_now = cycle >= 0.22 && cycle <= 0.48;
                    if active_now {
                        if !prev_active && near_player {
                            self.camera.add_shake(0.18, 0.22);
                            self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 0.2, 0.0), Rgb::ASH, 14);
                            out.add_sound(SoundEvent::TrapCrushSlam, Some(tr.pos));
                        }
                        let hw = tr.radius.clamp(1.2, 2.8);
                        let dx = (self.player.pos.x - tr.pos.x).abs();
                        let dz = (self.player.pos.z - tr.pos.z).abs();
                        if !invuln
                            && dx <= hw
                            && dz <= hw
                            && self.player.pos.y < tr.pos.y + 2.4
                        {
                            self.apply_trap_hit(tr.damage, 0.0, false, tr.id, "Crushed by Falling Iron Monolith!", out);
                        }
                        trap_enemy_hits.push((tr.pos, hw + 0.2, tr.damage * 1.3, 2.5));
                    }
                }
                TrapKind::SawbladeTrack => {
                    let half_span = (tr.radius * 2.2).clamp(2.6, 7.5);
                    let slide = (cycle * std::f32::consts::TAU).sin() * half_span;
                    active_now = slide.abs() < 1.5;
                    if active_now && !prev_active && near_player {
                        out.add_sound(SoundEvent::TrapBladeWhoosh, Some(tr.pos));
                    }
                    let saw_pos = if tr.axis_z {
                        tr.pos + Vec3::new(0.0, 0.55, slide)
                    } else {
                        tr.pos + Vec3::new(slide, 0.55, 0.0)
                    };
                    if (self.time * 24.0).fract() < 0.25 && self.player.pos.distance(saw_pos) < 22.0 {
                        self.particles.spawn_sparks(saw_pos, Rgb::EMBER, 3);
                    }
                    let d_xz = Vec3::new(self.player.pos.x - saw_pos.x, 0.0, self.player.pos.z - saw_pos.z).length();
                    // Players can jump cleanly OVER the racing floor buzzsaw!
                    if !invuln && d_xz <= 1.15 && self.player.pos.y < tr.pos.y + 1.15 {
                        self.apply_trap_hit(tr.damage, 38.0, false, tr.id, "Sliced by Spinning Sawblade Track!", out);
                    }
                    trap_enemy_hits.push((saw_pos, 1.25, tr.damage, 1.5));
                }
                TrapKind::LavaJet => {
                    active_now = cycle < 0.34;
                    if active_now {
                        if !prev_active && near_player {
                            out.add_sound(SoundEvent::TrapFireVent, Some(tr.pos));
                        }
                        self.particles.spawn_ember(tr.pos + Vec3::new(0.0, 0.6, 0.0), Rgb::EMBER);
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 3.2 {
                            self.apply_trap_hit(tr.damage, 0.0, true, tr.id, "Scorched by Volcanic Lava Jet!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage * 1.1, 3.2));
                    } else if cycle > 0.80 && (self.time * 12.0).fract() < 0.3 {
                        self.particles.spawn_ember(tr.pos + Vec3::new(0.0, 0.3, 0.0), Rgb::EMBER);
                    }
                }
                TrapKind::FrostGeyser => {
                    active_now = cycle < 0.36;
                    if active_now {
                        if !prev_active && near_player {
                            out.add_sound(SoundEvent::TrapPoisonHiss, Some(tr.pos));
                        }
                        self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 1.2, 0.0), Rgb::new(150, 225, 255), 5);
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 3.0 {
                            self.player.stamina = (self.player.stamina - 24.0).max(0.0);
                            self.apply_trap_hit(tr.damage, 0.0, true, tr.id, "Frozen by Glacial Frost Geyser!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage, 3.0));
                    } else if cycle > 0.80 && (self.time * 12.0).fract() < 0.3 {
                        self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 0.3, 0.0), Rgb::new(135, 215, 255), 2);
                    }
                }
                TrapKind::PoisonVent => {
                    active_now = cycle < 0.52;
                    if active_now {
                        if !prev_active && near_player {
                            out.add_sound(SoundEvent::TrapPoisonHiss, Some(tr.pos));
                        }
                        if (self.time * 10.0).fract() < 0.35 {
                            self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 0.7, 0.0), Rgb::new(82, 210, 74), 4);
                        }
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 2.2 {
                            self.player.stamina = (self.player.stamina - 16.0).max(0.0);
                            self.apply_trap_hit(tr.damage, 0.0, true, tr.id, "Choked by Toxic Poison Vent!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage * 0.7, 2.2));
                    } else if cycle > 0.80 && (self.time * 10.0).fract() < 0.28 {
                        self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 0.25, 0.0), Rgb::new(82, 210, 74), 2);
                    }
                }
                TrapKind::DartSlit => {
                    let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                    let stepped_plate = d_xz <= tr.radius.max(1.35)
                        && (self.player.pos.y - tr.pos.y).abs() < 0.55
                        && self.player.is_grounded;
                    let enemy_on_plate = self.enemies.iter().any(|e| {
                        e.alive
                            && !e.archetype.is_boss()
                            && e.zone == tr.zone
                            && Vec3::new(e.pos.x - tr.pos.x, 0.0, e.pos.z - tr.pos.z).length() <= tr.radius.max(1.35)
                            && (e.pos.y - tr.pos.y).abs() < 0.8
                    });
                    if (stepped_plate || enemy_on_plate) && st_trig_cd <= 0.0 {
                        if let Some(st) = self.trap_states.get_mut(tr.id) {
                            st.trigger_cooldown = 1.25;
                        }
                        if near_player {
                            out.add_sound(SoundEvent::TrapDartFire, Some(tr.pos));
                        }
                        if stepped_plate {
                            self.last_interaction_message = "Pressure Plate triggered Dart Volley!".to_string();
                        }
                        let origin = if tr.axis_z {
                            tr.pos + Vec3::new(0.0, 1.15, -5.0)
                        } else {
                            tr.pos + Vec3::new(-5.0, 1.15, 0.0)
                        };
                        let base_dir = if tr.axis_z { Vec3::Z } else { Vec3::X };
                        let side = Vec3::new(-base_dir.z, 0.0, base_dir.x);
                        for &spread in &[-0.08f32, 0.0, 0.08] {
                            let dir = (base_dir + side * spread).normalize_or_zero();
                            self.projectiles.push(Projectile3D {
                                kind: ProjectileKind::TrapDart,
                                pos: origin,
                                vel: dir * 18.0,
                                gravity: 0.0,
                                damage: tr.damage * 0.55,
                                poise_damage: 12.0,
                                damage_type: DamageType::Thrust,
                                element: ElementKind::Physical,
                                color: Rgb::IRON,
                                life: 0.9,
                                from_player: false,
                                zone: tr.zone,
                            });
                        }
                        if enemy_on_plate {
                            trap_enemy_hits.push((tr.pos, tr.radius + 0.4, tr.damage * 0.9, 2.0));
                        }
                    }
                }
                TrapKind::RollingBoulder => {
                    let travel = ((cycle * 2.0 - 1.0) * tr.radius).clamp(-tr.radius, tr.radius);
                    let mut bpos = if tr.axis_z {
                        tr.pos + Vec3::new(0.0, 0.85, travel)
                    } else {
                        tr.pos + Vec3::new(travel, 0.85, 0.0)
                    };
                    if let Some((gy, _, _, _, _, _)) = self.world.sample_ground_normal_range(
                        bpos.x,
                        tr.pos.y,
                        bpos.z,
                        -(tr.radius * 0.85 + 2.6),
                        tr.radius * 0.85 + 1.5,
                        &self.unlocked_shortcuts,
                        &self.destroyed_walls,
                        None,
                    ) {
                        bpos.y = gy + 0.85;
                    }
                    active_now = true;
                    if near_player && st_trig_cd <= 0.0 {
                        if let Some(st) = self.trap_states.get_mut(tr.id) {
                            st.trigger_cooldown = 1.2;
                        }
                        out.add_sound(SoundEvent::TrapBoulderRoll, Some(bpos));
                    }
                    let d_xz = Vec3::new(self.player.pos.x - bpos.x, 0.0, self.player.pos.z - bpos.z).length();
                    if !invuln && d_xz < 1.15 && (self.player.pos.y + 0.85 - bpos.y).abs() < 1.35 {
                        self.apply_trap_hit(tr.damage, 42.0, false, tr.id, "Crushed by Rolling Boulder!", out);
                    }
                    trap_enemy_hits.push((bpos, 1.2, tr.damage * 0.85, 1.8));
                }
                TrapKind::FlameSweeper => {
                    active_now = true;
                    if near_player && st_trig_cd <= 0.0 {
                        if let Some(st) = self.trap_states.get_mut(tr.id) {
                            st.trigger_cooldown = 1.1;
                        }
                        out.add_sound(SoundEvent::TrapFireVent, Some(tr.pos));
                    }
                    let ang = self.time * (std::f32::consts::TAU / tr.period.max(1.2)) + tr.phase_offset;
                    let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                    let rel = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z);
                    let proj = rel.dot(dir);
                    if proj > 0.25 && proj <= tr.radius + 0.3 {
                        let perp = (rel - dir * proj).length();
                        // Jumpable! Jumping > 0.85m cleanly clears the rotating fire beam
                        if !invuln && perp < 0.52 && (self.player.pos.y - tr.pos.y) < 0.85 && (self.player.pos.y - tr.pos.y) > -0.5 {
                            self.apply_trap_hit(tr.damage, 16.0, true, tr.id, "Scorched by Rotating Flame Sweeper!", out);
                        }
                    }
                }
                TrapKind::DropCageTrap => {
                    active_now = cycle >= 0.25 && cycle <= 0.55;
                    if active_now {
                        if !prev_active && near_player {
                            out.add_sound(SoundEvent::TrapCageDrop, Some(tr.pos));
                        }
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz < 1.15 && (self.player.pos.y - tr.pos.y).abs() < 1.8 {
                            self.apply_trap_hit(tr.damage, 38.0, false, tr.id, "Slammed by Ceiling Drop-Cage!", out);
                        }
                        trap_enemy_hits.push((tr.pos, 1.2, tr.damage * 0.8, 2.0));
                    }
                }
                TrapKind::TripwireArrowVolley => {
                    let rel = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z);
                    let (along, across) = if tr.axis_z { (rel.z.abs(), rel.x.abs()) } else { (rel.x.abs(), rel.z.abs()) };
                    // Jumpable! Jumping > 0.55m clears the low tripwire!
                    let snapped = !invuln
                        && along <= tr.radius
                        && across < 0.45
                        && (self.player.pos.y - tr.pos.y) < 0.55
                        && (self.player.pos.y - tr.pos.y) > -0.4;
                    if snapped && st_trig_cd <= 0.0 {
                        if let Some(st) = self.trap_states.get_mut(tr.id) {
                            st.trigger_cooldown = 1.4;
                        }
                        if near_player {
                            out.add_sound(SoundEvent::TrapDartFire, Some(tr.pos));
                        }
                        self.last_interaction_message = "Snapped Tripwire Arrow Volley!".to_string();
                        let origin = if tr.axis_z {
                            tr.pos + Vec3::new(-4.5, 0.95, 0.0)
                        } else {
                            tr.pos + Vec3::new(0.0, 0.95, -4.5)
                        };
                        let base_dir = if tr.axis_z { Vec3::X } else { Vec3::Z };
                        let side = Vec3::new(-base_dir.z, 0.0, base_dir.x);
                        for &spread in &[-0.08f32, 0.0, 0.08] {
                            let dir = (base_dir + side * spread).normalize_or_zero();
                            self.projectiles.push(Projectile3D {
                                kind: ProjectileKind::TrapDart,
                                pos: origin,
                                vel: dir * 20.0,
                                gravity: 0.0,
                                damage: tr.damage * 0.72,
                                poise_damage: 14.0,
                                damage_type: DamageType::Thrust,
                                element: ElementKind::Physical,
                                color: Rgb::IRON,
                                life: 0.85,
                                from_player: false,
                                zone: tr.zone,
                            });
                        }
                    }
                }
            }
            if let Some(st) = self.trap_states.get_mut(tr.id) {
                st.prev_active = active_now;
            }
        }

        // Step crumbling floors (shudder debris -> collapse -> drops player if still standing!)
        let (shudders, collapses) = self.world.step_crumbling_floors(
            dt,
            self.player.pos,
            self.player.is_grounded,
        );
        for p in shudders {
            self.particles.spawn_stone_debris(p, 8);
            out.add_sound(SoundEvent::TrapCrumbleCrack, Some(p));
            self.last_interaction_message = "The floor shudders beneath your feet!".to_string();
        }
        for p in collapses {
            self.particles.spawn_stone_debris(p, 20);
            out.add_sound(SoundEvent::WallShatter, Some(p));
            if self.player.is_grounded && (self.player.pos - p).length() < 3.2 {
                self.player.is_grounded = false;
                self.player.vel_y = -0.8;
            }
        }

        // Emergent Souls-like combat: luring standard enemies into active dungeon traps damages & staggers them!
        if !trap_enemy_hits.is_empty() && (self.time * 4.0).fract() < dt * 4.0 {
            for e in &mut self.enemies {
                if !e.alive || e.archetype.is_boss() || e.zone != self.player.zone {
                    continue;
                }
                for &(tpos, trad, tdmg, th) in &trap_enemy_hits {
                    let d_xz = Vec3::new(e.pos.x - tpos.x, 0.0, e.pos.z - tpos.z).length();
                    if d_xz <= trad + 0.55 && (e.pos.y - tpos.y).abs() <= th {
                        e.hp = (e.hp - tdmg).max(0.0);
                        e.hit_flash_timer = 0.2;
                        self.particles.spawn_blood_burst(e.pos + Vec3::Y, e.pos.y, 10, false);
                        if e.hp <= 0.0 {
                            e.alive = false;
                            self.player.ash = self.player.ash.saturating_add(e.ash_reward);
                            out.events.push(format!("{} slain by Dungeon Trap (+{} Ash)", e.archetype.code_name(), e.ash_reward));
                        }
                        break;
                    }
                }
            }
        }
    }

    fn apply_trap_hit(
        &mut self,
        dmg: f32,
        bleed: f32,
        is_elem: bool,
        trap_idx: usize,
        msg: &str,
        out: &mut CombatOutcomes,
    ) {
        self.trap_hit_cooldown = 0.50;
        if let Some(st) = self.trap_states.get_mut(trap_idx) {
            st.hit_cooldown = 0.95;
        }
        let armor = self.player.combined_armor_stats();
        let mit = if is_elem { armor.elem_def } else { armor.phys_def };
        let eff = (dmg * (1.0 - mit)).max(4.0);
        self.player.hp = (self.player.hp - eff).max(0.0);
        self.player.hit_flash_timer = 0.25;
        if bleed > 0.0 {
            self.player.bleed_buildup += bleed * (1.0 - armor.bleed_res);
            if self.player.bleed_buildup >= 100.0 {
                self.player.bleed_buildup = 0.0;
                self.player.hp = (self.player.hp - self.player.max_hp * 0.18).max(0.0);
                out.events.push("Player suffered Bleed hemorrhage".to_string());
            }
        }
        self.particles.spawn_blood_burst(self.player.pos + Vec3::Y, self.player.pos.y, 12, true);
        self.camera.add_shake(0.24, 0.25);
        out.add_rumble(RumbleKind::PlayerDamaged);
        out.add_sound(SoundEvent::PlayerHurt { heavy: dmg >= 40.0 }, None);
        self.last_interaction_message = msg.to_string();
        if self.player.hp <= 0.0 {
            out.player_died = true;
            out.add_rumble(RumbleKind::Death);
        }
    }

    /// Removes the enemies matching `drop`, keeping the lock-on on the same enemy.
    fn remove_enemies(&mut self, drop: impl Fn(&Enemy) -> bool) {
        let locked = self.locked_target_idx.and_then(|i| self.enemies.get(i)).map(|e| e.id.clone());
        self.enemies.retain(|e| !drop(e));
        self.locked_target_idx = locked.and_then(|id| self.enemies.iter().position(|e| e.id == id));
    }

    /// Clears the on-demand encounters (Legends and ambushers) when the player rests or
    /// dies: they come back when the player next passes by.
    fn clear_encounters(&mut self) {
        self.remove_enemies(|e| crate::game::world_legends::is_encounter_enemy(e) && (e.alive || e.legend_idx.is_none()));
        for a in &mut self.ambush_cooldown {
            *a = a.min(30.0);
        }
    }

    /// Open-world encounters: Legends rise near their haunts when their hour comes (and
    /// are remembered once slain), and brigands spring ambushes along the roads.
    fn step_encounters(&mut self, dt: f32, out: &mut CombatOutcomes) {
        use crate::game::world_legends as wl;
        for c in &mut self.ambush_cooldown {
            *c = (*c - dt).max(0.0);
        }
        // Felled Legends: remember them and hand over their treasure.
        let felled: Vec<usize> = self
            .enemies
            .iter()
            .filter_map(|e| e.legend_idx.filter(|&i| !e.alive && !self.save_data.slain_legends.contains(&(i as u32))))
            .collect();
        for i in felled {
            self.save_data.slain_legends.push(i as u32);
            let l = &wl::LEGENDS[i];
            let mut msg = format!("Legend felled: {}! {}", l.name, self.grant_loot_reward(l.reward));
            if let Some(bonus) = l.bonus {
                msg.push_str(&format!(" + {}", self.grant_loot_reward(bonus)));
            }
            self.boss_banner = Some((format!("=== LEGEND FELLED: {} ===", l.name.to_uppercase()), 4.5));
            self.screen_flash_tint = Rgb::GOLD;
            self.screen_flash_strength = 0.35;
            self.audio.play(SoundEvent::LocationDiscovered, None);
            self.last_interaction_message = msg.clone();
            out.events.push(msg);
            self.auto_save();
        }
        let in_ow = self.world.open_world.is_some() && self.world.ow_at(self.player.pos.x, self.player.pos.z).is_some();
        if !in_ow || self.player.hp <= 0.0 {
            return;
        }
        let pos = self.player.pos;
        let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
        let (hour, storm) = (self.time_of_day, self.weather.storm);
        for (i, l) in wl::LEGENDS.iter().enumerate() {
            if self.save_data.slain_legends.contains(&(i as u32)) {
                continue;
            }
            let spot = wl::legend_spots()[i];
            let d = flat(spot, pos);
            let active = wl::legend_active(l.time, hour, storm);
            match self.enemies.iter().position(|e| e.legend_idx == Some(i)) {
                None if active && d < 80.0 => {
                    let pack = wl::spawn_legend(i);
                    self.enemies.extend(pack);
                    self.legend_announced[i] = false;
                }
                Some(k) => {
                    let (alive, epos, alerted) = (self.enemies[k].alive, self.enemies[k].pos, self.enemies[k].brain.alerted);
                    let engaged = alerted && flat(epos, pos) < 60.0;
                    if alive && (d > 180.0 || (!active && !engaged && d > 40.0)) {
                        let tag = format!("LegendEscort_{i}_");
                        self.remove_enemies(|e| e.legend_idx == Some(i) || e.id.starts_with(&tag));
                        continue;
                    }
                    if alive && !self.legend_announced[i] && flat(epos, pos) < 32.0 {
                        self.legend_announced[i] = true;
                        self.boss_banner = Some((format!("=== LEGEND: {} ===", l.name.to_uppercase()), 3.5));
                        self.audio.play(SoundEvent::FogGateWhoosh, Some(epos));
                        self.camera.add_shake(0.18, 0.3);
                        out.events.push(format!("A Legend appears: {}", l.name));
                    }
                }
                _ => {}
            }
        }
        // Ambushes along the roads.
        let night = !(6.0..19.5).contains(&hour);
        for (i, a) in wl::AMBUSHES.iter().enumerate() {
            if self.ambush_cooldown[i] > 0.0 || (a.night_only && !night) {
                continue;
            }
            let spot = wl::ambush_spots()[i];
            if flat(spot, pos) > 9.0 || (pos.y - spot.y).abs() > 8.0 {
                continue;
            }
            self.ambush_cooldown[i] = 900.0;
            let tag = format!("Ambush_{i}_");
            self.remove_enemies(|e| e.id.starts_with(&tag));
            let foes = wl::spawn_ambush(i, pos, (self.time * 10.0) as u32);
            for f in &foes {
                self.particles.spawn_stone_debris(f.pos + Vec3::Y * 0.3, 8);
            }
            self.enemies.extend(foes);
            self.boss_banner = Some(("=== AMBUSH! ===".to_string(), 2.4));
            self.last_interaction_message = format!("{}: brigands burst from hiding!", a.name);
            self.camera.add_shake(0.2, 0.25);
            self.audio.play(SoundEvent::FogGateWhoosh, None);
            out.events.push(format!("Ambushed at {}", a.name));
        }
    }

    /// Triggers & manifests 8 Dark Spirit Invading NPCs out of swirling dark smoke vortexes!
    fn step_invaders(&mut self, dt: f32, out: &mut CombatOutcomes) {
        // 1. Check if any undefeated invader is triggered in the current zone
        if self.pending_invader.is_none() {
            for trig in INVADER_TRIGGERS {
                if self.defeated_invaders[trig.index] || trig.zone != self.player.zone {
                    continue;
                }
                let already_active = self.enemies.iter().any(|e| e.invader_idx == Some(trig.index));
                if !already_active && self.player.pos.distance(trig.spawn_pos) <= 16.0 {
                    self.pending_invader = Some(PendingInvader {
                        index: trig.index,
                        timer: 1.8,
                        pos: trig.spawn_pos,
                        zone: trig.zone,
                    });
                    self.boss_banner = Some((format!("=== INVADED BY DARK SPIRIT: {} ===", trig.name), 3.6));
                    self.screen_flash_tint = Rgb::BLOOD;
                    self.screen_flash_strength = 0.35;
                    out.add_rumble(RumbleKind::BossShockwave);
                    out.events.push(format!("Invaded by Dark Spirit {}", trig.name));
                    break;
                }
            }
        }

        // 2. Drive active smoke-vortex manifestation -> spawn Invader NPC!
        if let Some(mut pend) = self.pending_invader {
            pend.timer -= dt;
            self.particles.spawn_invader_smoke_vortex(pend.pos, self.time);
            if pend.timer <= 0.0 {
                let trig = INVADER_TRIGGERS[pend.index];
                self.enemies.push(Enemy::spawn_invader(trig));
                self.particles.spawn_shockwave_ring(pend.pos, 3.2, Rgb::BLOOD, 24);
                self.camera.add_shake(0.28, 0.32);
                self.pending_invader = None;
            } else {
                self.pending_invader = Some(pend);
            }
        }

        // 3. Invader AI heals once at <35% HP & records permanent defeat when slain!
        //    Also records permanent death for provoked hostile NPCs (they NEVER respawn!).
        let mut need_save = false;
        let mut npc_death_drops: Vec<(usize, LootReward)> = Vec::new();
        for e in &mut self.enemies {
            if let Some(inv_idx) = e.invader_idx {
                if !e.alive && !self.defeated_invaders[inv_idx] {
                    self.defeated_invaders[inv_idx] = true;
                    need_save = true;
                    let name = INVADER_TRIGGERS[inv_idx].name;
                    self.boss_banner = Some((format!("=== DARK SPIRIT {} VANQUISHED ===", name), 3.4));
                    self.last_interaction_message = format!("Banished Dark Spirit {}!", name);
                    out.events.push(format!("Defeated Dark Spirit {}", name));
                }
            }
            if let Some(nid) = e.source_npc_id {
                if !e.alive && !self.npc_dead[nid] {
                    self.npc_dead[nid] = true;
                    self.npc_hostile[nid] = false;
                    self.world.npc_hidden[nid] = true;
                    need_save = true;
                    if let Some(npc) = self.world.npcs.get(nid) {
                        let msg = format!("{} has fallen permanently.", npc.name);
                        self.last_interaction_message = msg.clone();
                        out.events.push(msg);
                        npc_death_drops.push((nid, npc.death_drop));
                    }
                }
            }
        }
        for (_, reward) in npc_death_drops {
            let desc = self.grant_loot_reward(reward);
            out.events.push(format!("Claimed from fallen NPC: {}", desc));
        }
        if need_save {
            self.auto_save();
        }
    }

    /// Applies a player strike to a friendly physical NPC:
    /// Hits 1–3 trigger spoken warning barks; > 3 hits turns the NPC permanently hostile!
    pub fn hit_npc(&mut self, nid: usize, out: &mut CombatOutcomes) {
        if nid >= NPC_COUNT || self.npc_dead[nid] || self.npc_hostile[nid] {
            return;
        }
        let npc = self.world.npcs[nid].clone();
        self.npc_hits[nid] = self.npc_hits[nid].saturating_add(1);
        let hits = self.npc_hits[nid];
        self.particles.spawn_blood_burst(npc.pos + Vec3::Y, npc.pos.y, 10, false);
        if hits <= 3 {
            let bark = match hits {
                1 => format!("{}: \"Hold your steel, wanderer!\" ({}/3 warnings)", npc.name, hits),
                2 => format!("{}: \"Strike me again and we are enemies!\" ({}/3 warnings)", npc.name, hits),
                _ => format!("{}: \"Final warning! One more blow and I fight!\" (3/3 warnings)", npc.name),
            };
            self.last_interaction_message = bark.clone();
            out.events.push(bark);
        } else {
            self.npc_hostile[nid] = true;
            self.world.npc_hidden[nid] = true;
            let hostile = Enemy::spawn_hostile_npc(&npc);
            self.enemies.push(hostile);
            let msg = format!("{} has turned HOSTILE!", npc.name);
            self.boss_banner = Some((format!("=== {} TURNED HOSTILE ===", npc.name.to_uppercase()), 2.8));
            self.last_interaction_message = msg.clone();
            out.events.push(msg);
        }
        self.auto_save();
    }

    /// Checks whether the player's current melee swing / jump slam struck a nearby friendly NPC.
    pub fn try_hit_nearby_npcs(&mut self, out: &mut CombatOutcomes) {
        let reach = self.player.active_weapon().stats().range + 0.75;
        let fwd = Vec3::new(self.player.yaw.sin(), 0.0, self.player.yaw.cos());
        let mut hit_ids = Vec::new();
        for npc in &self.world.npcs {
            if self.npc_dead[npc.id] || self.npc_hostile[npc.id] || npc.zone != self.player.zone {
                continue;
            }
            let diff = npc.pos - self.player.pos;
            let dist = Vec3::new(diff.x, 0.0, diff.z).length();
            if dist <= reach && diff.y.abs() <= 2.2 {
                let dir = Vec3::new(diff.x, 0.0, diff.z).normalize_or_zero();
                if dist < 1.2 || dir.dot(fwd) > 0.25 {
                    hit_ids.push(npc.id);
                }
            }
        }
        for nid in hit_ids {
            self.hit_npc(nid, out);
        }
    }

    fn orient_player_toward_lock_target(&mut self) {
        if let Some(ti) = self.locked_target_idx {
            let to_t = self.enemies[ti].pos - self.player.pos;
            if to_t.length_squared() > 0.01 {
                self.player.yaw = to_t.x.atan2(to_t.z);
            }
        }
    }

    pub fn activate_item_effect(&mut self, item: ItemId, out: &mut CombatOutcomes) {
        if !self.player.item_belt.consume_item(item) {
            return;
        }
        let throw_dir = if let Some(ti) = self.locked_target_idx {
            ((self.enemies[ti].pos + Vec3::new(0.0, 1.0, 0.0))
                - (self.player.pos + Vec3::new(0.0, 1.35, 0.0)))
            .normalize_or_zero()
        } else {
            (self.player.forward() + Vec3::new(0.0, 0.16, 0.0)).normalize_or_zero()
        };

        match item {
            ItemId::AshenVial => {
                let heal = ASHEN_VIAL_HEAL_AMOUNT.max(self.player.max_hp * ASHEN_VIAL_HEAL_RATIO);
                self.player.hp = (self.player.hp + heal).min(self.player.max_hp);
                self.particles
                    .spawn_sparks(self.player.pos + Vec3::Y, Rgb::BLOOD, 18);
                out.events.push("Used Ashen Vial".to_string());
            }
            ItemId::LumenFlashbang => {
                // Launch 3D flashbang projectile (detonates promptly in room!)
                self.projectiles.push(Projectile3D {
                    kind: ProjectileKind::Flashbang,
                    pos: self.player.pos + Vec3::new(0.0, 1.35, 0.0) + throw_dir * 0.6,
                    vel: throw_dir * FLASHBANG_THROW_SPEED,
                    gravity: -11.0,
                    damage: 0.0,
                    poise_damage: 45.0,
                    damage_type: DamageType::Arcane,
                    element: ElementKind::Light,
                    color: Rgb::FLASH_WHITE,
                    life: 0.35,
                    from_player: true,
                    zone: self.player.zone,
                });
            }
            ItemId::PitchFirebomb => {
                self.projectiles.push(Projectile3D {
                    kind: ProjectileKind::Firebomb,
                    pos: self.player.pos + Vec3::new(0.0, 1.35, 0.0) + throw_dir * 0.6,
                    vel: throw_dir * PITCH_FIREBOMB_THROW_SPEED,
                    gravity: -11.5,
                    damage: 85.0,
                    poise_damage: 32.0,
                    damage_type: DamageType::Arcane,
                    element: ElementKind::Fire,
                    color: Rgb::EMBER,
                    life: 0.45,
                    from_player: true,
                    zone: self.player.zone,
                });
            }
            ItemId::ThrowingDagger => {
                self.projectiles.push(Projectile3D {
                    kind: ProjectileKind::ThrowingDagger,
                    pos: self.player.pos + Vec3::new(0.0, 1.30, 0.0) + throw_dir * 0.5,
                    vel: throw_dir * THROWING_DAGGER_SPEED,
                    gravity: -1.8,
                    damage: THROWING_DAGGER_DAMAGE,
                    poise_damage: THROWING_DAGGER_POISE_DAMAGE,
                    damage_type: DamageType::Thrust,
                    element: ElementKind::Physical,
                    color: Rgb::IRON,
                    life: 1.5,
                    from_player: true,
                    zone: self.player.zone,
                });
                out.events.push("Threw Throwing Dagger".to_string());
            }
            ItemId::BloodResin | ItemId::CinderResin | ItemId::RimeResin => {
                ResinBuff::apply_to_slot(&mut self.player.active_resin, item);
                self.particles
                    .spawn_sparks(self.player.pos + Vec3::Y, item.spec().tint, 16);
                out.events.push(format!("Applied {}", item.name()));
            }
            ItemId::CinderShard => {
                self.player.ash = self.player.ash.saturating_add(CINDER_SHARD_ASH_VALUE);
                self.particles
                    .spawn_sparks(self.player.pos + Vec3::Y, Rgb::GOLD, 16);
                out.events
                    .push(format!("Consumed Cinder Shard (+{} Ash)", CINDER_SHARD_ASH_VALUE));
            }
            ItemId::AshenManaPhial => {
                let restore = (self.player.max_fp * 0.65).max(45.0);
                self.player.fp = (self.player.fp + restore).min(self.player.max_fp);
                self.particles
                    .spawn_spell_burst(self.player.pos + Vec3::Y, Rgb::PALE_FLAME, 18);
                out.events.push("Drank Ashen Mana Phial (+FP)".to_string());
            }
        }
    }

    /// Leans the body into turns while running (more when sprinting).
    fn update_body_lean(&mut self, dt: f32) {
        let mut d = self.player.yaw - self.lean_prev_yaw;
        while d > std::f32::consts::PI {
            d -= std::f32::consts::TAU;
        }
        while d < -std::f32::consts::PI {
            d += std::f32::consts::TAU;
        }
        self.lean_prev_yaw = self.player.yaw;
        let rate = if dt > 1e-4 { (d / dt).clamp(-10.0, 10.0) } else { 0.0 };
        let speed = self.player.move_blend.clamp(0.0, 1.0) * (1.0 + 0.6 * self.player.sprint_blend.clamp(0.0, 1.0));
        let target = if self.player.is_grounded && !self.mounted && self.player.is_moving {
            (-rate * 0.05 * speed).clamp(-0.24, 0.24)
        } else {
            0.0
        };
        self.body_lean += (target - self.body_lean) * (1.0 - (-9.0 * dt).exp());
        if !self.body_lean.is_finite() {
            self.body_lean = 0.0;
        }
    }

    /// Shows Hollowmere's secret levers when the hand lantern shines on them, and keeps a
    /// pale glimmer on the ones found but not yet pulled.
    fn update_lantern_levers(&mut self, dt: f32) {
        use crate::game::world_manor::{lantern_levers, LEVER_REVEAL_RANGE};
        let coat = if self.player.equipped_armor == crate::game::armors::ArmorId::LanternKeeperCoat { 1.5 } else { 1.0 };
        let lit = self.player.hand_lantern && !self.player.swimming;
        let eye = self.player.pos + Vec3::new(0.0, 1.2, 0.0);
        for (k, l) in lantern_levers().iter().enumerate() {
            if self.unlocked_shortcuts.get(l.shortcut).copied().unwrap_or(true) {
                continue;
            }
            let d = eye.distance(l.pos);
            if !self.lantern_lever_seen[k] {
                if lit && d <= LEVER_REVEAL_RANGE * coat {
                    self.lantern_lever_seen[k] = true;
                    self.last_interaction_message = "A hidden lever glimmers in the lantern light...".to_string();
                    self.push_event("Lantern revealed a hidden lever");
                    self.audio.play(SoundEvent::DoorUnlock, Some(l.pos));
                    self.particles.spawn_sparks(l.pos, Rgb::new(150, 220, 255), 24);
                }
            } else if d < 18.0 && (self.time * 1.3 + k as f32 * 0.29).fract() < dt * 2.0 {
                self.particles.spawn_ember(l.pos + Vec3::new(0.0, 0.1, 0.0), Rgb::new(150, 220, 255));
            }
        }
    }

    /// Shortcut states as the interaction prompt sees them: unseen lantern levers count as
    /// "open" so they offer no prompt.
    fn prompt_shortcuts(&self) -> [bool; SHORTCUT_COUNT] {
        let mut s = self.unlocked_shortcuts;
        for (k, l) in crate::game::world_manor::lantern_levers().iter().enumerate() {
            if !self.lantern_lever_seen[k] {
                if let Some(v) = s.get_mut(l.shortcut) {
                    *v = true;
                }
            }
        }
        s
    }

    pub fn refresh_nearest_prompt(&mut self) {
        let bs_pos = self.player.bloodstain.map(|b| b.pos);
        let shortcuts = self.prompt_shortcuts();
        let mut best = self.world.find_nearest_interactable(
            self.player.pos,
            &shortcuts,
            &self.defeated_bosses,
            &self.collected_pickups,
            bs_pos,
        );
        let max_range = 3.8f32;
        for ch in &self.world.chests {
            if self.opened_chests.get(ch.id).copied().unwrap_or(false) {
                continue;
            }
            let d = self.player.pos.distance(ch.pos);
            if d <= max_range && best.as_ref().map_or(true, |b| d < b.distance) {
                best = Some(InteractablePrompt {
                    kind: InteractableKind::Chest(ch.id),
                    label: format!("Open {} [{}]", ch.name, ch.rarity.label()),
                    world_pos: ch.pos,
                    distance: d,
                });
            }
        }
        for (di, drop) in self.world_drops.iter().enumerate() {
            let d = self.player.pos.distance(drop.pos);
            if d <= max_range && best.as_ref().map_or(true, |b| d < b.distance) {
                best = Some(InteractablePrompt {
                    kind: InteractableKind::LootDrop(di),
                    label: format!("Loot {}", drop.label),
                    world_pos: drop.pos,
                    distance: d,
                });
            }
        }
        for npc in &self.world.npcs {
            if self.npc_dead[npc.id] || self.npc_hostile[npc.id] {
                continue;
            }
            let d = self.player.pos.distance(npc.pos);
            if d <= max_range && best.as_ref().map_or(true, |b| d < b.distance) {
                best = Some(InteractablePrompt {
                    kind: InteractableKind::Npc(npc.id),
                    label: format!("Speak to {} ({})", npc.name, npc.title),
                    world_pos: npc.pos,
                    distance: d,
                });
            }
        }
        if matches!(self.player.climb_state, crate::game::player::PlayerClimbState::None) {
            if let Some(pid) = self.world.find_nearby_climb_pole(self.player.pos, 1.55) {
                let pole = &self.world.climb_poles[pid];
                let wp = Vec3::new(pole.x, self.player.pos.y.clamp(pole.bottom_y, pole.top_y), pole.z);
                let d = self.player.pos.distance(wp);
                if best.as_ref().map_or(true, |b| d < b.distance) {
                    best = Some(InteractablePrompt {
                        kind: InteractableKind::ClimbPole(pid),
                        label: "Climb / Slide Pole (W/S, Shift+S Slide, Space Vault)".to_string(),
                        world_pos: wp,
                        distance: d,
                    });
                }
            }
            if let Some((sid, _)) = self.world.find_nearby_climb_surface(self.player.pos, 1.55, &self.unlocked_shortcuts) {
                let cs = &self.world.climb_surfaces[sid];
                let wp = cs.world_pos(0.0, self.player.pos.y.clamp(cs.bottom_y, cs.top_y));
                let d = self.player.pos.distance(wp);
                if best.as_ref().map_or(true, |b| d < b.distance) {
                    let lbl = if cs.kind.is_ladder() {
                        "Climb Ladder (W/S, Shift+S Slide)"
                    } else {
                        "Climb Wall Handholds (WASD, Space Leap)"
                    };
                    best = Some(InteractablePrompt {
                        kind: InteractableKind::ClimbSurface(sid),
                        label: lbl.to_string(),
                        world_pos: wp,
                        distance: d,
                    });
                }
            }
        }
        for lv in &self.world.trap_levers {
            if self.pulled_levers.get(lv.id).copied().unwrap_or(false) {
                continue;
            }
            let d = self.player.pos.distance(lv.pos);
            if d <= max_range && best.as_ref().map_or(true, |b| d < b.distance) {
                best = Some(InteractablePrompt {
                    kind: InteractableKind::TrapLever(lv.id),
                    label: format!("Pull {} (Disable Traps)", lv.label),
                    world_pos: lv.pos,
                    distance: d,
                });
            }
        }
        self.nearest_prompt = best;
    }

    pub fn grant_loot_reward(&mut self, reward: LootReward) -> String {
        match reward {
            LootReward::Weapon(w) => {
                self.player.unlock_weapon(w);
                format!("Weapon: {}", w.stats().name)
            }
            LootReward::Shield(s) => {
                self.player.unlock_shield(s);
                format!("Shield: {}", s.stats().name)
            }
            LootReward::Catalyst(c) => {
                self.player.unlock_catalyst(c);
                format!("Catalyst: {}", c.name())
            }
            LootReward::Armor(a) => {
                self.player.unlock_armor(a);
                format!("Armor Set: {}", a.stats().name)
            }
            LootReward::Cape(c) => {
                self.player.unlock_cape(c);
                format!("Cape: {} ({})", c.stats().name, c.stats().rarity)
            }
            LootReward::Spell(s) => {
                self.player.unlock_spell(s);
                format!("Spell: {}", s.stats().name)
            }
            LootReward::Item(i, qty) => {
                self.player.item_belt.add_item(i, qty);
                format!("{} x{}", i.name(), qty)
            }
            LootReward::SmithingMat(m, qty) => {
                match m {
                    SmithingMaterial::IronShard => self.player.black_iron_shards += qty,
                    SmithingMaterial::LargeIronShard => self.player.large_iron_shards += qty,
                    SmithingMaterial::BlackIronChunk => self.player.black_iron_chunks += qty,
                    SmithingMaterial::PaleAshSlab => self.player.pale_ash_slabs += qty,
                }
                format!("{} x{}", m.label(), qty)
            }
            LootReward::AshBundle(amt) => {
                self.player.ash = self.player.ash.saturating_add(amt);
                format!("{} Ash", amt)
            }
            LootReward::TavernRoomKey(room_idx) => {
                if room_idx < self.unlocked_tavern_rooms.len() {
                    self.unlocked_tavern_rooms[room_idx] = true;
                    self.world.unlocked_tavern_rooms[room_idx] = true;
                    self.auto_save();
                }
                LootReward::TavernRoomKey(room_idx).describe()
            }
        }
    }

    pub fn try_interact_now(&mut self) {
        self.refresh_nearest_prompt();
        let mut out = CombatOutcomes::default();
        self.try_interact(&mut out);
        self.apply_outcomes(out);
    }

    fn try_interact(&mut self, out: &mut CombatOutcomes) {
        let Some(prompt) = self.nearest_prompt.clone() else {
            self.last_interaction_message = "Nothing to interact with".to_string();
            return;
        };

        match prompt.kind {
            InteractableKind::SpikeTomb(tidx) => {
                self.begin_spike_tomb_ritual(tidx);
            }
            InteractableKind::Bloodstain => {
                if let Some(bs) = self.player.bloodstain.take() {
                    self.player.ash = self.player.ash.saturating_add(bs.ash_amount);
                    self.last_interaction_message = format!("Recovered {} Ash", bs.ash_amount);
                    self.particles
                        .spawn_sparks(bs.pos + Vec3::Y, Rgb::GOLD, 24);
                    out.events.push("Bloodstain recovered".to_string());
                    self.auto_save();
                }
            }
            InteractableKind::ShortcutLockedSide(sc_idx) => {
                if !self.unlocked_shortcuts[sc_idx] {
                    self.last_interaction_message = "Does not open from this side".to_string();
                } else if sc_idx == 0 {
                    self.player.zone = ZoneId::WeepingCatacombs;
                    self.player.pos = ZoneId::WeepingCatacombs.spawn_pos();
                    self.on_zone_entered(ZoneId::WeepingCatacombs);
                } else if sc_idx == 3 {
                    self.player.zone = ZoneId::SepulcherNave;
                    self.player.pos = ZoneId::SepulcherNave.spawn_pos();
                    self.on_zone_entered(ZoneId::SepulcherNave);
                }
            }
            InteractableKind::ShortcutUnlock(sc_idx) => {
                if !self.unlocked_shortcuts[sc_idx] {
                    self.unlocked_shortcuts[sc_idx] = true;
                    let msg = self.world.shortcuts[sc_idx].unlock_message;
                    self.last_interaction_message = msg.to_string();
                    self.camera.add_shake(0.22, 0.30);
                    out.add_rumble(RumbleKind::HeavyHit);
                    out.events.push(format!(
                        "Unlocked Shortcut {}: {}",
                        sc_idx + 1,
                        self.world.shortcuts[sc_idx].name
                    ));
                    self.auto_save();
                }
            }
            InteractableKind::LiftRide(sc_idx, to_b) => {
                self.mounted = false;
                if let Some((pa, za, pb, zb)) = self.world.shortcuts[sc_idx].lift_endpoints {
                    let (dest_pos, dest_zone) = if to_b { (pb, zb) } else { (pa, za) };
                    self.player.pos = dest_pos;
                    self.player.zone = dest_zone;
                    self.on_zone_entered(dest_zone);
                    self.camera.add_shake(0.14, 0.25);
                    self.audio.play(SoundEvent::LiftChain, None);
                    self.last_interaction_message =
                        format!("Rode {} to {}", self.world.shortcuts[sc_idx].name, dest_zone.display_name());
                    self.auto_save();
                }
            }
            InteractableKind::FogGate(boss_idx) => {
                self.mounted = false;
                let enter_pos = self.world.fog_gates[boss_idx].enter_pos;
                let arena_zone = self.world.fog_gates[boss_idx].arena_zone;
                let fg_name = self.world.fog_gates[boss_idx].name;
                self.player.pos = enter_pos;
                self.player.zone = arena_zone;
                self.on_zone_entered(arena_zone);
                if !self.defeated_bosses.get(boss_idx).copied().unwrap_or(true) {
                    self.active_boss_idx = Some(boss_idx);
                }
                self.last_interaction_message = format!("Traversed {}", fg_name);
                self.audio.play(SoundEvent::FogGateWhoosh, None);
            }
            InteractableKind::Pickup(pid) => {
                if !self.collected_pickups.contains(&pid) {
                    if let Some(p) = self.world.pickups.iter().find(|p| p.id == pid).cloned() {
                        self.collected_pickups.push(pid);
                        match p.reward {
                            PickupReward::Weapon(wid) => {
                                self.player.unlock_weapon(wid);
                                self.last_interaction_message =
                                    format!("Acquired {}", wid.stats().name);
                                out.events.push(format!("Acquired {:?}", wid));
                            }
                            PickupReward::Armor(aid) => {
                                self.player.unlock_armor(aid);
                                self.last_interaction_message =
                                    format!("Acquired {} Armor", aid.stats().name);
                                out.events.push(format!("Acquired {} armor", aid.stats().name));
                            }
                            PickupReward::Item(iid, amt) => {
                                self.player.item_belt.add_item(iid, amt);
                                self.last_interaction_message =
                                    format!("Picked up {} x{}", iid.name(), amt);
                            }
                            PickupReward::ShardsAndFlashbang { shards, flashbangs } => {
                                self.player.black_iron_shards += shards;
                                self.player
                                    .item_belt
                                    .add_item(ItemId::LumenFlashbang, flashbangs);
                                self.last_interaction_message =
                                    format!("Picked up Black Iron Shards x{}", shards);
                                out.events.push(format!("Collected {}", p.code_name));
                            }
                            PickupReward::Ash(amt) => {
                                self.player.ash += amt;
                                self.last_interaction_message = format!("Gained {} Ash", amt);
                            }
                            PickupReward::Loot(r) => {
                                let what = self.grant_loot_reward(r);
                                self.last_interaction_message = format!("Gathered {}", what);
                                out.events.push(format!("Collected {}", p.code_name));
                            }
                        }
                        self.particles.spawn_sparks(p.pos + Vec3::Y, Rgb::GOLD, 16);
                        self.auto_save();
                    }
                }
            }
            InteractableKind::Chest(cid) => {
                if cid < self.opened_chests.len() && !self.opened_chests[cid] {
                    self.opened_chests[cid] = true;
                    if let Some(ch) = self.world.chests.get(cid).cloned() {
                        let main_desc = self.grant_loot_reward(ch.reward);
                        let msg = if let Some(bonus) = ch.bonus_reward {
                            let bdesc = self.grant_loot_reward(bonus);
                            format!("Opened {}: {} + {}!", ch.name, main_desc, bdesc)
                        } else {
                            format!("Opened {}: {}!", ch.name, main_desc)
                        };
                        self.last_interaction_message = msg.clone();
                        self.particles
                            .spawn_sparks(ch.pos + Vec3::Y * 0.9, ch.rarity.orb_color(), 24);
                        out.events.push(msg);
                        self.auto_save();
                    }
                }
            }
            InteractableKind::LootDrop(di) => {
                if di < self.world_drops.len() {
                    let drop = self.world_drops.swap_remove(di);
                    let desc = self.grant_loot_reward(drop.reward);
                    let msg = format!("Looted [{}] {}!", drop.rarity.label(), desc);
                    self.last_interaction_message = msg.clone();
                    self.particles
                        .spawn_sparks(drop.pos + Vec3::Y * 0.6, drop.rarity.orb_color(), 18);
                    out.events.push(msg);
                    self.auto_save();
                }
            }
            InteractableKind::Npc(nid) => {
                if nid < self.world.npcs.len() {
                    self.active_npc_idx = Some(nid);
                    self.npc_cursor = 0;
                    self.app_state = AppState::NpcDialogue;
                    self.audio.play(SoundEvent::NpcGreet, Some(self.world.npcs[nid].pos));
                    self.last_interaction_message =
                        format!("Speaking with {}, {}", self.world.npcs[nid].name, self.world.npcs[nid].title);
                }
            }
            InteractableKind::ClimbPole(pid) => {
                if let Some(pole) = self.world.climb_poles.get(pid) {
                    let ang = (self.player.pos.x - pole.x).atan2(self.player.pos.z - pole.z);
                    self.player.climb_state = crate::game::player::PlayerClimbState::PoleClimb {
                        pole_id: pid,
                        y: self.player.pos.y.clamp(pole.bottom_y + 0.1, pole.top_y - 0.1),
                        angle: ang,
                        sliding: false,
                    };
                    self.player.vel_y = 0.0;
                    self.player.is_grounded = false;
                    self.last_interaction_message = "Climbing pole (W/S climb, Shift+S fast-slide, Space vault)".to_string();
                }
            }
            InteractableKind::ClimbSurface(sid) => {
                if let Some(cs) = self.world.climb_surfaces.get(sid) {
                    let rel = Vec3::new(self.player.pos.x - cs.origin.x, 0.0, self.player.pos.z - cs.origin.z);
                    let u_off = rel.dot(cs.right_axis());
                    self.player.climb_state = crate::game::player::PlayerClimbState::SurfaceClimb {
                        surface_id: sid,
                        u_offset: u_off,
                        y: self.player.pos.y.clamp(cs.bottom_y + 0.1, cs.top_y - 0.1),
                        sliding: false,
                    };
                    self.player.vel_y = 0.0;
                    self.player.is_grounded = false;
                    self.last_interaction_message = "Climbing surface (WASD climb, Shift+S slide, Space leap)".to_string();
                }
            }
            InteractableKind::TrapLever(lid) => {
                if let Some(lv) = self.world.trap_levers.get(lid) {
                    if lid < self.pulled_levers.len() && !self.pulled_levers[lid] {
                        self.pulled_levers[lid] = true;
                        for &tid in &lv.linked_traps {
                            if let Some(st) = self.trap_states.get_mut(tid) {
                                st.disabled = true;
                            }
                        }
                        out.add_sound(SoundEvent::TrapLeverPull, Some(lv.pos));
                        self.particles.spawn_sparks(lv.pos + Vec3::Y, Rgb::GOLD, 16);
                        self.last_interaction_message =
                            format!("Pulled {} - nearby traps disarmed!", lv.label);
                        out.events.push(format!("Pulled {}", lv.label));
                    }
                }
            }
        }
    }

    #[inline]
    pub fn current_rt_mask(&self) -> u64 {
        World3D::compute_rt_mask_with_rooms(
            &self.unlocked_shortcuts,
            &self.defeated_bosses,
            &self.destroyed_walls,
            &self.unlocked_tavern_rooms,
        )
    }

    pub fn has_clear_los(&self, from: Vec3, to: Vec3) -> bool {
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
                &self.unlocked_shortcuts,
                &self.defeated_bosses,
                &self.destroyed_walls,
            )
            .is_some()
        {
            return false;
        }
        self.rt_scene
            .raycast_static_solid(from, dir, len, self.current_rt_mask())
            .is_none()
    }

    pub fn toggle_lock_on(&mut self) {
        if self.locked_target_idx.is_some() {
            self.locked_target_idx = None;
            self.lock_los_lost_timer = 0.0;
            return;
        }
        let p_eye = self.player.pos + Vec3::new(0.0, 1.45, 0.0);
        let mut best: Option<(usize, f32)> = None;
        for (i, e) in self.enemies.iter().enumerate() {
            if !e.alive || !e.targetable || e.zone != self.player.zone {
                continue;
            }
            let d = e.pos.distance(self.player.pos);
            if d <= 24.0
                && self.has_clear_los(p_eye, e.pos + Vec3::new(0.0, 1.15, 0.0))
                && best.map_or(true, |(_, bd)| d < bd)
            {
                best = Some((i, d));
            }
        }
        self.locked_target_idx = best.map(|(i, _)| i);
        self.lock_los_lost_timer = 0.0;
    }

    pub fn switch_lock_on_target(&mut self, dir: i8) {
        let p_eye = self.player.pos + Vec3::new(0.0, 1.45, 0.0);
        let candidates: Vec<usize> = self
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.alive
                    && e.targetable
                    && e.zone == self.player.zone
                    && e.pos.distance(self.player.pos) <= 24.0
                    && self.has_clear_los(p_eye, e.pos + Vec3::new(0.0, 1.15, 0.0))
            })
            .map(|(i, _)| i)
            .collect();
        if candidates.len() <= 1 {
            return;
        }
        if let Some(cur) = self.locked_target_idx {
            if let Some(pos) = candidates.iter().position(|&c| c == cur) {
                let next = (pos as i32 + dir as i32).rem_euclid(candidates.len() as i32) as usize;
                self.locked_target_idx = Some(candidates[next]);
                self.lock_los_lost_timer = 0.0;
            }
        }
    }

    fn step_enemies(&mut self, dt: f32, dt_ms: u32, out: &mut CombatOutcomes) {
        let player_pos = self.player.pos;
        let player_zone = self.player.zone;
        // The Lantern Keeper's Coat carries the light half again as far.
        let coat = if self.player.equipped_armor == crate::game::armors::ArmorId::LanternKeeperCoat { 1.5 } else { 1.0 };
        let hand_lantern = self.player.hand_lantern && !self.player.swimming;
        let lantern_reach = if hand_lantern { 6.0 } else { 3.0 } * coat;
        // Phantoms only show in the hand lantern's beam.
        let phantom_reach = if hand_lantern { 9.0 * coat } else { 0.0 };
        let has_room_flash = self
            .flashbangs
            .iter()
            .any(|fb| fb.zone == player_zone && fb.remaining_sec() > 0.0);
        let player_read = enemy_ai::PlayerRead::from_player(&self.player);
        let mut allies = enemy_ai::snapshot_allies(&self.enemies);

        for i in 0..self.enemies.len() {
            if !self.enemies[i].alive {
                // Death animation: embers rise while the body crumbles.
                let e = &mut self.enemies[i];
                if e.death_timer < crate::game::enemies::DEATH_ANIM_SECS {
                    e.death_timer += dt;
                    let t = self.time * 11.0 + i as f32 * 1.7;
                    if e.death_timer > 0.5 && t.fract() < dt * 14.0 {
                        let spread = if e.archetype.is_boss() { 1.4 } else { 0.6 };
                        let p = e.pos + Vec3::new(t.sin() * spread, 0.25 + (t * 0.37).fract() * 0.8, (t * 1.3).cos() * spread);
                        self.particles.spawn_ember(p, Rgb::new(255, 140, 70));
                    }
                }
                continue;
            }

            // Timers & status DoT
            let e = &mut self.enemies[i];
            if e.hit_flash_timer > 0.0 {
                e.hit_flash_timer = (e.hit_flash_timer - dt).max(0.0);
            }
            if e.attack_cooldown > 0.0 {
                e.attack_cooldown = (e.attack_cooldown - dt).max(0.0);
            }
            if e.illuminated_timer > 0.0 {
                e.illuminated_timer = (e.illuminated_timer - dt).max(0.0);
                if e.illuminated_timer <= 0.0 && !has_room_flash {
                    if matches!(e.archetype, EnemyArchetype::ShadowStalker | EnemyArchetype::Syrith) || e.phantom {
                        e.illuminated = false;
                        if e.archetype == EnemyArchetype::ShadowStalker || e.phantom {
                            e.targetable = false;
                        }
                    }
                }
            }
            if e.blind_timer > 0.0 {
                e.blind_timer = (e.blind_timer - dt).max(0.0);
                if e.blind_timer <= 0.0 {
                    e.blinded = false;
                }
            }
            if e.burn_timer > 0.0 {
                e.burn_timer = (e.burn_timer - dt).max(0.0);
                e.hp = (e.hp - 6.0 * dt).max(1.0);
            }
            if e.frost_timer > 0.0 {
                e.frost_timer = (e.frost_timer - dt).max(0.0);
            }

            // Close-range player belt lantern exposes Shadow Stalkers within 3.0m (6.0m when the
            // hand lantern is held out).
            let dist = e.pos.distance(player_pos);
            if e.archetype == EnemyArchetype::ShadowStalker && e.zone == player_zone && dist <= lantern_reach {
                e.illuminated = true;
                e.targetable = true;
            }
            // Phantoms (and the unlit Syrith matrons) take shape in the lantern's beam and
            // fade a moment after it leaves them.
            let same_floor = (e.pos.y - player_pos.y).abs() < 4.0;
            if (e.phantom || e.archetype == EnemyArchetype::Syrith) && same_floor && dist <= phantom_reach {
                if e.phantom && !e.illuminated {
                    self.particles.spawn_sparks(e.pos + Vec3::new(0.0, 1.2, 0.0), Rgb::new(150, 220, 255), 10);
                }
                e.illuminated = true;
                e.targetable = true;
                e.illuminated_timer = e.illuminated_timer.max(0.6);
            } else if e.phantom && !e.illuminated && dist < 16.0 && (self.time * 1.9 + i as f32 * 0.37).fract() < dt * 1.4 {
                // A cold shimmer gives an unseen phantom away.
                self.particles.spawn_void_motes(e.pos + Vec3::new(0.0, 1.0, 0.0));
            }

            // Only actively simulate enemies in the player's current zone (or adjacent within aggro)
            if (e.zone != player_zone && dist > 20.0) || (dist > ENEMY_SIM_RADIUS && !e.brain.alerted) {
                continue;
            }

            let nav_mask = self.current_rt_mask();
            // Tactical AI: perception, spacing, movesets, combos, dodges & telegraphed releases
            let nav = enemy_ai::Nav {
                world: &self.world,
                unlocked_shortcuts: &self.unlocked_shortcuts,
                defeated_bosses: &self.defeated_bosses,
                destroyed_walls: &self.destroyed_walls,
                rt_scene: Some(&self.rt_scene),
                active_mask: nav_mask,
            };
            let mut fx = enemy_ai::Fx {
                player: &mut self.player,
                particles: &mut self.particles,
                projectiles: &mut self.projectiles,
                fire_patches: &mut self.fire_patches,
                out: &mut *out,
            };
            enemy_ai::tick_enemy(&mut self.enemies[i], i, &player_read, &allies, &nav, &mut fx, dt, dt_ms);
            allies[i] = enemy_ai::AllySnap::of(&self.enemies[i]);
        }

        enemy_ai::propagate_alerts(&mut self.enemies);
        enemy_ai::apply_enemy_hazards(&self.fire_patches, &mut self.player, out, dt);
    }

    pub fn apply_outcomes(&mut self, mut outcomes: CombatOutcomes) {
        if self.debug.god_mode && outcomes.player_died {
            outcomes.player_died = false;
            self.player.hp = self.player.max_hp;
        }
        if outcomes.hitstop_sec > self.hitstop_timer {
            self.hitstop_timer = outcomes.hitstop_sec;
        }
        if outcomes.shake_intensity > 0.0 {
            self.camera
                .add_shake(outcomes.shake_intensity, outcomes.shake_duration);
        }
        if let Some((col, strg)) = outcomes.flash_tint {
            if strg >= self.screen_flash_strength {
                self.screen_flash_tint = col;
                self.screen_flash_strength = strg;
            }
        }
        if let Some(r) = outcomes.rumble {
            self.pending_rumbles.push(r);
        }
        if let Some(msg) = outcomes.interaction_msg {
            self.last_interaction_message = msg;
        }
        for ev in outcomes.events {
            self.push_event(ev);
        }
        for (snd, pos) in outcomes.sounds {
            self.audio.play(snd, pos);
        }
        if let Some((boss_idx, drop_w)) = outcomes.boss_defeated {
            self.boss_banner = Some((
                format!("BOSS WEAPON ACQUIRED: {}", drop_w.stats().name.to_uppercase()),
                4.5,
            ));
            self.active_boss_idx = None;
            if boss_idx == 2 {
                self.app_state = AppState::Victory;
                self.push_event("Heir of Ash Vanquished - Victory");
            }
            self.auto_save();
        }
        // Immediately clear lock-on if the locked target died or became untargetable
        if let Some(ti) = self.locked_target_idx {
            if ti >= self.enemies.len() || !self.enemies[ti].alive || !self.enemies[ti].targetable {
                self.locked_target_idx = None;
            }
        }
        if outcomes.player_died && self.app_state != AppState::Dead {
            self.audio.play(SoundEvent::PlayerDeath, None);
            self.app_state = AppState::Dead;
            // Always drop bloodstain on solid ground (last_safe_pos if player died airborne / in a void)
            let on_solid = self.player.is_grounded
                && self
                    .world
                    .sample_ground_full(
                        self.player.pos.x,
                        self.player.pos.y,
                        self.player.pos.z,
                        &self.unlocked_shortcuts,
                        &self.destroyed_walls,
                    )
                    .map(|(gy, _)| (gy - self.player.pos.y).abs() <= 0.75)
                    .unwrap_or(false);
            let bs_pos = if on_solid {
                self.player.pos
            } else {
                self.player.last_safe_pos
            };
            let bs_zone = self
                .world
                .sample_ground_full(
                    bs_pos.x,
                    bs_pos.y,
                    bs_pos.z,
                    &self.unlocked_shortcuts,
                    &self.destroyed_walls,
                )
                .map(|(_, z)| z)
                .unwrap_or(self.player.zone);
            self.player.bloodstain = Some(BloodstainData {
                pos: bs_pos,
                ash_amount: self.player.ash,
                zone_idx: bs_zone.index(),
            });
            self.player.ash = 0;
            self.locked_target_idx = None;
            for e in &mut self.enemies {
                e.reset_boss_after_player_death();
            }
            self.push_event("You Died - Bloodstain dropped");
            self.auto_save();
        }
    }

    /// Prepares dynamic RT BVH, camera projection matrices, dynamic lights, and `RenderEnv`
    /// for GPU ray tracing without performing any CPU triangle rasterization.
    pub fn prepare_gpu_frame(&mut self, cols: usize, rows: usize) -> RenderEnv {
        self.prepare_scene_for_render(cols, rows, false)
    }

    fn prepare_scene_for_render(&mut self, w: usize, h: usize, submit_cpu_raster: bool) -> RenderEnv {
        self.frames_rendered += 1;
        self.renderer.resize(w, h);

        let active_mask = World3D::compute_rt_mask_with_rooms(
            &self.unlocked_shortcuts,
            &self.defeated_bosses,
            &self.destroyed_walls,
            &self.unlocked_tavern_rooms,
        );
        let stream_settings = self.stream_settings();
        self.streamer
            .update(&mut self.rt_scene, self.camera.pos, &stream_settings);
        self.rt_scene.set_active_mask(active_mask);
        self.rt_scene.begin_dynamic();

        self.renderer
            .begin_frame(self.camera.pos, self.camera.target, self.camera.fov_y_rad);

        // 1. Static geometry (only needed by CPU G-buffer rasterizer in Off & Hybrid CPU modes)
        if submit_cpu_raster {
            self.world.submit_static_to_renderer(
                &mut self.renderer,
                active_mask,
                stream_settings.render_distance,
            );
        }

        // 2. Dynamic world meshes (Spike Tomb lids, shortcut iron gates, loot orbs, traps, levers)
        let disabled_traps: Vec<bool> = self.trap_states.iter().map(|s| s.disabled).collect();
        self.world.submit_dynamic_world(
            &mut self.renderer,
            &mut self.rt_scene,
            &self.collected_pickups,
            &disabled_traps,
            &self.pulled_levers,
            self.camera.pos,
            submit_cpu_raster,
            self.time,
        );

        // 3. Player character mesh + 3D weapon slash ribbon (always visible during Inventory 3D preview!)
        let hide_player = ((self.camera.mode == CameraMode::FirstPerson || self.player.is_aiming_ranged)
            && self.app_state != AppState::Inventory)
            || (self.app_state == AppState::SpikeTombMenu)
            || (self.app_state == AppState::SpikeTombAnim && self.tomb_lid_slammed)
            || matches!(
                self.app_state,
                AppState::Title | AppState::ProfileSelect | AppState::CharacterCreation
            );
        let mut player_pose = self.player.build_pose();
        player_pose.anim_time = self.time;
        let render_yaw = if self.app_state == AppState::Inventory {
            self.inv_preview_yaw
        } else {
            self.player.yaw
        };
        if self.player.is_grounded
            && self.app_state == AppState::Playing
            && player_pose.climb_mode == 0
            && !player_pose.airborne
        {
            let move_b = if player_pose.move_blend > 0.001 {
                player_pose.move_blend.clamp(0.0, 1.0)
            } else if player_pose.walk_phase.is_finite() && player_pose.walk_phase.abs() > 1e-4 {
                1.0
            } else {
                0.0
            };
            let sprint_b = player_pose.sprint_blend.clamp(0.0, 1.0);
            let stride_amp = (0.36 + sprint_b * 0.24) * move_b;
            let walk_p = if player_pose.walk_phase.is_finite() {
                player_pose.walk_phase
            } else {
                0.0
            };
            let (s_yaw, c_yaw) = render_yaw.sin_cos();
            let sample_foot_ik = |sign: f32, phase_off: f32| -> f32 {
                let lp = walk_p + phase_off;
                let stance_z = if move_b < 0.05 { sign * 0.06 } else { 0.0 };
                let local_x = sign * 0.14;
                let local_z = lp.sin() * stride_amp + stance_z;
                let wx = self.player.pos.x + local_x * c_yaw + local_z * s_yaw;
                let wz = self.player.pos.z - local_x * s_yaw + local_z * c_yaw;
                if let Some(fy) = self.world.visual_ground_height_at(
                    wx,
                    self.player.pos.y,
                    wz,
                    &self.unlocked_shortcuts,
                    &self.destroyed_walls,
                ) {
                    (fy - self.player.pos.y).clamp(-0.26, 0.26)
                } else {
                    0.0
                }
            };
            player_pose.left_foot_ik_dy = sample_foot_ik(-1.0, 0.0);
            player_pose.right_foot_ik_dy = sample_foot_ik(1.0, std::f32::consts::PI);
        }
        let lean = if self.app_state == AppState::Playing { self.body_lean } else { 0.0 };
        let mut p_mat = Mat4::from_translation(self.player.pos)
            * Mat4::from_rotation_y(render_yaw)
            * Mat4::from_rotation_z(lean);
        if self.mounted && !hide_player {
            let gallop = self.horse_speed / HORSE_GALLOP;
            let horse = crate::engine::mesh::build_horse_mesh(self.time * (4.0 + self.horse_speed * 0.9), gallop, Rgb::new(92, 72, 58));
            if submit_cpu_raster {
                self.renderer.submit_triangles_transformed(&horse, p_mat, None, 0.0);
            }
            self.rt_scene.push_dynamic_triangles_masked(&horse, p_mat, None, 0.0, RT_MASK_PLAYER_BODY);
            p_mat = Mat4::from_translation(self.player.pos + Vec3::new(0.0, 1.05, -0.05)) * Mat4::from_rotation_y(render_yaw);
        }
        if !hide_player {
            let p_tris = build_player_mesh(&player_pose, self.player.weapon_mesh_kind());
            if submit_cpu_raster {
                self.renderer
                    .submit_triangles_transformed(&p_tris, p_mat, None, 0.0);
            }
            self.rt_scene.push_dynamic_triangles_masked(
                &p_tris,
                p_mat,
                None,
                0.0,
                RT_MASK_PLAYER_BODY,
            );
        }

        // 3b. Character Creation: the exact starting character of the highlighted class
        if self.app_state == AppState::CharacterCreation {
            if let Some((_, preview)) = &self.creation_preview {
                let mut pose = preview.build_pose();
                pose.anim_time = self.time;
                let mat = Mat4::from_translation(preview.pos) * Mat4::from_rotation_y(self.inv_preview_yaw);
                let tris = build_player_mesh(&pose, preview.weapon_mesh_kind());
                if submit_cpu_raster {
                    self.renderer.submit_triangles_transformed(&tris, mat, None, 0.0);
                }
                self.rt_scene
                    .push_dynamic_triangles_masked(&tris, mat, None, 0.0, RT_MASK_PLAYER_BODY);
            }
        }

        if let Some((arc_pts, width, col)) = self.player.active_slash_arc() {
            let ribbon = build_slash_ribbon(&arc_pts, width, col);
            if submit_cpu_raster {
                self.renderer.submit_triangles(&ribbon);
            }
            self.rt_scene
                .push_dynamic_triangles(&ribbon, Mat4::IDENTITY, None, 0.4);
        }

        // 4. Alive enemies & 3 Bosses
        // Culling matters a lot here: the open world keeps every zone's enemies alive, and each
        // animated mesh (~180 tris) is rebuilt and re-inserted into the dynamic BVH every frame.
        //  - strict frustum test (padded so off-screen bodies still cast shadows into view);
        //  - size LOD: a body smaller than ~0.6 of a character row can't be resolved by a
        //    1-ray-per-cell tracer, it would only flicker. Scales with the resolution preset;
        //  - fog: past ~92% distance fog the body is invisible (matters in dense dungeons).
        let fog_den = (self.cur_fog_density * (1.0 - self.last_flash_intensity * 0.55)).max(1e-4);
        let fog_cull_dist = ENEMY_FOG_CULL_OPTICAL_DEPTH / fog_den;
        for e in &self.enemies {
            let dying = !e.alive;
            if dying && e.death_timer >= crate::game::enemies::DEATH_ANIM_SECS {
                continue;
            }
            let center = e.pos + Vec3::Y;
            if !self.renderer.is_sphere_in_frustum(center, ENEMY_CULL_RADIUS + ENEMY_SHADOW_PAD) {
                continue;
            }
            let body_r = if e.archetype.boss_mesh_kind().is_some() { 3.0 } else { 1.1 };
            if self.renderer.projected_radius_rows(center, body_r) < ENEMY_LOD_MIN_ROWS {
                continue;
            }
            if (center - self.camera.pos).length() - body_r > fog_cull_dist {
                continue;
            }
            // Shadow Stalkers and phantoms are concealed unless illuminated
            if e.alive && e.is_concealed() {
                continue;
            }
            let pose = e.build_pose();
            let tris = if let Some(bk) = e.archetype.boss_mesh_kind() {
                build_boss_mesh(bk, &pose, e.armor_cracked)
            } else if let Some(ek) = e.archetype.enemy_mesh_kind() {
                build_enemy_mesh(ek, &pose)
            } else {
                continue;
            };
            // Body animation around the feet: hit recoil, death topple / boss kneel, crumble.
            let (tilt, roll, sink, shrink) = if dying {
                let t = e.death_timer;
                let ease = |x: f32| {
                    let x = x.clamp(0.0, 1.0);
                    x * x * (3.0 - 2.0 * x)
                };
                let crumble = ((t - 1.0) / (crate::game::enemies::DEATH_ANIM_SECS - 1.0)).clamp(0.0, 1.0);
                if e.archetype.is_boss() {
                    (0.42 * ease(t / 0.8), 0.0, 0.7 * ease(t / 0.8) + 1.6 * crumble, 1.0 - 0.25 * crumble)
                } else {
                    let side = if e.spawn_pos.x.fract() > 0.5 { 0.22 } else { -0.22 };
                    // Falls backward with a little bounce as it lands.
                    let fall = ease(t / 0.55) - 0.06 * (((t - 0.55) * 9.0).sin() * (-(t - 0.55) * 5.0).exp()).max(0.0) * f32::from(t > 0.55);
                    (-1.38 * fall, side * fall, 0.55 * crumble, 1.0 - 0.3 * crumble)
                }
            } else {
                (-0.24 * (e.hit_flash_timer / 0.14).clamp(0.0, 1.0), 0.0, 0.0, 1.0)
            };
            let mat = Mat4::from_translation(e.pos + Vec3::new(0.0, e.brain.air_height - sink, 0.0))
                * Mat4::from_rotation_y(e.yaw)
                * Mat4::from_rotation_x(tilt)
                * Mat4::from_rotation_z(roll)
                * Mat4::from_scale(Vec3::splat(e.variant_scale * shrink));
            let tint = if dying && e.death_timer > 0.45 {
                Some(Rgb::new(96, 64, 50))
            } else if e.invader_idx.is_some() {
                Some(Rgb::new(225, 36, 52))
            } else if e.archetype == EnemyArchetype::Syrith && !e.illuminated {
                Some(Rgb::new(34, 24, 52))
            } else {
                e.variant_tint
            };
            let em_boost = if dying {
                (e.death_timer / crate::game::enemies::DEATH_ANIM_SECS) * 0.6
            } else if e.invader_idx.is_some() {
                0.42
            } else if e.blinded {
                0.35
            } else if e.phantom {
                0.34 + 0.12 * (self.time * 5.0 + e.spawn_pos.x).sin()
            } else {
                0.0
            };
            if submit_cpu_raster {
                self.renderer
                    .submit_triangles_transformed(&tris, mat, tint, em_boost);
            }
            self.rt_scene
                .push_dynamic_triangles(&tris, mat, tint, em_boost);
            // Enemy weapon trail ribbon right after a melee release
            if let Some(trail) = e.brain.trail.filter(|_| !dying) {
                let ribbon = build_slash_ribbon(&trail.pts, trail.width, trail.color);
                if submit_cpu_raster {
                    self.renderer.submit_triangles(&ribbon);
                }
                self.rt_scene
                    .push_dynamic_triangles(&ribbon, Mat4::IDENTITY, None, 0.4);
            }
        }

        // 4b. In-flight projectiles & spells: real 3D meshes + glowing motion ribbons
        for p in &self.projectiles {
            if !self.renderer.is_sphere_in_frustum(p.pos, 2.0 + ENEMY_SHADOW_PAD) {
                continue;
            }
            let tris = projectile_fx::build_projectile_mesh(p, self.time);
            let mat = projectile_fx::projectile_transform(p);
            if submit_cpu_raster {
                self.renderer.submit_triangles_transformed(&tris, mat, None, 0.0);
            }
            self.rt_scene.push_dynamic_triangles(&tris, mat, None, 0.0);
            if let Some((pts, width, col)) = projectile_fx::projectile_trail(p) {
                let ribbon = build_slash_ribbon(&pts, width, col);
                if submit_cpu_raster {
                    self.renderer.submit_triangles(&ribbon);
                }
                self.rt_scene
                    .push_dynamic_triangles(&ribbon, Mat4::IDENTITY, None, 0.5);
            }
        }

        // 5. Bloodstain 3D crimson beacon
        if let Some(bs) = self.player.bloodstain {
            if self.renderer.is_sphere_in_frustum(bs.pos + Vec3::Y, 1.5) {
                let mut marker = build_wall_block(0.28, 1.15, 0.28, Rgb::BLOOD, MAT_EMISSIVE);
                for t in &mut marker {
                    t.emissive = 1.25;
                }
                let mat = Mat4::from_translation(bs.pos) * Mat4::from_rotation_y(self.time * 1.8);
                if submit_cpu_raster {
                    self.renderer
                        .submit_triangles_transformed(&marker, mat, None, 0.0);
                }
                self.rt_scene
                    .push_dynamic_triangles(&marker, mat, None, 0.0);
            }
        }

        // 5b. Dynamic glowing rarity-tiered Enemy Loot Drop Orbs
        for (di, drop) in self.world_drops.iter().enumerate() {
            if self.renderer.is_sphere_in_frustum(drop.pos + Vec3::Y * 0.5, 1.2 + ENEMY_SHADOW_PAD) {
                let orb = build_loot_drop_orb(drop.rarity.orb_color(), self.time * 3.4 + di as f32);
                let mat = Mat4::from_translation(drop.pos + Vec3::new(0.0, 0.55, 0.0));
                if submit_cpu_raster {
                    self.renderer
                        .submit_triangles_transformed(&orb, mat, None, 0.0);
                }
                self.rt_scene.push_dynamic_triangles(&orb, mat, None, 0.0);
            }
        }

        // 5c. Progression-gated gates / fog walls without a static mask bit.
        for tp in &self.world.toggle_props {
            if tp.center.distance(self.player.pos) > 160.0
                || !tp.cond.active(&self.unlocked_shortcuts, &self.defeated_bosses, &self.unlocked_tavern_rooms, &self.destroyed_walls)
                || !self.renderer.is_sphere_in_frustum(tp.center, tp.radius)
            {
                continue;
            }
            if submit_cpu_raster {
                self.renderer.submit_triangles_transformed(&tp.tris, Mat4::IDENTITY, None, 0.0);
            }
            self.rt_scene.push_dynamic_triangles(&tp.tris, Mat4::IDENTITY, None, 0.0);
        }

        // 5c'. Hollowmere's lantern levers, once the lantern has shown them.
        for (k, l) in crate::game::world_manor::lantern_levers().iter().enumerate() {
            if !self.lantern_lever_seen[k]
                || self.unlocked_shortcuts.get(l.shortcut).copied().unwrap_or(true)
                || l.pos.distance(self.player.pos) > 60.0
                || !self.renderer.is_sphere_in_frustum(l.pos, 0.8)
            {
                continue;
            }
            let tris = crate::game::world_manor::build_lantern_lever(self.time);
            let mat = Mat4::from_translation(l.pos) * Mat4::from_rotation_y(l.yaw);
            if submit_cpu_raster {
                self.renderer.submit_triangles_transformed(&tris, mat, None, 0.0);
            }
            self.rt_scene.push_dynamic_triangles(&tris, mat, None, 0.0);
        }

        // 5d. Phase E tides: rising and falling water / lava surfaces.
        for td in &self.world.tides {
            let c = Vec3::new((td.min_x + td.max_x) * 0.5, td.level(self.time), (td.min_z + td.max_z) * 0.5);
            let r = (td.max_x - td.min_x).max(td.max_z - td.min_z);
            if c.distance(self.player.pos) > 140.0 || !self.renderer.is_sphere_in_frustum(c, r) {
                continue;
            }
            let (col, mat) = if td.lava {
                (Rgb::new(255, 110, 30), crate::engine::renderer3d::MAT_LAVA)
            } else {
                (Rgb::new(60, 110, 130), crate::engine::renderer3d::MAT_WATER)
            };
            let tris = crate::engine::mesh::build_wall_block(td.max_x - td.min_x, 0.12, td.max_z - td.min_z, col, mat);
            let m = Mat4::from_translation(c - Vec3::new(0.0, 0.12, 0.0));
            if submit_cpu_raster {
                self.renderer.submit_triangles_transformed(&tris, m, None, 0.0);
            }
            self.rt_scene.push_dynamic_triangles(&tris, m, None, 0.0);
        }

        self.rt_scene.finalize_dynamic();

        // 6. Collect all dynamic 3D lights
        self.lights_scratch.clear();
        // Player belt lantern anchored cleanly outside the right hip and masked against
        // self-occlusion by the player's own torso so rolling never causes a light flash.
        let roll_drop = if player_pose.roll_t > 0.001 {
            -0.30 * (player_pose.roll_t * std::f32::consts::PI).sin()
        } else {
            0.0
        };
        // Held out in front (also in first person, where the body itself is not drawn).
        let held = crate::engine::mesh::player_hand_lantern_local(&player_pose, self.player.weapon_mesh_kind());
        let lantern_light = match held {
            Some(local) => {
                PointLight::new(p_mat.transform_point3(local), Rgb::new(255, 204, 140), 22.0, 2.1)
            }
            None => {
                let belt = p_mat.transform_point3(Vec3::new(-0.36, 1.04 + roll_drop, 0.24));
                PointLight::new(belt, Rgb::new(255, 198, 132), 12.5, 1.65)
            }
        };
        self.lights_scratch.push(lantern_light.with_shadow_ignore_mask(RT_MASK_PLAYER_BODY));
        // Luminous / Flame / Frost / Transformed Trick Weapon RT Light
        let active_stats = self.player.active_weapon().stats();
        if let Some((lcol, lrad)) = active_stats.active_emits_light(self.player.weapon_transformed) {
            self.lights_scratch.push(
                PointLight::new(
                    self.player.pos + Vec3::new(0.0, 1.35, 0.0) + self.player.forward() * 0.8,
                    lcol,
                    lrad.max(10.0),
                    1.85,
                )
                .with_shadow_ignore_mask(RT_MASK_PLAYER_BODY),
            );
        }
        // Spell-charging glowing RT orb light in player's hands!
        if let PlayerAction::Charging {
            elapsed_ms,
            max_charge_ms,
            is_magic: true,
            ..
        } = self.player.action
        {
            if let Some(sp) = self.player.active_spell() {
                let st = sp.stats();
                let frac = (elapsed_ms as f32 / max_charge_ms.max(1) as f32).clamp(0.15, 1.0);
                self.lights_scratch.push(
                    PointLight::new(
                        self.player.pos + Vec3::new(0.0, 1.35, 0.0) + self.player.forward() * 0.55,
                        st.light_color,
                        st.light_radius * (0.65 + 0.65 * frac),
                        1.4 + 1.8 * frac,
                    )
                    .with_shadow_ignore_mask(RT_MASK_PLAYER_BODY),
                );
            }
        }
        // Luminous Shield RT Light (Obsidian Caldera Greatshield!)
        if let Some(sid) = self.player.equipped_shield() {
            let ss = sid.stats();
            if ss.emits_light {
                self.lights_scratch.push(
                    PointLight::new(
                        self.player.pos + Vec3::new(0.0, 1.2, 0.0) + self.player.forward() * 0.55,
                        ss.light_color,
                        ss.light_radius.max(8.0),
                        1.65,
                    )
                    .with_shadow_ignore_mask(RT_MASK_PLAYER_BODY),
                );
            }
        }
        // Legendary Cosmetic Cape RT Light (Scorched Fire / Radiant Light / Molten Magma!)
        let cape_st = self.player.armor_loadout.cape.stats();
        if cape_st.emits_light {
            let flick = 0.88 + 0.16 * (self.time * 9.5).sin();
            let cape_pos = self.player.pos + Vec3::new(0.0, 1.15, 0.0) - self.player.forward() * 0.45;
            self.lights_scratch.push(
                PointLight::new(
                    cape_pos,
                    cape_st.light_color,
                    cape_st.light_radius,
                    cape_st.light_intensity * flick,
                )
                .with_shadow_ignore_mask(RT_MASK_PLAYER_BODY),
            );
        }
        // Studio key & rim lights during Inventory 3D Character Preview so shiny armor & capes gleam!
        let studio_anchor = match self.app_state {
            AppState::Inventory => Some(self.player.pos),
            AppState::CharacterCreation => self.creation_preview.as_ref().map(|(_, p)| p.pos),
            _ => None,
        };
        if let Some(anchor) = studio_anchor {
            let cam_dir = (self.camera.pos - anchor).normalize_or_zero();
            let side = Vec3::new(cam_dir.z, 0.0, -cam_dir.x);
            self.lights_scratch.push(PointLight::new(
                anchor + cam_dir * 2.1 + side * 1.1 + Vec3::new(0.0, 2.2, 0.0),
                Rgb::new(255, 238, 210),
                12.0,
                2.6,
            ));
            self.lights_scratch.push(PointLight::new(
                anchor - cam_dir * 1.6 - side * 1.2 + Vec3::new(0.0, 1.9, 0.0),
                Rgb::PALE_FLAME,
                10.0,
                1.8,
            ));
        }
        // Glowing Enemy Loot Drop Orb RT Lights (color-coded by rarity!)
        for drop in &self.world_drops {
            if drop.pos.distance_squared(self.player.pos) <= 36.0 * 36.0 {
                self.lights_scratch.push(PointLight::new(
                    drop.pos + Vec3::new(0.0, 0.65, 0.0),
                    drop.rarity.orb_color(),
                    5.5,
                    1.25,
                ));
            }
        }
        // World braziers, chandeliers, Spike Tomb glows & active elemental trap lights
        self.world.collect_lights(self.time, self.camera.pos, &mut self.lights_scratch);
        let disabled_traps: Vec<bool> = self.trap_states.iter().map(|s| s.disabled).collect();
        self.world.collect_trap_lights(
            self.time,
            self.camera.pos,
            &disabled_traps,
            &mut self.lights_scratch,
        );
        // Active Flashbangs, Fire patches, Projectiles
        let (fb_amb_boost, fb_intensity) = collect_combat_lights(
            &self.flashbangs,
            &self.fire_patches,
            &self.projectiles,
            self.player.zone,
            &mut self.lights_scratch,
        );
        // Boss Phase 2 dynamic auras & Smoke Invader Crimson Vortex light
        if let Some(pend) = self.pending_invader {
            self.lights_scratch.push(PointLight::new(
                pend.pos + Vec3::new(0.0, 1.4, 0.0),
                Rgb::BLOOD,
                16.0,
                2.5,
            ));
        }
        for e in &self.enemies {
            if e.alive && e.archetype.is_boss() && (e.phase >= 2 || e.armor_cracked) {
                let col = match e.archetype {
                    EnemyArchetype::Syrith => Rgb::UMBRAL,
                    EnemyArchetype::Malakor => Rgb::EMBER,
                    _ => Rgb::PALE_FLAME,
                };
                self.lights_scratch.push(PointLight::new(
                    e.pos + Vec3::new(0.0, 1.8, 0.0),
                    col,
                    14.0,
                    1.85,
                ));
            }
        }

        self.budget_lights();

        let lightning = if self.cur_outdoor_factor > 0.5 { self.weather.flash * (1.0 - self.rain_shelter) } else { 0.0 };
        let eff_ambient = (self.cur_ambient + fb_amb_boost + lightning * 0.55).clamp(0.03, 1.0);
        self.last_ambient_luminance = eff_ambient;
        self.last_flash_intensity = fb_intensity;
        let smooth_fog_col = Rgb::new(
            self.cur_fog_rgb[0].round().clamp(0.0, 255.0) as u8,
            self.cur_fog_rgb[1].round().clamp(0.0, 255.0) as u8,
            self.cur_fog_rgb[2].round().clamp(0.0, 255.0) as u8,
        );

        let (_, _, _, _, (hf_base_y, hf_falloff, hf_density, hf_color)) = self.atmosphere_targets();
        RenderEnv {
            ambient: eff_ambient,
            ambient_color: if fb_amb_boost > 0.1 || lightning > 0.3 {
                Rgb::FLASH_WHITE
            } else {
                Rgb::new(115, 126, 152)
            },
            fog_color: smooth_fog_col,
            fog_density: self.cur_fog_density * (1.0 - fb_intensity * 0.55),
            height_fog_base_y: hf_base_y,
            height_fog_falloff: hf_falloff,
            height_fog_density: hf_density * (1.0 - fb_intensity * 0.6),
            height_fog_color: hf_color,
            is_outdoor: self.cur_outdoor_factor >= 0.5,
            sky_blend: Some(self.cur_outdoor_factor),
            flash_tint: self.screen_flash_tint,
            flash_strength: self.screen_flash_strength,
            time: self.time,
            water_ripples: self.water_ripples,
            water_ripple_count: self.water_ripple_count,
            render_distance: self.effective_render_distance(),
            daylight: self.daylight(),
            sun_dir: sun_direction(self.time_of_day),
            overcast: if self.world.ow_at(self.player.pos.x, self.player.pos.z).is_some() && !self.player.zone.is_volcanic() {
                (self.weather.rain * 1.25).min(1.0)
            } else {
                0.0
            },
            lightning,
        }
    }

    /// Calls the horse (open world, outdoors, grounded, no foe close) or dismounts.
    pub fn toggle_mount(&mut self) {
        if self.mounted {
            self.dismount("You dismount.");
            return;
        }
        let pos = self.player.pos;
        let reason = if self.world.ow_at(pos.x, pos.z).is_none() {
            Some("The horse cannot come here.")
        } else if self.world.ceiling_height_above(pos).is_some_and(|c| c - pos.y < 8.0) {
            Some("Not under a roof.")
        } else if !self.player.is_grounded || self.player.swimming {
            Some("Find solid ground first.")
        } else if self.enemies.iter().any(|e| e.alive && e.brain.alerted && e.pos.distance(pos) < 14.0) {
            Some("Too dangerous: foes are near.")
        } else {
            None
        };
        if let Some(r) = reason {
            self.last_interaction_message = r.to_string();
            return;
        }
        self.mounted = true;
        self.horse_speed = 0.0;
        self.audio.play(SoundEvent::HorseNeigh, None);
        self.last_interaction_message = "You whistle. Cinder, your horse, comes at a gallop.".to_string();
        self.push_event("Mounted the horse");
    }

    pub fn dismount(&mut self, msg: &str) {
        if !self.mounted {
            return;
        }
        self.mounted = false;
        self.horse_speed = 0.0;
        self.audio.play(SoundEvent::HorseSnort, None);
        self.last_interaction_message = msg.to_string();
    }

    /// GPU light budget: every shaded cell loops over all submitted lights, so lights whose
    /// sphere of influence is off-screen are dropped, and only the `MAX_GPU_LIGHTS` most
    /// influential (intensity x radius over distance) are kept. The player lantern stays first.
    fn budget_lights(&mut self) {
        if self.lights_scratch.len() <= 1 {
            return;
        }
        let cam = self.camera.pos;
        let renderer = &self.renderer;
        let mut rest: Vec<PointLight> = self.lights_scratch.drain(1..).collect();
        rest.retain(|l| renderer.is_sphere_in_frustum(l.pos, l.radius));
        if rest.len() > MAX_GPU_LIGHTS - 1 {
            let score = |l: &PointLight| {
                let d2 = l.pos.distance_squared(cam);
                -(l.intensity * l.radius * l.radius / (d2 + l.radius * l.radius))
            };
            rest.select_nth_unstable_by(MAX_GPU_LIGHTS - 2, |a, b| score(a).total_cmp(&score(b)));
            rest.truncate(MAX_GPU_LIGHTS - 1);
        }
        self.lights_scratch.extend(rest);
    }

    /// Daylight in `[0, 1]` at the player (open world only; the legacy realm stays night).
    pub fn daylight(&self) -> f32 {
        if self.world.ow_at(self.player.pos.x, self.player.pos.z).is_none() {
            return 0.0;
        }
        daylight_at(self.time_of_day)
    }

    /// Fog edge: the chosen render distance, pulled in when the GPU budget is full so the
    /// boundary of the resident world is never visible.
    pub fn effective_render_distance(&self) -> f32 {
        let rd = self.render_distance();
        let st = self.streamer.stats();
        if st.gpu_budget_limited {
            st.effective_render_distance.min(rd)
        } else {
            rd
        }
    }

    /// Sizes streaming to the GPU: caps the static pool to the VRAM/buffer budget so the
    /// world uses as much of the card as possible without ever overflowing it.
    pub fn configure_gpu_stream_budget(&mut self, budget: crate::engine::gpu_rt::GpuPoolBudget) {
        self.rt_scene
            .set_static_pool_limits(budget.max_nodes, budget.max_tris);
        self.gpu_pool_budget = Some(budget);
    }

    /// Current view distance in metres (settings menu preset).
    pub fn render_distance(&self) -> f32 {
        render_distance_for_level(self.save_data.render_distance_level)
    }

    pub fn stream_settings(&self) -> StreamSettings {
        // Leave ~10% of the pool for allocator fragmentation.
        let max_resident_tris = self
            .gpu_pool_budget
            .map_or(usize::MAX, |b| b.max_tris / 10 * 9);
        StreamSettings {
            render_distance: self.render_distance(),
            cache_budget_bytes: self.stream_cache_budget,
            max_resident_tris,
            ..StreamSettings::default()
        }
    }

    pub fn cycle_render_distance(&mut self, dir: i32) {
        let n = RENDER_DISTANCE_PRESETS.len() as i32;
        let cur = (self.save_data.render_distance_level as i32).min(n - 1);
        self.save_data.render_distance_level = (cur + dir).rem_euclid(n) as u8;
        self.last_interaction_message = format!(
            "Render Distance: {}",
            render_distance_label(self.save_data.render_distance_level)
        );
    }

    /// Renders the complete 3D ray-traced ASCII scene into `term` and returns `RtStats`.
    pub fn render_3d(&mut self, term: &mut TerminalBuffer) -> RtStats {
        let submit_cpu = self.rt_config.mode != RtMode::Full;
        let env = self.prepare_scene_for_render(term.width, term.height, submit_cpu);
        self.last_rt_stats = self.renderer.render_frame_rt(
            &self.rt_scene,
            &self.lights_scratch,
            &self.particles,
            &env,
            &self.rt_config,
            term,
        );
        self.last_rt_stats
    }

    pub fn active_flashbang_timer(&self) -> f32 {
        self.flashbangs
            .iter()
            .filter(|f| f.zone == self.player.zone)
            .map(|f| f.remaining_sec())
            .fold(0.0f32, f32::max)
    }

    pub fn active_boss(&self) -> Option<&Enemy> {
        if let Some(bidx) = self.active_boss_idx {
            if let Some(b) = self.enemies.iter().find(|e| e.alive && e.boss_slot == Some(bidx)) {
                return Some(b);
            }
        }
        // An engaged open-world Legend gets the boss bar too.
        self.enemies.iter().find(|e| {
            e.alive && e.legend_idx.is_some() && e.brain.alerted && e.pos.distance(self.player.pos) < 40.0
        })
    }
}

#[cfg(test)]
mod dungeon_mechanics_tests {
    use super::*;

    #[test]
    fn destroyable_wall_shatters_and_clears_collider() {
        let tmp = std::env::temp_dir().join("ash_iron_test_wall.json");
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.app_state = AppState::Playing;
        let dw = st.world.destroyable_walls[0].clone();
        st.player.zone = dw.zone;
        st.player.pos = Vec3::new(dw.center.x - 1.5, 12.0, dw.center.z);
        assert!(!st.destroyed_walls[0]);

        let mut out = CombatOutcomes::default();
        assert!(st.try_shatter_nearby_walls(&mut out));
        assert!(st.destroyed_walls[0]);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn invader_spawns_out_of_dark_smoke_vortex_and_traps_respect_jump_height() {
        let tmp = std::env::temp_dir().join("ash_iron_test_invader.json");
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.app_state = AppState::Playing;
        // Walk into BlightedHollow invader trigger
        let trig = INVADER_TRIGGERS[0];
        st.player.zone = trig.zone;
        st.player.pos = trig.spawn_pos + Vec3::new(0.0, 0.0, -5.0);

        let mut out = CombatOutcomes::default();
        st.step_invaders(0.05, &mut out);
        assert!(st.pending_invader.is_some(), "Smoke vortex manifestation must start");
        assert!(!st.particles.particles.is_empty(), "Smoke vortex must spawn dark smoke particles");

        // Advance past 1.8s smoke spawn ritual
        st.step_invaders(2.0, &mut out);
        assert!(st.pending_invader.is_none());
        assert!(
            st.enemies.iter().any(|e| e.invader_idx == Some(0) && e.alive),
            "Dark Spirit invader must materialize out of the smoke"
        );

        // Floor spike trap: jumping above +0.9m cleanly avoids spike damage!
        let trap = st.world.traps[0].clone();
        st.player.zone = trap.zone;
        st.time = trap.period * 0.25 - trap.phase_offset;
        st.player.pos = trap.pos + Vec3::new(0.0, 1.15, 0.0);
        let hp_before = st.player.hp;
        st.step_dungeon_traps(0.016, &mut out);
        assert_eq!(st.player.hp, hp_before, "Jumping above floor spikes must avoid damage");

        // Grounded on active floor spikes deals damage
        st.player.pos = trap.pos;
        st.step_dungeon_traps(0.016, &mut out);
        assert!(st.player.hp < hp_before, "Standing on active floor spikes must deal damage");
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn smooth_zone_atmosphere_transitions_avoid_hard_luminance_snaps() {
        let tmp = std::env::temp_dir().join("ash_iron_test_atmo.json");
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.start_new_game();
        let start_amb = st.cur_ambient;
        assert!((start_amb - ZoneId::AshenSanctuary.base_ambient()).abs() < 1e-4);
        assert!(ZoneId::TorchProcessional.is_outdoor());
        assert!(ZoneId::FrostfangAbyss.is_outdoor());
        assert!(ZoneId::CinderTrench.is_outdoor());
        assert!(ZoneId::RustCloister.is_outdoor());

        // Cross into dark roofed WeepingCatacombs without teleporting: 1 frame must NOT snap!
        st.player.zone = ZoneId::WeepingCatacombs;
        st.update_smooth_atmosphere(1.0 / 60.0);
        let one_frame_drop = (start_amb - st.cur_ambient).abs();
        assert!(
            one_frame_drop < 0.02,
            "Single-frame ambient jump must be tiny, got {}",
            one_frame_drop
        );
        assert!(st.cur_outdoor_factor > 0.90 && st.cur_outdoor_factor < 1.0);

        // After ~3 seconds of smooth eye adaptation, atmosphere converges smoothly
        for _ in 0..180 {
            st.update_smooth_atmosphere(1.0 / 60.0);
        }
        assert!(
            (st.cur_ambient - ZoneId::WeepingCatacombs.base_ambient()).abs() < 0.01,
            "Atmosphere must converge smoothly to destination zone"
        );
        assert!(st.cur_outdoor_factor < 0.02);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn tavern_room_unlock_and_npc_aggro_permadeath() {
        let tmp = std::env::temp_dir().join("ash_iron_test_tavern_npc.json");
        let _ = std::fs::remove_file(&tmp);
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.start_new_game();

        // 1. Paid Tavern Room #0 door starts locked (solid & visible in RT mask)
        assert!(!st.unlocked_tavern_rooms[0]);
        let locked_mask = World3D::compute_rt_mask_with_rooms(
            &st.unlocked_shortcuts,
            &st.defeated_bosses,
            &st.destroyed_walls,
            &st.unlocked_tavern_rooms,
        );
        assert_ne!(locked_mask & crate::game::world3d::MASK_TAVERN_ROOM_BASE, 0);

        // Buying TavernRoomKey(0) unlocks the room door & persists!
        st.grant_loot_reward(LootReward::TavernRoomKey(0));
        assert!(st.unlocked_tavern_rooms[0]);
        assert!(st.world.unlocked_tavern_rooms[0]);
        let open_mask = World3D::compute_rt_mask_with_rooms(
            &st.unlocked_shortcuts,
            &st.defeated_bosses,
            &st.destroyed_walls,
            &st.unlocked_tavern_rooms,
        );
        assert_eq!(open_mask & crate::game::world3d::MASK_TAVERN_ROOM_BASE, 0);

        // 2. NPC Aggro (> 3 hits) & Permadeath:
        let mut out = CombatOutcomes::default();
        // Hits 1, 2, 3: still friendly with warnings!
        for expected in 1..=3u8 {
            st.hit_npc(6, &mut out);
            assert_eq!(st.npc_hits[6], expected);
            assert!(!st.npc_hostile[6], "NPC must stay friendly on hit {}", expected);
            assert!(!st.npc_dead[6]);
        }
        // Hit 4 (> 3 attacks): turns permanently HOSTILE and spawns combatant!
        st.hit_npc(6, &mut out);
        assert!(st.npc_hostile[6], "4th hit must turn NPC hostile");
        assert!(st.world.npc_hidden[6], "Hostile NPC must leave static friendly slot");
        let idx = st
            .enemies
            .iter()
            .position(|e| e.source_npc_id == Some(6) && e.alive)
            .expect("Hostile NPC combatant must spawn");

        // Killing the hostile NPC triggers permanent death & never respawns!
        st.enemies[idx].alive = false;
        st.enemies[idx].hp = 0.0;
        st.step_invaders(0.05, &mut out);
        assert!(st.npc_dead[6], "Slain NPC must be permanently dead");
        assert!(!st.npc_hostile[6]);
        assert!(st.world.npc_hidden[6]);

        // Reloading from save preserves permadeath & paid tavern room!
        let st_reloaded = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        assert!(st_reloaded.unlocked_tavern_rooms[0]);
        assert!(st_reloaded.npc_dead[6]);
        assert!(st_reloaded.world.npc_hidden[6]);
        assert!(
            !st_reloaded.enemies.iter().any(|e| e.source_npc_id == Some(6)),
            "Permanently dead NPC must never respawn after reload"
        );
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn void_fall_does_not_softlock_and_saves_bloodstain_on_ground() {
        let tmp = std::env::temp_dir().join("ash_iron_test_void_fall.json");
        let _ = std::fs::remove_file(&tmp);
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.start_new_game();
        let safe = Vec3::new(0.0, 28.35, 2.0);
        st.player.pos = Vec3::new(900.0, 28.35, 900.0);
        st.player.last_safe_pos = safe;
        st.player.is_grounded = false;
        st.player.vel_y = -20.0;
        st.player.fall_start_y = Some(28.35);
        st.player.ash = 750;

        let input = FrameInput::default();
        for _ in 0..400 {
            if st.app_state == AppState::Dead {
                break;
            }
            st.step_simulation(1.0 / 60.0, &input, None);
        }
        assert_eq!(st.app_state, AppState::Dead, "Void fall must trigger death instead of falling forever");
        let bs = st.player.bloodstain.expect("Bloodstain must be dropped");
        assert!((bs.pos - safe).length() < 0.01, "Bloodstain must remain on last_safe_pos, got {:?}", bs.pos);
        assert_eq!(bs.ash_amount, 750);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn fall_damage_classic_souls_curve() {
        let tmp = std::env::temp_dir().join("ash_iron_test_fall_dmg.json");
        let _ = std::fs::remove_file(&tmp);
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.start_new_game();

        // Safe 4.0m drop
        st.player.pos = Vec3::new(0.0, 28.36, 2.0);
        st.player.is_grounded = false;
        st.player.vel_y = -6.0;
        st.player.fall_start_y = Some(32.35);
        let hp0 = st.player.hp;
        st.step_simulation(1.0 / 60.0, &FrameInput::default(), None);
        assert_eq!(st.player.hp, hp0, "Drops <= 4.5m must deal 0 fall damage");

        // Damaging but survivable 9.0m drop
        st.player.pos = Vec3::new(0.0, 28.36, 2.0);
        st.player.is_grounded = false;
        st.player.vel_y = -10.0;
        st.player.fall_start_y = Some(37.35);
        st.step_simulation(1.0 / 60.0, &FrameInput::default(), None);
        assert!(st.player.hp < hp0 && st.player.hp > 0.0, "9m drop must deal partial non-lethal damage");
        assert_eq!(st.app_state, AppState::Playing);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn lava_zone_inflicts_rapid_dot_and_allows_jump_escape() {
        let tmp = std::env::temp_dir().join("ash_iron_test_lava_zone.json");
        let _ = std::fs::remove_file(&tmp);
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.start_new_game();

        st.world.lava_zones.push(crate::game::terrain::LavaZone {
            min_x: -6.0,
            max_x: 6.0,
            min_z: -6.0,
            max_z: 6.0,
            surface_y: 28.35,
            damage_per_sec: 160.0,
            exclude_circle: None,
        });
        st.player.pos = Vec3::new(0.0, 28.35, 2.0);
        st.player.is_grounded = true;
        let hp_start = st.player.hp;
        for _ in 0..30 {
            st.step_simulation(1.0 / 60.0, &FrameInput::default(), None);
        }
        assert!(
            st.player.hp <= hp_start - 75.0,
            "Molten lava must deal rapid heavy DoT over 0.5s (hp {} -> {})",
            hp_start,
            st.player.hp
        );
        // Jumping well above lava surface grants a brief jump-out escape window
        st.player.pos = Vec3::new(0.0, 29.2, 2.0);
        st.player.is_grounded = false;
        st.player.vel_y = 6.0;
        let hp_air = st.player.hp;
        st.step_simulation(1.0 / 60.0, &FrameInput::default(), None);
        assert_eq!(st.player.hp, hp_air, "Jumping above lava surface avoids burn tick");
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn traps_iframe_immunity_lever_disable_and_physical_darts() {
        let tmp = std::env::temp_dir().join("ash_iron_test_trap_fairness.json");
        let _ = std::fs::remove_file(&tmp);
        let mut st = GameState::new(Some(tmp.clone()), Some(RtMode::Off), None, 80, 24);
        st.start_new_game();

        // 1. Universal i-frame fairness across active traps (RollingBoulder, FlameSweeper, DropCageTrap, etc.)
        for tid in 0..st.world.traps.len() {
            let tr = st.world.traps[tid].clone();
            st.player.zone = tr.zone;
            st.player.pos = tr.pos;
            st.player.is_grounded = true;
            st.player.iframe_timer = 0.25;
            st.trap_hit_cooldown = 0.0;
            for r in &mut st.trap_states {
                r.hit_cooldown = 0.0;
                r.trigger_cooldown = 0.0;
            }
            st.time = tr.period * 0.30 - tr.phase_offset;
            let hp0 = st.player.hp;
            let mut out = CombatOutcomes::default();
            st.step_dungeon_traps(0.016, &mut out);
            assert_eq!(
                st.player.hp, hp0,
                "i-frames must protect against trap #{} ({:?})",
                tr.id, tr.kind
            );
        }

        // 2. TripwireArrowVolley fires physical TrapDart projectiles that can be blocked by shield guard
        let trip = st
            .world
            .traps
            .iter()
            .find(|t| t.kind == TrapKind::TripwireArrowVolley)
            .unwrap()
            .clone();
        st.projectiles.clear();
        st.player.zone = trip.zone;
        st.player.pos = trip.pos;
        st.player.is_grounded = true;
        st.player.iframe_timer = 0.0;
        st.trap_hit_cooldown = 0.0;
        st.trap_states[trip.id].trigger_cooldown = 0.0;
        let mut out = CombatOutcomes::default();
        st.step_dungeon_traps(0.016, &mut out);
        assert!(
            st.projectiles.iter().any(|p| p.kind == ProjectileKind::TrapDart),
            "TripwireArrowVolley must spawn physical TrapDart projectiles"
        );

        // 3. Pulling TrapLever #0 disables linked traps in Pantheon East Trial Hall
        let lv0 = st.world.trap_levers[0].clone();
        st.player.zone = lv0.zone;
        st.player.pos = lv0.pos + Vec3::new(0.0, 0.0, 1.0);
        st.refresh_nearest_prompt();
        assert!(matches!(
            st.nearest_prompt.as_ref().map(|p| &p.kind),
            Some(InteractableKind::TrapLever(0))
        ));
        let mut lever_out = CombatOutcomes::default();
        st.try_interact(&mut lever_out);
        assert!(st.pulled_levers[0]);
        for &tid in &lv0.linked_traps {
            assert!(st.trap_states[tid].disabled);
        }
        let tr0 = st.world.traps[lv0.linked_traps[0]].clone();
        st.player.zone = tr0.zone;
        st.player.pos = tr0.pos;
        st.player.iframe_timer = 0.0;
        st.trap_hit_cooldown = 0.0;
        st.time = tr0.period * 0.25 - tr0.phase_offset;
        let hp_before_disabled = st.player.hp;
        st.step_dungeon_traps(0.016, &mut lever_out);
        assert_eq!(st.player.hp, hp_before_disabled, "Disabled trap must deal 0 damage");

        let _ = std::fs::remove_file(tmp);
    }
}
