//! Thunderstorm in the open world: rain streaks fall, thunder rolls, the CPU cost stays low.
//!
//!   cargo test --release --test weather_soak -- --nocapture
use ash_and_iron::engine::input::FrameInput;
use ash_and_iron::engine::raytracer::RtMode;
use ash_and_iron::game::state::{AppState, GameState};
use ash_and_iron::game::weather::WeatherMode;
use glam::Vec3;

#[test]
fn storm_rains_in_the_open_world() {
    let tmp = std::env::temp_dir().join("ash_weather_soak");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, 120, 34);
    st.app_state = AppState::Playing;
    st.debug.god_mode = true;
    let (x, z) = (6144.0 + 950.0, -1024.0 + 600.0);
    let h = st.world.open_world.as_ref().unwrap().sample(x, z).unwrap().height;
    st.player.pos = Vec3::new(x, h + 0.1, z);
    st.camera.pos = st.player.pos + Vec3::new(0.0, 2.5, -4.0);
    st.weather.mode = WeatherMode::Storm;
    let input = FrameInput::default();
    let t0 = std::time::Instant::now();
    let mut max_particles = 0;
    let mut flashes = 0;
    let mut bright = false;
    for _ in 0..(60 * 60) {
        st.step_simulation(1.0 / 60.0, &input, None);
        max_particles = max_particles.max(st.particles.particles.len());
        if st.weather.flash > 0.25 && !bright {
            flashes += 1;
        }
        bright = st.weather.flash > 0.25;
    }
    let per_frame = t0.elapsed().as_secs_f64() * 1e3 / 3600.0;
    let drops = st.particles.particles.iter().filter(|p| p.ch == '|' || p.ch == '/').count();
    println!(
        "WEATHER rain {:.2} storm {:.2} rain_here {:.2} drops {drops} max_particles {max_particles} flashes {flashes} sim {per_frame:.2} ms/frame",
        st.weather.rain,
        st.weather.storm,
        st.rain_here()
    );
    assert!(st.rain_here() > 0.9);
    assert!(drops > 150, "rain streaks: {drops}");
    assert!(flashes >= 2, "lightning flashes: {flashes}");
    assert!(per_frame < 6.0, "simulation too slow in the rain: {per_frame} ms");

    // Clear weather stops the rain.
    st.weather.mode = WeatherMode::Clear;
    for _ in 0..(60 * 20) {
        st.step_simulation(1.0 / 60.0, &input, None);
    }
    assert!(st.weather.rain < 0.05, "rain should stop: {}", st.weather.rain);
}
