//! The records of the views a pass draws into: the device's +0xa0 (a colour target's) and
//! +0xa8 (a depth target's), one place of the image each. A record holds what the game said:
//! the resource and, where the game gave one, the view's description of six words. Whoever
//! makes the pass reads it back by the record's address (`said_at`), which is the word the
//! game names the view by.
use std::ffi::c_void;

use super::record_heap_object::KindOfRecords;
use crate::pass::bound::ResourceObject;

pub mod place {
    pub const COLOUR_TARGET_VIEW: usize = 0xa0;
    pub const DEPTH_TARGET_VIEW: usize = 0xa8;
}

pub const VIEW_WORD_COUNT: usize = 6;

const A_COLOUR_TARGET_VIEW: u64 = u64::from_le_bytes(*b"colour v");
const A_DEPTH_TARGET_VIEW: u64 = u64::from_le_bytes(*b"depth vi");

#[derive(Clone, Copy)]
#[repr(C)]
struct RecordBytes {
    what: u64,
    resource: u64,
    described: u32,
    description: [u32; VIEW_WORD_COUNT],
}

const _: () = assert!(size_of::<RecordBytes>() <= KindOfRecords::ColourTargetViews.record_byte_count() as usize);

/// What the game said of a view a pass draws into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetViewSaid {
    pub depth: bool,
    /// Nothing for a view on no resource.
    pub resource: Option<ResourceObject>,
    /// Nothing where the game gave none: the whole of the resource, in its own format.
    pub description: Option<[u32; VIEW_WORD_COUNT]>,
}

/// # Safety
/// `record` is a slot of a heap of target views, or 0; `description` six words or null.
unsafe fn write(what: u64, resource: usize, description: *const [u32; VIEW_WORD_COUNT], record: u64) {
    if record == 0 {
        return;
    }
    // SAFETY: as the caller says.
    let said = (!description.is_null()).then(|| unsafe { description.read_unaligned() });
    let bytes = RecordBytes {
        what,
        resource: resource as u64,
        described: u32::from(said.is_some()),
        description: said.unwrap_or_default(),
    };
    // SAFETY: a slot of such a heap has 128 bytes.
    unsafe { (record as *mut RecordBytes).write_unaligned(bytes) };
}

/// What the game said of the view whose record is at `record`; nothing where no method of
/// this file wrote one there.
///
/// # Safety
/// `record` is 0 or the word the game names a target view by: a slot of a heap of target views.
pub unsafe fn said_at(record: u64) -> Option<TargetViewSaid> {
    if record == 0 {
        return None;
    }
    // SAFETY: as the caller says.
    let bytes = unsafe { (record as *const RecordBytes).read_unaligned() };
    let depth = match bytes.what {
        A_COLOUR_TARGET_VIEW => false,
        A_DEPTH_TARGET_VIEW => true,
        _ => return None,
    };
    Some(TargetViewSaid {
        depth,
        resource: (bytes.resource != 0).then_some(ResourceObject(bytes.resource as usize)),
        description: (bytes.described != 0).then_some(bytes.description),
    })
}

/// +0xa0.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn colour_target_view(
    _device: *const c_void,
    resource: usize,
    description: *const [u32; VIEW_WORD_COUNT],
    record: u64,
) {
    // SAFETY: the game's call.
    unsafe { write(A_COLOUR_TARGET_VIEW, resource, description, record) }
}

/// +0xa8.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn depth_target_view(
    _device: *const c_void,
    resource: usize,
    description: *const [u32; VIEW_WORD_COUNT],
    record: u64,
) {
    // SAFETY: the game's call.
    unsafe { write(A_DEPTH_TARGET_VIEW, resource, description, record) }
}

pub fn methods_of_the_device() -> [(usize, *const c_void); 2] {
    [
        (place::COLOUR_TARGET_VIEW, colour_target_view as *const c_void),
        (place::DEPTH_TARGET_VIEW, depth_target_view as *const c_void),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_views_record_gives_back_what_the_game_said() {
        let mut record = [0u8; 128];
        let at = record.as_mut_ptr() as u64;
        assert_eq!(unsafe { said_at(at) }, None);
        let description = [28, 4, 1, 0, 0, 0];
        unsafe { colour_target_view(std::ptr::null(), 0x5000, &description, at) };
        let said = TargetViewSaid {
            depth: false,
            resource: Some(ResourceObject(0x5000)),
            description: Some(description),
        };
        assert_eq!(unsafe { said_at(at) }, Some(said));
        unsafe { depth_target_view(std::ptr::null(), 0, std::ptr::null(), at) };
        assert_eq!(
            unsafe { said_at(at) },
            Some(TargetViewSaid {
                depth: true,
                resource: None,
                description: None
            })
        );
        assert_eq!(unsafe { said_at(0) }, None);
    }
}
