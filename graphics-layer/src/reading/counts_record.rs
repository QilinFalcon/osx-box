//! The record a dispatch's counts are read from by the GPU, as the game's own code finds it:
//! the game hands its function a buffer of sga and a place in it; the function takes the object
//! its list knows the buffer by, and where the buffer is a part of a larger one adds where that
//! part starts.
use crate::pass::bound::CountsRecord;

/// Where a buffer of sga keeps what the game's indirect dispatch reads of it. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordPlaces {
    flags_in_buffer: usize,
    /// A buffer with any of these flags is a part of a larger one.
    part_of_a_larger_buffer_flags: u16,
    part_start_in_buffer: usize,
    object_in_buffer: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown { field: &'static str },
    FieldOutOfRange { field: &'static str, value: i64 },
}

impl RecordPlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure.
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let known = |field| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let place = |field| -> Result<usize, PlacesError> {
            let value = known(field)?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        let flags_field = "counts_buffer_part_flags";
        let flags = known(flags_field)?;
        Ok(Self {
            flags_in_buffer: place("counts_buffer_flags")?,
            part_of_a_larger_buffer_flags: u16::try_from(flags).map_err(|_| PlacesError::FieldOutOfRange {
                field: flags_field,
                value: flags,
            })?,
            part_start_in_buffer: place("counts_buffer_part_start")?,
            object_in_buffer: place("counts_buffer_object")?,
        })
    }
}

/// The record the game's indirect dispatch will name to its list for `buffer` and a place in it.
///
/// # Safety
/// `buffer` must be a live buffer of sga whose layout `places` describes.
pub unsafe fn counts_record(places: &RecordPlaces, buffer: usize, byte_offset_in_buffer: u32) -> CountsRecord {
    // SAFETY: fields of the caller's live buffer.
    let (flags, part_start, buffer_object) = unsafe {
        (
            ((buffer + places.flags_in_buffer) as *const u16).read_unaligned(),
            ((buffer + places.part_start_in_buffer) as *const u32).read_unaligned(),
            ((buffer + places.object_in_buffer) as *const usize).read_unaligned(),
        )
    };
    let is_a_part = flags & places.part_of_a_larger_buffer_flags != 0;
    let byte_offset = byte_offset_in_buffer.wrapping_add(if is_a_part { part_start } else { 0 });
    CountsRecord {
        buffer_object,
        byte_offset: u64::from(byte_offset),
    }
}

/// Where the image keeps the one buffer of records the game fills itself each frame and names
/// to some functions by the address of a record in it. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedRecords {
    /// Where in the image the word stands that holds the address the buffer's memory starts at.
    memory_start_in_image: usize,
    /// Where in the image the word stands that holds the object the list knows the buffer by.
    object_in_image: usize,
}

impl SharedRecords {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let place = |field| -> Result<usize, PlacesError> {
            let value = value_of(field).ok_or(PlacesError::FieldNotKnown { field })?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        Ok(Self {
            memory_start_in_image: place("shared_records_memory_start")?,
            object_in_image: place("shared_records_object")?,
        })
    }
}

/// The record the game's code will name to its list for a record at `record_address` in the
/// shared buffer of records.
///
/// # Safety
/// `image_base` must be where the running game's image is mapped, and `places` read from it.
pub unsafe fn shared_record(places: &SharedRecords, image_base: usize, record_address: usize) -> CountsRecord {
    // SAFETY: two words of the mapped image's data.
    let (memory_start, buffer_object) = unsafe {
        (
            ((image_base + places.memory_start_in_image) as *const usize).read_unaligned(),
            ((image_base + places.object_in_image) as *const usize).read_unaligned(),
        )
    };
    CountsRecord {
        buffer_object,
        byte_offset: record_address.wrapping_sub(memory_start) as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_of_the_shared_buffer_is_named_by_how_far_it_is_from_the_start() {
        let image: [usize; 3] = [0, 0x7000_0000, 0x9000];
        let word = size_of::<usize>() as i64;
        let fields = [("shared_records_memory_start", word), ("shared_records_object", 2 * word)];
        let value_of = |name: &'static str| fields.iter().find(|(field, _)| *field == name).map(|(_, value)| *value);
        let places = SharedRecords::from_fields(value_of).unwrap();
        let record = unsafe { shared_record(&places, image.as_ptr() as usize, 0x7000_0040) };
        let expected = CountsRecord {
            buffer_object: 0x9000,
            byte_offset: 0x40,
        };
        assert_eq!(record, expected);
        assert_eq!(
            SharedRecords::from_fields(|_| None),
            Err(PlacesError::FieldNotKnown {
                field: "shared_records_memory_start"
            })
        );
    }

    const PART_FLAG: u16 = 0x40;
    const OBJECT: usize = 0x9000;

    fn places() -> RecordPlaces {
        let fields = [
            ("counts_buffer_flags", 2),
            ("counts_buffer_part_flags", i64::from(PART_FLAG)),
            ("counts_buffer_part_start", 4),
            ("counts_buffer_object", 8),
        ];
        RecordPlaces::from_fields(|field| fields.iter().find(|(name, _)| *name == field).map(|(_, value)| *value)).unwrap()
    }

    /// A buffer as the places above describe it: flags at byte 2, part start at 4, object at 8.
    fn buffer(flags: u16, part_start: u32) -> [u64; 2] {
        [(u64::from(flags) << 16) | (u64::from(part_start) << 32), OBJECT as u64]
    }

    #[test]
    fn a_whole_buffer_keeps_the_place_it_was_given() {
        let whole = buffer(0, 4096);
        // SAFETY: the block lives here and is as long as the places need.
        let record = unsafe { counts_record(&places(), whole.as_ptr() as usize, 24) };
        assert_eq!(
            record,
            CountsRecord {
                buffer_object: OBJECT,
                byte_offset: 24
            }
        );
    }

    #[test]
    fn a_part_of_a_larger_buffer_adds_where_it_starts() {
        let part = buffer(PART_FLAG | 1, 4096);
        // SAFETY: as above.
        let record = unsafe { counts_record(&places(), part.as_ptr() as usize, 24) };
        assert_eq!(record.byte_offset, 4096 + 24);
    }

    #[test]
    fn a_missing_field_is_named() {
        assert_eq!(
            RecordPlaces::from_fields(|_| None),
            Err(PlacesError::FieldNotKnown {
                field: "counts_buffer_part_flags"
            })
        );
    }
}
