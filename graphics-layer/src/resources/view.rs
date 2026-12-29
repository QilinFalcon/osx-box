//! A view of sga, read from its object: the resource it is on and the parts of it the view
//! names. sga has two layouts of view, one for views a pass draws into and one for views a
//! program reads or writes; each has its own places.
//!
//! Read in the code of the one build, nothing compared in the running game:
//!
//! - **A view a program writes has the layout of a view it reads.** The functions that make a
//!   written view of a buffer and of a texture store the resource, the kind byte and the three
//!   words of parts where the functions that make a read view store them, and get the words
//!   from the same helper. The state methods agree: they take a view in two forms only, the
//!   target form and this one. So `ViewPlaces::of_read_views` serves both.
//! - **A target view also keeps a mip and a format**:
//!   - the mip, in four bits of a byte beside the parts, not read here. It says again what
//!     the first word of the parts says. The one reader found sizes a viewport from the
//!     texture by it, in the game's code above sga.
//!   - a format byte, read by `read_target_view_format`. The makers of a view of a whole
//!     texture store the texture's own format; the makers that take a description store the
//!     format asked for, zero for "the texture's". The readers are the two context functions
//!     that take new colour targets and a new depth target: each copies the byte into the
//!     context beside the view, and they are where discovery witnesses its place.

use super::places::{Fields, PlacesError, read_at};
use super::texture::Format;
use crate::pass::bound::{BoundTarget, PartRange, ResourceObject, ViewObject, ViewOfTheHost};

/// Where one layout of view keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewPlaces {
    resource: usize,
    parts: usize,
    /// Of a target view only.
    of_the_host: Option<usize>,
}

impl ViewPlaces {
    /// For the views a context holds as colour and depth targets.
    pub fn of_target_views(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            resource: fields.place("target_view_resource")?,
            parts: fields.place("target_view_parts")?,
            of_the_host: Some(fields.place("target_view_of_the_host")?),
        })
    }

    /// For the views a program reads or writes: those the game hands to the state functions
    /// that take "a view to read", and those bound for writing.
    pub fn of_read_views(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            resource: fields.place("read_view_resource")?,
            parts: fields.place("read_view_parts")?,
            of_the_host: None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewFacts {
    pub resource: ResourceObject,
    pub parts: PartRange,
}

/// What `view` says of itself; nothing while it is on no resource.
///
/// # Safety
/// `view` must be a live view of sga of the layout `places` describes.
pub unsafe fn read_view(places: &ViewPlaces, view: ViewObject) -> Option<ViewFacts> {
    // SAFETY: fields of the caller's live view.
    let (resource, parts) = unsafe { (read_at::<usize>(view.0, places.resource), read_at::<[u16; 3]>(view.0, places.parts)) };
    (resource != 0).then_some(ViewFacts {
        resource: ResourceObject(resource),
        parts: PartRange(parts),
    })
}

/// `view` as a target of draws; nothing while it is on no resource.
///
/// # Safety
/// `view` must be a live target view of sga, and `places` those of target views.
pub unsafe fn read_target(places: &ViewPlaces, view: ViewObject) -> Option<BoundTarget> {
    // SAFETY: the caller's.
    let facts = unsafe { read_view(places, view) }?;
    // SAFETY: a field of the caller's live target view.
    let of_the_host = unsafe { read_at::<u64>(view.0, places.of_the_host?) };
    Some(BoundTarget {
        view,
        of_the_host: ViewOfTheHost(of_the_host),
        resource: facts.resource,
        parts: facts.parts,
    })
}

/// Where a target view keeps the format it was made with. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetViewFormatPlace(usize);

impl TargetViewFormatPlace {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        Ok(Self(Fields(value_of).place("target_view_format")?))
    }
}

/// WRITTEN DOWN, NOT DERIVED: what a view made without a format of its own keeps in the
/// place of one. The makers store it as "no format" of the description they are handed.
const NO_FORMAT_OF_ITS_OWN: u8 = 0;

/// The format `view` shows its texture in: the one it was made with, or
/// `format_of_its_texture` where it was made with none.
///
/// # Safety
/// `view` must be a live target view of sga whose layout `place` describes.
pub unsafe fn read_target_view_format(place: &TargetViewFormatPlace, view: ViewObject, format_of_its_texture: Format) -> Format {
    // SAFETY: one byte of the caller's live target view.
    let format = unsafe { read_at::<u8>(view.0, place.0) };
    if format == NO_FORMAT_OF_ITS_OWN {
        format_of_its_texture
    } else {
        Format(format)
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::*;

    const TARGET_VIEW_FIELDS: &[(&str, i64)] = &[
        ("target_view_resource", 4),
        ("target_view_parts", 14),
        ("target_view_of_the_host", 24),
    ];
    const READ_VIEW_FIELDS: &[(&str, i64)] = &[("read_view_resource", 4), ("read_view_parts", 20)];
    const PARTS: [u16; 3] = [0x22, 0x21, 0x3004];

    /// A target view as `TARGET_VIEW_FIELDS` lays one out.
    fn target_view(resource: usize, parts: [u16; 3]) -> Object {
        Object::new(32).put(4, resource).put(14, parts).put(24, 0x7700u64)
    }

    #[test]
    fn a_target_view_gives_its_resource_and_parts() {
        let view = target_view(0x5000, PARTS);
        let places = ViewPlaces::of_target_views(value_of(TARGET_VIEW_FIELDS)).unwrap();
        let object = ViewObject(view.address());
        // SAFETY: the object lives here and is as long as the places need.
        let target = unsafe { read_target(&places, object) };
        let expected = BoundTarget {
            view: object,
            of_the_host: ViewOfTheHost(0x7700),
            resource: ResourceObject(0x5000),
            parts: PartRange(PARTS),
        };
        assert_eq!(target, Some(expected));
    }

    #[test]
    fn a_read_view_keeps_its_parts_at_its_own_place() {
        let view = Object::new(32).put(4, 0x6000usize).put(20, PARTS);
        let places = ViewPlaces::of_read_views(value_of(READ_VIEW_FIELDS)).unwrap();
        // SAFETY: as above.
        let facts = unsafe { read_view(&places, ViewObject(view.address())) }.unwrap();
        assert_eq!((facts.resource, facts.parts), (ResourceObject(0x6000), PartRange(PARTS)));
    }

    #[test]
    fn a_view_on_no_resource_gives_nothing() {
        let view = target_view(0, PARTS);
        let places = ViewPlaces::of_target_views(value_of(TARGET_VIEW_FIELDS)).unwrap();
        // SAFETY: as above.
        assert_eq!(unsafe { read_target(&places, ViewObject(view.address())) }, None);
    }

    #[test]
    fn a_target_view_shows_its_own_format_or_its_textures() {
        const FORMAT: usize = 13;
        let place = TargetViewFormatPlace::from_fields(value_of(&[("target_view_format", FORMAT as i64)])).unwrap();
        let with_its_own = target_view(0x5000, PARTS).put(FORMAT, 29u8);
        let without = target_view(0x5000, PARTS);
        // SAFETY: the objects live here and are longer than the place.
        let formats = unsafe {
            (
                read_target_view_format(&place, ViewObject(with_its_own.address()), Format(27)),
                read_target_view_format(&place, ViewObject(without.address()), Format(27)),
            )
        };
        assert_eq!(formats, (Format(29), Format(27)));
        let field = "target_view_format";
        assert_eq!(
            TargetViewFormatPlace::from_fields(|_| None),
            Err(PlacesError::FieldNotKnown { field })
        );
    }

    #[test]
    fn each_layout_names_the_fields_it_needs() {
        let field = "read_view_resource";
        assert_eq!(ViewPlaces::of_read_views(|_| None), Err(PlacesError::FieldNotKnown { field }));
        let field = "target_view_resource";
        assert_eq!(ViewPlaces::of_target_views(|_| None), Err(PlacesError::FieldNotKnown { field }));
    }
}
