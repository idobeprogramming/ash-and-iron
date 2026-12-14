//! Souls-like player state, stats, stamina/poise, dodge i-frames, guard/parry,
//! 3-hit combos, Weapon Arts, resin buffs, leveling, and bloodstain tracking.

use crate::engine::mesh::{
    compute_player_weapon_segment_local, ActorPose, ArmorMeshStyle, WeaponAnimKind, WeaponMeshKind,
};
use crate::game::armors::{
    calc_max_equip_load, compute_roll_tier, ArmorId, ArmorLoadout, ArmorSlot, CapeId,
    CombinedArmorStats, RollTier, BASE_PLAYER_POISE,
};
use crate::game::items::{ItemBelt, ItemId, ResinBuff};
use crate::game::magic::SpellId;
use crate::game::save::{BloodstainData, SaveData};
use crate::game::shields::{CatalystId, HandEquipment, ShieldId, SHIELD_COUNT};
use crate::game::weapons::{
    apply_temper_tiered, compute_weapon_damage_infused, DamageBreakdown, TemperError,
    WeaponAnimStyle, WeaponArtKind, WeaponId, WeaponInfusion, WEAPON_COUNT,
};
use crate::game::world3d::ZoneId;
use glam::{Mat4, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackKind {
    Light(u8), // combo 0, 1, 2
    Heavy,
    ChargedHeavy { charge_ratio_pct: u8 },
    GuardCounter,
    JumpLight,
    JumpHeavy,
    TransformAttack,
    LeftWeaponLight,
    DualPowerstance,
    ShieldBash(ShieldId),
    CastSpell { spell: SpellId, charge_ratio_pct: u8 },
    WeaponArt(WeaponArtKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAction {
    Idle,
    Rolling { elapsed: u32, duration_ms: u32 },
    Charging {
        elapsed_ms: u32,
        max_charge_ms: u32,
        is_left: bool,
        is_magic: bool,
    },
    Attacking {
        kind: AttackKind,
        elapsed_ms: u32,
        windup_ms: u32,
        active_ms: u32,
        recovery_ms: u32,
        hit_emitted: bool,
    },
    Parrying { elapsed_ms: u32, window_ms: u32, recovery_ms: u32 },
    UsingItem { item: ItemId, elapsed_ms: u32, trigger_ms: u32, total_ms: u32, triggered: bool },
    Staggered { remaining_ms: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerClimbState {
    None,
    LedgeHang {
        ledge_y: f32,
        edge_normal: Vec3,
    },
    PoleClimb {
        pole_id: usize,
        y: f32,
        angle: f32,
        sliding: bool,
    },
    SurfaceClimb {
        surface_id: usize,
        u_offset: f32,
        y: f32,
        sliding: bool,
    },
}

pub struct Player {
    pub pos: Vec3,
    pub vel_y: f32,
    pub is_grounded: bool,
    pub coyote_timer: f32,
    pub jump_buffer_timer: f32,
    pub jump_sprint_boost: f32,
    pub climb_state: PlayerClimbState,
    pub climb_cooldown: f32,
    pub last_safe_pos: Vec3,
    pub fall_start_y: Option<f32>,
    pub lava_tick_timer: f32,
    /// Sliding velocity carried over slippery ice (m/s).
    pub ice_vel: glam::Vec3,
    /// Floating in deep water this frame.
    pub swimming: bool,
    /// Hand lantern held out in the left hand (N).
    pub hand_lantern: bool,
    pub jumps_triggered: u32,
    pub yaw: f32,
    pub zone: ZoneId,
    pub walk_phase: f32,
    pub move_blend: f32,
    pub sprint_blend: f32,
    pub land_squash: f32,
    pub climb_phase: f32,
    pub is_moving: bool,
    pub is_sprinting: bool,
    pub is_guarding: bool,

    // Core 8 Souls-like RPG stats (vit = VIG, arc = LCK)
    pub level: u32,
    pub vit: u32,
    pub mnd: u32,
    pub end: u32,
    pub str_stat: u32,
    pub dex: u32,
    pub int: u32,
    pub fth: u32,
    pub arc: u32,

    // Resources
    pub hp: f32,
    pub max_hp: f32,
    pub fp: f32,
    pub max_fp: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub stamina_regen_delay: f32,
    pub poise: f32,
    pub max_poise: f32,
    pub bleed_buildup: f32,
    pub ash: u32,
    pub black_iron_shards: u32,
    pub large_iron_shards: u32,
    pub black_iron_chunks: u32,
    pub pale_ash_slabs: u32,

    // Equipment & inventory
    pub primary_weapon: WeaponId,
    pub secondary_weapon: Option<WeaponId>,
    pub active_slot: u8, // 0 = primary, 1 = secondary
    pub right_hand_unarmed: bool,
    pub two_handing: bool,
    pub is_aiming_ranged: bool,
    pub aim_dir: Option<Vec3>,
    pub weapon_transformed: bool,
    pub unlocked_weapons: Vec<WeaponId>,
    pub temper_levels: [u8; WEAPON_COUNT],
    pub weapon_infusions: [WeaponInfusion; WEAPON_COUNT],
    pub left_hand: HandEquipment,
    pub left_hand_alt: HandEquipment,
    pub active_left_slot: u8,
    pub unlocked_shields: Vec<ShieldId>,
    pub shield_temper_levels: [u8; SHIELD_COUNT],
    pub unlocked_catalysts: Vec<CatalystId>,
    pub unlocked_spells: Vec<SpellId>,
    pub attuned_spells: Vec<SpellId>,
    pub active_spell_slot: usize,
    pub iron_vow_timer: f32,
    pub equipped_armor: ArmorId,
    pub unlocked_armors: Vec<ArmorId>,
    pub armor_loadout: ArmorLoadout,
    pub unlocked_capes: Vec<CapeId>,
    pub item_belt: ItemBelt,
    pub active_resin: Option<ResinBuff>,

    // Combat state
    pub action: PlayerAction,
    pub roll_dir: Vec3,
    pub combo_step: u8,
    pub combo_reset_timer: f32,
    pub iframe_timer: f32,
    pub hit_flash_timer: f32,
    pub guard_counter_window: f32,
    pub guard_broken: bool,
    pub bloodstain: Option<BloodstainData>,

    // Telemetry / combat counters
    pub dodges_triggered: u32,
    pub parries_landed: u32,
    pub ripostes_landed: u32,
    pub backstabs_landed: u32,
}

impl Player {
    pub fn from_save(save: &SaveData) -> Self {
        let max_hp = Self::calc_max_hp(save.vit);
        let max_fp = Self::calc_max_fp(save.mnd);
        let max_stamina = Self::calc_max_stamina(save.end);
        let hp = if save.hp.is_finite() && save.hp > 0.0 {
            save.hp.min(max_hp)
        } else {
            max_hp
        };
        let fp = if save.fp.is_finite() && save.fp >= 0.0 {
            save.fp.min(max_fp)
        } else {
            max_fp
        };
        let saved_zone = ZoneId::from_index(save.zone_idx).unwrap_or(ZoneId::AshenSanctuary);
        let spawn = save.player_pos.unwrap_or_else(|| saved_zone.spawn_pos());

        let mut unlocked = save.unlocked_weapons.clone();
        if !unlocked.contains(&save.primary_weapon) {
            unlocked.push(save.primary_weapon);
        }
        if !save.secondary_unequipped && !unlocked.contains(&save.secondary_weapon) {
            unlocked.push(save.secondary_weapon);
        }

        let mut unlocked_armors = save.unlocked_armors.clone();
        if !unlocked_armors.contains(&ArmorId::TatteredShroud) {
            unlocked_armors.insert(0, ArmorId::TatteredShroud);
        }
        if !unlocked_armors.contains(&save.equipped_armor) {
            unlocked_armors.push(save.equipped_armor);
        }
        let mut unlocked_capes = save.unlocked_capes.clone();
        if !unlocked_capes.contains(&CapeId::None) {
            unlocked_capes.insert(0, CapeId::None);
        }
        if !unlocked_capes.contains(&CapeId::TatteredLinen) {
            unlocked_capes.push(CapeId::TatteredLinen);
        }
        let armor_loadout = save
            .armor_loadout
            .unwrap_or_else(|| ArmorLoadout::from_full_set(save.equipped_armor, CapeId::TatteredLinen));
        if !unlocked_capes.contains(&armor_loadout.cape) {
            unlocked_capes.push(armor_loadout.cape);
        }
        let max_poise = BASE_PLAYER_POISE + armor_loadout.combined_stats().poise_bonus;

        Self {
            pos: spawn,
            vel_y: 0.0,
            is_grounded: true,
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            jump_sprint_boost: 0.0,
            climb_state: PlayerClimbState::None,
            climb_cooldown: 0.0,
            last_safe_pos: spawn,
            fall_start_y: None,
            lava_tick_timer: 0.0,
            ice_vel: glam::Vec3::ZERO,
            swimming: false,
            hand_lantern: false,
            jumps_triggered: 0,
            yaw: 0.0,
            zone: saved_zone,
            walk_phase: 0.0,
            move_blend: 0.0,
            sprint_blend: 0.0,
            land_squash: 0.0,
            climb_phase: 0.0,
            is_moving: false,
            is_sprinting: false,
            is_guarding: false,
            level: save.level.max(1),
            vit: save.vit.clamp(1, 99),
            mnd: save.mnd.clamp(1, 99),
            end: save.end.clamp(1, 99),
            str_stat: save.str_stat.clamp(1, 99),
            dex: save.dex.clamp(1, 99),
            int: save.int.clamp(1, 99),
            fth: save.fth.clamp(1, 99),
            arc: save.arc.clamp(1, 99),
            hp,
            max_hp,
            fp,
            max_fp,
            stamina: max_stamina,
            max_stamina,
            stamina_regen_delay: 0.0,
            poise: max_poise,
            max_poise,
            bleed_buildup: 0.0,
            ash: save.ash,
            black_iron_shards: save.black_iron_shards,
            large_iron_shards: save.large_iron_shards,
            black_iron_chunks: save.black_iron_chunks,
            pale_ash_slabs: save.pale_ash_slabs,
            primary_weapon: save.primary_weapon,
            secondary_weapon: if save.secondary_unequipped {
                None
            } else {
                Some(save.secondary_weapon)
            },
            active_slot: if save.secondary_unequipped {
                0
            } else {
                save.active_weapon_slot.min(1)
            },
            right_hand_unarmed: false,
            two_handing: false,
            is_aiming_ranged: false,
            aim_dir: None,
            weapon_transformed: false,
            unlocked_weapons: unlocked,
            temper_levels: save.temper_levels,
            weapon_infusions: save.weapon_infusions,
            left_hand: save.left_hand,
            left_hand_alt: save.left_hand_alt,
            active_left_slot: save.active_left_slot.min(1),
            unlocked_shields: save.unlocked_shields.clone(),
            shield_temper_levels: save.shield_temper_levels,
            unlocked_catalysts: save.unlocked_catalysts.clone(),
            unlocked_spells: save.unlocked_spells.clone(),
            attuned_spells: save.attuned_spells.clone(),
            active_spell_slot: save.active_spell_slot,
            iron_vow_timer: 0.0,
            equipped_armor: armor_loadout.torso,
            unlocked_armors,
            armor_loadout,
            unlocked_capes,
            item_belt: save.item_belt.clone(),
            active_resin: None,
            action: PlayerAction::Idle,
            roll_dir: Vec3::Z,
            combo_step: 0,
            combo_reset_timer: 0.0,
            iframe_timer: 0.0,
            hit_flash_timer: 0.0,
            guard_counter_window: 0.0,
            guard_broken: false,
            bloodstain: save.bloodstain,
            dodges_triggered: 0,
            parries_landed: 0,
            ripostes_landed: 0,
            backstabs_landed: 0,
        }
    }

    pub fn sync_to_save(&self, save: &mut SaveData) {
        save.level = self.level;
        save.vit = self.vit;
        save.mnd = self.mnd;
        save.end = self.end;
        save.str_stat = self.str_stat;
        save.dex = self.dex;
        save.int = self.int;
        save.fth = self.fth;
        save.arc = self.arc;
        save.max_hp = self.max_hp;
        save.hp = if self.hp > 0.0 { self.hp } else { self.max_hp };
        save.max_fp = self.max_fp;
        save.fp = self.fp.clamp(0.0, self.max_fp);
        save.ash = self.ash;
        save.black_iron_shards = self.black_iron_shards;
        save.large_iron_shards = self.large_iron_shards;
        save.black_iron_chunks = self.black_iron_chunks;
        save.pale_ash_slabs = self.pale_ash_slabs;
        save.primary_weapon = self.primary_weapon;
        save.secondary_weapon = self.secondary_weapon.unwrap_or(self.primary_weapon);
        save.secondary_unequipped = self.secondary_weapon.is_none();
        save.active_weapon_slot = self.active_slot;
        save.zone_idx = self.zone.index();
        save.player_pos = Some(self.pos);
        save.unlocked_weapons = self.unlocked_weapons.clone();
        save.temper_levels = self.temper_levels;
        save.weapon_infusions = self.weapon_infusions;
        save.left_hand = self.left_hand;
        save.left_hand_alt = self.left_hand_alt;
        save.active_left_slot = self.active_left_slot;
        save.unlocked_shields = self.unlocked_shields.clone();
        save.shield_temper_levels = self.shield_temper_levels;
        save.unlocked_catalysts = self.unlocked_catalysts.clone();
        save.unlocked_spells = self.unlocked_spells.clone();
        save.attuned_spells = self.attuned_spells.clone();
        save.active_spell_slot = self.active_spell_slot;
        save.equipped_armor = self.armor_loadout.torso;
        save.unlocked_armors = self.unlocked_armors.clone();
        save.armor_loadout = Some(self.armor_loadout);
        save.unlocked_capes = self.unlocked_capes.clone();
        save.item_belt = self.item_belt.clone();
        save.bloodstain = self.bloodstain;
    }

    /// Souls-like soft-capped HP curve (10 -> 100, soft caps at 20 / 40 / 60).
    #[inline]
    pub fn calc_max_hp(vit: u32) -> f32 {
        let p = vit.saturating_sub(10);
        let t1 = p.min(10) as f32 * 18.0;
        let t2 = p.saturating_sub(10).min(20) as f32 * 14.0;
        let t3 = p.saturating_sub(30).min(20) as f32 * 8.0;
        let t4 = p.saturating_sub(50) as f32 * 3.0;
        100.0 + t1 + t2 + t3 + t4
    }

    /// Souls-like soft-capped FP (Focus Points / Mana) curve from Mind (`mnd`).
    #[inline]
    pub fn calc_max_fp(mnd: u32) -> f32 {
        let p = mnd.saturating_sub(10);
        let t1 = p.min(10) as f32 * 8.0;
        let t2 = p.saturating_sub(10).min(20) as f32 * 6.0;
        let t3 = p.saturating_sub(30) as f32 * 3.0;
        60.0 + t1 + t2 + t3
    }

    /// Souls-like soft-capped Stamina curve from Endurance (`end`).
    #[inline]
    pub fn calc_max_stamina(end: u32) -> f32 {
        let p = end.saturating_sub(10);
        let t1 = p.min(10) as f32 * 6.0;
        let t2 = p.saturating_sub(10).min(20) as f32 * 4.0;
        let t3 = p.saturating_sub(30) as f32 * 1.5;
        100.0 + t1 + t2 + t3
    }

    /// Attunement spell slots unlocked by Mind (`mnd`).
    #[inline]
    pub fn calc_attunement_slots(mnd: u32) -> usize {
        if mnd >= 40 {
            6
        } else if mnd >= 30 {
            5
        } else if mnd >= 22 {
            4
        } else if mnd >= 16 {
            3
        } else if mnd >= 12 {
            2
        } else {
            1
        }
    }

    /// Item Discovery rating scaling rare & ultra-rare enemy loot drop rates (`100` base).
    #[inline]
    pub fn item_discovery(&self) -> u32 {
        100 + self.arc.saturating_sub(10) * 8
    }

    /// Spell cast windup multiplier improved by Dexterity (`dex`).
    #[inline]
    pub fn cast_speed_mult(&self) -> f32 {
        (1.0 - (self.dex.saturating_sub(10).min(40) as f32) * 0.006).clamp(0.75, 1.0)
    }

    /// Innate Souls-like stat-derived damage mitigation `(phys, magic, fire)` from STR/INT/FTH.
    #[inline]
    pub fn stat_defense_bonus(&self) -> (f32, f32, f32) {
        let phys = ((self.str_stat.saturating_sub(10) + self.vit.saturating_sub(10)) as f32 * 0.0025).min(0.16);
        let magic = (self.int.saturating_sub(10) as f32 * 0.004).min(0.18);
        let fire = (self.fth.saturating_sub(10) as f32 * 0.004).min(0.18);
        (phys, magic, fire)
    }

    /// Elden-Ring-style level-up Ash cost (see [`crate::game::balance::level_up_cost`]).
    #[inline]
    pub fn ascend_cost(&self) -> u32 {
        crate::game::balance::level_up_cost(self.level)
    }

    pub const STAT_NAMES: [&'static str; 8] = ["VIG", "MND", "END", "STR", "DEX", "INT", "FTH", "LCK"];

    /// Live Souls-like `Before -> After` derived stat preview for the Spike Tomb Level-Up screen.
    pub fn ascend_preview(&self, stat_idx: usize) -> String {
        match stat_idx % 8 {
            0 => format!(
                "VIG {}->{} | HP {:.0}->{:.0}",
                self.vit,
                (self.vit + 1).min(99),
                self.max_hp,
                Self::calc_max_hp((self.vit + 1).min(99))
            ),
            1 => format!(
                "MND {}->{} | FP {:.0}->{:.0} | Slots {}->{}",
                self.mnd,
                (self.mnd + 1).min(99),
                self.max_fp,
                Self::calc_max_fp((self.mnd + 1).min(99)),
                Self::calc_attunement_slots(self.mnd),
                Self::calc_attunement_slots((self.mnd + 1).min(99))
            ),
            2 => format!(
                "END {}->{} | STM {:.0}->{:.0} | Load {:.0}->{:.0}",
                self.end,
                (self.end + 1).min(99),
                self.max_stamina,
                Self::calc_max_stamina((self.end + 1).min(99)),
                calc_max_equip_load(self.end),
                calc_max_equip_load((self.end + 1).min(99))
            ),
            3 => format!(
                "STR {}->{} | Heavy AR & Phys Def+",
                self.str_stat,
                (self.str_stat + 1).min(99)
            ),
            4 => format!(
                "DEX {}->{} | Fast AR & Cast Speed {:.0}%",
                self.dex,
                (self.dex + 1).min(99),
                (1.0 / self.cast_speed_mult()) * 100.0
            ),
            5 => format!(
                "INT {}->{} | Sorcery Power & Magic Def+",
                self.int,
                (self.int + 1).min(99)
            ),
            6 => format!(
                "FTH {}->{} | Pyro/Miracle Power & Fire Def+",
                self.fth,
                (self.fth + 1).min(99)
            ),
            _ => format!(
                "LCK {}->{} | Discovery {}->{} | Bleed+",
                self.arc,
                (self.arc + 1).min(99),
                self.item_discovery(),
                100 + ((self.arc + 1).min(99)).saturating_sub(10) * 8
            ),
        }
    }

    pub fn ascend_stat(&mut self, stat_name: &str) -> Result<String, &'static str> {
        let cost = self.ascend_cost();
        if self.ash < cost {
            return Err("Insufficient Ash to Ascend");
        }
        let label = match stat_name.to_ascii_uppercase().as_str() {
            "VIT" | "VIG" => {
                self.vit = (self.vit + 1).min(99);
                self.max_hp = Self::calc_max_hp(self.vit);
                self.hp = self.max_hp;
                "VIG"
            }
            "MND" | "ATT" => {
                self.mnd = (self.mnd + 1).min(99);
                self.max_fp = Self::calc_max_fp(self.mnd);
                self.fp = self.max_fp;
                "MND"
            }
            "END" => {
                self.end = (self.end + 1).min(99);
                self.max_stamina = Self::calc_max_stamina(self.end);
                self.stamina = self.max_stamina;
                "END"
            }
            "STR" => {
                self.str_stat = (self.str_stat + 1).min(99);
                "STR"
            }
            "DEX" => {
                self.dex = (self.dex + 1).min(99);
                "DEX"
            }
            "INT" => {
                self.int = (self.int + 1).min(99);
                "INT"
            }
            "FTH" => {
                self.fth = (self.fth + 1).min(99);
                "FTH"
            }
            "ARC" | "LCK" => {
                self.arc = (self.arc + 1).min(99);
                "LCK"
            }
            _ => return Err("Unknown stat"),
        };
        self.ash -= cost;
        self.level += 1;
        Ok(format!("Ascended {} (Level {})", label, self.level))
    }

    pub fn temper_weapon(&mut self, id: WeaponId) -> Result<u8, TemperError> {
        apply_temper_tiered(
            &mut self.temper_levels,
            id.index(),
            crate::game::weapons::TemperTrack::of(id),
            &mut self.black_iron_shards,
            &mut self.large_iron_shards,
            &mut self.black_iron_chunks,
            &mut self.pale_ash_slabs,
            &mut self.ash,
        )
    }

    pub fn temper_shield(&mut self, id: ShieldId) -> Result<u8, TemperError> {
        apply_temper_tiered(
            &mut self.shield_temper_levels,
            id.index(),
            crate::game::weapons::TemperTrack::Somber,
            &mut self.black_iron_shards,
            &mut self.large_iron_shards,
            &mut self.black_iron_chunks,
            &mut self.pale_ash_slabs,
            &mut self.ash,
        )
    }

    pub fn infuse_weapon(&mut self, id: WeaponId, infusion: WeaponInfusion) -> Result<(), &'static str> {
        const INFUSE_COST: u32 = 250;
        if self.weapon_infusions[id.index()] == infusion {
            return Err("Weapon already has this infusion");
        }
        if self.ash < INFUSE_COST {
            return Err("Need 250 Ash to Infuse");
        }
        self.ash -= INFUSE_COST;
        self.weapon_infusions[id.index()] = infusion;
        Ok(())
    }

    pub fn unlock_weapon(&mut self, id: WeaponId) -> bool {
        if self.unlocked_weapons.contains(&id) {
            false
        } else {
            self.unlocked_weapons.push(id);
            true
        }
    }

    pub fn unlock_armor(&mut self, id: ArmorId) -> bool {
        if self.unlocked_armors.contains(&id) {
            false
        } else {
            self.unlocked_armors.push(id);
            true
        }
    }

    pub fn equip_armor(&mut self, id: ArmorId) -> bool {
        if !self.unlocked_armors.contains(&id) {
            return false;
        }
        self.equipped_armor = id;
        let cape = self.armor_loadout.cape;
        let clothes = self.armor_loadout.clothes;
        let hair = self.armor_loadout.hair;
        let hair_color = self.armor_loadout.hair_color;
        self.armor_loadout = ArmorLoadout::from_full_set(id, cape);
        self.armor_loadout.clothes = clothes;
        self.armor_loadout.hair = hair;
        self.armor_loadout.hair_color = hair_color;
        self.max_poise = BASE_PLAYER_POISE + self.armor_loadout.combined_stats().poise_bonus;
        self.poise = self.max_poise;
        true
    }

    pub fn equip_armor_piece(&mut self, slot: ArmorSlot, id: ArmorId) -> bool {
        if !self.unlocked_armors.contains(&id) {
            return false;
        }
        self.armor_loadout.set_piece(slot, id);
        self.equipped_armor = self.armor_loadout.torso;
        self.max_poise = BASE_PLAYER_POISE + self.armor_loadout.combined_stats().poise_bonus;
        self.poise = self.poise.min(self.max_poise);
        true
    }

    pub fn unequip_armor_piece(&mut self, slot: ArmorSlot) {
        self.armor_loadout.unequip_piece(slot);
        self.max_poise = BASE_PLAYER_POISE + self.armor_loadout.combined_stats().poise_bonus;
        self.poise = self.poise.min(self.max_poise);
    }

    pub fn unequip_all_armor(&mut self) {
        self.armor_loadout.unequip_all();
        self.max_poise = BASE_PLAYER_POISE;
        self.poise = self.poise.min(self.max_poise);
    }

    pub fn unlock_cape(&mut self, id: CapeId) -> bool {
        if self.unlocked_capes.contains(&id) {
            false
        } else {
            self.unlocked_capes.push(id);
            true
        }
    }

    pub fn equip_cape(&mut self, id: CapeId) -> bool {
        if !self.unlocked_capes.contains(&id) {
            return false;
        }
        self.armor_loadout.cape = id;
        true
    }

    #[inline]
    pub fn combined_armor_stats(&self) -> CombinedArmorStats {
        self.armor_loadout.combined_stats()
    }

    #[inline]
    pub fn max_equip_load(&self) -> f32 {
        // Strength + Endurance both increase how much heavy armor & steel you can carry without slowing down!
        calc_max_equip_load(self.end) + (self.str_stat.saturating_sub(10) as f32) * 0.95
    }

    #[inline]
    pub fn move_speed_mult(&self) -> f32 {
        crate::game::armors::compute_move_speed_mult(self.current_equip_load(), self.max_equip_load())
    }

    #[inline]
    pub fn is_overburdened(&self) -> bool {
        self.current_equip_load() > self.max_equip_load()
    }

    #[inline]
    pub fn is_unarmed(&self) -> bool {
        self.right_hand_unarmed
    }

    #[inline]
    pub fn is_two_handing_weapon(&self) -> bool {
        self.two_handing && !self.right_hand_unarmed
    }

    /// Blocking stats when guarding with the right-hand weapon itself (no shield in hand, or
    /// two-handing). Two-handing braces the weapon with both hands.
    pub fn weapon_guard_stats(&self) -> crate::game::weapons::WeaponGuardStats {
        if self.right_hand_unarmed {
            return crate::game::weapons::WeaponGuardStats::UNARMED;
        }
        let g = self.active_weapon().guard_stats();
        if self.is_two_handing_weapon() {
            g.two_handed()
        } else {
            g
        }
    }

    #[inline]
    pub fn effective_str(&self) -> u32 {
        if self.is_two_handing_weapon() {
            ((self.str_stat * 3) / 2).min(99)
        } else {
            self.str_stat
        }
    }

    #[inline]
    pub fn active_right_hand_label(&self) -> &'static str {
        if self.right_hand_unarmed {
            "Bare Fists"
        } else {
            self.active_weapon().stats().active_name(self.weapon_transformed)
        }
    }

    pub fn toggle_two_hand(&mut self) -> String {
        if self.right_hand_unarmed {
            self.two_handing = false;
            return "Unarmed: Bare Fists (Ready to Punch!)".to_string();
        }
        self.two_handing = !self.two_handing;
        if self.two_handing {
            format!("Two-Handing: {} (1.5x STR!)", self.active_right_hand_label())
        } else {
            format!("One-Handing: {}", self.active_right_hand_label())
        }
    }

    #[inline]
    pub fn current_equip_load(&self) -> f32 {
        let r_wt = if self.right_hand_unarmed {
            0.0
        } else {
            self.active_weapon().stats().weight
        };
        self.armor_loadout.combined_stats().weight + r_wt + self.active_left_hand().weight()
    }

    #[inline]
    pub fn active_left_hand(&self) -> HandEquipment {
        if self.active_left_slot == 1 {
            self.left_hand_alt
        } else {
            self.left_hand
        }
    }

    #[inline]
    pub fn equipped_shield(&self) -> Option<ShieldId> {
        match self.active_left_hand() {
            HandEquipment::Shield(s) => Some(s),
            _ => None,
        }
    }

    pub fn unlock_shield(&mut self, id: ShieldId) -> bool {
        if self.unlocked_shields.contains(&id) {
            false
        } else {
            self.unlocked_shields.push(id);
            true
        }
    }

    pub fn unlock_catalyst(&mut self, id: CatalystId) -> bool {
        if self.unlocked_catalysts.contains(&id) {
            false
        } else {
            self.unlocked_catalysts.push(id);
            true
        }
    }

    pub fn equip_left_hand(&mut self, eq: HandEquipment) {
        if self.active_left_slot == 1 {
            self.left_hand_alt = eq;
        } else {
            self.left_hand = eq;
        }
    }

    pub fn swap_left_hand_slot(&mut self) {
        self.active_left_slot = 1 - self.active_left_slot;
    }

    #[inline]
    pub fn active_spell(&self) -> Option<SpellId> {
        if self.attuned_spells.is_empty() {
            return None;
        }
        Some(self.attuned_spells[self.active_spell_slot % self.attuned_spells.len()])
    }

    pub fn cycle_spell(&mut self) -> Option<SpellId> {
        if self.attuned_spells.is_empty() {
            return None;
        }
        self.active_spell_slot = (self.active_spell_slot + 1) % self.attuned_spells.len();
        self.active_spell()
    }

    pub fn unlock_spell(&mut self, spell: SpellId) -> bool {
        if self.unlocked_spells.contains(&spell) {
            return false;
        }
        self.unlocked_spells.push(spell);
        // Auto-attune if a Mind slot is free!
        let max_slots = Self::calc_attunement_slots(self.mnd);
        if self.attuned_spells.len() < max_slots && !self.attuned_spells.contains(&spell) {
            self.attuned_spells.push(spell);
        }
        true
    }

    pub fn toggle_attune_spell(&mut self, spell: SpellId) -> Result<bool, &'static str> {
        if !self.unlocked_spells.contains(&spell) {
            return Err("Spell not unlocked");
        }
        if let Some(pos) = self.attuned_spells.iter().position(|&s| s == spell) {
            self.attuned_spells.remove(pos);
            if self.active_spell_slot >= self.attuned_spells.len() && !self.attuned_spells.is_empty() {
                self.active_spell_slot = 0;
            }
            return Ok(false);
        }
        let cap = Self::calc_attunement_slots(self.mnd);
        if self.attuned_spells.len() >= cap {
            return Err("Attunement slots full (raise MND)");
        }
        self.attuned_spells.push(spell);
        Ok(true)
    }

    /// Begins Hold-to-Charge Magic Spell casting (`G` key / Catalyst cast).
    pub fn try_start_charge_spell(&mut self) -> Result<SpellId, &'static str> {
        if !self.can_act() {
            return Err("Busy");
        }
        let Some(spell) = self.active_spell() else {
            return Err("No spell attuned");
        };
        let st = spell.stats();
        if self.int < st.req_int || self.fth < st.req_fth {
            return Err("Insufficient INT/FTH for spell");
        }
        if self.fp < st.fp_cost {
            return Err("Insufficient FP (drink Ashen Mana Phial)");
        }
        if self.stamina < st.stamina_cost * 0.6 {
            return Err("Insufficient stamina");
        }
        self.is_guarding = false;
        let speed = self.cast_speed_mult();
        let max_charge_ms = (st.max_charge_ms as f32 / speed).round().max(350.0) as u32;
        self.action = PlayerAction::Charging {
            elapsed_ms: 0,
            max_charge_ms,
            is_left: true,
            is_magic: true,
        };
        Ok(spell)
    }

    /// Releases a held Magic Spell cast, consuming FP + stamina and firing `AttackKind::CastSpell`!
    pub fn release_spell_cast(&mut self) -> Option<(SpellId, u8)> {
        let PlayerAction::Charging {
            elapsed_ms,
            max_charge_ms,
            is_magic,
            ..
        } = self.action
        else {
            return None;
        };
        if !is_magic {
            return None;
        }
        let Some(spell) = self.active_spell() else {
            self.action = PlayerAction::Idle;
            return None;
        };
        let st = spell.stats();
        let ratio = (elapsed_ms as f32 / max_charge_ms.max(1) as f32).clamp(0.0, 1.0);
        let pct = if elapsed_ms < 180 {
            0
        } else {
            (ratio * 100.0).round() as u8
        };
        self.fp = (self.fp - st.fp_cost).max(0.0);
        self.stamina = (self.stamina - st.stamina_cost).max(0.0);
        self.stamina_regen_delay = 0.50;
        let speed = self.cast_speed_mult();
        let windup = ((st.cast_ms as f32 * if pct > 0 { 0.45 } else { 1.0 }) / speed)
            .round()
            .max(70.0) as u32;
        self.action = PlayerAction::Attacking {
            kind: AttackKind::CastSpell {
                spell,
                charge_ratio_pct: pct,
            },
            elapsed_ms: 0,
            windup_ms: windup,
            active_ms: 130,
            recovery_ms: 210,
            hit_emitted: false,
        };
        Some((spell, pct))
    }

    /// True during Shield Bash active frames (acts as both attack and block!).
    #[inline]
    pub fn is_shield_bash_guarding(&self) -> bool {
        matches!(
            self.action,
            PlayerAction::Attacking {
                kind: AttackKind::ShieldBash(_),
                elapsed_ms,
                windup_ms,
                active_ms,
                ..
            } if elapsed_ms <= windup_ms + active_ms
        )
    }

    #[inline]
    pub fn roll_tier(&self) -> RollTier {
        compute_roll_tier(self.current_equip_load(), self.max_equip_load())
    }

    #[inline]
    pub fn armor_mesh_style(&self) -> ArmorMeshStyle {
        ArmorMeshStyle::from_index(self.equipped_armor.index())
    }

    #[inline]
    pub fn weapon_anim_kind(&self) -> WeaponAnimKind {
        match self.active_weapon().stats().active_anim_style(self.weapon_transformed) {
            WeaponAnimStyle::StraightSword => WeaponAnimKind::StraightSword,
            WeaponAnimStyle::GreatswordSweep => WeaponAnimKind::GreatswordSweep,
            WeaponAnimStyle::DaggerFlurry => WeaponAnimKind::DaggerFlurry,
            WeaponAnimStyle::PolearmThrust => WeaponAnimKind::PolearmThrust,
            WeaponAnimStyle::PolearmReap => WeaponAnimKind::PolearmReap,
            WeaponAnimStyle::GreatHammerSlam => WeaponAnimKind::GreatHammerSlam,
            WeaponAnimStyle::ArcaneCenser => WeaponAnimKind::ArcaneCenser,
            WeaponAnimStyle::CrossbowAim => WeaponAnimKind::CrossbowAim,
            WeaponAnimStyle::WhipLash => WeaponAnimKind::WhipLash,
            WeaponAnimStyle::BowDraw => WeaponAnimKind::BowDraw,
            WeaponAnimStyle::TwinbladeFlurry => WeaponAnimKind::TwinbladeFlurry,
        }
    }

    #[inline]
    pub fn active_weapon(&self) -> WeaponId {
        if self.active_slot == 1 {
            self.secondary_weapon.unwrap_or(self.primary_weapon)
        } else {
            self.primary_weapon
        }
    }

    #[inline]
    pub fn active_weapon_temper(&self) -> u8 {
        self.temper_levels[self.active_weapon().index()]
    }

    pub fn active_weapon_damage_breakdown(&self) -> DamageBreakdown {
        if self.right_hand_unarmed {
            // Bare-fist punch damage scales cleanly with STR + DEX!
            let total = 16.0 + (self.str_stat as f32) * 1.15 + (self.dex as f32) * 0.65;
            return DamageBreakdown {
                physical: total,
                elemental: 0.0,
                total,
                active_element: crate::game::weapons::ElementKind::Physical,
                applied_status: None,
            };
        }
        let w = self.active_weapon();
        compute_weapon_damage_infused(
            w,
            self.temper_levels[w.index()],
            self.weapon_infusions[w.index()],
            self.effective_str(),
            self.dex,
            self.int,
            self.fth,
            self.arc,
            self.active_resin.as_ref(),
        )
    }

    /// Whether the player can wield `id` properly (two-handing counts Strength x1.5).
    pub fn meets_weapon_requirements(&self, id: WeaponId) -> bool {
        let str_eff = if self.two_handing { ((self.str_stat * 3) / 2).min(99) } else { self.str_stat };
        crate::game::weapons::meets_requirements(id, str_eff, self.dex, self.int, self.fth)
    }

    pub fn weapon_damage(&self, id: WeaponId) -> f32 {
        compute_weapon_damage_infused(
            id,
            self.temper_levels[id.index()],
            self.weapon_infusions[id.index()],
            self.str_stat,
            self.dex,
            self.int,
            self.fth,
            self.arc,
            if id == self.active_weapon() {
                self.active_resin.as_ref()
            } else {
                None
            },
        )
        .total
    }

    pub fn swap_weapon_slot(&mut self, target_slot: Option<u8>) {
        if self.secondary_weapon.is_none() {
            self.active_slot = 0;
            return;
        }
        self.active_slot = match target_slot {
            Some(s) => s.min(1),
            None => 1 - self.active_slot,
        };
        self.combo_step = 0;
        self.weapon_transformed = false;
    }

    /// Toggles a Bloodborne-style Trick Weapon's form (`T` key / Y button).
    /// If invoked mid-combo during attack recovery, chains immediately into a
    /// high-poise `AttackKind::TransformAttack`!
    pub fn try_trick_transform(&mut self) -> Result<(&'static str, bool), &'static str> {
        let stats = self.active_weapon().stats();
        if stats.trick_form.is_none() {
            return Err("Weapon has no Morph Form");
        }
        let in_combo_window = matches!(
            self.action,
            PlayerAction::Attacking {
                elapsed_ms,
                windup_ms,
                ..
            } if elapsed_ms >= windup_ms
        );
        if in_combo_window {
            let cost = stats.stamina_cost * 1.15;
            if self.stamina < cost * 0.6 {
                return Err("Insufficient stamina for Transform Attack");
            }
            self.stamina = (self.stamina - cost).max(0.0);
            self.stamina_regen_delay = 0.55;
            self.weapon_transformed = !self.weapon_transformed;
            self.combo_step = 0;
            self.action = PlayerAction::Attacking {
                kind: AttackKind::TransformAttack,
                elapsed_ms: 0,
                windup_ms: 145,
                active_ms: 140,
                recovery_ms: 230,
                hit_emitted: false,
            };
            return Ok((stats.active_name(self.weapon_transformed), true));
        }
        if !self.can_act() {
            return Err("Busy");
        }
        self.weapon_transformed = !self.weapon_transformed;
        self.combo_step = 0;
        Ok((stats.active_name(self.weapon_transformed), false))
    }

    #[inline]
    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()).normalize_or_zero()
    }

    #[inline]
    pub fn is_invulnerable(&self) -> bool {
        self.iframe_timer > 0.0
    }

    #[inline]
    pub fn is_parry_window_active(&self) -> bool {
        matches!(
            self.action,
            PlayerAction::Parrying {
                elapsed_ms,
                window_ms,
                ..
            } if elapsed_ms <= window_ms
        )
    }

    #[inline]
    pub fn has_hyper_armor(&self) -> bool {
        match self.action {
            PlayerAction::Attacking {
                kind,
                elapsed_ms,
                windup_ms,
                active_ms,
                ..
            } => {
                let stats = self.active_weapon().stats();
                let in_swing = elapsed_ms >= windup_ms / 2 && elapsed_ms <= windup_ms + active_ms;
                in_swing
                    && (stats.hyper_armor
                        || matches!(
                            kind,
                            AttackKind::Heavy
                                | AttackKind::ChargedHeavy { .. }
                                | AttackKind::GuardCounter
                                | AttackKind::ShieldBash(_)
                                | AttackKind::WeaponArt(_)
                        ))
            }
            _ => false,
        }
    }

    #[inline]
    pub fn can_act(&self) -> bool {
        matches!(self.action, PlayerAction::Idle)
    }

    pub fn try_start_dodge(&mut self, move_dir: Vec3) -> bool {
        if !self.can_act() {
            return false;
        }
        let tier = self.roll_tier();
        let roll_cost = tier.stamina_cost();
        if self.stamina < 12.0 {
            return false;
        }
        self.stamina = (self.stamina - roll_cost).max(0.0);
        self.stamina_regen_delay = match tier {
            RollTier::Fast => 0.40,
            RollTier::Mid => 0.48,
            RollTier::Fat => 0.62,
        };
        self.is_guarding = false;
        self.roll_dir = if move_dir.length_squared() > 0.01 {
            move_dir.normalize()
        } else {
            self.forward()
        };
        self.yaw = self.roll_dir.x.atan2(self.roll_dir.z);
        self.action = PlayerAction::Rolling {
            elapsed: 0,
            duration_ms: tier.duration_ms(),
        };
        self.iframe_timer = tier.iframe_sec();
        self.dodges_triggered += 1;
        true
    }

    pub fn try_start_jump(&mut self) -> bool {
        if !self.can_act() {
            return false;
        }
        if !self.is_grounded && self.coyote_timer <= 0.0 {
            self.jump_buffer_timer = 0.14;
            return false;
        }
        if self.stamina < 8.0 {
            return false;
        }
        self.stamina = (self.stamina - 10.0).max(0.0);
        self.stamina_regen_delay = 0.35;
        self.is_guarding = false;
        self.vel_y = 8.8;
        self.jump_sprint_boost = if self.is_sprinting { 1.18 } else { 1.0 };
        self.is_grounded = false;
        self.coyote_timer = 0.0;
        self.jump_buffer_timer = 0.0;
        self.jumps_triggered += 1;
        true
    }

    pub fn try_start_attack(&mut self, heavy: bool) -> Result<(), &'static str> {
        if !self.can_act() {
            return Err("Busy");
        }
        let airborne = !self.is_grounded;
        if self.right_hand_unarmed {
            // Fast, snappy bare-fist boxing combo & heavy uppercut!
            let cost = if heavy { 16.0 } else { 10.0 };
            if self.stamina < cost * 0.65 {
                return Err("Insufficient stamina");
            }
            self.stamina = (self.stamina - cost).max(0.0);
            self.stamina_regen_delay = 0.42;
            self.is_guarding = false;
            let (windup_ms, active_ms, recovery_ms) = if heavy {
                (195, 110, 210)
            } else {
                (95, 90, 145)
            };
            let kind = if airborne {
                self.combo_step = 0;
                if self.vel_y > -2.0 {
                    self.vel_y = -2.0;
                }
                if heavy { AttackKind::JumpHeavy } else { AttackKind::JumpLight }
            } else if heavy {
                self.combo_step = 0;
                AttackKind::Heavy
            } else {
                let step = self.combo_step;
                self.combo_step = (self.combo_step + 1) % 3;
                self.combo_reset_timer = 1.1;
                AttackKind::Light(step)
            };
            self.action = PlayerAction::Attacking {
                kind,
                elapsed_ms: 0,
                windup_ms,
                active_ms,
                recovery_ms,
                hit_emitted: false,
            };
            return Ok(());
        }
        let stats = self.active_weapon().stats();
        let tf = if self.weapon_transformed { stats.trick_form } else { None };
        let tf_stam = tf.map_or(1.0, |t| t.stamina_mult);
        let tf_wind = tf.map_or(1.0, |t| t.windup_mult);
        let cost = (if heavy {
            stats.heavy_stamina_cost
        } else {
            stats.stamina_cost
        }) * tf_stam;
        if self.stamina < cost * 0.65 {
            return Err("Insufficient stamina");
        }
        self.stamina = (self.stamina - cost).max(0.0);
        self.stamina_regen_delay = 0.55;
        self.is_guarding = false;

        let mult = if heavy { 1.35 } else { 1.0 };
        let air_speed = if airborne { 0.85 } else { 1.0 };
        let windup_ms = (stats.windup_sec * 1000.0 * mult * air_speed * tf_wind).round() as u32;
        let active_ms = (stats.active_sec * 1000.0).round().max(90.0) as u32;
        let recovery_ms = (stats.recovery_sec * 1000.0 * mult * tf_wind.sqrt()).round() as u32;
        let kind = if airborne {
            self.combo_step = 0;
            if self.vel_y > -2.0 {
                self.vel_y = -2.0; // Commit into downward aerial plunge!
            }
            if heavy {
                AttackKind::JumpHeavy
            } else {
                AttackKind::JumpLight
            }
        } else if heavy {
            self.combo_step = 0;
            AttackKind::Heavy
        } else {
            let step = self.combo_step;
            self.combo_step = (self.combo_step + 1) % 3;
            self.combo_reset_timer = 1.2;
            AttackKind::Light(step)
        };

        self.action = PlayerAction::Attacking {
            kind,
            elapsed_ms: 0,
            windup_ms,
            active_ms,
            recovery_ms,
            hit_emitted: false,
        };
        Ok(())
    }

    /// Begins Hold-to-Charge Heavy Attack (or fires an instant Guard-Counter if just blocked!).
    pub fn try_start_charge_heavy(&mut self) -> Result<(), &'static str> {
        if !self.can_act() {
            return Err("Busy");
        }
        // Airborne Heavy is an instant Jump Heavy plunge!
        if !self.is_grounded || self.right_hand_unarmed {
            return self.try_start_attack(true);
        }
        // Instant Guard-Counter if blocking an enemy strike within the last 0.65s!
        if self.guard_counter_window > 0.0 {
            let stats = self.active_weapon().stats();
            let cost = stats.heavy_stamina_cost * 0.85;
            if self.stamina < cost * 0.6 {
                return Err("Insufficient stamina");
            }
            self.stamina = (self.stamina - cost).max(0.0);
            self.stamina_regen_delay = 0.50;
            self.guard_counter_window = 0.0;
            self.is_guarding = false;
            self.action = PlayerAction::Attacking {
                kind: AttackKind::GuardCounter,
                elapsed_ms: 0,
                windup_ms: (stats.windup_sec * 850.0).round().max(110.0) as u32,
                active_ms: 140,
                recovery_ms: 240,
                hit_emitted: false,
            };
            return Ok(());
        }
        let stats = self.active_weapon().stats();
        if self.stamina < stats.heavy_stamina_cost * 0.65 {
            return Err("Insufficient stamina");
        }
        self.is_guarding = false;
        let max_charge_ms = (720.0 + stats.weight * 18.0).clamp(680.0, 1050.0) as u32;
        self.action = PlayerAction::Charging {
            elapsed_ms: 0,
            max_charge_ms,
            is_left: false,
            is_magic: false,
        };
        Ok(())
    }

    /// Releases a held Charge Heavy Attack, scaling damage & poise smoothly from tap -> 100% charged!
    pub fn release_charge_attack(&mut self) -> Option<u8> {
        let PlayerAction::Charging {
            elapsed_ms,
            max_charge_ms,
            is_magic,
            ..
        } = self.action
        else {
            return None;
        };
        if is_magic {
            return None;
        }
        let stats = self.active_weapon().stats();
        let tf = if self.weapon_transformed { stats.trick_form } else { None };
        let tf_stam = tf.map_or(1.0, |t| t.stamina_mult);
        let ratio = (elapsed_ms as f32 / max_charge_ms.max(1) as f32).clamp(0.0, 1.0);
        let pct = (ratio * 100.0).round() as u8;
        let cost = stats.heavy_stamina_cost * tf_stam * (1.0 + 0.30 * ratio);
        self.stamina = (self.stamina - cost).max(0.0);
        self.stamina_regen_delay = 0.62;
        self.combo_step = 0;

        let kind = if elapsed_ms < 190 {
            AttackKind::Heavy
        } else {
            AttackKind::ChargedHeavy {
                charge_ratio_pct: pct,
            }
        };
        let windup_ms = if elapsed_ms < 190 {
            (stats.windup_sec * 1200.0).round() as u32
        } else {
            // Already coiled during charge -> explosive fast release!
            (stats.windup_sec * 520.0).round().max(85.0) as u32
        };
        let active_ms = (stats.active_sec * 1150.0).round().max(105.0) as u32;
        let recovery_ms = (stats.recovery_sec * (1200.0 + 350.0 * ratio)).round() as u32;
        self.action = PlayerAction::Attacking {
            kind,
            elapsed_ms: 0,
            windup_ms,
            active_ms,
            recovery_ms,
            hit_emitted: false,
        };
        Some(pct)
    }

    /// Independent Left-Hand Attack (`H` / LB+RB):
    /// - Equipped Shield -> **Shield Bash / Greatshield Slam** (deals STR damage + Bleed/Fire + active guard!)
    /// - Equipped Left-Hand Weapon -> **Dual Powerstance Strike** (if paired with melee RH) or **Left Weapon Strike**!
    pub fn try_start_left_hand_attack(&mut self) -> Result<&'static str, &'static str> {
        if !self.can_act() {
            return Err("Busy");
        }
        match self.active_left_hand() {
            HandEquipment::Shield(sid) => {
                let s = sid.stats();
                if self.stamina < s.bash_stamina * 0.65 {
                    return Err("Insufficient stamina for Shield Bash");
                }
                self.stamina = (self.stamina - s.bash_stamina).max(0.0);
                self.stamina_regen_delay = 0.52;
                self.is_guarding = false;
                let (w, a, r) = if s.is_greatshield {
                    (230, 150, 290)
                } else {
                    (145, 130, 210)
                };
                self.action = PlayerAction::Attacking {
                    kind: AttackKind::ShieldBash(sid),
                    elapsed_ms: 0,
                    windup_ms: w,
                    active_ms: a,
                    recovery_ms: r,
                    hit_emitted: false,
                };
                Ok(if s.is_greatshield { "Greatshield Slam" } else { "Shield Bash" })
            }
            HandEquipment::Weapon(lwid) => {
                let lstats = lwid.stats();
                let rstats = self.active_weapon().stats();
                let powerstance = !rstats.is_ranged && !lstats.is_ranged;
                let cost = if powerstance {
                    (lstats.stamina_cost + rstats.stamina_cost) * 0.72
                } else {
                    lstats.stamina_cost
                };
                if self.stamina < cost * 0.65 {
                    return Err("Insufficient stamina");
                }
                self.stamina = (self.stamina - cost).max(0.0);
                self.stamina_regen_delay = 0.55;
                self.is_guarding = false;
                let kind = if powerstance {
                    AttackKind::DualPowerstance
                } else {
                    AttackKind::LeftWeaponLight
                };
                let windup_ms = (lstats.windup_sec * 1000.0).round().max(90.0) as u32;
                let active_ms = (lstats.active_sec * 1000.0).round().max(100.0) as u32;
                let recovery_ms = (lstats.recovery_sec * 1050.0).round() as u32;
                self.action = PlayerAction::Attacking {
                    kind,
                    elapsed_ms: 0,
                    windup_ms,
                    active_ms,
                    recovery_ms,
                    hit_emitted: false,
                };
                Ok(if powerstance { "Dual Powerstance Strike" } else { "Left-Hand Strike" })
            }
            HandEquipment::Catalyst(_) => {
                Err("Press G to cast spells with your Catalyst")
            }
            HandEquipment::Empty => {
                if self.stamina < 10.0 {
                    return Err("Insufficient stamina");
                }
                self.stamina = (self.stamina - 10.0).max(0.0);
                self.stamina_regen_delay = 0.40;
                self.action = PlayerAction::Attacking {
                    kind: AttackKind::LeftWeaponLight,
                    elapsed_ms: 0,
                    windup_ms: 100,
                    active_ms: 100,
                    recovery_ms: 170,
                    hit_emitted: false,
                };
                Ok("Left Fist Jab")
            }
        }
    }

    pub fn try_start_parry_or_art(&mut self, force_parry: bool) -> Result<bool, &'static str> {
        if !self.can_act() {
            return Err("Busy");
        }
        let stats = self.active_weapon().stats();
        if !force_parry {
            if let Some(art) = stats.weapon_art {
                if self.stamina < art.stamina_cost * 0.65 {
                    return Err("Insufficient stamina for Weapon Art");
                }
                self.stamina = (self.stamina - art.stamina_cost).max(0.0);
                self.fp = (self.fp - art.fp_cost).max(0.0);
                self.stamina_regen_delay = 0.65;
                self.is_guarding = false;
                if art.iframe_duration_sec > 0.0 {
                    self.iframe_timer = art.iframe_duration_sec;
                }
                self.action = PlayerAction::Attacking {
                    kind: AttackKind::WeaponArt(art.kind),
                    elapsed_ms: 0,
                    windup_ms: 170,
                    active_ms: 140,
                    recovery_ms: 280,
                    hit_emitted: false,
                };
                return Ok(true); // true = weapon art
            }
        }
        if self.stamina < 10.0 {
            return Err("Insufficient stamina");
        }
        self.stamina = (self.stamina - 12.0).max(0.0);
        self.stamina_regen_delay = 0.45;
        self.is_guarding = false;
        let parry_window = self
            .equipped_shield()
            .map_or(200, |s| s.stats().parry_window_ms);
        self.action = PlayerAction::Parrying {
            elapsed_ms: 0,
            window_ms: parry_window,
            recovery_ms: 210,
        };
        Ok(false) // false = parry
    }

    pub fn try_start_use_item(&mut self) -> Result<ItemId, &'static str> {
        if !self.can_act() {
            return Err("Busy");
        }
        let Some(item) = self.item_belt.active_item_id() else {
            return Err("No item selected");
        };
        if self.item_belt.carried_count(item) == 0 {
            return Err("No item charges remaining");
        }
        if item == ItemId::AshenVial && self.hp >= self.max_hp - 0.5 {
            return Err("HP already full");
        }
        if item == ItemId::AshenManaPhial && self.fp >= self.max_fp - 0.5 {
            return Err("FP already full");
        }
        self.is_guarding = false;
        let (trigger_ms, total_ms) = match item {
            ItemId::AshenVial | ItemId::AshenManaPhial => (260, 600),
            ItemId::LumenFlashbang | ItemId::PitchFirebomb | ItemId::ThrowingDagger => (110, 320),
            ItemId::BloodResin | ItemId::CinderResin | ItemId::RimeResin => (220, 480),
            ItemId::CinderShard => (140, 300),
        };
        self.action = PlayerAction::UsingItem {
            item,
            elapsed_ms: 0,
            trigger_ms,
            total_ms,
            triggered: false,
        };
        Ok(item)
    }

    pub fn rest_at_tomb(&mut self) {
        self.hp = self.max_hp;
        self.fp = self.max_fp;
        self.stamina = self.max_stamina;
        self.poise = self.max_poise;
        self.bleed_buildup = 0.0;
        self.guard_broken = false;
        self.action = PlayerAction::Idle;
        self.fall_start_y = None;
        self.lava_tick_timer = 0.0;
        self.item_belt.rest_at_tomb();
    }

    /// Ensures loaded save coordinates sit on walkable terrain and clear of solid walls;
    /// falls back to the nearest valid ground within 3m or the last Iron Spike Tomb.
    pub fn validate_loaded_position(
        &mut self,
        world: &crate::game::world3d::World3D,
        unlocked_shortcuts: &[bool],
        defeated_bosses: &[bool],
        destroyed_walls: &[bool],
        last_tomb: usize,
    ) {
        let is_valid = |p: Vec3| -> Option<(f32, ZoneId)> {
            let (gy, gz) = world.sample_ground_full(p.x, p.y, p.z, unlocked_shortcuts, destroyed_walls)?;
            if (gy - p.y).abs() > 1.5 {
                return None;
            }
            let cand = Vec3::new(p.x, gy, p.z);
            if world.point_intersects_solid_wall(cand, 0.45, unlocked_shortcuts, defeated_bosses, destroyed_walls) {
                return None;
            }
            Some((gy, gz))
        };

        if let Some((gy, gz)) = is_valid(self.pos) {
            self.pos.y = gy;
            self.zone = gz;
            self.last_safe_pos = self.pos;
            return;
        }

        // Search small spiral offsets around the saved point (max 3m)
        for ring in 1..=6 {
            let rad = ring as f32 * 0.5;
            for step in 0..12 {
                let ang = (step as f32) * (std::f32::consts::TAU / 12.0);
                let probe = Vec3::new(
                    self.pos.x + ang.cos() * rad,
                    self.pos.y,
                    self.pos.z + ang.sin() * rad,
                );
                if let Some((gy, gz)) = is_valid(probe) {
                    self.pos = Vec3::new(probe.x, gy, probe.z);
                    self.zone = gz;
                    self.last_safe_pos = self.pos;
                    return;
                }
            }
        }

        // Fallback to last rested Iron Spike Tomb or zone spawn
        if let Some(tomb) = world.tombs.get(last_tomb).or_else(|| world.tombs.first()) {
            self.pos = tomb.stand_pos;
            self.zone = tomb.zone;
        } else {
            self.pos = self.zone.spawn_pos();
        }
        self.vel_y = 0.0;
        self.is_grounded = true;
        self.fall_start_y = None;
        self.last_safe_pos = self.pos;
    }

    /// Builds the animated `ActorPose` for 3D rendering of the player character.
    pub fn build_pose(&self) -> ActorPose {
        let w_stats = self.active_weapon().stats();
        let two_hand = self.is_two_handing_weapon();
        let (has_shield, shield_style, left_weapon_mesh, left_catalyst_style) = if two_hand {
            // Two-handing: an equipped shield is slung on the hip, not dropped.
            match self.active_left_hand() {
                HandEquipment::Shield(sid) => (true, sid.index() as u8, None, None),
                _ => (false, 2, None, None),
            }
        } else {
            match self.active_left_hand() {
                HandEquipment::Shield(sid) => {
                    (self.right_hand_unarmed || !w_stats.is_ranged, sid.index() as u8, None, None)
                }
                HandEquipment::Weapon(wid) => (false, 2, Some(WeaponMeshKind::from_index(wid.index())), None),
                HandEquipment::Catalyst(cid) => (false, 2, None, Some(cid.index() as u8)),
                HandEquipment::Empty => (false, 2, None, None),
            }
        };
        let climb_mode = match self.climb_state {
            PlayerClimbState::None => 0,
            PlayerClimbState::LedgeHang { .. } => 1,
            PlayerClimbState::PoleClimb { sliding: true, .. } => 3,
            PlayerClimbState::PoleClimb { sliding: false, .. } => 2,
            PlayerClimbState::SurfaceClimb { sliding: true, .. } => 3,
            PlayerClimbState::SurfaceClimb { sliding: false, .. } => 4,
        };
        let mut pose = ActorPose {
            walk_phase: self.walk_phase,
            move_blend: self.move_blend,
            sprint_blend: self.sprint_blend,
            airborne: !self.is_grounded && climb_mode == 0,
            vel_y: self.vel_y,
            land_squash: self.land_squash,
            climb_mode,
            climb_phase: self.climb_phase,
            guard: self.is_guarding,
            hit_flash: self.hit_flash_timer > 0.0,
            has_shield,
            shield_style,
            left_weapon_mesh,
            left_catalyst_style,
            resin_color: if self.right_hand_unarmed {
                None
            } else {
                self.active_resin.as_ref().map(|r| match r.element {
                    crate::game::weapons::ElementKind::Fire => crate::engine::terminal::Rgb::EMBER,
                    crate::game::weapons::ElementKind::Frost => crate::engine::terminal::Rgb::PALE_FLAME,
                    _ => crate::engine::terminal::Rgb::BLOOD,
                })
            },
            armor_style: ArmorMeshStyle::from_index(self.armor_loadout.torso.index()),
            head_style: self.armor_loadout.piece_opt(ArmorSlot::Head).map(|a| ArmorMeshStyle::from_index(a.index())),
            gloves_style: self.armor_loadout.piece_opt(ArmorSlot::Gloves).map(|a| ArmorMeshStyle::from_index(a.index())),
            legs_style: self.armor_loadout.piece_opt(ArmorSlot::Legs).map(|a| ArmorMeshStyle::from_index(a.index())),
            boots_style: self.armor_loadout.piece_opt(ArmorSlot::Boots).map(|a| ArmorMeshStyle::from_index(a.index())),
            unequipped_slots: self.armor_loadout.unequipped,
            clothes_style: self.armor_loadout.clothes.index(),
            hair_style: self.armor_loadout.hair.index(),
            hair_color: self.armor_loadout.hair_color.rgb(),
            cape_style: Some(self.armor_loadout.cape.index() as u8),
            weapon_anim: if self.right_hand_unarmed {
                WeaponAnimKind::DaggerFlurry
            } else {
                self.weapon_anim_kind()
            },
            weapon_weight: if self.right_hand_unarmed { 0.8 } else { w_stats.weight },
            roll_tier: self.roll_tier().index(),
            weapon_transformed: !self.right_hand_unarmed && self.weapon_transformed,
            unarmed: self.right_hand_unarmed,
            force_two_handed: two_hand,
            hand_lantern: self.hand_lantern && !self.swimming,
            ..Default::default()
        };

        match self.action {
            PlayerAction::Rolling {
                elapsed,
                duration_ms,
            } => {
                pose.roll_t = (elapsed as f32 / duration_ms.max(1) as f32).clamp(0.0, 1.0);
            }
            PlayerAction::Charging {
                elapsed_ms,
                max_charge_ms,
                is_magic,
                ..
            } => {
                pose.charge_t = (elapsed_ms as f32 / max_charge_ms.max(1) as f32).clamp(0.05, 1.0);
                pose.charge_is_magic = is_magic;
            }
            PlayerAction::Attacking {
                kind,
                elapsed_ms,
                windup_ms,
                active_ms,
                recovery_ms,
                ..
            } => {
                let total = (windup_ms + active_ms + recovery_ms).max(1) as f32;
                let progress = (elapsed_ms as f32 / total).clamp(0.01, 1.0);
                pose.windup_frac = (windup_ms as f32 / total).clamp(0.14, 0.52);
                pose.active_end_frac =
                    ((windup_ms + active_ms) as f32 / total).clamp(pose.windup_frac + 0.12, 0.85);
                match kind {
                    AttackKind::Light(c) => {
                        pose.attack_t = progress;
                        pose.attack_combo = c % 3;
                        pose.attack_kind_tag = c % 3;
                    }
                    AttackKind::Heavy
                    | AttackKind::ChargedHeavy { .. }
                    | AttackKind::GuardCounter
                    | AttackKind::JumpHeavy => {
                        pose.attack_t = progress;
                        pose.attack_combo = 2;
                        pose.attack_kind_tag = 3;
                    }
                    AttackKind::JumpLight => {
                        pose.attack_t = progress;
                        pose.attack_combo = 1;
                        pose.attack_kind_tag = 2;
                    }
                    AttackKind::TransformAttack => {
                        pose.attack_t = progress;
                        pose.attack_combo = 2;
                        pose.attack_kind_tag = 3;
                    }
                    AttackKind::LeftWeaponLight | AttackKind::ShieldBash(_) => {
                        pose.left_attack_t = progress;
                    }
                    AttackKind::DualPowerstance | AttackKind::CastSpell { .. } => {
                        pose.attack_t = progress;
                        pose.left_attack_t = progress;
                        pose.attack_combo = 1;
                        pose.attack_kind_tag = 3;
                    }
                    AttackKind::WeaponArt(_) => {
                        pose.attack_t = progress;
                        pose.attack_combo = 2;
                        pose.attack_kind_tag = 4;
                    }
                }
            }
            PlayerAction::Parrying {
                elapsed_ms,
                window_ms,
                recovery_ms,
            } => {
                pose.guard = true;
                let total = (window_ms + recovery_ms).max(1) as f32;
                pose.attack_t = (elapsed_ms as f32 / total).clamp(0.01, 0.7);
            }
            PlayerAction::Staggered { remaining_ms } => {
                pose.stagger_t = (remaining_ms as f32 / 550.0).clamp(0.1, 1.0);
            }
            PlayerAction::UsingItem {
                item,
                elapsed_ms,
                total_ms,
                ..
            } => {
                pose.use_item_t = (elapsed_ms as f32 / total_ms.max(1) as f32).clamp(0.01, 1.0);
                pose.use_item_is_throw = matches!(
                    item,
                    ItemId::LumenFlashbang | ItemId::PitchFirebomb | ItemId::ThrowingDagger
                );
            }
            _ => {}
        }
        pose
    }

    pub fn weapon_mesh_kind(&self) -> WeaponMeshKind {
        WeaponMeshKind::from_index(self.active_weapon().index())
    }

    /// Generates a progressive 3D slash ribbon tracking the actual animated blade tip
    /// across the current swing window, returning `(world_pts, ribbon_width, trail_color)`.
    pub fn active_slash_arc(&self) -> Option<(Vec<Vec3>, f32, crate::engine::terminal::Rgb)> {
        let PlayerAction::Attacking {
            elapsed_ms,
            windup_ms,
            active_ms,
            recovery_ms,
            ..
        } = self.action
        else {
            return None;
        };
        if elapsed_ms < windup_ms.saturating_sub(25) || elapsed_ms > windup_ms + active_ms + 75 {
            return None;
        }
        if self.right_hand_unarmed {
            return None;
        }
        let stats = self.active_weapon().stats();
        if stats.is_ranged {
            return None;
        }

        let base_pose = self.build_pose();
        let total = (windup_ms + active_ms + recovery_ms).max(1) as f32;
        let cur_t = (elapsed_ms as f32 / total).clamp(0.01, 1.0);
        let span = ((active_ms as f32 / total) * 1.15).clamp(0.14, 0.36);
        let t_start = (cur_t - span).max(base_pose.windup_frac * 0.80);
        if cur_t - t_start < 0.02 {
            return None;
        }

        let w_kind = self.weapon_mesh_kind();
        let p_mat = Mat4::from_translation(self.pos) * Mat4::from_rotation_y(self.yaw);
        let steps = 9usize;
        let mut pts = Vec::with_capacity(steps);
        for i in 0..steps {
            let frac = i as f32 / (steps - 1) as f32;
            let sample_t = t_start + (cur_t - t_start) * frac;
            let sample_pose = ActorPose {
                attack_t: sample_t,
                ..base_pose
            };
            let (base_l, tip_l) = compute_player_weapon_segment_local(&sample_pose, w_kind);
            // Bias slightly toward outer blade tip for clean, dramatic arc readability
            let pt_l = base_l.lerp(tip_l, 0.82);
            pts.push(p_mat.transform_point3(pt_l));
        }

        let weight_norm = ((stats.weight - 2.0) / 19.0).clamp(0.0, 1.0);
        let ribbon_width = 0.14 + weight_norm * 0.24;

        let col = if let Some(ref resin) = self.active_resin {
            match resin.element {
                crate::game::weapons::ElementKind::Fire => crate::engine::terminal::Rgb::EMBER,
                crate::game::weapons::ElementKind::Frost => crate::engine::terminal::Rgb::PALE_FLAME,
                _ => crate::engine::terminal::Rgb::BLOOD,
            }
        } else {
            stats.active_trail_color(self.weapon_transformed)
        };
        Some((pts, ribbon_width, col))
    }
}

#[cfg(test)]
mod trick_tests {
    use super::*;

    #[test]
    fn trick_weapon_transforms_idle_and_chains_mid_combo_transform_attack() {
        let mut save = SaveData::default();
        save.primary_weapon = WeaponId::SawCleaver;
        save.unlocked_weapons = vec![WeaponId::SawCleaver];
        let mut p = Player::from_save(&save);
        assert!(!p.weapon_transformed);

        let (name, is_atk) = p.try_trick_transform().expect("idle transform");
        assert_eq!(name, "Extended Pole-Saw");
        assert!(!is_atk);
        assert!(p.weapon_transformed);

        // Mid-combo transform triggers TransformAttack and flips form back!
        p.try_start_attack(false).expect("start light attack");
        if let PlayerAction::Attacking { elapsed_ms, windup_ms, .. } = &mut p.action {
            *elapsed_ms = *windup_ms + 20;
        }
        let (name2, is_atk2) = p.try_trick_transform().expect("mid-combo transform attack");
        assert_eq!(name2, "Saw Cleaver");
        assert!(is_atk2);
        assert!(!p.weapon_transformed);
        assert!(matches!(
            p.action,
            PlayerAction::Attacking { kind: AttackKind::TransformAttack, .. }
        ));
    }
}
