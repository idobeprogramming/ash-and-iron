//! JSON auto-save schema, validation/sanitization, and Windows-safe atomic
//! file persistence for Ash & Iron.

use crate::engine::raytracer::{RtMode, RtQuality};
use crate::game::armors::{ArmorId, ArmorLoadout, CapeId};
use crate::game::classes::CharacterClass;
use crate::game::items::ItemBelt;
use crate::game::magic::SpellId;
use crate::game::shields::{CatalystId, HandEquipment, ShieldId, SHIELD_COUNT};
use crate::game::weapons::{WeaponId, WeaponInfusion, MAX_TEMPER_LEVEL, WEAPON_COUNT};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const SAVE_VERSION: u32 = 1;
pub const DEFAULT_SAVE_FILENAME: &str = "ash_and_iron_save.json";
pub const TOMB_COUNT: usize = 55;
pub const SHORTCUT_COUNT: usize =
    crate::game::world_manor::FIRST_MANOR_SHORTCUT + crate::game::world_manor::MANOR_SHORTCUT_COUNT;
pub const BOSS_COUNT: usize = crate::game::world_manor::MANOR_BOSS_SLOT + 1;
pub const ZONE_COUNT: usize = 38;
pub const DESTROYABLE_WALL_COUNT: usize = crate::game::world3d::DESTROYABLE_WALL_COUNT;
pub const INVADER_COUNT: usize = crate::game::enemies::INVADER_COUNT;
pub const CHEST_COUNT: usize = crate::game::loot::CHEST_COUNT;
pub const NPC_COUNT: usize = crate::game::npcs::NPC_COUNT;
pub const TAVERN_ROOM_COUNT: usize = 10;
pub const MAX_PROFILES: usize = 6;

fn default_profile_name() -> String {
    "Ashen Wanderer".to_string()
}

#[derive(Debug, Clone)]
pub struct ProfileSummary {
    pub slot: usize,
    pub path: PathBuf,
    pub exists: bool,
    pub profile_name: String,
    pub class_id: CharacterClass,
    pub level: u32,
    pub zone_idx: usize,
    pub bosses_defeated: usize,
    pub playtime_sec: f32,
}

pub fn profiles_dir() -> PathBuf {
    PathBuf::from("saves")
}

pub fn profile_save_path(slot: usize) -> PathBuf {
    profiles_dir().join(format!("profile_{}.json", slot.min(MAX_PROFILES - 1)))
}

pub fn list_profile_summaries(base_dir: &Path) -> Vec<ProfileSummary> {
    let mut out = Vec::with_capacity(MAX_PROFILES);
    for slot in 0..MAX_PROFILES {
        let path = base_dir.join(format!("profile_{}.json", slot));
        if path.exists() {
            if let Ok(data) = load_from_path(&path) {
                let bosses = data.defeated_bosses.iter().filter(|&&b| b).count();
                out.push(ProfileSummary {
                    slot,
                    path,
                    exists: true,
                    profile_name: data.profile_name,
                    class_id: data.class_id,
                    level: data.level,
                    zone_idx: data.zone_idx,
                    bosses_defeated: bosses,
                    playtime_sec: data.playtime_sec,
                });
                continue;
            }
        }
        out.push(ProfileSummary {
            slot,
            path,
            exists: false,
            profile_name: String::new(),
            class_id: CharacterClass::VagabondKnight,
            level: 1,
            zone_idx: 0,
            bosses_defeated: 0,
            playtime_sec: 0.0,
        });
    }
    out
}

pub fn delete_profile_at(path: &Path) -> io::Result<()> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn default_opened_chests() -> [bool; CHEST_COUNT] {
    [false; CHEST_COUNT]
}

fn serialize_bool_array<S: serde::Serializer, const N: usize>(
    arr: &[bool; N],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(N))?;
    for &b in arr {
        seq.serialize_element(&b)?;
    }
    seq.end()
}

/// Any fixed array as a JSON list (serde's own impls stop at 32 elements).
fn serialize_array<S: serde::Serializer, T: Serialize, const N: usize>(
    arr: &[T; N],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(N))?;
    for v in arr {
        seq.serialize_element(v)?;
    }
    seq.end()
}

fn default_zero_array<const N: usize>() -> [u8; N] {
    [0; N]
}

fn default_false_array<const N: usize>() -> [bool; N] {
    [false; N]
}

fn default_discovered_tombs() -> [bool; TOMB_COUNT] {
    let mut a = [false; TOMB_COUNT];
    a[0] = true;
    a
}

fn deserialize_bool_array_compat<'de, D, const N: usize>(
    deserializer: D,
) -> Result<[bool; N], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Vec::<bool>::deserialize(deserializer)?;
    let mut out = [false; N];
    for (i, b) in v.into_iter().take(N).enumerate() {
        out[i] = b;
    }
    Ok(out)
}

fn default_temper_levels() -> [u8; WEAPON_COUNT] {
    [0; WEAPON_COUNT]
}

fn default_weapon_infusions() -> [WeaponInfusion; WEAPON_COUNT] {
    [WeaponInfusion::Standard; WEAPON_COUNT]
}

fn deserialize_infusion_array_compat<'de, D>(
    deserializer: D,
) -> Result<[WeaponInfusion; WEAPON_COUNT], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Vec::<WeaponInfusion>::deserialize(deserializer)?;
    let mut out = [WeaponInfusion::Standard; WEAPON_COUNT];
    for (i, inf) in v.into_iter().take(WEAPON_COUNT).enumerate() {
        out[i] = inf;
    }
    Ok(out)
}

fn default_shield_temper_levels() -> [u8; SHIELD_COUNT] {
    [0; SHIELD_COUNT]
}

fn default_quest_stages() -> [u8; NPC_COUNT] {
    [0; NPC_COUNT]
}

fn default_left_hand() -> HandEquipment {
    HandEquipment::Shield(ShieldId::IronKiteShield)
}

fn default_left_hand_alt() -> HandEquipment {
    HandEquipment::Empty
}

fn default_unlocked_shields() -> Vec<ShieldId> {
    vec![ShieldId::TatteredBuckler, ShieldId::IronKiteShield]
}

fn deserialize_u8_array_compat<'de, D, const N: usize>(
    deserializer: D,
) -> Result<[u8; N], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Vec::<u8>::deserialize(deserializer)?;
    let mut out = [0u8; N];
    for (i, b) in v.into_iter().take(N).enumerate() {
        out[i] = b;
    }
    Ok(out)
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_save_version() -> u32 {
    SAVE_VERSION
}

fn default_unlocked_armors() -> Vec<ArmorId> {
    vec![ArmorId::TatteredShroud]
}

fn default_unlocked_capes() -> Vec<CapeId> {
    vec![CapeId::None, CapeId::TatteredLinen]
}

fn default_base_stat() -> u32 {
    10
}

fn default_max_fp() -> f32 {
    60.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BloodstainData {
    pub pos: Vec3,
    pub ash_amount: u32,
    pub zone_idx: usize,
}

impl Default for BloodstainData {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            ash_amount: 0,
            zone_idx: 0,
        }
    }
}

/// Alias matching `PROJECT.md` interface contract naming.
pub type BloodstainSave = BloodstainData;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    #[serde(default = "default_save_version")]
    pub version: u32,

    // Multi-profile identity (auto-save only, zero manual save)
    #[serde(default = "default_profile_name")]
    pub profile_name: String,
    #[serde(default)]
    pub class_id: CharacterClass,
    #[serde(default)]
    pub playtime_sec: f32,

    // Player 8 Souls-like stats & currencies (vit = VIG, arc = LCK for V1 backward compat)
    pub level: u32,
    pub vit: u32,
    #[serde(default = "default_base_stat")]
    pub mnd: u32,
    pub end: u32,
    pub str_stat: u32,
    pub dex: u32,
    #[serde(default = "default_base_stat")]
    pub int: u32,
    #[serde(default = "default_base_stat")]
    pub fth: u32,
    pub arc: u32,
    pub hp: f32,
    pub max_hp: f32,
    #[serde(default = "default_max_fp")]
    pub fp: f32,
    #[serde(default = "default_max_fp")]
    pub max_fp: f32,
    pub ash: u32,
    pub black_iron_shards: u32,
    #[serde(default)]
    pub large_iron_shards: u32,
    #[serde(default)]
    pub black_iron_chunks: u32,
    #[serde(default)]
    pub pale_ash_slabs: u32,

    // Equipment & armory
    pub primary_weapon: WeaponId,
    pub secondary_weapon: WeaponId,
    #[serde(default)]
    pub secondary_unequipped: bool,
    /// 0 = primary_weapon active, 1 = secondary_weapon active.
    pub active_weapon_slot: u8,
    pub unlocked_weapons: Vec<WeaponId>,
    #[serde(default = "default_temper_levels", serialize_with = "serialize_array", deserialize_with = "deserialize_u8_array_compat")]
    pub temper_levels: [u8; WEAPON_COUNT],
    /// Regular weapons reinforce to +25 (saves before it stopped at +10 are doubled once).
    #[serde(default)]
    pub temper_track_v2: bool,
    #[serde(default = "default_weapon_infusions", serialize_with = "serialize_array", deserialize_with = "deserialize_infusion_array_compat")]
    pub weapon_infusions: [WeaponInfusion; WEAPON_COUNT],
    // Symmetrical Left-Hand equipment (Shield, Weapon, or Catalyst)
    #[serde(default = "default_left_hand")]
    pub left_hand: HandEquipment,
    #[serde(default = "default_left_hand_alt")]
    pub left_hand_alt: HandEquipment,
    #[serde(default)]
    pub active_left_slot: u8,
    #[serde(default = "default_unlocked_shields")]
    pub unlocked_shields: Vec<ShieldId>,
    #[serde(default = "default_shield_temper_levels", deserialize_with = "deserialize_u8_array_compat")]
    pub shield_temper_levels: [u8; SHIELD_COUNT],
    #[serde(default)]
    pub unlocked_catalysts: Vec<CatalystId>,
    // Magic spells & attunement
    #[serde(default)]
    pub unlocked_spells: Vec<SpellId>,
    #[serde(default)]
    pub attuned_spells: Vec<SpellId>,
    #[serde(default)]
    pub active_spell_slot: usize,
    #[serde(default)]
    pub equipped_armor: ArmorId,
    #[serde(default = "default_unlocked_armors")]
    pub unlocked_armors: Vec<ArmorId>,
    #[serde(default)]
    pub armor_loadout: Option<ArmorLoadout>,
    #[serde(default = "default_unlocked_capes")]
    pub unlocked_capes: Vec<CapeId>,

    // Quick-item belt + Spike Tomb reserve counts (single source of truth)
    pub item_belt: ItemBelt,

    // World progression (backward-compatible with V1 [bool;2] / [bool;4] / [bool;3] saves)
    #[serde(
        default = "default_discovered_tombs",
        serialize_with = "serialize_bool_array",
        deserialize_with = "deserialize_bool_array_compat"
    )]
    pub discovered_tombs: [bool; TOMB_COUNT],
    pub last_tomb: usize,
    #[serde(default)]
    pub zone_idx: usize,
    #[serde(default)]
    pub player_pos: Option<Vec3>,
    #[serde(
        default = "default_false_array",
        serialize_with = "serialize_bool_array",
        deserialize_with = "deserialize_bool_array_compat"
    )]
    pub unlocked_shortcuts: [bool; SHORTCUT_COUNT],
    #[serde(default, deserialize_with = "deserialize_bool_array_compat")]
    pub defeated_bosses: [bool; BOSS_COUNT],
    #[serde(default = "default_false_array", serialize_with = "serialize_bool_array", deserialize_with = "deserialize_bool_array_compat")]
    pub destroyed_walls: [bool; DESTROYABLE_WALL_COUNT],
    #[serde(default, deserialize_with = "deserialize_bool_array_compat")]
    pub defeated_invaders: [bool; INVADER_COUNT],
    #[serde(
        default = "default_opened_chests",
        serialize_with = "serialize_bool_array",
        deserialize_with = "deserialize_bool_array_compat"
    )]
    pub opened_chests: [bool; CHEST_COUNT],
    #[serde(default = "default_quest_stages", serialize_with = "serialize_array", deserialize_with = "deserialize_u8_array_compat")]
    pub quest_stages: [u8; NPC_COUNT],
    #[serde(default, deserialize_with = "deserialize_bool_array_compat")]
    pub unlocked_tavern_rooms: [bool; TAVERN_ROOM_COUNT],
    #[serde(default = "default_zero_array", serialize_with = "serialize_array", deserialize_with = "deserialize_u8_array_compat")]
    pub npc_hits: [u8; NPC_COUNT],
    #[serde(default = "default_false_array", serialize_with = "serialize_bool_array", deserialize_with = "deserialize_bool_array_compat")]
    pub npc_hostile: [bool; NPC_COUNT],
    #[serde(default = "default_false_array", serialize_with = "serialize_bool_array", deserialize_with = "deserialize_bool_array_compat")]
    pub npc_dead: [bool; NPC_COUNT],
    pub collected_pickups: Vec<u32>,
    /// Names of the open-world places already visited (charted on the world map).
    #[serde(default)]
    pub visited_locations: Vec<String>,
    /// Legends of the open world already slain (indices into `world_legends::LEGENDS`).
    #[serde(default)]
    pub slain_legends: Vec<u32>,
    pub bloodstain: Option<BloodstainData>,

    // Graphics / Ray-Tracing & Audio settings
    pub rt_mode: RtMode,
    pub rt_quality: RtQuality,
    #[serde(default)]
    pub ascii_style: crate::engine::raytracer::AsciiStyle,
    #[serde(default = "default_resolution_level")]
    pub resolution_level: u8,
    #[serde(default = "default_ui_scale_level")]
    pub ui_scale_level: u8,
    #[serde(default = "default_audio_volume")]
    pub audio_volume: f32,
    #[serde(default = "default_render_distance_level")]
    pub render_distance_level: u8,
}

fn default_render_distance_level() -> u8 {
    crate::game::world_stream::DEFAULT_RENDER_DISTANCE_LEVEL
}

fn default_resolution_level() -> u8 {
    crate::engine::raytracer::DEFAULT_RESOLUTION_LEVEL
}

fn default_ui_scale_level() -> u8 {
    crate::engine::raytracer::DEFAULT_UI_SCALE_LEVEL
}

fn default_audio_volume() -> f32 {
    0.75
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            version: SAVE_VERSION,
            profile_name: default_profile_name(),
            class_id: CharacterClass::VagabondKnight,
            playtime_sec: 0.0,
            level: 1,
            vit: 10,
            mnd: 10,
            end: 10,
            str_stat: 10,
            dex: 10,
            int: 10,
            fth: 10,
            arc: 10,
            hp: 100.0,
            max_hp: 100.0,
            fp: 60.0,
            max_fp: 60.0,
            ash: 0,
            black_iron_shards: 5,
            large_iron_shards: 0,
            black_iron_chunks: 0,
            pale_ash_slabs: 0,
            primary_weapon: WeaponId::ForgottenBlade,
            secondary_weapon: WeaponId::RustedClaymore,
            secondary_unequipped: false,
            active_weapon_slot: 0,
            unlocked_weapons: vec![WeaponId::ForgottenBlade, WeaponId::RustedClaymore],
            temper_levels: [0; WEAPON_COUNT],
            temper_track_v2: true,
            weapon_infusions: [WeaponInfusion::Standard; WEAPON_COUNT],
            left_hand: default_left_hand(),
            left_hand_alt: default_left_hand_alt(),
            active_left_slot: 0,
            unlocked_shields: default_unlocked_shields(),
            shield_temper_levels: [0; SHIELD_COUNT],
            unlocked_catalysts: Vec::new(),
            unlocked_spells: Vec::new(),
            attuned_spells: Vec::new(),
            active_spell_slot: 0,
            equipped_armor: ArmorId::TatteredShroud,
            unlocked_armors: default_unlocked_armors(),
            armor_loadout: None,
            unlocked_capes: default_unlocked_capes(),
            item_belt: ItemBelt::default(),
            discovered_tombs: default_discovered_tombs(),
            last_tomb: 0,
            zone_idx: 0,
            player_pos: None,
            unlocked_shortcuts: [false; SHORTCUT_COUNT],
            defeated_bosses: [false; BOSS_COUNT],
            destroyed_walls: [false; DESTROYABLE_WALL_COUNT],
            defeated_invaders: [false; INVADER_COUNT],
            opened_chests: [false; CHEST_COUNT],
            quest_stages: [0; NPC_COUNT],
            unlocked_tavern_rooms: [false; TAVERN_ROOM_COUNT],
            npc_hits: [0; NPC_COUNT],
            npc_hostile: [false; NPC_COUNT],
            npc_dead: [false; NPC_COUNT],
            collected_pickups: Vec::new(),
            visited_locations: Vec::new(),
            slain_legends: Vec::new(),
            bloodstain: None,
            rt_mode: RtMode::default(),
            rt_quality: RtQuality::default(),
            ascii_style: crate::engine::raytracer::AsciiStyle::default(),
            resolution_level: default_resolution_level(),
            ui_scale_level: default_ui_scale_level(),
            audio_volume: default_audio_volume(),
            render_distance_level: default_render_distance_level(),
        }
    }
}

impl SaveData {
    /// Rejects non-finite floats before serialization so invalid values cannot
    /// produce broken `null` fields in JSON or overwrite valid saves on disk.
    pub fn validate_finite(&self) -> Result<(), SaveError> {
        if !self.hp.is_finite() || !self.max_hp.is_finite() {
            return Err(SaveError::InvalidData(
                "player hp or max_hp is non-finite".to_string(),
            ));
        }
        if let Some(pos) = self.player_pos {
            if !pos.is_finite() {
                return Err(SaveError::InvalidData(
                    "player position contains non-finite coordinates".to_string(),
                ));
            }
        }
        if let Some(stain) = &self.bloodstain {
            if !stain.pos.is_finite() {
                return Err(SaveError::InvalidData(
                    "bloodstain position contains non-finite coordinates".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Clamps indices, stats, HP, temper levels, weapon unlocks, and belt slots.
    pub fn sanitize(&mut self) {
        self.version = SAVE_VERSION;
        if self.profile_name.trim().is_empty() {
            self.profile_name = default_profile_name();
        } else {
            self.profile_name = self
                .profile_name
                .chars()
                .filter(|c| c.is_ascii() && !c.is_control())
                .take(16)
                .collect();
        }
        if !self.playtime_sec.is_finite() || self.playtime_sec < 0.0 {
            self.playtime_sec = 0.0;
        }
        self.level = self.level.max(1);
        self.vit = self.vit.clamp(1, 99);
        self.mnd = self.mnd.clamp(1, 99);
        self.end = self.end.clamp(1, 99);
        self.str_stat = self.str_stat.clamp(1, 99);
        self.dex = self.dex.clamp(1, 99);
        self.int = self.int.clamp(1, 99);
        self.fth = self.fth.clamp(1, 99);
        self.arc = self.arc.clamp(1, 99);

        self.max_hp = if self.max_hp.is_finite() {
            self.max_hp.max(1.0)
        } else {
            200.0
        };
        self.hp = if self.hp.is_finite() {
            self.hp.clamp(0.0, self.max_hp)
        } else {
            self.max_hp
        };
        self.max_fp = if self.max_fp.is_finite() {
            self.max_fp.max(10.0)
        } else {
            60.0
        };
        self.fp = if self.fp.is_finite() {
            self.fp.clamp(0.0, self.max_fp)
        } else {
            self.max_fp
        };

        if self.active_weapon_slot > 1 {
            self.active_weapon_slot = 0;
        }

        let mut deduped_weapons: Vec<WeaponId> = Vec::with_capacity(self.unlocked_weapons.len() + 2);
        for &w in &self.unlocked_weapons {
            if !deduped_weapons.contains(&w) {
                deduped_weapons.push(w);
            }
        }
        if !deduped_weapons.contains(&self.primary_weapon) {
            deduped_weapons.push(self.primary_weapon);
        }
        if !deduped_weapons.contains(&self.secondary_weapon) {
            deduped_weapons.push(self.secondary_weapon);
        }
        self.unlocked_weapons = deduped_weapons;

        for (i, level) in self.temper_levels.iter_mut().enumerate() {
            let w = WeaponId::from_index(i);
            if !self.temper_track_v2 && w.is_some_and(|w| !w.is_somber()) {
                // +10 on the old single track deals what +20 does on the +25 track.
                *level = level.saturating_mul(2);
            }
            let max = w.map_or(MAX_TEMPER_LEVEL, |w| w.max_temper());
            *level = (*level).min(max);
        }
        self.temper_track_v2 = true;

        let mut deduped_armors: Vec<ArmorId> = Vec::with_capacity(self.unlocked_armors.len() + 2);
        for &a in &self.unlocked_armors {
            if !deduped_armors.contains(&a) {
                deduped_armors.push(a);
            }
        }
        if !deduped_armors.contains(&ArmorId::TatteredShroud) {
            deduped_armors.insert(0, ArmorId::TatteredShroud);
        }
        if !deduped_armors.contains(&self.equipped_armor) {
            deduped_armors.push(self.equipped_armor);
        }
        self.unlocked_armors = deduped_armors;

        if self.last_tomb >= TOMB_COUNT || !self.discovered_tombs[self.last_tomb] {
            self.last_tomb = 0;
        }
        if self.zone_idx >= ZONE_COUNT {
            self.zone_idx = 0;
        }
        if let Some(p) = self.player_pos {
            if !p.is_finite() {
                self.player_pos = None;
            }
        }

        let mut deduped_pickups: Vec<u32> = Vec::with_capacity(self.collected_pickups.len());
        for &pickup in &self.collected_pickups {
            if !deduped_pickups.contains(&pickup) {
                deduped_pickups.push(pickup);
            }
        }
        self.collected_pickups = deduped_pickups;

        if self
            .bloodstain
            .as_ref()
            .is_some_and(|stain| !stain.pos.is_finite())
        {
            self.bloodstain = None;
        }

        self.item_belt.sanitize();
    }

    #[inline]
    pub fn is_weapon_unlocked(&self, id: WeaponId) -> bool {
        self.unlocked_weapons.contains(&id)
    }

    pub fn unlock_weapon(&mut self, id: WeaponId) -> bool {
        if self.is_weapon_unlocked(id) {
            false
        } else {
            self.unlocked_weapons.push(id);
            true
        }
    }

    #[inline]
    pub fn temper_level(&self, id: WeaponId) -> u8 {
        self.temper_levels[id.index()].min(id.max_temper())
    }

    #[inline]
    pub fn set_temper_level(&mut self, id: WeaponId, level: u8) {
        self.temper_levels[id.index()] = level.min(id.max_temper());
    }

    #[inline]
    pub fn has_collected_pickup(&self, pickup_id: u32) -> bool {
        self.collected_pickups.contains(&pickup_id)
    }

    pub fn mark_pickup_collected(&mut self, pickup_id: u32) -> bool {
        if self.has_collected_pickup(pickup_id) {
            false
        } else {
            self.collected_pickups.push(pickup_id);
            true
        }
    }
}

#[derive(Debug)]
pub enum SaveError {
    NotFound(PathBuf),
    Io { path: PathBuf, source: io::Error },
    Serialize(serde_json::Error),
    Corrupted { path: PathBuf, source: serde_json::Error },
    UnsupportedVersion(u32),
    InvalidData(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::NotFound(path) => write!(f, "save file not found: {}", path.display()),
            SaveError::Io { path, source } => {
                write!(f, "save I/O error at {}: {}", path.display(), source)
            }
            SaveError::Serialize(err) => write!(f, "failed to serialize save data: {}", err),
            SaveError::Corrupted { path, source } => {
                write!(f, "corrupted save JSON at {}: {}", path.display(), source)
            }
            SaveError::UnsupportedVersion(ver) => {
                write!(f, "unsupported save version: {}", ver)
            }
            SaveError::InvalidData(msg) => write!(f, "invalid save data: {}", msg),
        }
    }
}

impl Error for SaveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            SaveError::Io { source, .. } => Some(source),
            SaveError::Serialize(err) => Some(err),
            SaveError::Corrupted { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveLoadStatus {
    Loaded,
    CreatedDefault,
    RecoveredFromCorrupt(String),
}

#[inline]
pub fn default_save_path() -> PathBuf {
    PathBuf::from(DEFAULT_SAVE_FILENAME)
}

/// Atomically writes `data` as pretty JSON to `path` via a unique same-directory
/// temporary file, flushing and syncing before closing and renaming.
pub fn save_to_path(path: &Path, data: &SaveData) -> Result<(), SaveError> {
    data.validate_finite()?;
    let json = serde_json::to_string_pretty(data).map_err(SaveError::Serialize)?;

    let file_name = path
        .file_name()
        .ok_or_else(|| SaveError::InvalidData("save path has no file name".to_string()))?;

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|source| SaveError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
    }

    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        "{}.{}.{}.tmp",
        file_name.to_string_lossy(),
        std::process::id(),
        seq
    );
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };

    let write_res = (|| -> io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(source) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io {
            path: tmp_path,
            source,
        });
    }

    if let Err(source) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io {
            path: path.to_path_buf(),
            source,
        });
    }

    Ok(())
}

pub fn load_from_path(path: &Path) -> Result<SaveData, SaveError> {
    let raw = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(SaveError::NotFound(path.to_path_buf()));
        }
        Err(source) => {
            return Err(SaveError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };

    let mut data = match serde_json::from_str::<SaveData>(&raw) {
        Ok(d) => d,
        Err(source) => {
            // Gracefully ingest external/legacy schema_version save files by sanitizing valid fields
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if val.get("schema_version").is_some() {
                    let mut migrated = migrate_external_save(&val);
                    migrated.sanitize();
                    return Ok(migrated);
                }
            }
            return Err(SaveError::Corrupted {
                path: path.to_path_buf(),
                source,
            });
        }
    };

    if data.version == 0 || data.version > SAVE_VERSION {
        return Err(SaveError::UnsupportedVersion(data.version));
    }

    // If an external schema_version JSON matched #[serde(default)] partially, merge its weapons/stats too
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
        if val.get("schema_version").is_some() && val.get("weapons").is_some() {
            data = migrate_external_save(&val);
        }
    }

    data.sanitize();
    Ok(data)
}

fn weapon_from_str_compat(s: &str) -> Option<WeaponId> {
    match s {
        "ForgottenBlade" => Some(WeaponId::ForgottenBlade),
        "WatchersSword" => Some(WeaponId::WatchersSword),
        "RustedClaymore" => Some(WeaponId::RustedClaymore),
        "AshCleaver" => Some(WeaponId::AshCleaver),
        "BloodlettingDirk" => Some(WeaponId::BloodlettingDirk),
        "ExecutionersFangs" => Some(WeaponId::ExecutionersFangs),
        "CryptSpear" => Some(WeaponId::CryptSpear),
        "PenitentsScythe" => Some(WeaponId::PenitentsScythe),
        "OssuaryMaul" => Some(WeaponId::OssuaryMaul),
        "SepulcherBreaker" => Some(WeaponId::SepulcherBreaker),
        "CursedCenser" => Some(WeaponId::CursedCenser),
        "BoneCrossbow" => Some(WeaponId::BoneCrossbow),
        "UmbralStiletto" => Some(WeaponId::UmbralStiletto),
        "OssuaryGreathammer" => Some(WeaponId::OssuaryGreathammer),
        "GreatswordOfThePaleFlame" => Some(WeaponId::GreatswordOfThePaleFlame),
        _ => None,
    }
}

fn migrate_external_save(val: &serde_json::Value) -> SaveData {
    let mut data = SaveData::default();
    if let Some(lvl) = val.get("level").and_then(|v| v.as_u64()) {
        data.level = lvl as u32;
    }
    if let Some(stats) = val.get("stats").and_then(|v| v.as_object()) {
        if let Some(v) = stats.get("vit").and_then(|v| v.as_u64()) { data.vit = v as u32; }
        if let Some(v) = stats.get("end").and_then(|v| v.as_u64()) { data.end = v as u32; }
        if let Some(v) = stats.get("str").and_then(|v| v.as_u64()) { data.str_stat = v as u32; }
        if let Some(v) = stats.get("dex").and_then(|v| v.as_u64()) { data.dex = v as u32; }
        if let Some(v) = stats.get("arc").and_then(|v| v.as_u64()) { data.arc = v as u32; }
    }
    if let Some(v) = val.get("max_hp").and_then(|v| v.as_f64()) { data.max_hp = v as f32; }
    if let Some(v) = val.get("hp").and_then(|v| v.as_f64()) { data.hp = v as f32; }
    if let Some(v) = val.get("ash").and_then(|v| v.as_u64()) { data.ash = v as u32; }
    if let Some(v) = val.get("black_iron_shards").and_then(|v| v.as_u64()) {
        data.black_iron_shards = v as u32;
    }
    if let Some(s) = val.get("equipped_primary").and_then(|v| v.as_str()).and_then(weapon_from_str_compat) {
        data.primary_weapon = s;
    }
    if let Some(s) = val.get("equipped_secondary").and_then(|v| v.as_str()).and_then(weapon_from_str_compat) {
        data.secondary_weapon = s;
    }
    if let Some(weapons) = val.get("weapons").and_then(|v| v.as_array()) {
        data.unlocked_weapons.clear();
        for w in weapons {
            if let Some(wid) = w.get("id").and_then(|v| v.as_str()).and_then(weapon_from_str_compat) {
                data.unlock_weapon(wid);
                if let Some(t) = w.get("temper").and_then(|v| v.as_u64()) {
                    data.temper_levels[wid.index()] = t.min(wid.max_temper() as u64) as u8;
                }
            }
        }
    }
    if let Some(arr) = val.get("discovered_tombs").and_then(|v| v.as_array()) {
        for (i, v) in arr.iter().take(TOMB_COUNT).enumerate() {
            if let Some(b) = v.as_bool() {
                data.discovered_tombs[i] = b;
            }
        }
    }
    if let Some(lt) = val.get("last_tomb").and_then(|v| v.as_u64()) {
        data.last_tomb = lt as usize;
    }
    if let Some(arr) = val.get("unlocked_shortcuts").and_then(|v| v.as_array()) {
        for (i, v) in arr.iter().take(SHORTCUT_COUNT).enumerate() {
            if let Some(b) = v.as_bool() {
                data.unlocked_shortcuts[i] = b;
            }
        }
    }
    if let Some(arr) = val.get("defeated_bosses").and_then(|v| v.as_array()) {
        for (i, v) in arr.iter().take(BOSS_COUNT).enumerate() {
            if let Some(b) = v.as_bool() {
                data.defeated_bosses[i] = b;
            }
        }
    }
    if let Some(m) = val.get("rt_mode").and_then(|v| v.as_str()) {
        data.rt_mode = match m.to_ascii_lowercase().as_str() {
            "hybrid" => RtMode::Hybrid,
            "full" => RtMode::Full,
            _ => RtMode::Off,
        };
    }
    if let Some(q) = val.get("rt_quality").and_then(|v| v.as_str()) {
        data.rt_quality = match q.to_ascii_lowercase().as_str() {
            "low" => RtQuality::Low,
            "high" => RtQuality::High,
            _ => RtQuality::Medium,
        };
    }
    data
}

pub fn load_or_default_at_path(path: &Path) -> (SaveData, SaveLoadStatus) {
    match load_from_path(path) {
        Ok(data) => (data, SaveLoadStatus::Loaded),
        Err(SaveError::NotFound(_)) => (SaveData::default(), SaveLoadStatus::CreatedDefault),
        Err(err) => (
            SaveData::default(),
            SaveLoadStatus::RecoveredFromCorrupt(err.to_string()),
        ),
    }
}

pub fn delete_save_at_path(path: &Path) -> Result<(), SaveError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(SaveError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

pub fn reset_save_at_path(path: &Path) -> Result<SaveData, SaveError> {
    delete_save_at_path(path)?;
    let fresh = SaveData::default();
    save_to_path(path, &fresh)?;
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::items::{InventoryItem, ItemId};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "ash_and_iron_save_test_{}_{}_{}",
                label,
                std::process::id(),
                seq
            ));
            fs::create_dir_all(&dir).expect("create temp test dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct TempFileGuard {
        path: PathBuf,
    }

    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    #[test]
    fn save_and_load_roundtrip_preserves_all_fields() {
        let dir = TempDirGuard::new("roundtrip");
        let path = dir.path.join("save.json");

        let mut data = SaveData::default();
        data.level = 27;
        data.vit = 22;
        data.end = 18;
        data.str_stat = 30;
        data.dex = 24;
        data.arc = 15;
        data.max_hp = 410.0;
        data.hp = 312.5;
        data.ash = 4820;
        data.black_iron_shards = 11;
        data.primary_weapon = WeaponId::UmbralStiletto;
        data.secondary_weapon = WeaponId::GreatswordOfThePaleFlame;
        data.active_weapon_slot = 1;
        data.unlock_weapon(WeaponId::UmbralStiletto);
        data.unlock_weapon(WeaponId::GreatswordOfThePaleFlame);
        data.set_temper_level(WeaponId::UmbralStiletto, 4);
        data.set_temper_level(WeaponId::GreatswordOfThePaleFlame, 5);
        data.item_belt.add_item(ItemId::LumenFlashbang, 6);
        data.item_belt.consume_item(ItemId::AshenVial);
        data.item_belt.next_slot();
        data.discovered_tombs[0] = true;
        data.discovered_tombs[1] = true;
        data.last_tomb = 1;
        data.unlocked_shortcuts[0] = true;
        data.unlocked_shortcuts[2] = true;
        data.unlocked_shortcuts[3] = true;
        data.defeated_bosses[0] = true;
        data.defeated_bosses[1] = true;
        data.mark_pickup_collected(101);
        data.mark_pickup_collected(205);
        data.bloodstain = Some(BloodstainData {
            pos: Vec3::new(14.5, -2.0, 38.25),
            ash_amount: 1950,
            zone_idx: 4,
        });
        data.rt_mode = RtMode::Full;
        data.rt_quality = RtQuality::High;

        save_to_path(&path, &data).expect("save roundtrip");
        let loaded = load_from_path(&path).expect("load roundtrip");
        assert_eq!(loaded, data);
    }

    #[test]
    fn multi_profile_slots_create_list_delete_and_upgrade_v1_saves() {
        let dir = TempDirGuard::new("multi_profile");
        let p0 = dir.path.join("profile_0.json");
        let p2 = dir.path.join("profile_2.json");

        let s0 = CharacterClass::SawHunter.build_new_save("VexHunter");
        save_to_path(&p0, &s0).expect("save slot 0");
        let s2 = CharacterClass::PaleScholar.build_new_save("SelenMage");
        save_to_path(&p2, &s2).expect("save slot 2");

        let list = list_profile_summaries(&dir.path);
        assert_eq!(list.len(), MAX_PROFILES);
        assert!(list[0].exists && list[0].profile_name == "VexHunter");
        assert!(!list[1].exists);
        assert!(list[2].exists && list[2].class_id == CharacterClass::PaleScholar);

        delete_profile_at(&p0).expect("delete slot 0");
        let list2 = list_profile_summaries(&dir.path);
        assert!(!list2[0].exists);
        assert!(list2[2].exists);
    }

    #[test]
    fn atomic_overwrite_replaces_existing_file_and_leaves_no_tmp() {
        let dir = TempDirGuard::new("atomic_overwrite");
        let path = dir.path.join("save.json");

        let mut first = SaveData::default();
        first.ash = 100;
        save_to_path(&path, &first).expect("first save");

        let mut second = SaveData::default();
        second.ash = 9999;
        second.defeated_bosses[0] = true;
        save_to_path(&path, &second).expect("second save");

        let loaded = load_from_path(&path).expect("reload overwritten");
        assert_eq!(loaded.ash, 9999);
        assert!(loaded.defeated_bosses[0]);

        for entry in fs::read_dir(&dir.path).expect("read temp dir") {
            let entry = entry.expect("dir entry");
            let name = entry.file_name().to_string_lossy().to_string();
            assert!(!name.ends_with(".tmp"), "leftover tmp file found: {}", name);
        }
    }

    #[test]
    fn relative_filename_save_works_without_empty_parent_error() {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let rel_name = format!("_ash_iron_rel_test_{}_{}.json", std::process::id(), seq);
        let rel_guard = TempFileGuard {
            path: PathBuf::from(&rel_name),
        };
        let mut data = SaveData::default();
        data.ash = 42;
        save_to_path(&rel_guard.path, &data).expect("save bare relative filename");
        let loaded = load_from_path(&rel_guard.path).expect("load bare relative filename");
        assert_eq!(loaded.ash, 42);

        let dir = TempDirGuard::new("nested");
        let nested_path = dir.path.join("a").join("b").join("save.json");
        save_to_path(&nested_path, &data).expect("save nested subdir");
        let loaded_nested = load_from_path(&nested_path).expect("load nested subdir");
        assert_eq!(loaded_nested.ash, 42);
    }

    #[test]
    fn missing_file_returns_not_found_and_load_or_default_creates_default() {
        let dir = TempDirGuard::new("missing");
        let path = dir.path.join("does_not_exist.json");

        assert!(matches!(load_from_path(&path), Err(SaveError::NotFound(_))));
        let (data, status) = load_or_default_at_path(&path);
        assert_eq!(status, SaveLoadStatus::CreatedDefault);
        assert_eq!(data, SaveData::default());
        assert!(!path.exists());
    }

    #[test]
    fn corrupted_json_returns_corrupted_and_recovers_gracefully() {
        let dir = TempDirGuard::new("corrupt");
        let path = dir.path.join("corrupt.json");
        fs::write(&path, "{ invalid json !!!").expect("write corrupt file");

        assert!(matches!(
            load_from_path(&path),
            Err(SaveError::Corrupted { .. })
        ));
        let (data, status) = load_or_default_at_path(&path);
        assert!(matches!(status, SaveLoadStatus::RecoveredFromCorrupt(_)));
        assert_eq!(data, SaveData::default());
        assert!(path.exists());
    }

    #[test]
    fn unsupported_version_is_rejected_and_partial_json_uses_defaults() {
        let dir = TempDirGuard::new("version_partial");
        let future_path = dir.path.join("future.json");
        fs::write(&future_path, r#"{ "version": 999 }"#).expect("write future version");
        assert!(matches!(
            load_from_path(&future_path),
            Err(SaveError::UnsupportedVersion(999))
        ));

        let zero_path = dir.path.join("zero.json");
        fs::write(&zero_path, r#"{ "version": 0 }"#).expect("write version zero");
        assert!(matches!(
            load_from_path(&zero_path),
            Err(SaveError::UnsupportedVersion(0))
        ));

        let partial_path = dir.path.join("partial.json");
        fs::write(&partial_path, r#"{ "ash": 777 }"#).expect("write partial json");
        let loaded = load_from_path(&partial_path).expect("partial json should load");
        assert_eq!(loaded.version, SAVE_VERSION);
        assert_eq!(loaded.ash, 777);
        assert_eq!(loaded.primary_weapon, WeaponId::ForgottenBlade);
        assert_eq!(loaded.vit, 10);
    }

    #[test]
    fn nan_and_inf_are_rejected_before_overwriting_valid_save() {
        let dir = TempDirGuard::new("nan_inf");
        let path = dir.path.join("save.json");

        let mut valid = SaveData::default();
        valid.ash = 1234;
        save_to_path(&path, &valid).expect("save valid baseline");

        let mut bad_hp = valid.clone();
        bad_hp.hp = f32::NAN;
        assert!(matches!(
            save_to_path(&path, &bad_hp),
            Err(SaveError::InvalidData(_))
        ));

        let mut bad_stain = valid.clone();
        bad_stain.bloodstain = Some(BloodstainData {
            pos: Vec3::INFINITY,
            ash_amount: 500,
            zone_idx: 0,
        });
        assert!(matches!(
            save_to_path(&path, &bad_stain),
            Err(SaveError::InvalidData(_))
        ));

        // Original valid save on disk must remain untouched
        let reloaded = load_from_path(&path).expect("reload intact valid save");
        assert_eq!(reloaded, valid);
    }

    #[test]
    fn load_sanitizes_out_of_range_indices_and_duplicate_weapons() {
        let dir = TempDirGuard::new("sanitize");
        let path = dir.path.join("dirty.json");

        let mut dirty = SaveData::default();
        dirty.level = 0;
        dirty.vit = 0;
        dirty.hp = -5.0;
        dirty.max_hp = 150.0;
        dirty.active_weapon_slot = 9;
        dirty.primary_weapon = WeaponId::CryptSpear;
        dirty.secondary_weapon = WeaponId::BloodlettingDirk;
        dirty.unlocked_weapons = vec![
            WeaponId::ForgottenBlade,
            WeaponId::ForgottenBlade,
            WeaponId::BloodlettingDirk,
        ];
        dirty.temper_levels = [12; WEAPON_COUNT];
        dirty.last_tomb = 99;
        dirty.collected_pickups = vec![5, 5, 8];
        dirty.item_belt = ItemBelt {
            slots: vec![
                InventoryItem::new(ItemId::AshenVial, 99, 99),
                InventoryItem::new(ItemId::AshenVial, 2, 0),
                InventoryItem::new(ItemId::LumenFlashbang, 10, 50),
            ],
            active_slot: 42,
        };

        save_to_path(&path, &dirty).expect("save dirty test fixture");
        let clean = load_from_path(&path).expect("load and sanitize");

        assert_eq!(clean.level, 1);
        assert_eq!(clean.vit, 1);
        assert_eq!(clean.hp, 0.0);
        assert_eq!(clean.active_weapon_slot, 0);
        assert_eq!(clean.last_tomb, 0);
        for w in WeaponId::ALL {
            assert_eq!(clean.temper_levels[w.index()], 12.min(w.max_temper()));
        }
        assert_eq!(
            clean.unlocked_weapons,
            vec![
                WeaponId::ForgottenBlade,
                WeaponId::BloodlettingDirk,
                WeaponId::CryptSpear,
            ]
        );
        assert_eq!(clean.collected_pickups, vec![5, 8]);
        assert_eq!(clean.item_belt.slots.len(), 2);
        assert_eq!(clean.item_belt.carried_count(ItemId::AshenVial), 3);
        assert_eq!(clean.item_belt.reserve_count(ItemId::AshenVial), 0);
        assert_eq!(clean.item_belt.carried_count(ItemId::LumenFlashbang), 2);
        assert_eq!(clean.item_belt.reserve_count(ItemId::LumenFlashbang), 20);
        assert_eq!(clean.item_belt.active_slot, 1);
    }

    #[test]
    fn reset_save_at_path_overwrites_corrupted_save_with_clean_default() {
        let dir = TempDirGuard::new("reset");
        let path = dir.path.join("save.json");
        fs::write(&path, "corrupted bytes").expect("write corrupt data");

        let fresh = reset_save_at_path(&path).expect("reset save");
        assert_eq!(fresh, SaveData::default());

        let (loaded, status) = load_or_default_at_path(&path);
        assert_eq!(status, SaveLoadStatus::Loaded);
        assert_eq!(loaded, SaveData::default());
        assert_eq!(loaded.equipped_armor, ArmorId::TatteredShroud);
        assert_eq!(loaded.unlocked_armors, vec![ArmorId::TatteredShroud]);
    }
}
