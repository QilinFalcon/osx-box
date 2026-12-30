//! What the heap of views hears: a record the game has made, records it has copied, and memory
//! that is gone.
//!
//! The layer's heap is made at the first record heard once the game's own heap of views
//! stands and the translation can be asked. The game makes records before that (the heaps
//! nothing of the GPU reads come first, and views of nothing are made into them), and copies
//! them into its tables for as long as it runs: so what is heard before the heap is kept, in
//! the order heard, and said to the heap when it is made.
#[allow(clippy::wildcard_imports)]
use super::*;
use graphics_layer_metal::fast_hash::{Set as HashSet};

/// A choice: how many records heard before the layer has its heap are kept for it. One more
/// is lost and counted, and a table it is copied into is never clean.
const ROOM_FOR_WHAT_IS_HEARD_BEFORE_THE_HEAP: usize = 1 << 16;

#[derive(Clone, Copy)]
enum Heard {
    Made {
        record: u64,
        said: RecordSaid,
        read_as_numbers: [u32; WORDS_READ_AS_NUMBERS],
        /// Whose the texture of the record is: asked when the record is made, which is when
        /// its owner knows.
        texture: Option<textures::TextureOfAnOwner>,
    },
    Copied {
        from: u64,
        to: u64,
        record_count: u32,
    },
}

static HEARD_BEFORE_THE_HEAP: KeptUntilMade<Heard> = KeptUntilMade::with_room_for(ROOM_FOR_WHAT_IS_HEARD_BEFORE_THE_HEAP);

fn say(on: &On, book: &Book, heard: Heard) {
    match heard {
        Heard::Made {
            record,
            said,
            read_as_numbers,
            texture,
        } => {
            let slot = book.slot_of_a_record(on, record);
            let mark = book.a_record_is_made(record, slot, of_said(&said, on.bits), read_as_numbers, texture);
            count(&MADE_WITH_MARK[usize::from(mark.code())]);
        }
        Heard::Copied { from, to, record_count } => {
            for index in 0..u64::from(record_count) {
                let (from, to) = (from + index * on.record_byte_count, to + index * on.record_byte_count);
                book.a_record_is_copied(on, from, to, book.slot_of_a_record(on, to), A_CALL_WROTE_IT);
            }
        }
    }
}

/// Says `heard` to the heap, behind everything heard before it; keeps it while there is no heap.
fn hear(on: &On, heard: Heard) {
    match HEARD_BEFORE_THE_HEAP.hear(heard, || book(on), |book, heard| say(on, *book, heard)) {
        WhatCameOfIt::Said => {}
        WhatCameOfIt::Kept => count(&KEPT_FOR_THE_HEAP),
        WhatCameOfIt::Lost => count(&HEARD_WITHOUT_A_HEAP),
    }
}

pub fn a_record_was_made(record: u64, said: &RecordSaid, read_as_numbers: [u32; WORDS_READ_AS_NUMBERS]) {
    let Some(on) = ON.get() else { return };
    count(&MADE[said.kind_index()]);
    let texture = match said {
        RecordSaid::Texture { .. } => textures::owner_of_the_record(record),
        _ => None,
    };
    hear(
        on,
        Heard::Made {
            record,
            said: *said,
            read_as_numbers,
            texture,
        },
    );
}

pub fn records_were_copied(from: u64, to: u64, record_count: u32) {
    let Some(on) = ON.get() else { return };
    COPIED.fetch_add(u64::from(record_count), Ordering::Relaxed);
    hear(on, Heard::Copied { from, to, record_count });
}

/// The game has filled `table` for `layout` from `context`, by a fill of a flush.
///
/// # Safety
/// The fill copies the records itself, so the layer copies what it copied: every record
/// the fill took is copied in the layer's heap, and the table's first slot notes the marks
/// of its slots.
///
/// # Safety
/// As `crate::reading::tables::table_holds_what_is_bound`: called on the thread that records
/// into `context`, right after the game's fill of `table` for `layout`.
pub(in crate::live) unsafe fn a_table_was_filled(places: &TablePlaces, context: usize, layout: usize, table: usize) {
    let writer = Writer::Fill;
    let Some(on) = ON.get() else { return };
    let Some(book) = BOOK.get() else {
        return count(&FILLS_HEARD_WITHOUT_A_HEAP);
    };
    count(&FILLS_HEARD);
    let Some(first) = book.slot_of_a_record(on, table as u64) else {
        return;
    };
    let record_byte_count = places.descriptor_record_byte_count();
    let mut marks = 0;
    // SAFETY (the calls of `reading`): passed on from the caller.
    for (number, entry) in unsafe { entries_of_layout(places, layout, writer) }.enumerate() {
        let place = (entry.byte_place_in_table / record_byte_count) as u32;
        let Some(slot) = first.checked_add(place).filter(|slot| *slot < book.first_pair - SLOTS_OF_A_PAIR) else {
            marks |= bit_of(Mark::NotTheLayers(NotTheLayers::NotHeard));
            continue;
        };
        let copy = table + entry.byte_place_in_table;
        let bound = unsafe { bound_in_slot(places, context, &entry) };
        let mark = match unsafe { descriptor_record_of(places, &entry, bound) } {
            // SAFETY: the record the fill copied and its copy in the table, both of the
            // game's memory and of a record's bytes.
            Some(source) if unsafe { the_bytes_are_the_same(source, copy, record_byte_count) } => {
                book.a_record_is_copied(on, source as u64, copy as u64, Some(slot), A_FILL_COPIED_INTO_IT)
            }
            // The table holds another record than the one read as its source. What the
            // slot holds is not known; what the program reads there is: the layout names
            // the empty record the game itself puts where nothing is bound, and the slot
            // takes what that one holds. Counted as an error: the layer read the game wrong.
            Some(source) => {
                count(&COPIES_WHOSE_RECORD_IS_NOT_THE_SOURCES);
                // SAFETY: as of the comparison above.
                unsafe { another_record_is_noted(on, number, &entry, bound, source, copy, record_byte_count) };
                match unsafe { descriptor_record_of(places, &entry, Bound::Nothing) } {
                    Some(empty) => book.a_record_is_copied(on, empty as u64, copy as u64, Some(slot), A_FILL_COPIED_INTO_IT),
                    None => unreachable!("where nothing is bound an entry takes an empty record"),
                }
            }
            None => {
                let held = book.not_the_layers(NotTheLayers::RawMemoryLeftByTheFill, [0; WORDS_READ_AS_NUMBERS]);
                book.put_what_shows_no_texture(copy as u64, Some(slot), held, A_FILL_COPIED_INTO_IT);
                held.mark
            }
        };
        book.first_slot_of_its_table[slot as usize].store(first + 1, Ordering::Release);
        count(&COPIED_BY_FILLS_WITH_MARK[usize::from(mark.code())]);
        if mark != Mark::TheLayers {
            marks |= bit_of(mark);
        }
    }
    if marks == 0 {
        count(&FILLS_THAT_LEFT_A_CLEAN_TABLE);
    }
    book.tables[first as usize].store(A_FILL_WAS_HEARD | marks, Ordering::Release);
}

/// The game has built the table object whose records are at `table` for `layout`. The
/// build has the device copy every record (`crate::platform::view_records`), so each slot
/// holds what was heard of it already: the table's first slot notes the marks of its slots.
///
/// # Safety
/// `layout` is the live layout of the table object, right after the game's build of it.
pub(in crate::live) unsafe fn a_table_was_built(layout: usize, table: usize) {
    let Some(on) = ON.get() else { return };
    let Some(book) = BOOK.get() else {
        return count(&FILLS_HEARD_WITHOUT_A_HEAP);
    };
    count(&FILLS_HEARD);
    let Some(first) = book.slot_of_a_record(on, table as u64) else {
        return;
    };
    let mut marks = 0;
    // SAFETY: passed on from the caller.
    for entry in unsafe { entries_of_layout(&on.tables, layout, Writer::Build(&on.only_a_build_takes)) } {
        let place = (entry.byte_place_in_table as u64 / on.record_byte_count) as u32;
        let Some(slot) = first.checked_add(place).filter(|slot| *slot < book.first_pair - SLOTS_OF_A_PAIR) else {
            marks |= bit_of(Mark::NotTheLayers(NotTheLayers::NotHeard));
            continue;
        };
        let mark = book.in_slot(slot).mark;
        book.first_slot_of_its_table[slot as usize].store(first + 1, Ordering::Release);
        count(&COPIED_BY_FILLS_WITH_MARK[usize::from(mark.code())]);
        if mark != Mark::TheLayers {
            marks |= bit_of(mark);
        }
    }
    if marks == 0 {
        count(&FILLS_THAT_LEFT_A_CLEAN_TABLE);
    }
    book.tables[first as usize].store(A_FILL_WAS_HEARD | marks, Ordering::Release);
}

/// # Safety
/// `source` and `copy` are `record_byte_count` readable bytes each.
unsafe fn another_record_is_noted(
    on: &On,
    number: usize,
    entry: &TableEntry,
    bound: Bound,
    source: usize,
    copy: usize,
    record_byte_count: usize,
) {
    // SAFETY: the caller's.
    let words_at = |address: usize| -> Vec<u64> {
        (0..record_byte_count / size_of::<u64>())
            .map(|word| unsafe { (address as *const u64).add(word).read_unaligned() })
            .collect()
    };
    let (of_the_source, of_the_copy) = (words_at(source), words_at(copy));
    let differing: Vec<String> = (0..of_the_source.len())
        .filter(|word| of_the_source[*word] != of_the_copy[*word])
        .map(|word| word.to_string())
        .collect();
    let returns_to = super::super::places_of_passes::where_the_call_returns_to().map_or_else(
        || "a place not noted".to_string(),
        |address| match address.checked_sub(on.image_base) {
            // The image of this build is smaller than this; beyond it is no code of the game.
            Some(place) if place < 1 << 32 => format!("+{place:#x}"),
            _ => "code that is not the game's".to_string(),
        },
    );
    // A record the layer's device wrote is a word that says so and the number of its
    // making (`crate::platform::view_records`): where both are such records, the numbers
    // say which was made later.
    let which_is_later = match (of_the_source.as_slice(), of_the_copy.as_slice()) {
        ([said, source, ..], [also_said, copy, ..]) if said == also_said && source > copy => {
            "the source's first word is the table's and its second is higher (made later, if both are the device's)"
        }
        ([said, source, ..], [also_said, copy, ..]) if said == also_said && source < copy => {
            "the source's first word is the table's and its second is lower (made earlier, if both are the device's)"
        }
        _ => "the first words are not the same",
    };
    let kind = format!(
        "a fill called from {returns_to}, a {}, bound: {}, words that differ: {}, {which_is_later}",
        entry.category.name(),
        match bound {
            Bound::Nothing => format!("nothing (empty kind {})", entry.empty_kind),
            Bound::Object(_) => "an object".to_string(),
            Bound::RawMemory { .. } => "raw memory".to_string(),
        },
        differing.join(" "),
    );
    slots_of_another_record::note(kind, || {
        format!(
            "entry {number}, slot {} of the context, the source holds {of_the_source:x?}, the table {of_the_copy:x?}",
            entry.slot_index
        )
    });
}

/// # Safety
/// Both are `byte_count` readable bytes.
pub(super) unsafe fn the_bytes_are_the_same(one: usize, other: usize, byte_count: usize) -> bool {
    // SAFETY: the caller's.
    unsafe { std::slice::from_raw_parts(one as *const u8, byte_count) == std::slice::from_raw_parts(other as *const u8, byte_count) }
}

/// Buffers and texture buffers have left the book of the game's memory and every list
/// recorded before that has run (`crate::memory::book`, "In what order one goes"): from now
/// on no slot shows them, and they are given back only after the lists recorded up to now.
/// The ids of the typed views that a record shows, in the heap or outside it. Nothing while
/// there is no heap.
pub fn typed_views_shown() -> Option<HashSet<u64>> {
    let book = BOOK.get()?;
    let highest = book.highest_slot_written.load(Ordering::Acquire);
    let outside = OUTSIDE.all().map(|[_, texture_id, ..]| texture_id);
    Some(book.heap.texture_buffers_shown(highest).chain(outside).collect())
}

/// Every slot that still shows one shows a buffer of no bytes: found by what stands in the
/// slot, so a slot written anew meanwhile is left alone; one pass over the slots for all of
/// them, with no lock held. The pairs that show a buffer's bytes and their pages go too (`super::super::root_buffers_in_the_heap`). The slot's mark stays,
/// since what a program reads of memory the game let go is nobody's to say.
pub fn hide(due: &Due) {
    let (Some(book), Some(on)) = (BOOK.get(), ON.get()) else { return };
    book.memory().buffers_are_hidden(due);
    let highest = book.highest_slot_written.load(Ordering::Acquire);
    let slots = book.heap.show_no_bytes_where(
        highest,
        |stride_word| on.bits.numbers_of(stride_word),
        |entry| due.hides_the_texture_buffer(entry.texture_id) || due.hides_the_byte_at(entry.address),
    );
    SLOTS_WHOSE_MEMORY_WENT.fetch_add(u64::from(slots), Ordering::Relaxed);
}
