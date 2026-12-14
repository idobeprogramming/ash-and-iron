//! Full-screen world map of the open world (M): hill-shaded terrain, water, roads,
//! towns, dungeons (crossed out once their boss falls), camps and places already
//! visited, discovered Spike Tombs, and the player's arrow.

use crate::engine::terminal::{Rgb, TerminalBuffer};
use crate::game::open_world::{OpenWorld, WaterKind, OW_SIZE};
use crate::game::state::GameState;
use crate::game::world_regions::{CAMPS, DUNGEONS, TOWNS};
use glam::Vec2;
use std::sync::Mutex;

/// Shown span of the map in local coordinates (most of the western sea band is cut).
const U0: f32 = -520.0;
const U1: f32 = OW_SIZE;
const V0: f32 = 0.0;
const V1: f32 = OW_SIZE;
/// Terminal cells are about twice as tall as wide.
const CELL_ASPECT: f32 = 2.0;

const FRAME: Rgb = Rgb::new(150, 128, 92);
const PAPER: Rgb = Rgb::new(16, 14, 12);

struct Layout {
    x0: usize,
    y0: usize,
    cols: usize,
    rows: usize,
}

impl Layout {
    fn new(w: usize, h: usize) -> Option<Self> {
        let (aw, ah) = (w.saturating_sub(4), h.saturating_sub(5));
        if aw < 30 || ah < 12 {
            return None;
        }
        let ratio = (U1 - U0) / (V1 - V0) * CELL_ASPECT;
        let (mut cols, mut rows) = (aw, (aw as f32 / ratio) as usize);
        if rows > ah {
            rows = ah;
            cols = ((ah as f32 * ratio) as usize).min(aw);
        }
        Some(Self { x0: (w - cols) / 2, y0: 2 + (ah - rows) / 2, cols, rows })
    }

    fn cell_of(&self, u: f32, v: f32) -> Option<(usize, usize)> {
        let fx = (u - U0) / (U1 - U0);
        let fy = (v - V0) / (V1 - V0);
        if !(0.0..1.0).contains(&fx) || !(0.0..1.0).contains(&fy) {
            return None;
        }
        Some((self.x0 + (fx * self.cols as f32) as usize, self.y0 + (fy * self.rows as f32) as usize))
    }

    /// Local `(u, v)` at the centre of map-relative cell `(cx, cy)`.
    fn local_of(&self, cx: usize, cy: usize) -> (f32, f32) {
        let fx = (cx as f32 + 0.5) / self.cols as f32;
        let fy = (cy as f32 + 0.5) / self.rows as f32;
        (U0 + fx * (U1 - U0), V0 + fy * (V1 - V0))
    }
}

/// Terrain colour and road glyph of every map cell, cached per map size.
struct Base {
    cols: usize,
    rows: usize,
    cells: Vec<(Rgb, Option<char>)>,
}

static BASE: Mutex<Option<Base>> = Mutex::new(None);

fn terrain_cell(ow: &OpenWorld, u: f32, v: f32, du: f32) -> (Rgb, Option<char>) {
    if let Some((lv, kind)) = ow.water_level_local(u, v) {
        let depth = (lv - ow.height_local(u, v)).clamp(0.0, 30.0) / 30.0;
        // Lava glows: it never gets the hill shade below.
        let col = match kind {
            WaterKind::Sea => Rgb::new(24, 52, 86).lerp(Rgb::new(10, 24, 48), depth),
            WaterKind::Lake => Rgb::new(40, 76, 104).lerp(Rgb::new(18, 40, 70), depth),
            WaterKind::River => Rgb::new(52, 92, 120),
            WaterKind::Swamp => Rgb::new(52, 70, 50),
            WaterKind::Lava => Rgb::new(190, 70, 20).lerp(Rgb::new(120, 30, 10), depth),
        };
        return (col, None);
    }
    let (x, z) = (u + crate::game::open_world::OW_ORIGIN_X, v + crate::game::open_world::OW_ORIGIN_Z);
    let Some(s) = ow.sample(x, z) else { return (PAPER, None) };
    // Hill shade from the north-west, plus a little altitude brightening.
    let light = glam::Vec3::new(-0.55, 0.75, -0.4).normalize();
    let shade = (s.normal.dot(light) * 0.9 + 0.25).clamp(0.35, 1.15);
    let alt = (s.height / 220.0).clamp(0.0, 1.0) * 0.12;
    let col = s.color.scale(shade * 0.82 + alt);
    let road = (ow.road_distance(u, v) < du * 0.55 + 2.0).then_some('.');
    (if road.is_some() { col.lerp(Rgb::new(170, 150, 110), 0.45) } else { col }, road)
}

fn with_base<R>(ow: &OpenWorld, lay: &Layout, f: impl FnOnce(&Base) -> R) -> R {
    let mut g = BASE.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_none_or(|b| b.cols != lay.cols || b.rows != lay.rows) {
        let du = (U1 - U0) / lay.cols as f32;
        let mut cells = Vec::with_capacity(lay.cols * lay.rows);
        for cy in 0..lay.rows {
            for cx in 0..lay.cols {
                let (u, v) = lay.local_of(cx, cy);
                cells.push(terrain_cell(ow, u, v, du));
            }
        }
        *g = Some(Base { cols: lay.cols, rows: lay.rows, cells });
    }
    f(g.as_ref().expect("map base"))
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Town,
    Dungeon { slot: Option<usize> },
    Camp,
    Other,
}

fn classify(name: &str) -> Kind {
    if TOWNS.iter().any(|t| t.name == name) {
        Kind::Town
    } else if let Some(d) = DUNGEONS.iter().find(|d| d.name == name) {
        Kind::Dungeon { slot: d.boss.as_ref().map(|b| b.slot) }
    } else if CAMPS.iter().any(|c| c.name == name) {
        Kind::Camp
    } else {
        Kind::Other
    }
}

fn arrow(dir: Vec2) -> char {
    // `dir` is (east, south) on the map.
    let a = dir.y.atan2(dir.x); // 0 = east, +pi/2 = south (down)
    let k = ((a / (std::f32::consts::PI / 4.0)).round() as i32).rem_euclid(8);
    // The GPU glyph atlas is ASCII only.
    ['>', '\\', 'v', '/', '<', '\\', '^', '/'][k as usize]
}

pub fn draw_world_map(state: &GameState, term: &mut TerminalBuffer) {
    let Some(ow) = state.world.open_world.as_deref() else { return };
    let (w, h) = (term.width, term.height);
    let Some(lay) = Layout::new(w, h) else { return };
    term.fill_rect(0, 0, w, h, PAPER);
    term.draw_box(lay.x0.saturating_sub(1), lay.y0.saturating_sub(1), lay.cols + 2, lay.rows + 2, FRAME, PAPER, Some(" THE ASHEN REACHES "));

    with_base(ow, &lay, |base| {
        for cy in 0..lay.rows {
            for cx in 0..lay.cols {
                let (col, road) = base.cells[cy * lay.cols + cx];
                let ch = road.unwrap_or(' ');
                term.set_char(lay.x0 + cx, lay.y0 + cy, ch, Rgb::new(200, 182, 140), col, false);
            }
        }
    });

    // Occupied label cells, so names never overwrite markers or each other.
    let mut taken = vec![false; w * h];
    let mark = |term: &mut TerminalBuffer, taken: &mut Vec<bool>, x: usize, y: usize, ch: char, fg: Rgb, bold: bool| {
        if x < w && y < h {
            term.set_fg_char(x, y, ch, fg, bold);
            taken[y * w + x] = true;
        }
    };
    let visited = |name: &str| state.save_data.visited_locations.iter().any(|v| v == name);

    // Spike Tombs found so far.
    for (i, t) in state.world.tombs.iter().enumerate() {
        if !state.discovered_tombs.get(i).copied().unwrap_or(false) {
            continue;
        }
        let (u, v) = OpenWorld::to_local(t.pos.x, t.pos.z);
        if let Some((x, y)) = lay.cell_of(u, v) {
            mark(term, &mut taken, x, y, '+', Rgb::PALE_FLAME, true);
        }
    }

    // Places: towns and dungeons are always charted, the rest once visited.
    let mut labels: Vec<(usize, usize, &str, Rgb)> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for loc in &state.world.locations {
        if seen.contains(&loc.name) {
            continue;
        }
        let c = (loc.min + loc.max) * 0.5;
        if !OpenWorld::contains_xz(c.x, c.z) {
            continue;
        }
        let kind = classify(loc.name);
        let been = visited(loc.name);
        let (ch, col, label) = match kind {
            Kind::Town => ('#', if been { Rgb::GOLD } else { Rgb::new(170, 150, 100) }, true),
            Kind::Dungeon { slot } => {
                if slot.and_then(|k| state.defeated_bosses.get(k)).copied().unwrap_or(false) {
                    ('x', Rgb::new(120, 116, 110), been)
                } else {
                    ('&', if been { Rgb::new(235, 90, 70) } else { Rgb::new(150, 70, 60) }, been)
                }
            }
            Kind::Camp if been => ('^', Rgb::new(220, 120, 60), false),
            Kind::Other if been => ('*', Rgb::new(200, 196, 180), true),
            _ => continue,
        };
        seen.push(loc.name);
        let (u, v) = OpenWorld::to_local(c.x, c.z);
        if let Some((x, y)) = lay.cell_of(u, v) {
            mark(term, &mut taken, x, y, ch, col, true);
            if label {
                labels.push((x, y, loc.name, col));
            }
        }
    }

    // Player.
    let p = state.player.pos;
    let (pu, pv) = OpenWorld::to_local(p.x, p.z);
    let player_cell = lay.cell_of(pu, pv);
    if let Some((x, y)) = player_cell {
        let f = state.camera.forward_xz();
        mark(term, &mut taken, x, y, arrow(Vec2::new(f.x, f.z)), Rgb::new(255, 255, 255), true);
    }

    // Labels: right of the marker, else left; skipped when they would collide.
    labels.sort_by_key(|l| (l.1, l.0));
    for (x, y, name, col) in labels {
        let len = name.chars().count();
        let right = x + 2;
        let left = x.checked_sub(len + 1);
        let fits = |sx: usize, taken: &Vec<bool>| sx + len < lay.x0 + lay.cols && sx >= lay.x0 && (sx..sx + len).all(|k| !taken[y * w + k]);
        let at = if fits(right, &taken) { Some(right) } else { left.filter(|&l| fits(l, &taken)) };
        if let Some(sx) = at {
            for (k, ch) in name.chars().enumerate() {
                term.set_fg_char(sx + k, y, ch, col.lerp(Rgb::WHITE, 0.25), false);
                taken[y * w + sx + k] = true;
            }
        }
    }

    // Header and legend.
    let here = state
        .current_location
        .and_then(|i| state.world.locations.get(i))
        .map_or("The wilds", |l| l.name);
    let hour = state.time_of_day;
    let head = format!(" {here}  |  {:02}:{:02}  |  Tombs found {}/{} ", hour as u32, ((hour.fract()) * 60.0) as u32, state.discovered_tombs.iter().filter(|&&d| d).count(), state.world.tombs.len());
    term.draw_centered_text(0, &head, Rgb::GOLD, PAPER, true);
    let legend = " [M] close   # town   & dungeon   x cleared   ^ camp   * place   + tomb   . road   white arrow: you ";
    term.draw_centered_text(h - 1, legend, Rgb::ASH, PAPER, false);
    if player_cell.is_none() {
        term.draw_centered_text(h - 2, "(you are beyond the charted lands)", Rgb::STONE, PAPER, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_fits_and_round_trips() {
        let lay = Layout::new(160, 50).unwrap();
        assert!(lay.x0 + lay.cols <= 160 && lay.y0 + lay.rows <= 50);
        let (u, v) = lay.local_of(lay.cols / 3, lay.rows / 2);
        assert_eq!(lay.cell_of(u, v), Some((lay.x0 + lay.cols / 3, lay.y0 + lay.rows / 2)));
        assert!(lay.cell_of(1000.0, 1000.0).is_some());
        assert!(lay.cell_of(-700.0, 1000.0).is_none());
        assert_eq!(arrow(Vec2::new(0.0, -1.0)), '^');
        assert_eq!(arrow(Vec2::new(1.0, 0.0)), '>');
    }
}
