//! Debug / cheat menu (F1 or backtick in game): teleport, give gear, levels & toggles for testing.
//!
//! While open the game is paused. W/S pick, A/D switch tab, Enter apply, R apply x10 (stats,
//! Ash, items), F1/Esc close.

use crate::engine::input::FrameInput;
use crate::game::armors::{ArmorId, CapeId};
use crate::game::combat::{apply_damage_to_enemy, CombatOutcomes};
use crate::game::items::ItemId;
use crate::game::loot::LootReward;
use crate::game::magic::SpellId;
use crate::game::player::{Player, PlayerAction, PlayerClimbState};
use crate::game::shields::{CatalystId, HandEquipment, ShieldId};
use crate::game::state::{AppState, GameState};
use crate::game::weapons::{DamageType, ElementKind, WeaponId, MAX_TEMPER_LEVEL};
use crate::game::world3d::ZoneId;
use glam::Vec3;

pub const DEBUG_TABS: [&str; 5] = ["TELEPORT", "WEAPONS", "GEAR", "PLAYER", "CHEATS"];

/// Toggleable cheats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cheat {
    GodMode,
    InfiniteStamina,
    InfiniteFp,
    OneHitKill,
    FreezeEnemies,
}

impl Cheat {
    pub const ALL: [Cheat; 5] = [
        Cheat::GodMode,
        Cheat::InfiniteStamina,
        Cheat::InfiniteFp,
        Cheat::OneHitKill,
        Cheat::FreezeEnemies,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Cheat::GodMode => "God mode (no damage, no death)",
            Cheat::InfiniteStamina => "Infinite stamina",
            Cheat::InfiniteFp => "Infinite FP",
            Cheat::OneHitKill => "One-hit kills",
            Cheat::FreezeEnemies => "Freeze enemies (AI off)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DebugAction {
    TeleportTomb(usize),
    TeleportZone(ZoneId),
    TeleportOpenWorld(usize),
    DiscoverAllTombs,
    GiveAllArms,
    GiveWeapon(WeaponId),
    GiveShield(ShieldId),
    GiveCatalyst(CatalystId),
    GiveAllGear,
    GiveArmor(ArmorId),
    GiveCape(CapeId),
    GiveSpell(SpellId),
    GiveItem(ItemId),
    AddStat(usize),
    AllStats,
    AddAsh(u32),
    AddMaterials,
    MaxTemper,
    FullRestore,
    Toggle(Cheat),
    KillZoneEnemies,
    RespawnEnemies,
    UnlockShortcuts,
    CycleWeather,
    AdvanceHours(u32),
}

#[derive(Debug, Clone)]
pub struct DebugRow {
    pub label: String,
    pub action: Option<DebugAction>,
}

impl DebugRow {
    fn header(label: &str) -> Self {
        Self { label: format!("-- {label} --"), action: None }
    }
    fn act(label: String, action: DebugAction) -> Self {
        Self { label, action: Some(action) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DebugMenu {
    pub open: bool,
    pub tab: usize,
    pub cursor: [usize; 5],
    pub god_mode: bool,
    pub infinite_stamina: bool,
    pub infinite_fp: bool,
    pub one_hit_kill: bool,
    pub freeze_enemies: bool,
    pub message: String,
    /// Enemy HP at the start of the frame (one-hit kills).
    pub hp_snapshot: Vec<f32>,
}

impl DebugMenu {
    pub fn cheat(&self, c: Cheat) -> bool {
        match c {
            Cheat::GodMode => self.god_mode,
            Cheat::InfiniteStamina => self.infinite_stamina,
            Cheat::InfiniteFp => self.infinite_fp,
            Cheat::OneHitKill => self.one_hit_kill,
            Cheat::FreezeEnemies => self.freeze_enemies,
        }
    }

    fn toggle(&mut self, c: Cheat) -> bool {
        let v = match c {
            Cheat::GodMode => &mut self.god_mode,
            Cheat::InfiniteStamina => &mut self.infinite_stamina,
            Cheat::InfiniteFp => &mut self.infinite_fp,
            Cheat::OneHitKill => &mut self.one_hit_kill,
            Cheat::FreezeEnemies => &mut self.freeze_enemies,
        };
        *v = !*v;
        *v
    }

    /// Short "GOD STM FP 1HIT FRZ" tag of active cheats for the HUD.
    pub fn active_tag(&self) -> String {
        let mut parts = Vec::new();
        for (on, tag) in [
            (self.god_mode, "GOD"),
            (self.infinite_stamina, "STM"),
            (self.infinite_fp, "FP"),
            (self.one_hit_kill, "1HIT"),
            (self.freeze_enemies, "FRZ"),
        ] {
            if on {
                parts.push(tag);
            }
        }
        parts.join(" ")
    }
}

fn owned(has: bool) -> &'static str {
    if has {
        "[x]"
    } else {
        "[ ]"
    }
}

/// Rows of the given debug tab (shared by input handling and drawing).
pub fn debug_rows(st: &GameState, tab: usize) -> Vec<DebugRow> {
    let p = &st.player;
    let mut rows = Vec::new();
    match tab {
        0 => {
            rows.push(DebugRow::act("Discover all Spike Tombs".into(), DebugAction::DiscoverAllTombs));
            rows.push(DebugRow::header("SPIKE TOMBS"));
            for (i, t) in st.world.tombs.iter().enumerate() {
                let seen = st.discovered_tombs.get(i).copied().unwrap_or(false);
                rows.push(DebugRow::act(
                    format!("{} {}  ({})", owned(seen), t.name, t.zone.display_name()),
                    DebugAction::TeleportTomb(i),
                ));
            }
            if let Some(ow) = st.world.open_world.as_deref() {
                rows.push(DebugRow::header("OPEN WORLD (procedural terrain)"));
                for (i, (name, _)) in ow.landmarks().into_iter().enumerate() {
                    rows.push(DebugRow::act(name.to_string(), DebugAction::TeleportOpenWorld(i)));
                }
            }
            rows.push(DebugRow::header("ZONES"));
            for z in ZoneId::ALL {
                let (lo, hi) = z.recommended_level();
                rows.push(DebugRow::act(
                    format!("{}  [LV {}-{}]", z.display_name(), lo, hi),
                    DebugAction::TeleportZone(z),
                ));
            }
        }
        1 => {
            rows.push(DebugRow::act(
                "Give ALL weapons, shields & catalysts".into(),
                DebugAction::GiveAllArms,
            ));
            rows.push(DebugRow::header("WEAPONS (Enter: give & equip right hand)"));
            for w in WeaponId::ALL {
                rows.push(DebugRow::act(
                    format!("{} {}", owned(p.unlocked_weapons.contains(&w)), w.stats().name),
                    DebugAction::GiveWeapon(w),
                ));
            }
            rows.push(DebugRow::header("SHIELDS (Enter: give & equip left hand)"));
            for s in ShieldId::ALL {
                rows.push(DebugRow::act(
                    format!("{} {}", owned(p.unlocked_shields.contains(&s)), s.stats().name),
                    DebugAction::GiveShield(s),
                ));
            }
            rows.push(DebugRow::header("CATALYSTS"));
            for c in CatalystId::ALL {
                rows.push(DebugRow::act(
                    format!("{} {}", owned(p.unlocked_catalysts.contains(&c)), c.name()),
                    DebugAction::GiveCatalyst(c),
                ));
            }
        }
        2 => {
            rows.push(DebugRow::act(
                "Give ALL armor, capes & spells".into(),
                DebugAction::GiveAllGear,
            ));
            rows.push(DebugRow::header("ARMOR SETS (Enter: give & wear)"));
            for a in ArmorId::ALL {
                rows.push(DebugRow::act(
                    format!("{} {}", owned(p.unlocked_armors.contains(&a)), a.stats().name),
                    DebugAction::GiveArmor(a),
                ));
            }
            rows.push(DebugRow::header("CAPES"));
            for c in CapeId::ALL {
                rows.push(DebugRow::act(
                    format!("{} {}", owned(p.unlocked_capes.contains(&c)), c.stats().name),
                    DebugAction::GiveCape(c),
                ));
            }
            rows.push(DebugRow::header("SPELLS"));
            for s in SpellId::ALL {
                rows.push(DebugRow::act(
                    format!("{} {}", owned(p.unlocked_spells.contains(&s)), s.stats().name),
                    DebugAction::GiveSpell(s),
                ));
            }
            rows.push(DebugRow::header("ITEMS (Enter: +1 / R: +10)"));
            for i in ItemId::ALL {
                rows.push(DebugRow::act(
                    format!("x{:<3} {}", p.item_belt.carried_count(i), i.name()),
                    DebugAction::GiveItem(i),
                ));
            }
        }
        3 => {
            rows.push(DebugRow::act(
                format!("Full restore (HP {:.0}/{:.0}, flasks)", p.hp, p.max_hp),
                DebugAction::FullRestore,
            ));
            rows.push(DebugRow::act(format!("+10,000 Ash  (have {})", p.ash), DebugAction::AddAsh(10_000)));
            rows.push(DebugRow::act("+100,000 Ash".into(), DebugAction::AddAsh(100_000)));
            rows.push(DebugRow::act(
                format!(
                    "+10 of every smithing material ({}/{}/{}/{})",
                    p.black_iron_shards, p.large_iron_shards, p.black_iron_chunks, p.pale_ash_slabs
                ),
                DebugAction::AddMaterials,
            ));
            rows.push(DebugRow::act(
                format!("Max temper (+{MAX_TEMPER_LEVEL} / somber +10) every weapon & shield"),
                DebugAction::MaxTemper,
            ));
            rows.push(DebugRow::header(&format!("LEVEL {} (Enter: +1 / R: +10)", p.level)));
            rows.push(DebugRow::act("All stats +5".into(), DebugAction::AllStats));
            let vals = [p.vit, p.mnd, p.end, p.str_stat, p.dex, p.int, p.fth, p.arc];
            for (i, name) in Player::STAT_NAMES.iter().enumerate() {
                rows.push(DebugRow::act(format!("{name}  {}", vals[i]), DebugAction::AddStat(i)));
            }
        }
        _ => {
            for c in Cheat::ALL {
                let on = st.debug.cheat(c);
                rows.push(DebugRow::act(
                    format!("[{}] {}", if on { "ON " } else { "off" }, c.label()),
                    DebugAction::Toggle(c),
                ));
            }
            rows.push(DebugRow::header("WORLD"));
            rows.push(DebugRow::act("Kill every enemy in this zone".into(), DebugAction::KillZoneEnemies));
            rows.push(DebugRow::act("Respawn all enemies & bosses".into(), DebugAction::RespawnEnemies));
            rows.push(DebugRow::act("Unlock all shortcuts".into(), DebugAction::UnlockShortcuts));
            rows.push(DebugRow::act(format!("Weather: {}", st.weather.mode.label()), DebugAction::CycleWeather));
            rows.push(DebugRow::act(format!("Time {:02}:{:02}  (+3 hours)", st.time_of_day as u32, (st.time_of_day.fract() * 60.0) as u32), DebugAction::AdvanceHours(3)));
        }
    }
    rows
}

impl GameState {
    /// Handles the debug menu toggle and, while it is open, all of its input. Returns true when
    /// the menu consumed this frame (the game stays paused).
    pub fn handle_debug_menu(&mut self, input: &FrameInput) -> bool {
        if input.debug_menu {
            if self.debug.open {
                self.debug.open = false;
                return true;
            }
            if self.app_state == AppState::Playing {
                self.debug.open = true;
                self.debug.message = "Debug menu: game paused".into();
                return true;
            }
        }
        if !self.debug.open {
            return false;
        }
        if self.app_state != AppState::Playing || input.cancel || input.menu_toggle {
            self.debug.open = false;
            return true;
        }

        let tabs = DEBUG_TABS.len();
        if input.nav_left || input.swap_primary {
            self.debug.tab = (self.debug.tab + tabs - 1) % tabs;
        } else if input.nav_right || input.swap_secondary || input.lock_on {
            self.debug.tab = (self.debug.tab + 1) % tabs;
        }
        let tab = self.debug.tab;
        let rows = debug_rows(self, tab);
        if rows.is_empty() {
            return true;
        }
        let mut cur = self.debug.cursor[tab].min(rows.len() - 1);
        let step = |c: usize, up: bool| if up { (c + rows.len() - 1) % rows.len() } else { (c + 1) % rows.len() };
        if input.nav_up || input.nav_down {
            // Skip section headers.
            cur = step(cur, input.nav_up);
            let mut guard = 0;
            while rows[cur].action.is_none() && guard < rows.len() {
                cur = step(cur, input.nav_up);
                guard += 1;
            }
        }
        self.debug.cursor[tab] = cur;

        let times = if input.use_item { 10 } else if input.confirm { 1 } else { 0 };
        if times > 0 {
            if let Some(action) = rows[cur].action {
                self.debug.message = self.run_debug_action(action, times);
            }
        }
        true
    }

    /// Per-frame cheat effects while playing (call once per simulation step).
    pub fn apply_debug_cheats(&mut self) {
        if self.debug.god_mode {
            self.player.hp = self.player.max_hp;
            self.player.bleed_buildup = 0.0;
        }
        if self.debug.infinite_stamina {
            self.player.stamina = self.player.max_stamina;
        }
        if self.debug.infinite_fp {
            self.player.fp = self.player.max_fp;
        }
    }

    /// Records enemy HP before combat so one-hit kills can finish anything the player damaged.
    pub fn snapshot_enemy_hp_for_debug(&mut self) {
        if self.debug.one_hit_kill {
            self.debug.hp_snapshot.clear();
            self.debug.hp_snapshot.extend(self.enemies.iter().map(|e| e.hp));
        }
    }

    /// One-hit kills: any enemy that lost HP this frame takes lethal damage through the normal
    /// damage path (so Ash, drops and boss defeats still happen).
    pub fn apply_debug_one_hit_kills(&mut self, out: &mut CombatOutcomes) {
        if !self.debug.one_hit_kill || self.debug.hp_snapshot.len() != self.enemies.len() {
            return;
        }
        for i in 0..self.enemies.len() {
            let e = &mut self.enemies[i];
            if e.alive && e.hp < self.debug.hp_snapshot[i] {
                let lethal = e.max_hp * 100.0 + 1.0e6;
                apply_damage_to_enemy(
                    e,
                    &mut self.player,
                    lethal,
                    lethal,
                    DamageType::Strike,
                    ElementKind::Physical,
                    None,
                    true,
                    false,
                    1.0,
                    &mut self.defeated_bosses,
                    &mut self.particles,
                    out,
                );
            }
        }
    }

    fn debug_teleport(&mut self, pos: Vec3, zone: ZoneId) {
        self.player.pos = pos;
        self.player.zone = zone;
        self.player.vel_y = 0.0;
        self.player.climb_state = PlayerClimbState::None;
        self.player.last_safe_pos = pos;
        self.player.action = PlayerAction::Idle;
        self.locked_target_idx = None;
        self.snap_atmosphere_to_zone();
        self.on_zone_entered(zone);
    }

    fn run_debug_action(&mut self, action: DebugAction, times: u32) -> String {
        let msg = match action {
            DebugAction::TeleportTomb(i) => {
                let Some(t) = self.world.tombs.get(i) else {
                    return "No such tomb".into();
                };
                let (pos, zone, name) = (t.stand_pos, t.zone, t.name);
                if let Some(d) = self.discovered_tombs.get_mut(i) {
                    *d = true;
                }
                self.debug_teleport(pos, zone);
                self.debug.open = false;
                format!("Teleported to {name}")
            }
            DebugAction::TeleportZone(z) => {
                self.debug_teleport(z.spawn_pos(), z);
                self.debug.open = false;
                format!("Teleported to {}", z.display_name())
            }
            DebugAction::TeleportOpenWorld(i) => {
                let Some(ow) = self.world.open_world.clone() else {
                    return "No open world".into();
                };
                let Some((name, pos)) = ow.landmarks().get(i).copied() else {
                    return "No such landmark".into();
                };
                let zone = ow
                    .sample(pos.x, pos.z)
                    .map_or(ZoneId::AshenSanctuary, |s| s.region.zone());
                self.debug_teleport(pos + Vec3::new(0.0, 0.1, 0.0), zone);
                self.debug.open = false;
                format!("Teleported to {name}")
            }
            DebugAction::DiscoverAllTombs => {
                self.discovered_tombs.iter_mut().for_each(|d| *d = true);
                "All Spike Tombs discovered (warp from any tomb)".into()
            }
            DebugAction::GiveAllArms => {
                WeaponId::ALL.iter().for_each(|&w| {
                    self.player.unlock_weapon(w);
                });
                ShieldId::ALL.iter().for_each(|&s| {
                    self.player.unlock_shield(s);
                });
                CatalystId::ALL.iter().for_each(|&c| {
                    self.player.unlock_catalyst(c);
                });
                "Every weapon, shield & catalyst unlocked".into()
            }
            DebugAction::GiveWeapon(w) => {
                self.player.unlock_weapon(w);
                self.player.primary_weapon = w;
                self.player.active_slot = 0;
                self.player.right_hand_unarmed = false;
                self.player.weapon_transformed = false;
                self.player.two_handing = false;
                format!("Right hand: {}", w.stats().name)
            }
            DebugAction::GiveShield(s) => {
                self.player.unlock_shield(s);
                self.player.equip_left_hand(HandEquipment::Shield(s));
                format!("Left hand: {}", s.stats().name)
            }
            DebugAction::GiveCatalyst(c) => {
                self.player.unlock_catalyst(c);
                self.player.equip_left_hand(HandEquipment::Catalyst(c));
                format!("Left hand: {}", c.name())
            }
            DebugAction::GiveAllGear => {
                for a in ArmorId::ALL {
                    self.player.unlock_armor(a);
                }
                for c in CapeId::ALL {
                    self.player.unlock_cape(c);
                }
                for s in SpellId::ALL {
                    self.player.unlock_spell(s);
                }
                "Every armor set, cape & spell unlocked".into()
            }
            DebugAction::GiveArmor(a) => {
                self.player.unlock_armor(a);
                self.player.equip_armor(a);
                format!("Wearing {}", a.stats().name)
            }
            DebugAction::GiveCape(c) => {
                self.player.unlock_cape(c);
                self.player.equip_cape(c);
                format!("Cape: {}", c.stats().name)
            }
            DebugAction::GiveSpell(s) => {
                self.grant_loot_reward(LootReward::Spell(s));
                let _ = self.player.toggle_attune_spell(s);
                format!("Spell: {} (attune toggled)", s.stats().name)
            }
            DebugAction::GiveItem(i) => self.grant_loot_reward(LootReward::Item(i, times as u16)),
            DebugAction::AddStat(idx) => {
                let name = Player::STAT_NAMES[idx % 8];
                for _ in 0..times {
                    self.player.ash = self.player.ash.saturating_add(self.player.ascend_cost());
                    let _ = self.player.ascend_stat(name);
                }
                format!("{name} +{times} (Level {})", self.player.level)
            }
            DebugAction::AllStats => {
                for _ in 0..times.max(1) {
                    for name in Player::STAT_NAMES {
                        for _ in 0..5 {
                            self.player.ash = self.player.ash.saturating_add(self.player.ascend_cost());
                            let _ = self.player.ascend_stat(name);
                        }
                    }
                }
                format!("All stats raised (Level {})", self.player.level)
            }
            DebugAction::AddAsh(n) => {
                self.player.ash = self.player.ash.saturating_add(n.saturating_mul(times));
                format!("Ash: {}", self.player.ash)
            }
            DebugAction::AddMaterials => {
                let n = 10 * times;
                self.player.black_iron_shards += n;
                self.player.large_iron_shards += n;
                self.player.black_iron_chunks += n;
                self.player.pale_ash_slabs += n;
                format!("+{n} of every smithing material")
            }
            DebugAction::MaxTemper => {
                for (i, t) in self.player.temper_levels.iter_mut().enumerate() {
                    *t = WeaponId::from_index(i).map_or(MAX_TEMPER_LEVEL, |w| w.max_temper());
                }
                let somber = crate::game::weapons::MAX_SOMBER_LEVEL;
                self.player.shield_temper_levels.iter_mut().for_each(|t| *t = somber);
                format!("Every weapon & shield tempered to +{MAX_TEMPER_LEVEL}")
            }
            DebugAction::FullRestore => {
                self.player.rest_at_tomb();
                "HP, FP, stamina & flasks restored".into()
            }
            DebugAction::CycleWeather => {
                self.weather.mode = self.weather.mode.next();
                format!("Weather: {}", self.weather.mode.label())
            }
            DebugAction::AdvanceHours(h) => {
                self.time_of_day = (self.time_of_day + h as f32).rem_euclid(24.0);
                format!("Time is now {:02}:00", self.time_of_day as u32)
            }
            DebugAction::Toggle(c) => {
                let on = self.debug.toggle(c);
                format!("{}: {}", c.label(), if on { "ON" } else { "off" })
            }
            DebugAction::KillZoneEnemies => {
                let zone = self.player.zone;
                let mut out = CombatOutcomes::default();
                let mut killed = 0;
                for i in 0..self.enemies.len() {
                    let e = &mut self.enemies[i];
                    if e.alive && e.zone == zone {
                        let lethal = e.max_hp * 100.0 + 1.0e6;
                        apply_damage_to_enemy(
                            e,
                            &mut self.player,
                            lethal,
                            lethal,
                            DamageType::Strike,
                            ElementKind::Physical,
                            None,
                            true,
                            false,
                            1.0,
                            &mut self.defeated_bosses,
                            &mut self.particles,
                            &mut out,
                        );
                        killed += 1;
                    }
                }
                self.apply_outcomes(out);
                format!("Killed {killed} enemies in {}", zone.display_name())
            }
            DebugAction::RespawnEnemies => {
                for e in &mut self.enemies {
                    e.respawn_standard();
                    e.reset_boss_after_player_death();
                }
                "All enemies respawned".into()
            }
            DebugAction::UnlockShortcuts => {
                self.unlocked_shortcuts.iter_mut().for_each(|s| *s = true);
                "All shortcuts unlocked".into()
            }
        };
        self.last_interaction_message = msg.clone();
        msg
    }
}
