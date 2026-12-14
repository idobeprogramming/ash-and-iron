//! Native GPU-accelerated ASCII window (`winit 0.30` + `wgpu 24`) running
//! full GPU Compute Ray Tracing and direct-to-swapchain 8x16 ASCII rendering
//! with zero ConPTY overhead and full gamepad + keyboard support.

use crate::engine::gpu_rt::GpuRayTracer;
use crate::engine::input::{FrameInput, InputManager};
use crate::engine::terminal::{Cell, Rgb, TerminalBuffer};
use crate::game::state::{AppState, GameState};
use crate::ui::hud::draw_hud;
use crate::ui::menus::draw_overlays;
use crossterm::event::KeyCode as CtKey;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode as WKey, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

const INIT_WIN_W: u32 = 1440;
const INIT_WIN_H: u32 = 864;
const FIXED_DT: f64 = 1.0 / 240.0;

struct GpuWindowApp {
    state: GameState,
    input_mgr: InputManager,
    overlay_term: TerminalBuffer,
    max_fps: u32,
    max_frame_dur: Option<Duration>,
    last_time: Instant,
    accumulator: f64,

    // Native window & GPU swapchain state
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    gpu: Option<GpuRayTracer>,
    last_res_level: u8,
    last_ui_scale: u8,
    /// 3D scene grid (render resolution); `overlay_term` is the separate HUD/menu grid (UI scale).
    scene_cols: usize,
    scene_rows: usize,
    init_error: Option<String>,
}

impl GpuWindowApp {
    fn new(state: GameState, max_fps: u32) -> Self {
        let init_res = state.save_data.resolution_level;
        let init_ui = state.save_data.ui_scale_level;
        let (cw, ch) = crate::engine::raytracer::resolution_cell_px(init_res);
        let init_cols = (INIT_WIN_W / cw).max(60) as usize;
        let init_rows = (INIT_WIN_H / ch).max(24) as usize;
        let (ucw, uch) = crate::engine::raytracer::ui_scale_cell_px(init_ui);
        let ui_cols = (INIT_WIN_W / ucw).max(60) as usize;
        let ui_rows = (INIT_WIN_H / uch).max(24) as usize;
        let max_frame_dur = if max_fps > 0 {
            Some(Duration::from_secs_f64(1.0 / max_fps as f64))
        } else {
            None
        };
        Self {
            state,
            input_mgr: InputManager::new(),
            overlay_term: TerminalBuffer::new(ui_cols, ui_rows),
            max_fps,
            max_frame_dur,
            last_time: Instant::now(),
            accumulator: 0.0,
            window: None,
            surface: None,
            surface_cfg: None,
            gpu: None,
            last_res_level: init_res,
            last_ui_scale: init_ui,
            scene_cols: init_cols,
            scene_rows: init_rows,
            init_error: None,
        }
    }

    fn cell_px(&self) -> (u32, u32) {
        crate::engine::raytracer::resolution_cell_px(self.state.save_data.resolution_level)
    }

    fn ui_cell_px(&self) -> (u32, u32) {
        crate::engine::raytracer::ui_scale_cell_px(self.state.save_data.ui_scale_level)
    }

    /// Fits both grids to the window: the 3D scene grid (render resolution) and the HUD/menu
    /// grid (UI scale) are sized independently.
    fn sync_grid_to_surface(&mut self) {
        let Some(ref cfg) = self.surface_cfg else {
            return;
        };
        let (cw, ch) = self.cell_px();
        let cols = (cfg.width / cw).max(60) as usize;
        let rows = (cfg.height / ch).max(24) as usize;
        let (ucw, uch) = self.ui_cell_px();
        let ui_cols = (cfg.width / ucw).max(60) as usize;
        let ui_rows = (cfg.height / uch).max(24) as usize;
        self.scene_cols = cols;
        self.scene_rows = rows;
        self.overlay_term.resize_if_needed(ui_cols, ui_rows);
        self.state.renderer.resize(cols, rows);
        if let Some(ref mut gpu) = self.gpu {
            gpu.resize_grid(cols, rows);
            gpu.resize_ui_grid(ui_cols, ui_rows);
        }
    }

    fn render_and_step(&mut self, event_loop: &ActiveEventLoop) {
        let frame_start = Instant::now();
        let raw_dt = (frame_start - self.last_time).as_secs_f64();
        self.last_time = frame_start;
        let clamped_dt = raw_dt.min(0.05);
        self.accumulator += clamped_dt;

        let inst_ms = (raw_dt * 1000.0).max(0.01) as f32;
        let inst_fps = (1000.0 / inst_ms).clamp(1.0, 9999.0);
        self.state.frame_ms_smoothed = self.state.frame_ms_smoothed * 0.90 + inst_ms * 0.10;
        self.state.fps_smoothed = self.state.fps_smoothed * 0.90 + inst_fps * 0.10;

        let frame_input = self.input_mgr.poll_window(clamped_dt as f32);

        let mut first_step = true;
        let mut steps = 0usize;
        while self.accumulator >= FIXED_DT && steps < 12 {
            let step_input = if first_step {
                first_step = false;
                frame_input.clone()
            } else {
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
            self.state
                .step_simulation(FIXED_DT as f32, &step_input, Some(&mut self.input_mgr));
            self.accumulator -= FIXED_DT;
            steps += 1;
            if self.state.quit_requested {
                break;
            }
        }
        if first_step {
            self.state
                .step_simulation(0.0001, &frame_input, Some(&mut self.input_mgr));
        }

        if self.state.quit_requested {
            self.state.auto_save();
            event_loop.exit();
            return;
        }

        if self.state.save_data.resolution_level != self.last_res_level
            || self.state.save_data.ui_scale_level != self.last_ui_scale
        {
            self.last_res_level = self.state.save_data.resolution_level;
            self.last_ui_scale = self.state.save_data.ui_scale_level;
            self.sync_grid_to_surface();
        }

        let (Some(ref surface), Some(ref cfg), Some(ref mut gpu)) =
            (&self.surface, &self.surface_cfg, &mut self.gpu)
        else {
            return;
        };
        if cfg.width == 0 || cfg.height == 0 {
            return;
        }

        let env = self.state.prepare_gpu_frame(self.scene_cols, self.scene_rows);

        // Clear transparent overlay buffer and draw HUD + menus on CPU (only ~5% cells)
        self.overlay_term.back.fill(Cell {
            ch: '\0',
            fg: Rgb::BLACK,
            bg: Rgb::BLACK,
            bold: false,
        });
        if !matches!(
            self.state.app_state,
            AppState::Title | AppState::ProfileSelect | AppState::CharacterCreation | AppState::Inventory
        ) {
            draw_hud(&self.state, &mut self.overlay_term);
        }
        draw_overlays(&self.state, &mut self.overlay_term);

        let menu_dim = if self.state.debug.open {
            Some(0.45)
        } else {
            match self.state.app_state {
                AppState::Title | AppState::ProfileSelect => Some(0.55),
                AppState::SpikeTombMenu | AppState::NpcDialogue | AppState::Victory => Some(0.45),
                AppState::Dead => Some(0.30),
                // Live 3D character previews stay at full brightness.
                AppState::Playing
                | AppState::SpikeTombAnim
                | AppState::Inventory
                | AppState::CharacterCreation => None,
            }
        };

        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                surface.configure(&gpu.device, cfg);
                return;
            }
            Err(wgpu::SurfaceError::Timeout) => return,
            Err(wgpu::SurfaceError::OutOfMemory) => {
                self.state.quit_requested = true;
                event_loop.exit();
                return;
            }
            Err(_) => return,
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (cw, ch) = crate::engine::raytracer::resolution_cell_px(self.state.save_data.resolution_level);
        let (ucw, uch) = crate::engine::raytracer::ui_scale_cell_px(self.state.save_data.ui_scale_level);
        gpu.render_to_surface(
            &view,
            cfg.width,
            cfg.height,
            cw,
            ch,
            ucw,
            uch,
            &self.state.rt_scene,
            self.state.camera.pos,
            self.state.camera.target,
            self.state.camera.fov_y_rad,
            &self.state.lights_scratch,
            &self.state.particles,
            &self.state.renderer,
            &self.overlay_term,
            menu_dim,
            &env,
            &self.state.rt_config,
        );
        frame.present();

        if let Some(target_dur) = self.max_frame_dur {
            let spent = frame_start.elapsed();
            if spent < target_dur {
                std::thread::sleep(target_dur - spent);
            }
        }
    }
}

impl ApplicationHandler for GpuWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Ash & Iron - GPU Ray-Traced 3D ASCII")
            .with_inner_size(LogicalSize::new(INIT_WIN_W as f64, INIT_WIN_H as f64));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.init_error = Some(format!("Failed to create GPU window: {}", e));
                event_loop.exit();
                return;
            }
        };

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = match instance.create_surface(Arc::clone(&window)) {
            Ok(s) => s,
            Err(e) => {
                self.init_error = Some(format!("Failed to create GPU surface: {}", e));
                event_loop.exit();
                return;
            }
        };

        let phys = window.inner_size();
        let w = phys.width.max(640);
        let h = phys.height.max(360);
        let (cw, ch) = self.cell_px();
        let cols = (w / cw).max(60) as usize;
        let rows = (h / ch).max(24) as usize;

        let (mut gpu, adapter) = match GpuRayTracer::new(
            &instance,
            Some(&surface),
            None,
            &self.state.rt_scene,
            cols,
            rows,
        ) {
            Ok(pair) => pair,
            Err(err) => {
                self.init_error = Some(err);
                event_loop.exit();
                return;
            }
        };
        self.state
            .configure_gpu_stream_budget(gpu.static_pool_budget());

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let present_mode = if self.max_fps == 0 {
            if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
                wgpu::PresentMode::Immediate
            } else if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
                wgpu::PresentMode::Mailbox
            } else {
                wgpu::PresentMode::Fifo
            }
        } else {
            wgpu::PresentMode::Fifo
        };

        let surface_cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&gpu.device, &surface_cfg);
        gpu.ensure_present_pipeline(format);

        let gpu_label = format!("{} [{}]", gpu.adapter_info.name, gpu.adapter_info.backend);
        window.set_title(&format!(
            "Ash & Iron  |  GPU: {}  |  F11 Fullscreen  +/- Zoom",
            gpu_label
        ));
        self.state.gpu_adapter_label = Some(gpu_label);

        self.window = Some(window);
        self.surface = Some(surface);
        self.surface_cfg = Some(surface_cfg);
        self.gpu = Some(gpu);
        self.sync_grid_to_surface();
        self.last_time = Instant::now();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.state.quit_requested = true;
                self.state.auto_save();
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                self.input_mgr.set_window_focused(focused);
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    if let (Some(ref surface), Some(ref mut cfg), Some(ref gpu)) =
                        (&self.surface, &mut self.surface_cfg, &self.gpu)
                    {
                        cfg.width = new_size.width;
                        cfg.height = new_size.height;
                        surface.configure(&gpu.device, cfg);
                    }
                    self.sync_grid_to_surface();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(vk) = event.physical_key {
                    if pressed && !event.repeat {
                        match vk {
                            WKey::F11 => {
                                if let Some(ref w) = self.window {
                                    if w.fullscreen().is_some() {
                                        w.set_fullscreen(None);
                                    } else {
                                        w.set_fullscreen(Some(Fullscreen::Borderless(None)));
                                    }
                                }
                                return;
                            }
                            WKey::Equal | WKey::NumpadAdd => {
                                self.state.cycle_resolution_level(1);
                                self.last_res_level = self.state.save_data.resolution_level;
                                self.sync_grid_to_surface();
                                return;
                            }
                            WKey::Minus | WKey::NumpadSubtract => {
                                self.state.cycle_resolution_level(-1);
                                self.last_res_level = self.state.save_data.resolution_level;
                                self.sync_grid_to_surface();
                                return;
                            }
                            _ => {}
                        }
                    }
                    if let Some(ct) = map_winit_key(vk) {
                        self.input_mgr.push_window_key(ct, pressed, event.repeat);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_and_step(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(ref w) = self.window {
            w.request_redraw();
        }
    }
}

fn map_winit_key(vk: WKey) -> Option<CtKey> {
    match vk {
        WKey::KeyW => Some(CtKey::Char('w')),
        WKey::KeyA => Some(CtKey::Char('a')),
        WKey::KeyS => Some(CtKey::Char('s')),
        WKey::KeyD => Some(CtKey::Char('d')),
        WKey::KeyZ => Some(CtKey::Char('z')),
        WKey::KeyQ => Some(CtKey::Char('q')),
        WKey::KeyJ => Some(CtKey::Char('j')),
        WKey::KeyK => Some(CtKey::Char('k')),
        WKey::KeyL => Some(CtKey::Char('l')),
        WKey::ShiftLeft | WKey::ShiftRight => Some(CtKey::Char('l')),
        WKey::KeyU => Some(CtKey::Char('u')),
        WKey::Space => Some(CtKey::Char(' ')),
        WKey::KeyR => Some(CtKey::Char('r')),
        WKey::KeyF => Some(CtKey::Char('f')),
        WKey::KeyE => Some(CtKey::Char('e')),
        WKey::Tab => Some(CtKey::Tab),
        WKey::Digit1 => Some(CtKey::Char('1')),
        WKey::Digit2 => Some(CtKey::Char('2')),
        WKey::Digit3 => Some(CtKey::Char('3')),
        WKey::KeyC => Some(CtKey::Char('c')),
        WKey::KeyV => Some(CtKey::Char('v')),
        WKey::KeyI => Some(CtKey::Char('i')),
        WKey::Escape => Some(CtKey::Esc),
        WKey::Enter | WKey::NumpadEnter => Some(CtKey::Enter),
        WKey::Backspace => Some(CtKey::Backspace),
        WKey::ArrowUp => Some(CtKey::Up),
        WKey::ArrowDown => Some(CtKey::Down),
        WKey::ArrowLeft => Some(CtKey::Left),
        WKey::ArrowRight => Some(CtKey::Right),
        WKey::F1 => Some(CtKey::F(1)),
        WKey::Backquote => Some(CtKey::Char('`')),
        _ => None,
    }
}

/// Launches the native GPU-accelerated Ray-Traced ASCII window.
/// Returns `Err` cleanly if no GPU or display surface is available so caller can fall back to terminal.
pub fn run_gpu_window(state: GameState, max_fps: u32) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("Failed to create event loop: {}", e))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = GpuWindowApp::new(state, max_fps);
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("GPU window event loop error: {}", e))?;
    if let Some(err) = app.init_error {
        return Err(err);
    }
    Ok(())
}
