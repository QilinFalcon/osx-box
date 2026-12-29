//! What the slots of a table hold in the layer's heap, said for the frame book: for a
//! request for inputs (`crate::frame_book::inputs`), and for the views of two marks
//! (`crate::frame_book::marked`). Only reads the book.
//!
//! The slots of a table are those a fill or a build of it was heard writing, as the game's
//! layout placed them. A table nobody was heard writing has its first slot said alone.
#[allow(clippy::wildcard_imports)]
use super::*;
use crate::frame_book::inputs::{BYTES_OF_A_BUFFER_IN_A_SLOT, BytesRead, MOST_SLOTS_OF_A_TABLE, Shows, Slot, Table};
use crate::frame_book::marked;

/// The two marks whose views are followed through the run.
const FOLLOWED: [NotTheLayers; 2] = [NotTheLayers::ATextureOfNoOwner, NotTheLayers::ABufferOfNoElementSize];

pub(super) fn bits_of_the_followed() -> u32 {
    FOLLOWED.iter().fold(0, |bits, reason| bits | bit_of(Mark::NotTheLayers(*reason)))
}

fn followed(mark: Mark) -> Option<&'static str> {
    match mark {
        Mark::NotTheLayers(reason) if FOLLOWED.contains(&reason) => Some(reason.name()),
        _ => None,
    }
}

/// The slots of the table that begins at `first`, among the first `most` from there, and
/// whether there are more.
fn slots_of_the_table(book: &Book, first: u32, most: u32) -> (Vec<u32>, bool) {
    let is_of_it = |slot: &u32| {
        book.first_slot_of_its_table
            .get(*slot as usize)
            .is_some_and(|of| of.load(Ordering::Acquire) == first + 1)
    };
    let slots: Vec<u32> = (first..first.saturating_add(most)).filter(is_of_it).collect();
    let more = (first.saturating_add(most)..first.saturating_add(2 * most)).any(|slot| is_of_it(&slot));
    match slots.is_empty() {
        true => (vec![first], false),
        false => (slots, more),
    }
}

/// The game's address a view of a buffer said, in the words a program reads as numbers.
fn address_of_the_game_in(read_as_numbers: [u32; WORDS_READ_AS_NUMBERS]) -> u64 {
    u64::from(read_as_numbers[0]) | u64::from(read_as_numbers[1] & 0xFFFF) << 32
}

fn said_of_the_texture_of(owner: &'static str, number: u64) -> Option<String> {
    use super::super::{target_textures_of_the_layer, views_of_target_textures};
    (owner == views_of_target_textures::OWNER)
        .then(|| views_of_target_textures::texture_of_the_number(number))
        .flatten()
        .and_then(target_textures_of_the_layer::said_of_a_handle)
}

fn shown_in(book: &Book, slot: u32, held: &Held, read: &dyn Fn(u64, usize) -> BytesRead) -> Shows {
    let entry = held.in_the_slot.entry;
    if let Some(own_slot) = book.own_slot_shown_in(slot) {
        let textures = textures::locked();
        let owner = textures.texture_shown_in_its_own_slot(own_slot);
        let shows_one = textures.its_texture_has_an_entry(own_slot);
        drop(textures);
        return Shows::Texture {
            owner,
            said: owner.and_then(|(owner, number)| said_of_the_texture_of(owner, number)),
            // Nothing of its shape stands in the slot while the texture shows none.
            handle: if shows_one { entry.texture_id } else { 0 },
            least_level: f32::from_bits(entry.metadata as u32),
        };
    }
    if entry.address == 0 {
        return Shows::Nothing;
    }
    let address_of_the_game = address_of_the_game_in(held.in_the_slot.read_as_numbers);
    let byte_count = (entry.metadata as usize).min(BYTES_OF_A_BUFFER_IN_A_SLOT);
    Shows::Buffer {
        address_for_the_gpu: entry.address,
        byte_count: entry.metadata,
        address_of_the_game,
        is_typed: entry.texture_id != 0,
        bytes: (address_of_the_game != 0).then(|| read(address_of_the_game, byte_count)).flatten(),
    }
}

fn noted_of(noted: u32) -> String {
    let heard = match (noted & A_FILL_WAS_HEARD != 0, noted & A_CALL_WROTE_IT != 0) {
        (true, _) => "a fill or a build of it was heard",
        (false, true) => "NO FILL HEARD: its first slot was written by a call",
        (false, false) => "NO FILL HEARD",
    };
    let marks: Vec<&str> = (0..Mark::COUNT)
        .filter(|code| noted & MARKS_OF_A_TABLE & 1 << code != 0)
        .map(|code| Mark::of_code(code as u8).name())
        .collect();
    match marks.is_empty() {
        true => heard.to_string(),
        false => format!("{heard}; marks noted: {}", marks.join(", ")),
    }
}

/// The table the game names with `word`, slot by slot. `read`: the first bytes at an
/// address of the game's, nothing where the CPU cannot read them.
pub fn said_of_the_table(word: u64, read: &dyn Fn(u64, usize) -> BytesRead) -> Table {
    let (Some(on), Some(book)) = (ON.get(), BOOK.get()) else {
        return Table::NotInTheHeap;
    };
    let Some(first) = book.slot_of_word(on, word) else {
        return Table::NotInTheHeap;
    };
    let (slots, more_slots) = slots_of_the_table(book, first, MOST_SLOTS_OF_A_TABLE);
    let slots = slots
        .into_iter()
        .map(|slot| {
            let held = book.in_slot(slot);
            Slot {
                slot,
                place_in_the_table: slot - first,
                not_the_layers: match held.mark {
                    Mark::TheLayers => None,
                    mark => Some(mark.name()),
                },
                shows: shown_in(book, slot, &held, read),
                stride_word: held.in_the_slot.stride_word,
                read_as_numbers: held.in_the_slot.read_as_numbers,
            }
        })
        .collect();
    Table::Slots {
        first_slot: first,
        noted: noted_of(book.tables[first as usize].load(Ordering::Acquire)),
        slots,
        more_slots,
    }
}

/// The table that begins at `first` is staged with a followed mark among its slots.
pub(super) fn a_table_with_followed_marks_is_staged(book: &Book, first: u32) {
    if !marked::follows() {
        return;
    }
    for slot in slots_of_the_table(book, first, MOST_SLOTS_OF_A_TABLE).0 {
        let held = book.in_slot(slot);
        if let Some(mark) = followed(held.mark) {
            marked::staged(mark, held.in_the_slot.read_as_numbers);
        }
    }
}

/// The device has just made the record of a view at `record`, and the heap has heard of it.
/// `facts` says the resource, the view and what the owners of textures said of it; asked
/// only where the view got a followed mark.
pub fn a_view_was_made_of(record: u64, facts: impl FnOnce() -> String) {
    if !marked::follows() {
        return;
    }
    let (Some(on), Some(book)) = (ON.get(), BOOK.get()) else {
        return;
    };
    // A view keeps its record in the heap or in memory of the game's own, from where a fill
    // copies it into a table.
    let held = match book.slot_of_a_record(on, record) {
        Some(slot) => book.in_slot(slot),
        None => book.outside(record),
    };
    if let Some(mark) = followed(held.mark) {
        marked::made(mark, held.in_the_slot.read_as_numbers, &facts());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_address_of_a_buffer_is_the_first_word_and_the_low_half_of_the_second() {
        assert_eq!(address_of_the_game_in([0x1234_5678, 0xFFFF_0002, 9, 0]), 0x2_1234_5678);
    }

    #[test]
    fn a_table_is_said_with_whether_it_was_heard_and_the_marks_noted_in_it() {
        assert_eq!(noted_of(A_FILL_WAS_HEARD), "a fill or a build of it was heard");
        assert_eq!(noted_of(A_CALL_WROTE_IT), "NO FILL HEARD: its first slot was written by a call");
        let with_a_mark = A_FILL_WAS_HEARD | bit_of(Mark::NotTheLayers(NotTheLayers::ATextureOfNoOwner));
        assert_eq!(
            noted_of(with_a_mark),
            "a fill or a build of it was heard; marks noted: a texture none of the layer's owners has"
        );
    }
}
