//! While the pipelines are built for the first time the game's window shows how far it is, in
//! place of a title that answers no button.
use crate::shader_conversion::edge::building;
use host_native::{Entry, ShowBuilding};
use std::time::Duration;

const BETWEEN_LOOKS: Duration = Duration::from_millis(200);
/// Fewer are built before anybody could read it.
const WORTH_SHOWING: usize = 200;

fn show(built: usize, all: usize) {
    // SAFETY: the words are the entry's.
    unsafe { crate::native::enter(Entry::ShowBuilding, &mut ShowBuilding { built: built as u64, all: all as u64 }) };
}

/// Until the player plays.
pub fn watch() {
    std::thread::spawn(|| {
        let mut is_shown = false;
        while !crate::input::edge::has_begun() {
            let (built, all) = building();
            let was_shown = is_shown;
            is_shown = built < all && (was_shown || all - built >= WORTH_SHOWING);
            // Once more behind the last, which takes it away.
            if is_shown || was_shown {
                show(built, all);
            }
            std::thread::sleep(BETWEEN_LOOKS);
        }
    });
}
