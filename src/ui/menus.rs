//! 100% English gamepad-navigable ASCII menus:
//! 3D Title Screen, Iron Spike Tomb Menu (Ascend / Temper / Tomb Warp / Emerge),
//! Inventory & Ray Tracing settings, Death, and Victory overlays.

use crate::engine::raytracer::{RtMode, RtQuality};
use crate::engine::terminal::{Rgb, TerminalBuffer};
use crate::game::state::{AppState, GameState};
use crate::game::weapons::temper_cost;

const PANEL_BG: Rgb = Rgb::new(12, 10, 14);
const SELECT_BG: Rgb = Rgb::new(42, 18, 22);

/// `[###----]` slider for preset `lvl` of `n`.
fn slider_bar(lvl: usize, n: usize) -> String {
    let filled = lvl.min(n.saturating_sub(1)) + 1;
    format!("[{}{}]", "#".repeat(filled), "-".repeat(n - filled))
}

/// Draws `text` clipped to `max_w` columns so it can never spill over a panel border.
#[allow(clippy::too_many_arguments)]
fn put(term: &mut TerminalBuffer, x: usize, y: usize, max_w: usize, text: &str, fg: Rgb, bg: Rgb, bold: bool) {
    let clip: String = text.chars().take(max_w).collect();
    term.draw_text(x, y, &clip, fg, bg, bold);
}

pub fn draw_overlays(state: &GameState, term: &mut TerminalBuffer) {
    match state.app_state {
        AppState::Title => draw_title_screen(state, term),
        AppState::ProfileSelect => draw_profile_select(state, term),
        AppState::CharacterCreation => draw_character_creation(state, term),
        AppState::SpikeTombAnim => draw_tomb_ritual_overlay(state, term),
        AppState::SpikeTombMenu => draw_spike_tomb_menu(state, term),
        AppState::Inventory => draw_inventory_menu(state, term),
        AppState::NpcDialogue => draw_npc_dialogue_menu(state, term),
        AppState::Dead => draw_death_overlay(state, term),
        AppState::Victory => draw_victory_overlay(state, term),
        AppState::Playing => {}
    }
    if state.debug.open {
        crate::ui::debug_overlay::draw_debug_menu(state, term);
    }
}

fn rt_mode_str(m: RtMode) -> &'static str {
    match m {
        RtMode::Off => "Off (Raster)",
        RtMode::Hybrid => "Hybrid (RT Shadows + Reflections + AO)",
        RtMode::Full => "Full (Primary + Secondary Ray Tracing)",
    }
}

fn rt_quality_str(q: RtQuality) -> &'static str {
    match q {
        RtQuality::Low => "Low (Fast RT Shadows + Clean Reflections)",
        RtQuality::Medium => "Medium (Balanced RT + Smooth AO)",
        RtQuality::High => "High (Soft Shadows + GI Bounce)",
    }
}

fn draw_title_screen(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    // Wide enough for the longest option and the key hints, never wider than the screen.
    let box_w = 78usize.min(w.saturating_sub(4));
    let box_h = 19usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;
    let inner = box_w.saturating_sub(4);

    term.dim_rect(0, 0, w, h, 0.55);
    term.draw_box(bx, by, box_w, box_h, Rgb::RUST, PANEL_BG, Some("ASH & IRON"));

    let logo = [
        "    ___   _____ __  __   ___     ________  ____  _   __",
        "   /   | / ___// / / /  ( _ )   /  _/ __ \\/ __ \\/ | / /",
        "  / /| | \\__ \\/ /_/ /  / __ \\/\\ / // /_/ / / / /  |/ / ",
        " / ___ |___/ / __  /  / /_/  <// // _, _/ /_/ / /|  /  ",
        "/_/  |_/____/_/ /_/   \\____/\\/___/_/ |_|\\____/_/ |_/   ",
    ];
    let logo_fits = logo.iter().all(|l| l.len() <= inner);
    for (i, line) in logo.iter().enumerate() {
        if logo_fits && by + 1 + i < by + box_h - 1 {
            term.draw_centered_text(by + 1 + i, line, Rgb::EMBER, PANEL_BG, true);
        }
    }
    let tagline: String = "3D RAY-TRACED ASCII SOULS-LIKE  |  GAMEPAD & KEYBOARD"
        .chars()
        .take(inner)
        .collect();
    term.draw_centered_text(by + 7, &tagline, Rgb::ASH, PANEL_BG, false);

    let options = [
        "New Journey (Character Creation)".to_string(),
        "Load Profile (6 Auto-Save Slots)".to_string(),
        if state.has_existing_save {
            format!("Continue ({})", state.save_data.profile_name)
        } else {
            "Continue (No Save Yet)".to_string()
        },
        format!("Ray Tracing Mode:    < {} >", rt_mode_str(state.rt_config.mode)),
        format!(
            "Ray Tracing Quality: < {} >",
            rt_quality_str(state.rt_config.quality)
        ),
        "Quit".to_string(),
    ];

    for (i, opt) in options.iter().enumerate() {
        let y = by + 9 + i;
        if y >= by + box_h - 2 {
            break;
        }
        let selected = i == state.title_cursor;
        let prefix = if selected { ">> " } else { "   " };
        let line: String = format!("{}{}", prefix, opt).chars().take(inner.saturating_sub(2)).collect();
        let fg = if selected { Rgb::GOLD } else { Rgb::ASH };
        let bg = if selected { SELECT_BG } else { PANEL_BG };
        if selected {
            term.fill_rect(bx + 2, y, inner, 1, SELECT_BG);
        }
        term.draw_text(bx + 4, y, &line, fg, bg, selected);
    }

    let hints = [
        "Up/Down: Navigate | Left/Right: Adjust | Enter/[A]: Select",
        "Progress is auto-saved at every milestone (no manual save)",
    ];
    for (i, hint) in hints.iter().enumerate() {
        let y = (by + box_h).saturating_sub(3) + i;
        let clip: String = hint.chars().take(inner).collect();
        term.draw_centered_text(y, &clip, Rgb::STONE, PANEL_BG, false);
    }
}

fn draw_profile_select(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    let box_w = 78usize.min(w.saturating_sub(2));
    let box_h = 18usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;

    term.dim_rect(0, 0, w, h, 0.50);
    term.draw_box(
        bx,
        by,
        box_w,
        box_h,
        Rgb::GOLD,
        PANEL_BG,
        Some("SAVE PROFILES (AUTO-SAVE ONLY)"),
    );

    for (i, p) in state.profile_summaries.iter().enumerate() {
        let y = by + 2 + i * 2;
        if y >= by + box_h - 3 {
            break;
        }
        let sel = i == state.profile_cursor;
        let prefix = if sel { ">> " } else { "   " };
        let line = if p.exists {
            let mins = (p.playtime_sec / 60.0) as u32;
            let zname = crate::game::world3d::ZoneId::from_index(p.zone_idx)
                .map(|z| z.display_name())
                .unwrap_or("Ashen Sanctuary");
            format!(
                "{}Slot {}: {:<14} | {:<15} | LV {:<2} | Boss:{}/4 | {:>2}m | {}",
                prefix,
                i + 1,
                p.profile_name,
                p.class_id.spec().name,
                p.level,
                p.bosses_defeated,
                mins,
                zname
            )
        } else {
            format!("{}Slot {}: [ EMPTY - Create New Journey ]", prefix, i + 1)
        };
        let clipped: String = line.chars().take(box_w.saturating_sub(4)).collect();
        term.draw_text(
            bx + 2,
            y,
            &clipped,
            if sel { Rgb::GOLD } else if p.exists { Rgb::ASH } else { Rgb::STONE },
            if sel { SELECT_BG } else { PANEL_BG },
            sel,
        );
    }

    let hint = "Enter/[A]: Load or Create | Backspace/[X]: Delete Profile | Esc/[B]: Back";
    put(term, bx + 2, by + box_h - 2, box_w.saturating_sub(4), hint, Rgb::STONE, PANEL_BG, false);
}

// ---------------------------------------------------------------------------------------------
// Row layout kit: styled runs, clipped to the panel, expendable rows dropped on small screens
// ---------------------------------------------------------------------------------------------

/// One styled run of text inside a menu row.
struct Seg {
    text: String,
    fg: Rgb,
    bold: bool,
}

/// A panel row made of styled runs. Rows with a higher `drop` rank are removed first when the
/// panel is too short to show everything (0 = always kept).
struct Row {
    segs: Vec<Seg>,
    bg: Rgb,
    drop: u8,
}

impl Row {
    fn new(drop: u8) -> Self {
        Self {
            segs: Vec::new(),
            bg: PANEL_BG,
            drop,
        }
    }

    fn bg(mut self, bg: Rgb) -> Self {
        self.bg = bg;
        self
    }

    fn t(mut self, text: impl Into<String>, fg: Rgb) -> Self {
        self.segs.push(Seg {
            text: text.into(),
            fg,
            bold: false,
        });
        self
    }

    fn b(mut self, text: impl Into<String>, fg: Rgb) -> Self {
        self.segs.push(Seg {
            text: text.into(),
            fg,
            bold: true,
        });
        self
    }
}

/// Draws `rows` from `(x, y)` within `width` x `height`, never spilling outside that area.
fn draw_rows(term: &mut TerminalBuffer, x: usize, y: usize, width: usize, height: usize, mut rows: Vec<Row>) {
    while rows.len() > height {
        let worst = rows.iter().map(|r| r.drop).max().unwrap_or(0);
        if worst == 0 {
            rows.truncate(height);
            break;
        }
        if let Some(pos) = rows.iter().rposition(|r| r.drop == worst) {
            rows.remove(pos);
        }
    }
    for (i, row) in rows.iter().enumerate() {
        let yy = y + i;
        if row.bg != PANEL_BG {
            term.fill_rect(x, yy, width, 1, row.bg);
        }
        let mut cx = x;
        for seg in &row.segs {
            let room = (x + width).saturating_sub(cx);
            if room == 0 {
                break;
            }
            let clip: String = seg.text.chars().take(room).collect();
            term.draw_text(cx, yy, &clip, seg.fg, row.bg, seg.bold);
            cx += clip.chars().count();
        }
    }
}

/// Greedy word wrap to `width` columns.
fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// `[####------]` split into its filled and empty halves for two-tone drawing.
fn bar_parts(value: f32, max: f32, inner: usize) -> (String, String) {
    let filled = ((value / max.max(1.0)).clamp(0.0, 1.0) * inner as f32).round() as usize;
    ("#".repeat(filled.min(inner)), "-".repeat(inner - filled.min(inner)))
}

fn stat_color(v: u32) -> Rgb {
    if v >= 15 {
        Rgb::GOLD
    } else if v <= 9 {
        Rgb::STONE
    } else {
        Rgb::FLASH_WHITE
    }
}

fn draw_character_creation(state: &GameState, term: &mut TerminalBuffer) {
    use crate::game::classes::CharacterClass;
    use crate::game::player::Player;
    use crate::game::shields::HandEquipment;

    let w = term.width;
    let h = term.height;
    let class = CharacterClass::from_index(state.create_class_idx);
    let s = class.spec();
    let preview = state
        .creation_preview
        .as_ref()
        .filter(|(i, _)| *i == state.create_class_idx)
        .map(|(_, p)| p.as_ref());

    // Left side stays clear: the live 3D starting character is rendered there by the scene.
    let preview_w = (w * 42 / 100).min(w.saturating_sub(46));
    let bx = preview_w + 1;
    let box_w = w.saturating_sub(bx + 1);
    let box_h = h.saturating_sub(2).min(48);
    let by = h.saturating_sub(box_h) / 2;

    if preview_w >= 16 {
        let cap_w = preview_w.saturating_sub(3);
        let name: String = format!(" {} ", s.name.to_uppercase()).chars().take(cap_w).collect();
        term.draw_text(2, 1, &name, Rgb::GOLD, PANEL_BG, true);
        let sub: String = format!(" Soul Level {} starting look ", s.start_level)
            .chars()
            .take(cap_w)
            .collect();
        term.draw_text(2, 2, &sub, Rgb::ASH, PANEL_BG, false);
        let rot: String = " Right Stick / Mouse: Rotate ".chars().take(cap_w).collect();
        term.draw_text(2, h.saturating_sub(2), &rot, Rgb::STONE, PANEL_BG, false);
    }

    let title = format!("NEW JOURNEY - PROFILE SLOT {}", state.create_slot + 1);
    term.draw_box(bx, by, box_w, box_h, Rgb::EMBER, PANEL_BG, Some(&title));
    let ix = bx + 2;
    let iw = box_w.saturating_sub(4);
    let mut rows: Vec<Row> = Vec::new();

    // Name field with a blinking caret
    let caret = if (state.time * 2.0) as i64 % 2 == 0 { '_' } else { ' ' };
    let field = format!("{}{}", state.create_name, caret);
    rows.push(Row::new(3));
    rows.push(
        Row::new(0)
            .b("NAME   ", Rgb::STONE)
            .t("[ ", Rgb::STONE)
            .b(format!("{:<17}", field), Rgb::GOLD)
            .t("]", Rgb::STONE)
            .t("  type to rename", Rgb::DARK_STONE),
    );
    rows.push(Row::new(3));

    // Class roster
    rows.push(Row::new(2).b("CLASS", Rgb::EMBER).t("   Up/Down or Left/Right", Rgb::DARK_STONE));
    for c in CharacterClass::ALL {
        let cs = c.spec();
        let sel = c == class;
        let row = Row::new(if sel { 0 } else { 4 });
        let row = if sel {
            row.bg(SELECT_BG)
                .b(">> ", Rgb::GOLD)
                .b(format!("{:<20}", cs.name), Rgb::GOLD)
                .t(format!(" SL {:>2}", cs.start_level), Rgb::ASH)
        } else {
            row.t("   ", Rgb::STONE)
                .t(format!("{:<20}", cs.name), Rgb::ASH)
                .t(format!(" SL {:>2}", cs.start_level), Rgb::DARK_STONE)
        };
        rows.push(row);
    }
    rows.push(Row::new(3));
    for line in wrap_words(s.subtitle, iw).into_iter().take(3) {
        rows.push(Row::new(2).t(line, Rgb::PALE_FLAME));
    }
    rows.push(Row::new(3));

    // Attributes + derived values side by side
    let derived: [(String, String); 8] = {
        let hp = Player::calc_max_hp(s.vig);
        let fp = Player::calc_max_fp(s.mnd);
        let stm = Player::calc_max_stamina(s.end);
        let slots = Player::calc_attunement_slots(s.mnd);
        let (load, roll, disc) = match preview {
            Some(p) => (
                format!("{:.1}/{:.0}", p.current_equip_load(), p.max_equip_load()),
                p.roll_tier().label().to_string(),
                p.item_discovery(),
            ),
            None => ("-".to_string(), "-".to_string(), 100 + s.lck.saturating_sub(10) * 8),
        };
        [
            ("HP".into(), format!("{:.0}", hp)),
            ("FP".into(), format!("{:.0}", fp)),
            ("STAMINA".into(), format!("{:.0}", stm)),
            ("LOAD".into(), load),
            ("ROLL".into(), roll),
            ("SLOTS".into(), format!("{}", slots)),
            ("DISCOVERY".into(), format!("{}", disc)),
            ("ASH".into(), format!("{}", s.start_ash)),
        ]
    };
    rows.push(Row::new(1).b(format!("{:<26}", "ATTRIBUTES"), Rgb::EMBER).b("DERIVED", Rgb::EMBER));
    let stats = [
        ("VIG", s.vig),
        ("MND", s.mnd),
        ("END", s.end),
        ("STR", s.str_stat),
        ("DEX", s.dex),
        ("INT", s.int),
        ("FTH", s.fth),
        ("LCK", s.lck),
    ];
    let bar_inner = iw.saturating_sub(7 + 2 + 18).clamp(6, 14);
    for (i, (label, v)) in stats.iter().enumerate() {
        let (fill, empty) = bar_parts(*v as f32, 18.0, bar_inner);
        let pad = 26usize.saturating_sub(7 + bar_inner + 2);
        let (dl, dv) = &derived[i];
        rows.push(
            Row::new(0)
                .b(format!("{} ", label), Rgb::ASH)
                .b(format!("{:>2} ", v), stat_color(*v))
                .t("[", Rgb::DARK_STONE)
                .b(fill, stat_color(*v))
                .t(empty, Rgb::DARK_STONE)
                .t("]", Rgb::DARK_STONE)
                .t(" ".repeat(pad), Rgb::STONE)
                .t(format!("{:<10}", dl), Rgb::STONE)
                .b(dv.clone(), Rgb::FLASH_WHITE),
        );
    }
    rows.push(Row::new(3));

    // Starting gear (read from the exact starting character)
    rows.push(Row::new(1).b("STARTING GEAR", Rgb::EMBER));
    let gear: Vec<(&str, String)> = match preview {
        Some(p) => {
            let wname = |wid: crate::game::weapons::WeaponId| {
                if wid.is_trick_weapon() {
                    format!("{} [TRICK]", wid.stats().name)
                } else {
                    wid.stats().name.to_string()
                }
            };
            let mut g = vec![("Right", wname(p.primary_weapon))];
            if let Some(sec) = p.secondary_weapon {
                g.push(("Right 2", wname(sec)));
            }
            g.push(("Left", p.left_hand.label().to_string()));
            if p.left_hand_alt != HandEquipment::Empty {
                g.push(("Left 2", p.left_hand_alt.label().to_string()));
            }
            let spells = if p.attuned_spells.is_empty() {
                "-".to_string()
            } else {
                p.attuned_spells
                    .iter()
                    .map(|sp| sp.stats().name)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            g.push(("Spells", spells));
            g.push(("Armor", p.armor_loadout.torso.stats().name.to_string()));
            g
        }
        None => vec![
            ("Right", s.primary_weapon.stats().name.to_string()),
            ("Right 2", s.secondary_weapon.stats().name.to_string()),
            ("Left", s.start_shield_hint.to_string()),
            ("Spells", s.start_spell_hint.to_string()),
        ],
    };
    for (label, value) in gear {
        rows.push(Row::new(1).t(format!("{:<9}", label), Rgb::STONE).b(value, Rgb::GOLD));
    }

    // Body rows above the controls pinned to the bottom of the panel.
    let body_h = box_h.saturating_sub(5);
    draw_rows(term, ix, by + 1, iw, body_h, rows);
    let hints = [
        "Left/Right: Class | Type: Name | Backspace: Erase",
        "Enter/[A]: Awaken in the Pantheon | Esc/[B]: Back",
    ];
    for (i, hint) in hints.iter().enumerate() {
        let y = by + box_h.saturating_sub(3) + i;
        let clip: String = hint.chars().take(iw).collect();
        term.draw_text(ix, y, &clip, Rgb::STONE, PANEL_BG, false);
    }
}

fn draw_tomb_ritual_overlay(state: &GameState, term: &mut TerminalBuffer) {
    let h = term.height;
    let msg = if state.tomb_lid_slammed {
        "=== IRON SPIKES SEAL THE TOMB - VITALITY RESTORED ==="
    } else {
        "Entering the Iron Spike Tomb..."
    };
    let col = if state.tomb_lid_slammed {
        Rgb::BLOOD
    } else {
        Rgb::GOLD
    };
    term.draw_centered_text(h.saturating_sub(4), msg, col, PANEL_BG, true);
}

fn draw_spike_tomb_menu(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    let box_w = 84usize.min(w.saturating_sub(2));
    let box_h = 23usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;

    term.dim_rect(0, 0, w, h, 0.45);
    let tomb_count = state.world.tombs.len().max(1);
    let tomb_idx = state
        .at_tomb_index
        .unwrap_or(state.last_tomb)
        .min(tomb_count - 1);
    let title = format!("IRON SPIKE TOMB #{} - {}", tomb_idx + 1, state.world.tombs[tomb_idx].name);
    term.draw_box(bx, by, box_w, box_h, Rgb::BLOOD, PANEL_BG, Some(&title));

    let stats_summary = format!(
        "LV {} | ASH:{} | VIG:{} MND:{} END:{} STR:{} DEX:{} INT:{} FTH:{} LCK:{}",
        state.player.level,
        state.player.ash,
        state.player.vit,
        state.player.mnd,
        state.player.end,
        state.player.str_stat,
        state.player.dex,
        state.player.int,
        state.player.fth,
        state.player.arc
    );
    let sclip: String = stats_summary.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + 2, &sclip, Rgb::GOLD, PANEL_BG, false);

    let derived = format!(
        "MATS: Iron:{} Large:{} Chunk:{} Slab:{} | SLOTS:{}/{} DISC:{}",
        state.player.black_iron_shards,
        state.player.large_iron_shards,
        state.player.black_iron_chunks,
        state.player.pale_ash_slabs,
        state.player.attuned_spells.len(),
        crate::game::player::Player::calc_attunement_slots(state.player.mnd),
        state.player.item_discovery()
    );
    let dclip: String = derived.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + 3, &dclip, Rgb::PALE_FLAME, PANEL_BG, false);

    // Build dynamic option labels
    let chosen_stat = crate::game::player::Player::STAT_NAMES[state.tomb_sub_cursor % 8];
    let ascend_line = format!(
        "Ascend           < {} > ({} Ash) [{}]",
        chosen_stat,
        state.player.ascend_cost(),
        state.player.ascend_preview(state.tomb_sub_cursor)
    );

    let w_count = state.player.unlocked_weapons.len().max(1);
    let chosen_w = state.player.unlocked_weapons[state.tomb_sub_cursor % w_count];
    let w_lvl = state.player.temper_levels[chosen_w.index()];
    let temper_line = if let Some(cost) = crate::game::weapons::weapon_temper_cost(chosen_w, w_lvl) {
        format!(
            "Temper Armament  < {} +{} > ({} {}, {} Ash)",
            chosen_w.stats().name,
            w_lvl,
            cost.shards,
            cost.material.label(),
            cost.ash
        )
    } else {
        format!("Temper Armament  < {} +{} > (MAX +{})", chosen_w.stats().name, w_lvl, chosen_w.max_temper())
    };

    let infs = crate::game::weapons::WeaponInfusion::ALL;
    let cur_inf = state.player.weapon_infusions[state.player.active_weapon().index()];
    let pick_inf = infs[state.tomb_sub_cursor % infs.len()];
    let infuse_line = format!(
        "Infuse Weapon    < {} > [Now: {}] (250 Ash)",
        pick_inf.label(),
        cur_inf.label()
    );

    let shield_line = if state.player.unlocked_shields.is_empty() {
        "Temper Shield    (No shields unlocked)".to_string()
    } else {
        let sid = state.player.unlocked_shields[state.tomb_sub_cursor % state.player.unlocked_shields.len()];
        let slvl = state.player.shield_temper_levels[sid.index()];
        if let Some(cost) = temper_cost(slvl) {
            format!(
                "Temper Shield    < {} +{} > ({} {}, {} Ash)",
                sid.stats().name,
                slvl,
                cost.shards,
                cost.material.label(),
                cost.ash
            )
        } else {
            format!("Temper Shield    < {} +{} > (MAX)", sid.stats().name, slvl)
        }
    };

    let spell_line = if state.player.unlocked_spells.is_empty() {
        "Attune Spells    (Discover spells in world or from Selen)".to_string()
    } else {
        let sp = state.player.unlocked_spells[state.tomb_sub_cursor % state.player.unlocked_spells.len()];
        let att = if state.player.attuned_spells.contains(&sp) { "ATTUNED" } else { "READY" };
        format!("Attune Spells    < {} [{}] > ({:.0} FP)", sp.stats().name, att, sp.stats().fp_cost)
    };

    let target_tomb = state.tomb_sub_cursor % tomb_count;
    let warp_status = if Some(target_tomb) == state.at_tomb_index {
        "CURRENT"
    } else if state.discovered_tombs[target_tomb] {
        "DISCOVERED"
    } else {
        "UNDISCOVERED"
    };
    let warp_line = format!(
        "Tomb Warp        < {} [{}] >",
        state.world.tombs[target_tomb].name, warp_status
    );

    let entries = [
        ascend_line,
        temper_line,
        infuse_line,
        shield_line,
        spell_line,
        warp_line,
        "Emerge           (Unseal Spike Tomb and return to world)".to_string(),
    ];

    for (i, line) in entries.iter().enumerate() {
        let y = by + 5 + i * 2;
        if y >= by + box_h - 3 {
            break;
        }
        let sel = i == state.tomb_menu_cursor;
        let prefix = if sel { ">> " } else { "   " };
        let fg = if sel { Rgb::GOLD } else { Rgb::ASH };
        let bg = if sel { SELECT_BG } else { PANEL_BG };
        let clip: String = format!("{}{}", prefix, line)
            .chars()
            .take(box_w.saturating_sub(4))
            .collect();
        term.draw_text(bx + 2, y, &clip, fg, bg, sel);
    }

    let inner = box_w.saturating_sub(4);
    if !state.last_interaction_message.is_empty() {
        put(term, bx + 2, by + box_h - 3, inner, &state.last_interaction_message, Rgb::EMBER, PANEL_BG, true);
    }

    let hint = "Up/Down: Option | Left/Right: Cycle Target | [A]/Enter: Confirm | [B]/Esc: Emerge";
    put(term, bx + 2, by + box_h - 2, inner, hint, Rgb::STONE, PANEL_BG, false);
}

fn draw_inventory_menu(state: &GameState, term: &mut TerminalBuffer) {
    use crate::game::armors::{compute_roll_tier, ArmorSlot, RollTier};
    use crate::game::player::Player;
    use crate::game::shields::HandEquipment;

    let w = term.width;
    let h = term.height;

    const TAB_BAR_BG: Rgb = Rgb::new(22, 18, 26);
    const DIVIDER_FG: Rgb = Rgb::new(72, 62, 74);
    const GOOD_FG: Rgb = Rgb::new(115, 225, 130);
    const BAD_FG: Rgb = Rgb::new(235, 105, 95);
    const ACCENT_FG: Rgb = Rgb::new(135, 205, 240);

    // Leave LEFT HALF completely open & undimmed for the LIVE 360-degree 3D Character Preview!
    let preview_w = (w * 42 / 100).max(20).min(w.saturating_sub(42));
    let bx = preview_w + 1;
    let box_w = w.saturating_sub(bx + 1).max(38);
    let box_h = h.saturating_sub(2).min(38).max(18);
    let by = h.saturating_sub(box_h) / 2;
    let inner_w = box_w.saturating_sub(4);

    // Floating character preview header & footer on the LEFT half
    let comb = state.player.combined_armor_stats();
    let cap1 = format!(
        "LIVE 3D PREVIEW - {}  Lv.{}",
        state.save_data.profile_name, state.player.level
    );
    let cap_sub = format!(
        "{} | {} Ash",
        state.player.zone.display_name(),
        state.player.ash
    );
    let spin_lbl = if state.inv_auto_spin { "ON" } else { "OFF" };
    let cap2 = format!(
        "[V] Flip 180 | [T] Spin:{} | Cape:{}",
        spin_lbl,
        state.player.armor_loadout.cape.stats().name
    );
    let left_max = preview_w.saturating_sub(2);
    put(term, 2, 1, left_max, &cap1, Rgb::GOLD, PANEL_BG, true);
    if h > 6 {
        put(term, 2, 2, left_max, &cap_sub, Rgb::ASH, PANEL_BG, false);
    }
    put(term, 2, h.saturating_sub(2), left_max, &cap2, Rgb::PALE_FLAME, PANEL_BG, false);

    // Right-half Equipment, Items, Status & Settings Panel
    let tab_name = GameState::INV_TABS.get(state.inv_tab).copied().unwrap_or("INVENTORY");
    let panel_title = format!("INVENTORY - {}", tab_name);
    term.draw_box(
        bx,
        by,
        box_w,
        box_h,
        Rgb::IRON,
        PANEL_BG,
        Some(&panel_title),
    );

    // Tab strip (12 tabs): scrolls so the active tab is always visible, with bright pill highlight.
    let tab_room = inner_w;
    let tabs: Vec<String> = GameState::INV_TABS
        .iter()
        .enumerate()
        .map(|(ti, label)| {
            if ti == state.inv_tab {
                format!("[{}]", label)
            } else {
                format!(" {} ", label)
            }
        })
        .collect();
    let mut first = 0usize;
    let width_from = |start: usize, end: usize| tabs[start..=end].iter().map(|t| t.len()).sum::<usize>();
    while first < state.inv_tab && width_from(first, state.inv_tab) + 2 > tab_room {
        first += 1;
    }
    term.fill_rect(bx + 2, by + 1, tab_room, 1, TAB_BAR_BG);
    let mut tx = bx + 2;
    let max_tx = bx + 2 + tab_room;
    if first > 0 && tx < max_tx {
        term.draw_text(tx, by + 1, "<", Rgb::EMBER, TAB_BAR_BG, true);
        tx += 1;
    }
    let mut last = first;
    for (ti, t) in tabs.iter().enumerate().skip(first) {
        let reserve_right = if ti + 1 < tabs.len() { 1 } else { 0 };
        if tx + t.len() + reserve_right > max_tx {
            break;
        }
        let is_active = ti == state.inv_tab;
        let tfg = if is_active { Rgb::GOLD } else { Rgb::ASH };
        let tbg = if is_active { SELECT_BG } else { TAB_BAR_BG };
        term.draw_text(tx, by + 1, t, tfg, tbg, is_active);
        tx += t.len();
        last = ti;
    }
    if last + 1 < tabs.len() && tx < max_tx {
        term.draw_text(max_tx - 1, by + 1, ">", Rgb::EMBER, TAB_BAR_BG, true);
    }

    // Combined stat summary bar with color-coded roll tier
    let cur_load = state.player.current_equip_load();
    let max_load = state.player.max_equip_load();
    let roll_tier = state.player.roll_tier();
    let roll_fg = match roll_tier {
        RollTier::Fast => GOOD_FG,
        RollTier::Mid => Rgb::GOLD,
        RollTier::Fat => BAD_FG,
    };
    let stat_bar = format!(
        "HP:{:.0}/{:.0} FP:{:.0}/{:.0} LD:{:.1}/{:.0}[{}] DEF:{:.0}% PS:{:.0}",
        state.player.hp,
        state.player.max_hp,
        state.player.fp,
        state.player.max_fp,
        cur_load,
        max_load,
        roll_tier.label(),
        comb.phys_def * 100.0,
        state.player.max_poise,
    );
    put(term, bx + 2, by + 2, inner_w, &stat_bar, roll_fg, PANEL_BG, false);

    // Active loadout strip
    let load_bar = format!(
        "R:{} | L:{} | C:{}",
        state.player.active_right_hand_label(),
        if state.player.is_two_handing_weapon() {
            "2H Grip"
        } else {
            state.player.active_left_hand().label()
        },
        state.player.armor_loadout.cape.stats().name,
    );
    put(term, bx + 2, by + 3, inner_w, &load_bar, Rgb::PALE_FLAME, PANEL_BG, false);

    let list_top = by + 5;
    let inspector_sep = by + box_h - 5;
    let max_visible = inspector_sep.saturating_sub(list_top).max(3);
    let lh_opts = state.left_hand_inventory_options();
    let total_rows = match state.inv_tab {
        0 => state.player.unlocked_weapons.len() + 1,
        1 => lh_opts.len(),
        2..=6 => state.player.unlocked_armors.len(),
        7 => state.player.unlocked_capes.len(),
        8 => state.player.unlocked_spells.len(),
        9 => state.player.item_belt.slots.len(),
        10 => 0, // Status sheet renders directly
        11 => crate::game::state::SETTINGS_ROWS,
        _ => 0,
    };
    let cursor = if total_rows == 0 {
        0
    } else {
        state.inv_cursor.min(total_rows - 1)
    };
    let scroll = if cursor >= max_visible {
        cursor + 1 - max_visible
    } else {
        0
    };

    // Section divider with range / count indicator
    let sec_label = if state.inv_tab == 10 {
        format!(" CHARACTER STATUS - {} ", state.save_data.profile_name)
    } else if state.inv_tab == 11 {
        " GRAPHICS, CAMERA & PREVIEW SETTINGS ".to_string()
    } else if total_rows == 0 {
        format!(" {} (0 unlocked) ", tab_name)
    } else {
        let end_vis = (scroll + max_visible).min(total_rows);
        format!(" {} ({}-{} of {}) ", tab_name, scroll + 1, end_vis, total_rows)
    };
    let mut div_line = String::with_capacity(inner_w);
    div_line.push_str("--");
    div_line.push_str(&sec_label);
    while div_line.len() < inner_w {
        div_line.push('-');
    }
    put(term, bx + 2, by + 4, inner_w, &div_line, DIVIDER_FG, PANEL_BG, false);

    // Main content area: Status sheet (tab 10) vs Scrollable List (all other tabs)
    if state.inv_tab == 10 {
        let p = &state.player;
        let bosses_defeated = state.defeated_bosses.iter().filter(|&&b| b).count();
        let tombs_lit = state.discovered_tombs.iter().filter(|&&b| b).count();
        let chests_opened = state.opened_chests.iter().filter(|&&b| b).count();
        let shortcuts_open = state.unlocked_shortcuts.iter().filter(|&&b| b).count();
        let att_max = Player::calc_attunement_slots(p.mnd);
        let status_lines: [(&str, String, Rgb); 11] = [
            (
                "PROFILE ",
                format!("Lv.{}  {}  |  Ash: {}", p.level, p.zone.display_name(), p.ash),
                Rgb::GOLD,
            ),
            (
                "VITALS  ",
                format!(
                    "HP {:.0}/{:.0} | FP {:.0}/{:.0} | ST {:.0}/{:.0}",
                    p.hp, p.max_hp, p.fp, p.max_fp, p.stamina, p.max_stamina
                ),
                Rgb::PALE_FLAME,
            ),
            (
                "STATS 1 ",
                format!(
                    "VIG:{:<2}  MND:{:<2}  END:{:<2}  STR:{:<2}",
                    p.vit, p.mnd, p.end, p.str_stat
                ),
                Rgb::ASH,
            ),
            (
                "STATS 2 ",
                format!(
                    "DEX:{:<2}  INT:{:<2}  FTH:{:<2}  ARC:{:<2}",
                    p.dex, p.int, p.fth, p.arc
                ),
                Rgb::ASH,
            ),
            (
                "OFFENSE ",
                format!(
                    "R-Hand DMG:{:.0} | Attune:{}/{} | Shine:{:.0}%",
                    p.weapon_damage(p.active_weapon()),
                    p.attuned_spells.len(),
                    att_max,
                    comb.avg_shininess * 100.0
                ),
                ACCENT_FG,
            ),
            (
                "DEFENSE ",
                format!(
                    "Phys:{:.0}% | Elem:{:.0}% | Poise:{:.0} | Roll:{}",
                    comb.phys_def * 100.0,
                    comb.elem_def * 100.0,
                    p.max_poise,
                    roll_tier.label()
                ),
                roll_fg,
            ),
            (
                "UPGRADES",
                format!(
                    "Shards:{} | Large:{} | Chunks:{} | Slabs:{}",
                    p.black_iron_shards,
                    p.large_iron_shards,
                    p.black_iron_chunks,
                    p.pale_ash_slabs
                ),
                Rgb::EMBER,
            ),
            (
                "ARSENAL ",
                format!(
                    "Weapons:{} | Armors:{} | Capes:{} | Spells:{}",
                    p.unlocked_weapons.len(),
                    p.unlocked_armors.len(),
                    p.unlocked_capes.len(),
                    p.unlocked_spells.len()
                ),
                Rgb::ASH,
            ),
            (
                "WORLD 1 ",
                format!(
                    "Bosses:{}/{} | Tombs Lit:{}/{}",
                    bosses_defeated,
                    state.defeated_bosses.len(),
                    tombs_lit,
                    state.discovered_tombs.len()
                ),
                GOOD_FG,
            ),
            (
                "WORLD 2 ",
                format!(
                    "Chests:{}/{} | Shortcuts:{}/{}",
                    chests_opened,
                    state.opened_chests.len(),
                    shortcuts_open,
                    state.unlocked_shortcuts.len()
                ),
                GOOD_FG,
            ),
            (
                "TAVERNS ",
                format!(
                    "Inn Rooms Unlocked:{}/{}",
                    state.unlocked_tavern_rooms.iter().filter(|&&b| b).count(),
                    state.unlocked_tavern_rooms.len()
                ),
                Rgb::PALE_FLAME,
            ),
        ];
        for (i, (k, v, col)) in status_lines.iter().enumerate() {
            if i >= max_visible {
                break;
            }
            let row_str = format!("  {} {}", k, v);
            put(term, bx + 2, list_top + i, inner_w, &row_str, *col, PANEL_BG, i == 0);
        }
    } else if total_rows == 0 {
        put(
            term,
            bx + 2,
            list_top,
            inner_w,
            "   (None unlocked yet - explore dungeons & chests!)",
            Rgb::STONE,
            PANEL_BG,
            false,
        );
    } else {
        let has_scroll = total_rows > max_visible;
        let list_w = if has_scroll { inner_w.saturating_sub(2) } else { inner_w };

        for row in 0..max_visible {
            let idx = scroll + row;
            if idx >= total_rows {
                break;
            }
            let y = list_top + row;
            let sel = idx == cursor;
            let fg = if sel { Rgb::GOLD } else { Rgb::ASH };
            let bg = if sel { SELECT_BG } else { PANEL_BG };
            let prefix = if sel { "> " } else { "  " };

            if sel {
                term.fill_rect(bx + 2, y, list_w, 1, SELECT_BG);
            }

            let line = match state.inv_tab {
                0 => {
                    if idx == state.player.unlocked_weapons.len() {
                        let eq = if state.player.right_hand_unarmed { "[R1]" } else { "    " };
                        let fist_dmg = 12.0
                            + (state.player.str_stat as f32 * 1.15)
                            + (state.player.dex as f32 * 0.75);
                        format!(
                            "{}{} {:<18}  FIST DMG:{:>3.0} WT:0.0  GRD:{:.0}%",
                            prefix,
                            eq,
                            "Bare Fists",
                            fist_dmg,
                            crate::game::weapons::WeaponGuardStats::UNARMED.phys_block * 100.0
                        )
                    } else {
                        let wid = state.player.unlocked_weapons[idx];
                        let st = wid.stats();
                        let lvl = state.player.temper_levels[wid.index()];
                        let dmg = state.player.weapon_damage(wid);
                        let eq = if !state.player.right_hand_unarmed && wid == state.player.primary_weapon {
                            "[R1]"
                        } else if Some(wid) == state.player.secondary_weapon {
                            "[R2]"
                        } else {
                            "    "
                        };
                        let trick = if wid.is_trick_weapon() { "*" } else { " " };
                        format!(
                            "{}{} {:<18}{} +{:<2} DMG:{:>3.0} WT:{:<4.1} GRD:{:.0}%",
                            prefix,
                            eq,
                            st.name,
                            trick,
                            lvl,
                            dmg,
                            st.weight,
                            wid.guard_stats().phys_block * 100.0
                        )
                    }
                }
                1 => {
                    let eq_opt = lh_opts[idx];
                    let tag = if eq_opt == state.player.left_hand {
                        "[L1]"
                    } else if eq_opt == state.player.left_hand_alt {
                        "[L2]"
                    } else {
                        "    "
                    };
                    let kind_str = match eq_opt {
                        HandEquipment::Shield(s) => format!(
                            "SHD BLK:{:.0}% WT:{:.1}",
                            s.stats().phys_block * 100.0,
                            s.stats().weight
                        ),
                        HandEquipment::Catalyst(_) => "CAT +25% Magic".to_string(),
                        HandEquipment::Weapon(w) => format!(
                            "WPN DMG:{:.0} WT:{:.1}",
                            state.player.weapon_damage(w),
                            w.stats().weight
                        ),
                        HandEquipment::Empty => "UNARMED (0 WT)".to_string(),
                    };
                    format!("{}{} {:<20} {}", prefix, tag, eq_opt.label(), kind_str)
                }
                2..=6 => {
                    let slot = ArmorSlot::ALL[state.inv_tab - 2];
                    let aid = state.player.unlocked_armors[idx];
                    let st = aid.stats();
                    let eq = if state.player.armor_loadout.piece(slot) == aid {
                        "[EQ]"
                    } else {
                        "    "
                    };
                    format!(
                        "{}{} {:<19} DEF:{:>2.0}% SHN:{:>2.0}% WT:{:.1}",
                        prefix,
                        eq,
                        st.name,
                        st.phys_def * 100.0,
                        st.rt_shininess * 100.0,
                        st.weight * slot.weight_share()
                    )
                }
                7 => {
                    let cid = state.player.unlocked_capes[idx];
                    let cs = cid.stats();
                    let eq = if state.player.armor_loadout.cape == cid {
                        "[EQ]"
                    } else {
                        "    "
                    };
                    let glow = if cs.emits_light {
                        " [RT LIGHT]"
                    } else if cs.is_animated {
                        " [ANIM]"
                    } else {
                        ""
                    };
                    format!("{}{} [{}] {}{}", prefix, eq, cs.rarity, cs.name, glow)
                }
                8 => {
                    let sid = state.player.unlocked_spells[idx];
                    let ss = sid.stats();
                    let att = if state.player.attuned_spells.contains(&sid) {
                        "[ATT]"
                    } else {
                        "     "
                    };
                    format!(
                        "{}{} {:<19} {:<9} FP:{:.0}",
                        prefix,
                        att,
                        ss.name,
                        ss.school.label(),
                        ss.fp_cost
                    )
                }
                9 => {
                    let slot = state.player.item_belt.slots[idx];
                    let tag = if idx == state.player.item_belt.active_slot {
                        "[BELT]"
                    } else {
                        "      "
                    };
                    format!(
                        "{}{} {:<18} x{:<2} (Res:{})",
                        prefix,
                        tag,
                        slot.id.name(),
                        slot.carried,
                        slot.reserve
                    )
                }
                11 => match idx {
                    0 => format!("{}Ray Tracing Mode:    [ {} ]", prefix, rt_mode_str(state.rt_config.mode)),
                    1 => format!("{}Ray Tracing Quality: [ {} ]", prefix, rt_quality_str(state.rt_config.quality)),
                    2 => format!("{}ASCII Graphics:      [ {} ]", prefix, state.rt_config.ascii_style.label()),
                    3 => {
                        let lvl = state.save_data.resolution_level as usize;
                        let n = crate::engine::raytracer::RESOLUTION_PRESETS.len();
                        let lbl = crate::engine::raytracer::resolution_label(state.save_data.resolution_level);
                        format!("{}Render Resolution:   {} {}", prefix, slider_bar(lvl, n), lbl)
                    }
                    4 => {
                        let lvl = state.save_data.ui_scale_level as usize;
                        let n = crate::engine::raytracer::UI_SCALE_PRESETS.len();
                        let lbl = crate::engine::raytracer::ui_scale_label(state.save_data.ui_scale_level);
                        format!("{}UI Scale:            {} {}", prefix, slider_bar(lvl, n), lbl)
                    }
                    5 => format!("{}Camera View:         [ {} ]", prefix, state.camera.mode.as_str()),
                    6 => format!(
                        "{}Preview Turntable:   [ {} ]",
                        prefix,
                        if state.inv_auto_spin { "Auto-Spin ON" } else { "Static (Manual)" }
                    ),
                    7 => {
                        let pct = (state.audio.master_volume * 100.0).round() as u32;
                        let lbl = if state.audio.muted || pct == 0 {
                            "MUTED".to_string()
                        } else {
                            format!("{}%", pct)
                        };
                        format!("{}Master Audio Volume: [ {} ]", prefix, lbl)
                    }
                    8 => {
                        let lvl = state.save_data.render_distance_level;
                        let n = crate::game::world_stream::RENDER_DISTANCE_PRESETS.len();
                        let lbl = crate::game::world_stream::render_distance_label(lvl);
                        format!("{}Render Distance:     {} {}", prefix, slider_bar(lvl as usize, n), lbl)
                    }
                    9 => format!("{}Return to Main Menu  (saves your progress)", prefix),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            put(term, bx + 2, y, list_w, &line, fg, bg, sel);
        }

        // Right-edge scrollbar when list overflows
        if has_scroll {
            let sb_x = bx + 2 + inner_w - 1;
            let thumb_pos = (cursor * max_visible) / total_rows.max(1);
            for row in 0..max_visible {
                let ch = if row == thumb_pos { "#" } else { "|" };
                let col = if row == thumb_pos { Rgb::GOLD } else { DIVIDER_FG };
                term.draw_text(sb_x, list_top + row, ch, col, PANEL_BG, row == thumb_pos);
            }
        }
    }

    // Inspector divider line
    let sep_str: String = std::iter::repeat('-').take(inner_w).collect();
    put(term, bx + 2, inspector_sep, inner_w, &sep_str, DIVIDER_FG, PANEL_BG, false);

    // Live Comparison / Summary line (inspector_sep + 1)
    let (cmp_line, cmp_color) = match state.inv_tab {
        0 if cursor == state.player.unlocked_weapons.len() => {
            let cur_wt = if state.player.right_hand_unarmed {
                0.0
            } else {
                state.player.primary_weapon.stats().weight
            };
            let new_roll = compute_roll_tier((cur_load - cur_wt).max(0.0), max_load);
            (
                format!(
                    "UNARMED: Fast 3-hit Strike punches | WT: 0.0 | Roll: {}",
                    new_roll.label()
                ),
                ACCENT_FG,
            )
        }
        0 if cursor < state.player.unlocked_weapons.len() => {
            let wid = state.player.unlocked_weapons[cursor];
            let cur_w = state.player.primary_weapon;
            let new_dmg = state.player.weapon_damage(wid);
            let cur_dmg = state.player.weapon_damage(cur_w);
            let d_dmg = new_dmg - cur_dmg;
            let d_wt = wid.stats().weight - cur_w.stats().weight;
            let new_roll = compute_roll_tier((cur_load + d_wt).max(0.0), max_load);
            let meets = state.player.meets_weapon_requirements(wid);
            let col = if !meets {
                BAD_FG
            } else if d_dmg > 0.5 {
                GOOD_FG
            } else if d_dmg < -0.5 {
                BAD_FG
            } else {
                ACCENT_FG
            };
            let st = wid.stats();
            let req = format!(
                "Req S{} D{}{}",
                st.req_str,
                st.req_dex,
                if meets { "" } else { " (!)" }
            );
            (
                format!(
                    "CMP vs R1: DMG {:+.0} ({:.0}) | STR {} DEX {} | {} | +{}/{} | WT {:+.1} | Roll: {}",
                    d_dmg,
                    new_dmg,
                    st.str_scaling.label(),
                    st.dex_scaling.label(),
                    req,
                    state.player.temper_levels[wid.index()],
                    wid.max_temper(),
                    d_wt,
                    new_roll.label()
                ),
                col,
            )
        }
        1 if cursor < lh_opts.len() => {
            let sel_eq = lh_opts[cursor];
            let cur_wt = state.player.left_hand.weight();
            let new_wt = sel_eq.weight();
            let d_wt = new_wt - cur_wt;
            let new_roll = compute_roll_tier((cur_load + d_wt).max(0.0), max_load);
            (
                format!(
                    "CMP vs L1: WT {:+.1} ({:.1}) | Roll: {} -> {}",
                    d_wt,
                    new_wt,
                    roll_tier.label(),
                    new_roll.label()
                ),
                ACCENT_FG,
            )
        }
        2..=6 if cursor < state.player.unlocked_armors.len() => {
            let slot = ArmorSlot::ALL[state.inv_tab - 2];
            let aid = state.player.unlocked_armors[cursor];
            let cur_aid = state.player.armor_loadout.piece(slot);
            let d_def = (aid.stats().phys_def - cur_aid.stats().phys_def) * 100.0;
            let d_el = (aid.stats().elem_def - cur_aid.stats().elem_def) * 100.0;
            let d_wt = (aid.stats().weight - cur_aid.stats().weight) * slot.weight_share();
            let new_roll = compute_roll_tier((cur_load + d_wt).max(0.0), max_load);
            let col = if d_def > 0.5 {
                GOOD_FG
            } else if d_def < -0.5 {
                BAD_FG
            } else {
                ACCENT_FG
            };
            (
                format!(
                    "CMP vs {}: DEF {:+.0}% | EL {:+.0}% | WT {:+.1} | Roll:{}",
                    slot.label(),
                    d_def,
                    d_el,
                    d_wt,
                    new_roll.label()
                ),
                col,
            )
        }
        7 if cursor < state.player.unlocked_capes.len() => {
            let cs = state.player.unlocked_capes[cursor].stats();
            (
                format!("COSMETIC (0 WT) | Rarity: {} | {}", cs.rarity, cs.name),
                ACCENT_FG,
            )
        }
        8 if cursor < state.player.unlocked_spells.len() => {
            let ss = state.player.unlocked_spells[cursor].stats();
            let att_max = Player::calc_attunement_slots(state.player.mnd);
            let meets = state.player.int >= ss.req_int && state.player.fth >= ss.req_fth;
            let col = if meets { GOOD_FG } else { BAD_FG };
            (
                format!(
                    "REQ INT:{} FTH:{} ({}) | Slots: {}/{}",
                    ss.req_int,
                    ss.req_fth,
                    if meets { "OK" } else { "LOW STAT" },
                    state.player.attuned_spells.len(),
                    att_max
                ),
                col,
            )
        }
        9 if cursor < state.player.item_belt.slots.len() => {
            let slot = state.player.item_belt.slots[cursor];
            let spec = slot.id.spec();
            (
                format!(
                    "Carried:{}/{} | Reserve:{}/{} | Refill at Tomb:{}",
                    slot.carried,
                    spec.carry_cap,
                    slot.reserve,
                    spec.reserve_cap,
                    if spec.refills_base_on_tomb_rest || spec.refills_from_reserve_on_tomb_rest {
                        "Yes"
                    } else {
                        "No"
                    }
                ),
                ACCENT_FG,
            )
        }
        10 => (
            format!(
                "Last Note: {}",
                if state.last_interaction_message.is_empty() {
                    "Rest at Iron Spike Tombs to Ascend or Temper gear."
                } else {
                    &state.last_interaction_message
                }
            ),
            ACCENT_FG,
        ),
        11 => (
            "Press [Enter/Space] to cycle forward, [R] to cycle back. [A/D] switches tabs!".to_string(),
            GOOD_FG,
        ),
        _ => (state.last_interaction_message.clone(), ACCENT_FG),
    };
    put(term, bx + 2, inspector_sep + 1, inner_w, &cmp_line, cmp_color, PANEL_BG, false);

    // Selected entry detail / lore line (by + box_h - 3)
    let detail = match state.inv_tab {
        0 if cursor == state.player.unlocked_weapons.len() => {
            "Bare-knuckle brawling: fast 3-hit Strike punches, heavy uppercut, zero equip load.".to_string()
        }
        0 if cursor < state.player.unlocked_weapons.len() => {
            let st = state.player.unlocked_weapons[cursor].stats();
            if let Some(tf) = st.trick_form {
                format!(
                    "TRICK [T]: {} -> {} | ART: {}",
                    st.name,
                    tf.transformed_name,
                    st.weapon_art.map_or("-", |a| a.name)
                )
            } else {
                format!("ART [U]: {} - {}", st.weapon_art.map_or("-", |a| a.name), st.lore)
            }
        }
        1 if cursor < lh_opts.len() => match lh_opts[cursor] {
            HandEquipment::Shield(s) => format!("BASH [H]: {} - {}", s.stats().name, s.stats().lore),
            HandEquipment::Weapon(w) => format!("DUAL-WIELD [H]: Powerstance with {}!", w.stats().name),
            HandEquipment::Catalyst(c) => format!("CATALYST: {} boosts all spells by +25%.", c.name()),
            HandEquipment::Empty => "Bare left fist for light weight.".to_string(),
        },
        2..=6 if cursor < state.player.unlocked_armors.len() => {
            let st = state.player.unlocked_armors[cursor].stats();
            format!("{} ({}) - {}", st.shine_label, st.class.label(), st.lore)
        }
        7 if cursor < state.player.unlocked_capes.len() => {
            let cs = state.player.unlocked_capes[cursor].stats();
            cs.lore.to_string()
        }
        8 if cursor < state.player.unlocked_spells.len() => {
            let ss = state.player.unlocked_spells[cursor].stats();
            ss.lore.to_string()
        }
        9 if cursor < state.player.item_belt.slots.len() => {
            state.player.item_belt.slots[cursor].id.description().to_string()
        }
        10 => "Use [A/D] or [Left/Right] or [1/2] or [Tab] to browse Equipment, Items & Settings.".to_string(),
        11 => match cursor {
            0 => "Switches live GPU/CPU Ray Tracing mode (Off / Hybrid / Full).".to_string(),
            1 => "Adjusts Ray Tracing sample quality (Low / Medium / High).".to_string(),
            2 => state.rt_config.ascii_style.description().to_string(),
            3 => "3D detail only (Enter: finer / R: coarser, also +/- keys). Text size is UI Scale.".to_string(),
            4 => "HUD & menu text size (Enter: bigger / R: smaller). Does not change 3D detail.".to_string(),
            5 => "Switches between Third-Person orbital and First-Person camera.".to_string(),
            6 => "Toggles automatic 360-degree turntable spin in the 3D preview.".to_string(),
            7 => "Adjusts Master Procedural 3D Audio volume (MUTED to 100%).".to_string(),
            8 => "How far the world is drawn. Farther tiles unload automatically (Enter: farther / R: nearer).".to_string(),
            9 => "Enter: save and go back to the title screen (Continue resumes here).".to_string(),
            _ => String::new(),
        },
        _ => state.last_interaction_message.clone(),
    };
    put(term, bx + 2, by + box_h - 3, inner_w, &detail, Rgb::EMBER, PANEL_BG, false);

    // Context-sensitive footer hint (by + box_h - 2)
    let hint = match state.inv_tab {
        0 | 1 => "A/D:Tab | W/S:Pick | Enter:Equip | R:Alt Slot | V:Flip | Esc:Close",
        2..=6 => "A/D:Tab | W/S:Pick | Enter:Equip Piece | R:Full Set | V:Flip | Esc:Close",
        7 => "A/D:Tab | W/S:Pick | Enter:Equip Cape | V:Flip | T:Spin | Esc:Close",
        8 => "A/D:Tab | W/S:Pick | Enter:Attune/Remove | Esc:Close",
        9 => "A/D:Tab | W/S:Pick | Enter:Set Active Belt Item | Esc:Close",
        10 => "A/D or 1/2:Tab | V:Flip Preview | T:Spin | Esc:Close",
        11 => "A/D:Tab | W/S:Pick | Enter:Next Val | R:Prev Val | Esc:Close",
        _ => "A/D:Tab | W/S:Pick | Enter:Select | Esc:Close",
    };
    put(term, bx + 2, by + box_h - 2, inner_w, hint, Rgb::STONE, PANEL_BG, false);
}

fn draw_npc_dialogue_menu(state: &GameState, term: &mut TerminalBuffer) {
    let Some(nid) = state.active_npc_idx else {
        return;
    };
    let Some(npc) = state.world.npcs.get(nid) else {
        return;
    };
    let w = term.width;
    let h = term.height;
    let box_w = 82usize.min(w.saturating_sub(4));
    let box_h = 24usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;

    term.dim_rect(0, 0, w, h, 0.45);
    let title = format!("{} - {}", npc.name.to_uppercase(), npc.title);
    term.draw_box(bx, by, box_w, box_h, npc.cloak_color, PANEL_BG, Some(&title));

    let stage = state.quest_stages.get(nid).copied().unwrap_or(0);
    let speech = match stage {
        0 | 1 => npc.dialogue_intro,
        2 => npc.dialogue_mid,
        _ => npc.dialogue_done,
    };
    let max_chars = box_w.saturating_sub(6);
    let quoted = format!("\"{}\"", speech);
    let lines = wrap_words(&quoted, max_chars);
    let shown = lines.len().min(2);
    for (i, line) in lines.iter().take(shown).enumerate() {
        let mut text = line.clone();
        if i + 1 == shown && lines.len() > shown {
            // Speech longer than two lines: end on an ellipsis instead of cutting a word.
            text = text.chars().take(max_chars.saturating_sub(3)).collect::<String>() + "...";
        }
        term.draw_text(bx + 3, by + 2 + i, &text, Rgb::FLASH_WHITE, PANEL_BG, false);
    }

    let header = format!(
        "QUEST: {} [Stage {}/3]  |  YOUR ASH: {}",
        npc.quest_name, stage, state.player.ash
    );
    let hclip: String = header.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + 5, &hclip, Rgb::GOLD, PANEL_BG, true);

    let total_rows = npc.offers.len() + 2;
    let cursor = state.npc_cursor.min(total_rows.saturating_sub(1));
    let list_top = by + 7;
    let max_vis = box_h.saturating_sub(11).max(4);
    let scroll = if cursor >= max_vis { cursor + 1 - max_vis } else { 0 };

    for row in 0..max_vis {
        let idx = scroll + row;
        if idx >= total_rows {
            break;
        }
        let y = list_top + row;
        let sel = idx == cursor;
        let fg = if sel { Rgb::GOLD } else { Rgb::ASH };
        let bg = if sel { SELECT_BG } else { PANEL_BG };
        let prefix = if sel { ">> " } else { "   " };
        let txt = if idx == 0 {
            let act = match stage {
                0 => "Accept Quest & Claim Starter Aid",
                1 | 2 => "Check Quest Progress / Claim Milestone Reward",
                _ => "Quest Completed (Stage 3/3)",
            };
            format!("{}[QUEST] {}", prefix, act)
        } else if idx <= npc.offers.len() {
            let o = npc.offers[idx - 1];
            let afford = if state.player.ash >= o.cost_ash { "BUY" } else { "LOW ASH" };
            format!("{}[SHOP]  {:<34} {:>5} Ash [{}]", prefix, o.label, o.cost_ash, afford)
        } else {
            format!("{}Leave {}", prefix, npc.name)
        };
        let clip: String = txt.chars().take(box_w.saturating_sub(4)).collect();
        term.draw_text(bx + 2, y, &clip, fg, bg, sel);
    }

    let msg = if !state.last_interaction_message.is_empty() {
        state.last_interaction_message.as_str()
    } else {
        npc.quest_hint
    };
    let mclip: String = msg.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + box_h - 3, &mclip, Rgb::EMBER, PANEL_BG, false);

    let hint = "Up/Down: Select | [A]/Enter: Quest or Purchase | [B]/Esc: Leave";
    let hint_c: String = hint.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + box_h - 2, &hint_c, Rgb::STONE, PANEL_BG, false);
}

fn draw_death_overlay(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    term.dim_rect(0, 0, w, h, 0.30);
    let cy = h / 2;
    term.fill_rect(0, cy.saturating_sub(2), w, 6, Rgb::new(18, 4, 6));
    term.draw_centered_text(cy.saturating_sub(1), "Y O U   D I E D", Rgb::BLOOD, Rgb::new(18, 4, 6), true);
    let sub = if let Some(bs) = state.player.bloodstain {
        format!("Bloodstain left behind ({} Ash). Press [A] / Enter to awaken at Last Spike Tomb.", bs.ash_amount)
    } else {
        "Press [A] / Enter to awaken at Last Spike Tomb.".to_string()
    };
    term.draw_centered_text(cy + 1, &sub, Rgb::ASH, Rgb::new(18, 4, 6), false);
}

fn draw_victory_overlay(_state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    term.dim_rect(0, 0, w, h, 0.45);
    let cy = h / 2;
    term.fill_rect(0, cy.saturating_sub(2), w, 6, Rgb::new(18, 16, 8));
    term.draw_centered_text(
        cy.saturating_sub(1),
        "H E I R   O F   A S H   V A N Q U I S H E D",
        Rgb::GOLD,
        Rgb::new(18, 16, 8),
        true,
    );
    term.draw_centered_text(
        cy + 1,
        "VICTORY - Greatsword of the Pale Flame acquired. Press [A] / Enter to continue.",
        Rgb::FLASH_WHITE,
        Rgb::new(18, 16, 8),
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::menu_capture::{fresh, scenes, settle};

    /// Finds every box drawn with `draw_box` and checks that no text spilled over its borders.
    /// Returns how many boxes were found.
    fn assert_boxes_intact(t: &TerminalBuffer, ctx: &str) -> usize {
        let (w, h) = (t.width, t.height);
        let at = |x: usize, y: usize| t.back[y * w + x].ch;
        let mut boxes = 0;
        for y in 0..h.saturating_sub(2) {
            for x in 0..w.saturating_sub(2) {
                if at(x, y) != '+' || at(x, y + 1) != '|' {
                    continue;
                }
                // Walk down the left border to the bottom-left corner.
                let mut y1 = y + 1;
                while y1 < h && at(x, y1) == '|' {
                    y1 += 1;
                }
                if y1 >= h || at(x, y1) != '+' || at(x + 1, y1) != '-' {
                    continue; // not a top-left corner
                }
                // The bottom edge never carries a title: follow it to the bottom-right corner.
                let mut x1 = x + 1;
                while x1 < w && at(x1, y1) == '-' {
                    x1 += 1;
                }
                assert!(x1 < w && at(x1, y1) == '+', "{}: bottom edge of box at ({}, {}) is broken", ctx, x, y);
                assert_eq!(at(x1, y), '+', "{}: top-right corner of box at ({}, {}) overwritten", ctx, x, y);
                for yy in (y + 1)..y1 {
                    assert_eq!(
                        at(x1, yy),
                        '|',
                        "{}: text spilled over the right border of box at ({}, {}) on row {}",
                        ctx,
                        x,
                        y,
                        yy
                    );
                }
                boxes += 1;
            }
        }
        boxes
    }

    fn overlays_only(st: &GameState, w: usize, h: usize) -> TerminalBuffer {
        let mut t = TerminalBuffer::new(w, h);
        draw_overlays(st, &mut t);
        t
    }

    const SIZES: [(usize, usize); 5] = [(80, 24), (100, 30), (120, 40), (180, 54), (240, 67)];

    #[test]
    fn no_menu_text_spills_over_its_panel_at_any_screen_size() {
        for (name, setup) in scenes() {
            let mut st = fresh(&format!("spill_{}", name));
            setup(&mut st);
            settle(&mut st, 6);
            for (w, h) in SIZES {
                let t = overlays_only(&st, w, h);
                let found = assert_boxes_intact(&t, &format!("{} {}x{}", name, w, h));
                if !matches!(name, "dead" | "victory" | "playing") {
                    assert!(found >= 1, "{} {}x{}: no panel found", name, w, h);
                }
            }
        }
    }

    #[test]
    fn every_tab_cursor_and_class_fits_its_panel() {
        let mut st = fresh("spill_variants");
        st.app_state = AppState::Inventory;
        settle(&mut st, 4);
        for tab in 0..GameState::INV_TABS.len() {
            st.inv_tab = tab;
            for (w, h) in SIZES {
                let t = overlays_only(&st, w, h);
                assert_boxes_intact(&t, &format!("inventory tab {} {}x{}", tab, w, h));
                // The active tab label is always visible, even on narrow screens.
                let row: String = (0..w).map(|x| t.back[w + x].ch).collect::<String>();
                let row_all: String = (0..h)
                    .map(|y| (0..w).map(|x| t.back[y * w + x].ch).collect::<String>())
                    .collect::<Vec<_>>()
                    .join("\n");
                let label = format!("[{}]", GameState::INV_TABS[tab]);
                assert!(
                    row.contains(&label) || row_all.contains(&label),
                    "inventory {}x{}: active tab {} not visible",
                    w,
                    h,
                    label
                );
            }
        }

        let mut st = fresh("spill_tomb");
        st.app_state = AppState::Playing;
        st.begin_spike_tomb_ritual(0);
        st.complete_spike_tomb_slam(0);
        st.app_state = AppState::SpikeTombMenu;
        for cursor in 0..7 {
            st.tomb_menu_cursor = cursor;
            for (w, h) in SIZES {
                assert_boxes_intact(&overlays_only(&st, w, h), &format!("tomb row {} {}x{}", cursor, w, h));
            }
        }

        let mut st = fresh("spill_npc");
        for npc in 0..st.world.npcs.len() {
            st.active_npc_idx = Some(npc);
            st.app_state = AppState::NpcDialogue;
            for (w, h) in SIZES {
                assert_boxes_intact(&overlays_only(&st, w, h), &format!("npc {} {}x{}", npc, w, h));
            }
        }

        let mut st = fresh("spill_classes");
        st.begin_character_creation(0);
        for class in 0..crate::game::classes::CharacterClass::ALL.len() {
            st.create_class_idx = class;
            st.create_name = "ABCDEFGHIJKLMNOP".to_string();
            settle(&mut st, 1);
            for (w, h) in SIZES {
                assert_boxes_intact(&overlays_only(&st, w, h), &format!("creation class {} {}x{}", class, w, h));
            }
        }
    }

    #[test]
    fn character_creation_previews_the_selected_class_on_the_open_left_half() {
        use crate::game::shields::HandEquipment;
        let mut st = fresh("creation_preview");
        st.begin_character_creation(0);
        for class in 0..crate::game::classes::CharacterClass::ALL.len() {
            st.create_class_idx = class;
            settle(&mut st, 2);
            let (idx, p) = st.creation_preview.as_ref().expect("preview built");
            assert_eq!(*idx, class);
            let spec = crate::game::classes::CharacterClass::from_index(class).spec();
            assert_eq!(p.primary_weapon, spec.primary_weapon, "preview carries the class weapon");
            let pos = p.pos;
            let mut t = TerminalBuffer::new(180, 54);
            let _ = st.render_3d(&mut t);
            let (sx, sy, _) = st
                .renderer
                .project_world_point(pos + glam::Vec3::Y * 1.0)
                .expect("character in front of the camera");
            assert!(sx < 180 * 42 / 100, "class {}: character at x={} is hidden behind the panel", class, sx);
            assert!(sy > 5 && sy < 50);
        }
        // Different classes really change the loadout shown.
        st.create_class_idx = 2; // Ashen Pyromancer: catalyst in hand
        settle(&mut st, 1);
        let pyro_left = st.creation_preview.as_ref().unwrap().1.left_hand;
        assert!(matches!(pyro_left, HandEquipment::Catalyst(_)));
    }

    #[test]
    fn inventory_preview_keeps_the_character_clear_of_the_wardrobe_panel() {
        let mut st = fresh("inventory_preview");
        st.app_state = AppState::Inventory;
        settle(&mut st, 4);
        let mut t = TerminalBuffer::new(180, 54);
        let _ = st.render_3d(&mut t);
        let (sx, _, _) = st
            .renderer
            .project_world_point(st.player.pos + glam::Vec3::Y)
            .expect("player in front of the camera");
        assert!(sx < 180 * 42 / 100, "inventory character at x={} sits under the panel", sx);
    }

    #[test]
    fn settings_tab_never_traps_navigation_and_cycles_options_with_confirm() {
        use crate::engine::input::FrameInput;
        let mut st = fresh("inv_settings_nav");
        st.app_state = AppState::Inventory;
        st.inv_tab = GameState::INV_TABS.len() - 1; // SETTINGS tab
        st.inv_cursor = 0;

        let init_mode = st.rt_config.mode;
        let mut confirm = FrameInput::default();
        confirm.confirm = true;
        st.step_simulation(1.0 / 60.0, &confirm, None);
        assert_ne!(st.rt_config.mode, init_mode, "Enter/confirm should cycle RT mode");
        assert_eq!(st.inv_tab, GameState::INV_TABS.len() - 1, "Confirm must stay on SETTINGS tab");

        // Pressing nav_left (A / Left) must leave SETTINGS cleanly instead of trapping the player!
        let mut left = FrameInput::default();
        left.nav_left = true;
        st.step_simulation(1.0 / 60.0, &left, None);
        assert_eq!(st.inv_tab, GameState::INV_TABS.len() - 2, "nav_left must leave SETTINGS tab");

        // Pressing nav_right (D / Right) enters SETTINGS, and pressing nav_right again wraps to tab 0!
        let mut right = FrameInput::default();
        right.nav_right = true;
        st.step_simulation(1.0 / 60.0, &right, None);
        assert_eq!(st.inv_tab, GameState::INV_TABS.len() - 1);
        st.step_simulation(1.0 / 60.0, &right, None);
        assert_eq!(st.inv_tab, 0, "nav_right from SETTINGS must wrap cleanly to R-HAND");

        // Verify all 4 ASCII graphics styles cycle cleanly and produce distinct 3D rendered frames
        use crate::engine::raytracer::AsciiStyle;
        st.inv_tab = GameState::INV_TABS.len() - 1;
        st.inv_cursor = 2;
        let mut frame_sigs = std::collections::HashSet::new();
        for expected in AsciiStyle::ALL {
            assert_eq!(st.rt_config.ascii_style, expected);
            let mut t = TerminalBuffer::new(80, 24);
            let _ = st.render_3d(&mut t);
            let sig: u64 = t
                .back
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    (i as u64 + 1)
                        .wrapping_mul((c.ch as u64) * 31 + (c.fg.r as u64) * 7 + (c.bg.g as u64) * 13)
                })
                .fold(0u64, |acc, v| acc.wrapping_add(v));
            assert!(
                frame_sigs.insert(sig),
                "ASCII style {:?} should produce visually distinct rendered output",
                expected
            );
            st.step_simulation(1.0 / 60.0, &confirm, None);
        }
        assert_eq!(st.rt_config.ascii_style, AsciiStyle::Classic, "4 confirm presses should wrap back to Classic");
    }
}
