//! Debug / cheat menu panel (F1). Rows come from `game::debug_menu::debug_rows`.

use crate::engine::terminal::{Rgb, TerminalBuffer};
use crate::game::debug_menu::{debug_rows, DEBUG_TABS};
use crate::game::state::GameState;

const PANEL_BG: Rgb = Rgb::new(10, 12, 16);
const SELECT_BG: Rgb = Rgb::new(20, 44, 52);
const ACCENT: Rgb = Rgb::new(96, 220, 200);

fn put(term: &mut TerminalBuffer, x: usize, y: usize, max_w: usize, text: &str, fg: Rgb, bg: Rgb, bold: bool) {
    let clip: String = text.chars().take(max_w).collect();
    term.draw_text(x, y, &clip, fg, bg, bold);
}

pub fn draw_debug_menu(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    if w < 30 || h < 12 {
        return;
    }
    let box_w = 76usize.min(w.saturating_sub(2));
    let box_h = 30usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;
    let inner = box_w.saturating_sub(4);

    term.draw_box(bx, by, box_w, box_h, ACCENT, PANEL_BG, Some("DEBUG MENU  (F1)"));

    // Tabs
    let mut x = bx + 2;
    for (i, t) in DEBUG_TABS.iter().enumerate() {
        let sel = i == state.debug.tab;
        let label = if sel { format!("[{t}]") } else { format!(" {t} ") };
        if x + label.len() >= bx + box_w - 1 {
            break;
        }
        let fg = if sel { Rgb::GOLD } else { Rgb::STONE };
        put(term, x, by + 1, label.len(), &label, fg, PANEL_BG, sel);
        x += label.len() + 1;
    }

    // Rows with scrolling
    let rows = debug_rows(state, state.debug.tab);
    let list_top = by + 3;
    let list_h = box_h.saturating_sub(7);
    let cursor = state.debug.cursor[state.debug.tab].min(rows.len().saturating_sub(1));
    let first = if cursor >= list_h { cursor + 1 - list_h } else { 0 };
    for (i, row) in rows.iter().enumerate().skip(first).take(list_h) {
        let y = list_top + (i - first);
        let sel = i == cursor;
        let (fg, bg) = match (row.action.is_some(), sel) {
            (false, _) => (ACCENT, PANEL_BG),
            (true, true) => (Rgb::GOLD, SELECT_BG),
            (true, false) => (Rgb::ASH, PANEL_BG),
        };
        let prefix = if sel { "> " } else { "  " };
        if sel {
            term.fill_rect(bx + 1, y, box_w - 2, 1, SELECT_BG);
        }
        put(term, bx + 2, y, inner, &format!("{prefix}{}", row.label), fg, bg, sel);
    }
    if rows.len() > list_h {
        let info = format!("{}/{}", cursor + 1, rows.len());
        put(term, bx + box_w - 2 - info.len(), by + 2, info.len(), &info, Rgb::STONE, PANEL_BG, false);
    }

    // Status line + key hints
    put(term, bx + 2, by + box_h - 3, inner, &state.debug.message, Rgb::EMBER, PANEL_BG, false);
    put(
        term,
        bx + 2,
        by + box_h - 2,
        inner,
        "W/S:Pick | A/D:Tab | Enter:Apply | R:x10 | F1/Esc:Close (game paused)",
        Rgb::STONE,
        PANEL_BG,
        false,
    );
}
