//! Master game state orchestrator for Ash & Iron:
//! drives the 240 Hz fixed simulation, Iron Spike Tomb ritual, 3D ray-traced
//! rendering, boss arenas, Tomb-to-Tomb warping, and auto-save persistence.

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
    pub active_npc_idx: Option<usize>,
    pub npc_cursor: usize,
    pub world_drops: Vec<WorldDrop>,
    pub loot_roll_counter: u64,
    pub pending_invader: Option<PendingInvader>,
    pub trap_hit_cooldown: f32,
    pub collected_pickups: Vec<u32>,
    pub active_boss_idx: Option<usize>,

    // Lock-on & interaction
    pub locked_target_idx: Option<usize>,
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
}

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

        let world = World3D::build();
        let rt_scene = world.build_rt_scene();
        let renderer = Renderer3D::new(viewport_w.max(40), viewport_h.max(16));
        let rt_config = RtConfig {
            mode: save_data.rt_mode,
            quality: save_data.rt_quality,
            threads: 0,
        };

        let player = Player::from_save(&save_data);
        let enemies = spawn_world_enemies(&save_data.defeated_bosses);
        let discovered_tombs = save_data.discovered_tombs;
        let last_tomb = save_data.last_tomb.min(TOMB_COUNT - 1);
        let unlocked_shortcuts = save_data.unlocked_shortcuts;
        let defeated_bosses = save_data.defeated_bosses;
        let destroyed_walls = save_data.destroyed_walls;
        let defeated_invaders = save_data.defeated_invaders;
        let opened_chests = save_data.opened_chests;
        let quest_stages = save_data.quest_stages;
        let mut world = world;
        for (i, &opened) in opened_chests.iter().enumerate() {
            if opened && i < world.chest_open_t.len() {
                world.chest_open_t[i] = 1.0;
            }
        }
        let collected_pickups = save_data.collected_pickups.clone();

        let init_zone = player.zone;
        let init_fog = init_zone.fog_color();
        Self {
            app_state: AppState::Title,
            save_path: path,
            save_data,
            has_existing_save,
            world,
            rt_scene,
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
            active_npc_idx: None,
            npc_cursor: 0,
            world_drops: Vec::new(),
            loot_roll_counter: 1,
            pending_invader: None,
            trap_hit_cooldown: 0.0,
            collected_pickups,
            active_boss_idx: None,
            locked_target_idx: None,
            nearest_prompt: None,
            last_interaction_message: String::new(),
            tomb_anim_elapsed: 0.0,
            tomb_lid_slammed: false,
            time: 0.0,
            hitstop_timer: 0.0,
            screen_flash_tint: Rgb::BLACK,
            screen_flash_strength: 0.0,
            zone_banner: None,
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

    /// Immediately aligns smoothed atmosphere (ambient, fog, sky fill) to the active zone
    /// on teleports, tomb warps, respawns, or save loads.
    pub fn snap_atmosphere_to_zone(&mut self) {
        let z = self.atmosphere_target_zone();
        let fc = z.fog_color();
        self.cur_ambient = z.base_ambient();
        self.cur_fog_rgb = [fc.r as f32, fc.g as f32, fc.b as f32];
        self.cur_fog_density = z.fog_density();
        self.cur_outdoor_factor = if z.is_outdoor() { 1.0 } else { 0.0 };
        self.last_ambient_luminance = self.cur_ambient;
    }

    fn update_smooth_atmosphere(&mut self, dt: f32) {
        let z = self.atmosphere_target_zone();
        let target_amb = z.base_ambient();
        let fc = z.fog_color();
        let target_fog_rgb = [fc.r as f32, fc.g as f32, fc.b as f32];
        let target_fog_den = z.fog_density();
        let target_out = if z.is_outdoor() { 1.0 } else { 0.0 };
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
        self.active_npc_idx = None;
        self.npc_cursor = 0;
        for (i, &opened) in self.opened_chests.iter().enumerate() {
            if i < self.world.chest_open_t.len() {
                self.world.chest_open_t[i] = if opened { 1.0 } else { 0.0 };
            }
        }
        self.world_drops.clear();
        self.pending_invader = None;
        self.collected_pickups = self.save_data.collected_pickups.clone();
        self.enemies = spawn_world_enemies(&self.defeated_bosses);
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
        self.defeated_bosses = [false; BOSS_COUNT];
        self.destroyed_walls = [false; DESTROYABLE_WALL_COUNT];
        self.defeated_invaders = [false; INVADER_COUNT];
        self.opened_chests = [false; CHEST_COUNT];
        self.quest_stages = [0; NPC_COUNT];
        self.active_npc_idx = None;
        self.npc_cursor = 0;
        for t in &mut self.world.chest_open_t {
            *t = 0.0;
        }
        self.world_drops.clear();
        self.pending_invader = None;
        self.trap_hit_cooldown = 0.0;
        self.collected_pickups.clear();
        self.enemies = spawn_world_enemies(&self.defeated_bosses);
        self.projectiles.clear();
        self.flashbangs.clear();
        self.fire_patches.clear();
        self.particles.clear_decals();
        self.active_boss_idx = None;
        self.locked_target_idx = None;
        self.app_state = AppState::Playing;
        self.snap_atmosphere_to_zone();
        self.zone_banner = Some((self.player.zone.display_name().to_string(), 3.2));
        self.push_event("Awakened at Ashen Sanctuary");
        self.auto_save();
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
        if self.player.zone.is_snowy() {
            self.particles.spawn_snow_ambient(self.player.pos);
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
        self.particles.clear_decals();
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
                                    "Weapon already at maximum +10 temper".to_string()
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

    pub const INV_TABS: [&'static str; 10] = [
        "R-HAND", "L-HAND", "HEAD", "TORSO", "GLOVES", "LEGS", "BOOTS", "CAPES", "SPELLS", "RT",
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

        // Smooth 360-degree live character preview rotation via A/D or Right Stick!
        let spin_in = if input.camera_vec.x.abs() > 0.05 {
            input.camera_vec.x
        } else {
            input.move_vec.x
        };
        if spin_in.abs() > 0.05 {
            self.inv_preview_yaw += spin_in * dt * 2.6;
        } else {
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
                _ => {}
            }
        }

        // Switch tabs with Left/Right (except on RT tab where Left/Right adjusts RT settings) or 1/2!
        let tab_count = Self::INV_TABS.len();
        let prev_tab = self.inv_tab;
        if input.swap_primary || (input.nav_left && self.inv_tab != 9) {
            self.inv_tab = (self.inv_tab + tab_count - 1) % tab_count;
            self.inv_cursor = 0;
        } else if input.swap_secondary || (input.nav_right && self.inv_tab != 9) {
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
            0 => self.player.unlocked_weapons.len().max(1),
            1 => lh_opts.len().max(1),
            2..=6 => self.player.unlocked_armors.len().max(1),
            7 => self.player.unlocked_capes.len().max(1),
            8 => self.player.unlocked_spells.len().max(1),
            9 => 2,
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
                // Right-Hand Weapons (Enter = Primary, R/Use = Secondary)
                if !self.player.unlocked_weapons.is_empty() {
                    let wid = self.player.unlocked_weapons[self.inv_cursor % self.player.unlocked_weapons.len()];
                    if input.confirm {
                        self.player.primary_weapon = wid;
                        self.player.active_slot = 0;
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
                // Ray Tracing Mode & Quality
                if self.inv_cursor == 0 {
                    if input.confirm || input.nav_right {
                        self.cycle_rt_mode(1);
                    } else if input.nav_left {
                        self.cycle_rt_mode(-1);
                    }
                } else if input.confirm || input.nav_right {
                    self.cycle_rt_quality(1);
                } else if input.nav_left {
                    self.cycle_rt_quality(-1);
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

    pub fn respawn_at_last_tomb(&mut self) {
        let tidx = self.last_tomb.min(TOMB_COUNT - 1);
        let tomb = &self.world.tombs[tidx];
        self.player.pos = tomb.stand_pos;
        self.player.zone = tomb.zone;
        self.player.rest_at_tomb();
        self.active_boss_idx = None;
        self.locked_target_idx = None;
        self.projectiles.clear();
        self.fire_patches.clear();
        for e in &mut self.enemies {
            e.respawn_standard();
            e.reset_boss_after_player_death();
        }
        self.app_state = AppState::Playing;
        self.snap_atmosphere_to_zone();
        self.zone_banner = Some((self.player.zone.display_name().to_string(), 3.0));
        self.auto_save();
    }

    fn step_playing(
        &mut self,
        dt: f32,
        input: &FrameInput,
        mut input_mgr: Option<&mut InputManager>,
    ) {
        let dt_ms = (dt * 1000.0).round().max(1.0) as u32;
        let mut outcomes = CombatOutcomes::default();

        // Menu / quick-slot toggles
        if input.menu_toggle {
            self.app_state = AppState::Inventory;
            return;
        }
        if input.toggle_camera {
            self.camera.mode = self.camera.mode.toggle();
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

        // Fire melee / weapon art release + check destroyable / illusory walls!
        if let Some(kind) = released_attack {
            self.try_shatter_nearby_walls(&mut outcomes);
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
        }

        // Fire item activation
        if let Some(item) = triggered_item {
            self.activate_item_effect(item, &mut outcomes);
        }

        if charge_spark_ready {
            self.particles.spawn_sparks(
                self.player.pos + Vec3::new(0.0, 1.3, 0.0) + self.player.forward() * 0.45,
                Rgb::GOLD,
                16,
            );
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
                    self.push_event("Player jumped");
                }
            } else if want_dodge {
                if self.player.try_start_dodge(move_dir) {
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

        // Guarding & free movement when Idle (or slow walk while drinking)
        let mut walk_delta = Vec3::ZERO;
        if self.player.can_act() {
            self.player.is_guarding = input.guard_held;
            let sprinting =
                input.sprint_held && move_mag > 0.25 && !self.player.is_guarding && self.player.stamina > 1.0;
            self.player.is_sprinting = sprinting;
            self.player.is_moving = move_mag > 0.08;

            if self.player.is_moving {
                let speed = if sprinting {
                    self.player.stamina = (self.player.stamina - 18.0 * dt).max(0.0);
                    self.player.stamina_regen_delay = 0.35;
                    7.4
                } else if self.player.is_guarding {
                    2.6
                } else {
                    4.8 * move_mag
                };
                walk_delta = move_dir * speed * dt;
                self.player.walk_phase += dt * speed * 2.1;

                if self.locked_target_idx.is_none() {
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

        // Apply swept zero-clip movement + real vertical Jump/Gravity physics & Moving Platform carry!
        let total_delta = walk_delta + lunge_delta;
        if self.player.is_grounded {
            self.player.coyote_timer = 0.10;
        } else {
            self.player.coyote_timer = (self.player.coyote_timer - dt).max(0.0);
        }

        let old_zone = self.player.zone;
        let was_airborne = !self.player.is_grounded || self.player.vel_y > 0.01;
        if was_airborne {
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

            // Prevent jumping through cavern / dungeon ceilings
            if self.player.vel_y > 0.0 {
                if let Some(ceil_y) = self.world.ceiling_height_above(self.player.pos) {
                    if self.player.pos.y + 1.85 > ceil_y {
                        self.player.pos.y = ceil_y - 1.85;
                        self.player.vel_y = 0.0;
                    }
                }
            }

            if self.player.vel_y <= 0.0 {
                if let Some((gy, nz, _)) = self.world.sample_ground_with_platforms(
                    self.player.pos.x,
                    self.player.pos.y,
                    self.player.pos.z,
                    &self.unlocked_shortcuts,
                    &self.destroyed_walls,
                    self.time,
                ) {
                    if self.player.pos.y <= gy + 0.04 {
                        self.player.pos.y = gy;
                        self.player.vel_y = 0.0;
                        self.player.is_grounded = true;
                        self.player.zone = nz;
                        if let Some(wy) = self.world.water_height_at(self.player.pos) {
                            let sp = Vec3::new(self.player.pos.x, wy, self.player.pos.z);
                            self.emit_water_ripple(sp, 1.65);
                            self.particles.spawn_water_splash(sp, 1.55);
                        }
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

            if total_delta.length_squared() > 1e-8 {
                let (new_pos, new_zone, _) = self.world.move_actor_full(
                    self.player.pos,
                    total_delta,
                    0.48,
                    &self.unlocked_shortcuts,
                    &self.defeated_bosses,
                    &self.destroyed_walls,
                );
                self.player.pos = new_pos;
                self.player.zone = new_zone;
                if let Some(wy) = self.world.water_height_at(self.player.pos) {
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
            }
        }
        if self.player.zone != old_zone {
            self.on_zone_entered(self.player.zone);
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
                _ => {}
            }
        }

        // Snapshot alive enemies so newly killed enemies roll rarity-tiered Loot Drop Orbs!
        let alive_before: Vec<bool> = self.enemies.iter().map(|e| e.alive).collect();

        // Update enemies & AI FSM
        self.step_enemies(dt, dt_ms, &mut outcomes);

        // Glowing particle trails behind every arrow, bolt and spell
        projectile_fx::emit_trail_particles(&self.projectiles, &mut self.particles, self.time, dt);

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
            &mut self.particles,
            &mut outcomes,
        );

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

        // Update nearest interactable prompt (Tombs, Shortcuts, Pickups, Chests & Loot Drops!)
        self.refresh_nearest_prompt();

        // Update 3D orbital camera with spring-arm collision
        let lock_pos = self.locked_target_idx.map(|i| self.enemies[i].pos);
        self.camera.update(
            dt,
            input.camera_vec,
            self.player.pos,
            lock_pos,
            &self.world,
            &self.unlocked_shortcuts,
            self.time,
        );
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

    /// Evaluates active dungeon traps (Floor Spikes, Pendulum Blades, Lava Jets, Dart Slits).
    fn step_dungeon_traps(&mut self, dt: f32, out: &mut CombatOutcomes) {
        if self.trap_hit_cooldown > 0.0 {
            self.trap_hit_cooldown = (self.trap_hit_cooldown - dt).max(0.0);
        }
        if self.player.hp <= 0.0 {
            return;
        }
        let invuln = self.player.iframe_timer > 0.0 || self.trap_hit_cooldown > 0.0;
        let traps = self.world.traps.clone();
        let mut trap_enemy_hits: Vec<(Vec3, f32, f32, f32)> = Vec::new();
        for tr in &traps {
            if tr.zone != self.player.zone {
                continue;
            }
            let cycle = ((self.time + tr.phase_offset) / tr.period).fract();
            match tr.kind {
                TrapKind::FloorSpikes => {
                    if cycle >= 0.14 && cycle <= 0.54 {
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        // Players can jump cleanly OVER active floor spikes!
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 0.85 {
                            self.apply_trap_hit(tr.damage, 30.0, "Impaled by Floor Spike Trap!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage * 0.9, 1.0));
                    }
                }
                TrapKind::PendulumBlade => {
                    let swing = (cycle * std::f32::consts::TAU).sin() * 4.6;
                    let bob_pos = if tr.axis_z {
                        tr.pos + Vec3::new(0.0, 1.0, swing)
                    } else {
                        tr.pos + Vec3::new(swing, 1.0, 0.0)
                    };
                    let dist = (self.player.pos + Vec3::Y - bob_pos).length();
                    if !invuln && dist <= 1.38 {
                        self.apply_trap_hit(tr.damage, 22.0, "Struck by Iron Pendulum Blade!", out);
                    }
                    trap_enemy_hits.push((bob_pos, 1.45, tr.damage * 1.15, 2.5));
                }
                TrapKind::CrushingBlock => {
                    if cycle >= 0.22 && cycle <= 0.48 {
                        if cycle < 0.22 + dt / tr.period && self.player.pos.distance(tr.pos) < 18.0 {
                            self.camera.add_shake(0.18, 0.22);
                            self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 0.2, 0.0), Rgb::ASH, 14);
                        }
                        let hw = tr.radius.clamp(1.2, 2.8);
                        let dx = (self.player.pos.x - tr.pos.x).abs();
                        let dz = (self.player.pos.z - tr.pos.z).abs();
                        if !invuln
                            && dx <= hw
                            && dz <= hw
                            && self.player.pos.y < tr.pos.y + 2.4
                        {
                            self.apply_trap_hit(tr.damage, 0.0, "Crushed by Falling Iron Monolith!", out);
                        }
                        trap_enemy_hits.push((tr.pos, hw + 0.2, tr.damage * 1.3, 2.5));
                    }
                }
                TrapKind::SawbladeTrack => {
                    let half_span = (tr.radius * 2.2).clamp(2.6, 7.5);
                    let slide = (cycle * std::f32::consts::TAU).sin() * half_span;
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
                        self.apply_trap_hit(tr.damage, 38.0, "Sliced by Spinning Sawblade Track!", out);
                    }
                    trap_enemy_hits.push((saw_pos, 1.25, tr.damage, 1.5));
                }
                TrapKind::LavaJet => {
                    if cycle < 0.34 {
                        self.particles.spawn_ember(tr.pos + Vec3::new(0.0, 0.6, 0.0), Rgb::EMBER);
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 3.2 {
                            self.apply_trap_hit(tr.damage, 0.0, "Scorched by Volcanic Lava Jet!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage * 1.1, 3.2));
                    } else if cycle > 0.84 && (self.time * 12.0).fract() < 0.3 {
                        self.particles.spawn_ember(tr.pos + Vec3::new(0.0, 0.3, 0.0), Rgb::EMBER);
                    }
                }
                TrapKind::FrostGeyser => {
                    if cycle < 0.36 {
                        self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 1.2, 0.0), Rgb::new(150, 225, 255), 5);
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 3.0 {
                            self.player.stamina = (self.player.stamina - 24.0).max(0.0);
                            self.apply_trap_hit(tr.damage, 0.0, "Frozen by Glacial Frost Geyser!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage, 3.0));
                    }
                }
                TrapKind::PoisonVent => {
                    if cycle < 0.52 {
                        if (self.time * 10.0).fract() < 0.35 {
                            self.particles.spawn_sparks(tr.pos + Vec3::new(0.0, 0.7, 0.0), Rgb::new(82, 210, 74), 4);
                        }
                        let d_xz = Vec3::new(self.player.pos.x - tr.pos.x, 0.0, self.player.pos.z - tr.pos.z).length();
                        if !invuln && d_xz <= tr.radius && self.player.pos.y < tr.pos.y + 2.2 {
                            self.player.stamina = (self.player.stamina - 16.0).max(0.0);
                            self.apply_trap_hit(tr.damage, 0.0, "Choked by Toxic Poison Vent!", out);
                        }
                        trap_enemy_hits.push((tr.pos, tr.radius, tr.damage * 0.7, 2.2));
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
                    if (stepped_plate || enemy_on_plate) && self.trap_hit_cooldown <= 0.0 {
                        self.trap_hit_cooldown = 1.25;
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
                                kind: ProjectileKind::CrossbowBolt,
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

    fn apply_trap_hit(&mut self, dmg: f32, bleed: f32, msg: &str, out: &mut CombatOutcomes) {
        self.trap_hit_cooldown = 0.85;
        let mit = self.player.equipped_armor.stats().phys_def;
        let eff = (dmg * (1.0 - mit)).max(4.0);
        self.player.hp = (self.player.hp - eff).max(0.0);
        self.player.hit_flash_timer = 0.25;
        if bleed > 0.0 {
            self.player.bleed_buildup += bleed;
        }
        self.particles.spawn_blood_burst(self.player.pos + Vec3::Y, self.player.pos.y, 12, true);
        self.camera.add_shake(0.24, 0.25);
        out.add_rumble(RumbleKind::PlayerDamaged);
        self.last_interaction_message = msg.to_string();
        if self.player.hp <= 0.0 {
            out.player_died = true;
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
        let mut invader_slain = false;
        for e in &mut self.enemies {
            if let Some(inv_idx) = e.invader_idx {
                if !e.alive && !self.defeated_invaders[inv_idx] {
                    self.defeated_invaders[inv_idx] = true;
                    invader_slain = true;
                    let name = INVADER_TRIGGERS[inv_idx].name;
                    self.boss_banner = Some((format!("=== DARK SPIRIT {} VANQUISHED ===", name), 3.4));
                    self.last_interaction_message = format!("Banished Dark Spirit {}!", name);
                    out.events.push(format!("Defeated Dark Spirit {}", name));
                }
                // Healing is driven by the invader AI (InvaderDrinkVial: a punishable drink animation).
            }
        }
        if invader_slain {
            self.auto_save();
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

    pub fn refresh_nearest_prompt(&mut self) {
        let bs_pos = self.player.bloodstain.map(|b| b.pos);
        let mut best = self.world.find_nearest_interactable(
            self.player.pos,
            &self.unlocked_shortcuts,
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
                if let Some((pa, za, pb, zb)) = self.world.shortcuts[sc_idx].lift_endpoints {
                    let (dest_pos, dest_zone) = if to_b { (pb, zb) } else { (pa, za) };
                    self.player.pos = dest_pos;
                    self.player.zone = dest_zone;
                    self.on_zone_entered(dest_zone);
                    self.camera.add_shake(0.14, 0.25);
                    self.last_interaction_message =
                        format!("Rode {} to {}", self.world.shortcuts[sc_idx].name, dest_zone.display_name());
                    self.auto_save();
                }
            }
            InteractableKind::FogGate(boss_idx) => {
                let enter_pos = self.world.fog_gates[boss_idx].enter_pos;
                let arena_zone = self.world.fog_gates[boss_idx].arena_zone;
                let fg_name = self.world.fog_gates[boss_idx].name;
                self.player.pos = enter_pos;
                self.player.zone = arena_zone;
                self.on_zone_entered(arena_zone);
                self.last_interaction_message = format!("Traversed {}", fg_name);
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
                    self.last_interaction_message =
                        format!("Speaking with {}, {}", self.world.npcs[nid].name, self.world.npcs[nid].title);
                }
            }
        }
    }

    pub fn toggle_lock_on(&mut self) {
        if self.locked_target_idx.is_some() {
            self.locked_target_idx = None;
            return;
        }
        let mut best: Option<(usize, f32)> = None;
        for (i, e) in self.enemies.iter().enumerate() {
            if !e.alive || !e.targetable || e.zone != self.player.zone {
                continue;
            }
            let d = e.pos.distance(self.player.pos);
            if d <= 24.0 && best.map_or(true, |(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        self.locked_target_idx = best.map(|(i, _)| i);
    }

    pub fn switch_lock_on_target(&mut self, dir: i8) {
        let candidates: Vec<usize> = self
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.alive
                    && e.targetable
                    && e.zone == self.player.zone
                    && e.pos.distance(self.player.pos) <= 24.0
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
            }
        }
    }

    fn step_enemies(&mut self, dt: f32, dt_ms: u32, out: &mut CombatOutcomes) {
        let player_pos = self.player.pos;
        let player_zone = self.player.zone;
        let has_room_flash = self
            .flashbangs
            .iter()
            .any(|fb| fb.zone == player_zone && fb.remaining_sec() > 0.0);
        let player_read = enemy_ai::PlayerRead::from_player(&self.player);
        let mut allies = enemy_ai::snapshot_allies(&self.enemies);

        for i in 0..self.enemies.len() {
            if !self.enemies[i].alive {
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
                    if matches!(e.archetype, EnemyArchetype::ShadowStalker | EnemyArchetype::Syrith) {
                        e.illuminated = false;
                        if e.archetype == EnemyArchetype::ShadowStalker {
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

            // Close-range player belt lantern exposes Shadow Stalkers within 3.0m
            let dist = e.pos.distance(player_pos);
            if e.archetype == EnemyArchetype::ShadowStalker && e.zone == player_zone && dist <= 3.0 {
                e.illuminated = true;
                e.targetable = true;
            }

            // Only actively simulate enemies in the player's current zone (or adjacent within aggro)
            if e.zone != player_zone && dist > 20.0 {
                continue;
            }

            // Tactical AI: perception, spacing, movesets, combos, dodges & telegraphed releases
            let nav = enemy_ai::Nav {
                world: &self.world,
                unlocked_shortcuts: &self.unlocked_shortcuts,
                defeated_bosses: &self.defeated_bosses,
                destroyed_walls: &self.destroyed_walls,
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

    pub fn apply_outcomes(&mut self, outcomes: CombatOutcomes) {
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
            self.app_state = AppState::Dead;
            self.player.bloodstain = Some(BloodstainData {
                pos: self.player.pos,
                ash_amount: self.player.ash,
                zone_idx: self.player.zone.index(),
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

        let active_mask = World3D::compute_rt_mask_full(
            &self.unlocked_shortcuts,
            &self.defeated_bosses,
            &self.destroyed_walls,
        );
        self.rt_scene.set_active_mask(active_mask);
        self.rt_scene.begin_dynamic();

        self.renderer
            .begin_frame(self.camera.pos, self.camera.target, self.camera.fov_y_rad);

        // 1. Static geometry (only needed by CPU G-buffer rasterizer in Off & Hybrid CPU modes)
        if submit_cpu_raster {
            self.world
                .submit_static_to_renderer(&mut self.renderer, active_mask);
        }

        // 2. Dynamic world meshes (Spike Tomb lids, shortcut iron gates, loot orbs)
        self.world.submit_dynamic_world(
            &mut self.renderer,
            &mut self.rt_scene,
            &self.collected_pickups,
            self.camera.pos,
            submit_cpu_raster,
            self.time,
        );

        // 3. Player character mesh + 3D weapon slash ribbon (always visible during Inventory 3D preview!)
        let hide_player = (self.camera.mode == CameraMode::FirstPerson && self.app_state != AppState::Inventory)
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
        let p_mat =
            Mat4::from_translation(self.player.pos) * Mat4::from_rotation_y(render_yaw);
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
            if !e.alive {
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
            // Shadow Stalker is concealed in pitch darkness unless illuminated
            if e.archetype == EnemyArchetype::ShadowStalker && !e.illuminated {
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
            let mat = Mat4::from_translation(e.pos + Vec3::new(0.0, e.brain.air_height, 0.0))
                * Mat4::from_rotation_y(e.yaw);
            let tint = if e.invader_idx.is_some() {
                Some(Rgb::new(225, 36, 52))
            } else if e.archetype == EnemyArchetype::Syrith && !e.illuminated {
                Some(Rgb::new(34, 24, 52))
            } else {
                None
            };
            let em_boost = if e.invader_idx.is_some() {
                0.42
            } else if e.blinded {
                0.35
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
            if let Some(trail) = e.brain.trail {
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
        let lantern_world = p_mat.transform_point3(Vec3::new(-0.36, 1.04 + roll_drop, 0.24));
        self.lights_scratch.push(
            PointLight::new(lantern_world, Rgb::new(255, 198, 132), 12.5, 1.65)
                .with_shadow_ignore_mask(RT_MASK_PLAYER_BODY),
        );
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
        self.world.collect_lights(self.time, &mut self.lights_scratch);
        self.world
            .collect_trap_lights(self.time, self.camera.pos, &mut self.lights_scratch);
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

        let eff_ambient = (self.cur_ambient + fb_amb_boost).clamp(0.03, 1.0);
        self.last_ambient_luminance = eff_ambient;
        self.last_flash_intensity = fb_intensity;
        let smooth_fog_col = Rgb::new(
            self.cur_fog_rgb[0].round().clamp(0.0, 255.0) as u8,
            self.cur_fog_rgb[1].round().clamp(0.0, 255.0) as u8,
            self.cur_fog_rgb[2].round().clamp(0.0, 255.0) as u8,
        );

        RenderEnv {
            ambient: eff_ambient,
            ambient_color: if fb_amb_boost > 0.1 {
                Rgb::FLASH_WHITE
            } else {
                Rgb::new(115, 126, 152)
            },
            fog_color: smooth_fog_col,
            fog_density: self.cur_fog_density * (1.0 - fb_intensity * 0.55),
            is_outdoor: self.cur_outdoor_factor >= 0.5,
            sky_blend: Some(self.cur_outdoor_factor),
            flash_tint: self.screen_flash_tint,
            flash_strength: self.screen_flash_strength,
            time: self.time,
            water_ripples: self.water_ripples,
            water_ripple_count: self.water_ripple_count,
        }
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
        let bidx = self.active_boss_idx?;
        self.enemies
            .iter()
            .find(|e| e.alive && e.archetype.boss_index() == Some(bidx))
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
}
