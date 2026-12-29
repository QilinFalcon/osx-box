//! The device's methods that write a record of a heap of views or of samplers, and the one
//! that copies records. The game calls them for every record, since the byte at +0x18 of the
//! device is not 0 (`device_object.rs`):
//!
//! | Method | What it writes |
//! |---|---|
//! | +0x88 | a record of constants |
//! | +0x90, +0x98 | a view programs read, a view programs write, on a resource or on none |
//! | +0x230, +0x238 | the same two on memory at an address, with no resource |
//! | +0x1e8 | a sampler's record |
//! | +0xc0 | copies of records, one run to another |
//!
//! What a record shows goes straight to the layer's heap of views (`crate::live::heap_of_views`),
//! which keeps it by the record's address; a sampler is the layer's by the game's own object
//! and nothing is told of its record. The bytes of a record hold the number of its making and
//! nothing else: the game copies records as bytes and the layer holds a copy against its
//! source, so two records are the same bytes exactly where one is a copy of the other.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use super::record_heap_object::KindOfRecords;
use super::records_said::{
    ReadAsNumbers, VIEW_AT_AN_ADDRESS_WORD_COUNT, VIEW_WORD_COUNT, of_a_view, of_a_view_at_an_address, of_constants,
};
use super::resource_description::{Dimension, ResourceDescription, WORD_COUNT};
use super::resource_object::said_of;
use super::system;
use crate::live::views_of_target_textures::MemoryOfATexture;
use crate::live::{heap_of_views, owners_asked, views_of_target_textures};
use crate::pass::bound::ResourceObject;
use crate::translation::view_entries::RecordSaid;

pub mod place {
    pub const CONSTANTS: usize = 0x88;
    pub const READ_VIEW: usize = 0x90;
    pub const WRITTEN_VIEW: usize = 0x98;
    pub const COPIES: usize = 0xc0;
    pub const SAMPLER: usize = 0x1e8;
    pub const READ_VIEW_AT_AN_ADDRESS: usize = 0x230;
    pub const WRITTEN_VIEW_AT_AN_ADDRESS: usize = 0x238;
}

/// What stands in a record: a word that says it is one of ours, and the number of its making.
#[derive(Clone, Copy)]
#[repr(C)]
struct RecordBytes {
    made_by_the_layer: u64,
    number: u64,
}

const MADE_BY_THE_LAYER: u64 = u64::from_le_bytes(*b"a record");
const _: () = assert!(size_of::<RecordBytes>() == KindOfRecords::Samplers.record_byte_count() as usize);

static RECORDS_MADE: AtomicU64 = AtomicU64::new(0);

/// # Safety
/// `record` is a slot of a heap of views or of samplers, or 0.
unsafe fn write(record: u64) -> bool {
    if record == 0 {
        return false;
    }
    let number = RECORDS_MADE.fetch_add(1, Ordering::Relaxed) + 1;
    // SAFETY: a slot has at least the sixteen bytes of a sampler's record.
    unsafe {
        (record as *mut RecordBytes).write_unaligned(RecordBytes {
            made_by_the_layer: MADE_BY_THE_LAYER,
            number,
        })
    };
    true
}

/// # Safety
/// As `write`, for a slot of a heap of views.
unsafe fn write_a_view(record: u64, (said, read_as_numbers): (RecordSaid, ReadAsNumbers)) {
    // SAFETY: as the caller says.
    if unsafe { write(record) } {
        heap_of_views::a_record_was_made(record, &said, read_as_numbers);
    }
}

/// # Safety
/// `words` is readable for a `Words`, or null.
unsafe fn read<Words: Copy>(words: *const Words) -> Option<Words> {
    // SAFETY: as the caller says; the game aligns it or not.
    (!words.is_null()).then(|| unsafe { words.read_unaligned() })
}

/// +0x88.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn constants(_device: *const c_void, description: *const [u32; 4], record: u64) {
    // SAFETY: the game's call.
    unsafe { write_a_view(record, of_constants(read(description))) }
}

/// The owner of the views of target textures is told first, after the record is written and
/// before the heap of views hears of it, which asks that owner whose the record is.
///
/// # Safety
/// `resource` is a resource of the device the game holds, or null; `description` a view's or null.
unsafe fn view_on_a_resource(resource: usize, description: *const [u32; VIEW_WORD_COUNT], record: u64, written: bool) {
    // SAFETY: as the caller says.
    if !unsafe { write(record) } {
        return;
    }
    // SAFETY: as the caller says.
    let (said_of_it, description) = unsafe { ((resource != 0).then(|| said_of(ResourceObject(resource))), read(description)) };
    let came = views_of_target_textures::a_view_is_written(record, resource, description.as_ref(), written);
    let (said, read_as_numbers) = of_a_view(said_of_it.as_ref(), description.as_ref(), written);
    heap_of_views::a_record_was_made(record, &said, read_as_numbers);
    heap_of_views::a_view_was_made_of(record, || {
        let made_as = if written { "a written view" } else { "a read view" };
        let facts = facts_of(
            made_as,
            said_of_it.as_ref().map(|said| &said.description),
            description.as_ref().map(|words| &words[..]),
        );
        format!("{facts}; {}", owners_asked::of_a_view_on_a_resource(resource, came))
    });
}

/// +0x90.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn read_view(_device: *const c_void, resource: usize, description: *const [u32; VIEW_WORD_COUNT], record: u64) {
    // SAFETY: the game's call.
    unsafe { view_on_a_resource(resource, description, record, false) }
}

/// +0x98. The resource that counts the elements appended is not read: no program of this
/// game's appends through a view.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn written_view(
    _device: *const c_void,
    resource: usize,
    _counter: usize,
    description: *const [u32; VIEW_WORD_COUNT],
    record: u64,
) {
    // SAFETY: the game's call.
    unsafe { view_on_a_resource(resource, description, record, true) }
}

/// What the game said of a resource and of a view on it, for the views the frame book
/// follows by their mark (`crate::frame_book::marked`).
fn facts_of(made_as: &str, resource: Option<&ResourceDescription>, view: Option<&[u32]>) -> String {
    let resource = resource.map_or("no resource".to_string(), |of| {
        format!(
            "a resource of dimension {}, {} x {} x {}, {} levels, format {}, {} samples, layout {}, flags {:#x}",
            of.words[0],
            of.width(),
            of.height(),
            of.depth_or_layer_count(),
            of.level_count(),
            of.format(),
            of.sample_count(),
            of.layout(),
            of.flags()
        )
    });
    let view = view.map_or("no description of the view".to_string(), |words| {
        let words: Vec<String> = words.iter().map(|word| format!("{word:#x}")).collect();
        format!("the view's words {}", words.join(" "))
    });
    format!("{made_as}; {resource}; {view}")
}

fn memory_of_a_texture(description: &ResourceDescription, address: u64) -> MemoryOfATexture {
    MemoryOfATexture {
        address,
        width: description.width(),
        height: description.height(),
        depth_or_layer_count: description.depth_or_layer_count(),
        level_count: description.level_count(),
        is_a_volume: description.dimension() == Some(Dimension::Volume),
    }
}

/// # Safety
/// Both descriptions are the game's, or null.
unsafe fn view_at_an_address(
    resource: *const [u32; WORD_COUNT],
    description: *const [u32; VIEW_AT_AN_ADDRESS_WORD_COUNT],
    record: u64,
    written: bool,
) {
    // SAFETY: as the caller says.
    let (Some(resource), Some(description)) = (unsafe { (read(resource), read(description)) }) else {
        system::unknown_argument(
            "device",
            "view of memory at an address without a description, for the record at",
            record,
        )
    };
    let resource = ResourceDescription { words: resource };
    let (said, read_as_numbers) = of_a_view_at_an_address(&resource, &description, written);
    // The owner of the views of target textures is told first, as for a view on a resource.
    let came = match said {
        RecordSaid::Texture { .. } => {
            let address = u64::from(description[10]) | u64::from(description[11]) << 32;
            let words: &[u32; VIEW_WORD_COUNT] = description[..VIEW_WORD_COUNT].try_into().expect("ten of sixteen words");
            Some(views_of_target_textures::a_view_of_memory_is_written(
                record,
                memory_of_a_texture(&resource, address),
                words,
                written,
                // SAFETY: the object of a texture that stands, which the game has not given back.
                |object| unsafe {
                    let said = said_of(ResourceObject(object));
                    memory_of_a_texture(&said.description, said.address)
                },
            ))
        }
        _ => None,
    };
    // SAFETY: as the caller says.
    unsafe { write_a_view(record, (said, read_as_numbers)) };
    heap_of_views::a_view_was_made_of(record, || {
        let made_as = if written {
            "a written view of memory at an address"
        } else {
            "a read view of memory at an address"
        };
        let facts = facts_of(made_as, Some(&resource), Some(&description[..]));
        format!("{facts}; {}", owners_asked::of_a_view_at_an_address(came))
    });
}

/// +0x230.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn read_view_at_an_address(
    _device: *const c_void,
    resource: *const [u32; WORD_COUNT],
    description: *const [u32; VIEW_AT_AN_ADDRESS_WORD_COUNT],
    record: u64,
) {
    // SAFETY: the game's call.
    unsafe { view_at_an_address(resource, description, record, false) }
}

/// +0x238.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn written_view_at_an_address(
    _device: *const c_void,
    resource: *const [u32; WORD_COUNT],
    description: *const [u32; VIEW_AT_AN_ADDRESS_WORD_COUNT],
    record: u64,
) {
    // SAFETY: the game's call.
    unsafe { view_at_an_address(resource, description, record, true) }
}

/// +0x1e8. What the sampler is, the layer reads from the game's own sampler.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn sampler(_device: *const c_void, _description: *const c_void, record: u64) {
    // SAFETY: the game's call.
    unsafe { write(record) };
}

/// +0xc0: `count` records of `kind` from `from` to `to`.
///
/// # Safety
/// The game's call: both runs are records of heaps of that kind.
unsafe extern "system" fn copies(_device: *const c_void, count: u32, to: u64, from: u64, kind: u32) {
    let Some(kind) = KindOfRecords::of(kind) else {
        system::unknown_argument("device", "kind of records to copy", u64::from(kind))
    };
    if to == 0 || from == 0 {
        return;
    }
    let byte_count = count as usize * kind.record_byte_count() as usize;
    // SAFETY: as the caller says; the runs may overlap.
    unsafe { std::ptr::copy(from as *const u8, to as *mut u8, byte_count) };
    if kind == KindOfRecords::Views {
        heap_of_views::records_were_copied(from, to, count);
    }
}

pub fn methods_of_the_device() -> [(usize, *const c_void); 7] {
    [
        (place::CONSTANTS, constants as *const c_void),
        (place::READ_VIEW, read_view as *const c_void),
        (place::WRITTEN_VIEW, written_view as *const c_void),
        (place::COPIES, copies as *const c_void),
        (place::SAMPLER, sampler as *const c_void),
        (place::READ_VIEW_AT_AN_ADDRESS, read_view_at_an_address as *const c_void),
        (place::WRITTEN_VIEW_AT_AN_ADDRESS, written_view_at_an_address as *const c_void),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_records_are_the_same_bytes_only_where_one_is_a_copy_of_the_other() {
        let mut records = [[0u8; 32]; 4];
        let at = |records: &mut [[u8; 32]; 4], index: usize| records[index].as_mut_ptr() as u64;
        let description = [0x1000u32, 0, 256, 0];
        unsafe {
            constants(std::ptr::null(), &description, at(&mut records, 0));
            constants(std::ptr::null(), &description, at(&mut records, 1));
        }
        assert_ne!(records[0], records[1]);
        unsafe { copies(std::ptr::null(), 2, at(&mut records, 2), at(&mut records, 0), 0) };
        assert_eq!(records[2..], records[..2]);
        // No record: nothing is written and nothing told.
        unsafe { constants(std::ptr::null(), &description, 0) };
    }

    #[test]
    fn a_samplers_record_fits_its_sixteen_bytes() {
        let mut records = [[0u8; 16]; 2];
        unsafe { sampler(std::ptr::null(), std::ptr::null(), records[0].as_mut_ptr() as u64) };
        assert_eq!(&records[0][..8], b"a record");
        assert_eq!(records[1], [0; 16]);
    }
}
