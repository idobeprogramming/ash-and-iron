use crossterm::{
    cursor,
    event::{DisableFocusChange, EnableFocusChange},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::panic;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self::new(0, 0, 0);
    pub const ABYSS: Self = Self::new(6, 6, 10);
    pub const WHITE: Self = Self::new(235, 235, 240);
    pub const ASH: Self = Self::new(150, 154, 165);
    pub const STONE: Self = Self::new(92, 96, 108);
    pub const DARK_STONE: Self = Self::new(54, 58, 68);
    pub const IRON: Self = Self::new(135, 146, 162);
    pub const RUST: Self = Self::new(138, 72, 48);
    pub const BLOOD: Self = Self::new(196, 28, 32);
    pub const DARK_BLOOD: Self = Self::new(112, 16, 20);
    pub const EMBER: Self = Self::new(255, 118, 34);
    pub const GOLD: Self = Self::new(238, 196, 98);
    pub const PALE_FLAME: Self = Self::new(124, 224, 232);
    pub const UMBRAL: Self = Self::new(152, 88, 220);
    pub const STAMINA_GREEN: Self = Self::new(72, 178, 96);
    pub const FLASH_WHITE: Self = Self::new(255, 250, 224);

    #[inline]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    #[inline]
    pub fn scale(self, factor: f32) -> Self {
        let f = factor.max(0.0);
        Self {
            r: ((self.r as f32) * f).clamp(0.0, 255.0) as u8,
            g: ((self.g as f32) * f).clamp(0.0, 255.0) as u8,
            b: ((self.b as f32) * f).clamp(0.0, 255.0) as u8,
        }
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (self.r as f32 * inv + other.r as f32 * t) as u8,
            g: (self.g as f32 * inv + other.g as f32 * t) as u8,
            b: (self.b as f32 * inv + other.b as f32 * t) as u8,
        }
    }

    #[inline]
    pub fn add_clamped(self, other: Self) -> Self {
        Self {
            r: self.r.saturating_add(other.r),
            g: self.g.saturating_add(other.g),
            b: self.b.saturating_add(other.b),
        }
    }

    #[inline]
    pub fn mul_tint(self, tint: [f32; 3]) -> Self {
        Self {
            r: ((self.r as f32) * tint[0]).clamp(0.0, 255.0) as u8,
            g: ((self.g as f32) * tint[1]).clamp(0.0, 255.0) as u8,
            b: ((self.b as f32) * tint[2]).clamp(0.0, 255.0) as u8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: Rgb::ASH,
            bg: Rgb::ABYSS,
            bold: false,
        }
    }
}

/// Fast zero-allocation decimal writer for ANSI sequences.
#[inline]
fn push_u16(buf: &mut Vec<u8>, mut val: u16) {
    let mut tmp = [0u8; 5];
    let mut i = 0;
    if val == 0 {
        buf.push(b'0');
        return;
    }
    while val > 0 {
        tmp[i] = b'0' + (val % 10) as u8;
        val /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        buf.push(tmp[i]);
    }
}

#[inline]
fn push_u8(buf: &mut Vec<u8>, val: u8) {
    if val >= 100 {
        buf.push(b'0' + val / 100);
        buf.push(b'0' + (val / 10) % 10);
        buf.push(b'0' + val % 10);
    } else if val >= 10 {
        buf.push(b'0' + val / 10);
        buf.push(b'0' + val % 10);
    } else {
        buf.push(b'0' + val);
    }
}

#[inline]
fn push_move_cursor(buf: &mut Vec<u8>, x: usize, y: usize) {
    buf.extend_from_slice(b"\x1b[");
    push_u16(buf, (y + 1) as u16);
    buf.push(b';');
    push_u16(buf, (x + 1) as u16);
    buf.push(b'H');
}

#[inline]
fn push_fg(buf: &mut Vec<u8>, c: Rgb) {
    buf.extend_from_slice(b"\x1b[38;2;");
    push_u8(buf, c.r);
    buf.push(b';');
    push_u8(buf, c.g);
    buf.push(b';');
    push_u8(buf, c.b);
    buf.push(b'm');
}

#[inline]
fn push_bg(buf: &mut Vec<u8>, c: Rgb) {
    buf.extend_from_slice(b"\x1b[48;2;");
    push_u8(buf, c.r);
    buf.push(b';');
    push_u8(buf, c.g);
    buf.push(b';');
    push_u8(buf, c.b);
    buf.push(b'm');
}

/// Pure diff builder converting changed cells between `back` and `front` into a single ANSI byte buffer.
/// Returns the number of cells emitted.
pub fn build_diff_ansi(
    back: &[Cell],
    front: &[Cell],
    width: usize,
    height: usize,
    force_full: bool,
    out: &mut Vec<u8>,
) -> usize {
    out.clear();
    if width == 0 || height == 0 {
        return 0;
    }

    let mut emitted = 0usize;
    let mut cur_x = usize::MAX;
    let mut cur_y = usize::MAX;
    let mut cur_fg: Option<Rgb> = None;
    let mut cur_bg: Option<Rgb> = None;
    let mut cur_bold: Option<bool> = None;
    let mut char_utf8 = [0u8; 4];

    for y in 0..height {
        let row_offset = y * width;
        for x in 0..width {
            let idx = row_offset + x;
            let cell = back[idx];
            if !force_full && cell == front[idx] {
                continue;
            }

            if emitted == 0 {
                // Begin synchronized update (prevents tearing on modern terminals)
                out.extend_from_slice(b"\x1b[?2026h");
            }

            if cur_y != y || cur_x != x {
                push_move_cursor(out, x, y);
            }

            if cur_bold != Some(cell.bold) {
                if cell.bold {
                    out.extend_from_slice(b"\x1b[1m");
                } else {
                    out.extend_from_slice(b"\x1b[22m");
                }
                cur_bold = Some(cell.bold);
            }

            if cur_fg != Some(cell.fg) {
                push_fg(out, cell.fg);
                cur_fg = Some(cell.fg);
            }

            if cur_bg != Some(cell.bg) {
                push_bg(out, cell.bg);
                cur_bg = Some(cell.bg);
            }

            let encoded = cell.ch.encode_utf8(&mut char_utf8);
            out.extend_from_slice(encoded.as_bytes());
            cur_x = x + 1;
            cur_y = y;
            emitted += 1;
        }
    }

    if emitted > 0 {
        // End synchronized update
        out.extend_from_slice(b"\x1b[?2026l");
    }

    emitted
}

pub struct TerminalGuard {
    active: bool,
}

impl TerminalGuard {
    pub fn enter() -> io::Result<Self> {
        install_panic_hook();
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            cursor::Hide,
            EnableFocusChange
        )?;
        Ok(Self { active: true })
    }

    pub fn restore_now() {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(b"\x1b[?2026l\x1b[0m");
        let _ = stdout.flush();
        let _ = execute!(
            stdout,
            DisableFocusChange,
            cursor::Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.active {
            Self::restore_now();
            self.active = false;
        }
    }
}

fn install_panic_hook() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        TerminalGuard::restore_now();
        default_hook(info);
    }));
}

pub struct TerminalBuffer {
    pub width: usize,
    pub height: usize,
    pub back: Vec<Cell>,
    front: Vec<Cell>,
    ansi_buf: Vec<u8>,
    force_full_redraw: bool,
}

impl TerminalBuffer {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width.max(40);
        let h = height.max(16);
        let len = w * h;
        Self {
            width: w,
            height: h,
            back: vec![Cell::default(); len],
            front: vec![Cell::default(); len],
            ansi_buf: Vec::with_capacity(len * 24),
            force_full_redraw: true,
        }
    }

    pub fn resize_if_needed(&mut self, width: usize, height: usize) -> bool {
        let w = width.max(40);
        let h = height.max(16);
        if w == self.width && h == self.height {
            return false;
        }
        self.width = w;
        self.height = h;
        let len = w * h;
        self.back = vec![Cell::default(); len];
        self.front = vec![Cell::default(); len];
        self.force_full_redraw = true;
        true
    }

    pub fn clear(&mut self, bg: Rgb) {
        let fill = Cell {
            ch: ' ',
            fg: Rgb::ASH,
            bg,
            bold: false,
        };
        self.back.fill(fill);
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, cell: Cell) {
        if x < self.width && y < self.height {
            self.back[y * self.width + x] = cell;
        }
    }

    #[inline]
    pub fn set_char(&mut self, x: usize, y: usize, ch: char, fg: Rgb, bg: Rgb, bold: bool) {
        if x < self.width && y < self.height {
            self.back[y * self.width + x] = Cell { ch, fg, bg, bold };
        }
    }

    #[inline]
    pub fn set_fg_char(&mut self, x: usize, y: usize, ch: char, fg: Rgb, bold: bool) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            let bg = self.back[idx].bg;
            self.back[idx] = Cell { ch, fg, bg, bold };
        }
    }

    pub fn draw_text(&mut self, x: usize, y: usize, text: &str, fg: Rgb, bg: Rgb, bold: bool) {
        if y >= self.height {
            return;
        }
        for (i, ch) in text.chars().enumerate() {
            let cx = x + i;
            if cx >= self.width {
                break;
            }
            self.back[y * self.width + cx] = Cell { ch, fg, bg, bold };
        }
    }

    pub fn draw_text_transparent(&mut self, x: usize, y: usize, text: &str, fg: Rgb, bold: bool) {
        if y >= self.height {
            return;
        }
        for (i, ch) in text.chars().enumerate() {
            let cx = x + i;
            if cx >= self.width {
                break;
            }
            let idx = y * self.width + cx;
            let bg = self.back[idx].bg;
            self.back[idx] = Cell { ch, fg, bg, bold };
        }
    }

    pub fn draw_centered_text(&mut self, y: usize, text: &str, fg: Rgb, bg: Rgb, bold: bool) {
        let len = text.chars().count();
        let x = self.width.saturating_sub(len) / 2;
        self.draw_text(x, y, text, fg, bg, bold);
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, bg: Rgb) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        for cy in y..y_end {
            let row = cy * self.width;
            for cx in x..x_end {
                self.back[row + cx] = Cell {
                    ch: ' ',
                    fg: Rgb::ASH,
                    bg,
                    bold: false,
                };
            }
        }
    }

    pub fn dim_rect(&mut self, x: usize, y: usize, w: usize, h: usize, factor: f32) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        for cy in y..y_end {
            let row = cy * self.width;
            for cx in x..x_end {
                let c = &mut self.back[row + cx];
                c.fg = c.fg.scale(factor);
                c.bg = c.bg.scale(factor);
            }
        }
    }

    pub fn draw_box(&mut self, x: usize, y: usize, w: usize, h: usize, border: Rgb, bg: Rgb, title: Option<&str>) {
        if w < 2 || h < 2 {
            return;
        }
        self.fill_rect(x, y, w, h, bg);
        let x2 = (x + w - 1).min(self.width.saturating_sub(1));
        let y2 = (y + h - 1).min(self.height.saturating_sub(1));

        for cx in (x + 1)..x2 {
            self.set_char(cx, y, '-', border, bg, false);
            self.set_char(cx, y2, '-', border, bg, false);
        }
        for cy in (y + 1)..y2 {
            self.set_char(x, cy, '|', border, bg, false);
            self.set_char(x2, cy, '|', border, bg, false);
        }
        self.set_char(x, y, '+', border, bg, true);
        self.set_char(x2, y, '+', border, bg, true);
        self.set_char(x, y2, '+', border, bg, true);
        self.set_char(x2, y2, '+', border, bg, true);

        if let Some(t) = title {
            let label = format!(" {} ", t);
            let tx = x + w.saturating_sub(label.chars().count()) / 2;
            self.draw_text(tx, y, &label, Rgb::GOLD, bg, true);
        }
    }

    pub fn draw_bar(
        &mut self,
        x: usize,
        y: usize,
        width: usize,
        ratio: f32,
        fill_fg: Rgb,
        empty_fg: Rgb,
        bg: Rgb,
    ) {
        if width < 3 || y >= self.height {
            return;
        }
        let inner = width - 2;
        let filled = ((ratio.clamp(0.0, 1.0) * inner as f32).round() as usize).min(inner);
        self.set_char(x, y, '[', Rgb::STONE, bg, false);
        for i in 0..inner {
            if i < filled {
                self.set_char(x + 1 + i, y, '#', fill_fg, bg, true);
            } else {
                self.set_char(x + 1 + i, y, '-', empty_fg, bg, false);
            }
        }
        self.set_char(x + 1 + inner, y, ']', Rgb::STONE, bg, false);
    }

    pub fn present(&mut self) -> io::Result<usize> {
        let emitted = build_diff_ansi(
            &self.back,
            &self.front,
            self.width,
            self.height,
            self.force_full_redraw,
            &mut self.ansi_buf,
        );
        if emitted > 0 {
            let mut stdout = io::stdout().lock();
            stdout.write_all(&self.ansi_buf)?;
            stdout.flush()?;
            self.front.copy_from_slice(&self.back);
            self.force_full_redraw = false;
        }
        Ok(emitted)
    }

    pub fn force_redraw(&mut self) {
        self.force_full_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_frames_emit_zero_ansi_bytes() {
        let w = 20;
        let h = 10;
        let front = vec![Cell::default(); w * h];
        let back = front.clone();
        let mut out = Vec::new();
        let count = build_diff_ansi(&back, &front, w, h, false, &mut out);
        assert_eq!(count, 0);
        assert!(out.is_empty());
    }

    #[test]
    fn single_cell_change_emits_only_one_cell() {
        let w = 20;
        let h = 10;
        let front = vec![Cell::default(); w * h];
        let mut back = front.clone();
        back[3 * w + 5] = Cell {
            ch: '#',
            fg: Rgb::BLOOD,
            bg: Rgb::BLACK,
            bold: true,
        };
        let mut out = Vec::new();
        let count = build_diff_ansi(&back, &front, w, h, false, &mut out);
        assert_eq!(count, 1);
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("\x1b[?2026h"));
        assert!(s.ends_with("\x1b[?2026l"));
        assert!(s.contains("\x1b[4;6H"));
        assert!(s.contains('#'));
    }
}
