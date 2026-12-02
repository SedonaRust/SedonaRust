//! Port of `sedona.Link`.

use crate::component::Component;
use crate::schema::Slot;
use std::fmt;

/// Link models a link between two Components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Link {
    pub from_comp_id: i32,
    pub from_slot_id: i32,
    pub to_comp_id: i32,
    pub to_slot_id: i32,
}

impl Link {
    /// `new Link(fromCompId, fromSlotId, toCompId, toSlotId)`
    pub fn new(from_comp_id: i32, from_slot_id: i32, to_comp_id: i32, to_slot_id: i32) -> Link {
        Link { from_comp_id, from_slot_id, to_comp_id, to_slot_id }
    }

    /// `new Link(fromComp, fromSlot, toComp, toSlot)`
    pub fn between(from_comp: &dyn Component, from_slot: &Slot, to_comp: &dyn Component, to_slot: &Slot) -> Link {
        Link::new(from_comp.id(), from_slot.id, to_comp.id(), to_slot.id)
    }

    pub fn hash_code(&self) -> i32 {
        (self.from_comp_id << 16).wrapping_mul(66)
            ^ (self.from_slot_id << 16).wrapping_mul(13)
            ^ self.to_comp_id.wrapping_mul(7)
            ^ self.to_slot_id
    }
}

impl std::hash::Hash for Link {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_i32(self.hash_code());
    }
}

impl fmt::Display for Link {
    /// `fromCompId.fromSlotId->toCompId.toSlotId`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}->{}.{}", self.from_comp_id, self.from_slot_id, self.to_comp_id, self.to_slot_id)
    }
}
