//! A copy of bytes from one address of the game's memory to another, asked of a list by its
//! own method (`crate::platform::list_object`, +0x1f0): one function of the game's calls it,
//! with the target, the source and the count worked out, and no function of sga's stands
//! around it that the layer answers. Read in the one build that exists; not watched in the
//! running game.
//!
//! The copy is one command between the buffers the book of the game's memory holds, put at
//! this point of the list behind what the thread still holds for it. Everything else is
//! refused by name and counted: bytes the book does not hold whole, ranges that overlap
//! (Metal copies no buffer onto itself where the ranges meet), no bytes.
use crate::pass::host::{BytesOfTheGame, ListObject};
use crate::platform::place_in_a_list::PlaceInAList;
use crate::report::StageReport;
use graphics_layer_metal::list::{BufferBytes, Command, ListRecorder};
use graphics_layer_metal::native_library::Work;
use std::sync::atomic::{AtomicU64, Ordering};

const NAMES: [&str; 6] = [
    "copies between addresses made",
    "REFUSED: no bytes",
    "REFUSED: the two ranges overlap",
    "REFUSED: the book does not hold the target's bytes",
    "REFUSED: the book does not hold the source's bytes",
    "REFUSED: the layer's queues do not stand",
];
const MADE: usize = 0;
const NO_BYTES: usize = 1;
const OVERLAP: usize = 2;
const TARGET_NOT_HELD: usize = 3;
const SOURCE_NOT_HELD: usize = 4;
const NO_LISTS: usize = 5;

static COUNTS: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

/// What is asked, or the row it is refused by before the book is asked.
fn asked(target: u64, source: u64, byte_count: u64) -> Result<[BytesOfTheGame; 2], usize> {
    if byte_count == 0 {
        return Err(NO_BYTES);
    }
    if target.abs_diff(source) < byte_count {
        return Err(OVERLAP);
    }
    Ok([target, source].map(|address| BytesOfTheGame { address, byte_count }))
}

/// The row of the outcome.
fn copy(
    lists: Option<&dyn PlaceInAList>,
    held: impl Fn(BytesOfTheGame) -> Option<BufferBytes>,
    list: ListObject,
    [target, source, byte_count]: [u64; 3],
) -> usize {
    let [target, source] = match asked(target, source, byte_count) {
        Ok(asked) => asked,
        Err(why) => return why,
    };
    let Some(lists) = lists else { return NO_LISTS };
    let Some(target) = held(target) else { return TARGET_NOT_HELD };
    let Some(source) = held(source) else { return SOURCE_NOT_HELD };
    let mut recorder = ListRecorder::new();
    recorder.record(Command::CopyBuffer {
        source,
        target,
        byte_count,
    });
    lists.put(list, Work::Compute(recorder.finish()));
    MADE
}

/// The game's list `list` is asked for `byte_count` bytes from `source` to `target`, on the
/// thread that records it.
pub fn asked_of_a_list(list: ListObject, target: u64, source: u64, byte_count: u64) {
    crate::rays::calls_that_belong_together::something_else_follows();
    super::compute_pass::put_in_what_this_thread_holds_for(list);
    let held = |bytes| super::memory_of_the_game::buffer_bytes(bytes).ok();
    let lists = crate::platform::place_in_a_list::lists_of_the_running_game();
    let outcome = copy(lists, held, list, [target, source, byte_count]);
    COUNTS[outcome].fetch_add(1, Ordering::Relaxed);
}

pub fn report() -> Option<StageReport> {
    let counts: Vec<(&'static str, u64)> = NAMES
        .into_iter()
        .zip(COUNTS.iter().map(|count| count.load(Ordering::Relaxed)))
        .collect();
    counts.iter().any(|(_, count)| *count != 0).then(|| StageReport {
        name: "copies_between_addresses".to_string(),
        counts,
        first_difference: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::place_in_a_list::testing::PutInLists;
    use graphics_layer_metal::list::BufferHandle;

    const LIST: ListObject = ListObject(0x10);

    fn held_below(end: u64) -> impl Fn(BytesOfTheGame) -> Option<BufferBytes> {
        move |bytes| {
            (bytes.address + bytes.byte_count <= end).then_some(BufferBytes {
                buffer: BufferHandle(7),
                first_byte: bytes.address,
            })
        }
    }

    #[test]
    fn a_copy_the_book_holds_both_sides_of_is_one_command_in_the_list_it_was_asked_of() {
        let put = PutInLists::default();
        assert_eq!(copy(Some(&put), held_below(0x1000), LIST, [0x100, 0x200, 0x40]), MADE);
        let put = put.0.lock().expect("not poisoned");
        let [(list, Work::Compute(recorded))] = put.as_slice() else {
            panic!("one list of one copy: {put:?}");
        };
        assert_eq!(*list, LIST);
        assert!(!recorded.words().is_empty());
    }

    #[test]
    fn nothing_is_put_for_no_bytes_for_ranges_that_meet_or_for_bytes_the_book_does_not_hold() {
        let put = PutInLists::default();
        let copy = |held_end, numbers| copy(Some(&put), held_below(held_end), LIST, numbers);
        assert_eq!(copy(0x1000, [0x100, 0x200, 0]), NO_BYTES);
        assert_eq!(copy(0x1000, [0x100, 0x13f, 0x40]), OVERLAP);
        assert_eq!(copy(0x1000, [0x13f, 0x100, 0x40]), OVERLAP);
        assert_eq!(copy(0x1000, [0x100, 0x140, 0x40]), MADE);
        assert_eq!(copy(0x1000, [0xfe0, 0x100, 0x40]), TARGET_NOT_HELD);
        assert_eq!(copy(0x1000, [0x100, 0xfe0, 0x40]), SOURCE_NOT_HELD);
        assert_eq!(super::copy(None, held_below(0x1000), LIST, [0x100, 0x200, 0x40]), NO_LISTS);
        assert_eq!(put.0.lock().expect("not poisoned").len(), 1);
    }
}
