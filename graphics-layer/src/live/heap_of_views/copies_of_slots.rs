//! Which slots hold a copy of a view's own slot that shows a texture: for each such own slot
//! the list of its copies, so that a change of the texture goes to them and looks at no other
//! slot.
//!
//! Two locks, taken in this order and never two of a kind by one thread:
//!
//! - **The slot being written** (`CopiesOfSlots::write`). Whoever writes something else at
//!   a slot holds it from before the slot leaves the list it was in until what it holds now
//!   is written and the slot stands in the list it belongs to. So which list a slot is in
//!   changes for one writer at a time, and what the slot holds is of the list it ends in.
//!   Without it two threads writing one slot both took it out and both put it in: into one
//!   list a circle, into two a slot whose links both lists follow (the freeze of run 24).
//! - **The own slot** (`CopiesOfSlots::hold`): its list and the entries of the slots in it.
//!   A change of the texture walks the list under it; a slot enters and leaves under it.
//!
//! Two threads that copy views of different textures into different slots do not wait for
//! each other.
//!
//! NOT SETTLED: a slot read as the SOURCE of a copy while another thread writes something
//! else at it. The copy then holds what either stood there; the lists stay sound.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A choice: slots share their locks by their number, in each of the two kinds.
const LOCK_COUNT: usize = 1 << 12;

/// The links hold a slot and one more; 0 is none.
pub(super) struct CopiesOfSlots {
    locks_of_slots_being_written: Box<[Mutex<()>]>,
    locks: Box<[Mutex<()>]>,
    copied_from: Box<[AtomicU32]>,
    first_copy: Box<[AtomicU32]>,
    next: Box<[AtomicU32]>,
    previous: Box<[AtomicU32]>,
}

/// A slot something else is being written at: its lock is held and it is in no list.
pub(super) struct SlotBeingWritten<'copies> {
    slot: u32,
    _lock: MutexGuard<'copies, ()>,
}

/// An own slot whose lock is held.
pub(super) struct OwnSlotHeld<'copies> {
    copies: &'copies CopiesOfSlots,
    own_slot: u32,
    _lock: MutexGuard<'copies, ()>,
}

impl CopiesOfSlots {
    pub(super) fn of_slots(slot_count: u32) -> Self {
        let links = || (0..slot_count).map(|_| AtomicU32::new(0)).collect();
        let locks = || (0..LOCK_COUNT).map(|_| Mutex::new(())).collect();
        CopiesOfSlots {
            locks_of_slots_being_written: locks(),
            locks: locks(),
            copied_from: links(),
            first_copy: links(),
            next: links(),
            previous: links(),
        }
    }

    pub(super) fn hold(&self, own_slot: u32) -> OwnSlotHeld<'_> {
        OwnSlotHeld {
            copies: self,
            own_slot,
            _lock: self.locks[own_slot as usize % LOCK_COUNT]
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// The own slot `slot` holds a copy of.
    pub(super) fn copied_from(&self, slot: u32) -> Option<u32> {
        self.copied_from[slot as usize].load(Ordering::Acquire).checked_sub(1)
    }

    /// Nothing else is written at `slot` until what is returned is dropped.
    pub(super) fn keep(&self, slot: u32) -> MutexGuard<'_, ()> {
        self.locks_of_slots_being_written[slot as usize % LOCK_COUNT]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Something else is about to be written at `slot`: it is a copy of no own slot from
    /// now on, so no change of a texture finds it, and nobody else writes something else
    /// there or puts it in a list until what is returned is dropped. Called with no own slot
    /// held and no other slot being written by this thread.
    pub(super) fn write(&self, slot: u32) -> SlotBeingWritten<'_> {
        let lock = self.keep(slot);
        // Only who holds the slot's lock changes which list it is in: what is read here
        // still holds under the lock of that list.
        if let Some(own_slot) = self.copied_from(slot) {
            self.hold(own_slot).take_out(slot);
        }
        SlotBeingWritten { slot, _lock: lock }
    }
}

impl OwnSlotHeld<'_> {
    /// `slot` holds a copy of the own slot from now on.
    pub(super) fn put_in(&self, slot: &SlotBeingWritten) {
        let slot = slot.slot;
        let copies = self.copies;
        let first = copies.first_copy[self.own_slot as usize].swap(slot + 1, Ordering::Relaxed);
        copies.next[slot as usize].store(first, Ordering::Relaxed);
        copies.previous[slot as usize].store(0, Ordering::Relaxed);
        if let Some(first) = first.checked_sub(1) {
            copies.previous[first as usize].store(slot + 1, Ordering::Relaxed);
        }
        copies.copied_from[slot as usize].store(self.own_slot + 1, Ordering::Release);
    }

    fn take_out(&self, slot: u32) {
        let copies = self.copies;
        let next = copies.next[slot as usize].load(Ordering::Relaxed);
        let previous = copies.previous[slot as usize].load(Ordering::Relaxed);
        match previous.checked_sub(1) {
            Some(previous) => copies.next[previous as usize].store(next, Ordering::Relaxed),
            None => copies.first_copy[self.own_slot as usize].store(next, Ordering::Relaxed),
        }
        if let Some(next) = next.checked_sub(1) {
            copies.previous[next as usize].store(previous, Ordering::Relaxed);
        }
        copies.copied_from[slot as usize].store(0, Ordering::Release);
    }

    /// The slots that hold a copy, the last copied first.
    pub(super) fn copies(&self) -> impl Iterator<Item = u32> {
        let link = |link: &AtomicU32| link.load(Ordering::Relaxed).checked_sub(1);
        std::iter::successors(link(&self.copies.first_copy[self.own_slot as usize]), move |slot| {
            link(&self.copies.next[*slot as usize])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copies_of(copies: &CopiesOfSlots, own_slot: u32) -> Vec<u32> {
        copies.hold(own_slot).copies().collect()
    }

    #[test]
    fn an_own_slot_names_its_copies_and_none_of_another() {
        let copies = CopiesOfSlots::of_slots(16);
        for (own_slot, copy) in [(0, 5), (0, 6), (1, 7), (0, 8)] {
            copies.hold(own_slot).put_in(&copies.write(copy));
        }
        assert_eq!(copies_of(&copies, 0), [8, 6, 5]);
        assert_eq!(copies_of(&copies, 1), [7]);
        assert_eq!(
            (copies.copied_from(5), copies.copied_from(7), copies.copied_from(9)),
            (Some(0), Some(1), None)
        );
    }

    #[test]
    fn a_slot_taken_out_from_any_place_leaves_the_others() {
        for (taken, left) in [(8, vec![6, 5]), (6, vec![8, 5]), (5, vec![8, 6])] {
            let copies = CopiesOfSlots::of_slots(16);
            for copy in [5, 6, 8] {
                copies.hold(0).put_in(&copies.write(copy));
            }
            drop(copies.write(taken));
            drop(copies.write(taken));
            assert_eq!(copies_of(&copies, 0), left);
            copies.hold(1).put_in(&copies.write(taken));
            assert_eq!((copies_of(&copies, 0), copies_of(&copies, 1)), (left, vec![taken]));
        }
    }

    #[test]
    fn threads_that_copy_at_once_lose_no_copy() {
        let copies = CopiesOfSlots::of_slots(4096);
        std::thread::scope(|threads| {
            for thread in 0..4 {
                let copies = &copies;
                threads.spawn(move || {
                    for round in 0..50 {
                        for copy in (0..256).map(|index| 1024 + thread * 256 + index) {
                            let written = copies.write(copy);
                            copies.hold((copy + round) % 3).put_in(&written);
                        }
                    }
                });
            }
        });
        let mut all: Vec<u32> = (0..3).flat_map(|own_slot| copies_of(&copies, own_slot)).collect();
        all.sort_unstable();
        assert_eq!(all, (1024..2048).collect::<Vec<u32>>());
    }

    /// The freeze of run 24: threads that write the SAME slots at once. Each list is
    /// walked no further than there are slots, so a circle fails the test and does not
    /// hang it.
    #[test]
    fn threads_that_write_the_same_slots_at_once_leave_every_list_finite_and_each_slot_in_the_list_it_names() {
        const SLOT_COUNT: u32 = 64;
        const OWN_SLOTS: u32 = 3;
        const TARGETS: std::ops::Range<u32> = 16..24;
        let copies = CopiesOfSlots::of_slots(SLOT_COUNT);
        std::thread::scope(|threads| {
            for thread in 0..6u32 {
                let copies = &copies;
                threads.spawn(move || {
                    for round in 0..20_000u32 {
                        let target = TARGETS.start + (round + thread) % TARGETS.len() as u32;
                        let written = copies.write(target);
                        // Every third write leaves the slot a copy of nothing.
                        if (round + thread) % 3 != 0 {
                            copies.hold((round / 7 + thread) % OWN_SLOTS).put_in(&written);
                        }
                    }
                });
            }
        });
        let mut list_of = graphics_layer_metal::fast_hash::Map::default();
        for own_slot in 0..OWN_SLOTS {
            let list: Vec<u32> = copies.hold(own_slot).copies().take(SLOT_COUNT as usize + 1).collect();
            assert!(list.len() <= SLOT_COUNT as usize, "the list of {own_slot} is a circle: {list:?}");
            for slot in list {
                assert_eq!(list_of.insert(slot, own_slot), None, "slot {slot} stands twice in the lists");
            }
        }
        for slot in 0..SLOT_COUNT {
            assert_eq!(copies.copied_from(slot), list_of.get(&slot).copied(), "slot {slot}");
        }
    }
}
