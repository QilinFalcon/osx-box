//! A sampler as sga describes it, read from the description the game hands to the function
//! that has a sampler made (`sampler_make`: description, index in sga's table of samplers).
//!
//! Read in the code of the one build: that function turns the description into the
//! console's words field by field, and discovery witnesses the place of each field in it.
//! Two things of a description it does not read are not read here either: its first byte
//! (which named sampler it is, for the lookup in front of the function) and the bits of the
//! anisotropy byte above those the function keeps (one says the sampler takes the bias all
//! named samplers share; the function in front has applied that before this one is called).
use super::places::{Fields, PlacesError, read_at};

/// Three address modes follow one another, a byte each.
const ADDRESS_MODE_COUNT: usize = 3;

/// Where a description keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SamplerPlaces {
    filter: usize,
    address_modes: usize,
    level_bias: usize,
    anisotropy: usize,
    anisotropy_bits: u8,
    comparison: usize,
    border_colour: usize,
    level_range: usize,
    /// How many samplers sga's table holds: the count of the game's own loop over all of it.
    pub table_entry_count: u32,
}

impl SamplerPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        let address_modes = fields.place("sampler_first_address_mode")?;
        // The function reads the first two as one word and the third by itself.
        let last: i64 = fields.value("sampler_last_address_mode")?;
        if last != (address_modes + ADDRESS_MODE_COUNT - 1) as i64 {
            return Err(PlacesError::FieldOutOfRange {
                field: "sampler_last_address_mode",
                value: last,
            });
        }
        Ok(Self {
            filter: fields.place("sampler_filter")?,
            address_modes,
            level_bias: fields.place("sampler_level_bias")?,
            anisotropy: fields.place("sampler_anisotropy")?,
            anisotropy_bits: fields.number("sampler_anisotropy_bits")?,
            comparison: fields.place("sampler_comparison")?,
            border_colour: fields.place("sampler_border_colour")?,
            level_range: fields.place("sampler_level_range")?,
            table_entry_count: fields.number("sampler_table_entry_count")?,
        })
    }
}

/// The fields of a description, as they stand in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SamplerOfSga {
    pub filter: u16,
    /// Along u, v and w.
    pub address_modes: [u8; ADDRESS_MODE_COUNT],
    pub level_bias: f32,
    pub anisotropy: u8,
    pub comparison: u8,
    pub border_colour: [f32; 4],
    /// The first and the last level.
    pub level_range: [f32; 2],
}

/// # Safety
/// `description` must be a description of a sampler that `sampler_make` was called with, live
/// for the call, in the image `places` were discovered in.
pub unsafe fn read_sampler(places: &SamplerPlaces, description: usize) -> SamplerOfSga {
    // SAFETY: by the contract, every place lies inside the description.
    unsafe {
        SamplerOfSga {
            filter: read_at(description, places.filter),
            address_modes: read_at(description, places.address_modes),
            level_bias: read_at(description, places.level_bias),
            anisotropy: read_at::<u8>(description, places.anisotropy) & places.anisotropy_bits,
            comparison: read_at(description, places.comparison),
            border_colour: read_at(description, places.border_colour),
            level_range: read_at(description, places.level_range),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::*;

    const FIELDS: &[(&str, i64)] = &[
        ("sampler_filter", 20),
        ("sampler_first_address_mode", 2),
        ("sampler_last_address_mode", 4),
        ("sampler_level_bias", 8),
        ("sampler_anisotropy", 12),
        ("sampler_anisotropy_bits", 0x1f),
        ("sampler_comparison", 13),
        ("sampler_border_colour", 24),
        ("sampler_level_range", 40),
        ("sampler_table_entry_count", 128),
    ];

    #[test]
    fn a_description_is_read_at_the_places_of_discovery() {
        let places = SamplerPlaces::from_fields(value_of(FIELDS)).unwrap();
        assert_eq!(places.table_entry_count, 128);
        let description = Object::new(48)
            .put(20, 0x55u16)
            .put(2, [1u8, 3, 4])
            .put(8, -0.75f32)
            .put(12, 0x30u8)
            .put(13, 4u8)
            .put(24, [1.0f32, 0.0, 0.0, 1.0])
            .put(40, [0.0f32, 12.0]);
        // SAFETY: the object is long enough for every place.
        let read = unsafe { read_sampler(&places, description.address()) };
        assert_eq!(
            read,
            SamplerOfSga {
                filter: 0x55,
                address_modes: [1, 3, 4],
                level_bias: -0.75,
                // Only the bits the game's function keeps.
                anisotropy: 0x10,
                comparison: 4,
                border_colour: [1.0, 0.0, 0.0, 1.0],
                level_range: [0.0, 12.0],
            }
        );
    }

    #[test]
    fn places_discovery_did_not_read_or_that_do_not_fit_are_refused() {
        assert_eq!(
            SamplerPlaces::from_fields(value_of_without(FIELDS, "sampler_level_bias")),
            Err(PlacesError::FieldNotKnown {
                field: "sampler_level_bias"
            })
        );
        const APART: &[(&str, i64)] = &[("sampler_first_address_mode", 2), ("sampler_last_address_mode", 6)];
        assert_eq!(
            SamplerPlaces::from_fields(value_of(APART)),
            Err(PlacesError::FieldOutOfRange {
                field: "sampler_last_address_mode",
                value: 6
            })
        );
    }
}
