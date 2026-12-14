//! Open-world soak: walks, sprints and rides the horse from many points of the map in all
//! directions with the real simulation, and checks the player never ends up below the
//! ground (outside water), never produces NaN, and never leaves the map.
//!
//!   cargo test --release --test ow_soak -- --nocapture
use ash_and_iron::engine::input::FrameInput;
use ash_and_iron::engine::raytracer::RtMode;
use ash_and_iron::game::state::{AppState, GameState};
use glam::{Vec2, Vec3};

const OX: f32 = 6144.0;
const OZ: f32 = -1024.0;

fn terrain(st: &GameState, x: f32, z: f32) -> Option<f32> {
    st.world.open_world.as_ref()?.sample(x, z).map(|s| s.height)
}

#[test]
fn open_world_soak_walk_and_ride() {
    let tmp = std::env::temp_dir().join("ash_ow_soak");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut st = GameState::new(Some(tmp.join("s.json")), Some(RtMode::Off), None, 120, 34);
    st.app_state = AppState::Playing;
    st.debug.god_mode = true;
    let starts: [(f32, f32); 14] = [
        (700.0, 170.0),
        (950.0, 600.0),
        (820.0, 520.0),
        (780.0, 640.0),
        (930.0, 900.0),
        (1000.0, 1040.0),
        (300.0, 600.0),
        (300.0, 1000.0),
        (420.0, 1330.0),
        (1700.0, 1000.0),
        (1600.0, 1600.0),
        (1000.0, 1560.0),
        (1700.0, 360.0),
        (40.0, 900.0),
    ];
    let mut problems = Vec::new();
    for (si, &(u, v)) in starts.iter().enumerate() {
        for dir in 0..4 {
            let (x, z) = (OX + u, OZ + v);
            let Some(h) = terrain(&st, x, z) else { continue };
            st.player.pos = Vec3::new(x, h + 0.1, z);
            st.player.vel_y = 0.0;
            st.player.is_grounded = true;
            st.player.fall_start_y = None;
            st.mounted = false;
            st.camera.yaw = dir as f32 * std::f32::consts::FRAC_PI_2 + si as f32 * 0.3;
            let ride = (si + dir) % 2 == 0;
            let mut input = FrameInput { move_vec: Vec2::new(0.0, 1.0), sprint_held: dir == 3, ..Default::default() };
            let mut below = 0;
            let start = st.player.pos;
            for f in 0..420 {
                st.player.hp = st.player.max_hp;
                input.mount_toggle = ride && f == 2;
                st.step_simulation(1.0 / 60.0, &input, None);
                let p = st.player.pos;
                assert!(p.is_finite(), "NaN position from start {si} dir {dir}");
                if let Some(g) = terrain(&st, p.x, p.z) {
                    let wet = st.world.water_height_at(p + Vec3::Y * 0.2).is_some();
                    if p.y < g - 2.5 && !wet && !st.player.swimming {
                        below += 1;
                        if below == 30 {
                            problems.push(format!("start {si} dir {dir}: below ground at {p:?} (ground {g:.2})"));
                        }
                    } else {
                        below = 0;
                    }
                } else {
                    problems.push(format!("start {si} dir {dir}: left the open world at {p:?}"));
                    break;
                }
            }
            let moved = Vec2::new(st.player.pos.x - start.x, st.player.pos.z - start.z).length();
            println!("RUN start {si} dir {dir} ride {} moved {moved:.1} m, swimming {} mounted {}", ride, st.player.swimming, st.mounted);
        }
    }
    for p in &problems {
        println!("SOAK {p}");
    }
    assert!(problems.is_empty(), "{} soak problems", problems.len());
}
