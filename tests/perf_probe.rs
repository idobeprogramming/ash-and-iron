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
    probe_at(label, zone, None, frames, cols, rows)
}

fn probe_at(label: &str, zone: ZoneId, at: Option<(f32, f32)>, frames: usize, cols: usize, rows: usize) {
    let tmp = std::env::temp_dir().join(format!("ash_perf_probe_{}", label));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, cols, rows);
    st.app_state = AppState::Playing;
    st.player.pos = zone.spawn_pos();
    st.player.zone = zone;
    if let Some((x, z)) = at {
        let s = st.world.open_world.as_ref().unwrap().sample(x, z).expect("inside open world");
        st.player.pos = glam::Vec3::new(x, s.height + 0.05, z);
        st.player.zone = s.region.zone();
        st.camera.pos = st.player.pos + glam::Vec3::new(0.0, 2.0, 4.0);
    }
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

    println!("LIGHTS {label}: {} submitted / {} static", st.lights_scratch.len(), st.world.static_lights.len());
    let n = frames as f64;
    let total = (t_sim + t_scene + t_ui) / n * 1000.0;
    println!(
        "PERF {:<14} sim {:>6.3} | scene {:>6.3} (bvh {:>5.3}) | ui {:>5.3} | total {:>6.3} ms (cpu cap {:>5.0} fps) | dyn tris {:>6} | static {:>7} tris in {:>3}/{:<3} tiles",
        label,
        t_sim / n * 1000.0,
        t_scene / n * 1000.0,
        bvh_ms,
        t_ui / n * 1000.0,
        total,
        1000.0 / total,
        st.rt_scene.dyn_tri_count(),
        st.streamer.stats().resident_tris,
        st.streamer.stats().tiles_resident,
        st.streamer.stats().tiles_total,
    );
}

/// Walks the player straight across the whole world and reports the per-frame streaming
/// cost (tile loads/unloads, BLAS relocation, top-level rebuild) and the resident set size.
#[test]
#[ignore]
fn perf_stream_walk() {
    use glam::Vec3;
    let tmp = std::env::temp_dir().join("ash_perf_stream_walk");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let t0 = Instant::now();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, 160, 45);
    println!("STARTUP world build + stream prime: {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
    st.app_state = AppState::Playing;
    let (ox, oz, cols, rows) = st.streamer.grid_dims();
    let tile = ash_and_iron::game::world_stream::TILE_SIZE;
    let a = Vec3::new(ox, 20.0, oz);
    let b = Vec3::new(ox + cols as f32 * tile, 20.0, oz + rows as f32 * tile);
    let frames = env_usize("PERF_FRAMES", 600);
    let mut worst = 0.0f64;
    let mut total = 0.0f64;
    let mut max_res_tris = 0usize;
    let mut loads = 0usize;
    let mut unloads = 0usize;
    for i in 0..frames {
        let p = a.lerp(b, i as f32 / (frames - 1) as f32);
        st.camera.pos = p;
        let settings = st.stream_settings();
        let t = Instant::now();
        st.streamer.update(&mut st.rt_scene, p, &settings);
        let dt = t.elapsed().as_secs_f64() * 1000.0;
        worst = worst.max(dt);
        total += dt;
        let s = st.streamer.stats();
        max_res_tris = max_res_tris.max(s.resident_tris);
        loads += s.loaded_this_update;
        unloads += s.unloaded_this_update;
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let s = st.streamer.stats();
    println!(
        "STREAM walk {} frames: avg {:.3} ms, worst {:.3} ms | loads {} unloads {} | peak resident {} tris | cache {:.1} MB | sync builds {}",
        frames,
        total / frames as f64,
        worst,
        loads,
        unloads,
        max_res_tris,
        s.cache_bytes as f64 / (1024.0 * 1024.0),
        s.sync_builds_total,
    );
}

/// Open-world probes: Ashenvale town, a monster camp, the valley, the capital.
#[test]
#[ignore]
fn perf_probe_open_world() {
    let frames = env_usize("PERF_FRAMES", 240);
    let cols = env_usize("PERF_COLS", 240);
    let rows = env_usize("PERF_ROWS", 67);
    let ox = 6144.0;
    let oz = -1024.0;
    for (label, u, v) in [
        ("OW Pantheon", 700.0, 162.0),
        ("OW Ashenvale", 950.0, 600.0),
        ("OW BanditCamp", 820.0, 520.0),
        ("OW Capital", 1000.0, 1560.0),
        ("OW Plateau", 1700.0, 1040.0),
    ] {
        probe_at(label, ZoneId::AshenSanctuary, Some((ox + u, oz + v)), frames, cols, rows);
    }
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

/// Open world: cost of building every procedural tile (all cores) and of streaming while
/// walking the Pantheon -> caldera route with the in-game settings.
#[test]
#[ignore]
fn perf_open_world() {
    use ash_and_iron::game::open_world::OpenWorld;
    use ash_and_iron::game::open_world_tiles::open_world_layer;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let ow = Arc::new(OpenWorld::new());
    let t0 = Instant::now();
    let layer = open_world_layer(Arc::clone(&ow));
    println!("OW layer bounds: {:.0} ms ({}x{} tiles)", t0.elapsed().as_secs_f64() * 1000.0, layer.cols, layer.rows);
    let n = layer.cols * layer.rows;
    let next = AtomicUsize::new(0);
    let total = AtomicUsize::new(0);
    let max = AtomicUsize::new(0);
    let t1 = Instant::now();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                if layer.bounds[i].is_none() {
                    continue;
                }
                let c = layer.source.tile_tris(i).len();
                total.fetch_add(c, Ordering::Relaxed);
                max.fetch_max(c, Ordering::Relaxed);
            });
        }
    });
    let ms = t1.elapsed().as_secs_f64() * 1000.0;
    println!(
        "OW all tiles: {} tris total, max {} per tile, {:.0} ms on {} threads ({:.2} ms/tile/thread)",
        total.load(Ordering::Relaxed),
        max.load(Ordering::Relaxed),
        ms,
        threads,
        ms * threads as f64 / n as f64
    );

    let tmp = std::env::temp_dir().join("ash_perf_open_world");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, 160, 45);
    st.app_state = AppState::Playing;
    let route = ow.main_route();
    println!(
        "OW pool capacity at start: {} nodes, {} tris",
        st.rt_scene.static_node_capacity(),
        st.rt_scene.static_tri_capacity()
    );
    let t2 = Instant::now();
    st.streamer
        .ensure_resident_near(&mut st.rt_scene, route[0], ash_and_iron::game::world_stream::SYNC_RADIUS);
    println!("OW teleport sync ring: {:.1} ms", t2.elapsed().as_secs_f64() * 1000.0);
    let frames = env_usize("PERF_FRAMES", 900);
    let (mut worst, mut sum) = (0.0f64, 0.0f64);
    let segs = route.len() - 1;
    for f in 0..frames {
        let x = f as f32 / (frames - 1) as f32 * segs as f32;
        let i = (x.floor() as usize).min(segs - 1);
        let p = route[i].lerp(route[i + 1], x - i as f32) + glam::Vec3::Y * 1.7;
        st.camera.pos = p;
        let settings = st.stream_settings();
        let t = Instant::now();
        st.streamer.ensure_resident_near(&mut st.rt_scene, p, ash_and_iron::game::world_stream::SYNC_RADIUS);
        st.streamer.update(&mut st.rt_scene, p, &settings);
        let dt = t.elapsed().as_secs_f64() * 1000.0;
        if dt > 8.0 {
            let s = st.streamer.stats();
            println!(
                "  spike frame {f}: {dt:.1} ms (loaded {} unloaded {} resident {} tris, sync {})",
                s.loaded_this_update, s.unloaded_this_update, s.resident_tris, s.sync_builds_total
            );
        }
        worst = worst.max(dt);
        sum += dt;
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    println!(
        "OW pool capacity: {} nodes, {} tris; limits {:?}",
        st.rt_scene.static_node_capacity(),
        st.rt_scene.static_tri_capacity(),
        st.rt_scene.static_pool_limits()
    );
    let s = st.streamer.stats();
    println!(
        "OW route walk {frames} frames: avg {:.3} ms worst {:.2} ms | resident {}/{} tiles, {} tris | sync builds {}",
        sum / frames as f64,
        worst,
        s.tiles_resident,
        s.tiles_total,
        s.resident_tris,
        s.sync_builds_total
    );
}
