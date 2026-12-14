use crate::engine::particles3d::ParticleSystem3D;
use crate::engine::raytracer::{AsciiStyle, RtConfig, RtMode, RtQuality, RtScene, RtStats};
use crate::engine::terminal::{Cell, Rgb, TerminalBuffer};
use glam::{Mat3, Mat4, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

pub const MAT_SKY: u8 = 0;
pub const MAT_STONE: u8 = 1;
pub const MAT_METAL: u8 = 2;
pub const MAT_FLESH: u8 = 3;
pub const MAT_BLOOD: u8 = 4;
pub const MAT_EMISSIVE: u8 = 5;
pub const MAT_FOG_GATE: u8 = 6;
pub const MAT_WEAPON_TRAIL: u8 = 7;
pub const MAT_WET_STONE: u8 = 8;
pub const MAT_ICE: u8 = 9;
pub const MAT_WATER: u8 = 10;
pub const MAT_SNOW: u8 = 11;
pub const MAT_POLISHED_METAL: u8 = 12;
pub const MAT_VOID: u8 = 13;
pub const MAT_WOOD: u8 = 14;
pub const MAT_FOLIAGE: u8 = 15;
pub const MAT_GRASS: u8 = 16;
pub const MAT_LAVA: u8 = 17;
pub const MAT_GLASS: u8 = 18;
pub const MAT_CLOTH: u8 = 19;
pub const MAT_DIRT_PATH: u8 = 20;
pub const MAT_CRACKED_STONE: u8 = 21;
pub const MAT_MOSSY_STONE: u8 = 22;
pub const MAT_CARVED_MARBLE: u8 = 23;
pub const MAT_VOLCANIC_BASALT: u8 = 24;
pub const MAT_RUSTED_IRON: u8 = 25;
pub const MAT_SCORCHED_STONE: u8 = 26;
pub const MAT_COBBLE_ROAD: u8 = 27;

pub const MAX_WATER_RIPPLES: usize = 16;

const NEAR_Z: f32 = 0.18;
const FAR_Z: f32 = 450.0;
const CHAR_ASPECT: f32 = 0.52;

/// Expanding circular water wave emitted when actors walk, jump, roll, or slam in water.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WaterRipple {
    pub pos_x: f32,
    pub pos_z: f32,
    pub start_time: f32,
    pub amp: f32,
}

const _: () = assert!(std::mem::size_of::<WaterRipple>() == 16);

/// Evaluates ambient breeze ripples plus up to 16 active walking wave rings on a water surface,
/// returning `(perturbed_unit_normal, wave_crest_intensity)`.
#[inline]
pub fn eval_water_wave(
    wp: Vec3,
    time: f32,
    ripples: &[WaterRipple],
    ripple_count: usize,
) -> (Vec3, f32) {
    let mut dx = (wp.x * 1.45 + time * 1.7).cos() * 0.022
        + ((wp.x * 0.7 - wp.z * 1.1) * 1.9 - time * 2.3).cos() * 0.016;
    let mut dz = (wp.z * 1.35 - time * 1.5).sin() * 0.022
        + ((wp.x * 1.1 + wp.z * 0.8) * 1.7 + time * 2.0).sin() * 0.016;
    let mut crest = 0.0f32;

    let n = ripple_count.min(ripples.len());
    for rip in &ripples[..n] {
        let age = time - rip.start_time;
        if rip.amp <= 0.001 || age < 0.0 || age > 3.8 {
            continue;
        }
        let rx = wp.x - rip.pos_x;
        let rz = wp.z - rip.pos_z;
        let d2 = rx * rx + rz * rz;
        if d2 > 225.0 {
            continue;
        }
        let d = d2.sqrt();
        let wave_r = age * 3.8;
        let dr = d - wave_r;
        let band = (-(dr * dr) / 1.35).exp() * (-age * 0.78).exp() * (-d * 0.11).exp();
        if band < 0.004 {
            continue;
        }
        let phase = dr * 7.2;
        let slope = rip.amp * band * phase.cos() * 0.38;
        let inv_d = 1.0 / d.max(0.06);
        dx += rx * inv_d * slope;
        dz += rz * inv_d * slope;
        let c = rip.amp * band * (phase.sin() * 0.5 + 0.5);
        if c > crest {
            crest = c;
        }
    }

    let nrm = Vec3::new(-dx, 1.0, -dz).normalize_or_zero();
    (if nrm.length_squared() > 0.5 { nrm } else { Vec3::Y }, crest.clamp(0.0, 1.5))
}

/// Pure ASCII luminance ramp from deep shadow to blinding light (Style 0: Classic Detailed).
const ASCII_RAMP: &[u8] = b" .'`^\",:;Il!i~+_-?][}{1)(|/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$";
/// Style 1: Ink Crosshatch / Dark Fantasy Woodcut (14 steps).
const INK_RAMP: &[u8] = b" .,:;-=+*x#%@#";
/// Style 2: Chunky Retro / Bayer-Dithered Geometric Density (10 steps).
const RETRO_RAMP: &[u8] = b" .:-=+*#%@";
/// Style 3: Phosphor Noir CRT Terminal (12 steps).
const NOIR_RAMP: &[u8] = b" .,:;+=xX$&@";
/// Style 4: Matrix Green Code Terminal (12 steps).
const MATRIX_RAMP: &[u8] = b" .,:;01|+*%@";

const CPU_BAYER4: [f32; 16] = [
    0.0, 8.0, 2.0, 10.0,
    12.0, 4.0, 14.0, 6.0,
    3.0, 11.0, 1.0, 9.0,
    15.0, 7.0, 13.0, 5.0,
];

/// Applies the chosen `AsciiStyle` color grading, glyph ramp, background fill, and bolding
/// consistently across CPU raster and CPU ray-traced paths (matching `RT_COMPUTE_WGSL`).
#[inline]
#[allow(clippy::too_many_arguments)]
fn apply_ascii_style_cell(
    style: AsciiStyle,
    x: usize,
    y: usize,
    mut r: f32,
    mut g: f32,
    mut b: f32,
    mat: u8,
    emissive: f32,
    water_crest: f32,
    wp: Vec3,
    edge_char: Option<char>,
    env: &RenderEnv,
) -> Cell {
    let raw_lum0 = ((0.299 * r + 0.587 * g + 0.114 * b) / 255.0).clamp(0.0, 1.0);
    let bayer = CPU_BAYER4[(y & 3) * 4 + (x & 3)] / 16.0 - 0.5;
    match style {
        AsciiStyle::Classic => {}
        AsciiStyle::InkCrosshatch => {
            let lum0 = raw_lum0 * 255.0;
            let dr = r + (lum0 * 1.04 - r) * 0.38;
            let dg = g + (lum0 * 0.99 - g) * 0.38;
            let db = b + (lum0 * 0.92 - b) * 0.38;
            r = ((dr - 18.0) * 1.24).clamp(0.0, 255.0);
            g = ((dg - 18.0) * 1.24).clamp(0.0, 255.0);
            b = ((db - 18.0) * 1.24).clamp(0.0, 255.0);
        }
        AsciiStyle::ChunkyRetro => {
            let lum0 = raw_lum0 * 255.0;
            r = ((lum0 + (r - lum0) * 1.28) * 1.08).clamp(0.0, 255.0);
            g = ((lum0 + (g - lum0) * 1.28) * 1.08).clamp(0.0, 255.0);
            b = ((lum0 + (b - lum0) * 1.28) * 1.08).clamp(0.0, 255.0);
        }
        AsciiStyle::PhosphorNoir => {
            let boosted = raw_lum0.powf(0.85) * 255.0;
            let mut pr = boosted * 1.06;
            let mut pg = boosted * 0.72;
            let mut pb = boosted * 0.24;
            let warmth = (r - b) / 255.0;
            let coolness = (b - r) / 255.0;
            if emissive > 0.35 && warmth > 0.22 {
                pr += (255.0 - pr) * 0.72;
                pg += (95.0 - pg) * 0.72;
                pb += (32.0 - pb) * 0.72;
            } else if (emissive > 0.35 || mat == MAT_ICE) && coolness > 0.18 {
                pr += (110.0 - pr) * 0.65;
                pg += (235.0 - pg) * 0.65;
                pb += (255.0 - pb) * 0.65;
            }
            let scan = if (y & 1) == 1 { 0.84 } else { 1.0 };
            r = (pr * scan).clamp(0.0, 255.0);
            g = (pg * scan).clamp(0.0, 255.0);
            b = (pb * scan).clamp(0.0, 255.0);
        }
        AsciiStyle::MatrixGreen => {
            let boosted = raw_lum0.powf(0.80) * 255.0;
            let shimmer = 0.88 + 0.12 * (x as f32 * 0.7 + y as f32 * 0.25 + env.time * 4.0).sin();
            let scan = if (y & 1) == 1 { 0.85 } else { 1.0 };
            let mut mr = boosted * 0.18 * shimmer * scan;
            let mut mg = boosted * 1.08 * shimmer * scan;
            let mut mb = boosted * 0.32 * shimmer * scan;
            if emissive > 0.55 {
                mr += (215.0 - mr) * 0.55;
                mg += (255.0 - mg) * 0.55;
                mb += (225.0 - mb) * 0.55;
            }
            r = mr.clamp(0.0, 255.0);
            g = mg.clamp(0.0, 255.0);
            b = mb.clamp(0.0, 255.0);
        }
        AsciiStyle::ParchmentScroll => {
            let inv = 1.0 - raw_lum0.powf(0.88);
            let warmth = (r - b) / 255.0;
            if emissive > 0.30 && warmth > 0.20 {
                r = 188.0; g = 38.0; b = 24.0;
            } else if emissive > 0.30 {
                r = 165.0; g = 122.0; b = 22.0;
            } else {
                r = (46.0 + (1.0 - inv) * 72.0).clamp(0.0, 255.0);
                g = (32.0 + (1.0 - inv) * 58.0).clamp(0.0, 255.0);
                b = (20.0 + (1.0 - inv) * 42.0).clamp(0.0, 255.0);
            }
        }
        AsciiStyle::BloodMoon => {
            let c_lum = ((raw_lum0 - 0.08) * 1.32).clamp(0.0, 1.0) * 255.0;
            let redness = (r - g.max(b)) / 255.0;
            let mut gr = c_lum * 0.96;
            let mut gg = c_lum * 0.92;
            let mut gb = c_lum * 0.98;
            if emissive > 0.28 || redness > 0.16 {
                gr += (245.0 - gr) * 0.82;
                gg += (24.0 - gg) * 0.82;
                gb += (36.0 - gb) * 0.82;
            }
            r = gr.clamp(0.0, 255.0);
            g = gg.clamp(0.0, 255.0);
            b = gb.clamp(0.0, 255.0);
        }
        AsciiStyle::BlueprintDraft => {
            let bp = raw_lum0.powf(0.78);
            if edge_char.is_some() {
                r = 245.0; g = 252.0; b = 255.0;
            } else {
                r = (38.0 + (225.0 - 38.0) * bp).clamp(0.0, 255.0);
                g = (108.0 + (246.0 - 108.0) * bp).clamp(0.0, 255.0);
                b = (195.0 + (255.0 - 195.0) * bp).clamp(0.0, 255.0);
            }
        }
        AsciiStyle::ThermalVision => {
            let heat = (raw_lum0 * 0.82 + emissive * 0.55 + if mat == MAT_FLESH { 0.25 } else { 0.0 }).clamp(0.0, 1.0);
            let (tr, tg, tb) = if heat < 0.25 {
                let t = heat * 4.0;
                (14.0 + 18.0 * t, 8.0 + 44.0 * t, 58.0 + 137.0 * t)
            } else if heat < 0.55 {
                let t = (heat - 0.25) / 0.30;
                (32.0 + 183.0 * t, 52.0 - 20.0 * t, 195.0 - 40.0 * t)
            } else if heat < 0.82 {
                let t = (heat - 0.55) / 0.27;
                (215.0 + 40.0 * t, 32.0 + 113.0 * t, 155.0 - 137.0 * t)
            } else {
                let t = (heat - 0.82) / 0.18;
                (255.0, 145.0 + 107.0 * t, 18.0 + 192.0 * t)
            };
            r = tr.clamp(0.0, 255.0);
            g = tg.clamp(0.0, 255.0);
            b = tb.clamp(0.0, 255.0);
        }
        AsciiStyle::CyberNeon => {
            let warmth = ((r - b) / 255.0 + 0.5).clamp(0.0, 1.0);
            let t = (warmth * 1.15 + emissive * 0.45).clamp(0.0, 1.0);
            let boost = (raw_lum0.powf(0.76) * 1.18).clamp(0.08, 1.0);
            r = ((40.0 + (255.0 - 40.0) * t) * boost).clamp(0.0, 255.0);
            g = ((235.0 + (48.0 - 235.0) * t) * boost).clamp(0.0, 255.0);
            b = ((255.0 + (195.0 - 255.0) * t) * boost).clamp(0.0, 255.0);
        }
        AsciiStyle::GameBoyPocket => {
            let d = (raw_lum0 + bayer * 0.18).clamp(0.0, 1.0);
            let (gr, gg, gb) = if d < 0.25 {
                (15.0, 56.0, 15.0)
            } else if d < 0.50 {
                (48.0, 98.0, 48.0)
            } else if d < 0.75 {
                (139.0, 172.0, 15.0)
            } else {
                (155.0, 188.0, 15.0)
            };
            r = gr; g = gg; b = gb;
        }
        AsciiStyle::ChalkCharcoal => {
            let ck = (raw_lum0.powf(0.86) * 238.0 + 18.0).clamp(0.0, 255.0);
            let mut cr = ck * 0.96;
            let mut cg = ck * 0.97;
            let mut cb = ck;
            if emissive > 0.30 {
                cr += (242.0 - cr) * 0.60;
                cg += (192.0 - cg) * 0.60;
                cb += (118.0 - cb) * 0.60;
            }
            r = cr.clamp(0.0, 255.0);
            g = cg.clamp(0.0, 255.0);
            b = cb.clamp(0.0, 255.0);
        }
        AsciiStyle::StainedGlass => {
            let lum0 = raw_lum0 * 255.0;
            if edge_char.is_some() {
                r = 22.0; g = 20.0; b = 28.0;
            } else {
                r = ((lum0 + (r - lum0) * 1.65) * 1.15).clamp(0.0, 255.0);
                g = ((lum0 + (g - lum0) * 1.65) * 1.15).clamp(0.0, 255.0);
                b = ((lum0 + (b - lum0) * 1.65) * 1.15).clamp(0.0, 255.0);
            }
        }
        AsciiStyle::MicroHalftone => {
            let lum0 = raw_lum0 * 255.0;
            let sr = lum0 + (r - lum0) * 1.18;
            let sg = lum0 + (g - lum0) * 1.18;
            let sb = lum0 + (b - lum0) * 1.18;
            r = ((sr - 8.0) * 1.14).clamp(0.0, 255.0);
            g = ((sg - 8.0) * 1.14).clamp(0.0, 255.0);
            b = ((sb - 8.0) * 1.14).clamp(0.0, 255.0);
        }
    }

    let lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    let ch = if mat == MAT_FOG_GATE {
        let wave = ((wp.x * 2.3 + wp.y * 1.7 + env.time * 3.8).sin() * 0.5 + 0.5) as f32;
        if wave > 0.65 {
            '%'
        } else if wave > 0.35 {
            ':'
        } else {
            '~'
        }
    } else if mat == MAT_WEAPON_TRAIL {
        '/'
    } else if mat == MAT_WATER && water_crest > 0.22 {
        if water_crest > 0.62 { '=' } else { '~' }
    } else if mat == MAT_VOID {
        if lum > 0.35 {
            '@'
        } else if lum > 0.16 {
            '~'
        } else {
            ' '
        }
    } else if let Some(ec) = edge_char {
        if lum > 0.08
            || matches!(
                style,
                AsciiStyle::InkCrosshatch
                    | AsciiStyle::ParchmentScroll
                    | AsciiStyle::BlueprintDraft
                    | AsciiStyle::StainedGlass
            )
        {
            ec
        } else {
            '.'
        }
    } else {
        match style {
            AsciiStyle::Classic => {
                let ramp_max = (ASCII_RAMP.len() - 1) as f32;
                let idx_c = (lum.max(0.0).powf(0.82) * ramp_max).clamp(0.0, ramp_max) as usize;
                ASCII_RAMP[idx_c] as char
            }
            AsciiStyle::InkCrosshatch | AsciiStyle::BloodMoon | AsciiStyle::ChalkCharcoal => {
                let ramp_max = (INK_RAMP.len() - 1) as f32;
                let idx_c = (lum.max(0.0).powf(0.92) * ramp_max).clamp(0.0, ramp_max) as usize;
                INK_RAMP[idx_c] as char
            }
            AsciiStyle::ChunkyRetro | AsciiStyle::GameBoyPocket | AsciiStyle::StainedGlass => {
                let dither_lum = (lum.max(0.0).powf(0.80) + bayer * 0.11).clamp(0.0, 1.0);
                let ramp_max = (RETRO_RAMP.len() - 1) as f32;
                let idx_c = (dither_lum * ramp_max).clamp(0.0, ramp_max) as usize;
                RETRO_RAMP[idx_c] as char
            }
            AsciiStyle::PhosphorNoir | AsciiStyle::ThermalVision | AsciiStyle::CyberNeon => {
                let ramp_max = (NOIR_RAMP.len() - 1) as f32;
                let idx_c = (lum.max(0.0).powf(0.84) * ramp_max).clamp(0.0, ramp_max) as usize;
                NOIR_RAMP[idx_c] as char
            }
            AsciiStyle::MatrixGreen => {
                let ramp_max = (MATRIX_RAMP.len() - 1) as f32;
                let idx_c = (lum.max(0.0).powf(0.84) * ramp_max).clamp(0.0, ramp_max) as usize;
                MATRIX_RAMP[idx_c] as char
            }
            AsciiStyle::ParchmentScroll => {
                let inv_lum = (1.0 - raw_lum0).clamp(0.0, 1.0);
                let ramp_max = (INK_RAMP.len() - 1) as f32;
                let idx_c = (inv_lum.powf(0.90) * ramp_max).clamp(0.0, ramp_max) as usize;
                INK_RAMP[idx_c] as char
            }
            AsciiStyle::BlueprintDraft => {
                let ramp_max = (ASCII_RAMP.len() - 1) as f32;
                let idx_c = (lum.max(0.0).powf(0.82) * ramp_max).clamp(0.0, ramp_max) as usize;
                ASCII_RAMP[idx_c] as char
            }
            AsciiStyle::MicroHalftone => {
                let fine_lum = (lum.max(0.0).powf(0.86) + bayer * 0.045).clamp(0.0, 1.0);
                let ramp_max = (ASCII_RAMP.len() - 1) as f32;
                let idx_c = (fine_lum * ramp_max).clamp(0.0, ramp_max) as usize;
                ASCII_RAMP[idx_c] as char
            }
        }
    };

    let fg = quantize_rgb4(r, g, b);
    let bg = if mat == MAT_VOID {
        Rgb::new(2, 0, 5)
    } else {
        match style {
            AsciiStyle::Classic => quantize_rgb4(
                r * 0.13 + env.fog_color.r as f32 * 0.87,
                g * 0.13 + env.fog_color.g as f32 * 0.87,
                b * 0.13 + env.fog_color.b as f32 * 0.87,
            ),
            AsciiStyle::InkCrosshatch => quantize_rgb4(r * 0.04 + 6.0, g * 0.04 + 5.0, b * 0.04 + 7.0),
            AsciiStyle::ChunkyRetro => quantize_rgb4(
                r * 0.32 + env.fog_color.r as f32 * 0.68,
                g * 0.32 + env.fog_color.g as f32 * 0.68,
                b * 0.32 + env.fog_color.b as f32 * 0.68,
            ),
            AsciiStyle::PhosphorNoir => {
                let scan_bg = if (y & 1) == 1 { 0.72 } else { 1.0 };
                quantize_rgb4((r * 0.09 + 6.0) * scan_bg, (g * 0.09 + 4.0) * scan_bg, (b * 0.09 + 1.0) * scan_bg)
            }
            AsciiStyle::MatrixGreen => {
                let scan_bg = if (y & 1) == 1 { 0.74 } else { 1.0 };
                quantize_rgb4((r * 0.07 + 1.0) * scan_bg, (g * 0.07 + 7.0) * scan_bg, (b * 0.07 + 2.0) * scan_bg)
            }
            AsciiStyle::ParchmentScroll => {
                let shade = 18.0 * (1.0 - raw_lum0);
                quantize_rgb4(228.0 - shade, 212.0 - shade, 178.0 - shade)
            }
            AsciiStyle::BloodMoon => quantize_rgb4(r * 0.05 + 5.0, g * 0.05 + 2.0, b * 0.05 + 3.0),
            AsciiStyle::BlueprintDraft => quantize_rgb4(10.0 + r * 0.06, 28.0 + g * 0.06, 68.0 + b * 0.06),
            AsciiStyle::ThermalVision => quantize_rgb4(r * 0.24 + 6.0, g * 0.24 + 3.0, b * 0.24 + 22.0),
            AsciiStyle::CyberNeon => quantize_rgb4(r * 0.10 + 12.0, g * 0.10 + 4.0, b * 0.10 + 24.0),
            AsciiStyle::GameBoyPocket => Rgb::new(15, 56, 15),
            AsciiStyle::ChalkCharcoal => quantize_rgb4(28.0 + r * 0.06, 31.0 + g * 0.06, 36.0 + b * 0.06),
            AsciiStyle::StainedGlass => quantize_rgb4(r * 0.45 + 6.0, g * 0.45 + 6.0, b * 0.45 + 10.0),
            AsciiStyle::MicroHalftone => quantize_rgb4(
                r * 0.22 + env.fog_color.r as f32 * 0.78,
                g * 0.22 + env.fog_color.g as f32 * 0.78,
                b * 0.22 + env.fog_color.b as f32 * 0.78,
            ),
        }
    };

    Cell {
        ch,
        fg,
        bg,
        bold: emissive > 0.45
            || mat == MAT_WEAPON_TRAIL
            || (mat == MAT_WATER && water_crest > 0.45)
            || (style == AsciiStyle::InkCrosshatch && edge_char.is_some())
            || (style == AsciiStyle::ChunkyRetro && ch == '@'),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Triangle3D {
    pub v: [Vec3; 3],
    pub color: Rgb,
    pub emissive: f32,
    pub material: u8,
    pub double_sided: bool,
}

impl Triangle3D {
    #[inline]
    pub fn new(v0: Vec3, v1: Vec3, v2: Vec3, color: Rgb, material: u8) -> Self {
        Self {
            v: [v0, v1, v2],
            color,
            emissive: 0.0,
            material,
            double_sided: false,
        }
    }

    #[inline]
    pub fn emissive(v0: Vec3, v1: Vec3, v2: Vec3, color: Rgb, emissive: f32, material: u8) -> Self {
        Self {
            v: [v0, v1, v2],
            color,
            emissive,
            material,
            double_sided: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PointLight {
    pub pos: Vec3,
    pub color: Rgb,
    pub radius: f32,
    pub intensity: f32,
    /// Dynamic RT triangle mask bits ignored for shadow rays cast toward this light
    /// (for example `RT_MASK_PLAYER_BODY` on the player's own belt lantern).
    pub shadow_ignore_mask: u64,
}

impl PointLight {
    #[inline]
    pub const fn new(pos: Vec3, color: Rgb, radius: f32, intensity: f32) -> Self {
        Self {
            pos,
            color,
            radius,
            intensity,
            shadow_ignore_mask: 0,
        }
    }

    #[inline]
    pub const fn with_shadow_ignore_mask(mut self, mask: u64) -> Self {
        self.shadow_ignore_mask = mask;
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderEnv {
    pub ambient: f32,
    pub ambient_color: Rgb,
    pub fog_color: Rgb,
    pub fog_density: f32,
    /// Layered volumetric height fog (valley mist, swamp miasma, volcano heat haze).
    pub height_fog_base_y: f32,
    pub height_fog_falloff: f32,
    pub height_fog_density: f32,
    pub height_fog_color: Rgb,
    pub is_outdoor: bool,
    /// Continuous smooth outdoor sky-fill factor in `[0.0, 1.0]`.
    /// When `None`, falls back to `1.0` if `is_outdoor` else `0.0`.
    pub sky_blend: Option<f32>,
    pub flash_tint: Rgb,
    pub flash_strength: f32,
    pub time: f32,
    pub water_ripples: [WaterRipple; MAX_WATER_RIPPLES],
    pub water_ripple_count: u32,
    /// Maximum view distance in metres (`0.0` = engine default far plane). Primary rays stop
    /// here and geometry fades into the fog over the last ~28% so streamed tiles never pop.
    pub render_distance: f32,
    /// Day/night: 0 = night (moon, stars), 1 = full day (sun light and blue sky).
    pub daylight: f32,
    /// Unit direction toward the sun (or the moon at night).
    pub sun_dir: glam::Vec3,
    /// Cloud cover `[0, 1]` (rain): grey sky, no sun disc or stars, weak sunlight.
    pub overcast: f32,
    /// Lightning flash `[0, 1]` lighting up the sky.
    pub lightning: f32,
}

impl RenderEnv {
    #[inline]
    pub fn effective_outdoor(&self) -> f32 {
        match self.sky_blend {
            Some(v) => v.clamp(0.0, 1.0),
            None => if self.is_outdoor { 1.0 } else { 0.0 },
        }
    }
}

impl Default for RenderEnv {
    fn default() -> Self {
        Self {
            ambient: 0.08,
            ambient_color: Rgb::new(110, 122, 145),
            fog_color: Rgb::new(7, 8, 12),
            fog_density: 0.048,
            height_fog_base_y: 0.0,
            height_fog_falloff: 0.14,
            height_fog_density: 0.0,
            height_fog_color: Rgb::new(26, 30, 42),
            is_outdoor: true,
            sky_blend: None,
            flash_tint: Rgb::BLACK,
            flash_strength: 0.0,
            time: 0.0,
            water_ripples: [WaterRipple::default(); MAX_WATER_RIPPLES],
            water_ripple_count: 0,
            render_distance: 0.0,
            daylight: 0.0,
            sun_dir: glam::Vec3::new(-0.32, 0.34, -0.88),
            overcast: 0.0,
            lightning: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ClipVert {
    view: Vec3,
    world: Vec3,
}

#[derive(Debug, Clone, Copy, Default)]
struct PreparedLight {
    pos: Vec3,
    col: [f32; 3],
    radius: f32,
    radius_sq: f32,
    intensity: f32,
    shadow_ignore_mask: u64,
}

/// Wrapper allowing workers to write to strictly disjoint row bands of a slice.
struct SyncMutPtr<T>(*mut T);
unsafe impl<T: Send> Sync for SyncMutPtr<T> {}
unsafe impl<T: Send> Send for SyncMutPtr<T> {}

impl<T> SyncMutPtr<T> {
    #[inline]
    fn ptr(self) -> *mut T {
        self.0
    }
}
impl<T> Clone for SyncMutPtr<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for SyncMutPtr<T> {}

struct PoolState {
    generation: u64,
    shutdown: bool,
    job_fn: Option<fn(*const (), usize, usize)>,
    job_ctx: usize,
    active_workers: usize,
    total_slices: usize,
    done_count: usize,
}

struct PoolShared {
    state: Mutex<PoolState>,
    work_cv: Condvar,
    done_cv: Condvar,
}

/// Persistent reusable worker pool owned by `Renderer3D` to avoid spawning OS threads
/// every frame in Hybrid and Full ray-tracing modes.
struct RenderThreadPool {
    shared: Arc<PoolShared>,
    workers: Vec<JoinHandle<()>>,
}

impl RenderThreadPool {
    fn new(num_workers: usize) -> Self {
        let shared = Arc::new(PoolShared {
            state: Mutex::new(PoolState {
                generation: 0,
                shutdown: false,
                job_fn: None,
                job_ctx: 0,
                active_workers: 0,
                total_slices: 1,
                done_count: 0,
            }),
            work_cv: Condvar::new(),
            done_cv: Condvar::new(),
        });

        let mut workers = Vec::with_capacity(num_workers);
        for worker_idx in 0..num_workers {
            let shared_c = Arc::clone(&shared);
            let slice_id = worker_idx + 1;
            workers.push(thread::spawn(move || {
                struct WorkerDoneGuard<'a> {
                    shared: &'a PoolShared,
                }
                impl Drop for WorkerDoneGuard<'_> {
                    fn drop(&mut self) {
                        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
                        st.done_count += 1;
                        if st.done_count >= st.active_workers {
                            self.shared.done_cv.notify_one();
                        }
                    }
                }

                let mut seen_gen = 0u64;
                loop {
                    let (job_fn, job_ctx, total_slices, run_this_worker) = {
                        let mut st = shared_c.state.lock().unwrap_or_else(|e| e.into_inner());
                        while !st.shutdown && st.generation == seen_gen {
                            st = shared_c.work_cv.wait(st).unwrap_or_else(|e| e.into_inner());
                        }
                        if st.shutdown {
                            return;
                        }
                        seen_gen = st.generation;
                        let run = worker_idx < st.active_workers;
                        (st.job_fn, st.job_ctx, st.total_slices, run)
                    };

                    if run_this_worker {
                        let _guard = WorkerDoneGuard { shared: &shared_c };
                        if let Some(f) = job_fn {
                            f(job_ctx as *const (), slice_id, total_slices);
                        }
                    }
                }
            }));
        }

        Self { shared, workers }
    }

    #[inline]
    fn max_threads(&self) -> usize {
        self.workers.len() + 1
    }

    /// Executes `f(slice_id, total_slices)` across `total_slices` threads (main thread runs
    /// `slice_id = 0`, background workers run `1..total_slices`) and blocks until all finish.
    fn execute<F>(&self, desired_threads: usize, f: F)
    where
        F: Fn(usize, usize) + Sync,
    {
        let total_slices = desired_threads.clamp(1, self.max_threads());
        if total_slices <= 1 {
            f(0, 1);
            return;
        }
        let workers_to_use = total_slices - 1;

        fn trampoline<F: Fn(usize, usize) + Sync>(ctx: *const (), slice_id: usize, total: usize) {
            // SAFETY: `ctx` points to `f` on the caller's stack, and `execute` blocks
            // until every active worker has finished before returning or unwinding.
            let func = unsafe { &*(ctx as *const F) };
            func(slice_id, total);
        }

        {
            let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            st.job_fn = Some(trampoline::<F>);
            st.job_ctx = (&f as *const F) as usize;
            st.active_workers = workers_to_use;
            st.total_slices = total_slices;
            st.done_count = 0;
            st.generation = st.generation.wrapping_add(1);
            self.shared.work_cv.notify_all();
        }

        // Guarantee we always wait for background workers even if slice 0 panics.
        struct WaitGuard<'a> {
            shared: &'a PoolShared,
            workers_to_use: usize,
        }
        impl Drop for WaitGuard<'_> {
            fn drop(&mut self) {
                let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
                while st.done_count < self.workers_to_use {
                    st = self.shared.done_cv.wait(st).unwrap_or_else(|e| e.into_inner());
                }
                st.job_fn = None;
                st.job_ctx = 0;
                st.active_workers = 0;
            }
        }

        let _wait = WaitGuard {
            shared: &self.shared,
            workers_to_use,
        };
        f(0, total_slices);
    }
}

impl Drop for RenderThreadPool {
    fn drop(&mut self) {
        {
            let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            st.shutdown = true;
            self.shared.work_cv.notify_all();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

pub struct Renderer3D {
    width: usize,
    height: usize,
    z_buf: Vec<f32>,
    world_buf: Vec<Vec3>,
    normal_buf: Vec<Vec3>,
    albedo_buf: Vec<Rgb>,
    emissive_buf: Vec<f32>,
    mat_buf: Vec<u8>,
    active_lights_scratch: Vec<PreparedLight>,
    pool: Option<RenderThreadPool>,

    // Current frame camera parameters
    cam_pos: Vec3,
    cam_forward: Vec3,
    view: Mat4,
    scale_x: f32,
    scale_y: f32,
    half_w: f32,
    half_h: f32,
    pub triangles_submitted: usize,
    pub triangles_drawn: usize,
}

impl Renderer3D {
    pub fn new(width: usize, height: usize) -> Self {
        let len = width * height;
        Self {
            width,
            height,
            z_buf: vec![f32::INFINITY; len],
            world_buf: vec![Vec3::ZERO; len],
            normal_buf: vec![Vec3::Y; len],
            albedo_buf: vec![Rgb::ABYSS; len],
            emissive_buf: vec![0.0; len],
            mat_buf: vec![MAT_SKY; len],
            active_lights_scratch: Vec::with_capacity(64),
            pool: None,
            cam_pos: Vec3::ZERO,
            cam_forward: -Vec3::Z,
            view: Mat4::IDENTITY,
            scale_x: 1.0,
            scale_y: 1.0,
            half_w: width as f32 * 0.5,
            half_h: height as f32 * 0.5,
            triangles_submitted: 0,
            triangles_drawn: 0,
        }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        if self.width == width && self.height == height {
            return;
        }
        self.width = width;
        self.height = height;
        let len = width * height;
        self.z_buf.resize(len, f32::INFINITY);
        self.world_buf.resize(len, Vec3::ZERO);
        self.normal_buf.resize(len, Vec3::Y);
        self.albedo_buf.resize(len, Rgb::ABYSS);
        self.emissive_buf.resize(len, 0.0);
        self.mat_buf.resize(len, MAT_SKY);
    }

    pub fn begin_frame(&mut self, cam_pos: Vec3, cam_target: Vec3, fov_y_rad: f32) {
        self.z_buf.fill(f32::INFINITY);
        self.mat_buf.fill(MAT_SKY);
        self.emissive_buf.fill(0.0);
        self.triangles_submitted = 0;
        self.triangles_drawn = 0;

        self.cam_pos = cam_pos;
        self.cam_forward = (cam_target - cam_pos).normalize_or_zero();
        self.view = Mat4::look_at_rh(cam_pos, cam_target, Vec3::Y);

        let tan_half = (fov_y_rad * 0.5).tan().max(0.1);
        self.half_w = self.width as f32 * 0.5;
        self.half_h = self.height as f32 * 0.5;
        self.scale_y = self.half_h / tan_half;
        self.scale_x = self.scale_y / CHAR_ASPECT;
    }

    /// Conservative bounding-sphere frustum + view-distance check for fast chunk culling.
    #[inline]
    pub fn is_sphere_visible_within(&self, center: Vec3, radius: f32, max_dist: f32) -> bool {
        let diff = center - self.cam_pos;
        let lim = max_dist + radius;
        diff.length_squared() <= lim * lim && self.is_sphere_in_frustum(center, radius)
    }

    /// Quick bounding sphere frustum/distance cull before submitting large static meshes.
    #[inline]
    pub fn is_sphere_visible(&self, center: Vec3, radius: f32) -> bool {
        let to_c = center - self.cam_pos;
        let dist_sq = to_c.length_squared();
        let max_d = FAR_Z + radius;
        if dist_sq > max_d * max_d {
            return false;
        }
        let forward_proj = to_c.dot(self.cam_forward);
        if forward_proj < -(radius + 1.0) {
            return false;
        }
        true
    }

    /// Strict view-frustum test (near/far + the 4 side planes) for a bounding sphere.
    /// Unlike [`Self::is_sphere_visible`] (a forward half-space check), this rejects
    /// everything left/right/above/below the screen. Pass a padded radius when the object
    /// can still matter off-screen (shadows, reflections).
    pub fn is_sphere_in_frustum(&self, center: Vec3, radius: f32) -> bool {
        if self.scale_x <= 0.0 || self.scale_y <= 0.0 {
            return true;
        }
        let v = self.view.transform_point3(center);
        let depth = -v.z;
        if depth < -radius || depth > FAR_Z + radius {
            return false;
        }
        let tx = self.half_w / self.scale_x;
        let ty = self.half_h / self.scale_y;
        if v.x.abs() - depth * tx > radius * (1.0 + tx * tx).sqrt() {
            return false;
        }
        if v.y.abs() - depth * ty > radius * (1.0 + ty * ty).sqrt() {
            return false;
        }
        true
    }

    /// Approximate on-screen radius, in character rows, of a sphere at `center`.
    /// Used for distance LOD: anything well under one cell is invisible to a 1-ray-per-cell
    /// tracer anyway (it only flickers in and out between frames).
    pub fn projected_radius_rows(&self, center: Vec3, radius: f32) -> f32 {
        let depth = (center - self.cam_pos).dot(self.cam_forward).max(NEAR_Z);
        radius * self.scale_y / depth
    }

    /// Projects a world point into another character grid of `cols x rows` covering the same
    /// screen (e.g. the HUD grid when UI scale differs from the 3D render resolution).
    pub fn project_world_point_to_grid(&self, world: Vec3, cols: usize, rows: usize) -> Option<(usize, usize, f32)> {
        let (sx, sy, depth) = self.project_world_point(world)?;
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let gx = ((sx as f32 + 0.5) * cols as f32 / self.width as f32) as usize;
        let gy = ((sy as f32 + 0.5) * rows as f32 / self.height as f32) as usize;
        (gx < cols && gy < rows).then_some((gx, gy, depth))
    }

    /// Projects a 3D world point onto screen coordinates `(x, y, depth)` if in front of the camera.
    pub fn project_world_point(&self, world: Vec3) -> Option<(usize, usize, f32)> {
        let v = self.view.transform_point3(world);
        let depth = -v.z;
        if depth < NEAR_Z || depth > FAR_Z {
            return None;
        }
        let inv_z = 1.0 / depth;
        let sx = self.half_w + v.x * inv_z * self.scale_x;
        let sy = self.half_h - v.y * inv_z * self.scale_y;
        if sx < 0.0 || sy < 0.0 || sx >= self.width as f32 || sy >= self.height as f32 {
            return None;
        }
        Some((sx as usize, sy as usize, depth))
    }

    pub fn submit_triangles(&mut self, tris: &[Triangle3D]) {
        for tri in tris {
            self.submit_triangle(*tri);
        }
    }

    pub fn submit_triangles_transformed(
        &mut self,
        tris: &[Triangle3D],
        transform: Mat4,
        color_override: Option<Rgb>,
        emissive_boost: f32,
    ) {
        for tri in tris {
            let mut t = *tri;
            t.v[0] = transform.transform_point3(t.v[0]);
            t.v[1] = transform.transform_point3(t.v[1]);
            t.v[2] = transform.transform_point3(t.v[2]);
            if let Some(col) = color_override {
                t.color = col;
            }
            t.emissive = (t.emissive + emissive_boost).min(2.5);
            self.submit_triangle(t);
        }
    }

    #[inline]
    pub fn submit_triangle(&mut self, tri: Triangle3D) {
        self.triangles_submitted += 1;

        let e1 = tri.v[1] - tri.v[0];
        let e2 = tri.v[2] - tri.v[0];
        let mut normal = e1.cross(e2);
        let norm_len_sq = normal.length_squared();
        if !norm_len_sq.is_finite() || norm_len_sq < 1e-10 {
            return;
        }
        normal /= norm_len_sq.sqrt();

        // World-space backface culling
        let view_dir = tri.v[0] - self.cam_pos;
        let facing = view_dir.dot(normal);
        if !tri.double_sided && facing >= 0.0 {
            return;
        }
        if tri.double_sided && facing > 0.0 {
            normal = -normal;
        }

        // Transform vertices into right-handed view space (front = -Z)
        let v0 = self.view.transform_point3(tri.v[0]);
        let v1 = self.view.transform_point3(tri.v[1]);
        let v2 = self.view.transform_point3(tri.v[2]);

        let d0 = -v0.z;
        let d1 = -v1.z;
        let d2 = -v2.z;

        // Fast far/near rejection
        if d0 < NEAR_Z && d1 < NEAR_Z && d2 < NEAR_Z {
            return;
        }
        if d0 > FAR_Z && d1 > FAR_Z && d2 > FAR_Z {
            return;
        }

        let input = [
            ClipVert { view: v0, world: tri.v[0] },
            ClipVert { view: v1, world: tri.v[1] },
            ClipVert { view: v2, world: tri.v[2] },
        ];

        // If all vertices are beyond NEAR_Z, rasterize directly without clipping overhead
        if d0 >= NEAR_Z && d1 >= NEAR_Z && d2 >= NEAR_Z {
            self.rasterize_clipped(input[0], input[1], input[2], normal, tri.color, tri.emissive, tri.material);
            return;
        }

        // Sutherland-Hodgman clip against near plane (-view.z >= NEAR_Z)
        let mut poly = [input[0]; 4];
        let mut count = 0usize;

        for i in 0..3 {
            let a = input[i];
            let b = input[(i + 1) % 3];
            let da = -a.view.z - NEAR_Z;
            let db = -b.view.z - NEAR_Z;
            let a_in = da >= 0.0;
            let b_in = db >= 0.0;

            if a_in {
                poly[count] = a;
                count += 1;
            }
            if a_in != b_in {
                let t = da / (da - db);
                poly[count] = ClipVert {
                    view: a.view.lerp(b.view, t),
                    world: a.world.lerp(b.world, t),
                };
                count += 1;
            }
        }

        if count >= 3 {
            self.rasterize_clipped(poly[0], poly[1], poly[2], normal, tri.color, tri.emissive, tri.material);
        }
        if count == 4 {
            self.rasterize_clipped(poly[0], poly[2], poly[3], normal, tri.color, tri.emissive, tri.material);
        }
    }

    fn rasterize_clipped(
        &mut self,
        a: ClipVert,
        b: ClipVert,
        c: ClipVert,
        normal: Vec3,
        color: Rgb,
        emissive: f32,
        material: u8,
    ) {
        let iz0 = 1.0 / (-a.view.z).max(NEAR_Z);
        let iz1 = 1.0 / (-b.view.z).max(NEAR_Z);
        let iz2 = 1.0 / (-c.view.z).max(NEAR_Z);

        let x0 = self.half_w + a.view.x * iz0 * self.scale_x;
        let y0 = self.half_h - a.view.y * iz0 * self.scale_y;
        let x1 = self.half_w + b.view.x * iz1 * self.scale_x;
        let y1 = self.half_h - b.view.y * iz1 * self.scale_y;
        let x2 = self.half_w + c.view.x * iz2 * self.scale_x;
        let y2 = self.half_h - c.view.y * iz2 * self.scale_y;

        let min_x = x0.min(x1).min(x2).floor().max(0.0) as isize;
        let max_x = x0.max(x1).max(x2).ceil().min((self.width as f32) - 1.0) as isize;
        let min_y = y0.min(y1).min(y2).floor().max(0.0) as isize;
        let max_y = y0.max(y1).max(y2).ceil().min((self.height as f32) - 1.0) as isize;

        if min_x > max_x || min_y > max_y {
            return;
        }

        let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
        if area.abs() < 1e-4 {
            return;
        }
        let inv_area = 1.0 / area;

        // Pre-multiply world coordinates by 1/z for perspective-correct interpolation
        let w0_iz = a.world * iz0;
        let w1_iz = b.world * iz1;
        let w2_iz = c.world * iz2;

        self.triangles_drawn += 1;

        let width = self.width;
        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            let row_offset = py as usize * width;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let w0 = ((x1 - fx) * (y2 - fy) - (y1 - fy) * (x2 - fx)) * inv_area;
                let w1 = ((x2 - fx) * (y0 - fy) - (y2 - fy) * (x0 - fx)) * inv_area;
                let w2 = 1.0 - w0 - w1;

                if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                    continue;
                }

                let inv_z = w0 * iz0 + w1 * iz1 + w2 * iz2;
                if inv_z <= 0.0 {
                    continue;
                }
                let depth = 1.0 / inv_z;
                let idx = row_offset + px as usize;
                if depth < self.z_buf[idx] {
                    self.z_buf[idx] = depth;
                    self.world_buf[idx] = (w0_iz * w0 + w1_iz * w1 + w2_iz * w2) * depth;
                    self.normal_buf[idx] = normal;
                    self.albedo_buf[idx] = color;
                    self.emissive_buf[idx] = emissive;
                    self.mat_buf[idx] = material;
                }
            }
        }
    }

    #[inline]
    fn prepare_lights(lights: &[PointLight], cam_pos: Vec3, out: &mut Vec<PreparedLight>) {
        out.clear();
        for l in lights {
            if l.intensity > 0.01
                && l.radius > 0.2
                && (l.pos - cam_pos).length_squared() < (FAR_Z + l.radius).powi(2)
            {
                out.push(PreparedLight {
                    pos: l.pos,
                    col: [
                        l.color.r as f32 / 255.0,
                        l.color.g as f32 / 255.0,
                        l.color.b as f32 / 255.0,
                    ],
                    radius: l.radius,
                    radius_sq: l.radius * l.radius,
                    intensity: l.intensity,
                    shadow_ignore_mask: l.shadow_ignore_mask,
                });
            }
        }
    }

    /// Deferred lighting + abyssal depth fog + edge-aware ASCII shader pass into `TerminalBuffer`.
    pub fn shade_to_terminal(
        &self,
        term: &mut TerminalBuffer,
        lights: &[PointLight],
        particles: &ParticleSystem3D,
        env: &RenderEnv,
    ) {
        let mut stack_lights = [PreparedLight::default(); 64];
        let mut count = 0usize;
        let mut overflow: Option<Vec<PreparedLight>> = None;

        for l in lights {
            if l.intensity > 0.01
                && l.radius > 0.2
                && (l.pos - self.cam_pos).length_squared() < (FAR_Z + l.radius).powi(2)
            {
                let pl = PreparedLight {
                    pos: l.pos,
                    col: [
                        l.color.r as f32 / 255.0,
                        l.color.g as f32 / 255.0,
                        l.color.b as f32 / 255.0,
                    ],
                    radius: l.radius,
                    radius_sq: l.radius * l.radius,
                    intensity: l.intensity,
                    shadow_ignore_mask: l.shadow_ignore_mask,
                };
                if let Some(ref mut vec) = overflow {
                    vec.push(pl);
                } else if count < stack_lights.len() {
                    stack_lights[count] = pl;
                    count += 1;
                } else {
                    let mut vec = Vec::with_capacity(96);
                    vec.extend_from_slice(&stack_lights);
                    vec.push(pl);
                    overflow = Some(vec);
                }
            }
        }

        let active_slice = match overflow {
            Some(ref vec) => vec.as_slice(),
            None => &stack_lights[..count],
        };
        self.shade_to_terminal_prepared(active_slice, term, particles, env, AsciiStyle::Classic);
    }

    fn shade_to_terminal_prepared(
        &self,
        active_lights: &[PreparedLight],
        term: &mut TerminalBuffer,
        particles: &ParticleSystem3D,
        env: &RenderEnv,
        ascii_style: AsciiStyle,
    ) {
        let w = self.width.min(term.width);
        let h = self.height.min(term.height);
        if w == 0 || h == 0 {
            return;
        }

        let amb_rgb = [
            env.ambient_color.r as f32 / 255.0 * env.ambient,
            env.ambient_color.g as f32 / 255.0 * env.ambient,
            env.ambient_color.b as f32 / 255.0 * env.ambient,
        ];

        // Moon / eclipse sky direction in open outdoor areas
        let moon_dir = Vec3::new(-0.32, 0.34, -0.88).normalize();

        for y in 0..h {
            let row = y * self.width;
            let term_row = y * term.width;
            let ny_frac = y as f32 / h.max(1) as f32;

            for x in 0..w {
                let idx = row + x;
                let depth = self.z_buf[idx];

                let mut cell = if depth.is_infinite() {
                    self.shade_sky(x, y, w, h, ny_frac, moon_dir, env)
                } else {
                    let wp = self.world_buf[idx];
                    let raw_normal = self.normal_buf[idx];
                    let albedo = self.albedo_buf[idx];
                    let emissive = self.emissive_buf[idx];
                    let mat = self.mat_buf[idx];

                    let (normal, water_crest) = if mat == MAT_WATER {
                        eval_water_wave(
                            wp,
                            env.time,
                            &env.water_ripples,
                            env.water_ripple_count as usize,
                        )
                    } else {
                        (raw_normal, 0.0)
                    };

                    let mut lr = amb_rgb[0];
                    let mut lg = amb_rgb[1];
                    let mut lb = amb_rgb[2];

                    // Subtle cool hemisphere sky bounce scaled smoothly by outdoor blend
                    let out_f = env.effective_outdoor();
                    if out_f > 0.001 {
                        let sky_hemi = (normal.y * 0.5 + 0.5) * 0.11 * out_f;
                        lr += sky_hemi * 0.55;
                        lg += sky_hemi * 0.62;
                        lb += sky_hemi * 0.82;
                    }

                    // Dynamic point lights (lantern, torches, firebombs, flashbang blast, boss glow)
                    let view_dir = if mat == MAT_METAL
                        || mat == MAT_POLISHED_METAL
                        || mat == MAT_WATER
                        || mat == MAT_SNOW
                        || mat == MAT_VOID
                    {
                        (self.cam_pos - wp).normalize_or_zero()
                    } else {
                        Vec3::ZERO
                    };

                    for l in active_lights {
                        let diff = l.pos - wp;
                        let dist_sq = diff.length_squared();
                        if dist_sq >= l.radius_sq {
                            continue;
                        }
                        let dist = dist_sq.sqrt().max(0.05);
                        let ldir = diff / dist;
                        let falloff = 1.0 - (dist / l.radius);
                        let atten = falloff * falloff * l.intensity;

                        // Wrap Lambert keeps shadowed stonework readable in ASCII
                        let ndotl = (normal.dot(ldir) * 0.78 + 0.22).max(0.0);
                        let mut contrib = atten * ndotl;

                        // Material specular highlights
                        if ndotl > 0.1 {
                            if mat == MAT_METAL {
                                let half_v = (ldir + view_dir).normalize_or_zero();
                                let spec = normal.dot(half_v).max(0.0).powi(10) * 0.75;
                                contrib += atten * spec;
                            } else if mat == MAT_POLISHED_METAL {
                                let half_v = (ldir + view_dir).normalize_or_zero();
                                let spec = normal.dot(half_v).max(0.0).powi(28) * 1.25;
                                contrib += atten * spec;
                            } else if mat == MAT_WATER {
                                let half_v = (ldir + view_dir).normalize_or_zero();
                                let spec = normal.dot(half_v).max(0.0).powi(32) * 1.15;
                                contrib += atten * spec;
                            } else if mat == MAT_SNOW {
                                let half_v = (ldir + view_dir).normalize_or_zero();
                                let spec = normal.dot(half_v).max(0.0).powi(18) * 0.42;
                                contrib += atten * spec;
                            }
                        }

                        lr += l.col[0] * contrib;
                        lg += l.col[1] * contrib;
                        lb += l.col[2] * contrib;
                    }

                    // Add self-illumination
                    lr += emissive;
                    lg += emissive;
                    lb += emissive;

                    // Compute shaded RGB
                    let mut r = (albedo.r as f32 * lr).clamp(0.0, 255.0);
                    let mut g = (albedo.g as f32 * lg).clamp(0.0, 255.0);
                    let mut b = (albedo.b as f32 * lb).clamp(0.0, 255.0);

                    if mat == MAT_WATER && water_crest > 0.08 {
                        let foam = (water_crest * 68.0).min(110.0);
                        r = (r + foam * 0.72).min(255.0);
                        g = (g + foam * 0.88).min(255.0);
                        b = (b + foam * 1.05).min(255.0);
                    } else if mat == MAT_VOID {
                        let cos_t = normal.dot(view_dir).abs().clamp(0.0, 1.0);
                        let rim = (1.0 - cos_t).powf(2.6);
                        let swirl = ((wp.y * 5.0 + env.time * 4.2 + wp.x * 3.0).sin() * 0.5 + 0.5) * 0.35 + 0.65;
                        r = (3.0 + rim * swirl * 155.0).clamp(0.0, 255.0);
                        g = (1.0 + rim * swirl * 62.0).clamp(0.0, 255.0);
                        b = (7.0 + rim * swirl * 235.0).clamp(0.0, 255.0);
                    }

                    // Abyssal depth fog
                    let fog_t = (1.0 - (-depth * env.fog_density).exp()).clamp(0.0, 1.0);
                    let inv_fog = 1.0 - fog_t;
                    r = r * inv_fog + env.fog_color.r as f32 * fog_t;
                    g = g * inv_fog + env.fog_color.g as f32 * fog_t;
                    b = b * inv_fog + env.fog_color.b as f32 * fog_t;

                    // Screen-space edge detection (depth & normal discontinuities) for crisp 3D silhouettes
                    let mut edge_char: Option<char> = None;
                    if x + 1 < w && y + 1 < h && fog_t < 0.88 {
                        let dr = self.z_buf[idx + 1];
                        let dd = self.z_buf[idx + self.width];
                        let nr = self.normal_buf[idx + 1];
                        let nd = self.normal_buf[idx + self.width];

                        let depth_thresh = (depth * 0.14).max(0.45);
                        let right_edge = (dr - depth).abs() > depth_thresh
                            || (!dr.is_infinite() && normal.dot(nr) < 0.62);
                        let down_edge = (dd - depth).abs() > depth_thresh
                            || (!dd.is_infinite() && normal.dot(nd) < 0.62);

                        if right_edge || down_edge {
                            // Subtle rim boost so dark 3D outlines stay readable
                            let rim = (1.0 - fog_t) * 28.0;
                            r = (r + rim).min(255.0);
                            g = (g + rim).min(255.0);
                            b = (b + rim * 1.15).min(255.0);

                            edge_char = match (right_edge, down_edge) {
                                (true, true) => Some('+'),
                                (true, false) => Some('|'),
                                (false, true) => Some('_'),
                                (false, false) => None,
                            };
                        }
                    }

                    apply_ascii_style_cell(
                        ascii_style,
                        x,
                        y,
                        r,
                        g,
                        b,
                        mat,
                        emissive,
                        0.0,
                        wp,
                        edge_char,
                        env,
                    )
                };

                // Screen-wide flash tint (Flashbang detonation or Spike Tomb crimson flash)
                if env.flash_strength > 0.005 {
                    cell.fg = cell.fg.lerp(env.flash_tint, env.flash_strength);
                    cell.bg = cell.bg.lerp(env.flash_tint, env.flash_strength * 0.65);
                    if env.flash_strength > 0.55 && cell.ch == ' ' {
                        cell.ch = '.';
                    }
                }

                term.back[term_row + x] = cell;
            }
        }

        self.composite_particles(particles, env, w, h, term);
    }

    fn composite_particles(
        &self,
        particles: &ParticleSystem3D,
        env: &RenderEnv,
        w: usize,
        h: usize,
        term: &mut TerminalBuffer,
    ) {
        // Composite depth-tested 3D ground decals
        for d in &particles.decals {
            if let Some((sx, sy, depth)) = self.project_world_point(d.pos) {
                if sx < w && sy < h && depth <= self.z_buf[sy * self.width + sx] + 0.35 {
                    let fog_t = (1.0 - (-depth * env.fog_density).exp()).clamp(0.0, 1.0);
                    if fog_t < 0.85 {
                        let col = d.color.lerp(env.fog_color, fog_t);
                        term.set_fg_char(sx, sy, d.ch, col, false);
                    }
                }
            }
        }

        // Composite depth-tested 3D particles (blood, embers, sparks, flashbang flare, falling ash)
        for p in &particles.particles {
            if let Some((sx, sy, depth)) = self.project_world_point(p.pos) {
                if sx < w && sy < h && depth <= self.z_buf[sy * self.width + sx] + 0.15 {
                    let life_ratio = (p.life / p.max_life.max(0.01)).clamp(0.0, 1.0);
                    let fog_t = if p.emissive {
                        (1.0 - (-depth * env.fog_density * 0.4).exp()).clamp(0.0, 0.75)
                    } else {
                        (1.0 - (-depth * env.fog_density).exp()).clamp(0.0, 1.0)
                    };
                    let col = p.color.scale(0.45 + 0.55 * life_ratio).lerp(env.fog_color, fog_t);
                    term.set_fg_char(sx, sy, p.ch, col, p.emissive);
                }
            }
        }
    }

    /// Real-time Ray-Traced / Hybrid deferred ASCII renderer pass into `TerminalBuffer`.
    pub fn render_frame_rt(
        &mut self,
        scene: &RtScene,
        lights: &[PointLight],
        particles: &ParticleSystem3D,
        env: &RenderEnv,
        cfg: &RtConfig,
        term: &mut TerminalBuffer,
    ) -> RtStats {
        let t0 = Instant::now();
        let w = self.width.min(term.width);
        let h = self.height.min(term.height);
        if w == 0 || h == 0 || self.scale_x <= 1e-6 || self.scale_y <= 1e-6 {
            return RtStats::default();
        }

        Self::prepare_lights(lights, self.cam_pos, &mut self.active_lights_scratch);

        if cfg.mode == RtMode::Off {
            self.shade_to_terminal_prepared(
                &self.active_lights_scratch,
                term,
                particles,
                env,
                cfg.ascii_style,
            );
            return RtStats::default();
        }

        let max_threads = if cfg.threads == 0 {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .min(8)
        } else {
            cfg.threads.min(16)
        };
        let threads = if max_threads <= 1 || (w * h) < 1024 || h < 4 {
            1
        } else {
            max_threads.min(h)
        };

        // Lazily initialize and temporarily take the persistent worker pool so both
        // Phase 1 and Phase 2 reuse warm OS threads with zero per-frame thread creation.
        let pool = if threads > 1 {
            let needed_workers = threads - 1;
            let rebuild = match &self.pool {
                Some(p) => p.workers.len() < needed_workers,
                None => true,
            };
            if rebuild {
                self.pool = Some(RenderThreadPool::new(needed_workers));
            }
            self.pool.take()
        } else {
            None
        };

        let mut stats = RtStats::default();

        // Phase 1 (Full mode): cast primary camera rays into G-buffer using identical planar depth (-view.z)
        if cfg.mode == RtMode::Full {
            let inv_rot = Mat3::from_mat4(self.view).transpose();
            let cam_pos = self.cam_pos;
            let half_w = self.half_w;
            let half_h = self.half_h;
            let scale_x = self.scale_x;
            let scale_y = self.scale_y;
            let g_stride = self.width;
            let g_len = h * g_stride;

            if let Some(ref pool) = pool {
                let z_ptr = SyncMutPtr(self.z_buf.as_mut_ptr());
                let w_ptr = SyncMutPtr(self.world_buf.as_mut_ptr());
                let n_ptr = SyncMutPtr(self.normal_buf.as_mut_ptr());
                let a_ptr = SyncMutPtr(self.albedo_buf.as_mut_ptr());
                let e_ptr = SyncMutPtr(self.emissive_buf.as_mut_ptr());
                let m_ptr = SyncMutPtr(self.mat_buf.as_mut_ptr());
                let primary_acc = AtomicU64::new(0);

                pool.execute(threads, |slice_id, total_slices| {
                    let y_start = (slice_id * h) / total_slices;
                    let y_end = ((slice_id + 1) * h) / total_slices;
                    let rows = y_end.saturating_sub(y_start);
                    if rows == 0 {
                        return;
                    }
                    let off = y_start * g_stride;
                    let len = rows * g_stride;
                    // SAFETY: `[y_start, y_end)` partitions `[0, h)` into strictly disjoint bands.
                    let (zc, wc, nc, ac, ec, mc) = unsafe {
                        (
                            std::slice::from_raw_parts_mut(z_ptr.ptr().add(off), len),
                            std::slice::from_raw_parts_mut(w_ptr.ptr().add(off), len),
                            std::slice::from_raw_parts_mut(n_ptr.ptr().add(off), len),
                            std::slice::from_raw_parts_mut(a_ptr.ptr().add(off), len),
                            std::slice::from_raw_parts_mut(e_ptr.ptr().add(off), len),
                            std::slice::from_raw_parts_mut(m_ptr.ptr().add(off), len),
                        )
                    };
                    let rays = trace_primary_rows(
                        y_start, rows, w, g_stride, cam_pos, inv_rot, half_w, half_h, scale_x,
                        scale_y, scene, zc, wc, nc, ac, ec, mc,
                    );
                    primary_acc.fetch_add(rays, Ordering::Relaxed);
                });
                stats.primary_rays = primary_acc.load(Ordering::Relaxed);
            } else {
                stats.primary_rays = trace_primary_rows(
                    0,
                    h,
                    w,
                    g_stride,
                    cam_pos,
                    inv_rot,
                    half_w,
                    half_h,
                    scale_x,
                    scale_y,
                    scene,
                    &mut self.z_buf[..g_len],
                    &mut self.world_buf[..g_len],
                    &mut self.normal_buf[..g_len],
                    &mut self.albedo_buf[..g_len],
                    &mut self.emissive_buf[..g_len],
                    &mut self.mat_buf[..g_len],
                );
            }
        }

        // Phase 2 (Hybrid & Full): parallel RT shading (shadows, reflections, AO/GI, edge-aware ASCII)
        let term_stride = term.width;
        let term_len = h * term_stride;
        let renderer_ref = &*self;
        let active_lights = &self.active_lights_scratch;

        let (shadow_rays, reflection_rays, ao_rays) = if let Some(ref pool) = pool {
            let term_ptr = SyncMutPtr(term.back.as_mut_ptr());
            let sr_acc = AtomicU64::new(0);
            let rr_acc = AtomicU64::new(0);
            let ar_acc = AtomicU64::new(0);

            pool.execute(threads, |slice_id, total_slices| {
                let y_start = (slice_id * h) / total_slices;
                let y_end = ((slice_id + 1) * h) / total_slices;
                let rows = y_end.saturating_sub(y_start);
                if rows == 0 {
                    return;
                }
                let off = y_start * term_stride;
                let len = rows * term_stride;
                // SAFETY: `[y_start, y_end)` partitions `[0, h)` into strictly disjoint bands.
                let term_chunk =
                    unsafe { std::slice::from_raw_parts_mut(term_ptr.ptr().add(off), len) };
                let (s_cnt, r_cnt, a_cnt) = renderer_ref.shade_rt_rows(
                    y_start,
                    rows,
                    w,
                    h,
                    term_stride,
                    active_lights,
                    scene,
                    env,
                    cfg,
                    term_chunk,
                );
                sr_acc.fetch_add(s_cnt, Ordering::Relaxed);
                rr_acc.fetch_add(r_cnt, Ordering::Relaxed);
                ar_acc.fetch_add(a_cnt, Ordering::Relaxed);
            });

            (
                sr_acc.load(Ordering::Relaxed),
                rr_acc.load(Ordering::Relaxed),
                ar_acc.load(Ordering::Relaxed),
            )
        } else {
            renderer_ref.shade_rt_rows(
                0,
                h,
                w,
                h,
                term_stride,
                active_lights,
                scene,
                env,
                cfg,
                &mut term.back[..term_len],
            )
        };

        if pool.is_some() {
            self.pool = pool;
        }

        stats.shadow_rays = shadow_rays;
        stats.reflection_rays = reflection_rays;
        stats.ao_rays = ao_rays;

        // Phase 3: depth-tested 3D decals & particles
        self.composite_particles(particles, env, w, h, term);

        stats.rt_ms = t0.elapsed().as_secs_f32() * 1000.0;
        stats
    }

    #[allow(clippy::too_many_arguments)]
    fn shade_rt_rows(
        &self,
        y_start: usize,
        rows: usize,
        w: usize,
        h: usize,
        term_stride: usize,
        active_lights: &[PreparedLight],
        scene: &RtScene,
        env: &RenderEnv,
        cfg: &RtConfig,
        term_chunk: &mut [Cell],
    ) -> (u64, u64, u64) {
        let amb_rgb = [
            env.ambient_color.r as f32 / 255.0 * env.ambient,
            env.ambient_color.g as f32 / 255.0 * env.ambient,
            env.ambient_color.b as f32 / 255.0 * env.ambient,
        ];
        let moon_dir = Vec3::new(-0.32, 0.34, -0.88).normalize();

        let mut shadow_rays = 0u64;
        let mut reflection_rays = 0u64;
        let mut ao_rays = 0u64;

        for local_y in 0..rows {
            let y = y_start + local_y;
            let row = y * self.width;
            let term_row = local_y * term_stride;
            let ny_frac = y as f32 / h.max(1) as f32;

            for x in 0..w {
                let idx = row + x;
                let depth = self.z_buf[idx];

                let mut cell = if !depth.is_finite() {
                    self.shade_sky(x, y, w, h, ny_frac, moon_dir, env)
                } else {
                    let wp = self.world_buf[idx];
                    if !wp.is_finite() {
                        Cell {
                            ch: ' ',
                            fg: env.fog_color,
                            bg: env.fog_color,
                            bold: false,
                        }
                    } else {
                        let raw_normal = self.normal_buf[idx];
                        let base_normal = if raw_normal.is_finite() && raw_normal.length_squared() > 1e-8 {
                            raw_normal.normalize()
                        } else {
                            Vec3::Y
                        };
                        let albedo = self.albedo_buf[idx];
                        let emissive = self.emissive_buf[idx];
                        let mat = self.mat_buf[idx];

                        let (normal, water_crest) = if mat == MAT_WATER {
                            eval_water_wave(
                                wp,
                                env.time,
                                &env.water_ripples,
                                env.water_ripple_count as usize,
                            )
                        } else {
                            (base_normal, 0.0)
                        };

                        let fog_t = (1.0 - (-depth * env.fog_density).exp()).clamp(0.0, 1.0);
                        let inv_fog = 1.0 - fog_t;
                        let is_translucent_fx = mat == MAT_FOG_GATE || mat == MAT_WEAPON_TRAIL;
                        let ray_origin = wp + base_normal * 0.03;

                        let mut base_r = amb_rgb[0];
                        let mut base_g = amb_rgb[1];
                        let mut base_b = amb_rgb[2];

                        let out_f = env.effective_outdoor();
                        if out_f > 0.001 {
                            let sky_hemi = (normal.y * 0.5 + 0.5) * 0.11 * out_f;
                            base_r += sky_hemi * 0.55;
                            base_g += sky_hemi * 0.62;
                            base_b += sky_hemi * 0.82;
                        }

                        // Ordered stratified hemisphere AO + 1-bounce GI (noise-free in ASCII)
                        let mut gi_r = 0.0f32;
                        let mut gi_g = 0.0f32;
                        let mut gi_b = 0.0f32;
                        let ao_fog_cutoff = match cfg.quality {
                            RtQuality::Low => 0.72,
                            RtQuality::Medium => 0.80,
                            RtQuality::High => 0.85,
                        };
                        if !is_translucent_fx && fog_t < ao_fog_cutoff {
                            let (tangent, bitangent) = make_orthonormal_basis(normal);
                            let bayer = bayer4_norm(x, y);

                            match cfg.quality {
                                RtQuality::Low => {
                                    // Deterministic upward-biased crevice probe (zero salt-and-pepper static)
                                    let theta = bayer * TAU;
                                    let r_disk = 0.56f32;
                                    let h_up = (1.0 - r_disk * r_disk).sqrt();
                                    let hemi_dir = (tangent * (r_disk * theta.cos())
                                        + bitangent * (r_disk * theta.sin())
                                        + normal * h_up)
                                        .normalize_or_zero();
                                    ao_rays += 1;
                                    if scene.any_hit(ray_origin, hemi_dir, 1.35) {
                                        base_r *= 0.74;
                                        base_g *= 0.74;
                                        base_b *= 0.74;
                                    } else if out_f > 0.001 {
                                        gi_r += 0.028 * out_f;
                                        gi_g += 0.034 * out_f;
                                        gi_b += 0.046 * out_f;
                                    }
                                }
                                RtQuality::Medium => {
                                    // 2 opposite stratified any_hit rays: fast, balanced, speckle-free
                                    let base_theta = bayer * PI;
                                    let r_disk = 0.62f32;
                                    let h_up = (1.0 - r_disk * r_disk).sqrt();
                                    let mut occ = 0.0f32;
                                    for s in 0..2usize {
                                        let theta = base_theta + (s as f32) * PI;
                                        let hemi_dir = (tangent * (r_disk * theta.cos())
                                            + bitangent * (r_disk * theta.sin())
                                            + normal * h_up)
                                            .normalize_or_zero();
                                        ao_rays += 1;
                                        if scene.any_hit(ray_origin, hemi_dir, 1.85) {
                                            occ += 1.0;
                                        } else if out_f > 0.001 {
                                            gi_r += 0.020 * out_f;
                                            gi_g += 0.024 * out_f;
                                            gi_b += 0.034 * out_f;
                                        }
                                    }
                                    let ao_factor = 1.0 - (occ * 0.5) * 0.44;
                                    base_r *= ao_factor;
                                    base_g *= ao_factor;
                                    base_b *= ao_factor;
                                }
                                RtQuality::High => {
                                    // 3 evenly spaced stratified rays: 1 clamped GI bounce + 2 fast AO probes
                                    let base_theta = bayer * (TAU / 3.0);
                                    let r_disk = 0.64f32;
                                    let h_up = (1.0 - r_disk * r_disk).sqrt();
                                    let mut occ = 0.0f32;
                                    for s in 0..3usize {
                                        let theta = base_theta + (s as f32) * (TAU / 3.0);
                                        let hemi_dir = (tangent * (r_disk * theta.cos())
                                            + bitangent * (r_disk * theta.sin())
                                            + normal * h_up)
                                            .normalize_or_zero();
                                        ao_rays += 1;
                                        if s == 0 {
                                            if let Some(hit) = scene.closest_hit(ray_origin, hemi_dir, 4.5) {
                                                if hit.t < 2.2
                                                    && hit.material != MAT_FOG_GATE
                                                    && hit.material != MAT_WEAPON_TRAIL
                                                {
                                                    occ += 1.0;
                                                }
                                                let (br, bg, bb) = eval_gi_bounce(
                                                    hit.pos,
                                                    hit.normal,
                                                    hit.color,
                                                    hit.emissive,
                                                    hit.t,
                                                    active_lights,
                                                );
                                                gi_r += (br * 0.34).min(0.38);
                                                gi_g += (bg * 0.34).min(0.38);
                                                gi_b += (bb * 0.34).min(0.38);
                                            } else if out_f > 0.001 {
                                                gi_r += 0.022 * out_f;
                                                gi_g += 0.026 * out_f;
                                                gi_b += 0.036 * out_f;
                                            }
                                        } else if scene.any_hit(ray_origin, hemi_dir, 2.2) {
                                            occ += 1.0;
                                        } else if out_f > 0.001 {
                                            gi_r += 0.013 * out_f;
                                            gi_g += 0.016 * out_f;
                                            gi_b += 0.022 * out_f;
                                        }
                                    }
                                    let ao_factor = (1.0 - (occ / 3.0) * 0.56).clamp(0.35, 1.0);
                                    base_r *= ao_factor;
                                    base_g *= ao_factor;
                                    base_b *= ao_factor;
                                }
                            }
                        }

                        let mut lr = base_r + gi_r;
                        let mut lg = base_g + gi_g;
                        let mut lb = base_b + gi_b;

                        let needs_view = mat == MAT_METAL
                            || mat == MAT_POLISHED_METAL
                            || mat == MAT_WET_STONE
                            || mat == MAT_ICE
                            || mat == MAT_WATER
                            || mat == MAT_SNOW
                            || mat == MAT_VOID;
                        let view_dir = if needs_view {
                            (self.cam_pos - wp).normalize_or_zero()
                        } else {
                            Vec3::ZERO
                        };

                        // Top-K light selection + early contribution cutoff before BVH shadow rays
                        let max_shadow_lights: usize = match cfg.quality {
                            RtQuality::Low => 2,
                            RtQuality::Medium => 3,
                            RtQuality::High => 4,
                        };
                        // Tuple: (light_index, raw_contrib, ldir, atten, ndotl)
                        let mut top_lights: [(usize, f32, Vec3, f32, f32); 4] =
                            [(0, 0.0, Vec3::ZERO, 0.0, 0.0); 4];
                        let mut top_count = 0usize;

                        for (li, l) in active_lights.iter().enumerate() {
                            let diff = l.pos - wp;
                            let dist_sq = diff.length_squared();
                            if dist_sq >= l.radius_sq {
                                continue;
                            }
                            let dist = dist_sq.sqrt().max(0.05);
                            let ldir = diff / dist;
                            let falloff = 1.0 - (dist / l.radius);
                            let atten = falloff * falloff * l.intensity;

                            let ndotl = (normal.dot(ldir) * 0.78 + 0.22).max(0.0);
                            let raw_contrib = atten * ndotl;
                            if raw_contrib < 0.045 {
                                continue;
                            }

                            let candidate = (li, raw_contrib, ldir, atten, ndotl);
                            if top_count < max_shadow_lights {
                                let mut pos = top_count;
                                while pos > 0 && top_lights[pos - 1].1 < raw_contrib {
                                    top_lights[pos] = top_lights[pos - 1];
                                    pos -= 1;
                                }
                                top_lights[pos] = candidate;
                                top_count += 1;
                            } else if raw_contrib > top_lights[max_shadow_lights - 1].1 {
                                let bumped = top_lights[max_shadow_lights - 1];
                                if bumped.1 >= 0.08 {
                                    let bl = &active_lights[bumped.0];
                                    let fill = bumped.1 * 0.22;
                                    lr += bl.col[0] * fill;
                                    lg += bl.col[1] * fill;
                                    lb += bl.col[2] * fill;
                                }
                                let mut pos = max_shadow_lights - 1;
                                while pos > 0 && top_lights[pos - 1].1 < raw_contrib {
                                    top_lights[pos] = top_lights[pos - 1];
                                    pos -= 1;
                                }
                                top_lights[pos] = candidate;
                            } else if raw_contrib >= 0.08 {
                                let fill = raw_contrib * 0.22;
                                lr += l.col[0] * fill;
                                lg += l.col[1] * fill;
                                lb += l.col[2] * fill;
                            }
                        }

                        // Cast masked RT shadow rays for the top-K strongest lights per cell
                        for slot in 0..top_count {
                            let (li, raw_contrib, ldir, atten, ndotl) = top_lights[slot];
                            let l = &active_lights[li];

                            let vis = if is_translucent_fx {
                                1.0
                            } else {
                                let s_diff = l.pos - ray_origin;
                                let s_dist = s_diff.length();
                                if s_dist <= 0.06 {
                                    1.0
                                } else {
                                    let samples: usize = if cfg.quality == RtQuality::High
                                        && slot == 0
                                        && raw_contrib >= 0.14
                                    {
                                        2
                                    } else {
                                        1
                                    };
                                    let s_dir = s_diff / s_dist;
                                    shadow_rays += samples as u64;

                                    if samples == 1 {
                                        let max_st = (s_dist - 0.05).max(0.01);
                                        if scene.any_hit_masked(
                                            ray_origin,
                                            s_dir,
                                            max_st,
                                            l.shadow_ignore_mask,
                                        ) {
                                            0.0
                                        } else {
                                            1.0
                                        }
                                    } else {
                                        // Ordered opposite-pair disk taps for clean soft penumbra on High
                                        let (lt, lb_axis) = make_orthonormal_basis(s_dir);
                                        let disk_r = 0.14f32;
                                        let ang = bayer4_norm(x, y) * PI;
                                        let offset = (lt * ang.cos() + lb_axis * ang.sin()) * disk_r;
                                        let mut unoccluded = 0usize;
                                        for sign in [-1.0f32, 1.0f32] {
                                            let target = l.pos + offset * sign;
                                            let j_diff = target - ray_origin;
                                            let j_dist = j_diff.length();
                                            if j_dist <= 0.06 {
                                                unoccluded += 1;
                                            } else {
                                                let j_dir = j_diff / j_dist;
                                                let max_st = (j_dist - 0.05).max(0.01);
                                                if !scene.any_hit_masked(
                                                    ray_origin,
                                                    j_dir,
                                                    max_st,
                                                    l.shadow_ignore_mask,
                                                ) {
                                                    unoccluded += 1;
                                                }
                                            }
                                        }
                                        unoccluded as f32 * 0.5
                                    }
                                }
                            };

                            if vis <= 0.0 {
                                continue;
                            }

                            let mut contrib = raw_contrib * vis;
                            if ndotl > 0.1 {
                                if mat == MAT_METAL {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(10) * 0.75;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_POLISHED_METAL {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(28) * 1.25;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_WATER {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(32) * 1.15;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_ICE {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(24) * 0.65;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_WET_STONE {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(14) * 0.35;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_SNOW {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(18) * 0.42;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_CARVED_MARBLE {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(22) * 0.48;
                                    contrib += atten * spec * vis;
                                } else if mat == MAT_RUSTED_IRON {
                                    let half_v = (ldir + view_dir).normalize_or_zero();
                                    let spec = normal.dot(half_v).max(0.0).powi(8) * 0.32;
                                    contrib += atten * spec * vis;
                                }
                            }

                            lr += l.col[0] * contrib;
                            lg += l.col[1] * contrib;
                            lb += l.col[2] * contrib;
                        }

                        // Self-illumination
                        lr += emissive;
                        lg += emissive;
                        lb += emissive;

                        let mut r = (albedo.r as f32 * lr).clamp(0.0, 255.0);
                        let mut g = (albedo.g as f32 * lg).clamp(0.0, 255.0);
                        let mut b = (albedo.b as f32 * lb).clamp(0.0, 255.0);

                        // Clean 1-bounce Fresnel reflections for Water, Polished Metal, Metal, Ice, Wet Stone
                        let (do_refl, refl_max_t) = if mat == MAT_WATER {
                            (!is_translucent_fx && fog_t < 0.92 && depth <= 72.0, 58.0f32)
                        } else if mat == MAT_POLISHED_METAL {
                            (!is_translucent_fx && fog_t < 0.88 && depth <= 56.0, 46.0f32)
                        } else {
                            match cfg.quality {
                                RtQuality::Low => {
                                    let ok = !is_translucent_fx
                                        && fog_t < 0.78
                                        && (((mat == MAT_METAL || mat == MAT_ICE) && depth <= 26.0)
                                            || (mat == MAT_WET_STONE && depth <= 16.0));
                                    (ok, 24.0f32)
                                }
                                RtQuality::Medium => {
                                    let ok = !is_translucent_fx
                                        && fog_t < 0.84
                                        && (mat == MAT_METAL || mat == MAT_ICE || mat == MAT_WET_STONE)
                                        && depth <= 38.0;
                                    (ok, 30.0f32)
                                }
                                RtQuality::High => {
                                    let ok = !is_translucent_fx
                                        && fog_t < 0.86
                                        && (mat == MAT_METAL || mat == MAT_ICE || mat == MAT_WET_STONE)
                                        && depth <= 48.0;
                                    (ok, 38.0f32)
                                }
                            }
                        };

                        if do_refl {
                            let cos_theta = normal.dot(view_dir).clamp(0.0, 1.0);
                            let one_minus = (1.0 - cos_theta).powi(5);
                            let (strength, tint) = match mat {
                                MAT_WATER => {
                                    let f0 = 0.30;
                                    let fresnel = f0 + (1.0 - f0) * (1.0 - cos_theta).powf(3.2);
                                    (fresnel.clamp(0.30, 0.94), [0.84, 0.93, 1.04])
                                }
                                MAT_POLISHED_METAL => {
                                    let f0 = 0.80;
                                    let fresnel = f0 + (1.0 - f0) * one_minus;
                                    (
                                        fresnel.clamp(0.80, 0.96),
                                        [
                                            0.35 * (albedo.r as f32 / 255.0) + 0.65,
                                            0.35 * (albedo.g as f32 / 255.0) + 0.65,
                                            0.35 * (albedo.b as f32 / 255.0) + 0.65,
                                        ],
                                    )
                                }
                                MAT_METAL => {
                                    let f0 = 0.62;
                                    let fresnel = f0 + (1.0 - f0) * one_minus;
                                    (
                                        fresnel,
                                        [
                                            0.6 * (albedo.r as f32 / 255.0) + 0.4,
                                            0.6 * (albedo.g as f32 / 255.0) + 0.4,
                                            0.6 * (albedo.b as f32 / 255.0) + 0.4,
                                        ],
                                    )
                                }
                                MAT_ICE => {
                                    let f0 = 0.36;
                                    let fresnel = f0 + (1.0 - f0) * one_minus;
                                    (fresnel * 0.85, [0.85, 0.95, 1.05])
                                }
                                _ => {
                                    // MAT_WET_STONE: clean wet-flagstone mirror sheen (zero noisy jitter)
                                    let f0 = 0.14;
                                    let fresnel = f0 + (1.0 - f0) * one_minus;
                                    (fresnel * 0.56, [1.0, 1.0, 1.0])
                                }
                            };

                            let ideal_refl = (2.0 * normal.dot(view_dir) * normal - view_dir).normalize_or_zero();
                            let mut refl_dir = if cfg.quality == RtQuality::High && mat == MAT_WET_STONE {
                                let (rt_u, rt_v) = make_orthonormal_basis(ideal_refl);
                                let ang = bayer4_norm(x, y) * TAU;
                                (ideal_refl + (rt_u * ang.cos() + rt_v * ang.sin()) * 0.035)
                                    .normalize_or_zero()
                            } else {
                                ideal_refl
                            };
                            let ndotr = refl_dir.dot(normal);
                            if ndotr < 0.02 {
                                refl_dir = (refl_dir + normal * (0.04 - ndotr)).normalize_or_zero();
                            }

                            reflection_rays += 1;
                            let (sr, sg, sb) = if let Some(hit) = scene.closest_hit(ray_origin, refl_dir, refl_max_t) {
                                shade_reflection_hit(
                                    hit.pos,
                                    hit.normal,
                                    hit.color,
                                    hit.emissive,
                                    hit.t,
                                    amb_rgb,
                                    active_lights,
                                    env,
                                )
                            } else {
                                sample_reflection_sky(refl_dir, moon_dir, env)
                            };

                            let rr = (sr * tint[0]).clamp(0.0, 255.0);
                            let rg = (sg * tint[1]).clamp(0.0, 255.0);
                            let rb = (sb * tint[2]).clamp(0.0, 255.0);
                            let blend = strength.clamp(0.0, 0.96);
                            r = r * (1.0 - blend) + rr * blend;
                            g = g * (1.0 - blend) + rg * blend;
                            b = b * (1.0 - blend) + rb * blend;
                        }

                        if mat == MAT_WATER && water_crest > 0.08 {
                            let foam = (water_crest * 76.0).min(125.0);
                            r = (r + foam * 0.72).min(255.0);
                            g = (g + foam * 0.88).min(255.0);
                            b = (b + foam * 1.05).min(255.0);
                        } else if mat == MAT_VOID {
                            let cos_t = normal.dot(view_dir).abs().clamp(0.0, 1.0);
                            let rim = (1.0 - cos_t).powf(2.6);
                            let swirl = ((wp.y * 5.0 + env.time * 4.2 + wp.x * 3.0).sin() * 0.5 + 0.5) * 0.35 + 0.65;
                            r = (3.0 + rim * swirl * 155.0).clamp(0.0, 255.0);
                            g = (1.0 + rim * swirl * 62.0).clamp(0.0, 255.0);
                            b = (7.0 + rim * swirl * 235.0).clamp(0.0, 255.0);
                        } else if mat == MAT_LAVA {
                            let flow = ((wp.x * 0.65 + env.time * 0.75).sin()
                                * (wp.z * 0.55 - env.time * 0.6).cos()
                                * 0.5
                                + 0.5)
                                .clamp(0.0, 1.0);
                            let crust = flow * flow;
                            r = (145.0 + crust * 110.0).min(255.0);
                            g = (32.0 + crust * 140.0).min(255.0);
                            b = (8.0 + crust * 42.0).min(255.0);
                        } else if mat == MAT_WOOD {
                            let grain = ((wp.x * 5.2 + wp.y * 2.1 + wp.z * 5.2).sin() * 0.10) + 1.0;
                            r = (r * grain).min(255.0);
                            g = (g * grain).min(255.0);
                            b = (b * grain).min(255.0);
                        } else if mat == MAT_FOLIAGE {
                            let dapple = ((wp.x * 3.1 + wp.y * 4.3 + wp.z * 2.9 + env.time * 1.1).sin() * 0.14) + 1.0;
                            r = (r * dapple).min(255.0);
                            g = (g * dapple * 1.04).min(255.0);
                            b = (b * dapple).min(255.0);
                        } else if mat == MAT_GRASS {
                            let sway = ((wp.x * 1.4 + env.time * 2.1 + wp.z * 0.9).sin() * 0.12) + 1.0;
                            r = (r * sway).min(255.0);
                            g = (g * sway * 1.05).min(255.0);
                            b = (b * sway).min(255.0);
                        } else if mat == MAT_GLASS {
                            let glow = 0.85 + 0.15 * (env.time * 2.6 + wp.x * 0.8).sin();
                            r = (r * glow + 32.0).min(255.0);
                            g = (g * glow + 22.0).min(255.0);
                            b = (b * glow + 8.0).min(255.0);
                        } else if mat == MAT_CLOTH {
                            let wave = 0.94 + 0.08 * (wp.y * 2.4 + env.time * 2.2 + wp.x).sin();
                            r = (r * wave).min(255.0);
                            g = (g * wave).min(255.0);
                            b = (b * wave).min(255.0);
                        } else if mat == MAT_DIRT_PATH {
                            let speck = ((wp.x * 7.3).sin() * (wp.z * 7.1).cos() * 0.10) + 1.0;
                            r = (r * speck).min(255.0);
                            g = (g * speck).min(255.0);
                            b = (b * speck).min(255.0);
                        } else if mat == MAT_STONE {
                            let bx = (wp.x * 0.65).fract().abs();
                            let by = (wp.y * 1.15).fract().abs();
                            let bz = (wp.z * 0.65).fract().abs();
                            let seam = if bx < 0.06 || by < 0.06 || bz < 0.06 { 0.80 } else { 1.0 };
                            let grit = 0.94 + 0.08 * (wp.x * 2.7 + wp.z * 3.1).sin();
                            let mod_f = seam * grit;
                            r = (r * mod_f).min(255.0);
                            g = (g * mod_f).min(255.0);
                            b = (b * mod_f).min(255.0);
                        } else if mat == MAT_CRACKED_STONE {
                            let f1 = (wp.x * 3.4 + wp.y * 2.9 - wp.z * 3.1).sin();
                            let f2 = (wp.x * 5.7 - wp.z * 4.3).cos();
                            let crack = if f1.abs() < 0.16 && f2 > 0.0 { 0.34 } else { 0.96 };
                            r = (r * crack).min(255.0);
                            g = (g * crack).min(255.0);
                            b = (b * crack).min(255.0);
                        } else if mat == MAT_MOSSY_STONE {
                            let patch = ((wp.x * 0.55).sin() * (wp.z * 0.62).cos() * 0.5 + 0.5).clamp(0.0, 1.0);
                            let moss_w = if normal.y > 0.4 && patch > 0.55 { 0.45 } else { patch * 0.2 };
                            r = (r * (1.0 - moss_w) + 34.0 * moss_w).min(255.0);
                            g = (g * (1.0 - moss_w * 0.5) + 64.0 * moss_w).min(255.0);
                            b = (b * (1.0 - moss_w) + 28.0 * moss_w).min(255.0);
                        } else if mat == MAT_CARVED_MARBLE {
                            let vein = ((wp.x * 1.9 + wp.z * 1.5 + (wp.y * 2.2).sin()).sin().abs()).powf(6.0);
                            let m_tint = 0.94 + vein * 0.14;
                            r = (r * m_tint + vein * 12.0).min(255.0);
                            g = (g * m_tint + vein * 10.0).min(255.0);
                            b = (b * m_tint + vein * 4.0).min(255.0);
                        } else if mat == MAT_VOLCANIC_BASALT {
                            let hex = ((wp.x * 2.3).sin() * (wp.z * 2.3).sin()).abs();
                            let shade = if hex < 0.14 { 0.62 } else { 0.92 + 0.08 * (wp.y * 3.1).sin() };
                            r = (r * shade).min(255.0);
                            g = (g * shade * 0.96).min(255.0);
                            b = (b * shade * 0.98).min(255.0);
                        } else if mat == MAT_RUSTED_IRON {
                            let rust = ((wp.x * 2.1 + wp.y * 1.7).sin() * (wp.z * 2.4).cos() * 0.5 + 0.5).clamp(0.0, 1.0);
                            let rw = rust * 0.42;
                            r = (r * (1.0 - rw * 0.4) + 125.0 * rw).min(255.0);
                            g = (g * (1.0 - rw * 0.6) + 52.0 * rw).min(255.0);
                            b = (b * (1.0 - rw * 0.85) + 18.0 * rw).min(255.0);
                        } else if mat == MAT_SCORCHED_STONE {
                            let soot = 0.52 + 0.42 * ((wp.x * 1.8).sin() * (wp.z * 1.9).cos() * 0.5 + 0.5);
                            let ember_fleck = if ((wp.x * 7.1).sin() * (wp.z * 6.9).cos()) > 0.92 { 1.0 } else { 0.0 };
                            r = (r * soot + ember_fleck * 90.0).min(255.0);
                            g = (g * soot * 0.92 + ember_fleck * 28.0).min(255.0);
                            b = (b * soot * 0.88).min(255.0);
                        } else if mat == MAT_COBBLE_ROAD {
                            let u = (wp.x * 1.35 + (wp.z * 0.67).floor() * 0.5).fract().abs() - 0.5;
                            let v = (wp.z * 1.35).fract().abs() - 0.5;
                            let rad2 = u * u + v * v;
                            let mod_c = if rad2 > 0.19 { 0.68 } else { 1.05 - rad2 * 0.6 };
                            r = (r * mod_c).min(255.0);
                            g = (g * mod_c).min(255.0);
                            b = (b * mod_c).min(255.0);
                        }

                        // Layered volumetric height fog (valley mist / swamp miasma / volcano heat haze)
                        if env.height_fog_density > 0.0001 {
                            let h0 = (self.cam_pos.y - env.height_fog_base_y).max(0.0);
                            let h1 = (wp.y - env.height_fog_base_y).max(0.0);
                            let h_avg = 0.5 * (h0 + h1);
                            let hf = (1.0 - (-depth * env.height_fog_density * (-h_avg * env.height_fog_falloff).exp()).exp()).clamp(0.0, 0.82);
                            r = r * (1.0 - hf) + env.height_fog_color.r as f32 * hf;
                            g = g * (1.0 - hf) + env.height_fog_color.g as f32 * hf;
                            b = b * (1.0 - hf) + env.height_fog_color.b as f32 * hf;
                        }

                        // Abyssal depth fog
                        r = r * inv_fog + env.fog_color.r as f32 * fog_t;
                        g = g * inv_fog + env.fog_color.g as f32 * fog_t;
                        b = b * inv_fog + env.fog_color.b as f32 * fog_t;

                        // Screen-space edge detection (depth & normal discontinuities) for crisp 3D silhouettes
                        let mut edge_char: Option<char> = None;
                        if x + 1 < w && y + 1 < h && fog_t < 0.88 {
                            let dr = self.z_buf[idx + 1];
                            let dd = self.z_buf[idx + self.width];
                            let nr = self.normal_buf[idx + 1];
                            let nd = self.normal_buf[idx + self.width];

                            let depth_thresh = (depth * 0.14).max(0.45);
                            let right_edge = (dr - depth).abs() > depth_thresh
                                || (!dr.is_infinite() && normal.dot(nr) < 0.62);
                            let down_edge = (dd - depth).abs() > depth_thresh
                                || (!dd.is_infinite() && normal.dot(nd) < 0.62);

                            if right_edge || down_edge {
                                let rim = (1.0 - fog_t) * 28.0;
                                r = (r + rim).min(255.0);
                                g = (g + rim).min(255.0);
                                b = (b + rim * 1.15).min(255.0);

                                edge_char = match (right_edge, down_edge) {
                                    (true, true) => Some('+'),
                                    (true, false) => Some('|'),
                                    (false, true) => Some('_'),
                                    (false, false) => None,
                                };
                            }
                        }

                        apply_ascii_style_cell(
                            cfg.ascii_style,
                            x,
                            y,
                            r,
                            g,
                            b,
                            mat,
                            emissive,
                            water_crest,
                            wp,
                            edge_char,
                            env,
                        )
                    }
                };

                if env.flash_strength > 0.005 {
                    cell.fg = cell.fg.lerp(env.flash_tint, env.flash_strength);
                    cell.bg = cell.bg.lerp(env.flash_tint, env.flash_strength * 0.65);
                    if env.flash_strength > 0.55 && cell.ch == ' ' {
                        cell.ch = '.';
                    }
                }

                term_chunk[term_row + x] = cell;
            }
        }

        (shadow_rays, reflection_rays, ao_rays)
    }

    #[inline]
    fn shade_sky(
        &self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        _ny_frac: f32,
        moon_dir: Vec3,
        env: &RenderEnv,
    ) -> Cell {
        // Compute world ray direction so sky, horizon mist, moon, and stars stay rock-solid
        // in 3D world space and never disappear when crossing between zones.
        let rx = (x as f32 + 0.5 - self.half_w) / self.scale_x;
        let ry = (self.half_h - (y as f32 + 0.5)) / self.scale_y;
        let view_ray = Vec3::new(rx, ry, -1.0).normalize();
        let inv_rot = self.view.transpose();
        let world_ray = inv_rot.transform_vector3(view_ray).normalize_or_zero();

        let top_col = Rgb::new(8, 10, 18);
        let horizon_col = env.fog_color.lerp(Rgb::new(22, 24, 36), 0.50);
        let abyss_col = env.fog_color.scale(0.68);
        let bg = if world_ray.y >= 0.0 {
            let elev = (world_ray.y * 1.95).clamp(0.0, 1.0);
            horizon_col.lerp(top_col, elev)
        } else {
            let drop = (-world_ray.y * 2.8).clamp(0.0, 1.0);
            horizon_col.lerp(abyss_col, drop)
        };

        let moon_dot = world_ray.dot(moon_dir);
        if moon_dot > 0.9965 {
            return Cell {
                ch: 'O',
                fg: Rgb::new(210, 198, 178),
                bg,
                bold: true,
            };
        } else if moon_dot > 0.988 {
            return Cell {
                ch: ':',
                fg: Rgb::new(98, 92, 108),
                bg,
                bold: false,
            };
        }

        // World-space anchored twinkling stars in upper sky dome
        if world_ray.y > 0.06 && w > 0 && h > 0 {
            let az = ((world_ray.x.atan2(world_ray.z) + PI) * 48.0).floor() as i32 as u32;
            let el = (world_ray.y.asin() * 48.0).floor() as i32 as u32;
            let hash = (az.wrapping_mul(374761393) ^ el.wrapping_mul(668265263))
                .wrapping_mul(1274126177);
            if hash % 113 == 0 {
                let twinkle = 0.65 + 0.35 * (env.time * 2.1 + (hash & 255) as f32).sin();
                let ch = if (hash & 7) == 0 { '*' } else { '.' };
                return Cell {
                    ch,
                    fg: Rgb::new(
                        (140.0 * twinkle) as u8,
                        (150.0 * twinkle) as u8,
                        (182.0 * twinkle) as u8,
                    ),
                    bg,
                    bold: false,
                };
            }
        }

        Cell {
            ch: ' ',
            fg: bg,
            bg,
            bold: false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn trace_primary_rows(
    y_start: usize,
    rows: usize,
    w: usize,
    g_stride: usize,
    cam_pos: Vec3,
    inv_rot: Mat3,
    half_w: f32,
    half_h: f32,
    scale_x: f32,
    scale_y: f32,
    scene: &RtScene,
    z_chunk: &mut [f32],
    w_chunk: &mut [Vec3],
    n_chunk: &mut [Vec3],
    a_chunk: &mut [Rgb],
    e_chunk: &mut [f32],
    m_chunk: &mut [u8],
) -> u64 {
    let mut rays = 0u64;
    for local_y in 0..rows {
        let y = y_start + local_y;
        let fy = y as f32 + 0.5;
        let row_off = local_y * g_stride;
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let rx = (fx - half_w) / scale_x;
            let ry = (half_h - fy) / scale_y;
            let view_unnorm = Vec3::new(rx, ry, -1.0);
            let inv_len = 1.0 / view_unnorm.length();
            let ray_dir = (inv_rot * (view_unnorm * inv_len)).normalize_or_zero();

            let idx = row_off + x;
            rays += 1;

            if ray_dir.is_finite() && ray_dir.length_squared() > 1e-8 {
                let min_t = NEAR_Z / inv_len;
                let max_t = (FAR_Z - NEAR_Z) / inv_len;
                let origin = cam_pos + ray_dir * min_t;
                if let Some(hit) = scene.closest_hit(origin, ray_dir, max_t) {
                    let total_t = min_t + hit.t;
                    z_chunk[idx] = total_t * inv_len;
                    w_chunk[idx] = hit.pos;
                    n_chunk[idx] = hit.normal;
                    a_chunk[idx] = hit.color;
                    e_chunk[idx] = hit.emissive;
                    m_chunk[idx] = hit.material;
                    continue;
                }
            }

            z_chunk[idx] = f32::INFINITY;
            m_chunk[idx] = MAT_SKY;
            e_chunk[idx] = 0.0;
        }
    }
    rays
}

/// Quantizes RGB channels to step 4 so imperceptible +/-1..3 color jitter never
/// invalidates unchanged TerminalBuffer cells or fragments ANSI SGR color runs.
#[inline]
fn quantize_rgb4(r: f32, g: f32, b: f32) -> Rgb {
    Rgb::new(
        (r.clamp(0.0, 255.0) as u8) & !3,
        (g.clamp(0.0, 255.0) as u8) & !3,
        (b.clamp(0.0, 255.0) as u8) & !3,
    )
}

/// Deterministic 4x4 Bayer ordered threshold in `[0, 1)` for noise-free stratified RT sampling.
#[inline]
fn bayer4_norm(x: usize, y: usize) -> f32 {
    const BAYER4: [u8; 16] = [
        0, 8, 2, 10,
        12, 4, 14, 6,
        3, 11, 1, 9,
        15, 7, 13, 5,
    ];
    BAYER4[((y & 3) << 2) | (x & 3)] as f32 * (1.0 / 16.0)
}

#[inline]
fn make_orthonormal_basis(n: Vec3) -> (Vec3, Vec3) {
    let sign = if n.z >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (sign + n.z);
    let b = n.x * n.y * a;
    let tangent = Vec3::new(1.0 + sign * n.x * n.x * a, sign * b, -sign * n.x);
    let bitangent = Vec3::new(b, sign + n.y * n.y * a, -n.y);
    (tangent, bitangent)
}

#[inline]
fn eval_gi_bounce(
    hit_pos: Vec3,
    hit_normal: Vec3,
    hit_color: Rgb,
    hit_emissive: f32,
    hit_t: f32,
    active_lights: &[PreparedLight],
) -> (f32, f32, f32) {
    let mut lr = hit_emissive;
    let mut lg = hit_emissive;
    let mut lb = hit_emissive;

    for l in active_lights {
        if l.intensity <= 0.7 {
            continue;
        }
        let diff = l.pos - hit_pos;
        let dist_sq = diff.length_squared();
        if dist_sq >= l.radius_sq {
            continue;
        }
        let dist = dist_sq.sqrt().max(0.05);
        let ldir = diff / dist;
        let falloff = 1.0 - (dist / l.radius);
        let atten = falloff * falloff * l.intensity;
        let ndotl = (hit_normal.dot(ldir) * 0.78 + 0.22).max(0.0);
        let c = atten * ndotl;
        lr += l.col[0] * c;
        lg += l.col[1] * c;
        lb += l.col[2] * c;
    }

    let atten_dist = 1.0 / (1.0 + hit_t * 0.5);
    (
        (hit_color.r as f32 / 255.0) * lr * atten_dist,
        (hit_color.g as f32 / 255.0) * lg * atten_dist,
        (hit_color.b as f32 / 255.0) * lb * atten_dist,
    )
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn shade_reflection_hit(
    hit_pos: Vec3,
    hit_normal: Vec3,
    hit_color: Rgb,
    hit_emissive: f32,
    hit_t: f32,
    amb_rgb: [f32; 3],
    active_lights: &[PreparedLight],
    env: &RenderEnv,
) -> (f32, f32, f32) {
    let mut lr = amb_rgb[0] + hit_emissive;
    let mut lg = amb_rgb[1] + hit_emissive;
    let mut lb = amb_rgb[2] + hit_emissive;

    let out_f = env.effective_outdoor();
    if out_f > 0.001 {
        let sky_hemi = (hit_normal.y * 0.5 + 0.5) * 0.11 * out_f;
        lr += sky_hemi * 0.55;
        lg += sky_hemi * 0.62;
        lb += sky_hemi * 0.82;
    }

    for l in active_lights {
        let diff = l.pos - hit_pos;
        let dist_sq = diff.length_squared();
        if dist_sq >= l.radius_sq {
            continue;
        }
        let dist = dist_sq.sqrt().max(0.05);
        let ldir = diff / dist;
        let falloff = 1.0 - (dist / l.radius);
        let atten = falloff * falloff * l.intensity;
        let ndotl = (hit_normal.dot(ldir) * 0.78 + 0.22).max(0.0);
        let c = atten * ndotl;
        lr += l.col[0] * c;
        lg += l.col[1] * c;
        lb += l.col[2] * c;
    }

    let r = (hit_color.r as f32 * lr).clamp(0.0, 255.0);
    let g = (hit_color.g as f32 * lg).clamp(0.0, 255.0);
    let b = (hit_color.b as f32 * lb).clamp(0.0, 255.0);
    let fog_t = (1.0 - (-hit_t * env.fog_density).exp()).clamp(0.0, 1.0);
    let inv_fog = 1.0 - fog_t;
    (
        r * inv_fog + env.fog_color.r as f32 * fog_t,
        g * inv_fog + env.fog_color.g as f32 * fog_t,
        b * inv_fog + env.fog_color.b as f32 * fog_t,
    )
}

#[inline]
fn sample_reflection_sky(refl_dir: Vec3, moon_dir: Vec3, env: &RenderEnv) -> (f32, f32, f32) {
    let out_scale = 0.45 + 0.55 * env.effective_outdoor();
    let moon_dot = refl_dir.dot(moon_dir);
    if moon_dot > 0.994 {
        return (210.0 * out_scale, 198.0 * out_scale, 178.0 * out_scale);
    }
    let horizon = (1.0 - refl_dir.y.max(0.0) * 1.65).clamp(0.0, 1.0);
    let top_col = Rgb::new(8, 10, 18);
    let bot_col = env.fog_color.lerp(Rgb::new(22, 24, 36), 0.50);
    let bg = top_col.lerp(bot_col, horizon);
    if moon_dot > 0.985 {
        return (98.0 * out_scale, 92.0 * out_scale, 108.0 * out_scale);
    }
    (
        bg.r as f32 * out_scale,
        bg.g as f32 * out_scale,
        bg.b as f32 * out_scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::raytracer::RtSourceTri;

    fn make_box_floor(y: f32, half_x: f32, z_min: f32, z_max: f32, color: Rgb, mat: u8) -> [Triangle3D; 2] {
        // CCW when viewed from +Y
        let v0 = Vec3::new(-half_x, y, z_max);
        let v1 = Vec3::new(half_x, y, z_max);
        let v2 = Vec3::new(half_x, y, z_min);
        let v3 = Vec3::new(-half_x, y, z_min);
        [
            Triangle3D::new(v0, v1, v2, color, mat),
            Triangle3D::new(v0, v2, v3, color, mat),
        ]
    }

    fn make_vertical_wall_z(z: f32, x0: f32, x1: f32, y0: f32, y1: f32, color: Rgb, mat: u8, double_sided: bool) -> [Triangle3D; 2] {
        let a = Vec3::new(x0, y0, z);
        let b = Vec3::new(x1, y0, z);
        let c = Vec3::new(x1, y1, z);
        let d = Vec3::new(x0, y1, z);
        [
            Triangle3D {
                v: [a, b, c],
                color,
                emissive: 0.0,
                material: mat,
                double_sided,
            },
            Triangle3D {
                v: [a, c, d],
                color,
                emissive: 0.0,
                material: mat,
                double_sided,
            },
        ]
    }

    fn cell_luma(c: Cell) -> f32 {
        0.299 * c.fg.r as f32 + 0.587 * c.fg.g as f32 + 0.114 * c.fg.b as f32
    }

    #[test]
    fn z_buffer_keeps_closer_triangle() {
        let mut r = Renderer3D::new(40, 20);
        r.begin_frame(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, 60f32.to_radians());

        // Far red quad at z = -2
        let far = Triangle3D::new(
            Vec3::new(-3.0, -3.0, -2.0),
            Vec3::new(3.0, -3.0, -2.0),
            Vec3::new(0.0, 3.0, -2.0),
            Rgb::BLOOD,
            MAT_STONE,
        );
        // Near gold quad at z = 1
        let near = Triangle3D::new(
            Vec3::new(-1.5, -1.5, 1.0),
            Vec3::new(1.5, -1.5, 1.0),
            Vec3::new(0.0, 1.5, 1.0),
            Rgb::GOLD,
            MAT_METAL,
        );

        r.submit_triangle(far);
        r.submit_triangle(near);

        let center_idx = 10 * 40 + 20;
        assert_eq!(r.albedo_buf[center_idx], Rgb::GOLD);
        assert!((r.z_buf[center_idx] - 4.0).abs() < 0.2);
    }

    #[test]
    fn near_plane_clipping_handles_crossing_triangle_cleanly() {
        let mut r = Renderer3D::new(40, 20);
        r.begin_frame(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), 60f32.to_radians());

        // Triangle straddling behind and in front of camera
        let tri = Triangle3D::emissive(
            Vec3::new(-2.0, -1.0, 1.0),
            Vec3::new(2.0, -1.0, -3.0),
            Vec3::new(0.0, 2.0, -3.0),
            Rgb::PALE_FLAME,
            1.0,
            MAT_EMISSIVE,
        );
        r.submit_triangle(tri);
        assert!(r.triangles_drawn >= 1);
    }

    #[test]
    fn rt_wall_occludes_point_light() {
        let floor = make_box_floor(-1.0, 8.0, -10.0, 0.0, Rgb::WHITE, MAT_STONE);
        // Divider wall at x = 0 separating right light (+3) from left floor (-3)
        let wall = [
            Triangle3D {
                v: [
                    Vec3::new(0.0, -1.0, 0.0),
                    Vec3::new(0.0, -1.0, -10.0),
                    Vec3::new(0.0, 4.0, -10.0),
                ],
                color: Rgb::DARK_STONE,
                emissive: 0.0,
                material: MAT_STONE,
                double_sided: true,
            },
            Triangle3D {
                v: [
                    Vec3::new(0.0, -1.0, 0.0),
                    Vec3::new(0.0, 4.0, -10.0),
                    Vec3::new(0.0, 4.0, 0.0),
                ],
                color: Rgb::DARK_STONE,
                emissive: 0.0,
                material: MAT_STONE,
                double_sided: true,
            },
        ];

        let mut all_tris = Vec::new();
        all_tris.extend_from_slice(&floor);
        all_tris.extend_from_slice(&wall);

        let src: Vec<RtSourceTri> = all_tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect();
        let scene = RtScene::build_static(&src);
        let lights = [PointLight::new(
            Vec3::new(3.0, 0.5, -5.0),
            Rgb::EMBER,
            12.0,
            2.5,
        )];
        let particles = ParticleSystem3D::new();
        let env = RenderEnv {
            ambient: 0.02,
            is_outdoor: false,
            fog_density: 0.01,
            ..Default::default()
        };

        let w = 60;
        let h = 24;
        let cam_pos = Vec3::new(0.0, 2.5, 3.0);
        let cam_target = Vec3::new(0.0, -1.0, -5.0);

        // Off mode: light bleeds through wall onto left side
        let mut r_off = Renderer3D::new(w, h);
        r_off.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r_off.submit_triangles(&all_tris);
        let mut t_off = TerminalBuffer::new(w, h);
        let st_off = r_off.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Off, quality: RtQuality::Low, threads: 1, ..RtConfig::default() },
            &mut t_off,
        );
        assert_eq!(st_off.shadow_rays, 0);

        // Hybrid mode: wall blocks light from reaching left floor
        let mut r_hyb = Renderer3D::new(w, h);
        r_hyb.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r_hyb.submit_triangles(&all_tris);
        let mut t_hyb = TerminalBuffer::new(w, h);
        let st_hyb = r_hyb.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Hybrid, quality: RtQuality::Medium, threads: 2, ..RtConfig::default() },
            &mut t_hyb,
        );
        assert!(st_hyb.shadow_rays > 0);

        // Full mode
        let mut r_full = Renderer3D::new(w, h);
        r_full.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        let mut t_full = TerminalBuffer::new(w, h);
        let st_full = r_full.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Full, quality: RtQuality::Medium, threads: 2, ..RtConfig::default() },
            &mut t_full,
        );
        assert!(st_full.shadow_rays > 0);

        // Find left-floor pixel near (-2.2, -1.0, -5.0) and right-floor pixel near (2.2, -1.0, -5.0)
        let left_sample = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let i = y * w + x;
                let wp = r_hyb.world_buf[i];
                r_hyb.z_buf[i].is_finite()
                    && wp.y < -0.9
                    && (-3.2..=-1.2).contains(&wp.x)
                    && (-6.5..=-3.5).contains(&wp.z)
            })
            .expect("should see shadowed left floor near divider wall");
        let right_sample = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let i = y * w + x;
                let wp = r_hyb.world_buf[i];
                r_hyb.z_buf[i].is_finite()
                    && wp.y < -0.9
                    && (1.2..=3.2).contains(&wp.x)
                    && (-6.5..=-3.5).contains(&wp.z)
            })
            .expect("should see lit right floor near light");

        let li = left_sample.1 * w + left_sample.0;
        let ri = right_sample.1 * w + right_sample.0;

        assert!(cell_luma(t_off.back[li]) > cell_luma(t_hyb.back[li]) + 15.0);
        assert!(cell_luma(t_off.back[li]) > cell_luma(t_full.back[li]) + 15.0);
        assert!(cell_luma(t_hyb.back[ri]) > cell_luma(t_hyb.back[li]) + 25.0);
        assert!(cell_luma(t_full.back[ri]) > cell_luma(t_full.back[li]) + 25.0);
    }

    #[test]
    fn rt_flashbang_occlusion_and_fog_gate_passthrough() {
        // Camera looks at two floor halves: top half blocked by stone wall at z = -4, bottom half passes through fog gate at z = -4
        // Actually put light behind z = -4, and test two scenes: one with stone wall at z = -4, one with fog gate at z = -4.
        let floor = make_box_floor(-1.0, 4.0, -3.5, 0.0, Rgb::WHITE, MAT_STONE);
        let stone_blocker = make_vertical_wall_z(-4.0, -4.0, 4.0, -1.0, 3.0, Rgb::DARK_STONE, MAT_STONE, true);
        let fog_gate = make_vertical_wall_z(-4.0, -4.0, 4.0, -1.0, 3.0, Rgb::PALE_FLAME, MAT_FOG_GATE, true);

        let flash_light = [PointLight::new(
            Vec3::new(0.0, 0.5, -6.0),
            Rgb::FLASH_WHITE,
            16.0,
            3.0,
        )];
        let particles = ParticleSystem3D::new();
        let env = RenderEnv {
            ambient: 0.02,
            is_outdoor: false,
            fog_density: 0.005,
            ..Default::default()
        };

        let w = 48;
        let h = 20;
        let cam_pos = Vec3::new(0.0, 1.0, 1.5);
        let cam_target = Vec3::new(0.0, -1.0, -2.0);

        let mut tris_blocked = Vec::new();
        tris_blocked.extend_from_slice(&floor);
        tris_blocked.extend_from_slice(&stone_blocker);
        let scene_blocked = RtScene::build_static(
            &tris_blocked.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );

        let mut tris_fog = Vec::new();
        tris_fog.extend_from_slice(&floor);
        tris_fog.extend_from_slice(&fog_gate);
        let scene_fog = RtScene::build_static(
            &tris_fog.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );

        let mut r1 = Renderer3D::new(w, h);
        r1.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r1.submit_triangles(&tris_blocked);
        let mut t1 = TerminalBuffer::new(w, h);
        r1.render_frame_rt(
            &scene_blocked,
            &flash_light,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Hybrid, quality: RtQuality::Medium, threads: 1, ..RtConfig::default() },
            &mut t1,
        );

        let mut r2 = Renderer3D::new(w, h);
        r2.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r2.submit_triangles(&tris_fog);
        let mut t2 = TerminalBuffer::new(w, h);
        r2.render_frame_rt(
            &scene_fog,
            &flash_light,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Hybrid, quality: RtQuality::Medium, threads: 1, ..RtConfig::default() },
            &mut t2,
        );

        // Pick a floor pixel in front of z = -4 (y_world ~ -1.0, z_world > -3.5)
        let floor_idx = (0..h)
            .flat_map(|y| (0..w).map(move |x| y * w + x))
            .find(|&i| r1.z_buf[i].is_finite() && r1.mat_buf[i] == MAT_STONE && r1.world_buf[i].y < -0.9)
            .expect("floor pixel should exist");

        assert!(
            cell_luma(t2.back[floor_idx]) > cell_luma(t1.back[floor_idx]) + 25.0,
            "Flashbang should illuminate through MAT_FOG_GATE but be blocked by MAT_STONE"
        );
    }

    #[test]
    fn rt_reflections_metal_ice_wet_stone() {
        let mut emissive_wall = make_vertical_wall_z(-4.0, -5.0, 5.0, -1.0, 5.0, Rgb::PALE_FLAME, MAT_EMISSIVE, true);
        for t in &mut emissive_wall {
            t.emissive = 1.6;
        }
        let particles = ParticleSystem3D::new();
        let env = RenderEnv {
            ambient: 0.04,
            is_outdoor: true,
            fog_density: 0.005,
            ..Default::default()
        };

        let w = 48;
        let h = 20;
        let cam_pos = Vec3::new(0.0, 1.2, 2.0);
        let cam_target = Vec3::new(0.0, -1.0, -2.0);

        for &mat in &[MAT_METAL, MAT_ICE, MAT_WET_STONE] {
            let floor = make_box_floor(-1.0, 5.0, -4.0, 1.5, Rgb::DARK_STONE, mat);
            let mut tris = Vec::new();
            tris.extend_from_slice(&floor);
            tris.extend_from_slice(&emissive_wall);
            let scene = RtScene::build_static(
                &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
            );

            let mut r_off = Renderer3D::new(w, h);
            r_off.begin_frame(cam_pos, cam_target, 60f32.to_radians());
            r_off.submit_triangles(&tris);
            let mut t_off = TerminalBuffer::new(w, h);
            r_off.render_frame_rt(
                &scene,
                &[],
                &particles,
                &env,
                &RtConfig { mode: RtMode::Off, quality: RtQuality::Medium, threads: 1, ..RtConfig::default() },
                &mut t_off,
            );

            let mut r_hyb = Renderer3D::new(w, h);
            r_hyb.begin_frame(cam_pos, cam_target, 60f32.to_radians());
            r_hyb.submit_triangles(&tris);
            let mut t_hyb = TerminalBuffer::new(w, h);
            let st = r_hyb.render_frame_rt(
                &scene,
                &[],
                &particles,
                &env,
                &RtConfig { mode: RtMode::Hybrid, quality: RtQuality::High, threads: 1, ..RtConfig::default() },
                &mut t_hyb,
            );
            assert!(st.reflection_rays > 0, "mat {mat} should trace reflection rays");

            // Check a floor pixel reflecting the PALE_FLAME wall (high cyan/blue channel vs dark Off)
            let floor_idx = (0..h)
                .flat_map(|y| (0..w).map(move |x| y * w + x))
                .find(|&i| r_hyb.z_buf[i].is_finite() && r_hyb.mat_buf[i] == mat)
                .expect("reflective floor pixel should exist");
            assert!(
                t_hyb.back[floor_idx].fg.b > t_off.back[floor_idx].fg.b + 5,
                "mat {mat} should reflect emissive PALE_FLAME wall or bright sky"
            );
        }

        // Also test outdoor sky miss reflection on metal floor with no wall
        let sky_floor = make_box_floor(-1.0, 5.0, -8.0, 1.5, Rgb::DARK_STONE, MAT_METAL);
        let sky_scene = RtScene::build_static(&[
            RtSourceTri { tri: sky_floor[0], mask: 1 },
            RtSourceTri { tri: sky_floor[1], mask: 1 },
        ]);
        let mut r_sky = Renderer3D::new(w, h);
        r_sky.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r_sky.submit_triangles(&sky_floor);
        let mut t_sky = TerminalBuffer::new(w, h);
        let st_sky = r_sky.render_frame_rt(
            &sky_scene,
            &[],
            &particles,
            &env,
            &RtConfig { mode: RtMode::Hybrid, quality: RtQuality::Medium, threads: 1, ..RtConfig::default() },
            &mut t_sky,
        );
        assert!(st_sky.reflection_rays > 0);
    }

    #[test]
    fn rt_hybrid_and_full_consistency() {
        let floor = make_box_floor(-1.0, 4.0, -8.0, 0.0, Rgb::STONE, MAT_WET_STONE);
        let wall = make_vertical_wall_z(-5.0, -2.0, 2.0, -1.0, 2.5, Rgb::IRON, MAT_METAL, false);
        let mut tris = Vec::new();
        tris.extend_from_slice(&floor);
        tris.extend_from_slice(&wall);
        let scene = RtScene::build_static(
            &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );
        let lights = [PointLight::new(
            Vec3::new(0.0, 1.5, -2.5),
            Rgb::GOLD,
            10.0,
            1.5,
        )];
        let mut particles = ParticleSystem3D::new();
        particles.spawn_shockwave_ring(Vec3::new(0.0, -0.5, -3.0), 1.0, Rgb::EMBER, 8);
        let env = RenderEnv::default();

        let w = 60;
        let h = 24;
        let cam_pos = Vec3::new(0.0, 1.0, 3.0);
        let cam_target = Vec3::new(0.0, 0.0, -5.0);

        let mut r_hyb = Renderer3D::new(w, h);
        r_hyb.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r_hyb.submit_triangles(&tris);
        let mut t_hyb = TerminalBuffer::new(w, h);
        r_hyb.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Hybrid, quality: RtQuality::Medium, threads: 2, ..RtConfig::default() },
            &mut t_hyb,
        );

        let mut r_full = Renderer3D::new(w, h);
        r_full.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        let mut t_full = TerminalBuffer::new(w, h);
        let st_full = r_full.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Full, quality: RtQuality::Medium, threads: 2, ..RtConfig::default() },
            &mut t_full,
        );
        assert_eq!(st_full.primary_rays, (w * h) as u64);

        // Center pixel hits the wall at z = -5 -> planar depth == 8.0
        let center_idx = (h / 2) * w + (w / 2);
        assert_eq!(r_hyb.mat_buf[center_idx], MAT_METAL);
        assert_eq!(r_full.mat_buf[center_idx], MAT_METAL);
        assert!((r_hyb.z_buf[center_idx] - r_full.z_buf[center_idx]).abs() < 0.05);

        // Top corner hits sky in both
        assert!(r_hyb.z_buf[0].is_infinite());
        assert!(r_full.z_buf[0].is_infinite());
    }

    #[test]
    fn rt_stats_nonzero_and_thread_determinism() {
        let floor = make_box_floor(-1.0, 5.0, -8.0, 0.0, Rgb::STONE, MAT_WET_STONE);
        let wall = make_vertical_wall_z(-5.0, -3.0, 3.0, -1.0, 3.0, Rgb::IRON, MAT_METAL, false);
        let mut tris = Vec::new();
        tris.extend_from_slice(&floor);
        tris.extend_from_slice(&wall);
        let scene = RtScene::build_static(
            &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );
        let lights = [PointLight::new(
            Vec3::new(0.0, 1.5, -2.0),
            Rgb::EMBER,
            10.0,
            1.5,
        )];
        let particles = ParticleSystem3D::new();
        let env = RenderEnv::default();

        let w = 64;
        let h = 24;
        let cam_pos = Vec3::new(0.0, 1.0, 3.0);
        let cam_target = Vec3::new(0.0, 0.0, -5.0);

        let mut r1 = Renderer3D::new(w, h);
        r1.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        let mut t1 = TerminalBuffer::new(w, h);
        let st1 = r1.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Full, quality: RtQuality::High, threads: 1, ..RtConfig::default() },
            &mut t1,
        );

        let mut r4 = Renderer3D::new(w, h);
        r4.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        let mut t4 = TerminalBuffer::new(w, h);
        let st4 = r4.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Full, quality: RtQuality::High, threads: 4, ..RtConfig::default() },
            &mut t4,
        );

        assert_eq!(st1.primary_rays, (w * h) as u64);
        assert!(st1.shadow_rays > 0);
        assert!(st1.reflection_rays > 0);
        assert!(st1.ao_rays > 0);
        assert_eq!(st1.primary_rays, st4.primary_rays);
        assert_eq!(st1.shadow_rays, st4.shadow_rays);
        assert_eq!(st1.reflection_rays, st4.reflection_rays);
        assert_eq!(st1.ao_rays, st4.ao_rays);
        assert_eq!(t1.back, t4.back);
    }

    #[test]
    fn rt_off_mode_matches_shade_to_terminal_exactly() {
        let floor = make_box_floor(-1.0, 4.0, -8.0, 0.0, Rgb::STONE, MAT_STONE);
        let wall = make_vertical_wall_z(-5.0, -2.0, 2.0, -1.0, 2.5, Rgb::GOLD, MAT_METAL, false);
        let mut tris = Vec::new();
        tris.extend_from_slice(&floor);
        tris.extend_from_slice(&wall);
        let scene = RtScene::build_static(
            &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );
        let lights = [PointLight::new(
            Vec3::new(0.0, 1.5, -2.0),
            Rgb::EMBER,
            10.0,
            1.5,
        )];
        let mut particles = ParticleSystem3D::new();
        particles.spawn_sparks(Vec3::new(0.0, 0.5, -2.0), Rgb::GOLD, 6);
        let env = RenderEnv {
            flash_tint: Rgb::FLASH_WHITE,
            flash_strength: 0.25,
            ..Default::default()
        };

        let w = 48;
        let h = 20;
        let cam_pos = Vec3::new(0.0, 1.0, 3.0);
        let cam_target = Vec3::new(0.0, 0.0, -5.0);

        let mut r_legacy = Renderer3D::new(w, h);
        r_legacy.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r_legacy.submit_triangles(&tris);
        let mut t_legacy = TerminalBuffer::new(w, h);
        r_legacy.shade_to_terminal(&mut t_legacy, &lights, &particles, &env);

        let mut r_rt = Renderer3D::new(w, h);
        r_rt.begin_frame(cam_pos, cam_target, 60f32.to_radians());
        r_rt.submit_triangles(&tris);
        let mut t_rt = TerminalBuffer::new(w, h);
        let stats = r_rt.render_frame_rt(
            &scene,
            &lights,
            &particles,
            &env,
            &RtConfig { mode: RtMode::Off, quality: RtQuality::High, threads: 4, ..RtConfig::default() },
            &mut t_rt,
        );

        assert_eq!(stats.primary_rays, 0);
        assert_eq!(stats.shadow_rays, 0);
        assert_eq!(stats.reflection_rays, 0);
        assert_eq!(stats.ao_rays, 0);
        assert_eq!(t_rt.back, t_legacy.back);
    }

    #[test]
    fn rt_edge_cases_empty_scene_zero_lights_resize_mismatch() {
        let empty_scene = RtScene::empty();
        let particles = ParticleSystem3D::new();
        let env = RenderEnv::default();

        // 0x0 renderer must not panic
        let mut r_zero = Renderer3D::new(0, 0);
        r_zero.begin_frame(Vec3::ZERO, Vec3::NEG_Z, 60f32.to_radians());
        let mut term = TerminalBuffer::new(40, 16);
        let st_zero = r_zero.render_frame_rt(
            &empty_scene,
            &[],
            &particles,
            &env,
            &RtConfig { mode: RtMode::Full, quality: RtQuality::Low, threads: 0, ..RtConfig::default() },
            &mut term,
        );
        assert_eq!(st_zero.primary_rays, 0);

        // Mismatched renderer (60x24) vs TerminalBuffer (40x16) and NaN triangle guard
        let mut r_mismatch = Renderer3D::new(60, 24);
        r_mismatch.begin_frame(Vec3::ZERO, Vec3::NEG_Z, 60f32.to_radians());
        r_mismatch.submit_triangle(Triangle3D::new(
            Vec3::new(f32::NAN, 0.0, -2.0),
            Vec3::new(1.0, 0.0, -2.0),
            Vec3::new(0.0, 1.0, -2.0),
            Rgb::BLOOD,
            MAT_STONE,
        ));
        assert_eq!(r_mismatch.triangles_drawn, 0);

        let st_full = r_mismatch.render_frame_rt(
            &empty_scene,
            &[],
            &particles,
            &env,
            &RtConfig { mode: RtMode::Full, quality: RtQuality::High, threads: 2, ..RtConfig::default() },
            &mut term,
        );
        assert_eq!(st_full.primary_rays, (40 * 16) as u64);
    }

    #[test]
    fn rt_ao_ignores_fog_gate_and_weapon_trail() {
        let floor = make_box_floor(-1.0, 4.0, -4.0, 2.0, Rgb::STONE, MAT_STONE);
        let fog_wall = [
            Triangle3D {
                v: [
                    Vec3::new(-0.2, -1.0, -4.0),
                    Vec3::new(-0.2, 1.0, -4.0),
                    Vec3::new(-0.2, 1.0, 0.0),
                ],
                color: Rgb::BLACK,
                emissive: 0.0,
                material: MAT_FOG_GATE,
                double_sided: true,
            },
            Triangle3D {
                v: [
                    Vec3::new(-0.2, -1.0, -4.0),
                    Vec3::new(-0.2, 1.0, 0.0),
                    Vec3::new(-0.2, -1.0, 0.0),
                ],
                color: Rgb::BLACK,
                emissive: 0.0,
                material: MAT_FOG_GATE,
                double_sided: true,
            },
        ];
        let trail_wall = [
            Triangle3D {
                material: MAT_WEAPON_TRAIL,
                ..fog_wall[0]
            },
            Triangle3D {
                material: MAT_WEAPON_TRAIL,
                ..fog_wall[1]
            },
        ];

        let particles = ParticleSystem3D::new();
        let env = RenderEnv {
            ambient: 0.6,
            is_outdoor: false,
            fog_density: 0.0,
            ..Default::default()
        };
        let w = 48;
        let h = 20;
        let cam_pos = Vec3::new(-1.2, 0.8, 2.5);
        let cam_target = Vec3::new(-1.2, -1.0, -2.0);
        let cfg = RtConfig {
            mode: RtMode::Hybrid,
            quality: RtQuality::High,
            threads: 1, ..RtConfig::default()
        };

        let render_with = |extra: &[Triangle3D]| -> (Renderer3D, TerminalBuffer) {
            let mut tris = Vec::from(floor);
            tris.extend_from_slice(extra);
            let scene = RtScene::build_static(
                &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
            );
            let mut r = Renderer3D::new(w, h);
            r.begin_frame(cam_pos, cam_target, 60f32.to_radians());
            r.submit_triangles(&floor);
            let mut term = TerminalBuffer::new(w, h);
            r.render_frame_rt(&scene, &[], &particles, &env, &cfg, &mut term);
            (r, term)
        };

        let (r_base, t_base) = render_with(&[]);
        let (_r_fog, t_fog) = render_with(&fog_wall);
        let (_r_trail, t_trail) = render_with(&trail_wall);

        // Floor cells immediately adjacent to x = -0.2 (where hemisphere AO rays hit the gate/trail)
        let mut checked = 0usize;
        for idx in 0..(w * h) {
            if r_base.z_buf[idx].is_finite()
                && r_base.mat_buf[idx] == MAT_STONE
                && r_base.world_buf[idx].x > -1.0
                && r_base.world_buf[idx].x < -0.3
            {
                checked += 1;
                assert_eq!(
                    t_fog.back[idx].fg, t_base.back[idx].fg,
                    "MAT_FOG_GATE should not cause AO darkening at idx {idx}"
                );
                assert_eq!(
                    t_trail.back[idx].fg, t_base.back[idx].fg,
                    "MAT_WEAPON_TRAIL should not cause AO darkening at idx {idx}"
                );
            }
        }
        assert!(checked > 0, "expected floor cells adjacent to x = -0.2");
    }

    #[test]
    fn rt_persistent_pool_quality_scaling_and_large_viewport() {
        let floor = make_box_floor(-1.0, 8.0, -14.0, 2.0, Rgb::STONE, MAT_WET_STONE);
        let wall = make_vertical_wall_z(-7.0, -4.0, 4.0, -1.0, 3.5, Rgb::IRON, MAT_METAL, false);
        let mut tris = Vec::new();
        tris.extend_from_slice(&floor);
        tris.extend_from_slice(&wall);
        let scene = RtScene::build_static(
            &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );
        let lights = [
            PointLight::new(Vec3::new(-2.0, 1.8, -2.5), Rgb::EMBER, 12.0, 2.2),
            PointLight::new(Vec3::new(2.0, 1.8, -3.0), Rgb::GOLD, 12.0, 1.8),
            PointLight::new(Vec3::new(0.0, 2.0, -1.0), Rgb::PALE_FLAME, 12.0, 1.4),
            PointLight::new(Vec3::new(1.0, 1.5, -5.0), Rgb::FLASH_WHITE, 12.0, 1.2),
        ];
        let particles = ParticleSystem3D::new();
        let env = RenderEnv::default();

        // Large maximized viewport (220x60) reusing persistent thread pool across frames
        let w = 220;
        let h = 60;
        let mut r = Renderer3D::new(w, h);
        let mut term = TerminalBuffer::new(w, h);
        let mut totals = [0u64; 3];
        for (i, q) in [RtQuality::Low, RtQuality::Medium, RtQuality::High]
            .into_iter()
            .enumerate()
        {
            r.begin_frame(
                Vec3::new(0.0, 1.4, 3.5),
                Vec3::new(0.0, 0.0, -6.0),
                60f32.to_radians(),
            );
            r.submit_triangles(&tris);
            let st = r.render_frame_rt(
                &scene,
                &lights,
                &particles,
                &env,
                &RtConfig {
                    mode: RtMode::Hybrid,
                    quality: q,
                    threads: 4, ..RtConfig::default()
                },
                &mut term,
            );
            totals[i] = st.shadow_rays + st.reflection_rays + st.ao_rays;
            assert!(st.shadow_rays > 0);
            assert!(st.reflection_rays > 0);
        }
        assert!(
            totals[0] < totals[1],
            "Medium should trace more rays than Low: {:?}",
            totals
        );
        assert!(
            totals[1] < totals[2],
            "High should trace more rays than Medium: {:?}",
            totals
        );
    }

    #[test]
    fn water_ripples_perturb_normals_and_reflect_player_geometry() {
        let water = make_box_floor(0.0, 6.0, -8.0, 2.0, Rgb::new(28, 42, 60), MAT_WATER);
        let glowing_pillar = make_vertical_wall_z(-3.0, -0.8, 0.8, 0.0, 3.0, Rgb::GOLD, MAT_EMISSIVE, true);
        let mut tris = Vec::new();
        tris.extend_from_slice(&water);
        tris.extend_from_slice(&glowing_pillar);
        let scene = RtScene::build_static(
            &tris.iter().map(|&tri| RtSourceTri { tri, mask: 1 }).collect::<Vec<_>>(),
        );

        let ripple = WaterRipple {
            pos_x: 0.0,
            pos_z: -2.0,
            start_time: 1.0,
            amp: 1.2,
        };
        let (n_calm, c_calm) = eval_water_wave(Vec3::new(1.9, 0.0, -2.0), 1.5, &[], 0);
        let (n_rip, c_rip) = eval_water_wave(Vec3::new(1.9, 0.0, -2.0), 1.5, &[ripple], 1);
        assert!(
            (n_rip - n_calm).length() > 0.05 || c_rip > c_calm + 0.05,
            "Active walking ripple must perturb water normal or crest: calm=({:?},{}) rip=({:?},{})",
            n_calm, c_calm, n_rip, c_rip
        );

        let mut env = RenderEnv::default();
        env.time = 1.5;
        env.water_ripples[0] = ripple;
        env.water_ripple_count = 1;
        let particles = ParticleSystem3D::new();
        let mut r = Renderer3D::new(64, 24);
        r.begin_frame(Vec3::new(0.0, 2.0, 1.5), Vec3::new(0.0, 0.0, -3.5), 60f32.to_radians());
        r.submit_triangles(&tris);
        let mut term = TerminalBuffer::new(64, 24);
        let st = r.render_frame_rt(
            &scene,
            &[],
            &particles,
            &env,
            &RtConfig {
                mode: RtMode::Hybrid,
                quality: RtQuality::Low,
                threads: 1, ..RtConfig::default()
            },
            &mut term,
        );
        assert!(st.reflection_rays > 0, "MAT_WATER must trace reflection rays even on Low");
    }
}
