//! Slots addressed by generational handles.

use crate::NodeId;

/// Values addressed by [`NodeId`]. A freed slot is used again with the next
/// generation, so an old handle never reaches the new value. A slot whose
/// generations have run out is retired: it stays empty for good, at the price
/// of a few bytes per four million uses.
pub(crate) struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// Not zero, so that slot 0 has a valid handle too.
const FIRST_GENERATION: u32 = 1;
/// The last slot, and the last generation of each.
const MAX_PART: u32 = (1 << NodeId::PART_BITS) - 1;

impl<T> Arena<T> {
    pub fn new() -> Self {
        Arena {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    /// Returns `None` when all 2^22 slots are taken.
    pub fn insert(&mut self, value: T) -> Option<NodeId> {
        if let Some(index) = self.free.pop() {
            let slot = self.slots.get_mut(index as usize)?;
            slot.value = Some(value);
            return NodeId::new(index, slot.generation);
        }
        let index = u32::try_from(self.slots.len()).ok();
        let index = index.filter(|index| *index <= MAX_PART)?;
        self.slots.push(Slot {
            generation: FIRST_GENERATION,
            value: Some(value),
        });
        NodeId::new(index, FIRST_GENERATION)
    }

    pub fn remove(&mut self, id: NodeId) -> Option<T> {
        let slot = self.slot_mut(id)?;
        let value = slot.value.take()?;
        if slot.generation < MAX_PART {
            slot.generation += 1;
            self.free.push(id.index());
        }
        Some(value)
    }

    pub fn get(&self, id: NodeId) -> Option<&T> {
        self.slots
            .get(id.index() as usize)
            .filter(|slot| slot.generation == id.generation())?
            .value
            .as_ref()
    }

    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut T> {
        self.slot_mut(id)?.value.as_mut()
    }

    fn slot_mut(&mut self, id: NodeId) -> Option<&mut Slot<T>> {
        self.slots
            .get_mut(id.index() as usize)
            .filter(|slot| slot.generation == id.generation())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_slot_does_not_accept_the_old_handle() {
        let mut arena = Arena::new();
        let old = arena.insert("old").unwrap();
        assert_eq!(arena.remove(old), Some("old"));
        let new = arena.insert("new").unwrap();
        assert_eq!(new.index(), old.index());
        assert_eq!(arena.get(old), None);
        assert_eq!(arena.remove(old), None);
        assert_eq!(arena.get(new), Some(&"new"));
    }

    #[test]
    fn a_slot_is_retired_when_its_generations_run_out() {
        let mut arena = Arena::new();
        arena.insert("first").unwrap();
        arena.slots[0].generation = MAX_PART;
        let last = NodeId::new(0, MAX_PART).unwrap();
        assert_eq!(arena.remove(last), Some("first"));
        let next = arena.insert("next").unwrap();
        assert_eq!(next.index(), 1);
        assert_eq!(arena.get(last), None);
        assert_eq!(arena.get(NodeId::new(0, FIRST_GENERATION).unwrap()), None);
    }
}
