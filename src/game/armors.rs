//! Modular 6-slot mix-and-match armor (`Head / Torso / Gloves / Legs / Boots / Cape`),
//! 9 Armor styles with per-piece RT reflectivity/shininess tiers, 10 purely cosmetic
//! Capes (0 stats/0 weight) up to animated & light-emitting Legendary Capes, and
//! Souls-like Equip Load roll tiers (Fast / Mid / Fat) for Ash & Iron.

use crate::engine::terminal::Rgb;
use serde::{Deserialize, Serialize};

pub const ARMOR_COUNT: usize = 16;
pub const CAPE_COUNT: usize = 15;
pub const BASE_PLAYER_POISE: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum ArmorId {
    #[default]
    TatteredShroud = 0,
    AshenKnightPlate = 1,
    WeepingCryptRobes = 2,
    RustedSentinelMail = 3,
    BlackIronJuggernaut = 4,
    SepulcherLordRegalia = 5,
    PaleScholarRobes = 6,
    FrostfangIceplate = 7,
    CalderaObsidianPlate = 8,
    WandererLeather = 9,
    MourningGarb = 10,
    LanternKeeperCoat = 11,
    GallowsKnightArmor = 12,
    StormwardPlate = 13,
    FenwardenScale = 14,
    CrownguardGilded = 15,
}

impl ArmorId {
    pub const COUNT: usize = ARMOR_COUNT;

    pub const ALL: [ArmorId; ARMOR_COUNT] = [
        ArmorId::TatteredShroud,
        ArmorId::AshenKnightPlate,
        ArmorId::WeepingCryptRobes,
        ArmorId::RustedSentinelMail,
        ArmorId::BlackIronJuggernaut,
        ArmorId::SepulcherLordRegalia,
        ArmorId::PaleScholarRobes,
        ArmorId::FrostfangIceplate,
        ArmorId::CalderaObsidianPlate,
        ArmorId::WandererLeather,
        ArmorId::MourningGarb,
        ArmorId::LanternKeeperCoat,
        ArmorId::GallowsKnightArmor,
        ArmorId::StormwardPlate,
        ArmorId::FenwardenScale,
        ArmorId::CrownguardGilded,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < ARMOR_COUNT {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    #[inline]
    pub fn stats(self) -> &'static ArmorStats {
        &ARMOR_TABLE[self.index()]
    }

    #[inline]
    pub const fn code_name(self) -> &'static str {
        match self {
            ArmorId::TatteredShroud => "TatteredShroud",
            ArmorId::AshenKnightPlate => "AshenKnightPlate",
            ArmorId::WeepingCryptRobes => "WeepingCryptRobes",
            ArmorId::RustedSentinelMail => "RustedSentinelMail",
            ArmorId::BlackIronJuggernaut => "BlackIronJuggernaut",
            ArmorId::SepulcherLordRegalia => "SepulcherLordRegalia",
            ArmorId::PaleScholarRobes => "PaleScholarRobes",
            ArmorId::FrostfangIceplate => "FrostfangIceplate",
            ArmorId::CalderaObsidianPlate => "CalderaObsidianPlate",
            ArmorId::WandererLeather => "WandererLeather",
            ArmorId::MourningGarb => "MourningGarb",
            ArmorId::LanternKeeperCoat => "LanternKeeperCoat",
            ArmorId::GallowsKnightArmor => "GallowsKnightArmor",
            ArmorId::StormwardPlate => "StormwardPlate",
            ArmorId::FenwardenScale => "FenwardenScale",
            ArmorId::CrownguardGilded => "CrownguardGilded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmorSlot {
    Head,
    Torso,
    Gloves,
    Legs,
    Boots,
}

impl ArmorSlot {
    pub const ALL: [Self; 5] = [
        Self::Head,
        Self::Torso,
        Self::Gloves,
        Self::Legs,
        Self::Boots,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Head => "Head",
            Self::Torso => "Torso",
            Self::Gloves => "Gloves",
            Self::Legs => "Legs",
            Self::Boots => "Boots",
        }
    }

    #[inline]
    pub const fn index(self) -> usize {
        match self {
            Self::Head => 0,
            Self::Torso => 1,
            Self::Gloves => 2,
            Self::Legs => 3,
            Self::Boots => 4,
        }
    }

    /// Fractional stat share of a full armor set (sums strictly to `1.00`).
    #[inline]
    pub const fn weight_share(self) -> f32 {
        match self {
            Self::Head => 0.18,
            Self::Torso => 0.38,
            Self::Gloves => 0.12,
            Self::Legs => 0.20,
            Self::Boots => 0.12,
        }
    }
}

/// 10 Purely Cosmetic Capes (0 stats, 0 weight) from basic cloth up to
/// animated, ray-traced reflective & light-emitting Legendary Capes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum CapeId {
    None = 0,
    #[default]
    TatteredLinen = 1,
    TravelerWool = 2,
    CrimsonMantle = 3,
    FrostwovenFur = 4,
    ScorchedFire = 5,
    TidalWater = 6,
    RadiantLight = 7,
    MoltenMagma = 8,
    OblivionVoid = 9,
    SpectralShroud = 10,
    RoyalErmine = 11,
    Stormcloud = 12,
    VerdantMoss = 13,
    Bloodmoon = 14,
}

impl CapeId {
    pub const ALL: [Self; CAPE_COUNT] = [
        Self::None,
        Self::TatteredLinen,
        Self::TravelerWool,
        Self::CrimsonMantle,
        Self::FrostwovenFur,
        Self::ScorchedFire,
        Self::TidalWater,
        Self::RadiantLight,
        Self::MoltenMagma,
        Self::OblivionVoid,
        Self::SpectralShroud,
        Self::RoyalErmine,
        Self::Stormcloud,
        Self::VerdantMoss,
        Self::Bloodmoon,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < CAPE_COUNT {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    #[inline]
    pub const fn stats(self) -> &'static CapeStats {
        &CAPE_TABLE[self.index()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapeStats {
    pub id: CapeId,
    pub name: &'static str,
    pub rarity: &'static str,
    pub lore: &'static str,
    pub is_animated: bool,
    pub emits_light: bool,
    pub light_color: Rgb,
    pub light_radius: f32,
    pub light_intensity: f32,
}

pub const CAPE_TABLE: [CapeStats; CAPE_COUNT] = [
    CapeStats {
        id: CapeId::None,
        name: "No Cape",
        rarity: "Basic",
        lore: "Uncloaked shoulders leaving armor plate unobstructed. Purely cosmetic (0 stats, 0 weight).",
        is_animated: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::TatteredLinen,
        name: "Tattered Linen Cloak",
        rarity: "Common",
        lore: "Frayed ash-gray burial cloth that billows in summit winds. Cosmetic only (0 stats, 0 weight).",
        is_animated: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::TravelerWool,
        name: "Traveler's Wool Cloak",
        rarity: "Common",
        lore: "Heavy weather-stained pilgrim wool dyed with moss and peat. Cosmetic only.",
        is_animated: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::CrimsonMantle,
        name: "Crimson Knight Mantle",
        rarity: "Uncommon",
        lore: "Ceremonial blood-velvet half-cape once pinned to Sanctuary Warden pauldrons. Cosmetic only.",
        is_animated: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::FrostwovenFur,
        name: "Frostwoven Summit Cape",
        rarity: "Rare",
        lore: "Snow-dusted glacial pelt glistening with white rime crystals in torchlight. Cosmetic only.",
        is_animated: true,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::ScorchedFire,
        name: "Scorched Fire Cape",
        rarity: "Legendary",
        lore: "Charred ash-linen mantle whose tattered hem is STILL ON FIRE, casting warm flickering RT firelight and rising sparks.",
        is_animated: true,
        emits_light: true,
        light_color: Rgb::EMBER,
        light_radius: 10.5,
        light_intensity: 1.55,
    },
    CapeStats {
        id: CapeId::TidalWater,
        name: "Tidal Water Cape",
        rarity: "Legendary",
        lore: "Woven from the Pantheon's mirror pool. Ripples like living water and reflects ray-traced torches and sky.",
        is_animated: true,
        emits_light: false,
        light_color: Rgb::PALE_FLAME,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::RadiantLight,
        name: "Radiant Light Cape",
        rarity: "Legendary",
        lore: "Luminous starlight mantle spun from pure dawn rays. Illuminates even pitch-black dungeons with bright RT light.",
        is_animated: true,
        emits_light: true,
        light_color: Rgb::FLASH_WHITE,
        light_radius: 15.0,
        light_intensity: 2.10,
    },
    CapeStats {
        id: CapeId::MoltenMagma,
        name: "Molten Magma Cape",
        rarity: "Legendary",
        lore: "Cracked volcanic basalt plates laced with pulsing rivers of liquid caldera magma. Emits fierce orange-red RT firelight.",
        is_animated: true,
        emits_light: true,
        light_color: Rgb::new(255, 92, 28),
        light_radius: 12.5,
        light_intensity: 1.85,
    },
    CapeStats {
        id: CapeId::OblivionVoid,
        name: "Oblivion Black-Hole Cape",
        rarity: "Mythic",
        lore: "A torn slit of living singularity that devours all ray-traced light inside a swirling violet gravitational horizon.",
        is_animated: true,
        emits_light: false,
        light_color: Rgb::UMBRAL,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::SpectralShroud,
        name: "Spectral Shroud",
        rarity: "Mythic",
        lore: "Burial veil of the Unlit Widow of Hollowmere. It drifts as if underwater and glows the pale blue of the dead.",
        is_animated: true,
        emits_light: true,
        light_color: Rgb::new(130, 220, 255),
        light_radius: 9.0,
        light_intensity: 1.1,
    },
    CapeStats {
        id: CapeId::RoyalErmine,
        name: "Royal Ermine Mantle",
        rarity: "Rare",
        lore: "Ermine-trimmed crimson velvet of the Crownguard of Aurelia, black-tipped tails sewn along the hem.",
        is_animated: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::Stormcloud,
        name: "Stormcloud Cape",
        rarity: "Legendary",
        lore: "Thunderhead grey wool shot through with veins of living lightning that crackle in the rain.",
        is_animated: true,
        emits_light: true,
        light_color: Rgb::new(150, 200, 255),
        light_radius: 8.0,
        light_intensity: 1.2,
    },
    CapeStats {
        id: CapeId::VerdantMoss,
        name: "Verdant Moss Cloak",
        rarity: "Uncommon",
        lore: "A fen-warden's cloak of living moss and woven reeds. Smells of rain and peat.",
        is_animated: false,
        emits_light: false,
        light_color: Rgb::BLACK,
        light_radius: 0.0,
        light_intensity: 0.0,
    },
    CapeStats {
        id: CapeId::Bloodmoon,
        name: "Bloodmoon Cape",
        rarity: "Legendary",
        lore: "Black silk bearing a crimson crescent that glows brighter the more blood is spilled beneath it.",
        is_animated: true,
        emits_light: true,
        light_color: Rgb::new(255, 50, 60),
        light_radius: 7.5,
        light_intensity: 1.15,
    },
];

/// Base clothing styles visible whenever Torso / Legs / Gloves / Boots armor pieces are unequipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ClothesStyle {
    #[default]
    VagabondShirt = 0,
    PeasantTunic = 1,
    NobleDoublet = 2,
    MonkRobes = 3,
    RaggedWraps = 4,
    DarkLinen = 5,
}

impl ClothesStyle {
    pub const ALL: [Self; 6] = [
        Self::VagabondShirt,
        Self::PeasantTunic,
        Self::NobleDoublet,
        Self::MonkRobes,
        Self::RaggedWraps,
        Self::DarkLinen,
    ];

    #[inline]
    pub const fn index(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VagabondShirt => "Vagabond Shirt",
            Self::PeasantTunic => "Peasant Tunic",
            Self::NobleDoublet => "Noble Doublet",
            Self::MonkRobes => "Ascetic Monk Robes",
            Self::RaggedWraps => "Ragged Wraps",
            Self::DarkLinen => "Shadow Linen",
        }
    }

    /// `(torso_rgb, legs_rgb, trim_rgb)` for 3D character mesh rendering.
    #[inline]
    pub const fn colors(self) -> (Rgb, Rgb, Rgb) {
        match self {
            Self::VagabondShirt => (Rgb::new(138, 126, 112), Rgb::new(72, 64, 56), Rgb::new(108, 82, 58)),
            Self::PeasantTunic => (Rgb::new(178, 162, 134), Rgb::new(92, 78, 62), Rgb::new(124, 96, 66)),
            Self::NobleDoublet => (Rgb::new(118, 34, 42), Rgb::new(42, 38, 52), Rgb::new(212, 178, 92)),
            Self::MonkRobes => (Rgb::new(168, 112, 48), Rgb::new(98, 62, 32), Rgb::new(214, 172, 98)),
            Self::RaggedWraps => (Rgb::new(112, 108, 102), Rgb::new(64, 62, 58), Rgb::new(88, 76, 68)),
            Self::DarkLinen => (Rgb::new(42, 44, 54), Rgb::new(28, 30, 38), Rgb::new(122, 128, 148)),
        }
    }
}

/// 8 distinct 3D sculpted hairstyles rendered when Head armor is unequipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum HairStyle {
    Bald = 0,
    #[default]
    ShortCropped = 1,
    LongFlowing = 2,
    TopknotBun = 3,
    SpikyMane = 4,
    MohawkCrest = 5,
    BraidedTail = 6,
    ShoulderLocks = 7,
}

impl HairStyle {
    pub const ALL: [Self; 8] = [
        Self::Bald,
        Self::ShortCropped,
        Self::LongFlowing,
        Self::TopknotBun,
        Self::SpikyMane,
        Self::MohawkCrest,
        Self::BraidedTail,
        Self::ShoulderLocks,
    ];

    #[inline]
    pub const fn index(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bald => "Bald / Shaved",
            Self::ShortCropped => "Short Cropped",
            Self::LongFlowing => "Long Flowing",
            Self::TopknotBun => "Samurai Topknot",
            Self::SpikyMane => "Wild Spiky Mane",
            Self::MohawkCrest => "Mohawk Crest",
            Self::BraidedTail => "Warrior Braid",
            Self::ShoulderLocks => "Shoulder Locks",
        }
    }
}

/// 6 hair color presets for 3D character customization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum HairColor {
    #[default]
    RavenBlack = 0,
    AshSilver = 1,
    AuburnRed = 2,
    GoldenBlonde = 3,
    ChestnutBrown = 4,
    FrostWhite = 5,
}

impl HairColor {
    pub const ALL: [Self; 6] = [
        Self::RavenBlack,
        Self::AshSilver,
        Self::AuburnRed,
        Self::GoldenBlonde,
        Self::ChestnutBrown,
        Self::FrostWhite,
    ];

    #[inline]
    pub const fn index(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RavenBlack => "Raven Black",
            Self::AshSilver => "Ash Silver",
            Self::AuburnRed => "Auburn Red",
            Self::GoldenBlonde => "Golden Blonde",
            Self::ChestnutBrown => "Chestnut Brown",
            Self::FrostWhite => "Frost White",
        }
    }

    #[inline]
    pub const fn rgb(self) -> Rgb {
        match self {
            Self::RavenBlack => Rgb::new(32, 30, 38),
            Self::AshSilver => Rgb::new(172, 176, 186),
            Self::AuburnRed => Rgb::new(168, 56, 36),
            Self::GoldenBlonde => Rgb::new(224, 188, 98),
            Self::ChestnutBrown => Rgb::new(108, 68, 42),
            Self::FrostWhite => Rgb::new(228, 236, 248),
        }
    }
}

/// Modular 6-slot mix-and-match armor loadout (`Head / Torso / Gloves / Legs / Boots + Cape`),
/// plus per-slot unequip flags and base Clothes & Hair customization!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArmorLoadout {
    pub head: ArmorId,
    pub torso: ArmorId,
    pub gloves: ArmorId,
    pub legs: ArmorId,
    pub boots: ArmorId,
    pub cape: CapeId,
    #[serde(default)]
    pub unequipped: [bool; 5],
    #[serde(default)]
    pub clothes: ClothesStyle,
    #[serde(default)]
    pub hair: HairStyle,
    #[serde(default)]
    pub hair_color: HairColor,
}

impl Default for ArmorLoadout {
    fn default() -> Self {
        Self::from_full_set(ArmorId::TatteredShroud, CapeId::TatteredLinen)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombinedArmorStats {
    pub weight: f32,
    pub phys_def: f32,
    pub elem_def: f32,
    pub bleed_res: f32,
    pub poise_bonus: f32,
    pub avg_shininess: f32,
}

impl ArmorLoadout {
    pub const fn from_full_set(set: ArmorId, cape: CapeId) -> Self {
        Self {
            head: set,
            torso: set,
            gloves: set,
            legs: set,
            boots: set,
            cape,
            unequipped: [false; 5],
            clothes: ClothesStyle::VagabondShirt,
            hair: HairStyle::ShortCropped,
            hair_color: HairColor::RavenBlack,
        }
    }

    #[inline]
    pub const fn piece(&self, slot: ArmorSlot) -> ArmorId {
        match slot {
            ArmorSlot::Head => self.head,
            ArmorSlot::Torso => self.torso,
            ArmorSlot::Gloves => self.gloves,
            ArmorSlot::Legs => self.legs,
            ArmorSlot::Boots => self.boots,
        }
    }

    #[inline]
    pub const fn is_unequipped(&self, slot: ArmorSlot) -> bool {
        self.unequipped[slot.index()]
    }

    #[inline]
    pub const fn piece_opt(&self, slot: ArmorSlot) -> Option<ArmorId> {
        if self.unequipped[slot.index()] {
            None
        } else {
            Some(self.piece(slot))
        }
    }

    #[inline]
    pub fn set_piece(&mut self, slot: ArmorSlot, id: ArmorId) {
        self.unequipped[slot.index()] = false;
        match slot {
            ArmorSlot::Head => self.head = id,
            ArmorSlot::Torso => self.torso = id,
            ArmorSlot::Gloves => self.gloves = id,
            ArmorSlot::Legs => self.legs = id,
            ArmorSlot::Boots => self.boots = id,
        }
    }

    #[inline]
    pub fn unequip_piece(&mut self, slot: ArmorSlot) {
        self.unequipped[slot.index()] = true;
    }

    #[inline]
    pub fn unequip_all(&mut self) {
        self.unequipped = [true; 5];
    }

    #[inline]
    pub fn piece_weight(&self, slot: ArmorSlot) -> f32 {
        match self.piece_opt(slot) {
            Some(id) => id.stats().weight * slot.weight_share(),
            None => 0.0,
        }
    }

    /// Aggregates stats across the 5 functional slots (unequipped slots & Cape contribute 0 stats & 0 weight).
    pub fn combined_stats(&self) -> CombinedArmorStats {
        let mut weight = 0.0f32;
        let mut phys_def = 0.0f32;
        let mut elem_def = 0.0f32;
        let mut bleed_res = 0.0f32;
        let mut poise_bonus = 0.0f32;
        let mut shininess = 0.0f32;

        for slot in ArmorSlot::ALL {
            let Some(aid) = self.piece_opt(slot) else {
                continue;
            };
            let w = slot.weight_share();
            let st = aid.stats();
            weight += st.weight * w;
            phys_def += st.phys_def * w;
            elem_def += st.elem_def * w;
            bleed_res += st.bleed_res * w;
            poise_bonus += st.poise_bonus * w;
            shininess += st.rt_shininess * w;
        }
        CombinedArmorStats {
            weight,
            phys_def,
            elem_def,
            bleed_res,
            poise_bonus,
            avg_shininess: shininess,
        }
    }
}

/// Movement speed multiplier based on Equip Load vs Strength/Endurance carry capacity.
/// Wearing heavy armor without enough STR/END noticeably slows walking & disables sprinting when > 100%!
#[inline]
pub fn compute_move_speed_mult(equip_load: f32, max_load: f32) -> f32 {
    let ratio = (equip_load / max_load.max(1.0)).max(0.0);
    if ratio <= 0.35 {
        1.06
    } else if ratio <= 0.70 {
        1.00
    } else if ratio <= 1.00 {
        (1.00 - (ratio - 0.70) * 0.90).clamp(0.73, 1.00)
    } else {
        0.52
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmorWeightClass {
    Light,
    Medium,
    Heavy,
}

impl ArmorWeightClass {
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            ArmorWeightClass::Light => "Light",
            ArmorWeightClass::Medium => "Medium",
            ArmorWeightClass::Heavy => "Heavy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RollTier {
    Fast,
    Mid,
    Fat,
}

impl RollTier {
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            RollTier::Fast => "FAST",
            RollTier::Mid => "MID",
            RollTier::Fat => "FAT",
        }
    }

    #[inline]
    pub const fn index(self) -> u8 {
        match self {
            RollTier::Fast => 0,
            RollTier::Mid => 1,
            RollTier::Fat => 2,
        }
    }

    #[inline]
    pub const fn duration_ms(self) -> u32 {
        match self {
            RollTier::Fast => 330,
            RollTier::Mid => 380,
            RollTier::Fat => 520,
        }
    }

    #[inline]
    pub const fn iframe_sec(self) -> f32 {
        match self {
            RollTier::Fast => 0.30,
            RollTier::Mid => 0.26,
            RollTier::Fat => 0.18,
        }
    }

    #[inline]
    pub const fn stamina_cost(self) -> f32 {
        match self {
            RollTier::Fast => 18.0,
            RollTier::Mid => 21.0,
            RollTier::Fat => 27.0,
        }
    }

    #[inline]
    pub const fn speed_multiplier(self) -> f32 {
        match self {
            RollTier::Fast => 1.15,
            RollTier::Mid => 1.00,
            RollTier::Fat => 0.72,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorStats {
    pub id: ArmorId,
    pub name: &'static str,
    pub class: ArmorWeightClass,
    pub weight: f32,
    /// Physical damage reduction ratio in `[0.0, 0.6]`.
    pub phys_def: f32,
    /// Elemental (fire, frost, darkness) damage reduction ratio in `[0.0, 0.6]`.
    pub elem_def: f32,
    /// Bleed buildup reduction ratio in `[0.0, 0.75]`.
    pub bleed_res: f32,
    /// Added on top of `BASE_PLAYER_POISE` (`28.0`).
    pub poise_bonus: f32,
    /// Ray-traced surface reflectivity / shininess in `[0.0, 1.0]` (`>= 0.70` uses mirror `MAT_POLISHED_METAL`).
    pub rt_shininess: f32,
    pub shine_label: &'static str,
    pub lore: &'static str,
}

pub const ARMOR_TABLE: [ArmorStats; ARMOR_COUNT] = [
    ArmorStats {
        id: ArmorId::TatteredShroud,
        name: "Tattered Shroud",
        class: ArmorWeightClass::Light,
        weight: 3.5,
        phys_def: 0.00,
        elem_def: 0.08,
        bleed_res: 0.05,
        poise_bonus: 14.0,
        rt_shininess: 0.04,
        shine_label: "Matte Cloth",
        lore: "Ash-stained burial rags worn by those awakened inside an Iron Spike Tomb.",
    },
    ArmorStats {
        id: ArmorId::AshenKnightPlate,
        name: "Ashen Knight Plate",
        class: ArmorWeightClass::Medium,
        weight: 12.0,
        phys_def: 0.16,
        elem_def: 0.12,
        bleed_res: 0.20,
        poise_bonus: 28.0,
        rt_shininess: 0.78,
        shine_label: "Gleaming Steel",
        lore: "Mirror-fluted steel plate and visored helm of the sanctuary knights. Reflects torchlight cleanly.",
    },
    ArmorStats {
        id: ArmorId::WeepingCryptRobes,
        name: "Weeping Crypt Robes",
        class: ArmorWeightClass::Light,
        weight: 6.5,
        phys_def: 0.09,
        elem_def: 0.30,
        bleed_res: 0.35,
        poise_bonus: 18.0,
        rt_shininess: 0.08,
        shine_label: "Matte Velvet",
        lore: "Woven cathedral shrouds steeped in salt and incense to ward off darkness and hemorrhage.",
    },
    ArmorStats {
        id: ArmorId::RustedSentinelMail,
        name: "Rusted Sentinel Mail",
        class: ArmorWeightClass::Medium,
        weight: 16.5,
        phys_def: 0.24,
        elem_def: 0.18,
        bleed_res: 0.30,
        poise_bonus: 42.0,
        rt_shininess: 0.28,
        shine_label: "Weathered Iron",
        lore: "Oxidized horned helm and scale brigandine salvaged from the flooded basin watch.",
    },
    ArmorStats {
        id: ArmorId::BlackIronJuggernaut,
        name: "Black Iron Juggernaut",
        class: ArmorWeightClass::Heavy,
        weight: 24.0,
        phys_def: 0.36,
        elem_def: 0.26,
        bleed_res: 0.45,
        poise_bonus: 62.0,
        rt_shininess: 0.44,
        shine_label: "Burnished Plate",
        lore: "Slab-forged fortress plate of the cloister wardens; turns aside blades through sheer mass.",
    },
    ArmorStats {
        id: ArmorId::SepulcherLordRegalia,
        name: "Sepulcher Lord Regalia",
        class: ArmorWeightClass::Heavy,
        weight: 19.5,
        phys_def: 0.32,
        elem_def: 0.36,
        bleed_res: 0.50,
        poise_bonus: 54.0,
        rt_shininess: 0.84,
        shine_label: "Gilded Mirror",
        lore: "Crowned obsidian plate inlaid with gleaming mirror-gold, once worn by the Heir of Ash.",
    },
    ArmorStats {
        id: ArmorId::PaleScholarRobes,
        name: "Pale Scholar Robes",
        class: ArmorWeightClass::Light,
        weight: 5.5,
        phys_def: 0.08,
        elem_def: 0.38,
        bleed_res: 0.22,
        poise_bonus: 16.0,
        rt_shininess: 0.36,
        shine_label: "Silver Weave",
        lore: "Starlight-threaded archive vestments that shimmer softly and blunt hostile sorceries.",
    },
    ArmorStats {
        id: ArmorId::FrostfangIceplate,
        name: "Frostfang Iceplate",
        class: ArmorWeightClass::Medium,
        weight: 15.0,
        phys_def: 0.28,
        elem_def: 0.42,
        bleed_res: 0.35,
        poise_bonus: 46.0,
        rt_shininess: 0.92,
        shine_label: "Mirror Chrome-Ice",
        lore: "Crystalline silver-ice armor forged in the Frostfang Abyss. Reflects rays like polished glacial mirror.",
    },
    ArmorStats {
        id: ArmorId::CalderaObsidianPlate,
        name: "Caldera Obsidian Plate",
        class: ArmorWeightClass::Heavy,
        weight: 22.5,
        phys_def: 0.38,
        elem_def: 0.44,
        bleed_res: 0.52,
        poise_bonus: 64.0,
        rt_shininess: 0.65,
        shine_label: "Volcanic Glass",
        lore: "Lava-veined volcanic glass plate forged inside Ashcrown Volcano Citadel for the Caldera Lord's guard.",
    },
    ArmorStats {
        id: ArmorId::WandererLeather,
        name: "Wanderer's Leather",
        class: ArmorWeightClass::Light,
        weight: 7.5,
        phys_def: 0.11,
        elem_def: 0.12,
        bleed_res: 0.16,
        poise_bonus: 20.0,
        rt_shininess: 0.10,
        shine_label: "Oiled Leather",
        lore: "Road-worn hide jerkin and hood of the valley wayfarers. Light enough to roll like the wind.",
    },
    ArmorStats {
        id: ArmorId::MourningGarb,
        name: "Hollowmere Mourning Garb",
        class: ArmorWeightClass::Light,
        weight: 6.0,
        phys_def: 0.08,
        elem_def: 0.36,
        bleed_res: 0.30,
        poise_bonus: 16.0,
        rt_shininess: 0.12,
        shine_label: "Black Lace",
        lore: "Black lace and a pale veil, worn by the household of Hollowmere at a funeral that never ended.",
    },
    ArmorStats {
        id: ArmorId::LanternKeeperCoat,
        name: "Lantern Keeper's Coat",
        class: ArmorWeightClass::Light,
        weight: 9.0,
        phys_def: 0.14,
        elem_def: 0.22,
        bleed_res: 0.20,
        poise_bonus: 24.0,
        rt_shininess: 0.42,
        shine_label: "Brass & Wool",
        lore: "Coat of the manor's lamplighter. Worn on the body, the hand lantern reveals unseen things from much farther away.",
    },
    ArmorStats {
        id: ArmorId::GallowsKnightArmor,
        name: "Gallows Knight Armor",
        class: ArmorWeightClass::Heavy,
        weight: 23.0,
        phys_def: 0.37,
        elem_def: 0.24,
        bleed_res: 0.48,
        poise_bonus: 60.0,
        rt_shininess: 0.30,
        shine_label: "Hangman's Iron",
        lore: "Blackened plate of the knights who kept the southern gallows. The noose is part of the helm.",
    },
    ArmorStats {
        id: ArmorId::StormwardPlate,
        name: "Stormward Plate",
        class: ArmorWeightClass::Medium,
        weight: 16.0,
        phys_def: 0.27,
        elem_def: 0.40,
        bleed_res: 0.32,
        poise_bonus: 44.0,
        rt_shininess: 0.80,
        shine_label: "Storm Steel",
        lore: "Blue steel plate of the tundra wardens, its seams still crackling with the storm that forged it.",
    },
    ArmorStats {
        id: ArmorId::FenwardenScale,
        name: "Fenwarden Scale",
        class: ArmorWeightClass::Medium,
        weight: 14.0,
        phys_def: 0.22,
        elem_def: 0.30,
        bleed_res: 0.42,
        poise_bonus: 38.0,
        rt_shininess: 0.34,
        shine_label: "Mossy Bronze",
        lore: "Bronze scale over a reed hood, worn by the wardens of the marsh. Leeches find no purchase.",
    },
    ArmorStats {
        id: ArmorId::CrownguardGilded,
        name: "Crownguard Gilded Plate",
        class: ArmorWeightClass::Heavy,
        weight: 21.5,
        phys_def: 0.35,
        elem_def: 0.38,
        bleed_res: 0.46,
        poise_bonus: 58.0,
        rt_shininess: 0.90,
        shine_label: "Mirror Gold",
        lore: "Gilded white plate of Aurelia's Crownguard, crowned and polished to a mirror for the Queen's processions.",
    },
];

/// Maximum Equip Load scales with Endurance (`34.0` at END 10, `+2.5` per level).
#[inline]
pub fn calc_max_equip_load(end: u32) -> f32 {
    34.0 + (end.saturating_sub(10) as f32) * 2.5
}

/// Computes Souls-like roll tier from current load vs max load:
/// - Fast Roll: `<= 40%`
/// - Mid Roll:  `<= 75%`
/// - Fat Roll:  `> 75%`
#[inline]
pub fn compute_roll_tier(current_load: f32, max_load: f32) -> RollTier {
    let ratio = if max_load > 0.01 && current_load.is_finite() {
        (current_load.max(0.0)) / max_load
    } else {
        1.0
    };
    if ratio <= 0.40 {
        RollTier::Fast
    } else if ratio <= 0.75 {
        RollTier::Mid
    } else {
        RollTier::Fat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_armors_are_valid_ascii_and_distinct() {
        let mut names = std::collections::HashSet::new();
        for (i, &id) in ArmorId::ALL.iter().enumerate() {
            assert_eq!(id.index(), i);
            assert_eq!(ArmorId::from_index(i), Some(id));
            let st = id.stats();
            assert_eq!(st.id, id);
            assert!(names.insert(st.name), "duplicate armor name {}", st.name);
            assert!(st.name.is_ascii() && !st.name.is_empty());
            assert!(st.lore.is_ascii() && !st.lore.is_empty());
            assert!(st.weight > 0.0 && st.weight < 40.0);
            assert!((0.0..=0.55).contains(&st.phys_def));
            assert!((0.0..=0.55).contains(&st.elem_def));
            assert!((0.0..=0.70).contains(&st.bleed_res));
            assert!(st.poise_bonus >= 10.0);
            assert!((0.0..=1.0).contains(&st.rt_shininess));
        }
        assert_eq!(ArmorId::from_index(ARMOR_COUNT), None);
    }

    #[test]
    fn modular_armor_mixing_and_cosmetic_capes_work() {
        // Full matching set equals exact ArmorStats
        let full = ArmorLoadout::from_full_set(ArmorId::BlackIronJuggernaut, CapeId::ScorchedFire);
        let comb = full.combined_stats();
        let ref_st = ArmorId::BlackIronJuggernaut.stats();
        assert!((comb.weight - ref_st.weight).abs() < 1e-4);
        assert!((comb.phys_def - ref_st.phys_def).abs() < 1e-4);
        assert!((comb.poise_bonus - ref_st.poise_bonus).abs() < 1e-4);

        // Switching cape changes ZERO stats and ZERO weight (purely cosmetic!)
        let mut diff_cape = full;
        diff_cape.cape = CapeId::OblivionVoid;
        assert_eq!(diff_cape.combined_stats(), comb);

        // Mixing Head/Torso/Gloves/Legs/Boots blends defense, weight, and RT shininess
        let mixed = ArmorLoadout {
            head: ArmorId::FrostfangIceplate,
            torso: ArmorId::CalderaObsidianPlate,
            gloves: ArmorId::AshenKnightPlate,
            legs: ArmorId::TatteredShroud,
            boots: ArmorId::WeepingCryptRobes,
            cape: CapeId::RadiantLight,
            ..ArmorLoadout::default()
        };
        let mc = mixed.combined_stats();
        assert!(mc.weight > ArmorId::TatteredShroud.stats().weight);
        assert!(mc.weight < ArmorId::CalderaObsidianPlate.stats().weight);
        assert!(mc.avg_shininess > ArmorId::TatteredShroud.stats().rt_shininess * 5.0);

        // Verify all 10 capes are valid ASCII & Legendary light-emitting capes emit RT light
        assert_eq!(CapeId::ALL.len(), CAPE_COUNT);
        for (i, &cid) in CapeId::ALL.iter().enumerate() {
            assert_eq!(cid.index(), i);
            assert_eq!(CapeId::from_index(i), Some(cid));
            let cs = cid.stats();
            assert!(cs.name.is_ascii() && !cs.name.is_empty());
            assert!(cs.lore.is_ascii() && !cs.lore.is_empty());
        }
        assert!(CapeId::ScorchedFire.stats().emits_light);
        assert!(CapeId::RadiantLight.stats().emits_light);
        assert!(CapeId::MoltenMagma.stats().emits_light);
        assert!(!CapeId::TidalWater.stats().emits_light);
        assert!(!CapeId::OblivionVoid.stats().emits_light);
    }

    #[test]
    fn equip_load_and_roll_tiers_scale_correctly() {
        let max_base = calc_max_equip_load(10);
        assert!((max_base - 34.0).abs() < 1e-4);
        assert!(calc_max_equip_load(20) > max_base);

        assert_eq!(compute_roll_tier(8.0, max_base), RollTier::Fast);
        assert_eq!(compute_roll_tier(16.5, max_base), RollTier::Mid);
        assert_eq!(compute_roll_tier(36.0, max_base), RollTier::Fat);

        assert!(RollTier::Fast.iframe_sec() > RollTier::Mid.iframe_sec());
        assert!(RollTier::Mid.iframe_sec() > RollTier::Fat.iframe_sec());
    }
}
