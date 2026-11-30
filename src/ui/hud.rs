//! English dark-fantasy ASCII HUD, 3D projected Lock-On reticle, Boss bar,
//! live unlocked-FPS/RT readout, and dynamic Gamepad/Keyboard button glyphs.

use crate::engine::raytracer::{RtMode, RtQuality};
use crate::engine::terminal::{Rgb, TerminalBuffer};
use crate::game::camera::CameraMode;
use crate::game::state::{AppState, GameState};
use glam::Vec3;

const HUD_BG: Rgb = Rgb::new(10, 10, 14);

fn rt_mode_label(m: RtMode) -> &'static str {
    match m {
        RtMode::Off => "Off",
        RtMode::Hybrid => "Hybrid",
        RtMode::Full => "Full",
    }
}

fn rt_quality_label(q: RtQuality) -> &'static str {
    match q {
        RtQuality::Low => "Low",
        RtQuality::Medium => "Medium",
        RtQuality::High => "High",
    }
}

pub fn draw_hud(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    if w < 44 || h < 16 {
        return;
    }

    // 1. 3D-projected Lock-On Reticle & Enemy Bar (only while Playing)
    if state.app_state == AppState::Playing {
        if let Some(ti) = state.locked_target_idx {
            if let Some(e) = state.enemies.get(ti).filter(|e| e.alive) {
                if let Some((sx, sy, _)) = state
                    .renderer
                    .project_world_point(e.pos + Vec3::new(0.0, 1.35, 0.0))
                {
                    if sx >= 1 && sx + 1 < w && sy < h {
                        term.draw_text(sx.saturating_sub(1), sy, "[X]", Rgb::GOLD, HUD_BG, true);
                    }
                    if !e.archetype.is_boss() && sy >= 2 {
                        let bar_w = 16usize;
                        let bx = sx.saturating_sub(bar_w / 2).min(w.saturating_sub(bar_w + 1));
                        let ratio = (e.hp / e.max_hp.max(1.0)).clamp(0.0, 1.0);
                        term.draw_bar(bx, sy - 1, bar_w, ratio, Rgb::BLOOD, Rgb::DARK_STONE, HUD_BG);
                        let base_name = e
                            .custom_display_name
                            .as_deref()
                            .unwrap_or_else(|| e.archetype.display_name());
                        let tag = if e.is_parried() {
                            "PARRIED!".to_string()
                        } else if e.is_staggered() {
                            "STAGGERED".to_string()
                        } else if e.blinded {
                            "BLINDED".to_string()
                        } else {
                            format!("[LV {}] {}", e.level, base_name)
                        };
                        let name_col = if e.is_staggered() || e.blinded {
                            Rgb::GOLD
                        } else if e.level >= state.player.level + 8 {
                            Rgb::BLOOD
                        } else if e.level >= state.player.level + 4 {
                            Rgb::EMBER
                        } else {
                            Rgb::ASH
                        };
                        term.draw_text(
                            bx,
                            sy.saturating_sub(2),
                            &tag,
                            name_col,
                            HUD_BG,
                            e.is_staggered() || e.level >= state.player.level + 8,
                        );
                    }
                }
            }
        }
    }

    // 2. Top-Left: HP, FP (Mana), Stamina, Ash, Shards, Zone Danger Level
    let bar_w = 24usize.min(w / 3);
    let hp_ratio = (state.player.hp / state.player.max_hp.max(1.0)).clamp(0.0, 1.0);
    let fp_ratio = (state.player.fp / state.player.max_fp.max(1.0)).clamp(0.0, 1.0);
    let st_ratio = (state.player.stamina / state.player.max_stamina.max(1.0)).clamp(0.0, 1.0);

    term.draw_text(1, 0, "HP      ", Rgb::BLOOD, HUD_BG, true);
    term.draw_bar(9, 0, bar_w, hp_ratio, Rgb::BLOOD, Rgb::DARK_STONE, HUD_BG);
    let hp_num = format!(" {:>3}/{:<3}", state.player.hp.ceil() as u32, state.player.max_hp as u32);
    term.draw_text(9 + bar_w, 0, &hp_num, Rgb::WHITE, HUD_BG, false);

    term.draw_text(1, 1, "FP      ", Rgb::new(88, 162, 248), HUD_BG, true);
    term.draw_bar(9, 1, bar_w, fp_ratio, Rgb::new(72, 148, 240), Rgb::DARK_STONE, HUD_BG);
    let fp_num = format!(" {:>3}/{:<3}", state.player.fp.ceil() as u32, state.player.max_fp as u32);
    term.draw_text(9 + bar_w, 1, &fp_num, Rgb::PALE_FLAME, HUD_BG, false);

    term.draw_text(1, 2, "STAMINA ", Rgb::STAMINA_GREEN, HUD_BG, true);
    term.draw_bar(9, 2, bar_w, st_ratio, Rgb::STAMINA_GREEN, Rgb::DARK_STONE, HUD_BG);
    let st_num = format!(
        " {:>3}/{:<3}",
        state.player.stamina.ceil() as u32,
        state.player.max_stamina as u32
    );
    term.draw_text(9 + bar_w, 2, &st_num, Rgb::ASH, HUD_BG, false);

    let (zmin, zmax) = state.player.zone.recommended_level();
    let zbadge = if zmax > 1 {
        format!(" [LV {}-{}]", zmin, zmax)
    } else {
        String::new()
    };
    let res_line = format!(
        "ASH:{} | LVL:{} | ZONE:{}{}",
        state.player.ash,
        state.player.level,
        state.player.zone.code_name(),
        zbadge
    );
    let zcol = if zmin >= state.player.level + 9 {
        Rgb::BLOOD
    } else if zmin >= state.player.level + 4 {
        Rgb::EMBER
    } else {
        Rgb::GOLD
    };
    term.draw_text(1, 3, &res_line, zcol, HUD_BG, zmin >= state.player.level + 9);

    // Active Flashbang illumination indicator
    let fb_rem = state.active_flashbang_timer();
    if fb_rem > 0.05 {
        let fb_txt = format!("LUMEN LIGHT: {:.1}s", fb_rem);
        term.draw_text(1, 4, &fb_txt, Rgb::FLASH_WHITE, HUD_BG, true);
    }

    // 3. Top-Right: Unlocked FPS, Frame ms, Ray Tracing Mode/Quality, Camera & Device
    let cam_lbl = match state.camera.mode {
        CameraMode::ThirdPerson => "3P",
        CameraMode::FirstPerson => "1P",
    };
    let perf = format!(
        "FPS: {:>5.1} ({:.1}ms) | RT: {}/{} | {}",
        state.fps_smoothed,
        state.frame_ms_smoothed,
        rt_mode_label(state.rt_config.mode),
        rt_quality_label(state.rt_config.quality),
        cam_lbl
    );
    let px = w.saturating_sub(perf.len() + 1);
    term.draw_text(px, 0, &perf, Rgb::PALE_FLAME, HUD_BG, true);

    let dev = if let Some(ref gpu_lbl) = state.gpu_adapter_label {
        format!("GPU: {}", truncate(gpu_lbl, 34))
    } else if state.using_gamepad {
        format!("PAD: {}", truncate(&state.gamepad_name, 22))
    } else {
        "CPU RT | KEYBOARD (PAD READY)".to_string()
    };
    let dx = w.saturating_sub(dev.len() + 1);
    term.draw_text(dx, 1, &dev, Rgb::ASH, HUD_BG, false);

    let arm_line = format!(
        "ARM: {} [{} {:.1}/{:.0}]",
        state.player.equipped_armor.stats().name,
        state.player.roll_tier().label(),
        state.player.current_equip_load(),
        state.player.max_equip_load()
    );
    let ax = w.saturating_sub(arm_line.len() + 1);
    if ax > res_line.len() + 2 {
        term.draw_text(ax, 2, &arm_line, Rgb::IRON, HUD_BG, false);
    }
    if state.auto_save_flash_timer > 0.05 {
        let tag = "[AUTO-SAVE]";
        let sx = w.saturating_sub(tag.len() + 1);
        term.draw_text(sx, 3, tag, Rgb::EMBER, HUD_BG, true);
    }

    // 4. Center Banners (Zone arrival / Boss weapon drop)
    if let Some((ref zname, _)) = state.zone_banner {
        let banner = format!("--- {} ---", zname);
        term.draw_centered_text(4, &banner, Rgb::ASH, HUD_BG, true);
    }
    if let Some((ref bmsg, _)) = state.boss_banner {
        let banner = format!("=== {} ===", bmsg);
        term.draw_centered_text(6, &banner, Rgb::GOLD, HUD_BG, true);
    }

    // 5. Interaction prompt & status feedback (above bottom HUD)
    let prompt_y = h.saturating_sub(6);
    if state.app_state == AppState::Playing {
        if let Some(ref prompt) = state.nearest_prompt {
            let key = if state.using_gamepad { "[A]" } else { "[E]" };
            let txt = format!(" {} {} ", key, prompt.label);
            term.draw_centered_text(prompt_y, &txt, Rgb::GOLD, Rgb::new(22, 16, 16), true);
        } else if !state.last_interaction_message.is_empty() {
            let txt = format!(" {} ", state.last_interaction_message);
            term.draw_centered_text(prompt_y, &txt, Rgb::ASH, HUD_BG, false);
        }
    }

    // 6. Active Boss Bar (bottom-center)
    if let Some(boss) = state.active_boss() {
        let by = h.saturating_sub(4);
        let bw = (w * 2 / 3).clamp(30, 72);
        let bx = w.saturating_sub(bw) / 2;
        let mut tags = Vec::new();
        if boss.phase >= 2 {
            tags.push("PHASE II");
        }
        if boss.illuminated && boss.archetype == crate::game::enemies::EnemyArchetype::Syrith {
            tags.push("ILLUMINATED");
        }
        if boss.armor_cracked {
            tags.push("ARMOR CRACKED");
        }
        if boss.is_parried() {
            tags.push("PARRIED");
        } else if boss.is_staggered() {
            tags.push("STAGGERED");
        }
        let title = if tags.is_empty() {
            boss.archetype.display_name().to_string()
        } else {
            format!("{} [{}]", boss.archetype.display_name(), tags.join(" | "))
        };
        term.draw_text(bx, by.saturating_sub(1), &title, Rgb::GOLD, HUD_BG, true);
        let ratio = (boss.hp / boss.max_hp.max(1.0)).clamp(0.0, 1.0);
        term.draw_bar(bx, by, bw, ratio, Rgb::BLOOD, Rgb::DARK_STONE, HUD_BG);
    }

    // 7. Bottom-Left: Equipped Weapon (+Resin) & Quick Item Belt
    let active_w = state.player.active_weapon();
    let temper = state.player.active_weapon_temper();
    let w_name = if temper > 0 {
        format!("{} +{}", active_w.stats().name, temper)
    } else {
        active_w.stats().name.to_string()
    };
    let resin_str = match &state.player.active_resin {
        Some(r) => format!(" [RESIN {:.0}s]", r.remaining_sec),
        None => String::new(),
    };
    let w_line = format!(
        "WPN: {} ({}){}",
        w_name,
        active_w.stats().category.label(),
        resin_str
    );
    term.draw_text(1, h - 2, &w_line, Rgb::IRON, HUD_BG, true);

    let item_line = if let Some(inv) = state.player.item_belt.active_item() {
        format!(
            "ITEM: [{}] {} x{} (Res:{})",
            inv.id.short_label(),
            inv.id.name(),
            inv.carried,
            inv.reserve
        )
    } else {
        "ITEM: [NONE]".to_string()
    };
    term.draw_text(1, h - 1, &item_line, Rgb::FLASH_WHITE, HUD_BG, false);

    // 8. Bottom-Right: Dynamic Controls Legend
    let controls = if state.using_gamepad {
        "[RB] Atk [RT] Hvy [B] Roll [X] Item [LT] Parry/Art [R3] Lock [Start] Inv"
    } else {
        "[J] Atk [K] Hvy [Space] Roll [R] Item [U] Parry/Art [Tab] Lock [Esc] Inv"
    };
    let cx = w.saturating_sub(controls.len() + 1);
    if cx > item_line.len() + 2 {
        term.draw_text(cx, h - 1, controls, Rgb::STONE, HUD_BG, false);
    }

    // Latest combat event line at bottom-right above controls
    if let Some(last_ev) = state.event_log.last() {
        let ev_str = truncate(last_ev, 46);
        let ex = w.saturating_sub(ev_str.len() + 1);
        if ex > w_line.len() + 2 {
            term.draw_text(ex, h - 2, &ev_str, Rgb::ASH, HUD_BG, false);
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(2)).collect();
        out.push_str("..");
        out
    }
}

/// Captures a clean pure-ASCII snapshot of the current terminal frame for telemetry / `--dump-state`.
pub fn snapshot_terminal_ascii(term: &TerminalBuffer) -> String {
    let mut out = String::with_capacity((term.width + 1) * term.height);
    for y in 0..term.height {
        let row = y * term.width;
        for x in 0..term.width {
            let ch = term.back[row + x].ch;
            out.push(if ch.is_ascii() && !ch.is_ascii_control() { ch } else { ' ' });
        }
        if y + 1 < term.height {
            out.push('\n');
        }
    }
    out
}
