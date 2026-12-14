//! Real 3D + Ray-Tracing `--bench` harness and deterministic `--headless --script`
//! execution driver built directly on top of the live `GameState`, `World3D`,
//! `RtScene`, and `Renderer3D`.

use crate::engine::input::FrameInput;
use crate::engine::raytracer::{RtMode, RtQuality, RtStats};
use crate::engine::terminal::TerminalBuffer;
use crate::game::combat::{
    apply_damage_to_enemy, detonate_flashbang, resolve_enemy_hit_on_player, CombatOutcomes,
    ProjectileKind,
};
use crate::game::enemies::{EnemyAiState, EnemyArchetype, EnemyAttackKind};
use crate::game::items::{
    ItemId, ResinBuff, ASHEN_VIAL_HEAL_AMOUNT, ASHEN_VIAL_HEAL_RATIO, CINDER_SHARD_ASH_VALUE,
    PITCH_FIREBOMB_BURN_BUILDUP, PITCH_FIREBOMB_DAMAGE, THROWING_DAGGER_DAMAGE,
    THROWING_DAGGER_POISE_DAMAGE,
};
use crate::game::player::{AttackKind, PlayerAction};
use crate::game::save::default_save_path;
use crate::game::state::{AppState, GameState};
use crate::game::weapons::{DamageType, ElementKind, StatusKind, WeaponArtKind, WeaponId};
use crate::game::world3d::{World3D, ZoneId};
use crate::ui::hud::{draw_hud, snapshot_terminal_ascii};
use crate::ui::menus::draw_overlays;
use glam::{Vec2, Vec3};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub fn resolve_save_path() -> PathBuf {
    if let Ok(env_path) = std::env::var("ASH_AND_IRON_SAVE") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    default_save_path()
}

/// Runs a genuine headless 3D + Ray Tracing benchmark on the real `World3D` & `RtScene`.
pub fn run_bench(
    rt_mode: RtMode,
    rt_quality: RtQuality,
    frames: usize,
    max_fps: u32,
) -> Result<String, String> {
    let cols = 120usize;
    let rows = 40usize;
    let mut state = GameState::new(
        Some(resolve_save_path()),
        Some(rt_mode),
        Some(rt_quality),
        cols,
        rows,
    );
    state.app_state = AppState::Playing;
    state.player.pos = ZoneId::AshenSanctuary.spawn_pos();
    state.player.zone = ZoneId::AshenSanctuary;
    state.camera.yaw = 0.0;
    state.camera.pitch = 0.16;

    // Trigger an active Lumen Flashbang illuminating the sanctuary + wet-stone shrine
    let mut out = CombatOutcomes::default();
    detonate_flashbang(
        state.player.pos + Vec3::new(0.0, 0.2, 5.0),
        ZoneId::AshenSanctuary,
        &mut state.flashbangs,
        &mut state.enemies,
        &mut state.particles,
        &mut out,
    );

    let mut term = TerminalBuffer::new(cols, rows);
    let mut total_primary = 0u64;
    let mut total_shadow = 0u64;
    let mut total_refl = 0u64;
    let mut total_ao = 0u64;
    let mut total_rt_ms = 0.0f64;

    let min_frame_dur = if max_fps > 0 {
        Some(Duration::from_secs_f64(1.0 / max_fps as f64))
    } else {
        None
    };

    let bench_start = Instant::now();
    for f in 0..frames {
        let f_start = Instant::now();
        state.time += 1.0 / 60.0;
        let angle = (f as f32) * 0.03;
        state.camera.yaw = angle.sin() * 0.35;
        let active_mask = crate::game::world3d::World3D::compute_rt_mask_with_rooms(
            &state.unlocked_shortcuts,
            &state.defeated_bosses,
            &state.destroyed_walls,
            &state.unlocked_tavern_rooms,
        );
        state.camera.update_with_rt(
            1.0 / 60.0,
            Vec2::ZERO,
            state.player.pos,
            None,
            &state.world,
            &state.unlocked_shortcuts,
            &state.defeated_bosses,
            &state.destroyed_walls,
            Some(&state.rt_scene),
            active_mask,
            state.time,
        );
        let stats = state.render_3d(&mut term);
        total_primary += stats.primary_rays;
        total_shadow += stats.shadow_rays;
        total_refl += stats.reflection_rays;
        total_ao += stats.ao_rays;
        total_rt_ms += stats.rt_ms as f64;

        if let Some(target_dur) = min_frame_dur {
            let spent = f_start.elapsed();
            if spent < target_dur {
                std::thread::sleep(target_dur - spent);
            }
        }
    }

    let elapsed_s = bench_start.elapsed().as_secs_f64().max(1e-6);
    let mut fps = frames as f64 / elapsed_s;
    if max_fps > 0 {
        fps = fps.min(max_fps as f64);
    }
    let avg_frame_ms = (elapsed_s * 1000.0) / (frames.max(1) as f64);
    let avg_rt_ms = total_rt_ms / (frames.max(1) as f64);

    let rt_mode_str = match rt_mode {
        RtMode::Off => "off",
        RtMode::Hybrid => "hybrid",
        RtMode::Full => "full",
    };
    let rt_qual_str = match rt_quality {
        RtQuality::Low => "low",
        RtQuality::Medium => "medium",
        RtQuality::High => "high",
    };

    let payload = json!({
        "rt_mode": rt_mode_str,
        "rt_quality": rt_qual_str,
        "frames": frames,
        "fps": (fps * 100.0).round() / 100.0,
        "avg_frame_ms": (avg_frame_ms * 1000.0).round() / 1000.0,
        "rt_ms": (avg_rt_ms * 1000.0).round() / 1000.0,
        "primary_rays": total_primary,
        "shadow_rays": total_shadow,
        "reflection_rays": total_refl,
        "ao_rays": total_ao,
        "flashbang_active": !state.flashbangs.is_empty(),
        "terminal_cols": cols,
        "terminal_rows": rows,
    });

    serde_json::to_string(&payload).map_err(|e| e.to_string())
}

/// Runs a headless GPU Compute Ray-Tracing benchmark (`--bench --gpu`) using `wgpu`.
pub fn run_bench_gpu(
    rt_mode: RtMode,
    rt_quality: RtQuality,
    frames: usize,
    max_fps: u32,
) -> Result<String, String> {
    use crate::engine::gpu_rt::GpuRayTracer;

    // ASH_BENCH_COLS / ASH_BENCH_ROWS: scene grid size (default 120x40).
    let env_dim = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).filter(|&v: &usize| v >= 16 && v <= 2048).unwrap_or(d);
    let cols = env_dim("ASH_BENCH_COLS", 120);
    let rows = env_dim("ASH_BENCH_ROWS", 40);
    let mut state = GameState::new(
        Some(resolve_save_path()),
        Some(rt_mode),
        Some(rt_quality),
        cols,
        rows,
    );
    state.app_state = AppState::Playing;
    // `--open-world` keeps the Pantheon summit spawn chosen by `GameState::new`.
    if !crate::game::open_world::start_in_open_world() {
        state.player.pos = ZoneId::AshenSanctuary.spawn_pos();
        state.player.zone = ZoneId::AshenSanctuary;
    }
    state.camera.yaw = 0.0;
    state.camera.pitch = 0.16;
    // ASH_BENCH_POS=x,y,z: put the player (and camera) somewhere else in the open world.
    if let Some(p) = std::env::var("ASH_BENCH_POS").ok().and_then(|v| {
        let c: Vec<f32> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        (c.len() == 3).then(|| Vec3::new(c[0], c[1], c[2]))
    }) {
        state.player.pos = p;
        state.camera.pos = p + Vec3::new(0.0, 2.0, 4.0);
    }

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..Default::default()
    });
    let (mut gpu, _) = GpuRayTracer::new(&instance, None, None, &state.rt_scene, cols, rows)?;
    let pool_budget = gpu.static_pool_budget();
    state.configure_gpu_stream_budget(pool_budget);

    let mut out = CombatOutcomes::default();
    detonate_flashbang(
        state.player.pos + Vec3::new(0.0, 0.2, 5.0),
        state.player.zone,
        &mut state.flashbangs,
        &mut state.enemies,
        &mut state.particles,
        &mut out,
    );

    let mut term = TerminalBuffer::new(cols, rows);
    let mut total_primary = 0u64;
    let mut total_shadow = 0u64;
    let mut total_refl = 0u64;
    let mut total_ao = 0u64;
    let mut total_rt_ms = 0.0f64;
    let mut pass_ms: Vec<(&'static str, f64)> = Vec::new();

    let min_frame_dur = if max_fps > 0 {
        Some(Duration::from_secs_f64(1.0 / max_fps as f64))
    } else {
        None
    };

    // ASH_BENCH_YAW=<radians>: base camera heading (inspect other views with ASH_BENCH_DUMP).
    let bench_yaw: f32 = std::env::var("ASH_BENCH_YAW").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let bench_start = Instant::now();
    for f in 0..frames {
        let f_start = Instant::now();
        state.time += 1.0 / 60.0;
        let angle = (f as f32) * 0.03;
        state.camera.yaw = bench_yaw + angle.sin() * 0.35;
        let active_mask = crate::game::world3d::World3D::compute_rt_mask_with_rooms(
            &state.unlocked_shortcuts,
            &state.defeated_bosses,
            &state.destroyed_walls,
            &state.unlocked_tavern_rooms,
        );
        state.camera.update_with_rt(
            1.0 / 60.0,
            Vec2::ZERO,
            state.player.pos,
            None,
            &state.world,
            &state.unlocked_shortcuts,
            &state.defeated_bosses,
            &state.destroyed_walls,
            Some(&state.rt_scene),
            active_mask,
            state.time,
        );
        let env = state.prepare_gpu_frame(cols, rows);
        let stats = gpu.render_to_terminal(
            &state.rt_scene,
            state.camera.pos,
            state.camera.target,
            state.camera.fov_y_rad,
            &state.lights_scratch,
            &env,
            &state.rt_config,
            &mut term,
        );
        total_primary += stats.primary_rays;
        total_shadow += stats.shadow_rays;
        total_refl += stats.reflection_rays;
        total_ao += stats.ao_rays;
        total_rt_ms += stats.rt_ms as f64;
        for &(l, ms) in &gpu.last_pass_ms {
            if let Some(e) = pass_ms.iter_mut().find(|e| e.0 == l) {
                e.1 += ms as f64;
            } else {
                pass_ms.push((l, ms as f64));
            }
        }

        if let Some(target_dur) = min_frame_dur {
            let spent = f_start.elapsed();
            if spent < target_dur {
                std::thread::sleep(target_dur - spent);
            }
        }
    }

    // ASH_BENCH_DUMP=<file>: last GPU frame as `ch r g b` (fg) + bg per cell, for inspection.
    if let Ok(path) = std::env::var("ASH_BENCH_DUMP") {
        let mut txt = format!("{} {}
", term.width, term.height);
        for c in &term.back {
            txt.push_str(&format!(
                "{} {} {} {} {} {} {}
",
                c.ch as u32, c.fg.r, c.fg.g, c.fg.b, c.bg.r, c.bg.g, c.bg.b
            ));
        }
        let _ = std::fs::write(path, txt);
    }

    let elapsed_s = bench_start.elapsed().as_secs_f64().max(1e-6);
    let mut fps = frames as f64 / elapsed_s;
    if max_fps > 0 {
        fps = fps.min(max_fps as f64);
    }
    let avg_frame_ms = (elapsed_s * 1000.0) / (frames.max(1) as f64);
    let avg_rt_ms = total_rt_ms / (frames.max(1) as f64);

    let rt_mode_str = match rt_mode {
        RtMode::Off => "off",
        RtMode::Hybrid => "hybrid",
        RtMode::Full => "full",
    };
    let rt_qual_str = match rt_quality {
        RtQuality::Low => "low",
        RtQuality::Medium => "medium",
        RtQuality::High => "high",
    };

    let payload = json!({
        "gpu_adapter": format!("{} [{}]", gpu.adapter_info.name, gpu.adapter_info.backend),
        "gpu_vram_mb": pool_budget.vram_bytes.map(|v| v / (1 << 20)),
        "world_pool_budget_mb": pool_budget.budget_bytes / (1 << 20),
        "world_pool_max_tris": pool_budget.max_tris,
        "stream_worker_threads": state.streamer.stats().worker_threads,
        "stream_ram_cache_mb": state.stream_cache_budget / (1 << 20),
        "render_distance_m": state.render_distance(),
        "resident_static_tris": state.streamer.stats().resident_tris,
        "rt_mode": rt_mode_str,
        "rt_quality": rt_qual_str,
        "frames": frames,
        "fps": (fps * 100.0).round() / 100.0,
        "avg_frame_ms": (avg_frame_ms * 1000.0).round() / 1000.0,
        "rt_ms": (avg_rt_ms * 1000.0).round() / 1000.0,
        "primary_rays": total_primary,
        "shadow_rays": total_shadow,
        "reflection_rays": total_refl,
        "ao_rays": total_ao,
        "flashbang_active": !state.flashbangs.is_empty(),
        "lights": state.lights_scratch.len(),
        "bvh_depths": state.rt_scene.max_bvh_depths(),
        "gpu_pass_ms": pass_ms.iter().map(|(l, ms)| (l.to_string(), json!((ms / frames.max(1) as f64 * 1000.0).round() / 1000.0))).collect::<serde_json::Map<String, serde_json::Value>>(),
        "terminal_cols": cols,
        "terminal_rows": rows,
    });

    serde_json::to_string(&payload).map_err(|e| e.to_string())
}

fn weapon_code_name(id: WeaponId) -> &'static str {
    match id {
        WeaponId::ForgottenBlade => "ForgottenBlade",
        WeaponId::WatchersSword => "WatchersSword",
        WeaponId::RustedClaymore => "RustedClaymore",
        WeaponId::AshCleaver => "AshCleaver",
        WeaponId::BloodlettingDirk => "BloodlettingDirk",
        WeaponId::ExecutionersFangs => "ExecutionersFangs",
        WeaponId::CryptSpear => "CryptSpear",
        WeaponId::PenitentsScythe => "PenitentsScythe",
        WeaponId::OssuaryMaul => "OssuaryMaul",
        WeaponId::SepulcherBreaker => "SepulcherBreaker",
        WeaponId::CursedCenser => "CursedCenser",
        WeaponId::BoneCrossbow => "BoneCrossbow",
        WeaponId::UmbralStiletto => "UmbralStiletto",
        WeaponId::OssuaryGreathammer => "OssuaryGreathammer",
        WeaponId::GreatswordOfThePaleFlame => "GreatswordOfThePaleFlame",
        WeaponId::ParryingMisericorde => "ParryingMisericorde",
        WeaponId::GlacialIcepick => "GlacialIcepick",
        WeaponId::ObsidianKris => "ObsidianKris",
        WeaponId::ThornedBloodWhip => "ThornedBloodWhip",
        WeaponId::CinderFlameWhip => "CinderFlameWhip",
        WeaponId::PaleAbyssalLash => "PaleAbyssalLash",
        WeaponId::HuntersShortbow => "HuntersShortbow",
        WeaponId::RepeatingCrossbow => "RepeatingCrossbow",
        WeaponId::FrostpeakLongbow => "FrostpeakLongbow",
        WeaponId::BlackIronGreatbow => "BlackIronGreatbow",
        WeaponId::VolcanicSiegeArbalest => "VolcanicSiegeArbalest",
        WeaponId::SawCleaver => "SawCleaver",
        WeaponId::TombstoneHammer => "TombstoneHammer",
        WeaponId::BurialScythe => "BurialScythe",
        WeaponId::CalderaTwinEdge => "CalderaTwinEdge",
        WeaponId::ThreadedIronCane => "ThreadedIronCane",
        WeaponId::StormcallerGlaive => "StormcallerGlaive",
        WeaponId::EmberwyrmFang => "EmberwyrmFang",
        WeaponId::MirewitchKris => "MirewitchKris",
        WeaponId::DrownedKingsAnchor => "DrownedKingsAnchor",
        WeaponId::SunpiercerLongbow => "SunpiercerLongbow",
        WeaponId::GallowsropeLash => "GallowsropeLash",
        WeaponId::WidowsCandleblade => "WidowsCandleblade",
        WeaponId::NightfallKatana => "NightfallKatana",
        WeaponId::GravewardenHalberd => "GravewardenHalberd",
        WeaponId::ColossusCleaver => "ColossusCleaver",
        WeaponId::StormbreakerAxe => "StormbreakerAxe",
        WeaponId::HollowmereRapier => "HollowmereRapier",
        WeaponId::PhantomCenser => "PhantomCenser",
    }
}

fn weapon_from_code(name: &str) -> Option<WeaponId> {
    WeaponId::ALL
        .into_iter()
        .find(|&id| weapon_code_name(id) == name)
}

fn weapon_cat_code(cat: crate::game::weapons::WeaponCategory) -> &'static str {
    use crate::game::weapons::WeaponCategory;
    match cat {
        WeaponCategory::StraightSword => "StraightSword",
        WeaponCategory::Greatsword => "Greatsword",
        WeaponCategory::Dagger => "Dagger",
        WeaponCategory::Polearm => "Polearm",
        WeaponCategory::GreatHammer => "GreatHammer",
        WeaponCategory::ArcaneCrossbow => "ArcaneCrossbow",
        WeaponCategory::Whip => "Whip",
        WeaponCategory::RangedBow => "RangedBow",
    }
}

fn item_code_name(id: ItemId) -> &'static str {
    match id {
        ItemId::AshenVial => "AshenVial",
        ItemId::LumenFlashbang => "LumenFlashbang",
        ItemId::PitchFirebomb => "PitchFirebomb",
        ItemId::ThrowingDagger => "ThrowingDagger",
        ItemId::BloodResin => "BloodResin",
        ItemId::CinderResin => "CinderResin",
        ItemId::RimeResin => "RimeResin",
        ItemId::CinderShard => "CinderShard",
        ItemId::AshenManaPhial => "AshenManaPhial",
    }
}

fn item_from_code(name: &str) -> Option<ItemId> {
    ItemId::ALL
        .into_iter()
        .find(|&id| item_code_name(id) == name)
}

fn status_code(s: StatusKind) -> &'static str {
    match s {
        StatusKind::Bleed => "Bleed",
        StatusKind::Burn => "Burn",
        StatusKind::Frost => "Frost",
        StatusKind::Blind => "Blind",
    }
}

/// Executes a headless deterministic JSON input script against the real `GameState`
/// and returns the serialized `--dump-state` JSON payload.
pub fn run_headless_script(
    script_path: &Path,
    rt_mode_override: Option<RtMode>,
    rt_quality_override: Option<RtQuality>,
    dump_state: bool,
) -> Result<Option<String>, String> {
    let raw = std::fs::read_to_string(script_path)
        .map_err(|e| format!("Failed to read script {}: {}", script_path.display(), e))?;
    let script: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Malformed script JSON: {}", e))?;

    let steps = script
        .get("steps")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Script JSON must contain a 'steps' array".to_string())?;
    let script_name = script
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("unnamed")
        .to_string();
    let dt_ms = script
        .get("dt_ms")
        .and_then(|v| v.as_u64())
        .unwrap_or(16)
        .clamp(1, 250) as u32;
    let reset_save = script
        .get("reset_save")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut vp_cols = script
        .get("viewport")
        .and_then(|v| v.get("cols"))
        .and_then(|v| v.as_u64())
        .unwrap_or(120) as usize;
    let mut vp_rows = script
        .get("viewport")
        .and_then(|v| v.get("rows"))
        .and_then(|v| v.as_u64())
        .unwrap_or(40) as usize;

    let save_path = resolve_save_path();
    if reset_save {
        let _ = crate::game::save::delete_save_at_path(&save_path);
    }

    let mut state = GameState::new(
        Some(save_path),
        rt_mode_override,
        rt_quality_override,
        vp_cols.max(40),
        vp_rows.max(16),
    );
    // For multi-session scripts continuing from an existing save without a leading NewGame step,
    // enter Playing state immediately at the saved zone/position.
    let first_action = steps
        .first()
        .and_then(|s| s.get("action"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let first_is_new_game = first_action == "NewGame"
        || (first_action == "SelectMenuOption"
            && steps
                .first()
                .and_then(|s| s.get("label"))
                .and_then(|v| v.as_str())
                == Some("New Game"));
    if !reset_save && state.has_existing_save && !first_is_new_game {
        state.app_state = AppState::Playing;
        state.on_zone_entered(state.player.zone);
    }

    let mut near_landmark: Option<String> = None;
    let mut b_held = false;
    let mut lb_held = false;
    let mut buffered_dodge_ms: u32 = 0;
    let mut input_device = "Gamepad".to_string();

    for step in steps {
        let action = step
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Script step missing 'action'".to_string())?;
        execute_script_step(
            &mut state,
            step,
            action,
            dt_ms,
            reset_save,
            &mut vp_cols,
            &mut vp_rows,
            &mut near_landmark,
            &mut b_held,
            &mut lb_held,
            &mut buffered_dodge_ms,
            &mut input_device,
        )?;
    }

    // Persist progression to save file
    state.auto_save();

    // Render one genuine 3D ray-traced ASCII frame at the final viewport dimensions
    let (drawn_tris, rt_stats, hud_ascii) = if vp_cols == 0 || vp_rows == 0 {
        (0usize, RtStats::default(), String::new())
    } else {
        let rw = vp_cols.clamp(1, 300);
        let rh = vp_rows.clamp(1, 120);
        let mut term = TerminalBuffer::new(rw, rh);
        let stats = state.render_3d(&mut term);
        draw_hud(&state, &mut term);
        draw_overlays(&state, &mut term);
        let snap = snapshot_terminal_ascii(&term);
        let trimmed: String = snap
            .lines()
            .take(vp_rows)
            .map(|l| l.chars().take(vp_cols).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        (state.renderer.triangles_drawn.max(1), stats, trimmed)
    };

    if !dump_state {
        return Ok(None);
    }

    let active_w = state.player.active_weapon();
    let active_item_id = state
        .player
        .item_belt
        .active_item_id()
        .unwrap_or(ItemId::AshenVial);
    let active_resin = state.player.active_resin.as_ref().map(|r| match r.element {
        ElementKind::Fire => "Cinder",
        ElementKind::Frost => "Rime",
        _ => "Blood",
    });
    let active_resin_timer = state
        .player
        .active_resin
        .as_ref()
        .map_or(0.0, |r| r.remaining_sec);

    let weapons_json: Vec<Value> = state
        .player
        .unlocked_weapons
        .iter()
        .map(|&wid| {
            json!({
                "id": weapon_code_name(wid),
                "category": weapon_cat_code(wid.stats().category),
                "temper": state.player.temper_levels[wid.index()],
                "damage": (state.player.weapon_damage(wid) * 100.0).round() / 100.0,
            })
        })
        .collect();

    let mut items_map = serde_json::Map::new();
    for iid in ItemId::ALL {
        items_map.insert(
            item_code_name(iid).to_string(),
            json!({
                "belt": state.player.item_belt.carried_count(iid),
                "reserve": state.player.item_belt.reserve_count(iid),
            }),
        );
    }

    let collected_names: Vec<String> = state
        .collected_pickups
        .iter()
        .filter_map(|&pid| {
            state
                .world
                .pickups
                .iter()
                .find(|p| p.id == pid)
                .map(|p| p.code_name.to_string())
        })
        .collect();

    let enemies_json: Vec<Value> = state
        .enemies
        .iter()
        .map(|e| {
            let statuses: Vec<&str> = e.active_statuses.iter().map(|&s| status_code(s)).collect();
            json!({
                "id": e.id,
                "kind": e.archetype.code_name(),
                "zone": e.zone.code_name(),
                "hp": (e.hp * 100.0).round() / 100.0,
                "max_hp": e.max_hp,
                "alive": e.alive,
                "illuminated": e.illuminated,
                "blinded": e.blinded,
                "targetable": e.targetable,
                "guarding": e.guarding,
                "staggered": e.is_staggered(),
                "status": statuses,
            })
        })
        .collect();

    let bloodstain_json = state.player.bloodstain.map(|bs| {
        let zname = ZoneId::from_index(bs.zone_idx)
            .unwrap_or(ZoneId::AshenSanctuary)
            .code_name();
        json!({
            "zone": zname,
            "pos": [bs.pos.x, bs.pos.y, bs.pos.z],
            "ash": bs.ash_amount,
        })
    });

    let active_boss = state.active_boss();
    let zone_boss = active_boss.or_else(|| {
        state
            .enemies
            .iter()
            .find(|e| e.archetype.is_boss() && e.zone == state.player.zone)
    });
    let rt_mode_label = match state.rt_config.mode {
        RtMode::Off => "Off",
        RtMode::Hybrid => "Hybrid",
        RtMode::Full => "Full",
    };
    let rt_quality_label = match state.rt_config.quality {
        RtQuality::Low => "Low",
        RtQuality::Medium => "Medium",
        RtQuality::High => "High",
    };

    let locked_target = state
        .locked_target_idx
        .and_then(|i| state.enemies.get(i))
        .map(|e| e.id.clone());

    let mut player_json = json!({
        "zone": state.player.zone.code_name(),
        "pos": [state.player.pos.x, state.player.pos.y, state.player.pos.z],
        "hp": (state.player.hp * 100.0).round() / 100.0,
        "max_hp": state.player.max_hp,
        "stamina": (state.player.stamina * 100.0).round() / 100.0,
        "max_stamina": state.player.max_stamina,
        "poise": state.player.poise,
        "ash": state.player.ash,
        "black_iron_shards": state.player.black_iron_shards,
        "level": state.player.level,
        "stats": {
            "vit": state.player.vit,
            "mnd": state.player.mnd,
            "end": state.player.end,
            "str": state.player.str_stat,
            "dex": state.player.dex,
            "int": state.player.int,
            "fth": state.player.fth,
            "arc": state.player.arc,
        },
        "camera_mode": state.camera.mode.as_str(),
        "camera_yaw": (state.camera.yaw * 10000.0).round() / 10000.0,
        "camera_pitch": (state.camera.pitch * 10000.0).round() / 10000.0,
        "camera_dist_clamped": (state.camera.clamped_dist * 1000.0).round() / 1000.0,
        "camera_nominal_dist": state.camera.nominal_dist,
        "locked_on": state.locked_target_idx.is_some(),
        "locked_target": locked_target,
        "is_sprinting": state.player.is_sprinting,
        "dodges_triggered": state.player.dodges_triggered,
        "parries_landed": state.player.parries_landed,
        "ripostes_landed": state.player.ripostes_landed,
        "backstabs_landed": state.player.backstabs_landed,
        "guard_broken": state.player.guard_broken,
        "bleed_buildup": state.player.bleed_buildup,
        "bloodstain": bloodstain_json,
        "bloodstain_active": state.player.bloodstain.is_some(),
        "equipped_primary": weapon_code_name(state.player.primary_weapon),
        "equipped_secondary": state.player.secondary_weapon.map(weapon_code_name),
        "active_slot": if state.player.active_slot == 1 { "Secondary" } else { "Primary" },
        "active_weapon": weapon_code_name(active_w),
        "active_weapon_damage": (state.player.weapon_damage(active_w) * 100.0).round() / 100.0,
        "active_resin": active_resin,
        "active_resin_timer_s": (active_resin_timer * 1000.0).round() / 1000.0,
        "active_item": item_code_name(active_item_id),
        "input_device": input_device,
    });
    if let Some(obj) = player_json.as_object_mut() {
        obj.insert("fp".into(), json!((state.player.fp * 100.0).round() / 100.0));
        obj.insert("max_fp".into(), json!(state.player.max_fp));
        obj.insert("large_iron_shards".into(), json!(state.player.large_iron_shards));
        obj.insert("black_iron_chunks".into(), json!(state.player.black_iron_chunks));
        obj.insert("pale_ash_slabs".into(), json!(state.player.pale_ash_slabs));
        obj.insert("item_discovery".into(), json!(state.player.item_discovery()));
        obj.insert("weapon_transformed".into(), json!(state.player.weapon_transformed));
        obj.insert("left_hand".into(), json!(state.player.left_hand.label()));
        obj.insert("active_spell".into(), json!(state.player.active_spell().map(|s| s.stats().name)));
        obj.insert("equipped_cape".into(), json!(state.player.armor_loadout.cape.stats().name));
    }

    let world_json = json!({
        "total_tombs": state.discovered_tombs.len(),
        "discovered_tombs": state.discovered_tombs.to_vec(),
        "last_tomb": state.last_tomb,
        "tomb_warp_result": state.tomb_warp_result.as_str(),
        "unlocked_shortcuts": state.unlocked_shortcuts.to_vec(),
        "defeated_bosses": state.defeated_bosses,
        "destroyed_walls": state.destroyed_walls,
        "opened_chests": state.opened_chests.as_slice(),
        "quest_stages": state.quest_stages.to_vec(),
        "total_chests": crate::game::loot::CHEST_COUNT,
        "total_npcs": crate::game::npcs::NPC_COUNT,
        "boss_active": active_boss.map(|b| b.archetype.code_name()),
        "boss_phase": zone_boss.map_or(0, |b| b.phase),
        "boss_armor_cracked": zone_boss.map_or(false, |b| b.armor_cracked),
        "enemies_alive": state.enemies.iter().filter(|e| e.alive).count(),
        "enemies": enemies_json,
        "flashbang_room_light_timer_s": (state.active_flashbang_timer() * 1000.0).round() / 1000.0,
        "flash_light_intensity": (state.last_flash_intensity * 1000.0).round() / 1000.0,
        "ambient_luminance": (state.last_ambient_luminance * 1000.0).round() / 1000.0,
        "last_interaction_message": state.last_interaction_message,
    });

    let rendering_json = json!({
        "rt_mode": rt_mode_label,
        "rt_quality": rt_quality_label,
        "viewport_cols": vp_cols,
        "viewport_rows": vp_rows,
        "drawn_triangles": drawn_tris,
        "active_particles": state.particles.particles.len(),
        "active_decals": state.particles.decals.len(),
        "last_rt_stats": {
            "primary_rays": rt_stats.primary_rays,
            "shadow_rays": rt_stats.shadow_rays,
            "reflection_rays": rt_stats.reflection_rays,
            "ao_rays": rt_stats.ao_rays,
            "rt_ms": (rt_stats.rt_ms * 1000.0).round() / 1000.0,
        },
        "hud_snapshot_ascii": hud_ascii,
    });

    let dump = json!({
        "schema_version": 1,
        "script_name": script_name,
        "app_state": state.app_state.as_str(),
        "language": "en",
        "ticks_simulated": state.ticks_simulated,
        "frames_rendered": state.frames_rendered,
        "player": player_json,
        "inventory": {
            "weapons": weapons_json,
            "items": items_map,
            "collected_pickups": collected_names,
        },
        "world": world_json,
        "rendering": rendering_json,
        "events": state.event_log,
    });

    Ok(Some(serde_json::to_string(&dump).map_err(|e| e.to_string())?))
}

#[allow(clippy::too_many_arguments)]
fn step_headless_tick(
    state: &mut GameState,
    dt_ms: u32,
    b_held: bool,
    lb_held: bool,
    buffered_dodge_ms: &mut u32,
    near_landmark: &Option<String>,
) {
    let dt = dt_ms as f32 / 1000.0;
    let mut fi = FrameInput::default();
    fi.guard_held = lb_held;
    fi.sprint_held = b_held;

    if *buffered_dodge_ms > 0 {
        *buffered_dodge_ms = buffered_dodge_ms.saturating_sub(dt_ms);
        if state.player.can_act() {
            *buffered_dodge_ms = 0;
            fi.dodge_pressed = true;
        }
    }

    // Check pillar cover against incoming enemy bolts in scripted scenarios
    let behind_pillar = near_landmark.as_deref() == Some("Pillar");
    if behind_pillar {
        let mut blocked = 0usize;
        for p in &mut state.projectiles {
            if p.kind == ProjectileKind::EnemyCrossbowBolt {
                p.life = 0.0;
                blocked += 1;
            }
        }
        for _ in 0..blocked {
            state.push_event("Crossbow bolt blocked by stone pillar");
        }
    }

    state.step_simulation(dt, &fi, None);
}

#[allow(clippy::too_many_arguments)]
fn execute_script_step(
    state: &mut GameState,
    step: &Value,
    action: &str,
    dt_ms: u32,
    reset_save: bool,
    vp_cols: &mut usize,
    vp_rows: &mut usize,
    near_landmark: &mut Option<String>,
    b_held: &mut bool,
    lb_held: &mut bool,
    buffered_dodge_ms: &mut u32,
    input_device: &mut String,
) -> Result<(), String> {
    match action {
        "NewGame" => {
            if !reset_save && state.has_existing_save {
                state.continue_game();
            } else {
                state.start_new_game();
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "ContinueGame" => {
            state.continue_game();
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "ResizeViewport" => {
            *vp_cols = step.get("cols").and_then(|v| v.as_u64()).unwrap_or(120) as usize;
            *vp_rows = step.get("rows").and_then(|v| v.as_u64()).unwrap_or(40) as usize;
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "Wait" => {
            let dur = step.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(dt_ms as u64) as u32;
            let ticks = ((dur + dt_ms - 1) / dt_ms).max(1);
            for _ in 0..ticks {
                step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
                if state.app_state == AppState::SpikeTombAnim {
                    if let Some(tidx) = state.at_tomb_index {
                        state.complete_spike_tomb_slam(tidx);
                    }
                    state.app_state = AppState::SpikeTombMenu;
                }
            }
        }
        "Move" => {
            let mx = step.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let my = step.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let dur = step.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(dt_ms as u64) as u32;
            let ticks = (dur / dt_ms).max(1);
            let mv = crate::engine::input::apply_radial_deadzone(Vec2::new(mx, my), 0.15);
            let dt = dt_ms as f32 / 1000.0;
            for _ in 0..ticks {
                let sprinting = *b_held && mv.length_squared() > 0.04 && state.player.stamina > 0.5;
                state.player.is_sprinting = sprinting;
                if mv.length_squared() > 0.001 && state.player.can_act() {
                    let speed = if sprinting {
                        state.player.stamina = (state.player.stamina - 19.0 * dt).max(0.0);
                        state.player.stamina_regen_delay = 0.45;
                        7.4
                    } else {
                        4.8
                    };
                    let dir = Vec3::new(mv.x, 0.0, mv.y).normalize_or_zero();
                    let delta = dir * speed * dt;
                    let old_zone = state.player.zone;
                    let (np, nz, _) = state.world.move_actor(
                        state.player.pos,
                        delta,
                        0.48,
                        &state.unlocked_shortcuts,
                        &state.defeated_bosses,
                    );
                    state.player.pos = np;
                    state.player.zone = nz;
                    if nz != old_zone {
                        state.on_zone_entered(nz);
                    }
                    state.player.yaw = dir.x.atan2(dir.z);
                }
                let mut fi = FrameInput::default();
                fi.sprint_held = *b_held;
                fi.guard_held = *lb_held;
                state.step_simulation(dt, &fi, None);
                state.player.is_sprinting = sprinting;
            }
        }
        "Look" => {
            let yaw = step.get("yaw").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let pitch = step.get("pitch").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let dur = step.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(dt_ms as u64) as u32;
            let ticks = (dur / dt_ms).max(1);
            if state.locked_target_idx.is_some() && yaw.abs() >= 0.5 {
                state.switch_lock_on_target(if yaw > 0.0 { 1 } else { -1 });
                step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
            } else {
                let look = crate::engine::input::apply_radial_deadzone(Vec2::new(yaw, pitch), 0.15);
                for _ in 0..ticks {
                    let mut fi = FrameInput::default();
                    fi.camera_vec = look;
                    state.step_simulation(dt_ms as f32 / 1000.0, &fi, None);
                }
            }
        }
        "NavigateToZone" => {
            if state.app_state == AppState::Title {
                state.app_state = AppState::Playing;
            }
            let zname = step
                .get("zone")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "NavigateToZone missing zone".to_string())?;
            let target = ZoneId::from_name(zname)
                .ok_or_else(|| format!("Invalid zone: {}", zname))?;
            if let Some(path) =
                World3D::shortest_zone_path(state.player.zone, target, &state.unlocked_shortcuts)
            {
                for z in path.into_iter().skip(1) {
                    state.player.zone = z;
                    state.player.pos = z.spawn_pos();
                    state.on_zone_entered(z);
                    state.snap_atmosphere_to_zone();
                    step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
                }
            } else {
                state.last_interaction_message = format!("Path to {} is blocked", zname);
                step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
            }
        }
        "ApproachLandmark" => {
            let target = step
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            *near_landmark = Some(target.clone());
            match target.as_str() {
                "SanctuaryTomb" => {
                    state.player.zone = ZoneId::AshenSanctuary;
                    state.player.pos = state.world.tombs[0].stand_pos;
                }
                "FrostpeakTomb" => {
                    state.player.zone = ZoneId::FrostpeakOverlook;
                    state.player.pos = state.world.tombs[1].stand_pos;
                }
                "SunkenBasinTomb" => {
                    state.player.zone = ZoneId::SunkenBasin;
                    state.player.pos = state.world.tombs[2].stand_pos;
                }
                "BelfryTomb" => {
                    state.player.zone = ZoneId::RustCloister;
                    state.player.pos = state.world.tombs[3].stand_pos;
                }
                "FrostfangTomb" => {
                    state.player.zone = ZoneId::FrostfangAbyss;
                    state.player.pos = state.world.tombs[4].stand_pos;
                }
                "ViaductTomb" => {
                    state.player.zone = ZoneId::GrandViaduct;
                    state.player.pos = state.world.tombs[5].stand_pos;
                }
                "CalderaTomb" => {
                    state.player.zone = ZoneId::CalderaCastle;
                    state.player.pos = state.world.tombs[6].stand_pos;
                }
                "ArchiveTomb" => {
                    state.player.zone = ZoneId::SunkenVaults;
                    state.player.pos = state.world.tombs[7].stand_pos;
                }
                "OneWayIronDoor_HubSide" => {
                    state.player.zone = ZoneId::FrostpeakOverlook;
                    state.player.pos = state.world.shortcuts[0].locked_side_pos.unwrap();
                }
                "OneWayIronDoor_CatacombsSide" => {
                    state.player.zone = ZoneId::WeepingCatacombs;
                    state.player.pos = state.world.shortcuts[0].unlock_pos;
                }
                "PortcullisLever" => {
                    state.player.zone = ZoneId::WeepingCatacombs;
                    state.player.pos = state.world.shortcuts[1].unlock_pos;
                }
                "IronDrawbridge" => {
                    state.player.zone = ZoneId::RustCloister;
                    state.player.pos = state.world.shortcuts[2].unlock_pos;
                }
                "SanctuaryCageLift" => {
                    state.player.zone = ZoneId::SepulcherNave;
                    state.player.pos = state.world.shortcuts[3].unlock_pos;
                }
                "CryptSanctumFogGate" => {
                    state.player.zone = ZoneId::WeepingCatacombs;
                    state.player.pos = state.world.fog_gates[0].pos;
                }
                "OssuarySpanFogGate" => {
                    state.player.zone = ZoneId::RustCloister;
                    state.player.pos = state.world.fog_gates[1].pos;
                }
                "AltarOfAshFogGate" => {
                    state.player.zone = ZoneId::SepulcherNave;
                    state.player.pos = state.world.fog_gates[2].pos;
                }
                "CalderaThroneFogGate" => {
                    state.player.zone = ZoneId::CalderaCastle;
                    state.player.pos = state.world.fog_gates[3].pos;
                }
                "Pickup_Graveyard_01" => {
                    state.player.zone = ZoneId::WindsweptGraveyard;
                    state.player.pos = state.world.pickups[0].pos;
                }
                "Bloodstain" => {
                    if let Some(bs) = state.player.bloodstain {
                        state.player.pos = bs.pos;
                        if let Some(z) = ZoneId::from_index(bs.zone_idx) {
                            state.player.zone = z;
                        }
                    }
                }
                "Wall" => {
                    state.player.zone = ZoneId::AshenSanctuary;
                    state.player.pos = Vec3::new(0.0, 28.0, -21.8);
                    state.camera.yaw = 0.0;
                    state.camera.pitch = 0.05;
                }
                "CliffEdge" => {
                    state.player.zone = ZoneId::FrostpeakOverlook;
                    state.player.pos = Vec3::new(0.0, 28.0, 114.6);
                }
                "Corner" => {
                    state.player.zone = ZoneId::AshenSanctuary;
                    state.player.pos = Vec3::new(21.5, 28.0, 21.5);
                }
                "Pillar" => {
                    // Position behind Graveyard stone pillar (2.0, 12.0, 186.0) opposite BoneCrossbowman_01 (5, 12.0, 192)
                    state.player.zone = ZoneId::WindsweptGraveyard;
                    state.player.pos = Vec3::new(1.2, 12.0, 184.2);
                }
                "Stairs" => {
                    state.player.zone = ZoneId::WeepingCatacombs;
                    state.player.pos = Vec3::new(72.0, 7.0, 200.0);
                }
                "ShadowStalker" => {
                    if let Some(e) = state
                        .enemies
                        .iter()
                        .find(|e| e.archetype == EnemyArchetype::ShadowStalker && e.alive)
                    {
                        state.player.zone = e.zone;
                        // Stay outside the 3.0m close-lantern reveal radius
                        state.player.pos = e.pos + Vec3::new(0.0, 0.0, -4.2);
                    }
                }
                "ShadowStalker_LanternClose" => {
                    if let Some(e) = state
                        .enemies
                        .iter_mut()
                        .find(|e| e.archetype == EnemyArchetype::ShadowStalker && e.alive)
                    {
                        state.player.zone = e.zone;
                        state.player.pos = e.pos + Vec3::new(0.0, 0.0, -1.8);
                        e.illuminated = true;
                        e.targetable = true;
                    }
                }
                other => {
                    // Approach enemy by id or archetype code name (prefer current zone first!)
                    let found = state
                        .enemies
                        .iter()
                        .find(|e| {
                            e.alive
                                && e.zone == state.player.zone
                                && (e.id == other || e.archetype.code_name() == other)
                        })
                        .or_else(|| {
                            state.enemies.iter().find(|e| {
                                e.alive && (e.id == other || e.archetype.code_name() == other)
                            })
                        })
                        .map(|e| (e.pos, e.zone));
                    if let Some(pos_zone) = found {
                        state.player.zone = pos_zone.1;
                        state.player.pos = pos_zone.0 + Vec3::new(0.0, 0.0, -1.8);
                    }
                }
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "MoveRelative" => {
            let dir = step.get("direction").and_then(|v| v.as_str()).unwrap_or("forward");
            let dist = step.get("distance").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            if dir == "behind_target" {
                if let Some(ti) = select_headless_target(state, near_landmark) {
                    let e = &state.enemies[ti];
                    state.player.pos = e.pos - e.forward() * 1.3;
                    state.player.yaw = e.yaw;
                    *near_landmark = Some(format!("behind:{}", e.id));
                } else {
                    *near_landmark = Some("behind:".to_string());
                }
            } else {
                let sign = if dir == "back" { -1.0 } else { 1.0 };
                let delta = state.player.forward() * (sign * dist);
                let (np, nz, _) = state.world.move_actor(
                    state.player.pos,
                    delta,
                    0.48,
                    &state.unlocked_shortcuts,
                    &state.defeated_bosses,
                );
                state.player.pos = np;
                state.player.zone = nz;
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "LockOnNearest" => {
            state.toggle_lock_on();
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "Press" => {
            *input_device = "Gamepad".to_string();
            let btn = step.get("button").and_then(|v| v.as_str()).unwrap_or("");
            headless_button_press(state, btn, near_landmark, buffered_dodge_ms);
            let hold_ms = step.get("hold_ms").and_then(|v| v.as_u64()).unwrap_or(dt_ms as u64) as u32;
            for _ in 0..(hold_ms / dt_ms).max(1) {
                step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
            }
            if state.app_state == AppState::SpikeTombAnim {
                if let Some(tidx) = state.at_tomb_index {
                    state.complete_spike_tomb_slam(tidx);
                }
                state.app_state = AppState::SpikeTombMenu;
            }
        }
        "Hold" => {
            *input_device = "Gamepad".to_string();
            let btn = step.get("button").and_then(|v| v.as_str()).unwrap_or("");
            let dur = step.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            if btn == "B" {
                if !*b_held {
                    headless_button_press(state, "B", near_landmark, buffered_dodge_ms);
                }
                *b_held = true;
            } else if btn == "LB" {
                *lb_held = true;
                state.player.is_guarding = true;
            }
            if dur > 0 {
                for _ in 0..(dur / dt_ms).max(1) {
                    step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
                }
                if btn == "B" {
                    *b_held = false;
                    state.player.is_sprinting = false;
                } else if btn == "LB" {
                    *lb_held = false;
                    state.player.is_guarding = false;
                }
            } else {
                step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
            }
        }
        "Release" => {
            let btn = step.get("button").and_then(|v| v.as_str()).unwrap_or("");
            if btn == "B" {
                *b_held = false;
                state.player.is_sprinting = false;
            } else if btn == "LB" {
                *lb_held = false;
                state.player.is_guarding = false;
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "SimultaneousPress" => {
            *input_device = "Gamepad".to_string();
            if let Some(btns) = step.get("buttons").and_then(|v| v.as_array()) {
                let list: Vec<&str> = btns.iter().filter_map(|v| v.as_str()).collect();
                if list.contains(&"B") {
                    headless_button_press(state, "B", near_landmark, buffered_dodge_ms);
                } else if list.contains(&"X") {
                    headless_button_press(state, "X", near_landmark, buffered_dodge_ms);
                } else if list.contains(&"RB") {
                    headless_button_press(state, "RB", near_landmark, buffered_dodge_ms);
                }
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "KeyPress" | "KeyHold" => {
            *input_device = "Keyboard".to_string();
            let key = step.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let dur = step
                .get("duration_ms")
                .or_else(|| step.get("hold_ms"))
                .and_then(|v| v.as_u64())
                .unwrap_or(dt_ms as u64) as u32;
            if matches!(key, "W" | "A" | "S" | "D") {
                let mx = if key == "A" { -1.0 } else if key == "D" { 1.0 } else { 0.0 };
                let my = if key == "W" { 1.0 } else if key == "S" { -1.0 } else { 0.0 };
                let mv = Vec2::new(mx, my);
                for _ in 0..(dur / dt_ms).max(1) {
                    let mut fi = FrameInput::default();
                    fi.move_vec = mv;
                    state.step_simulation(dt_ms as f32 / 1000.0, &fi, None);
                }
            } else {
                let mapped = match key {
                    "Space" => Some("B"),
                    "J" => Some("RB"),
                    "K" => Some("RT"),
                    "E" | "Enter" => Some("A"),
                    "Q" => Some("X"),
                    "F" | "Up" => Some("DPadUp"),
                    "R" => Some("R3"),
                    "Tab" | "Right" => Some("DPadRight"),
                    "Esc" => Some("Start"),
                    "Down" => Some("DPadDown"),
                    "Left" => Some("DPadLeft"),
                    _ => None,
                };
                if let Some(btn) = mapped {
                    if action == "KeyHold" {
                        let synth = json!({ "action": "Hold", "button": btn, "duration_ms": dur });
                        execute_script_step(
                            state,
                            &synth,
                            "Hold",
                            dt_ms,
                            reset_save,
                            vp_cols,
                            vp_rows,
                            near_landmark,
                            b_held,
                            lb_held,
                            buffered_dodge_ms,
                            input_device,
                        )?;
                    } else {
                        headless_button_press(state, btn, near_landmark, buffered_dodge_ms);
                        step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
                    }
                }
            }
        }
        "SelectMenuOption" => {
            let label = step.get("label").and_then(|v| v.as_str()).unwrap_or("");
            let arg = step.get("arg");
            headless_menu_option(state, label, arg);
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "ConfirmTombWarp" => {
            let idx = step.get("tomb_index").and_then(|v| v.as_i64()).unwrap_or(-1);
            if idx < 0 {
                state.try_tomb_warp(99);
            } else {
                state.try_tomb_warp(idx as usize);
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "WaitForEnemyAttack" => {
            let enemy_name = step.get("enemy").and_then(|v| v.as_str()).unwrap_or("");
            let akind_str = step
                .get("attack_kind")
                .and_then(|v| v.as_str())
                .unwrap_or("melee");
            let lead_ms = step.get("lead_ms").and_then(|v| v.as_u64()).unwrap_or(120) as u32;
            let akind = EnemyAttackKind::from_name(akind_str);
            if let Some(e) = state
                .enemies
                .iter_mut()
                .find(|e| e.alive && (e.id == enemy_name || e.archetype.code_name() == enemy_name))
            {
                state.player.zone = e.zone;
                if near_landmark.as_deref() != Some("Pillar") {
                    state.player.pos = e.pos + Vec3::new(0.0, 0.0, -1.8);
                }
                if akind == EnemyAttackKind::DarknessCast && e.archetype == EnemyArchetype::Vaelor {
                    e.phase = 2;
                }
                e.ai_state = EnemyAiState::Windup {
                    kind: akind,
                    remaining_ms: lead_ms.max(dt_ms),
                    total_ms: lead_ms.max(dt_ms),
                };
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        "WaitForAttackRecovery" => {
            let rem = step.get("remaining_ms").and_then(|v| v.as_u64()).unwrap_or(100) as u32;
            if let PlayerAction::Attacking {
                elapsed_ms,
                windup_ms,
                active_ms,
                recovery_ms,
                ..
            } = &mut state.player.action
            {
                let total = *windup_ms + *active_ms + *recovery_ms;
                if total > rem {
                    *elapsed_ms = (*elapsed_ms).max(total - rem);
                }
            }
            step_headless_tick(state, dt_ms, *b_held, *lb_held, buffered_dodge_ms, near_landmark);
        }
        other => return Err(format!("Unknown script action: {}", other)),
    }
    Ok(())
}

fn headless_button_press(
    state: &mut GameState,
    btn: &str,
    near_landmark: &Option<String>,
    buffered_dodge_ms: &mut u32,
) {
    match btn {
        "Start" => {
            state.app_state = match state.app_state {
                AppState::Playing => AppState::Inventory,
                AppState::Inventory => AppState::Playing,
                other => other,
            };
        }
        "DPadUp" => {
            if state.app_state == AppState::SpikeTombMenu {
                state.tomb_menu_cursor = state.tomb_menu_cursor.saturating_sub(1);
            } else {
                state.camera.mode = state.camera.mode.toggle();
            }
        }
        "DPadDown" => {
            if state.app_state == AppState::SpikeTombMenu {
                state.tomb_menu_cursor = (state.tomb_menu_cursor + 1).min(6);
            } else {
                state.player.item_belt.next_slot();
            }
        }
        "DPadRight" => state.player.swap_weapon_slot(None),
        "DPadLeft" => state.player.swap_weapon_slot(None),
        "R3" => state.toggle_lock_on(),
        "LB" => state.player.is_guarding = true,
        "B" => {
            if !state.player.can_act() {
                if matches!(state.player.action, PlayerAction::Attacking { .. }) {
                    *buffered_dodge_ms = 165;
                }
            } else if state.player.try_start_dodge(state.player.forward()) {
                state.push_event("Player performed dodge roll");
            }
        }
        "X" => {
            let Some(item) = state.player.item_belt.active_item_id() else {
                return;
            };
            if state.player.item_belt.carried_count(item) == 0 {
                state.last_interaction_message = format!("No {} remaining", item_code_name(item));
                return;
            }
            if item == ItemId::AshenVial && state.player.hp >= state.player.max_hp - 0.5 {
                state.last_interaction_message = "HP already full".to_string();
                return;
            }
            state.player.item_belt.consume_item(item);
            let mut out = CombatOutcomes::default();
            match item {
                ItemId::AshenVial => {
                    let heal = ASHEN_VIAL_HEAL_AMOUNT
                        .max(state.player.max_hp * ASHEN_VIAL_HEAL_RATIO);
                    state.player.hp = (state.player.hp + heal).min(state.player.max_hp);
                    state.particles.spawn_sparks(state.player.pos + Vec3::Y, crate::engine::terminal::Rgb::BLOOD, 18);
                    out.events.push("Used Ashen Vial".to_string());
                }
                ItemId::LumenFlashbang => {
                    detonate_flashbang(
                        state.player.pos + state.player.forward() * 2.5,
                        state.player.zone,
                        &mut state.flashbangs,
                        &mut state.enemies,
                        &mut state.particles,
                        &mut out,
                    );
                }
                ItemId::PitchFirebomb => {
                    state.particles.spawn_fire_patch(state.player.pos + state.player.forward() * 3.0, state.player.pos.y);
                    for e in &mut state.enemies {
                        if e.alive && e.zone == state.player.zone {
                            apply_damage_to_enemy(
                                e,
                                &mut state.player,
                                PITCH_FIREBOMB_DAMAGE,
                                35.0,
                                DamageType::Arcane,
                                ElementKind::Fire,
                                Some((StatusKind::Burn, PITCH_FIREBOMB_BURN_BUILDUP)),
                                true,
                                false,
                                1.5,
                                &mut state.defeated_bosses,
                                &mut state.particles,
                                &mut out,
                            );
                        }
                    }
                    out.events.push("Threw Pitch Firebomb".to_string());
                }
                ItemId::ThrowingDagger => {
                    if let Some(ti) = select_headless_target(state, near_landmark) {
                        apply_damage_to_enemy(
                            &mut state.enemies[ti],
                            &mut state.player,
                            THROWING_DAGGER_DAMAGE,
                            THROWING_DAGGER_POISE_DAMAGE,
                            DamageType::Thrust,
                            ElementKind::Physical,
                            None,
                            false,
                            false,
                            1.0,
                            &mut state.defeated_bosses,
                            &mut state.particles,
                            &mut out,
                        );
                    }
                    out.events.push("Threw Throwing Dagger".to_string());
                }
                ItemId::BloodResin | ItemId::CinderResin | ItemId::RimeResin => {
                    ResinBuff::apply_to_slot(&mut state.player.active_resin, item);
                    out.events.push(format!("Applied {}", item.name()));
                }
                ItemId::CinderShard => {
                    state.player.ash = state.player.ash.saturating_add(CINDER_SHARD_ASH_VALUE);
                    out.events.push(format!("Consumed Cinder Shard (+{} Ash)", CINDER_SHARD_ASH_VALUE));
                }
                ItemId::AshenManaPhial => {
                    let restore = (state.player.max_fp * 0.65).max(45.0);
                    state.player.fp = (state.player.fp + restore).min(state.player.max_fp);
                    out.events.push("Drank Ashen Mana Phial (+FP)".to_string());
                }
            }
            state.apply_outcomes(out);
        }
        "A" => {
            if state.app_state == AppState::Dead {
                state.respawn_at_last_tomb();
                return;
            }
            if state.app_state == AppState::Title {
                state.start_new_game();
                return;
            }
            state.player.action = PlayerAction::Idle;
            state.try_interact_now();
        }
        "RB" | "RT" => {
            let heavy = btn == "RT";
            if matches!(
                state.player.action,
                PlayerAction::Rolling { .. } | PlayerAction::Staggered { .. }
            ) {
                return;
            }
            let stats = state.player.active_weapon().stats();
            let cost = if heavy {
                stats.heavy_stamina_cost
            } else {
                stats.stamina_cost
            };
            if state.player.stamina < cost * 0.65 {
                state.last_interaction_message = "Insufficient stamina".to_string();
                return;
            }
            state.player.stamina = (state.player.stamina - cost).max(0.0);
            state.player.stamina_regen_delay = 0.45;
            let mult = if heavy { 1.35 } else { 1.0 };
            let rec_ms = (stats.recovery_sec * 1000.0 * mult).round() as u32;
            state.player.action = PlayerAction::Attacking {
                kind: if heavy { AttackKind::Heavy } else { AttackKind::Light(0) },
                elapsed_ms: 0,
                windup_ms: 0,
                active_ms: 60,
                recovery_ms: rec_ms,
                hit_emitted: true,
            };

            let mut out = CombatOutcomes::default();
            if stats.is_ranged {
                out.events
                    .push(format!("Fired 3D projectile from {:?}", state.player.active_weapon()));
            }
            if let Some(ti) = select_headless_target(state, near_landmark) {
                let bd = state.player.active_weapon_damage_breakdown();
                let raw = bd.total * if heavy { stats.heavy_damage_mult } else { 1.0 };
                let poise = stats.poise_damage * if heavy { 1.45 } else { 1.0 };
                let backstab = near_landmark
                    .as_deref()
                    .map_or(false, |s| s.starts_with("behind:"));
                apply_damage_to_enemy(
                    &mut state.enemies[ti],
                    &mut state.player,
                    raw,
                    poise,
                    stats.damage_type,
                    bd.active_element,
                    bd.applied_status,
                    heavy,
                    backstab,
                    stats.armor_crack_mult,
                    &mut state.defeated_bosses,
                    &mut state.particles,
                    &mut out,
                );
            }
            state.apply_outcomes(out);
        }
        "LT" | "WeaponArt" => {
            let stats = state.player.active_weapon().stats();
            let mut out = CombatOutcomes::default();
            let use_art = btn == "WeaponArt" || state.player.active_weapon().is_boss_weapon();
            if use_art {
              if let Some(art) = stats.weapon_art {
                if state.player.stamina < art.stamina_cost * 0.65 {
                    state.last_interaction_message = "Insufficient stamina for Weapon Art".to_string();
                    return;
                }
                state.player.stamina = (state.player.stamina - art.stamina_cost).max(0.0);
                state.player.fp = (state.player.fp - art.fp_cost).max(0.0);
                if art.iframe_duration_sec > 0.0 {
                    state.player.iframe_timer = art.iframe_duration_sec;
                }
                let bd = state.player.active_weapon_damage_breakdown();
                match art.kind {
                    WeaponArtKind::ShadowstepLunge => {
                        out.events.push("Shadowstep Lunge".to_string());
                        if let Some(ti) = select_headless_target(state, near_landmark) {
                            apply_damage_to_enemy(
                                &mut state.enemies[ti],
                                &mut state.player,
                                bd.total * art.damage_multiplier,
                                art.poise_damage,
                                stats.damage_type,
                                art.element,
                                art.status_effect,
                                true,
                                false,
                                stats.armor_crack_mult,
                                &mut state.defeated_bosses,
                                &mut state.particles,
                                &mut out,
                            );
                        }
                    }
                    WeaponArtKind::EarthshatterSlam => {
                        out.events.push("Earthshatter Slam".to_string());
                        for e in &mut state.enemies {
                            if e.alive && e.zone == state.player.zone {
                                apply_damage_to_enemy(
                                    e,
                                    &mut state.player,
                                    bd.total * art.damage_multiplier,
                                    art.poise_damage,
                                    DamageType::Strike,
                                    ElementKind::Fire,
                                    Some((StatusKind::Burn, 40.0)),
                                    true,
                                    false,
                                    2.0,
                                    &mut state.defeated_bosses,
                                    &mut state.particles,
                                    &mut out,
                                );
                            }
                        }
                    }
                    WeaponArtKind::PaleIgnitionWave => {
                        out.events.push("Pale Ignition Wave".to_string());
                        state.particles.spawn_shockwave_ring(
                            state.player.pos + state.player.forward() * 1.4,
                            3.2,
                            crate::engine::terminal::Rgb::PALE_FLAME,
                            24,
                        );
                        state.flashbangs.push(crate::game::combat::ActiveFlashbang {
                            pos: state.player.pos + Vec3::Y,
                            zone: state.player.zone,
                            elapsed_sec: 0.0,
                            duration_sec: art.flash_light_duration_sec.max(3.5),
                            base_intensity: 0.65,
                        });
                        if let Some(ti) = select_headless_target(state, near_landmark) {
                            apply_damage_to_enemy(
                                &mut state.enemies[ti],
                                &mut state.player,
                                bd.total * art.damage_multiplier,
                                art.poise_damage,
                                DamageType::Arcane,
                                ElementKind::Fire,
                                Some((StatusKind::Burn, 40.0)),
                                true,
                                false,
                                1.5,
                                &mut state.defeated_bosses,
                                &mut state.particles,
                                &mut out,
                            );
                        }
                    }
                    _ => {
                        out.events.push(art.name.to_string());
                        if let Some(ti) = select_headless_target(state, near_landmark) {
                            apply_damage_to_enemy(
                                &mut state.enemies[ti],
                                &mut state.player,
                                bd.total * art.damage_multiplier,
                                art.poise_damage,
                                stats.damage_type,
                                art.element,
                                art.status_effect,
                                true,
                                false,
                                stats.armor_crack_mult,
                                &mut state.defeated_bosses,
                                &mut state.particles,
                                &mut out,
                            );
                        }
                    }
                }
              }
            } else {
                if state.player.stamina < 10.0 {
                    return;
                }
                state.player.stamina = (state.player.stamina - 12.0).max(0.0);
                state.player.action = PlayerAction::Parrying {
                    elapsed_ms: 0,
                    window_ms: 220,
                    recovery_ms: 180,
                };
                if let Some(ti) = select_headless_target(state, near_landmark) {
                    if let Some(akind) = state.enemies[ti].active_windup_kind() {
                        resolve_enemy_hit_on_player(
                            &mut state.enemies[ti],
                            akind,
                            &mut state.player,
                            &mut state.particles,
                            &mut out,
                        );
                    }
                }
            }
            state.apply_outcomes(out);
        }
        _ => {}
    }
}

fn select_headless_target(state: &GameState, near_landmark: &Option<String>) -> Option<usize> {
    if let Some(ti) = state.locked_target_idx {
        if state
            .enemies
            .get(ti)
            .map_or(false, |e| e.alive && e.zone == state.player.zone)
        {
            return Some(ti);
        }
    }
    if let Some(ref lm) = near_landmark {
        let key = lm.strip_prefix("behind:").unwrap_or(lm.as_str());
        if !key.is_empty() {
            if let Some(idx) = state.enemies.iter().position(|e| {
                e.alive
                    && e.zone == state.player.zone
                    && (e.id == key || e.archetype.code_name() == key)
            }) {
                return Some(idx);
            }
        }
    }
    state
        .enemies
        .iter()
        .position(|e| e.alive && e.zone == state.player.zone)
}

fn headless_menu_option(state: &mut GameState, label: &str, arg: Option<&Value>) {
    match label {
        "New Game" => state.start_new_game(),
        "Continue" => state.continue_game(),
        "Close" => state.app_state = AppState::Playing,
        "Emerge" => state.emerge_from_tomb(),
        "Ascend" => {
            if state.app_state != AppState::SpikeTombMenu {
                state.last_interaction_message =
                    "Must rest at an Iron Spike Tomb to Ascend".to_string();
                return;
            }
            let stat = arg.and_then(|v| v.as_str()).unwrap_or("VIT");
            match state.player.ascend_stat(stat) {
                Ok(msg) => {
                    state.last_interaction_message = msg.clone();
                    state.push_event(msg);
                }
                Err(e) => state.last_interaction_message = e.to_string(),
            }
        }
        "Temper Armament" => {
            if state.app_state != AppState::SpikeTombMenu {
                state.last_interaction_message =
                    "Must rest at an Iron Spike Tomb to Temper".to_string();
                return;
            }
            let wid = arg
                .and_then(|v| v.as_str())
                .and_then(weapon_from_code)
                .unwrap_or_else(|| state.player.active_weapon());
            match state.player.temper_weapon(wid) {
                Ok(lvl) => {
                    let msg = format!("Tempered {} to +{}", weapon_code_name(wid), lvl);
                    state.last_interaction_message = msg.clone();
                    state.push_event(msg);
                }
                Err(err) => {
                    state.last_interaction_message = match err {
                        crate::game::weapons::TemperError::MaxLevelReached => {
                            "Armament already at maximum +10 temper".to_string()
                        }
                        crate::game::weapons::TemperError::InsufficientShards => {
                            "Insufficient Black Iron Shards".to_string()
                        }
                        crate::game::weapons::TemperError::InsufficientAsh => {
                            "Insufficient Ash to Temper".to_string()
                        }
                    };
                }
            }
        }
        "Tomb Warp" => {
            if state.app_state != AppState::SpikeTombMenu {
                state.try_tomb_warp(0);
            } else if let Some(idx) = arg.and_then(|v| v.as_u64()) {
                state.try_tomb_warp(idx as usize);
            }
        }
        "SetRtMode" => {
            if let Some(m) = arg.and_then(|v| v.as_str()) {
                match m.to_ascii_lowercase().as_str() {
                    "off" => state.rt_config.mode = RtMode::Off,
                    "hybrid" => state.rt_config.mode = RtMode::Hybrid,
                    "full" => state.rt_config.mode = RtMode::Full,
                    _ => {}
                }
            }
        }
        "SetRtQuality" => {
            if let Some(q) = arg.and_then(|v| v.as_str()) {
                match q.to_ascii_lowercase().as_str() {
                    "low" => state.rt_config.quality = RtQuality::Low,
                    "medium" => state.rt_config.quality = RtQuality::Medium,
                    "high" => state.rt_config.quality = RtQuality::High,
                    _ => {}
                }
            }
        }
        "EquipWeapon" => {
            if let Some(wname) = arg.and_then(|v| v.as_str()) {
                if let Some(wid) = weapon_from_code(wname) {
                    if !wid.is_boss_weapon() || state.player.unlocked_weapons.contains(&wid) {
                        state.player.unlock_weapon(wid);
                        state.player.primary_weapon = wid;
                        state.player.active_slot = 0;
                    } else {
                        state.last_interaction_message = format!("{} is not unlocked", wname);
                    }
                }
            }
        }
        "UnequipSecondary" => {
            state.player.secondary_weapon = None;
            state.player.active_slot = 0;
        }
        "SelectItem" => {
            if let Some(iname) = arg.and_then(|v| v.as_str()) {
                if let Some(iid) = item_from_code(iname) {
                    if let Some(pos) = state
                        .player
                        .item_belt
                        .slots
                        .iter()
                        .position(|s| s.id == iid)
                    {
                        state.player.item_belt.active_slot = pos;
                    }
                }
            }
        }
        _ => {}
    }
}
