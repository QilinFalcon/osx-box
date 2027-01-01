//! The heap of views of the layer: what a translated program of a list of the layer reads
//! its views from (`docs/graphics-layer/argument-tables.md`, step E; the plan of the whole is E.14).
//!
//! An entry is made where the game has a record made, and copied where the game copies a
//! record:
//!
//! - The layer's device tells what the game said at every call that makes a record of the
//!   heap of views, and at the one that copies records (`crate::platform::view_records`),
//!   inside the game's call. The words are
//!   translated (`crate::translation::view_entries`); bytes are looked up in the layer's
//!   book of the game's memory, a texture is asked of its owner
//!   (`super::textures_in_the_heap`), and the entry is written at the record's own slot of
//!   the layer's heap (`graphics_layer_metal::view_heap`), with a mark beside it that says whether
//!   the slot is the layer's. A record that lies in no heap is kept by its address.
//! - After the game's fill of a table, and after its build of a table object, the layer
//!   copies what the game copied: for every record, what its slot holds and its mark go to
//!   the table's slot, and the table's first slot notes which marks stand in the table.
//!
//! A slot that is not the layer's holds nothing of the shape a program reads there (one
//! texel of the view's own shape and kind for a texture, no bytes for a buffer), is counted
//! by its reason, and a stage that reads it is staged: one view the layer cannot give costs
//! that view and not the picture. A stage is refused (`crate::pass::argument_bytes`) only
//! where what a program reads at a slot is not known (`Mark::refuses_a_stage`): a read
//! through a texture of another shape is not known to be safe on the GPU.
//!
//! A table is noted by the fill or build that wrote it whole. A call that writes one slot
//! of it afterwards (the game does so to a table object, through the device) leaves the
//! note and adds the mark of what it wrote; a mark the slot held before stays noted until
//! the table is written whole again. A table whose first slot nobody wrote, or only calls
//! did with no fill or build heard, is not known and refused.
//!
//! WHAT PROTECTS THE MAC HERE: no slot ever holds the texture id 0 (`ViewHeap::write`); a
//! texture that changes is written anew in every slot that shows it inside its owner's
//! call; a buffer of the game's memory that goes is taken out of its pairs of slots, of the
//! table of pages and of every slot that shows bytes of it before it is given back
//! (`hide`).
//!
//! WHEN A SLOT IS READ: by the GPU, when the list runs. So nothing that a recorded list may
//! still read is taken out of a slot at the moment the game lets it go: memory, a texture
//! and a written view are hidden once every list recorded up to that moment has run, and
//! given back once every list recorded up to the hiding has run.
//!
//! The hearing through the host ends when the layer answers sga's own functions that make
//! views (`docs/graphics-layer/argument-tables.md`, E.12, B).
mod book;
mod copies_of_slots;
mod hearing;
mod kept_until_made;
mod report;
mod said_of_slots;
mod slots_of_another_record;

use super::answering::LocatedGame;
use super::host::ViewsOfTheHost;
use super::root_buffers_in_the_heap::{MemoryInTheHeap, SLOTS_OF_A_PAIR};
use super::textures_in_the_heap::{self as textures, ShownInASlot, TexturesShown};
use super::words_by_key::WordsByKey;
use crate::memory::book::{Due, NoTypedView, NotForTheGpu};
use crate::pass::argument_bytes::{
    HeapOfViews, HeapsOfTheLayer, NotStaged, RootBufferInTheHeap, TableOfViews, ViewInATable, ViewsForLists,
};
use crate::pass::host::BytesOfTheGame;
use crate::platform::record_heap_object::{KindOfRecords, start_of_the_visible_heap_holding, visible_heap_of};
use crate::reading::tables::{
    Bound, Category, CountsOnlyABuildTakes, PlacesError, TableEntry, TablePlaces, Writer, bound_in_slot, descriptor_record_of,
    entries_of_layout,
};
use crate::report::{StageReport, count_name_kept_once};
use crate::sga::ContextKind;
use crate::translation::view_entries::{BitsOfTheStrideWord, BufferShown, Mark, NotTheLayers, RecordSaid, ViewShown, of_said};
pub(super) use book::*;
pub(crate) use book::write_again_the_slots_of_ray_structures;
use copies_of_slots::{CopiesOfSlots, SlotBeingWritten};
pub(super) use hearing::*;
pub use hearing::{a_record_was_made, hide, records_were_copied};
use kept_until_made::{KeptUntilMade, WhatCameOfIt};
pub use report::report;
use report::*;
pub use said_of_slots::{a_view_was_made_of, said_of_the_table};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::heap::HeapEntry;
use graphics_layer_metal::memory_by_address::{self, MemoryByAddress};
use graphics_layer_metal::view_heap::{InASlot, NotMade, ViewHeap, WORDS_READ_AS_NUMBERS};
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

pub const NAME: &str = "heap_of_views";

#[derive(Debug)]
pub enum NotOn {
    Places(PlacesError),
    PlaceNotKnown(&'static str),
    TheHostDoesNothingForTheHeap,
    OnAlready,
}

struct On {
    host: ViewsOfTheHost,
    /// Where the game keeps the word it adds to the address of a table's records to name the
    /// table.
    word_added_to_a_tables_address: usize,
    record_byte_count: u64,
    image_base: usize,
    bits: BitsOfTheStrideWord,
    /// A layout as a context of the graphics kind reads it, which is the kind a table object
    /// is built from.
    tables: TablePlaces,
    only_a_build_takes: CountsOnlyABuildTakes,
}

static ON: OnceLock<On> = OnceLock::new();

impl On {
    /// The word the game names the record at `address` with.
    fn word_of(&self, address: u64) -> u64 {
        // SAFETY: a word of the mapped image, which discovery found by the code that reads it.
        address.wrapping_add(unsafe { (self.word_added_to_a_tables_address as *const u64).read_unaligned() })
    }
}

fn root_buffer(address: u64) -> RootBufferInTheHeap {
    BOOK.get()
        .expect("lists are given the views only once the heap is made")
        .memory()
        .root_buffer(address)
}

fn own_slots_of_no_known_shape() -> u32 {
    BOOK.get()
        .map_or(u32::MAX, |book| book.own_slots_of_no_known_shape.load(Ordering::Acquire))
}

fn table(word: u64) -> TableOfViews {
    let not_clean = |reason| TableOfViews::NotClean(bit_of(Mark::NotTheLayers(reason)));
    let (Some(on), Some(book)) = (ON.get(), BOOK.get()) else {
        return not_clean(NotTheLayers::NoFillHeard);
    };
    let Some(first) = book.slot_of_word(on, word) else {
        // While nobody has said where the heap of views begins, no table is known not to be
        // in it.
        return match book.start.load(Ordering::Acquire) {
            0 => not_clean(NotTheLayers::NoFillHeard),
            _ => TableOfViews::InAnotherHeap,
        };
    };
    let noted = book.tables[first as usize].load(Ordering::Acquire);
    let marks = noted & MARKS_OF_A_TABLE;
    let refusing = (0..Mark::COUNT)
        .filter(|code| Mark::of_code(*code as u8).refuses_a_stage())
        .fold(0, |bits, code| bits | 1 << code);
    match (noted & A_FILL_WAS_HEARD != 0, marks & refusing) {
        (true, 0) => {
            // Staged: each slot that is not the layer's reads as nothing of its shape.
            for code in (0..Mark::COUNT).filter(|code| marks & 1 << code != 0) {
                count(&STAGED_OVER_NOTHING_BY_MARK[code]);
            }
            if marks & said_of_slots::bits_of_the_followed() != 0 {
                said_of_slots::a_table_with_followed_marks_is_staged(book, first);
            }
            TableOfViews::Clean
        }
        (true, _) => TableOfViews::NotClean(marks),
        (false, _) if noted & A_CALL_WROTE_IT != 0 => not_clean(NotTheLayers::ATableWrittenByCalls),
        (false, _) => not_clean(NotTheLayers::NoFillHeard),
    }
}

/// Whose textures the written views show in the table object named by `word`, built for
/// `layout`: for each slot that shows a texture of an owner, its own or a copy of a view's
/// own slot, the owner's name and its number of the texture. Nothing where the table is in
/// no heap the layer knows.
///
/// # Safety
/// `layout` is a live layout of the game.
pub unsafe fn textures_written_views_show_in_a_built_table(word: u64, layout: usize) -> Vec<(&'static str, u64)> {
    let (Some(on), Some(book)) = (ON.get(), BOOK.get()) else {
        return Vec::new();
    };
    let Some(first) = book.slot_of_word(on, word) else {
        return Vec::new();
    };
    // SAFETY: passed on from the caller.
    let own_slots: Vec<u32> = unsafe { entries_of_layout(&on.tables, layout, Writer::Build(&on.only_a_build_takes)) }
        .filter(|entry| entry.category == Category::WrittenView)
        .filter_map(|entry| {
            let slot = first + (entry.byte_place_in_table as u64 / on.record_byte_count) as u32;
            book.own_slot_shown_in(slot)
        })
        .collect();
    if own_slots.is_empty() {
        return Vec::new();
    }
    let textures = textures::locked();
    own_slots
        .into_iter()
        .filter_map(|own_slot| textures.texture_shown_in_its_own_slot(own_slot))
        .collect()
}

/// Whether every slot of the table at `word` that a program writes through, by `layout`, shows
/// a texture of the owner named `owner`. False wherever that is not known: a table in no heap
/// the layer knows, a slot that shows nothing of an owner's, or anything else in one.
///
/// # Safety
/// `layout` is a live layout of the game.
pub unsafe fn every_written_view_of_a_built_table_shows_a_texture_of(owner: &str, word: u64, layout: usize) -> bool {
    let (Some(on), Some(book)) = (ON.get(), BOOK.get()) else {
        return false;
    };
    let Some(first) = book.slot_of_word(on, word) else {
        return false;
    };
    // SAFETY: passed on from the caller.
    let written = unsafe { entries_of_layout(&on.tables, layout, Writer::Build(&on.only_a_build_takes)) }
        .filter(|entry| entry.category == Category::WrittenView);
    let mut textures = None;
    for entry in written {
        let slot = first + (entry.byte_place_in_table as u64 / on.record_byte_count) as u32;
        let Some(own_slot) = book.own_slot_shown_in(slot) else {
            return false;
        };
        let shown = textures.get_or_insert_with(textures::locked).texture_shown_in_its_own_slot(own_slot);
        if !shown.is_some_and(|(of, _)| of == owner) {
            return false;
        }
    }
    true
}

/// Whose texture the record of a view at `record` shows in its own slot: the owner's name and
/// its number of the texture. Nothing where the record is in no heap the layer knows or
/// shows no texture of an owner.
pub fn texture_the_record_of_a_view_shows(record: u64) -> Option<(&'static str, u64)> {
    let (on, book) = (ON.get()?, BOOK.get()?);
    let slot = book.slot_of_a_record(on, record)?;
    let own_slot = book.own_slot_shown_in(slot)?;
    textures::locked().texture_shown_in_its_own_slot(own_slot)
}

/// Whether a slot holds a copy of a view that shows one of the textures `numbers` of the owner
/// named `owner`: a table was given the view, and no other view was written there since. A
/// table that names the view's own slot is not seen.
pub fn a_table_holds_a_view_of(owner: &str, numbers: &[u64]) -> bool {
    let Some(book) = BOOK.get() else { return false };
    let textures = textures::locked();
    numbers
        .iter()
        .flat_map(|number| textures.own_slots_showing(owner, *number))
        .any(|own_slot| book.copies.hold(*own_slot).copies().next().is_some())
}

/// What a program with `layout` may write through the written views of the table named by
/// `word`, added to `writes` (`super::writes_of_dispatches`). `filled_as`: how a fill reads the
/// layout of a table made from what a context has bound; nothing for a table other code built.
/// A slot that is not the layer's holds nothing a program could write. A table in no heap the
/// layer knows that the layout has written views in leaves the writes not known.
///
/// # Safety
/// `layout` is a live layout of the game.
pub unsafe fn written_through_a_table(
    word: u64,
    layout: usize,
    filled_as: Option<&TablePlaces>,
    writes: &mut super::writes_of_dispatches::Writes,
) {
    use super::views_of_target_textures;
    use super::writes_of_dispatches::Reached;
    let Some(on) = ON.get() else {
        return writes.is_not_known();
    };
    let is_written = |entry: &TableEntry| entry.category == Category::WrittenView;
    // SAFETY (both): passed on from the caller.
    let entries: Vec<TableEntry> = match filled_as {
        Some(places) => unsafe { entries_of_layout(places, layout, Writer::Fill) }.filter(is_written).collect(),
        None => unsafe { entries_of_layout(&on.tables, layout, Writer::Build(&on.only_a_build_takes)) }.filter(is_written).collect(),
    };
    if entries.is_empty() {
        return;
    }
    let Some((book, first)) = BOOK.get().and_then(|book| Some((book, book.slot_of_word(on, word)?))) else {
        return writes.is_not_known();
    };
    let mut views_of_targets = Vec::new();
    let textures = textures::locked();
    for entry in entries {
        let slot = first + (entry.byte_place_in_table as u64 / on.record_byte_count) as u32;
        let held = book.in_slot(slot);
        if held.mark != Mark::TheLayers {
            continue;
        }
        let reached = match book.own_slot_shown_in(slot).map(|own_slot| textures.texture_shown_in_its_own_slot(own_slot)) {
            Some(None) => continue,
            Some(Some((owner, number))) if owner == views_of_target_textures::OWNER => {
                views_of_targets.push(number);
                continue;
            }
            Some(Some((owner, number))) => Reached::whole_texture(owner, number),
            None => {
                let (entry, numbers) = (held.in_the_slot.entry, held.in_the_slot.read_as_numbers);
                let address_of_the_game = u64::from(numbers[0]) | u64::from(numbers[1] & 0xFFFF) << 32;
                match (entry.address, address_of_the_game) {
                    (0, _) => continue,
                    (first, 0) => Reached::BytesOfTheLayer { first, count: entry.metadata },
                    (_, first) => Reached::Bytes { first, count: entry.metadata },
                }
            }
        };
        writes.writes(reached);
    }
    drop(textures);
    // Every view of one texture has a number of its own: the game's texture says which are one,
    // and the view which levels and slices of it.
    const OWNER: &str = views_of_target_textures::OWNER;
    let parts = views_of_target_textures::parts_of_textures_of_the_game_of(views_of_targets.iter().copied());
    for (number, part) in views_of_targets.into_iter().zip(parts) {
        writes.writes(match part {
            Some((texture, levels, slices)) => Reached::Texture {
                owner: "a texture of the game the GPU writes",
                number: texture.0 as u64,
                levels,
                slices,
            },
            None => Reached::whole_texture(OWNER, number),
        });
    }
}

/// The game's address of the ray structure `view` names, for whoever keeps the structures
/// (`crate::rays::live`). Nothing where the table is in no heap the layer knows, or the slot
/// names no structure.
pub fn structure_named_by(view: ViewInATable) -> Option<u64> {
    let (on, book) = (ON.get()?, BOOK.get()?);
    let slot = book.slot_of_word(on, view.table)?.checked_add(view.view)?;
    let named = book.ray_structures.get(slot as usize)?.load(Ordering::Acquire);
    (named != 0).then_some(named)
}

fn a_stage_was_refused(why: NotStaged) {
    count(&REFUSED[why.index()]);
    if let NotStaged::ATableNotClean(marks) = why {
        for code in (0..Mark::COUNT).filter(|code| marks & 1 << code != 0 && Mark::of_code(*code as u8).refuses_a_stage()) {
            count(&REFUSED_BY_MARK[code]);
        }
    }
}

/// What a list of the layer stages its arguments with: the samplers and the views of the
/// layer, each nothing while the layer has none.
pub fn heaps_for_lists() -> HeapsOfTheLayer {
    #[cfg(test)]
    if BOOK.get().is_none() {
        return crate::pass::argument_bytes::made_up::HEAPS;
    }
    let views = BOOK.get().map(|book| ViewsForLists {
        heap: HeapOfViews {
            entries: book.heap.entries(),
            strides: book.heap.strides(),
            read_as_numbers: book.heap.read_as_numbers(),
            memory_by_address: book.memory_by_address.table(),
            written_pages: book.memory_by_address.written_pages(),
            locks: book.memory_by_address.locks(),
        },
        table,
        root_buffer,
        own_slots_of_no_known_shape,
    });
    HeapsOfTheLayer {
        samplers: super::samplers_of_the_layer::for_lists(),
        views,
        seconds_between_frames: crate::platform::frame_seconds::bits,
        told_of_a_refusal: a_stage_was_refused,
        rays: crate::rays::live::for_lists(),
    }
}

/// Turns the heap on: from now on the records the device tells of are kept.
pub fn turn_on(game: &LocatedGame<'_>, host: Option<ViewsOfTheHost>) -> Result<(), NotOn> {
    let host = host.ok_or(NotOn::TheHostDoesNothingForTheHeap)?;
    let places = TablePlaces::from_fields(game.base, |field| game.field(field)).map_err(NotOn::Places)?;
    let word_added = game
        .field(&ContextKind::Graphics.name_of_its_own("table_heap_start"))
        .ok_or(NotOn::PlaceNotKnown("table_heap_start"))?;
    let on = On {
        host,
        word_added_to_a_tables_address: game.base + word_added as usize,
        record_byte_count: places.descriptor_record_byte_count() as u64,
        image_base: game.base,
        bits: (host.bits_of_the_stride_word)(),
        tables: places,
        only_a_build_takes: CountsOnlyABuildTakes::from_fields(|field| game.field(field)).map_err(NotOn::Places)?,
    };
    ON.set(on).map_err(|_| NotOn::OnAlready)
}
