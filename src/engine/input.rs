use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, Event as GilrsEvent, EventType, GamepadId, Gilrs};
use glam::Vec2;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BufferedAction {
    LightAttack,
    HeavyAttack,
    Dodge,
    ParryOrArt,
    UseItem,
    Interact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RumbleKind {
    LightHit,
    HeavyHit,
    Parry,
    Flashbang,
    SpikeTombSlam,
    BossShockwave,
    PlayerDamaged,
    Death,
}

#[derive(Debug, Clone, Default)]
pub struct FrameInput {
    /// Analog movement in [-1, 1] (x = right, y = forward).
    pub move_vec: Vec2,
    /// Analog camera look in [-1, 1] (x = yaw right, y = pitch up).
    pub camera_vec: Vec2,

    // Combat & gameplay edge triggers
    pub light_attack: bool,
    pub heavy_attack: bool,
    pub heavy_held: bool,
    pub left_attack: bool,
    pub left_attack_held: bool,
    pub guard_held: bool,
    pub parry_or_art: bool,
    pub trick_transform: bool,
    pub cast_spell: bool,
    pub cast_held: bool,
    pub cycle_spell: bool,
    pub jump_pressed: bool,
    pub dodge_pressed: bool,
    pub sprint_held: bool,
    pub use_item: bool,
    pub interact: bool,
    pub lock_on: bool,
    pub switch_target_dir: i8,

    // Text input for Character Creation profile naming
    pub typed_chars: Vec<char>,
    pub backspace_pressed: bool,

    // Equipment / camera / menu edge triggers
    pub swap_primary: bool,
    pub swap_secondary: bool,
    pub two_hand_toggle: bool,
    pub cycle_item: bool,
    pub toggle_camera: bool,
    /// Call / dismount the horse (B).
    pub mount_toggle: bool,
    /// Open / close the world map (M).
    pub map_toggle: bool,
    /// Raise / lower the hand lantern (N).
    pub lantern_toggle: bool,
    pub menu_toggle: bool,
    pub quit_requested: bool,
    /// F1 / backtick: toggles the debug / cheat menu.
    pub debug_menu: bool,

    // Menu navigation edge triggers
    pub nav_up: bool,
    pub nav_down: bool,
    pub nav_left: bool,
    pub nav_right: bool,
    pub confirm: bool,
    pub cancel: bool,

    // Resize notification
    pub resized: Option<(u16, u16)>,

    // Device info for dynamic HUD glyphs
    pub gamepad_connected: bool,
    pub gamepad_name: String,
    pub using_gamepad: bool,
}

#[derive(Debug, Clone, Copy)]
struct BufferedEntry {
    action: BufferedAction,
    expires_at: Instant,
}

#[derive(Default)]
struct PrevButtons {
    light: bool,
    heavy: bool,
    left_attack: bool,
    parry: bool,
    trick: bool,
    cast: bool,
    cycle_spell: bool,
    jump: bool,
    dodge: bool,
    use_item: bool,
    interact: bool,
    lock_on: bool,
    swap_primary: bool,
    swap_secondary: bool,
    two_hand_toggle: bool,
    cycle_item: bool,
    toggle_camera: bool,
    mount_toggle: bool,
    map_toggle: bool,
    lantern_toggle: bool,
    menu_toggle: bool,
    nav_up: bool,
    nav_down: bool,
    nav_left: bool,
    nav_right: bool,
    switch_ready: bool,
    dodge_held_time: f32,
}

pub struct InputManager {
    gilrs: Option<Gilrs>,
    active_gamepad: Option<GamepadId>,
    active_effects: Vec<(Effect, Instant)>,
    prev: PrevButtons,
    buffer: Vec<BufferedEntry>,
    key_decay: HashMap<KeyCode, Instant>,
    window_held: HashSet<KeyCode>,
    window_edges: Vec<KeyCode>,
    window_focused: bool,
    using_gamepad: bool,
}

impl InputManager {
    pub fn new() -> Self {
        let mut gilrs = Gilrs::new().ok();
        let mut active_gamepad = None;
        let mut using_gamepad = false;
        if let Some(ref mut g) = gilrs {
            if let Some((id, gp)) = g.gamepads().find(|(_, gp)| gp.is_connected()) {
                active_gamepad = Some(id);
                using_gamepad = gp.is_connected();
            }
        }
        Self {
            gilrs,
            active_gamepad,
            active_effects: Vec::new(),
            prev: PrevButtons {
                switch_ready: true,
                ..Default::default()
            },
            buffer: Vec::new(),
            key_decay: HashMap::new(),
            window_held: HashSet::new(),
            window_edges: Vec::new(),
            window_focused: true,
            using_gamepad,
        }
    }

    /// Feeds native GUI window keyboard events into `InputManager` (used by `gpu_window`).
    pub fn push_window_key(&mut self, code: KeyCode, pressed: bool, repeat: bool) {
        self.using_gamepad = false;
        if pressed {
            self.window_held.insert(code);
            if !repeat
                || matches!(
                    code,
                    KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right
                )
            {
                self.window_edges.push(code);
            }
        } else {
            self.window_held.remove(&code);
        }
    }

    pub fn set_window_focused(&mut self, focused: bool) {
        self.window_focused = focused;
        if !focused {
            self.window_held.clear();
            self.key_decay.clear();
            self.window_edges.clear();
        }
    }

    pub fn trigger_rumble(&mut self, kind: RumbleKind) {
        let Some(ref mut gilrs) = self.gilrs else {
            return;
        };
        let Some(id) = self.active_gamepad else {
            return;
        };

        let (strong, weak, duration_ms): (u16, u16, u32) = match kind {
            RumbleKind::LightHit => (14_000, 26_000, 85),
            RumbleKind::HeavyHit => (44_000, 32_000, 170),
            RumbleKind::Parry => (56_000, 52_000, 210),
            RumbleKind::Flashbang => (52_000, 62_000, 300),
            RumbleKind::SpikeTombSlam => (65_000, 58_000, 480),
            RumbleKind::BossShockwave => (60_000, 42_000, 320),
            RumbleKind::PlayerDamaged => (38_000, 40_000, 160),
            RumbleKind::Death => (65_000, 50_000, 620),
        };

        let replay = Replay {
            after: Ticks::from_ms(0),
            play_for: Ticks::from_ms(duration_ms),
            with_delay: Ticks::from_ms(0),
        };

        let built = EffectBuilder::new()
            .add_effect(BaseEffect {
                kind: BaseEffectType::Strong { magnitude: strong },
                scheduling: replay,
                ..Default::default()
            })
            .add_effect(BaseEffect {
                kind: BaseEffectType::Weak { magnitude: weak },
                scheduling: replay,
                ..Default::default()
            })
            .gamepads(&[id])
            .finish(gilrs);

        if let Ok(effect) = built {
            let _ = effect.play();
            let now = Instant::now();
            self.active_effects.retain(|(_, exp)| *exp > now);
            if self.active_effects.len() >= 4 {
                self.active_effects.remove(0);
            }
            self.active_effects
                .push((effect, now + Duration::from_millis(duration_ms as u64 + 60)));
        }
    }

    pub fn push_buffer(&mut self, action: BufferedAction) {
        let exp = Instant::now() + Duration::from_millis(165);
        self.buffer.retain(|e| e.action != action);
        self.buffer.push(BufferedEntry {
            action,
            expires_at: exp,
        });
    }

    pub fn consume_buffered(&mut self, action: BufferedAction) -> bool {
        let now = Instant::now();
        self.buffer.retain(|e| e.expires_at > now);
        if let Some(pos) = self.buffer.iter().position(|e| e.action == action) {
            self.buffer.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn clear_buffer(&mut self) {
        self.buffer.clear();
    }

    pub fn poll(&mut self, dt: f32) -> FrameInput {
        self.poll_internal(dt, true)
    }

    /// Polls gamepad + queued native window keyboard events without touching crossterm stdin.
    pub fn poll_window(&mut self, dt: f32) -> FrameInput {
        self.poll_internal(dt, false)
    }

    fn poll_internal(&mut self, dt: f32, read_crossterm: bool) -> FrameInput {
        let now = Instant::now();
        self.active_effects.retain(|(_, exp)| *exp > now);
        self.buffer.retain(|e| e.expires_at > now);

        let mut frame = FrameInput::default();

        // 1. Drain crossterm terminal events (only in terminal mode) + native window key edges
        let mut kb_edges: Vec<KeyCode> = std::mem::take(&mut self.window_edges);
        if read_crossterm {
            while event::poll(Duration::ZERO).unwrap_or(false) {
                if let Ok(ev) = event::read() {
                    match ev {
                        Event::FocusGained => self.window_focused = true,
                        Event::FocusLost => {
                            self.window_focused = false;
                            self.key_decay.clear();
                        }
                        Event::Resize(w, h) => frame.resized = Some((w, h)),
                        Event::Key(ke) => {
                            if ke.kind == KeyEventKind::Release {
                                self.key_decay.remove(&ke.code);
                                continue;
                            }
                            if ke.code == KeyCode::Char('c')
                                && ke.modifiers.contains(KeyModifiers::CONTROL)
                            {
                                frame.quit_requested = true;
                            }
                            self.using_gamepad = false;
                            self.key_decay
                                .insert(ke.code, now + Duration::from_millis(145));
                            if ke.kind == KeyEventKind::Press {
                                kb_edges.push(ke.code);
                            }
                        }
                        _ => {}
                    }
                }
            }
            self.key_decay.retain(|_, exp| *exp > now);
        }

        // 2. Poll gilrs gamepad events
        if let Some(ref mut gilrs) = self.gilrs {
            while let Some(GilrsEvent { id, event, .. }) = gilrs.next_event() {
                match event {
                    EventType::Connected => {
                        self.active_gamepad = Some(id);
                        self.using_gamepad = true;
                    }
                    EventType::Disconnected => {
                        if self.active_gamepad == Some(id) {
                            self.active_gamepad = gilrs
                                .gamepads()
                                .find(|(_, gp)| gp.is_connected())
                                .map(|(gid, _)| gid);
                        }
                    }
                    EventType::ButtonPressed(_, _) | EventType::AxisChanged(_, _, _) => {
                        self.active_gamepad = Some(id);
                        self.using_gamepad = true;
                    }
                    _ => {}
                }
            }

            if self.active_gamepad.is_none() {
                self.active_gamepad = gilrs
                    .gamepads()
                    .find(|(_, gp)| gp.is_connected())
                    .map(|(gid, _)| gid);
            }
        }

        // 3. Read active gamepad analog + buttons
        let mut gp_move = Vec2::ZERO;
        let mut gp_cam = Vec2::ZERO;
        let mut gp_light = false;
        let mut gp_heavy = false;
        let mut gp_guard = false;
        let mut gp_parry = false;
        let mut gp_dodge = false;
        let mut gp_trick = false;
        let mut gp_use = false;
        let mut gp_interact = false;
        let mut gp_lock = false;
        let mut gp_swap_p = false;
        let mut gp_swap_s = false;
        let mut gp_cycle_i = false;
        let mut gp_cam_toggle = false;
        let mut gp_menu = false;
        let mut gp_nav_up = false;
        let mut gp_nav_down = false;
        let mut gp_nav_left = false;
        let mut gp_nav_right = false;

        if let (Some(ref gilrs), Some(id)) = (&self.gilrs, self.active_gamepad) {
            let gp = gilrs.gamepad(id);
            if gp.is_connected() {
                frame.gamepad_connected = true;
                frame.gamepad_name = gp.name().to_string();

                let lx = gp.axis_data(Axis::LeftStickX).map_or(0.0, |a| a.value());
                let ly = gp.axis_data(Axis::LeftStickY).map_or(0.0, |a| a.value());
                gp_move = apply_radial_deadzone(Vec2::new(lx, ly), 0.16);

                let rx = gp.axis_data(Axis::RightStickX).map_or(0.0, |a| a.value());
                let ry = gp.axis_data(Axis::RightStickY).map_or(0.0, |a| a.value());
                gp_cam = apply_radial_deadzone(Vec2::new(rx, ry), 0.16);

                // Target switch pulse on right stick horizontal flick
                if gp_cam.x.abs() > 0.65 && self.prev.switch_ready {
                    frame.switch_target_dir = if gp_cam.x > 0.0 { 1 } else { -1 };
                    self.prev.switch_ready = false;
                } else if gp_cam.x.abs() < 0.28 {
                    self.prev.switch_ready = true;
                }

                let btn_val = |b: Button| {
                    gp.is_pressed(b)
                        || gp
                            .button_data(b)
                            .map_or(false, |d| d.is_pressed() || d.value() > 0.35)
                };

                gp_light = btn_val(Button::RightTrigger); // RB / R1
                gp_heavy = btn_val(Button::RightTrigger2)
                    || gp
                        .axis_data(Axis::RightZ)
                        .map_or(false, |a| a.value() > 0.35); // RT / R2
                gp_guard = btn_val(Button::LeftTrigger); // LB / L1
                gp_parry = btn_val(Button::LeftTrigger2)
                    || gp
                        .axis_data(Axis::LeftZ)
                        .map_or(false, |a| a.value() > 0.35); // LT / L2
                gp_dodge = btn_val(Button::East); // B / Circle
                gp_trick = btn_val(Button::North); // Y / Triangle -> Trick Weapon Transform!
                gp_use = btn_val(Button::West); // X / Square
                gp_interact = btn_val(Button::South); // A / Cross
                gp_lock = btn_val(Button::RightThumb); // R3
                gp_swap_p = btn_val(Button::DPadRight);
                gp_swap_s = btn_val(Button::DPadLeft);
                gp_cycle_i = btn_val(Button::DPadDown);
                gp_cam_toggle = btn_val(Button::DPadUp);
                gp_menu = btn_val(Button::Start) || btn_val(Button::Select);

                gp_nav_up = btn_val(Button::DPadUp) || gp_move.y > 0.55;
                gp_nav_down = btn_val(Button::DPadDown) || gp_move.y < -0.55;
                gp_nav_left = btn_val(Button::DPadLeft) || gp_move.x < -0.55;
                gp_nav_right = btn_val(Button::DPadRight) || gp_move.x > 0.55;
            }
        }

        // 4. Keyboard held state (native window held set + Win32 when focused + crossterm decay)
        let key_down = |code: KeyCode, vk: i32| -> bool {
            if self.window_held.contains(&code) || self.key_decay.contains_key(&code) {
                return true;
            }
            #[cfg(windows)]
            if self.window_focused && vk != 0 {
                return win32_key_down(vk);
            }
            let _ = vk;
            false
        };

        let mut kb_move = Vec2::ZERO;
        if key_down(KeyCode::Char('w'), 0x57) || key_down(KeyCode::Char('z'), 0x5A) {
            kb_move.y += 1.0;
        }
        if key_down(KeyCode::Char('s'), 0x53) {
            kb_move.y -= 1.0;
        }
        if key_down(KeyCode::Char('d'), 0x44) {
            kb_move.x += 1.0;
        }
        if key_down(KeyCode::Char('a'), 0x41) || key_down(KeyCode::Char('q'), 0x51) {
            kb_move.x -= 1.0;
        }
        if kb_move.length_squared() > 1.0 {
            kb_move = kb_move.normalize();
        }

        let mut kb_cam = Vec2::ZERO;
        if key_down(KeyCode::Right, 0x27) {
            kb_cam.x += 1.0;
        }
        if key_down(KeyCode::Left, 0x25) {
            kb_cam.x -= 1.0;
        }
        if key_down(KeyCode::Up, 0x26) {
            kb_cam.y += 1.0;
        }
        if key_down(KeyCode::Down, 0x28) {
            kb_cam.y -= 1.0;
        }

        let kb_light = key_down(KeyCode::Char('j'), 0x4A);
        let kb_heavy = key_down(KeyCode::Char('k'), 0x4B);
        let kb_left_atk = key_down(KeyCode::Char('h'), 0x48);
        let kb_guard = key_down(KeyCode::Char('l'), 0x4C) || key_down(KeyCode::Null, 0xA0); // L or LShift
        let kb_parry = key_down(KeyCode::Char('u'), 0x55);
        let kb_trick = key_down(KeyCode::Char('t'), 0x54);
        let kb_cast = key_down(KeyCode::Char('g'), 0x47);
        let kb_cycle_spell = key_down(KeyCode::Char('4'), 0x34);
        let kb_jump = key_down(KeyCode::Char('f'), 0x46);
        let kb_dodge = key_down(KeyCode::Char(' '), 0x20);
        let kb_use = key_down(KeyCode::Char('r'), 0x52);
        let kb_interact = key_down(KeyCode::Char('e'), 0x45);
        let kb_lock = key_down(KeyCode::Tab, 0x09);
        let kb_swap_p = key_down(KeyCode::Char('1'), 0x31);
        let kb_swap_s = key_down(KeyCode::Char('2'), 0x32);
        let kb_two_hand = key_down(KeyCode::Char('x'), 0x58);
        let kb_cycle_i = key_down(KeyCode::Char('3'), 0x33) || key_down(KeyCode::Char('c'), 0x43);
        let kb_cam_toggle = key_down(KeyCode::Char('v'), 0x56);
        let kb_mount = key_down(KeyCode::Char('b'), 0x42);
        let kb_map = key_down(KeyCode::Char('m'), 0x4D);
        let kb_lantern = key_down(KeyCode::Char('n'), 0x4E);
        let kb_menu = key_down(KeyCode::Esc, 0x1B) || key_down(KeyCode::Char('i'), 0x49);

        for k in &kb_edges {
            match k {
                KeyCode::Char(c) if c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_' => {
                    frame.typed_chars.push(*c);
                }
                KeyCode::Backspace => frame.backspace_pressed = true,
                _ => {}
            }
        }

        // Combine Gamepad + Keyboard
        frame.move_vec = if gp_move.length_squared() > 0.001 {
            gp_move
        } else {
            kb_move
        };
        frame.camera_vec = if gp_cam.length_squared() > 0.001 {
            gp_cam
        } else {
            kb_cam
        };

        let cur_light = gp_light || kb_light;
        let cur_heavy = gp_heavy || kb_heavy;
        let cur_left_atk = kb_left_atk || (gp_guard && gp_light);
        let cur_guard = gp_guard || kb_guard;
        let cur_parry = gp_parry || kb_parry;
        let cur_trick = gp_trick || kb_trick;
        let cur_cast = kb_cast || gp_cam_toggle;
        let cur_cycle_spell = kb_cycle_spell;
        let cur_jump = kb_jump;
        let cur_dodge = gp_dodge || kb_dodge;
        let cur_use = gp_use || kb_use;
        let cur_interact = gp_interact || kb_interact;
        let cur_lock = gp_lock || kb_lock;
        let cur_swap_p = gp_swap_p || kb_swap_p;
        let cur_swap_s = gp_swap_s || kb_swap_s;
        let cur_two_hand = kb_two_hand;
        let cur_cycle_i = gp_cycle_i || kb_cycle_i;
        let cur_cam_toggle = kb_cam_toggle;
        let cur_menu = gp_menu || kb_menu;

        frame.light_attack = cur_light && !self.prev.light;
        frame.heavy_attack = cur_heavy && !self.prev.heavy;
        frame.heavy_held = cur_heavy;
        frame.left_attack = cur_left_atk && !self.prev.left_attack;
        frame.left_attack_held = cur_left_atk;
        frame.guard_held = cur_guard;
        frame.parry_or_art = cur_parry && !self.prev.parry;
        frame.trick_transform = cur_trick && !self.prev.trick;
        frame.cast_spell = cur_cast && !self.prev.cast;
        frame.cast_held = cur_cast;
        frame.cycle_spell = cur_cycle_spell && !self.prev.cycle_spell;
        frame.jump_pressed = cur_jump && !self.prev.jump;
        frame.use_item = cur_use && !self.prev.use_item;
        frame.interact = cur_interact && !self.prev.interact;
        frame.lock_on = cur_lock && !self.prev.lock_on;
        frame.swap_primary = cur_swap_p && !self.prev.swap_primary;
        frame.swap_secondary = cur_swap_s && !self.prev.swap_secondary;
        frame.two_hand_toggle = cur_two_hand && !self.prev.two_hand_toggle;
        frame.cycle_item = cur_cycle_i && !self.prev.cycle_item;
        frame.toggle_camera = cur_cam_toggle && !self.prev.toggle_camera;
        frame.mount_toggle = kb_mount && !self.prev.mount_toggle;
        frame.map_toggle = kb_map && !self.prev.map_toggle;
        frame.lantern_toggle = kb_lantern && !self.prev.lantern_toggle;
        frame.menu_toggle = cur_menu && !self.prev.menu_toggle;

        // Souls-like B / Space behavior: instant press triggers Dodge Roll,
        // holding >= 0.22s (or LeftThumb / L3) triggers Sprint.
        let (dodge_pressed, dodge_sprint) = update_dodge_sprint(&mut self.prev, cur_dodge, dt);
        frame.dodge_pressed = dodge_pressed;
        frame.sprint_held = dodge_sprint;
        if let (Some(ref gilrs), Some(id)) = (&self.gilrs, self.active_gamepad) {
            if gilrs.gamepad(id).is_pressed(Button::LeftThumb) {
                frame.sprint_held = true;
            }
        }

        // Menu navigation edges
        let kb_nav_up = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::Up | KeyCode::Char('w') | KeyCode::Char('z')));
        let kb_nav_down = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::Down | KeyCode::Char('s')));
        let kb_nav_left = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::Left | KeyCode::Char('a') | KeyCode::Char('q')));
        let kb_nav_right = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::Right | KeyCode::Char('d')));
        let kb_confirm = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::Enter | KeyCode::Char('e') | KeyCode::Char(' ')));
        let kb_cancel = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::Esc | KeyCode::Backspace));

        frame.nav_up = (gp_nav_up && !self.prev.nav_up) || kb_nav_up;
        frame.nav_down = (gp_nav_down && !self.prev.nav_down) || kb_nav_down;
        frame.nav_left = (gp_nav_left && !self.prev.nav_left) || kb_nav_left;
        frame.nav_right = (gp_nav_right && !self.prev.nav_right) || kb_nav_right;
        frame.confirm = (gp_interact && !self.prev.interact) || kb_confirm;
        frame.cancel = (gp_dodge && !self.prev.dodge) || kb_cancel;
        frame.debug_menu = kb_edges
            .iter()
            .any(|k| matches!(k, KeyCode::F(1) | KeyCode::Char('`')));

        // Populate Souls-like input buffer
        if frame.light_attack {
            self.push_buffer(BufferedAction::LightAttack);
        }
        if frame.heavy_attack {
            self.push_buffer(BufferedAction::HeavyAttack);
        }
        if frame.dodge_pressed {
            self.push_buffer(BufferedAction::Dodge);
        }
        if frame.parry_or_art {
            self.push_buffer(BufferedAction::ParryOrArt);
        }
        if frame.use_item {
            self.push_buffer(BufferedAction::UseItem);
        }
        if frame.interact {
            self.push_buffer(BufferedAction::Interact);
        }

        // Update previous button state
        self.prev.light = cur_light;
        self.prev.heavy = cur_heavy;
        self.prev.left_attack = cur_left_atk;
        self.prev.parry = cur_parry;
        self.prev.trick = cur_trick;
        self.prev.cast = cur_cast;
        self.prev.cycle_spell = cur_cycle_spell;
        self.prev.jump = cur_jump;
        self.prev.dodge = cur_dodge;
        self.prev.use_item = cur_use;
        self.prev.interact = cur_interact;
        self.prev.lock_on = cur_lock;
        self.prev.swap_primary = cur_swap_p;
        self.prev.swap_secondary = cur_swap_s;
        self.prev.two_hand_toggle = cur_two_hand;
        self.prev.cycle_item = cur_cycle_i;
        self.prev.toggle_camera = cur_cam_toggle;
        self.prev.mount_toggle = kb_mount;
        self.prev.map_toggle = kb_map;
        self.prev.lantern_toggle = kb_lantern;
        self.prev.menu_toggle = cur_menu;
        self.prev.nav_up = gp_nav_up;
        self.prev.nav_down = gp_nav_down;
        self.prev.nav_left = gp_nav_left;
        self.prev.nav_right = gp_nav_right;

        frame.using_gamepad = self.using_gamepad && frame.gamepad_connected;
        frame
    }
}

#[inline]
fn update_dodge_sprint(prev: &mut PrevButtons, cur_dodge: bool, dt: f32) -> (bool, bool) {
    let mut dodge_pressed = false;
    let mut sprint_held = false;

    if cur_dodge {
        if !prev.dodge {
            dodge_pressed = true;
        }
        prev.dodge_held_time += dt;
        if prev.dodge_held_time >= 0.22 {
            sprint_held = true;
        }
    } else {
        prev.dodge_held_time = 0.0;
    }

    (dodge_pressed, sprint_held)
}

/// Applies radial deadzone and smoothly rescales magnitude from [deadzone, 1.0] to [0.0, 1.0].
pub fn apply_radial_deadzone(raw: Vec2, deadzone: f32) -> Vec2 {
    if !raw.is_finite() || !deadzone.is_finite() || deadzone >= 1.0 {
        return Vec2::ZERO;
    }
    let dz = deadzone.max(0.0);
    let len = raw.length();
    if len <= dz || len <= 1e-6 {
        return Vec2::ZERO;
    }
    let scaled = ((len - dz) / (1.0 - dz)).clamp(0.0, 1.0);
    (raw / len) * scaled
}

#[cfg(windows)]
fn win32_key_down(vk: i32) -> bool {
    unsafe { (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_deadzone_filters_drift_and_rescales() {
        assert_eq!(apply_radial_deadzone(Vec2::new(0.08, -0.05), 0.16), Vec2::ZERO);
        let edge = apply_radial_deadzone(Vec2::new(1.0, 0.0), 0.2);
        assert!((edge.x - 1.0).abs() < 1e-4);
        assert!(edge.y.abs() < 1e-4);
        let mid = apply_radial_deadzone(Vec2::new(0.6, 0.0), 0.2);
        assert!((mid.x - 0.5).abs() < 1e-4);
    }

    #[test]
    fn radial_deadzone_handles_diagonal_saturation_zero_negative_and_nan() {
        assert_eq!(apply_radial_deadzone(Vec2::new(1.0, 1.0), 1.0), Vec2::ZERO);
        assert_eq!(apply_radial_deadzone(Vec2::new(1.0, 1.0), 1.25), Vec2::ZERO);
        assert_eq!(apply_radial_deadzone(Vec2::ZERO, 0.0), Vec2::ZERO);
        assert_eq!(apply_radial_deadzone(Vec2::ZERO, -0.1), Vec2::ZERO);
        assert_eq!(apply_radial_deadzone(Vec2::new(f32::NAN, 0.0), 0.16), Vec2::ZERO);
        assert_eq!(apply_radial_deadzone(Vec2::new(0.5, 0.0), f32::NAN), Vec2::ZERO);
        assert_eq!(apply_radial_deadzone(Vec2::new(f32::INFINITY, 0.0), 0.16), Vec2::ZERO);

        let neg_dz = apply_radial_deadzone(Vec2::new(0.5, 0.0), -0.1);
        assert!(neg_dz.is_finite());
        assert!((neg_dz.x - 0.5).abs() < 1e-4);
        assert!(neg_dz.y.abs() < 1e-4);
    }

    #[test]
    fn quick_dodge_tap_triggers_exactly_once_and_hold_sprints() {
        let mut prev = PrevButtons::default();
        // Press edge triggers dodge once without sprint
        let (d1, s1) = update_dodge_sprint(&mut prev, true, 0.016);
        prev.dodge = true;
        assert!(d1 && !s1);

        // Short hold (< 0.22s) does not re-trigger dodge or start sprint
        let (d2, s2) = update_dodge_sprint(&mut prev, true, 0.08);
        prev.dodge = true;
        assert!(!d2 && !s2);

        // Release (< 0.26s) must NOT trigger a second dodge
        let (d3, s3) = update_dodge_sprint(&mut prev, false, 0.016);
        prev.dodge = false;
        assert!(!d3 && !s3);

        // Long hold (>= 0.22s) triggers dodge once on press, then sprint while held
        let (d4, s4) = update_dodge_sprint(&mut prev, true, 0.016);
        prev.dodge = true;
        assert!(d4 && !s4);

        let (d5, s5) = update_dodge_sprint(&mut prev, true, 0.22);
        prev.dodge = true;
        assert!(!d5 && s5);

        let (d6, s6) = update_dodge_sprint(&mut prev, false, 0.016);
        assert!(!d6 && !s6);
    }
}
