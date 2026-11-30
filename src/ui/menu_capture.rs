//! Dev tool: renders every menu screen into JSON cell dumps for visual review.
#![cfg(test)]

use crate::engine::raytracer::RtMode;
use crate::engine::terminal::TerminalBuffer;
use crate::game::state::{AppState, GameState};
use crate::ui::hud::draw_hud;
use crate::ui::menus::draw_overlays;
use std::fmt::Write as _;

pub fn frame(st: &mut GameState, w: usize, h: usize) -> TerminalBuffer {
    let mut t = TerminalBuffer::new(w, h);
    st.renderer.resize(w, h);
    let _ = st.render_3d(&mut t);
    // Mirror the GPU window: no gameplay HUD on top of full-screen menus.
    if !matches!(
        st.app_state,
        AppState::Title | AppState::ProfileSelect | AppState::CharacterCreation | AppState::Inventory
    ) {
        draw_hud(st, &mut t);
    }
    draw_overlays(st, &mut t);
    t
}

pub fn settle(st: &mut GameState, frames: usize) {
    let input = crate::engine::input::FrameInput::default();
    for _ in 0..frames {
        st.step_simulation(0.016, &input, None);
    }
}

fn dump(t: &TerminalBuffer, path: &str) {
    let mut s = String::new();
    let _ = write!(s, "{{\"w\":{},\"h\":{},\"cells\":[", t.width, t.height);
    for (i, c) in t.back.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let ch = if c.ch == '"' || c.ch == '\\' { format!("\\{}", c.ch) } else { c.ch.to_string() };
        let _ = write!(
            s,
            "[\"{}\",{},{},{},{},{},{},{}]",
            ch, c.fg.r, c.fg.g, c.fg.b, c.bg.r, c.bg.g, c.bg.b, c.bold as u8
        );
    }
    s.push_str("]}");
    std::fs::write(path, s).unwrap();
}

pub fn fresh(tag: &str) -> GameState {
    let tmp = std::env::temp_dir().join(format!("ash_menu_cap_{}", tag));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::create_dir_all(&tmp);
    let mut st = GameState::new(Some(tmp.join("save.json")), Some(RtMode::Off), None, 180, 54);
    st.time = 3.0;
    st
}

/// A named menu scene and the setup that puts a fresh state into it.
pub type Scene = (&'static str, Box<dyn Fn(&mut GameState)>);

pub fn scenes() -> Vec<Scene> {
    vec![
        ("title", Box::new(|st: &mut GameState| {
            st.app_state = AppState::Title;
            st.title_cursor = 0;
        })),
        ("profiles", Box::new(|st: &mut GameState| {
            st.refresh_profiles();
            st.app_state = AppState::ProfileSelect;
        })),
        ("creation", Box::new(|st: &mut GameState| {
            st.begin_character_creation(0);
            st.create_name = "Tommy".to_string();
            st.create_class_idx = 1;
        })),
        ("tomb", Box::new(|st: &mut GameState| {
            st.app_state = AppState::Playing;
            st.begin_spike_tomb_ritual(0);
            st.complete_spike_tomb_slam(0);
            st.app_state = AppState::SpikeTombMenu;
            st.tomb_menu_cursor = 0;
        })),
        ("inventory", Box::new(|st: &mut GameState| {
            st.app_state = AppState::Inventory;
            st.inv_tab = 0;
            st.inv_cursor = 0;
        })),
        ("npc", Box::new(|st: &mut GameState| {
            st.active_npc_idx = Some(1);
            st.npc_cursor = 1;
            st.app_state = AppState::NpcDialogue;
        })),
        ("dead", Box::new(|st: &mut GameState| {
            st.app_state = AppState::Dead;
        })),
        ("victory", Box::new(|st: &mut GameState| {
            st.app_state = AppState::Victory;
        })),
        ("playing", Box::new(|st: &mut GameState| {
            st.app_state = AppState::Playing;
        })),
    ]
}

fn push_showcase_projectiles(st: &mut GameState) {
    use crate::game::combat::{Projectile3D, ProjectileKind};
    use crate::game::weapons::{DamageType, ElementKind};
    use glam::Vec3;
    let fwd = (st.camera.target - st.camera.pos).normalize_or_zero();
    let right = Vec3::new(fwd.z, 0.0, -fwd.x).normalize_or_zero();
    let base = st.camera.pos + fwd * 3.2;
    let shots = [
        (ProjectileKind::CrossbowBolt, ElementKind::Physical, crate::engine::terminal::Rgb::GOLD),
        (ProjectileKind::EnemyCrossbowBolt, ElementKind::Physical, crate::engine::terminal::Rgb::GOLD),
        (ProjectileKind::ArcaneBolt, ElementKind::Frost, crate::engine::terminal::Rgb::PALE_FLAME),
        (ProjectileKind::ArcaneBolt, ElementKind::Light, crate::engine::terminal::Rgb::GOLD),
        (ProjectileKind::ExplosiveBolt, ElementKind::Fire, crate::engine::terminal::Rgb::EMBER),
        (ProjectileKind::PaleFlameWave, ElementKind::Light, crate::engine::terminal::Rgb::PALE_FLAME),
        (ProjectileKind::ThrowingDagger, ElementKind::Physical, crate::engine::terminal::Rgb::IRON),
        (ProjectileKind::Firebomb, ElementKind::Fire, crate::engine::terminal::Rgb::EMBER),
        (ProjectileKind::Flashbang, ElementKind::Light, crate::engine::terminal::Rgb::FLASH_WHITE),
    ];
    for (i, (kind, element, color)) in shots.into_iter().enumerate() {
        let col = (i % 3) as f32 - 1.0;
        let row = (i / 3) as f32;
        st.projectiles.push(Projectile3D {
            kind,
            pos: base + right * (col * 1.5) + fwd * (row * 0.9) + Vec3::new(0.0, 0.75 - row * 0.75, 0.0),
            vel: right * 22.0,
            gravity: 0.0,
            damage: 1.0,
            poise_damage: 1.0,
            damage_type: DamageType::Thrust,
            element,
            color,
            life: 9.0,
            from_player: true,
            zone: st.player.zone,
        });
    }
    for k in 0..6 {
        crate::game::projectile_fx::emit_trail_particles(&st.projectiles, &mut st.particles, 3.0 + k as f32 * 0.034, 0.034);
    }
}

#[test]
#[ignore]
fn capture_projectiles() {
    let out = std::env::var("MENU_CAP_DIR").unwrap_or_else(|_| "/tmp/menu_cap".to_string());
    std::fs::create_dir_all(&out).unwrap();
    let mut base = fresh("projectiles");
    base.app_state = AppState::Playing;
    settle(&mut base, 30);
    push_showcase_projectiles(&mut base);
    let all = base.projectiles.clone();
    for (i, p) in all.iter().enumerate() {
        let mut st = fresh("projectiles_one");
        st.app_state = AppState::Playing;
        settle(&mut st, 30);
        let mut one = p.clone();
        let fwd = (st.camera.target - st.camera.pos).normalize_or_zero();
        one.pos = st.camera.pos + fwd * 3.0;
        st.projectiles = vec![one];
        for k in 0..6 {
            crate::game::projectile_fx::emit_trail_particles(&st.projectiles, &mut st.particles, 3.0 + k as f32 * 0.034, 0.034);
        }
        let t = frame(&mut st, 180, 54);
        dump(&t, &format!("{}/proj{}_180x54.json", out, i));
        st.projectiles.clear();
        st.particles.particles.clear();
        let t0 = frame(&mut st, 180, 54);
        dump(&t0, &format!("{}/proj{}_none_180x54.json", out, i));
    }
}

#[test]
#[ignore]
fn capture_all_menus() {
    let out = std::env::var("MENU_CAP_DIR").unwrap_or_else(|_| "/tmp/menu_cap".to_string());
    std::fs::create_dir_all(&out).unwrap();
    for (w, h) in [(180usize, 54usize), (120, 40)] {
        for (name, setup) in scenes() {
            let mut st = fresh(name);
            setup(&mut st);
            settle(&mut st, 45);
            let t = frame(&mut st, w, h);
            dump(&t, &format!("{}/{}_{}x{}.json", out, name, w, h));
        }
    }
}
