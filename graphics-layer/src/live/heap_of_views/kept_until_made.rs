//! What is heard before something is made, kept in the order heard and said to it first
//! when it is made: the layer's heap of views is made after the game's first records.
//!
//! One lock stands for the order: whoever hears while anything may still wait holds it from
//! the question "is it made" to the end of the saying, so nothing heard later is said before
//! something heard earlier. Once nothing waits no lock is taken.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

pub(super) struct KeptUntilMade<Heard> {
    kept: Mutex<Vec<Heard>>,
    nothing_waits: AtomicBool,
    /// How many are kept; one more is lost.
    room: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WhatCameOfIt {
    Said,
    Kept,
    /// Not made yet and no room: it is said to nobody.
    Lost,
}

impl<Heard> KeptUntilMade<Heard> {
    pub(super) const fn with_room_for(room: usize) -> Self {
        Self {
            kept: Mutex::new(Vec::new()),
            nothing_waits: AtomicBool::new(false),
            room,
        }
    }

    /// `made`: what is said to, or nothing while it is not made; asked at every call until
    /// it is. `say` is called for everything kept, in the order heard, and then for `heard`.
    pub(super) fn hear<Made>(&self, heard: Heard, made: impl Fn() -> Option<Made>, mut say: impl FnMut(&Made, Heard)) -> WhatCameOfIt {
        if self.nothing_waits.load(Ordering::Acquire)
            && let Some(made) = made()
        {
            say(&made, heard);
            return WhatCameOfIt::Said;
        }
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if self.nothing_waits.load(Ordering::Acquire) {
            return WhatCameOfIt::Lost;
        }
        let Some(made) = made() else {
            if kept.len() == self.room {
                return WhatCameOfIt::Lost;
            }
            kept.push(heard);
            return WhatCameOfIt::Kept;
        };
        for earlier in std::mem::take(&mut *kept) {
            say(&made, earlier);
        }
        say(&made, heard);
        self.nothing_waits.store(true, Ordering::Release);
        WhatCameOfIt::Said
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn what_is_heard_before_is_said_first_and_in_the_order_heard() {
        let kept = KeptUntilMade::with_room_for(8);
        let said = RefCell::new(Vec::new());
        let say = |_: &(), heard: u32| said.borrow_mut().push(heard);
        assert_eq!(kept.hear(1, || None, say), WhatCameOfIt::Kept);
        assert_eq!(kept.hear(2, || None, say), WhatCameOfIt::Kept);
        assert!(said.borrow().is_empty());
        assert_eq!(kept.hear(3, || Some(()), say), WhatCameOfIt::Said);
        assert_eq!(*said.borrow(), [1, 2, 3]);
        assert_eq!(kept.hear(4, || Some(()), say), WhatCameOfIt::Said);
        assert_eq!(*said.borrow(), [1, 2, 3, 4]);
    }

    #[test]
    fn more_than_there_is_room_for_is_lost_and_the_rest_is_still_said() {
        let kept = KeptUntilMade::with_room_for(2);
        let said = RefCell::new(Vec::new());
        let say = |_: &(), heard: u32| said.borrow_mut().push(heard);
        assert_eq!(kept.hear(1, || None, say), WhatCameOfIt::Kept);
        assert_eq!(kept.hear(2, || None, say), WhatCameOfIt::Kept);
        assert_eq!(kept.hear(3, || None, say), WhatCameOfIt::Lost);
        assert_eq!(kept.hear(4, || Some(()), say), WhatCameOfIt::Said);
        assert_eq!(*said.borrow(), [1, 2, 4]);
    }

    #[test]
    fn made_at_the_first_hearing_nothing_is_kept() {
        let kept = KeptUntilMade::with_room_for(0);
        let said = RefCell::new(Vec::new());
        assert_eq!(
            kept.hear(7, || Some(()), |_: &(), heard: u32| said.borrow_mut().push(heard)),
            WhatCameOfIt::Said
        );
        assert_eq!(*said.borrow(), [7]);
    }
}
