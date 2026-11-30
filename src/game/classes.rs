//! 7 Souls-like Starting Character Classes for the Character Creation Screen.
//!
//! Each class starts with distinct Soul Level, 8-attribute spread (VIG/MND/END/STR/DEX/INT/FTH/LCK),
//! starting weapon(s), and class flavor while keeping higher-tier world armors discoverable in the world.

use crate::game::armors::ArmorId;
use crate::game::magic::SpellId;
use crate::game::player::Player;
use crate::game::save::SaveData;
use crate::game::shields::{CatalystId, HandEquipment, ShieldId};
use crate::game::weapons::WeaponId;
use serde::{Deserialize, Serialize};

pub const CLASS_COUNT: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum CharacterClass {
    #[default]
    VagabondKnight = 0,
    SawHunter = 1,
    AshenPyromancer = 2,
    PaleScholar = 3,
    IronTemplar = 4,
    BloodBandit = 5,
    DeprivedWretch = 6,
}

#[derive(Debug, Clone, Copy)]
pub struct ClassSpec {
    pub id: CharacterClass,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub start_level: u32,
    pub vig: u32,
    pub mnd: u32,
    pub end: u32,
    pub str_stat: u32,
    pub dex: u32,
    pub int: u32,
    pub fth: u32,
    pub lck: u32,
    pub primary_weapon: WeaponId,
    pub secondary_weapon: WeaponId,
    pub start_ash: u32,
    pub start_shards: u32,
    pub start_spell_hint: &'static str,
    pub start_shield_hint: &'static str,
}

impl CharacterClass {
    pub const ALL: [Self; CLASS_COUNT] = [
        Self::VagabondKnight,
        Self::SawHunter,
        Self::AshenPyromancer,
        Self::PaleScholar,
        Self::IronTemplar,
        Self::BloodBandit,
        Self::DeprivedWretch,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::VagabondKnight,
            1 => Self::SawHunter,
            2 => Self::AshenPyromancer,
            3 => Self::PaleScholar,
            4 => Self::IronTemplar,
            5 => Self::BloodBandit,
            _ => Self::DeprivedWretch,
        }
    }

    pub const fn spec(self) -> &'static ClassSpec {
        &CLASS_SPECS[self.index()]
    }

    /// Creates a fresh `SaveData` initialized from this starting class and character name.
    pub fn build_new_save(self, profile_name: &str) -> SaveData {
        let s = self.spec();
        let mut save = SaveData::default();
        save.profile_name = if profile_name.trim().is_empty() {
            s.name.to_string()
        } else {
            profile_name.trim().chars().take(16).collect()
        };
        save.class_id = self;
        save.level = s.start_level;
        save.vit = s.vig;
        save.mnd = s.mnd;
        save.end = s.end;
        save.str_stat = s.str_stat;
        save.dex = s.dex;
        save.int = s.int;
        save.fth = s.fth;
        save.arc = s.lck;
        save.max_hp = Player::calc_max_hp(s.vig);
        save.hp = save.max_hp;
        save.max_fp = Player::calc_max_fp(s.mnd);
        save.fp = save.max_fp;
        save.ash = s.start_ash;
        save.black_iron_shards = s.start_shards;
        save.primary_weapon = s.primary_weapon;
        save.secondary_weapon = s.secondary_weapon;
        save.active_weapon_slot = 0;
        save.unlocked_weapons = if s.primary_weapon == s.secondary_weapon {
            vec![s.primary_weapon]
        } else {
            vec![s.primary_weapon, s.secondary_weapon]
        };
        // Class-specific starting Left-Hand Shield / Catalyst / Dual-Wield loadout
        match self {
            Self::VagabondKnight => {
                save.left_hand = HandEquipment::Shield(ShieldId::IronKiteShield);
                save.unlocked_shields = vec![ShieldId::IronKiteShield, ShieldId::TatteredBuckler];
            }
            Self::SawHunter => {
                save.left_hand = HandEquipment::Shield(ShieldId::TatteredBuckler);
                save.left_hand_alt = HandEquipment::Weapon(WeaponId::BloodlettingDirk);
                save.unlocked_shields = vec![ShieldId::TatteredBuckler];
            }
            Self::AshenPyromancer => {
                save.left_hand = HandEquipment::Catalyst(CatalystId::EmberAshTalisman);
                save.left_hand_alt = HandEquipment::Shield(ShieldId::AshwoodRoundShield);
                save.unlocked_shields = vec![ShieldId::AshwoodRoundShield];
                save.unlocked_catalysts = vec![CatalystId::EmberAshTalisman];
                save.unlocked_spells = vec![SpellId::VolcanicFireball, SpellId::FlameCombustion];
                save.attuned_spells = vec![SpellId::VolcanicFireball, SpellId::FlameCombustion];
            }
            Self::PaleScholar => {
                save.left_hand = HandEquipment::Catalyst(CatalystId::PaleGlintStaff);
                save.left_hand_alt = HandEquipment::Shield(ShieldId::TatteredBuckler);
                save.unlocked_shields = vec![ShieldId::TatteredBuckler];
                save.unlocked_catalysts = vec![CatalystId::PaleGlintStaff];
                save.unlocked_spells = vec![SpellId::PaleSoulBolt, SpellId::HomingCrystalOrbs];
                save.attuned_spells = vec![SpellId::PaleSoulBolt, SpellId::HomingCrystalOrbs];
            }
            Self::IronTemplar => {
                save.left_hand = HandEquipment::Shield(ShieldId::TowerGreatshield);
                save.left_hand_alt = HandEquipment::Catalyst(CatalystId::EmberAshTalisman);
                save.unlocked_shields = vec![ShieldId::TowerGreatshield, ShieldId::IronKiteShield];
                save.unlocked_catalysts = vec![CatalystId::EmberAshTalisman];
                save.unlocked_spells = vec![SpellId::SacredHeal, SpellId::LightningSpear];
                save.attuned_spells = vec![SpellId::SacredHeal, SpellId::LightningSpear];
            }
            Self::BloodBandit => {
                save.left_hand = HandEquipment::Shield(ShieldId::SpikedBoneShield);
                save.left_hand_alt = HandEquipment::Weapon(WeaponId::BloodlettingDirk);
                save.unlocked_shields = vec![ShieldId::SpikedBoneShield, ShieldId::TatteredBuckler];
            }
            Self::DeprivedWretch => {
                save.left_hand = HandEquipment::Shield(ShieldId::AshwoodRoundShield);
                save.unlocked_shields = vec![ShieldId::AshwoodRoundShield];
            }
        }
        // All classes start with basic starter shroud so higher-tier armors remain world discoveries
        save.equipped_armor = ArmorId::TatteredShroud;
        save.unlocked_armors = vec![ArmorId::TatteredShroud];
        save
    }
}

const CLASS_SPECS: [ClassSpec; CLASS_COUNT] = [
    ClassSpec {
        id: CharacterClass::VagabondKnight,
        name: "Vagabond Knight",
        subtitle: "Balanced exiled swordsman trained in steel and shield defense.",
        start_level: 5,
        vig: 14,
        mnd: 10,
        end: 12,
        str_stat: 13,
        dex: 12,
        int: 9,
        fth: 9,
        lck: 10,
        primary_weapon: WeaponId::ForgottenBlade,
        secondary_weapon: WeaponId::RustedClaymore,
        start_ash: 100,
        start_shards: 4,
        start_spell_hint: "None",
        start_shield_hint: "Iron Kite Shield",
    },
    ClassSpec {
        id: CharacterClass::SawHunter,
        name: "Saw Hunter",
        subtitle: "Relentless beast-slayer agile with serrated Trick Weapons and fast rolls.",
        start_level: 5,
        vig: 13,
        mnd: 10,
        end: 13,
        str_stat: 12,
        dex: 15,
        int: 9,
        fth: 8,
        lck: 11,
        primary_weapon: WeaponId::SawCleaver,
        secondary_weapon: WeaponId::BloodlettingDirk,
        start_ash: 100,
        start_shards: 4,
        start_spell_hint: "None",
        start_shield_hint: "Tattered Buckler",
    },
    ClassSpec {
        id: CharacterClass::AshenPyromancer,
        name: "Ashen Pyromancer",
        subtitle: "Volcano acolyte channeling blazing fireballs and smoldering iron.",
        start_level: 4,
        vig: 11,
        mnd: 14,
        end: 10,
        str_stat: 11,
        dex: 10,
        int: 12,
        fth: 15,
        lck: 10,
        primary_weapon: WeaponId::RustedClaymore,
        secondary_weapon: WeaponId::ForgottenBlade,
        start_ash: 120,
        start_shards: 3,
        start_spell_hint: "Volcanic Fireball",
        start_shield_hint: "Ember Ash Talisman",
    },
    ClassSpec {
        id: CharacterClass::PaleScholar,
        name: "Pale Scholar",
        subtitle: "Drowned Archive sage wielding piercing starlight sorceries and high FP.",
        start_level: 4,
        vig: 10,
        mnd: 16,
        end: 10,
        str_stat: 9,
        dex: 12,
        int: 16,
        fth: 9,
        lck: 10,
        primary_weapon: WeaponId::WatchersSword,
        secondary_weapon: WeaponId::CursedCenser,
        start_ash: 120,
        start_shards: 3,
        start_spell_hint: "Pale Soul Bolt",
        start_shield_hint: "Pale Glint Staff",
    },
    ClassSpec {
        id: CharacterClass::IronTemplar,
        name: "Iron Templar",
        subtitle: "Heavy cathedral vanguard with crushing STR, high poise, and healing miracles.",
        start_level: 6,
        vig: 15,
        mnd: 12,
        end: 13,
        str_stat: 16,
        dex: 9,
        int: 8,
        fth: 14,
        lck: 9,
        primary_weapon: WeaponId::OssuaryMaul,
        secondary_weapon: WeaponId::ForgottenBlade,
        start_ash: 80,
        start_shards: 5,
        start_spell_hint: "Sacred Heal",
        start_shield_hint: "Tower Greatshield",
    },
    ClassSpec {
        id: CharacterClass::BloodBandit,
        name: "Blood Bandit",
        subtitle: "High-Luck scavenger boasting superior rare-loot Discovery and Bleed crits.",
        start_level: 4,
        vig: 11,
        mnd: 10,
        end: 12,
        str_stat: 10,
        dex: 15,
        int: 9,
        fth: 8,
        lck: 16,
        primary_weapon: WeaponId::BloodlettingDirk,
        secondary_weapon: WeaponId::HuntersShortbow,
        start_ash: 180,
        start_shards: 4,
        start_spell_hint: "None",
        start_shield_hint: "Spiked Bone Shield",
    },
    ClassSpec {
        id: CharacterClass::DeprivedWretch,
        name: "Deprived Wretch",
        subtitle: "Unbound Level 1 vessel with balanced 10s for pure custom builds.",
        start_level: 1,
        vig: 10,
        mnd: 10,
        end: 10,
        str_stat: 10,
        dex: 10,
        int: 10,
        fth: 10,
        lck: 10,
        primary_weapon: WeaponId::ForgottenBlade,
        secondary_weapon: WeaponId::ForgottenBlade,
        start_ash: 0,
        start_shards: 2,
        start_spell_hint: "None",
        start_shield_hint: "Ashwood Round Shield",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_seven_classes_produce_valid_distinct_saves_with_ascii_names() {
        for c in CharacterClass::ALL {
            let s = c.spec();
            assert!(s.name.is_ascii() && !s.name.is_empty());
            assert!(s.subtitle.is_ascii() && !s.subtitle.is_empty());
            let save = c.build_new_save("AshenOne");
            assert_eq!(save.profile_name, "AshenOne");
            assert_eq!(save.class_id, c);
            assert_eq!(save.level, s.start_level);
            assert_eq!(save.unlocked_armors, vec![ArmorId::TatteredShroud]);
            assert!(save.max_hp >= 100.0 && save.max_fp >= 60.0);
        }
    }
}
