//! F1 debug / cheat menu: pause, teleport, gear, levels and cheats.
use ash_and_iron::engine::input::FrameInput;
use ash_and_iron::engine::raytracer::RtMode;
use ash_and_iron::engine::terminal::TerminalBuffer;
use ash_and_iron::game::combat::CombatOutcomes;
use ash_and_iron::game::debug_menu::{debug_rows, DebugAction, DEBUG_TABS};
use ash_and_iron::game::state::{AppState, GameState};
use ash_and_iron::game::weapons::WeaponId;
use ash_and_iron::game::world3d::ZoneId;

const DT: f32 = 1.0 / 60.0;

fn fresh(tag: &str) -> GameState {
    let tmp = std::env::temp_dir().join(format!("ash_debug_menu_{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, 120, 40);
    st.app_state = AppState::Playing;
    st
}

fn press(st: &mut GameState, f: impl Fn(&mut FrameInput)) {
    let mut i = FrameInput::default();
    f(&mut i);
    st.step_simulation(DT, &i, None);
}

fn select(st: &mut GameState, tab: usize, pred: impl Fn(&DebugAction) -> bool) {
    st.debug.tab = tab;
    let rows = debug_rows(st, tab);
    st.debug.cursor[tab] = rows.iter().position(|r| r.action.as_ref().is_some_and(&pred)).expect("row exists");
}

#[test]
fn f1_opens_a_pausing_menu_and_closes_again() {
    let mut st = fresh("pause");
    press(&mut st, |i| i.debug_menu = true);
    assert!(st.debug.open);
    let p0 = st.player.pos;
    press(&mut st, |i| i.move_vec = glam::Vec2::new(0.0, 1.0));
    assert_eq!(st.player.pos, p0, "game is paused while the debug menu is open");
    for _ in 0..DEBUG_TABS.len() {
        press(&mut st, |i| i.nav_right = true);
    }
    assert_eq!(st.debug.tab, 0, "A/D cycles every tab");
    press(&mut st, |i| i.debug_menu = true);
    assert!(!st.debug.open);
    // Not available outside gameplay.
    st.app_state = AppState::Title;
    press(&mut st, |i| i.debug_menu = true);
    assert!(!st.debug.open);
}

#[test]
fn teleports_to_zones_and_tombs() {
    let mut st = fresh("teleport");
    st.debug.open = true;
    select(&mut st, 0, |a| *a == DebugAction::TeleportZone(ZoneId::FrostpeakOverlook));
    press(&mut st, |i| i.confirm = true);
    assert_eq!(st.player.zone, ZoneId::FrostpeakOverlook);
    assert!(st.player.pos.distance(ZoneId::FrostpeakOverlook.spawn_pos()) < 1.0);
    assert!(!st.debug.open, "teleport closes the menu");

    st.debug.open = true;
    let last = st.world.tombs.len() - 1;
    select(&mut st, 0, |a| *a == DebugAction::TeleportTomb(last));
    press(&mut st, |i| i.confirm = true);
    assert_eq!(st.player.zone, st.world.tombs[last].zone);
    assert!(st.discovered_tombs[last]);
}

#[test]
fn gives_gear_and_levels() {
    let mut st = fresh("gear");
    st.debug.open = true;
    select(&mut st, 1, |a| *a == DebugAction::GiveAllArms);
    press(&mut st, |i| i.confirm = true);
    assert_eq!(st.player.unlocked_weapons.len(), WeaponId::ALL.len());

    select(&mut st, 1, |a| *a == DebugAction::GiveWeapon(WeaponId::OssuaryGreathammer));
    press(&mut st, |i| i.confirm = true);
    assert_eq!(st.player.primary_weapon, WeaponId::OssuaryGreathammer);

    let lv = st.player.level;
    select(&mut st, 3, |a| *a == DebugAction::AddStat(0));
    press(&mut st, |i| i.use_item = true); // R = x10
    assert_eq!(st.player.level, lv + 10);
    assert_eq!(st.player.vit, 10 + 10.min(99 - 10));
}

#[test]
fn god_mode_and_one_hit_kills() {
    let mut st = fresh("cheats");
    st.debug.god_mode = true;
    st.player.hp = 1.0;
    let mut out = CombatOutcomes::default();
    out.player_died = true;
    st.apply_outcomes(out);
    assert_ne!(st.app_state, AppState::Dead, "god mode cancels death");
    assert_eq!(st.player.hp, st.player.max_hp);

    st.debug.one_hit_kill = true;
    let idx = st.enemies.iter().position(|e| e.alive && !e.archetype.is_boss()).unwrap();
    let ash0 = st.player.ash;
    st.snapshot_enemy_hp_for_debug();
    st.enemies[idx].hp -= 1.0;
    let mut out = CombatOutcomes::default();
    st.apply_debug_one_hit_kills(&mut out);
    st.apply_outcomes(out);
    assert!(!st.enemies[idx].alive, "a scratch is lethal");
    assert!(st.player.ash > ash0, "kills still pay Ash");
}

#[test]
fn panel_fits_small_terminals() {
    let mut st = fresh("draw");
    st.debug.open = true;
    for (w, h) in [(80usize, 24usize), (120, 40), (60, 20)] {
        for tab in 0..DEBUG_TABS.len() {
            st.debug.tab = tab;
            let mut t = TerminalBuffer::new(w, h);
            ash_and_iron::ui::menus::draw_overlays(&st, &mut t);
            assert!(t.back.iter().any(|c| c.ch == '>'), "selected row visible at {w}x{h} tab {tab}");
        }
    }
}
