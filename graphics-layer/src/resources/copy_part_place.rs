//! Where the rows of one part of a texture lie, as the game's own function for it says: the
//! record that function fills, read. Who calls the function is `live::copy_pass`.
//!
//! The game's copy function asks it for every part of both sides. For a texture the GPU keeps
//! the record names the part by number, which the layer reads itself (`super::parts`); for a
//! texture in plain memory for the CPU it says where the part's rows start in that memory and
//! how many bytes a row has, and only that is read here.
//!
//! Read in the code of the one build: the function finds the place of the rows by the mip and
//! the layer counted from the first of the parts described, not from the texture's first.
//! Asked for one part of a texture with several, it would give the place of the first. The
//! layer asks it only for a texture of one mip and one layer, where the two are the same.
use super::places::{Fields, PlacesError, read_at};

/// Where the record keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyPartPlaces {
    kind: usize,
    kind_of_rows: u32,
    first_byte: usize,
    row_byte_count: usize,
}

impl CopyPartPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            kind: fields.place("copy_part_place_kind")?,
            kind_of_rows: fields.number("copy_part_place_kind_of_rows")?,
            first_byte: fields.place("copy_part_place_first_byte")?,
            row_byte_count: fields.place("copy_part_place_row_byte_count")?,
        })
    }

    /// The bytes a record needs: every place read here lies inside.
    pub fn record_byte_count(&self) -> usize {
        self.kind.max(self.row_byte_count).max(self.first_byte) + size_of::<u64>()
    }
}

/// The rows of a part in plain memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsLie {
    /// From the first byte of the texture's memory.
    pub first_byte: u64,
    pub row_byte_count: u32,
}

/// What the record says; nothing where it names a part of a texture the GPU keeps.
///
/// # Safety
/// `record` must be a record the game's function has filled.
pub unsafe fn read_rows(places: &CopyPartPlaces, record: usize) -> Option<RowsLie> {
    // SAFETY: the caller's record.
    unsafe {
        (read_at::<u32>(record, places.kind) == places.kind_of_rows).then(|| RowsLie {
            first_byte: read_at::<u64>(record, places.first_byte),
            row_byte_count: read_at::<u32>(record, places.row_byte_count),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::*;

    const FIELDS: &[(&str, i64)] = &[
        ("copy_part_place_kind", 8),
        ("copy_part_place_kind_of_rows", 1),
        ("copy_part_place_first_byte", 0x10),
        ("copy_part_place_row_byte_count", 0x28),
    ];

    #[test]
    fn rows_are_read_only_from_a_record_that_says_rows() {
        let places = CopyPartPlaces::from_fields(value_of(FIELDS)).unwrap();
        assert_eq!(places.record_byte_count(), 0x30);
        let rows = Object::new(0x30).put(8, 1u32).put(0x10, 0x400u64).put(0x28, 256u32);
        let numbered = Object::new(0x30).put(8, 0u32).put(0x10, 3u64);
        // SAFETY: both live in this test.
        unsafe {
            assert_eq!(
                read_rows(&places, rows.address()),
                Some(RowsLie {
                    first_byte: 0x400,
                    row_byte_count: 256
                })
            );
            assert_eq!(read_rows(&places, numbered.address()), None);
        }
    }
}
