//! CPU frame-cost probe for the GPU window path: simulation + scene prep (dynamic meshes,
//! dynamic BVH, lights) + HUD/menu overlays. The GPU itself isn't measured here.
//!
//! Run (release numbers are what matter; debug shows what `cargo run` feels like):
//!   cargo test --release --test perf_probe -- --ignored --nocapture
//! Env: PERF_FRAMES (default 240), PERF_COLS x PERF_ROWS grid (default 240x67 = 1080p "100% Standard").
use ash_and_iron::engine::input::FrameInput;
use ash_and_iron::engine::raytracer::RtMode;
use ash_and_iron::engine::terminal::{Rgb, TerminalBuffer};
use ash_and_iron::game::state::{AppState, GameState};
use ash_and_iron::game::world3d::ZoneId;
use std::time::Instant;

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn probe(label: &str, zone: ZoneId, frames: usize, cols: usize, rows: usize) {
    let tmp = std::env::temp_dir().join(format!("ash_perf_probe_{}", label));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, cols, rows);
    st.app_state = AppState::Playing;
    st.player.pos = zone.spawn_pos();
    st.player.zone = zone;
    st.player.max_hp = 1.0e9;
    st.player.hp = 1.0e9;
    let input = FrameInput::default();
    let mut term = TerminalBuffer::new(cols, rows);
    for _ in 0..30 {
        st.step_simulation(1.0 / 60.0, &input, None);
        let _ = st.prepare_gpu_frame(cols, rows);
    }

    let (mut t_sim, mut t_scene, mut t_ui) = (0.0f64, 0.0f64, 0.0f64);
    for _ in 0..frames {
        st.player.hp = 1.0e9;
        st.app_state = AppState::Playing;
        let a = Instant::now();
        st.step_simulation(1.0 / 60.0, &input, None);
        let b = Instant::now();
        let _env = st.prepare_gpu_frame(cols, rows);
        let c = Instant::now();
        term.clear(Rgb::new(0, 0, 0));
        ash_and_iron::ui::hud::draw_hud(&st, &mut term);
        ash_and_iron::ui::menus::draw_overlays(&st, &mut term);
        let d = Instant::now();
        t_sim += (b - a).as_secs_f64();
        t_scene += (c - b).as_secs_f64();
        t_ui += (d - c).as_secs_f64();
    }

    // Dynamic BVH rebuild alone (finalize is idempotent on the same triangle set).
    let reps = 50;
    let tb = Instant::now();
    for _ in 0..reps {
        st.rt_scene.finalize_dynamic();
    }
    let bvh_ms = tb.elapsed().as_secs_f64() / reps as f64 * 1000.0;

    let n = frames as f64;
    let total = (t_sim + t_scene + t_ui) / n * 1000.0;
    println!(
        "PERF {:<14} sim {:>6.3} | scene {:>6.3} (bvh {:>5.3}) | ui {:>5.3} | total {:>6.3} ms (cpu cap {:>5.0} fps) | dyn tris {:>6}",
        label,
        t_sim / n * 1000.0,
        t_scene / n * 1000.0,
        bvh_ms,
        t_ui / n * 1000.0,
        total,
        1000.0 / total,
        st.rt_scene.dyn_tri_count(),
    );
}

#[test]
#[ignore]
fn perf_probe() {
    let frames = env_usize("PERF_FRAMES", 240);
    let cols = env_usize("PERF_COLS", 240);
    let rows = env_usize("PERF_ROWS", 67);
    for (label, zone) in [
        ("Sanctuary", ZoneId::AshenSanctuary),
        ("Frostpeak", ZoneId::FrostpeakOverlook),
        ("Graveyard", ZoneId::WindsweptGraveyard),
        ("Catacombs", ZoneId::WeepingCatacombs),
        ("CalderaCastle", ZoneId::CalderaCastle),
        ("AbyssalGaol", ZoneId::AbyssalGaol),
    ] {
        probe(label, zone, frames, cols, rows);
    }
}
