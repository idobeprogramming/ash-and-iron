//! Ash & Iron -- Real-Time Unlocked-FPS 3D Ray-Traced ASCII Souls-Like in Rust.

use ash_and_iron::engine::gpu_rt::GpuRayTracer;
use ash_and_iron::engine::gpu_window::run_gpu_window;
use ash_and_iron::engine::input::{FrameInput, InputManager};
use ash_and_iron::engine::raytracer::{RtMode, RtQuality};
use ash_and_iron::engine::terminal::{TerminalBuffer, TerminalGuard};
use ash_and_iron::game::headless::{
    resolve_save_path, run_bench, run_bench_gpu, run_headless_script,
};
use ash_and_iron::game::save::reset_save_at_path;
use ash_and_iron::game::state::GameState;
use ash_and_iron::ui::hud::draw_hud;
use ash_and_iron::ui::menus::draw_overlays;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

struct CliOptions {
    help: bool,
    bench: bool,
    headless: bool,
    dump_state: bool,
    reset_save: bool,
    terminal: bool,
    legacy_world: bool,
    cpu: bool,
    gpu: bool,
    script: Option<PathBuf>,
    rt_mode: Option<RtMode>,
    rt_quality: Option<RtQuality>,
    max_fps: u32,
    frames: usize,
}

impl Default for CliOptions {
    fn default() -> Self {
        Self {
            help: false,
            bench: false,
            headless: false,
            dump_state: false,
            reset_save: false,
            terminal: false,
            legacy_world: false,
            cpu: false,
            gpu: false,
            script: None,
            rt_mode: None,
            rt_quality: None,
            max_fps: 0,
            frames: 60,
        }
    }
}

fn parse_args(args: &[String]) -> Result<CliOptions, String> {
    let mut opts = CliOptions::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--help" | "-h" => opts.help = true,
            "--bench" => opts.bench = true,
            "--headless" => opts.headless = true,
            "--dump-state" => opts.dump_state = true,
            "--reset-save" => opts.reset_save = true,
            "--open-world" => ash_and_iron::game::open_world::START_IN_OPEN_WORLD
                .store(true, std::sync::atomic::Ordering::Relaxed),
            "--legacy-world" => opts.legacy_world = true,
            "--terminal" => opts.terminal = true,
            "--cpu" => opts.cpu = true,
            "--gpu" => opts.gpu = true,
            "--script" | "--rt-mode" | "--rt-quality" | "--max-fps" | "--frames" => {
                if i + 1 >= args.len() {
                    return Err(format!("Missing value for flag {}", arg));
                }
                i += 1;
                let val = args[i].as_str();
                match arg {
                    "--script" => opts.script = Some(PathBuf::from(val)),
                    "--rt-mode" => {
                        opts.rt_mode = Some(match val.to_ascii_lowercase().as_str() {
                            "off" => RtMode::Off,
                            "hybrid" => RtMode::Hybrid,
                            "full" => RtMode::Full,
                            _ => {
                                return Err(format!(
                                    "Invalid --rt-mode '{}'. Valid choices: off, hybrid, full",
                                    val
                                ));
                            }
                        });
                    }
                    "--rt-quality" => {
                        opts.rt_quality = Some(match val.to_ascii_lowercase().as_str() {
                            "low" => RtQuality::Low,
                            "medium" => RtQuality::Medium,
                            "high" => RtQuality::High,
                            _ => {
                                return Err(format!(
                                    "Invalid --rt-quality '{}'. Valid choices: low, medium, high",
                                    val
                                ));
                            }
                        });
                    }
                    "--max-fps" => {
                        let parsed: i64 = val
                            .parse()
                            .map_err(|_| format!("Invalid integer for --max-fps: '{}'", val))?;
                        if parsed < 0 {
                            return Err("--max-fps must be >= 0 (0 = unlocked)".to_string());
                        }
                        opts.max_fps = parsed as u32;
                    }
                    "--frames" => {
                        let parsed: i64 = val
                            .parse()
                            .map_err(|_| format!("Invalid integer for --frames: '{}'", val))?;
                        if parsed <= 0 {
                            return Err("--frames must be > 0".to_string());
                        }
                        opts.frames = parsed as usize;
                    }
                    _ => {}
                }
            }
            _ => return Err(format!("Unknown CLI flag: {}", arg)),
        }
        i += 1;
    }
    Ok(opts)
}

fn print_help() {
    println!(
        "Ash & Iron (3D ASCII Souls-Like with Real-Time Ray Tracing)\n\
Usage: ash-and-iron [OPTIONS]\n\
  --help                 Show this English help message\n\
  --max-fps <N>          Cap frame rate at N (0 = unlocked, default 0)\n\
  --rt-mode <m>          Ray tracing mode: off | hybrid | full (default hybrid)\n\
  --rt-quality <q>       Ray tracing quality: low | medium | high (default medium)\n\
  --terminal             Run in console terminal mode instead of native GPU window\n\
  --cpu                  Force CPU software ray tracer\n\
  --gpu                  Use GPU Compute RT in --bench mode\n\
  --bench                Run headless 3D + RT benchmark and print JSON metrics\n\
  --frames <N>           Number of benchmark frames (must be > 0, default 60)\n\
  --headless             Run without raw terminal side effects\n\
  --script <path>        Execute JSON input script\n\
  --dump-state           Print final JSON game state to stdout\n\
  --reset-save           Reset save file to clean defaults\n\
  --open-world           New game (and --bench) starts on the Pantheon summit\n\
  --legacy-world         Play the old 32-zone realm instead of the open world\n\
\n\
Controls (Gamepad / Keyboard):\n\
  Left Stick / WASD      Move 3D character\n\
  Right Stick / Arrows   Orbit 3D camera\n\
  R3 / Tab               Lock-On target\n\
  RB / J                 Light Attack (3-hit combo)\n\
  RT / K                 Heavy Attack (armor crack & poise break)\n\
  LB / L or Shift        Guard\n\
  LT / U                 Parry / Unique Boss Weapon Art\n\
  B / Space              Dodge Roll (i-frames) / Hold to Sprint\n\
  X / R or F             Use Quick Item (Ashen Vial, Lumen Flashbang, Firebomb, Resins)\n\
  A / E                  Interact (Enter Iron Spike Tomb, Pull Lever, Traverse Fog Gate)\n\
  D-Pad Left/Right / 1-2 Swap Primary & Secondary Weapons\n\
  D-Pad Down / 3 or C    Cycle Quick-Item Belt\n\
  D-Pad Up / V           Toggle 3rd-Person / 1st-Person Camera\n\
  Start / Esc or I       Inventory & Live Ray Tracing Settings\n\
  F11 / +/- (GPU Window) Toggle Fullscreen / Adjust ASCII Cell Scale"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("Error: {}", msg);
            return ExitCode::from(2);
        }
    };

    if opts.help {
        print_help();
        return ExitCode::SUCCESS;
    }
    // A plain `cargo run` plays the current game: the open world. Benches and scripted
    // headless runs keep their historical default (the legacy realm) unless asked.
    if !opts.legacy_world && !opts.bench && !opts.headless && opts.script.is_none() {
        ash_and_iron::game::open_world::START_IN_OPEN_WORLD.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    let save_path = resolve_save_path();
    if opts.reset_save {
        if let Err(err) = reset_save_at_path(&save_path) {
            eprintln!("Error resetting save: {}", err);
            return ExitCode::from(1);
        }
        if !opts.bench && !opts.headless {
            return ExitCode::SUCCESS;
        }
    }

    if opts.bench {
        let mode = opts.rt_mode.unwrap_or(RtMode::Hybrid);
        let quality = opts.rt_quality.unwrap_or(RtQuality::Medium);
        let result = if opts.gpu && !opts.cpu {
            run_bench_gpu(mode, quality, opts.frames, opts.max_fps)
        } else {
            run_bench(mode, quality, opts.frames, opts.max_fps)
        };
        match result {
            Ok(json) => {
                println!("{}", json);
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                eprintln!("Benchmark error: {}", err);
                return ExitCode::from(1);
            }
        }
    }

    if opts.headless {
        let Some(script_path) = opts.script else {
            eprintln!("Error: --headless requires --script <path>");
            return ExitCode::from(2);
        };
        if !script_path.exists() {
            eprintln!("Error: Script file not found: {}", script_path.display());
            return ExitCode::from(2);
        }
        match run_headless_script(&script_path, opts.rt_mode, opts.rt_quality, opts.dump_state) {
            Ok(Some(json)) => {
                println!("{}", json);
                return ExitCode::SUCCESS;
            }
            Ok(None) => return ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Error: {}", err);
                return ExitCode::from(2);
            }
        }
    }

    // Default interactive launch: Native GPU-accelerated Ray-Traced ASCII window!
    // Automatically falls back to terminal mode if --terminal/--cpu is set or no GPU surface exists.
    if !opts.terminal && !opts.cpu {
        let state = GameState::new(
            Some(save_path.clone()),
            opts.rt_mode,
            opts.rt_quality,
            180,
            54,
        );
        match run_gpu_window(state, opts.max_fps) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("GPU window unavailable ({}); falling back to terminal mode.", err);
            }
        }
    }

    // Fallback or explicit --terminal mode
    if let Err(err) = run_interactive_terminal(opts, save_path) {
        eprintln!("Runtime error: {}", err);
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn run_interactive_terminal(opts: CliOptions, save_path: PathBuf) -> std::io::Result<()> {
    let _guard = TerminalGuard::enter()?;
    let (init_w, init_h) = crossterm::terminal::size().unwrap_or((120, 40));
    let mut term = TerminalBuffer::new(init_w as usize, init_h as usize);
    let mut input_mgr = InputManager::new();
    let mut state = GameState::new(
        Some(save_path),
        opts.rt_mode,
        opts.rt_quality,
        term.width,
        term.height,
    );

    // Optional GPU Compute RT backend even inside --terminal mode (unless --cpu)
    let mut gpu_rt = if !opts.cpu {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });
        match GpuRayTracer::new(&instance, None, None, &state.rt_scene, term.width, term.height) {
            Ok((gpu, _)) => {
                state.configure_gpu_stream_budget(gpu.static_pool_budget());
                state.gpu_adapter_label = Some(format!(
                    "{} [{}]",
                    gpu.adapter_info.name, gpu.adapter_info.backend
                ));
                Some(gpu)
            }
            Err(_) => None,
        }
    } else {
        None
    };

    const FIXED_DT: f64 = 1.0 / 240.0;
    let max_frame_dur = if opts.max_fps > 0 {
        Some(Duration::from_secs_f64(1.0 / opts.max_fps as f64))
    } else {
        None
    };

    let mut last_time = Instant::now();
    let mut accumulator = 0.0f64;

    while !state.quit_requested {
        let frame_start = Instant::now();
        let raw_dt = (frame_start - last_time).as_secs_f64();
        last_time = frame_start;
        let clamped_dt = raw_dt.min(0.05);
        accumulator += clamped_dt;

        // Exponentially smoothed live FPS & frametime readout
        let inst_ms = (raw_dt * 1000.0).max(0.01) as f32;
        let inst_fps = (1000.0 / inst_ms).clamp(1.0, 9999.0);
        state.frame_ms_smoothed = state.frame_ms_smoothed * 0.90 + inst_ms * 0.10;
        state.fps_smoothed = state.fps_smoothed * 0.90 + inst_fps * 0.10;

        // Poll native gamepad + keyboard once per render frame
        let frame_input = input_mgr.poll(clamped_dt as f32);
        if let Some((rw, rh)) = frame_input.resized {
            term.resize_if_needed(rw as usize, rh as usize);
        }

        // Fixed 240 Hz deterministic Souls-like simulation
        let mut first_step = true;
        let mut steps = 0usize;
        while accumulator >= FIXED_DT && steps < 12 {
            let step_input = if first_step {
                first_step = false;
                frame_input.clone()
            } else {
                // Keep continuous axes & held states; clear one-shot edge triggers after first sub-step
                let mut cont = FrameInput::default();
                cont.move_vec = frame_input.move_vec;
                cont.camera_vec = frame_input.camera_vec;
                cont.guard_held = frame_input.guard_held;
                cont.sprint_held = frame_input.sprint_held;
                cont.heavy_held = frame_input.heavy_held;
                cont.gamepad_connected = frame_input.gamepad_connected;
                cont.gamepad_name = frame_input.gamepad_name.clone();
                cont.using_gamepad = frame_input.using_gamepad;
                cont
            };
            state.step_simulation(FIXED_DT as f32, &step_input, Some(&mut input_mgr));
            accumulator -= FIXED_DT;
            steps += 1;
            if state.quit_requested {
                break;
            }
        }
        if first_step {
            // Even when running >240 FPS, ensure edge inputs are processed with zero latency!
            state.step_simulation(0.0001, &frame_input, Some(&mut input_mgr));
        }

        // Unlocked-FPS 3D Ray-Traced ASCII render (GPU Compute if available, else CPU) + HUD + overlays
        if let Some(ref mut gpu) = gpu_rt {
            let env = state.prepare_gpu_frame(term.width, term.height);
            state.last_rt_stats = gpu.render_to_terminal(
                &state.rt_scene,
                state.camera.pos,
                state.camera.target,
                state.camera.fov_y_rad,
                &state.lights_scratch,
                &env,
                &state.rt_config,
                &mut term,
            );
        } else {
            state.render_3d(&mut term);
        }
        if state.app_state != ash_and_iron::game::state::AppState::Title {
            draw_hud(&state, &mut term);
        }
        draw_overlays(&state, &mut term);
        term.present()?;

        // Unlocked by default (--max-fps 0); optional sleep only if user requested a cap
        if let Some(target_dur) = max_frame_dur {
            let spent = frame_start.elapsed();
            if spent < target_dur {
                std::thread::sleep(target_dur - spent);
            }
        }
    }

    state.auto_save();
    Ok(())
}
