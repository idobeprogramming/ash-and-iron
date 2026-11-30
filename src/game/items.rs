//! Quick-item belt, Spike Tomb reserve refill rules, weapon resins, and
//! Lumen Flashbang illumination/exposure constants for Ash & Iron.

use crate::engine::terminal::Rgb;
use crate::game::weapons::{ElementKind, StatusKind};
use serde::{Deserialize, Serialize};

pub const ITEM_COUNT: usize = 9;

pub const RESIN_DURATION_SEC: f32 = 25.0;
pub const RESIN_BLOOD_DAMAGE_BONUS: f32 = 8.0;
pub const RESIN_BLEED_BUILDUP: f32 = 28.0;
pub const RESIN_ELEMENT_DAMAGE_BONUS: f32 = 10.0;
pub const RESIN_ELEMENT_STATUS_BUILDUP: f32 = 26.0;

pub const ASHEN_VIAL_HEAL_AMOUNT: f32 = 120.0;
pub const ASHEN_VIAL_HEAL_RATIO: f32 = 0.55;

pub const FLASHBANG_ILLUMINATION_DURATION_SEC: f32 = 15.0;
pub const FLASHBANG_ILLUMINATION_RADIUS: f32 = 28.0;
pub const FLASHBANG_ILLUMINATION_INTENSITY: f32 = 4.2;
pub const FLASHBANG_AMBIENT_BOOST: f32 = 0.52;
pub const FLASHBANG_BLIND_DURATION_SEC: f32 = 4.0;
pub const FLASHBANG_STAGGER_DURATION_SEC: f32 = 1.6;
pub const FLASHBANG_EXPOSE_DURATION_SEC: f32 = 15.0;
pub const FLASHBANG_SYRITH_DAMAGE_MULT: f32 = 1.35;
pub const FLASHBANG_THROW_SPEED: f32 = 16.0;

pub const PITCH_FIREBOMB_DAMAGE: f32 = 85.0;
pub const PITCH_FIREBOMB_BURN_BUILDUP: f32 = 55.0;
pub const PITCH_FIREBOMB_RADIUS: f32 = 3.2;
pub const PITCH_FIREBOMB_THROW_SPEED: f32 = 14.0;

pub const THROWING_DAGGER_DAMAGE: f32 = 24.0;
pub const THROWING_DAGGER_POISE_DAMAGE: f32 = 14.0;
pub const THROWING_DAGGER_SPEED: f32 = 24.0;

pub const CINDER_SHARD_ASH_VALUE: u32 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(usize)]
pub enum ItemId {
    #[default]
    AshenVial = 0,
    LumenFlashbang = 1,
    PitchFirebomb = 2,
    ThrowingDagger = 3,
    BloodResin = 4,
    CinderResin = 5,
    RimeResin = 6,
    CinderShard = 7,
    AshenManaPhial = 8,
}

impl ItemId {
    pub const COUNT: usize = ITEM_COUNT;

    pub const ALL: [ItemId; ITEM_COUNT] = [
        ItemId::AshenVial,
        ItemId::LumenFlashbang,
        ItemId::PitchFirebomb,
        ItemId::ThrowingDagger,
        ItemId::BloodResin,
        ItemId::CinderResin,
        ItemId::RimeResin,
        ItemId::CinderShard,
        ItemId::AshenManaPhial,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(ItemId::AshenVial),
            1 => Some(ItemId::LumenFlashbang),
            2 => Some(ItemId::PitchFirebomb),
            3 => Some(ItemId::ThrowingDagger),
            4 => Some(ItemId::BloodResin),
            5 => Some(ItemId::CinderResin),
            6 => Some(ItemId::RimeResin),
            7 => Some(ItemId::CinderShard),
            8 => Some(ItemId::AshenManaPhial),
            _ => None,
        }
    }

    #[inline]
    pub fn spec(self) -> &'static ItemSpec {
        &ITEM_SPECS[self.index()]
    }

    #[inline]
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    #[inline]
    pub fn short_label(self) -> &'static str {
        self.spec().short_label
    }

    #[inline]
    pub fn description(self) -> &'static str {
        self.spec().description
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemSpec {
    pub id: ItemId,
    pub name: &'static str,
    pub short_label: &'static str,
    pub description: &'static str,
    pub carry_cap: u16,
    pub reserve_cap: u16,
    pub refills_base_on_tomb_rest: bool,
    pub refills_from_reserve_on_tomb_rest: bool,
    pub tint: Rgb,
}

const ITEM_SPECS: [ItemSpec; ITEM_COUNT] = [
    ItemSpec {
        id: ItemId::AshenVial,
        name: "Ashen Vial",
        short_label: "VIAL",
        description: "Sacred cinder-water flask sealed with iron wax. Restores vitality and refills completely inside any Iron Spike Tomb.",
        carry_cap: 3,
        reserve_cap: 0,
        refills_base_on_tomb_rest: true,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::BLOOD,
    },
    ItemSpec {
        id: ItemId::LumenFlashbang,
        name: "Lumen Flashbang",
        short_label: "FLSH",
        description: "Phosphor-iron canister that floods a dark chamber in blinding light for 15 seconds, staggering and exposing Syrith and Shadow Stalkers. Restocked from reserve at Iron Spike Tombs.",
        carry_cap: 2,
        reserve_cap: 20,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: true,
        tint: Rgb::FLASH_WHITE,
    },
    ItemSpec {
        id: ItemId::PitchFirebomb,
        name: "Pitch Firebomb",
        short_label: "BOMB",
        description: "Clay vessel packed with rendered pitch and coal dust. Shatters on impact into an explosive ring of lingering fire.",
        carry_cap: 5,
        reserve_cap: 30,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::EMBER,
    },
    ItemSpec {
        id: ItemId::ThrowingDagger,
        name: "Throwing Dagger",
        short_label: "DAGR",
        description: "Balanced iron bodkin forged for silent mid-range harassment and interrupting distant archers.",
        carry_cap: 10,
        reserve_cap: 40,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::IRON,
    },
    ItemSpec {
        id: ItemId::BloodResin,
        name: "Blood Resin",
        short_label: "BLDR",
        description: "Coagulated crimson sap rubbed onto a blade. Coats the equipped weapon with Bleed buildup for 25 seconds.",
        carry_cap: 3,
        reserve_cap: 15,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::DARK_BLOOD,
    },
    ItemSpec {
        id: ItemId::CinderResin,
        name: "Cinder Resin",
        short_label: "CNDR",
        description: "Smoldering charcoal paste applied along steel. Imbues attacks with Fire damage and Burn buildup for 25 seconds.",
        carry_cap: 3,
        reserve_cap: 15,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::EMBER,
    },
    ItemSpec {
        id: ItemId::RimeResin,
        name: "Rime Resin",
        short_label: "RIME",
        description: "Crystallized hoarfrost tallow harvested from deep crypts. Imbues attacks with Frost damage and Frostbite for 25 seconds.",
        carry_cap: 3,
        reserve_cap: 15,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::PALE_FLAME,
    },
    ItemSpec {
        id: ItemId::CinderShard,
        name: "Cinder Shard",
        short_label: "SHRD",
        description: "Warm ember fragment crackling with trapped souls. Crush to immediately gain 250 Ash.",
        carry_cap: 99,
        reserve_cap: 99,
        refills_base_on_tomb_rest: false,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::GOLD,
    },
    ItemSpec {
        id: ItemId::AshenManaPhial,
        name: "Ashen Mana Phial",
        short_label: "MANA",
        description: "Cerulean distilled starlight flask. Restores 65% Focus Points (FP) and refills completely at any Iron Spike Tomb.",
        carry_cap: 2,
        reserve_cap: 0,
        refills_base_on_tomb_rest: true,
        refills_from_reserve_on_tomb_rest: false,
        tint: Rgb::PALE_FLAME,
    },
];

/// Returns normalized `[0.0, 1.0]` Lumen Flashbang intensity at `elapsed_sec` after detonation.
#[inline]
pub fn flashbang_intensity_at(elapsed_sec: f32) -> f32 {
    if !elapsed_sec.is_finite()
        || elapsed_sec < 0.0
        || elapsed_sec >= FLASHBANG_ILLUMINATION_DURATION_SEC
    {
        return 0.0;
    }
    (1.0 - elapsed_sec / FLASHBANG_ILLUMINATION_DURATION_SEC).powf(0.65)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryItem {
    pub id: ItemId,
    pub carried: u16,
    pub reserve: u16,
}

impl InventoryItem {
    #[inline]
    pub const fn new(id: ItemId, carried: u16, reserve: u16) -> Self {
        Self {
            id,
            carried,
            reserve,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemBelt {
    pub slots: Vec<InventoryItem>,
    pub active_slot: usize,
}

impl Default for ItemBelt {
    fn default() -> Self {
        Self::starter()
    }
}

impl ItemBelt {
    pub fn starter() -> Self {
        Self {
            slots: vec![
                InventoryItem::new(ItemId::AshenVial, 3, 0),
                InventoryItem::new(ItemId::LumenFlashbang, 2, 2),
                InventoryItem::new(ItemId::PitchFirebomb, 2, 1),
                InventoryItem::new(ItemId::ThrowingDagger, 5, 5),
                InventoryItem::new(ItemId::BloodResin, 1, 1),
                InventoryItem::new(ItemId::CinderResin, 1, 1),
                InventoryItem::new(ItemId::RimeResin, 1, 1),
                InventoryItem::new(ItemId::CinderShard, 1, 1),
                InventoryItem::new(ItemId::AshenManaPhial, 2, 0),
            ],
            active_slot: 0,
        }
    }

    pub fn empty() -> Self {
        Self {
            slots: ItemId::ALL
                .iter()
                .map(|&id| InventoryItem::new(id, 0, 0))
                .collect(),
            active_slot: 0,
        }
    }

    /// Deduplicates slots by `ItemId` (summing and clamping to item caps) and clamps `active_slot`.
    pub fn sanitize(&mut self) {
        let mut deduped: Vec<InventoryItem> = Vec::with_capacity(self.slots.len());
        for &item in &self.slots {
            let spec = item.id.spec();
            if let Some(existing) = deduped.iter_mut().find(|slot| slot.id == item.id) {
                existing.carried = existing.carried.saturating_add(item.carried).min(spec.carry_cap);
                existing.reserve = existing.reserve.saturating_add(item.reserve).min(spec.reserve_cap);
            } else {
                deduped.push(InventoryItem {
                    id: item.id,
                    carried: item.carried.min(spec.carry_cap),
                    reserve: item.reserve.min(spec.reserve_cap),
                });
            }
        }
        self.slots = deduped;
        if self.slots.is_empty() {
            self.active_slot = 0;
        } else if self.active_slot >= self.slots.len() {
            self.active_slot = self.slots.len() - 1;
        }
    }

    #[inline]
    pub fn active_item(&self) -> Option<&InventoryItem> {
        if self.slots.is_empty() {
            return None;
        }
        self.slots.get(self.active_slot).or_else(|| self.slots.first())
    }

    #[inline]
    pub fn active_item_id(&self) -> Option<ItemId> {
        self.active_item().map(|item| item.id)
    }

    pub fn next_slot(&mut self) {
        if self.slots.is_empty() {
            self.active_slot = 0;
            return;
        }
        self.active_slot = (self.active_slot + 1) % self.slots.len();
    }

    pub fn prev_slot(&mut self) {
        if self.slots.is_empty() {
            self.active_slot = 0;
            return;
        }
        let len = self.slots.len();
        self.active_slot = (self.active_slot + len - (1 % len)) % len;
    }

    /// Adds `amount` units of `id`, filling `carried` up to `carry_cap` first and overflowing
    /// into `reserve` up to `reserve_cap`. Returns the actual total units stored.
    pub fn add_item(&mut self, id: ItemId, amount: u16) -> u16 {
        if amount == 0 {
            return 0;
        }
        let spec = id.spec();
        let slot_idx = match self.slots.iter().position(|slot| slot.id == id) {
            Some(idx) => idx,
            None => {
                self.slots.push(InventoryItem::new(id, 0, 0));
                self.slots.len() - 1
            }
        };
        let slot = &mut self.slots[slot_idx];
        let carry_space = spec.carry_cap.saturating_sub(slot.carried);
        let to_carry = amount.min(carry_space);
        slot.carried = slot.carried.saturating_add(to_carry);

        let remaining = amount - to_carry;
        let reserve_space = spec.reserve_cap.saturating_sub(slot.reserve);
        let to_reserve = remaining.min(reserve_space);
        slot.reserve = slot.reserve.saturating_add(to_reserve);

        to_carry.saturating_add(to_reserve)
    }

    /// Consumes one unit from the currently active slot if `carried > 0`.
    pub fn consume_active(&mut self) -> Option<ItemId> {
        if self.slots.is_empty() {
            return None;
        }
        let idx = if self.active_slot < self.slots.len() {
            self.active_slot
        } else {
            0
        };
        let slot = &mut self.slots[idx];
        if slot.carried > 0 {
            slot.carried -= 1;
            Some(slot.id)
        } else {
            None
        }
    }

    /// Consumes one unit of `id` from `carried` if available.
    pub fn consume_item(&mut self, id: ItemId) -> bool {
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == id) {
            if slot.carried > 0 {
                slot.carried -= 1;
                return true;
            }
        }
        false
    }

    #[inline]
    pub fn carried_count(&self, id: ItemId) -> u16 {
        self.slots
            .iter()
            .find(|slot| slot.id == id)
            .map(|slot| slot.carried)
            .unwrap_or(0)
    }

    #[inline]
    pub fn reserve_count(&self, id: ItemId) -> u16 {
        self.slots
            .iter()
            .find(|slot| slot.id == id)
            .map(|slot| slot.reserve)
            .unwrap_or(0)
    }

    /// Applies Iron Spike Tomb rest replenishment:
    /// - Unconditionally restores `AshenVial` to `carry_cap` (creating/restoring slot if absent).
    /// - Refills `LumenFlashbang` up to `carry_cap` strictly from `reserve`.
    pub fn rest_at_tomb(&mut self) {
        let vial_cap = ItemId::AshenVial.spec().carry_cap;
        if let Some(vial_slot) = self.slots.iter_mut().find(|s| s.id == ItemId::AshenVial) {
            vial_slot.carried = vial_cap;
        } else {
            self.slots.insert(0, InventoryItem::new(ItemId::AshenVial, vial_cap, 0));
            if self.active_slot < self.slots.len() && self.slots.len() > 1 {
                self.active_slot = (self.active_slot + 1).min(self.slots.len() - 1);
            }
        }

        let flash_cap = ItemId::LumenFlashbang.spec().carry_cap;
        if let Some(flash_slot) = self
            .slots
            .iter_mut()
            .find(|s| s.id == ItemId::LumenFlashbang)
        {
            if flash_slot.carried < flash_cap && flash_slot.reserve > 0 {
                let needed = flash_cap - flash_slot.carried;
                let transfer = needed.min(flash_slot.reserve);
                flash_slot.carried += transfer;
                flash_slot.reserve -= transfer;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResinBuff {
    pub element: ElementKind,
    pub status: StatusKind,
    pub remaining_sec: f32,
}

impl ResinBuff {
    pub fn from_item(id: ItemId) -> Option<Self> {
        match id {
            ItemId::BloodResin => Some(Self {
                element: ElementKind::Physical,
                status: StatusKind::Bleed,
                remaining_sec: RESIN_DURATION_SEC,
            }),
            ItemId::CinderResin => Some(Self {
                element: ElementKind::Fire,
                status: StatusKind::Burn,
                remaining_sec: RESIN_DURATION_SEC,
            }),
            ItemId::RimeResin => Some(Self {
                element: ElementKind::Frost,
                status: StatusKind::Frost,
                remaining_sec: RESIN_DURATION_SEC,
            }),
            _ => None,
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.remaining_sec.is_finite() && self.remaining_sec > 0.0
    }

    /// Advances the resin timer by `dt` seconds. Returns `true` if still active.
    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.remaining_sec.is_finite() {
            self.remaining_sec = 0.0;
            return false;
        }
        if dt.is_finite() && dt > 0.0 {
            self.remaining_sec = (self.remaining_sec - dt).max(0.0);
        }
        self.is_active()
    }

    /// Ticks an optional active resin slot and clears it to `None` when expired.
    pub fn tick_slot(slot: &mut Option<ResinBuff>, dt: f32) {
        if let Some(buff) = slot.as_mut() {
            if !buff.tick(dt) {
                *slot = None;
            }
        }
    }

    /// Applies a resin item to an optional active resin slot, overwriting any existing buff.
    pub fn apply_to_slot(slot: &mut Option<ResinBuff>, id: ItemId) -> bool {
        if let Some(buff) = Self::from_item(id) {
            *slot = Some(buff);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_id_roundtrip_and_ascii_descriptions() {
        assert_eq!(ItemId::ALL.len(), ITEM_COUNT);
        for (expected_idx, &id) in ItemId::ALL.iter().enumerate() {
            assert_eq!(id.index(), expected_idx);
            assert_eq!(ItemId::from_index(expected_idx), Some(id));
            assert!(!id.name().is_empty());
            assert!(id.name().is_ascii());
            assert!(!id.short_label().is_empty());
            assert!(id.short_label().is_ascii());
            assert!(!id.description().is_empty());
            assert!(id.description().is_ascii());
        }
        assert_eq!(ItemId::from_index(ITEM_COUNT), None);
        assert_eq!(ItemId::from_index(999), None);
    }

    #[test]
    fn belt_cycling_wraps_and_handles_empty() {
        let mut empty_belt = ItemBelt {
            slots: Vec::new(),
            active_slot: 0,
        };
        assert_eq!(empty_belt.active_item(), None);
        assert_eq!(empty_belt.active_item_id(), None);
        empty_belt.next_slot();
        empty_belt.prev_slot();
        assert_eq!(empty_belt.active_slot, 0);

        let mut belt = ItemBelt::starter();
        let count = belt.slots.len();
        assert_eq!(belt.active_slot, 0);
        belt.prev_slot();
        assert_eq!(belt.active_slot, count - 1);
        belt.next_slot();
        assert_eq!(belt.active_slot, 0);
        for _ in 0..count {
            belt.next_slot();
        }
        assert_eq!(belt.active_slot, 0);
    }

    #[test]
    fn add_item_fills_carried_then_reserve_with_caps() {
        let mut belt = ItemBelt::empty();
        // LumenFlashbang carry_cap = 2, reserve_cap = 20 -> total cap 22
        let stored_first = belt.add_item(ItemId::LumenFlashbang, 5);
        assert_eq!(stored_first, 5);
        assert_eq!(belt.carried_count(ItemId::LumenFlashbang), 2);
        assert_eq!(belt.reserve_count(ItemId::LumenFlashbang), 3);

        let stored_overflow = belt.add_item(ItemId::LumenFlashbang, 100);
        assert_eq!(stored_overflow, 17);
        assert_eq!(belt.carried_count(ItemId::LumenFlashbang), 2);
        assert_eq!(belt.reserve_count(ItemId::LumenFlashbang), 20);

        // Adding beyond full caps stores 0
        assert_eq!(belt.add_item(ItemId::LumenFlashbang, 10), 0);
    }

    #[test]
    fn consume_active_never_underflows_or_touches_reserve() {
        let mut belt = ItemBelt::starter();
        belt.active_slot = 1; // LumenFlashbang: starter 2 carried, 2 reserve
        assert_eq!(belt.active_item_id(), Some(ItemId::LumenFlashbang));

        assert_eq!(belt.consume_active(), Some(ItemId::LumenFlashbang));
        assert_eq!(belt.consume_active(), Some(ItemId::LumenFlashbang));
        assert_eq!(belt.carried_count(ItemId::LumenFlashbang), 0);
        assert_eq!(belt.reserve_count(ItemId::LumenFlashbang), 2);

        // Further consumption yields None and does not touch reserve
        assert_eq!(belt.consume_active(), None);
        assert_eq!(belt.carried_count(ItemId::LumenFlashbang), 0);
        assert_eq!(belt.reserve_count(ItemId::LumenFlashbang), 2);
    }

    #[test]
    fn spike_tomb_rest_refills_vials_and_flashbangs_from_reserve() {
        let mut belt = ItemBelt::empty();
        // Vials start at 0 carried, 0 reserve
        belt.add_item(ItemId::LumenFlashbang, 3); // 2 carried, 1 reserve
        assert!(belt.consume_item(ItemId::LumenFlashbang));
        assert!(belt.consume_item(ItemId::LumenFlashbang));
        // Now 0 carried, 1 reserve (needs 2, only 1 available -> partial refill)
        belt.rest_at_tomb();
        assert_eq!(belt.carried_count(ItemId::AshenVial), 3);
        assert_eq!(belt.carried_count(ItemId::LumenFlashbang), 1);
        assert_eq!(belt.reserve_count(ItemId::LumenFlashbang), 0);

        // Full reserve refill case
        let mut belt2 = ItemBelt::starter();
        belt2.add_item(ItemId::LumenFlashbang, 5); // carried=2, reserve=7
        assert!(belt2.consume_item(ItemId::LumenFlashbang));
        assert!(belt2.consume_item(ItemId::LumenFlashbang));
        assert!(belt2.consume_item(ItemId::AshenVial));
        belt2.rest_at_tomb();
        assert_eq!(belt2.carried_count(ItemId::AshenVial), 3);
        assert_eq!(belt2.carried_count(ItemId::LumenFlashbang), 2);
        assert_eq!(belt2.reserve_count(ItemId::LumenFlashbang), 5);
    }

    #[test]
    fn resin_buff_duration_overwrite_and_expiration() {
        let mut slot: Option<ResinBuff> = None;
        assert!(!ResinBuff::apply_to_slot(&mut slot, ItemId::AshenVial));
        assert!(slot.is_none());

        assert!(ResinBuff::apply_to_slot(&mut slot, ItemId::BloodResin));
        let buff = slot.expect("blood resin active");
        assert_eq!(buff.element, ElementKind::Physical);
        assert_eq!(buff.status, StatusKind::Bleed);
        assert!((buff.remaining_sec - 25.0).abs() < 1e-5);

        // Advance partially, then overwrite with CinderResin
        ResinBuff::tick_slot(&mut slot, 12.0);
        assert!((slot.unwrap().remaining_sec - 13.0).abs() < 1e-5);

        assert!(ResinBuff::apply_to_slot(&mut slot, ItemId::CinderResin));
        let cinder = slot.unwrap();
        assert_eq!(cinder.element, ElementKind::Fire);
        assert_eq!(cinder.status, StatusKind::Burn);
        assert!((cinder.remaining_sec - 25.0).abs() < 1e-5);

        // Negative or zero dt does not increase or produce NaN
        ResinBuff::tick_slot(&mut slot, -5.0);
        ResinBuff::tick_slot(&mut slot, 0.0);
        assert!((slot.unwrap().remaining_sec - 25.0).abs() < 1e-5);

        // Over-budget dt expires cleanly to None without underflow or NaN
        ResinBuff::tick_slot(&mut slot, 100.0);
        assert!(slot.is_none());
    }

    #[test]
    fn flashbang_constants_and_decay_curve() {
        assert!((FLASHBANG_ILLUMINATION_DURATION_SEC - 15.0).abs() < 1e-5);
        assert!((FLASHBANG_EXPOSE_DURATION_SEC - 15.0).abs() < 1e-5);
        assert!(FLASHBANG_SYRITH_DAMAGE_MULT > 1.0);

        assert!((flashbang_intensity_at(0.0) - 1.0).abs() < 1e-5);
        assert!(flashbang_intensity_at(7.5) > 0.0);
        assert!(flashbang_intensity_at(14.99) > 0.0);
        assert_eq!(flashbang_intensity_at(15.0), 0.0);
        assert_eq!(flashbang_intensity_at(20.0), 0.0);
        assert_eq!(flashbang_intensity_at(-0.1), 0.0);
        assert_eq!(flashbang_intensity_at(f32::NAN), 0.0);
        assert_eq!(flashbang_intensity_at(f32::INFINITY), 0.0);
    }
}
