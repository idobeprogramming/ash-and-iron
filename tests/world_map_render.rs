//! Renders the world map overlay headlessly and prints it (no GPU).
//!
//!   cargo test --release --test world_map_render -- --nocapture
use ash_and_iron::engine::raytracer::RtMode;
use ash_and_iron::engine::terminal::TerminalBuffer;
use ash_and_iron::game::state::{AppState, GameState};
use ash_and_iron::ui::hud::{draw_hud, snapshot_terminal_ascii};

#[test]
fn world_map_renders() {
    let tmp = std::env::temp_dir().join("ash_world_map");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, 160, 48);
    st.app_state = AppState::Playing;
    st.show_map = true;
    st.save_data.visited_locations = vec!["Ashenvale".into(), "Hollow Bandit Camp".into(), "Toppled Watch Post".into()];
    let mut term = TerminalBuffer::new(160, 48);
    let t0 = std::time::Instant::now();
    draw_hud(&st, &mut term);
    let first = t0.elapsed();
    let t1 = std::time::Instant::now();
    draw_hud(&st, &mut term);
    let cached = t1.elapsed();
    let snap = snapshot_terminal_ascii(&term);
    // Debug view: blank cells coded by their background (water ~, lowland . , upland : , peaks ^).
    let mut view = String::new();
    for y in 0..term.height {
        for x in 0..term.width {
            let c = term.back[y * term.width + x];
            let ch = if c.ch != ' ' {
                c.ch
            } else {
                let (r, g, b) = (c.bg.r as i32, c.bg.g as i32, c.bg.b as i32);
                let lum = (r + g + b) / 3;
                if b > r + 15 && b > g { '~' } else if lum < 30 { ' ' } else if lum < 80 { '.' } else if lum < 130 { ':' } else { '^' }
            };
            view.push(ch);
        }
        view.push('\n');
    }
    if let Ok(dir) = std::env::var("MAP_DUMP") {
        std::fs::write(dir, &view).unwrap();
    }
    println!("MAP first {:.1} ms, cached {:.2} ms", first.as_secs_f64() * 1e3, cached.as_secs_f64() * 1e3);
    assert!(snap.contains("THE ASHEN REACHES"));
    assert!(snap.contains("Ashenvale"));
    assert!(cached.as_secs_f64() < 0.01, "cached map draw too slow: {cached:?}");
}
