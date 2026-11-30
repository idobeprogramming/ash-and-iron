//! 100% English gamepad-navigable ASCII menus:
//! 3D Title Screen, Iron Spike Tomb Menu (Ascend / Temper / Tomb Warp / Emerge),
//! Inventory & Ray Tracing settings, Death, and Victory overlays.

use crate::engine::raytracer::{RtMode, RtQuality};
use crate::engine::terminal::{Rgb, TerminalBuffer};
use crate::game::state::{AppState, GameState};
use crate::game::weapons::{temper_cost, MAX_TEMPER_LEVEL};

const PANEL_BG: Rgb = Rgb::new(12, 10, 14);
const SELECT_BG: Rgb = Rgb::new(42, 18, 22);

pub fn draw_overlays(state: &GameState, term: &mut TerminalBuffer) {
    match state.app_state {
        AppState::Title => draw_title_screen(state, term),
        AppState::ProfileSelect => draw_profile_select(state, term),
        AppState::CharacterCreation => draw_character_creation(state, term),
        AppState::SpikeTombAnim => draw_tomb_ritual_overlay(state, term),
        AppState::SpikeTombMenu => draw_spike_tomb_menu(state, term),
        AppState::Inventory => draw_inventory_menu(state, term),
        AppState::Dead => draw_death_overlay(state, term),
        AppState::Victory => draw_victory_overlay(state, term),
        AppState::Playing => {}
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
    let box_w = 64usize.min(w.saturating_sub(4));
    let box_h = 18usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;

    term.dim_rect(0, 0, w, h, 0.55);
    term.draw_box(bx, by, box_w, box_h, Rgb::RUST, PANEL_BG, Some("ASH & IRON"));

    let logo = [
        "    ___   _____ __  __   ___     ________  ____  _   __",
        "   /   | / ___// / / /  ( _ )   /  _/ __ \\/ __ \\/ | / /",
        "  / /| | \\__ \\/ /_/ /  / __ \\/\\ / // /_/ / / / /  |/ / ",
        " / ___ |___/ / __  /  / /_/  <// // _, _/ /_/ / /|  /  ",
        "/_/  |_/____/_/ /_/   \\____/\\/___/_/ |_|\\____/_/ |_/   ",
    ];
    for (i, line) in logo.iter().enumerate() {
        if by + 1 + i < by + box_h - 1 {
            term.draw_centered_text(by + 1 + i, line, Rgb::EMBER, PANEL_BG, true);
        }
    }
    term.draw_centered_text(
        by + 7,
        "3D RAY-TRACED ASCII SOULS-LIKE  |  GAMEPAD & KEYBOARD",
        Rgb::ASH,
        PANEL_BG,
        false,
    );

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
        let line = format!("{}{}", prefix, opt);
        let fg = if selected { Rgb::GOLD } else { Rgb::ASH };
        let bg = if selected { SELECT_BG } else { PANEL_BG };
        term.draw_text(bx + 4, y, &line, fg, bg, selected);
    }

    let hint = "AUTO-SAVE ONLY (No Manual Save) | Arrows/D-Pad: Nav | Enter/[A]: Select";
    if by + box_h >= 2 {
        term.draw_centered_text(by + box_h - 2, hint, Rgb::STONE, PANEL_BG, false);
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
                .map(|z| z.code_name())
                .unwrap_or("AshenSanctuary");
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
    term.draw_text(bx + 2, by + box_h - 2, hint, Rgb::STONE, PANEL_BG, false);
}

fn draw_character_creation(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    let box_w = 78usize.min(w.saturating_sub(2));
    let box_h = 22usize.min(h.saturating_sub(2));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;

    term.dim_rect(0, 0, w, h, 0.50);
    let title = format!("CHARACTER CREATION - PROFILE SLOT {}", state.create_slot + 1);
    term.draw_box(bx, by, box_w, box_h, Rgb::EMBER, PANEL_BG, Some(&title));

    let class = crate::game::classes::CharacterClass::from_index(state.create_class_idx);
    let s = class.spec();

    let name_line = format!("Profile Name (Type ASCII): [ {}_ ]", state.create_name);
    term.draw_text(bx + 3, by + 2, &name_line, Rgb::GOLD, PANEL_BG, true);

    let class_line = format!(
        "Starting Class:  < {} >   (Starting Soul Level {})",
        s.name, s.start_level
    );
    term.draw_text(bx + 3, by + 4, &class_line, Rgb::FLASH_WHITE, SELECT_BG, true);
    let sub_clip: String = s.subtitle.chars().take(box_w.saturating_sub(6)).collect();
    term.draw_text(bx + 3, by + 5, &sub_clip, Rgb::ASH, PANEL_BG, false);

    let stat_a = format!(
        "VIG: {:<2} (HP {:.0})   MND: {:<2} (FP {:.0})   END: {:<2} (STM {:.0})   STR: {:<2}",
        s.vig,
        crate::game::player::Player::calc_max_hp(s.vig),
        s.mnd,
        crate::game::player::Player::calc_max_fp(s.mnd),
        s.end,
        crate::game::player::Player::calc_max_stamina(s.end),
        s.str_stat
    );
    let stat_b = format!(
        "DEX: {:<2}             INT: {:<2}            FTH: {:<2}             LCK: {:<2} (Disc {})",
        s.dex,
        s.int,
        s.fth,
        s.lck,
        100 + s.lck.saturating_sub(10) * 8
    );
    term.draw_text(bx + 3, by + 7, &stat_a, Rgb::PALE_FLAME, PANEL_BG, false);
    term.draw_text(bx + 3, by + 8, &stat_b, Rgb::PALE_FLAME, PANEL_BG, false);

    let gear_a = format!(
        "Starting Weapons: {} / {}",
        s.primary_weapon.stats().name,
        s.secondary_weapon.stats().name
    );
    let gear_b = format!(
        "Starting Offhand: {}   |   Starting Spell: {}",
        s.start_shield_hint, s.start_spell_hint
    );
    let gear_c = "Starting Armor: Tattered Shroud (Discover higher-tier armor & capes in the world)";
    term.draw_text(bx + 3, by + 10, &gear_a, Rgb::GOLD, PANEL_BG, false);
    term.draw_text(bx + 3, by + 11, &gear_b, Rgb::ASH, PANEL_BG, false);
    term.draw_text(bx + 3, by + 12, gear_c, Rgb::STONE, PANEL_BG, false);

    // Compact class carousel bar
    let mut bar = String::from("Classes: ");
    for (idx, c) in crate::game::classes::CharacterClass::ALL.iter().enumerate() {
        if idx == state.create_class_idx {
            bar.push_str(&format!("[{}] ", c.spec().name));
        } else {
            bar.push_str(&format!("{} ", c.spec().name.split_whitespace().next().unwrap_or("")));
        }
    }
    let bar_clip: String = bar.chars().take(box_w.saturating_sub(6)).collect();
    term.draw_text(bx + 3, by + 15, &bar_clip, Rgb::EMBER, PANEL_BG, false);

    let hint = "Left/Right: Cycle Class | Type: Name | Enter/[A]: Awaken in Pantheon | Esc/[B]: Back";
    let hclip: String = hint.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + box_h - 2, &hclip, Rgb::STONE, PANEL_BG, false);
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
    let temper_line = if let Some(cost) = temper_cost(w_lvl) {
        format!(
            "Temper Weapon    < {} +{} > ({} {}, {} Ash)",
            chosen_w.stats().name,
            w_lvl,
            cost.shards,
            cost.material.label(),
            cost.ash
        )
    } else {
        format!("Temper Weapon    < {} +{} > (MAX +{})", chosen_w.stats().name, w_lvl, MAX_TEMPER_LEVEL)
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

    if !state.last_interaction_message.is_empty() {
        term.draw_text(
            bx + 2,
            by + box_h - 3,
            &state.last_interaction_message,
            Rgb::EMBER,
            PANEL_BG,
            true,
        );
    }

    let hint = "Up/Down: Option | Left/Right: Cycle Target | [A]/Enter: Confirm | [B]/Esc: Emerge";
    term.draw_text(bx + 2, by + box_h - 2, hint, Rgb::STONE, PANEL_BG, false);
}

fn draw_inventory_menu(state: &GameState, term: &mut TerminalBuffer) {
    let w = term.width;
    let h = term.height;
    let box_w = 76usize.min(w.saturating_sub(4));
    let box_h = 24usize.min(h.saturating_sub(4));
    let bx = w.saturating_sub(box_w) / 2;
    let by = h.saturating_sub(box_h) / 2;

    term.dim_rect(0, 0, w, h, 0.45);
    term.draw_box(
        bx,
        by,
        box_w,
        box_h,
        Rgb::IRON,
        PANEL_BG,
        Some("INVENTORY, ARMOR & RAY TRACING"),
    );

    let eq_armor = state.player.equipped_armor.stats();
    let cur_load = state.player.current_equip_load();
    let max_load = state.player.max_equip_load();
    let roll_tier = state.player.roll_tier();
    let header = format!(
        "LOAD: {:.1}/{:.1} [{} ROLL] | DEF {:.0}% | POISE {:.0} | ARM: {}",
        cur_load,
        max_load,
        roll_tier.label(),
        eq_armor.phys_def * 100.0,
        state.player.max_poise,
        eq_armor.name
    );
    let header_clipped: String = header.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + 1, &header_clipped, Rgb::GOLD, PANEL_BG, true);

    let max_visible = box_h.saturating_sub(7);
    let weapon_count = state.player.unlocked_weapons.len();
    let armor_count = state.player.unlocked_armors.len();
    let rt_start = weapon_count + armor_count;
    let total_rows = rt_start + 2;
    let cursor = state.inv_cursor.min(total_rows.saturating_sub(1));
    let scroll = if cursor >= max_visible {
        cursor + 1 - max_visible
    } else {
        0
    };

    for row in 0..max_visible {
        let idx = scroll + row;
        if idx >= total_rows {
            break;
        }
        let y = by + 3 + row;
        let sel = idx == cursor;
        let fg = if sel { Rgb::GOLD } else { Rgb::ASH };
        let bg = if sel { SELECT_BG } else { PANEL_BG };
        let prefix = if sel { ">> " } else { "   " };

        if idx < weapon_count {
            let wid = state.player.unlocked_weapons[idx];
            let stats = wid.stats();
            let lvl = state.player.temper_levels[wid.index()];
            let dmg = state.player.weapon_damage(wid);
            let eq = if wid == state.player.primary_weapon {
                "[P]"
            } else if Some(wid) == state.player.secondary_weapon {
                "[S]"
            } else {
                "   "
            };
            let boss_tag = if wid.is_boss_weapon() { "*" } else { " " };
            let line = format!(
                "{}{} {}{:<24} +{} | DMG {:>5.1} | WT {:>4.1}",
                prefix, eq, boss_tag, stats.name, lvl, dmg, stats.weight
            );
            let clipped: String = line.chars().take(box_w.saturating_sub(4)).collect();
            term.draw_text(bx + 2, y, &clipped, fg, bg, sel);
        } else if idx < rt_start {
            let aid = state.player.unlocked_armors[idx - weapon_count];
            let st = aid.stats();
            let eq = if aid == state.player.equipped_armor {
                "[E]"
            } else {
                "   "
            };
            let line = format!(
                "{}{} ARM {:<22} | DEF {:>2.0}% | EL {:>2.0}% | PS {:>2.0} | WT {:>4.1}",
                prefix,
                eq,
                st.name,
                st.phys_def * 100.0,
                st.elem_def * 100.0,
                st.poise_bonus,
                st.weight
            );
            let clipped: String = line.chars().take(box_w.saturating_sub(4)).collect();
            let arm_fg = if sel { Rgb::GOLD } else { Rgb::IRON };
            term.draw_text(bx + 2, y, &clipped, arm_fg, bg, sel);
        } else if idx == rt_start {
            let line = format!(
                "{}Ray Tracing Mode:    < {} >",
                prefix,
                rt_mode_str(state.rt_config.mode)
            );
            let clipped: String = line.chars().take(box_w.saturating_sub(4)).collect();
            term.draw_text(bx + 2, y, &clipped, Rgb::PALE_FLAME, bg, sel);
        } else {
            let line = format!(
                "{}Ray Tracing Quality: < {} >",
                prefix,
                rt_quality_str(state.rt_config.quality)
            );
            let clipped: String = line.chars().take(box_w.saturating_sub(4)).collect();
            term.draw_text(bx + 2, y, &clipped, Rgb::PALE_FLAME, bg, sel);
        }
    }

    // Selected weapon or armor lore / stats detail
    let detail = if cursor < weapon_count {
        let wid = state.player.unlocked_weapons[cursor];
        let st = wid.stats();
        if let Some(art) = st.weapon_art {
            format!("WEAPON ART [LT]: {} - {}", art.name, art.description)
        } else {
            format!("{} ({}) - {}", st.category.label(), st.name, st.lore)
        }
    } else if cursor < rt_start {
        let aid = state.player.unlocked_armors[cursor - weapon_count];
        let st = aid.stats();
        format!(
            "{} Armor (Bleed Res {:.0}%) - {}",
            st.class.label(),
            st.bleed_res * 100.0,
            st.lore
        )
    } else {
        "Left/Right: Adjust Ray Tracing preset cleanly at runtime.".to_string()
    };
    let clipped: String = detail.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + box_h - 3, &clipped, Rgb::EMBER, PANEL_BG, false);

    let hint = "[A]/Enter: Equip Primary or Armor | Right: Secondary/Cycle | [B]/Esc: Close";
    let hint_clipped: String = hint.chars().take(box_w.saturating_sub(4)).collect();
    term.draw_text(bx + 2, by + box_h - 2, &hint_clipped, Rgb::STONE, PANEL_BG, false);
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
