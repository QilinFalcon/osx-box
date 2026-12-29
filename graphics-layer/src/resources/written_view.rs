//! What the game says of a view programs write on a texture where it makes one: a description
//! with a format (none means the texture's own), a plane, a mip and, for a texture of layers,
//! the first layer with the count behind it. The view object keeps the parts and not the
//! format, so the format is taken here.
//!
//! On a plane of a depth format the game's maker itself gives the view a format of numbers:
//! the first plane of a depth of 16 bits, with or without stencil, becomes numbers of 16 bits;
//! the first plane of a depth of floats becomes floats; the stencil plane of either format
//! with stencil becomes numbers of 8 bits. Every other view has the format given. The formats
//! on both sides are the maker's own numbers, witnessed in its code.
//!
//! The maker also takes the record of the view and keeps its address in the view.
//!
//! Read in the code of the one build; nothing compared in the running game.
use super::places::{Fields, PlacesError, read_at};
use super::texture::Format;

/// A plane of a depth texture a view can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Plane {
    Depth,
    Stencil,
}

/// Where the description keeps what is read here, and the maker's own numbers. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenViewPlaces {
    format: usize,
    plane: usize,
    mip: usize,
    layers: usize,
    record_in_view: usize,
    first_plane: u8,
    stencil_plane: u8,
    depth_of_16_bits: [Format; 2],
    numbers_of_16_bits: Format,
    depth_of_floats: [Format; 2],
    numbers_of_floats: Format,
    /// The second of each pair above: the format with stencil.
    numbers_of_stencil: Format,
}

impl WrittenViewPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        let format = |field| fields.number(field).map(Format);
        Ok(Self {
            format: fields.place("written_view_description_format")?,
            plane: fields.place("written_view_description_plane")?,
            mip: fields.place("written_view_description_mip")?,
            layers: fields.place("written_view_description_layers")?,
            record_in_view: fields.place("written_view_record")?,
            first_plane: fields.number("written_view_first_plane")?,
            stencil_plane: fields.number("written_view_stencil_plane")?,
            depth_of_16_bits: [
                format("written_view_depth_of_16_bits")?,
                format("written_view_depth_of_16_bits_with_stencil")?,
            ],
            numbers_of_16_bits: format("written_view_numbers_of_16_bits")?,
            depth_of_floats: [
                format("written_view_depth_of_floats")?,
                format("written_view_depth_of_floats_with_stencil")?,
            ],
            numbers_of_floats: format("written_view_numbers_of_floats")?,
            numbers_of_stencil: format("written_view_numbers_of_stencil")?,
        })
    }

    /// The format the maker gives a view of `format` on the plane numbered `plane`: numbers
    /// of a plane of a depth format, or nothing where the view has the format as it is.
    pub fn numbers_of_a_depth_plane(&self, format: Format, plane: u8) -> Option<(Plane, Format)> {
        let with_stencil = [self.depth_of_16_bits[1], self.depth_of_floats[1]];
        if plane == self.first_plane && self.depth_of_16_bits.contains(&format) {
            Some((Plane::Depth, self.numbers_of_16_bits))
        } else if plane == self.first_plane && self.depth_of_floats.contains(&format) {
            Some((Plane::Depth, self.numbers_of_floats))
        } else if plane == self.stencil_plane && with_stencil.contains(&format) {
            Some((Plane::Stencil, self.numbers_of_stencil))
        } else {
            None
        }
    }
}

/// A description the maker was called with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenViewDescription {
    /// Nothing: the texture's own.
    pub format: Option<Format>,
    pub plane: u8,
    pub mip: u32,
    /// Meant only for a texture of layers.
    pub first_layer: u32,
    pub layer_count: u32,
}

/// # Safety
/// `description` must be the description the game's maker of a written view was called with,
/// during that call.
pub unsafe fn read_description(places: &WrittenViewPlaces, description: usize) -> WrittenViewDescription {
    // SAFETY (all reads): places the maker itself reads in the caller's live description.
    let format: u8 = unsafe { read_at(description, places.format) };
    let [first_layer, layer_count]: [u32; 2] = unsafe { read_at(description, places.layers) };
    WrittenViewDescription {
        format: (format != 0).then_some(Format(format)),
        plane: unsafe { read_at(description, places.plane) },
        mip: unsafe { read_at(description, places.mip) },
        first_layer,
        layer_count,
    }
}

/// The address of the record the maker wrote for `view`: what the heap of views knows the
/// view's slot by.
///
/// # Safety
/// `view` must be the view the game's maker of a written view was called with, after that
/// call has returned having made it.
pub unsafe fn record_of_the_view(places: &WrittenViewPlaces, view: usize) -> u64 {
    // SAFETY: the word the maker stored into the caller's live view.
    unsafe { read_at(view, places.record_in_view) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::places::synthetic::Object;
    use super::*;

    /// Places and numbers of the tests' own choosing.
    pub(crate) fn fields(field: &'static str) -> Option<i64> {
        Some(match field {
            "written_view_description_format" => 3,
            "written_view_description_plane" => 5,
            "written_view_description_mip" => 8,
            "written_view_description_layers" => 12,
            "written_view_record" => 0x18,
            "written_view_first_plane" => 1,
            "written_view_stencil_plane" => 2,
            "written_view_depth_of_16_bits" => 70,
            "written_view_depth_of_16_bits_with_stencil" => 71,
            "written_view_numbers_of_16_bits" => 72,
            "written_view_depth_of_floats" => 80,
            "written_view_depth_of_floats_with_stencil" => 81,
            "written_view_numbers_of_floats" => 82,
            "written_view_numbers_of_stencil" => 90,
            _ => return None,
        })
    }

    #[test]
    fn a_plane_of_a_depth_format_becomes_numbers_and_nothing_else_does() {
        let places = WrittenViewPlaces::from_fields(fields).unwrap();
        let numbers = |format, plane| places.numbers_of_a_depth_plane(Format(format), plane);
        assert_eq!(numbers(70, 1), Some((Plane::Depth, Format(72))));
        assert_eq!(numbers(71, 1), Some((Plane::Depth, Format(72))));
        assert_eq!(numbers(80, 1), Some((Plane::Depth, Format(82))));
        assert_eq!(numbers(81, 1), Some((Plane::Depth, Format(82))));
        assert_eq!(numbers(71, 2), Some((Plane::Stencil, Format(90))));
        assert_eq!(numbers(81, 2), Some((Plane::Stencil, Format(90))));
        assert_eq!(numbers(70, 2), None);
        assert_eq!(numbers(80, 2), None);
        assert_eq!(numbers(72, 1), None);
        assert_eq!(numbers(70, 0), None);
    }

    #[test]
    fn a_description_is_read_at_the_places_of_discovery() {
        let places = WrittenViewPlaces::from_fields(fields).unwrap();
        let description = Object::new(32).put(3, 71u8).put(5, 2u8).put(8, 4u32).put(12, 6u32).put(16, 3u32);
        // SAFETY: an object of the test, long enough for every place.
        let read = unsafe { read_description(&places, description.address()) };
        let expected = WrittenViewDescription {
            format: Some(Format(71)),
            plane: 2,
            mip: 4,
            first_layer: 6,
            layer_count: 3,
        };
        assert_eq!(read, expected);
        let own = Object::new(32);
        // SAFETY: as above.
        assert_eq!(unsafe { read_description(&places, own.address()) }.format, None);
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let without = |field: &'static str| (field != "written_view_numbers_of_stencil").then(|| fields(field)).flatten();
        assert_eq!(
            WrittenViewPlaces::from_fields(without),
            Err(PlacesError::FieldNotKnown {
                field: "written_view_numbers_of_stencil"
            })
        );
    }
}
