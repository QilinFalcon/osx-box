//! A table object of sga: a table of records the game builds ahead and binds whole, in
//! place of one a flush fills. It names its layout and where its records are; read as the
//! game's function that builds one reads it (`table_object_build`).
use super::places::{Fields, PlacesError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableObjectPlaces {
    layout: usize,
    /// The word that names the layout carries other bits; the game's own mask takes them off.
    layout_mask: usize,
    records: usize,
}

/// What a table object names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableOfAnObject {
    pub layout: usize,
    /// Where its first record is.
    pub records: usize,
}

impl TableObjectPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            layout: fields.place("table_object_layout")?,
            layout_mask: fields.bits64("table_object_layout_mask")? as usize,
            records: fields.place("table_object_records")?,
        })
    }

    /// # Safety
    /// `object` must be a live table object of the game, laid out as discovery read it.
    pub unsafe fn read(&self, object: usize) -> TableOfAnObject {
        // SAFETY (both reads): inside the caller's live object.
        let word_at = |place: usize| unsafe { ((object + place) as *const usize).read_unaligned() };
        TableOfAnObject {
            layout: word_at(self.layout) & self.layout_mask,
            records: word_at(self.records),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_is_read_at_the_places_given_with_the_other_bits_of_its_layout_word_off() {
        let places = TableObjectPlaces::from_fields(|field| match field {
            "table_object_layout" => Some(8),
            "table_object_layout_mask" => Some(-4),
            "table_object_records" => Some(16),
            _ => None,
        })
        .unwrap();
        let object: [usize; 3] = [7, 0x1000 | 3, 0x2000];
        // SAFETY: three words that stand for the whole of the call.
        let table = unsafe { places.read(object.as_ptr() as usize) };
        assert_eq!(
            table,
            TableOfAnObject {
                layout: 0x1000,
                records: 0x2000
            }
        );
    }

    #[test]
    fn a_place_that_discovery_did_not_read_is_an_error() {
        let places = TableObjectPlaces::from_fields(|field| (field == "table_object_layout").then_some(8));
        assert_eq!(
            places,
            Err(PlacesError::FieldNotKnown {
                field: "table_object_layout_mask"
            })
        );
    }
}
