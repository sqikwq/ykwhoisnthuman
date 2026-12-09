//! Items on the floor, in the inventory, and worn equipment.
//!
//! These types are plain simulation state: they store stable content ids and
//! never touch the terminal. Names are resolved through
//! [`World::display_name`](crate::sim::world::World::display_name), which knows
//! about identification and potion/scroll disguises.

use crate::content::ItemKind;
use crate::sim::point::Point;

/// An item lying on the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroundItem {
    /// Tile the item occupies.
    pub pos: Point,
    /// Stable content id of the item template.
    pub template_id: &'static str,
}

/// An item carried in the player's inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvItem {
    /// Stable content id of the item template.
    pub template_id: &'static str,
}

/// Equipment slots worn by the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Equipment {
    /// Worn weapon.
    pub weapon: Option<&'static str>,
    /// Worn armour.
    pub armor: Option<&'static str>,
    /// Worn neck accessory.
    pub accessory: Option<&'static str>,
    /// Worn ring.
    pub ring: Option<&'static str>,
}

/// One equipment slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Hand weapon.
    Weapon,
    /// Body armour.
    Armor,
    /// Neck accessory.
    Accessory,
    /// Finger ring.
    Ring,
}

impl Equipment {
    /// Returns the template id worn in `slot`, if any.
    pub fn get(&self, slot: Slot) -> Option<&'static str> {
        match slot {
            Slot::Weapon => self.weapon,
            Slot::Armor => self.armor,
            Slot::Accessory => self.accessory,
            Slot::Ring => self.ring,
        }
    }

    /// Replaces the template id worn in `slot`.
    pub fn set(&mut self, slot: Slot, id: Option<&'static str>) {
        match slot {
            Slot::Weapon => self.weapon = id,
            Slot::Armor => self.armor = id,
            Slot::Accessory => self.accessory = id,
            Slot::Ring => self.ring = id,
        }
    }

    /// Maps an item kind to its equipment slot; consumables have none.
    pub fn slot_for(kind: ItemKind) -> Option<Slot> {
        match kind {
            ItemKind::Weapon => Some(Slot::Weapon),
            ItemKind::Armor => Some(Slot::Armor),
            ItemKind::Accessory => Some(Slot::Accessory),
            ItemKind::Ring => Some(Slot::Ring),
            ItemKind::Potion | ItemKind::Scroll => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equipment_get_and_set_are_slot_specific() {
        let mut equipment = Equipment::default();

        assert_eq!(equipment.get(Slot::Weapon), None);

        equipment.set(Slot::Weapon, Some("rusty_sword"));
        equipment.set(Slot::Ring, Some("ring_protection"));

        assert_eq!(equipment.get(Slot::Weapon), Some("rusty_sword"));
        assert_eq!(equipment.get(Slot::Ring), Some("ring_protection"));
        assert_eq!(equipment.get(Slot::Armor), None);

        equipment.set(Slot::Weapon, None);
        assert_eq!(equipment.get(Slot::Weapon), None);
    }

    #[test]
    fn slot_for_maps_equipment_but_not_consumables() {
        assert_eq!(Equipment::slot_for(ItemKind::Weapon), Some(Slot::Weapon));
        assert_eq!(Equipment::slot_for(ItemKind::Armor), Some(Slot::Armor));
        assert_eq!(
            Equipment::slot_for(ItemKind::Accessory),
            Some(Slot::Accessory)
        );
        assert_eq!(Equipment::slot_for(ItemKind::Ring), Some(Slot::Ring));
        assert_eq!(Equipment::slot_for(ItemKind::Potion), None);
        assert_eq!(Equipment::slot_for(ItemKind::Scroll), None);
    }
}
