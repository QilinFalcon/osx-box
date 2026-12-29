//! The render targets a graphics context has bound, read from the context where the game keeps
//! them, at places discovery found.
//!
//! Read in the game's code (the two functions that set targets, the flush of a draw, the
//! clear): the context holds a row of colour views with a count, one depth view, and beside
//! the depth view a byte that says shaders of the pass read the depth target too. The function
//! that sets the colours leaves empty slots at the end out of the count; a slot before the last
//! one in use may be empty. A view names its resource, the parts of it, and in a byte of flags
//! which planes of a depth target are only read.
//!
//! Nothing here is what the game sent to its list: the flush of a draw brings these targets to
//! the list later, and only when the context noted them as new (`super::pass_boundary`).
use crate::pass::bound::{
    BoundDepthTarget, BoundTarget, BoundTargets, PartRange, ReadOnlyPlanes, ResourceObject, ViewObject, ViewOfTheHost,
};
use crate::sga::ResourceState;

const POINTER_BYTE_COUNT: usize = std::mem::size_of::<usize>();
/// A view names its parts in three words of this size, one after the other.
const PART_WORD_BYTE_COUNT: usize = std::mem::size_of::<u16>();
const PART_WORD_COUNT: usize = 3;

/// Where a context keeps its targets and where a view keeps what a target needs. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetPlaces {
    colour_views_in_context: usize,
    colour_view_count_in_context: usize,
    /// How many colour views a context has room for.
    colour_slot_count: usize,
    depth_view_in_context: usize,
    depth_read_by_shaders_in_context: usize,
    of_the_host_in_view: usize,
    resource_in_view: usize,
    parts_in_view: usize,
    flags_in_view: usize,
    depth_read_only_flag: u8,
    stencil_read_only_flag: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown {
        field: &'static str,
    },
    FieldOutOfRange {
        field: &'static str,
        value: i64,
    },
    /// The game reads a view's parts as four bytes and then two; the two do not follow the four.
    PartsNotInOneRow,
    /// The flags the game tests for "some plane is only read" are not the two it tests one by one.
    ReadOnlyFlagsNotAsRead,
    /// The row of colour views, as long as the game's own limit, would reach into the depth view.
    ColourViewsReachTheDepthView,
}

impl TargetPlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure.
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let known = |field| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let place = |field| -> Result<usize, PlacesError> {
            let value = known(field)?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        let flag = |field| -> Result<u8, PlacesError> {
            let value = known(field)?;
            u8::try_from(value)
                .ok()
                .filter(|flag| flag.is_power_of_two())
                .ok_or(PlacesError::FieldOutOfRange { field, value })
        };
        let places = Self {
            colour_views_in_context: place("colour_views")?,
            colour_view_count_in_context: place("target_colour_view_count")?,
            colour_slot_count: place("target_colour_slot_count")?,
            depth_view_in_context: place("depth_view")?,
            depth_read_by_shaders_in_context: place("depth_read_by_shaders")?,
            of_the_host_in_view: place("target_view_of_the_host")?,
            resource_in_view: place("target_view_resource")?,
            parts_in_view: place("target_view_parts")?,
            flags_in_view: place("target_view_flags")?,
            depth_read_only_flag: flag("target_view_depth_read_only_bit")?,
            stencil_read_only_flag: flag("target_view_stencil_read_only_bit")?,
        };
        if place("target_view_parts_last_word")? != places.parts_in_view + (PART_WORD_COUNT - 1) * PART_WORD_BYTE_COUNT {
            return Err(PlacesError::PartsNotInOneRow);
        }
        if known("target_view_read_only_bits")? != i64::from(places.depth_read_only_flag | places.stencil_read_only_flag) {
            return Err(PlacesError::ReadOnlyFlagsNotAsRead);
        }
        let colour_views_end = places.colour_views_in_context + places.colour_slot_count * POINTER_BYTE_COUNT;
        let depth_view = places.depth_view_in_context..places.depth_view_in_context + POINTER_BYTE_COUNT;
        if places.colour_views_in_context < depth_view.end && depth_view.start < colour_views_end {
            return Err(PlacesError::ColourViewsReachTheDepthView);
        }
        Ok(places)
    }
}

/// Why the targets of a context were not read. The layer then has no pass of its own there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRead {
    /// The context counts more colour views than it has room for.
    MoreColoursThanSlots { count: u32 },
    /// A bound view names no resource. The game's flush passes such a view on to its list
    /// without a state; the layer has nothing to draw into.
    ViewWithoutResource { view: ViewObject },
    /// The byte beside the depth view is neither 0 nor 1. The game's flush tests it in two
    /// ways that agree only for these two values.
    DepthReadByShadersNotAsRead { byte: u8 },
}

/// # Safety
/// `address` must be readable for the size of `Value`, which must be valid for any bytes.
unsafe fn read<Value: Copy>(address: usize) -> Value {
    // SAFETY: passed on from the caller; the game aligns nothing for us.
    unsafe { (address as *const Value).read_unaligned() }
}

/// # Safety
/// `view` must be a live view of the game whose layout `places` describes.
unsafe fn target_of_view(places: &TargetPlaces, view: usize) -> Result<BoundTarget, NotRead> {
    let view_object = ViewObject(view);
    // SAFETY: three fields of the caller's live view.
    let (of_the_host, resource, parts) = unsafe {
        (
            read::<u64>(view + places.of_the_host_in_view),
            read::<usize>(view + places.resource_in_view),
            read::<[u16; PART_WORD_COUNT]>(view + places.parts_in_view),
        )
    };
    if resource == 0 {
        return Err(NotRead::ViewWithoutResource { view: view_object });
    }
    Ok(BoundTarget {
        view: view_object,
        of_the_host: ViewOfTheHost(of_the_host),
        resource: ResourceObject(resource),
        parts: PartRange(parts),
    })
}

/// # Safety
/// As `bound_targets`.
unsafe fn bound_colours(places: &TargetPlaces, context: usize) -> Result<Vec<Option<BoundTarget>>, NotRead> {
    // SAFETY: a field of the caller's live context.
    let count: u32 = unsafe { read(context + places.colour_view_count_in_context) };
    let slot_count = usize::try_from(count)
        .ok()
        .filter(|slot_count| *slot_count <= places.colour_slot_count)
        .ok_or(NotRead::MoreColoursThanSlots { count })?;
    (0..slot_count)
        .map(|slot| {
            // SAFETY: a slot of the context's row of colour views, inside the row; a view the
            // context holds is alive while it is bound.
            unsafe {
                match read::<usize>(context + places.colour_views_in_context + slot * POINTER_BYTE_COUNT) {
                    0 => Ok(None),
                    view => target_of_view(places, view).map(Some),
                }
            }
        })
        .collect()
}

/// # Safety
/// As `bound_targets`.
unsafe fn bound_depth(places: &TargetPlaces, context: usize) -> Result<Option<BoundDepthTarget>, NotRead> {
    // SAFETY: a field of the caller's live context.
    let view: usize = unsafe { read(context + places.depth_view_in_context) };
    if view == 0 {
        return Ok(None);
    }
    // SAFETY: a field of the context, and of a view that is alive while it is bound.
    let (byte, flags) = unsafe {
        (
            read::<u8>(context + places.depth_read_by_shaders_in_context),
            read::<u8>(view + places.flags_in_view),
        )
    };
    let read_by_shaders = match byte {
        0 => false,
        1 => true,
        _ => return Err(NotRead::DepthReadByShadersNotAsRead { byte }),
    };
    Ok(Some(BoundDepthTarget {
        // SAFETY: the same live view.
        target: unsafe { target_of_view(places, view) }?,
        read_only: ReadOnlyPlanes {
            depth: flags & places.depth_read_only_flag != 0,
            stencil: flags & places.stencil_read_only_flag != 0,
        },
        read_by_shaders,
    }))
}

/// The targets `context` has bound now.
///
/// # Safety
/// `context` must be a live graphics context of the game whose layout `places` describes, read
/// on the thread that records into it (no other thread binds its targets).
pub unsafe fn bound_targets(places: &TargetPlaces, context: usize) -> Result<BoundTargets, NotRead> {
    // SAFETY: passed on from the caller.
    unsafe {
        Ok(BoundTargets {
            colours: bound_colours(places, context)?,
            depth: bound_depth(places, context)?,
        })
    }
}

// WRITTEN DOWN, NOT DERIVED. The numbers of sga's states for targets: the meaning of sga's
// enum, not a place in the image, learned from the one build that was mapped (what each lets
// work do is in `crate::translation::state_uses`).
/// The state the game's flush of a draw asks for every colour target.
pub const STATE_ASKED_OF_A_COLOUR_TARGET: ResourceState = ResourceState(0x0e);
const DEPTH_AND_STENCIL_WRITTEN: ResourceState = ResourceState(0x0f);
const DEPTH_AND_STENCIL_TESTED: ResourceState = ResourceState(0x10);
const DEPTH_TESTED_STENCIL_WRITTEN: ResourceState = ResourceState(0x11);
const DEPTH_WRITTEN_STENCIL_TESTED: ResourceState = ResourceState(0x12);
const TESTED_AND_READ_BY_SHADERS: ResourceState = ResourceState(0x13);
const DEPTH_READ_BY_SHADERS_STENCIL_WRITTEN: ResourceState = ResourceState(0x14);

/// The state the game's flush of a draw asks for the depth target. Read in its code: when
/// shaders read the target, only the view's word on the stencil plane counts.
pub fn state_asked_of_depth_target(depth: &BoundDepthTarget) -> ResourceState {
    match (depth.read_by_shaders, depth.read_only.depth, depth.read_only.stencil) {
        (true, _, true) => TESTED_AND_READ_BY_SHADERS,
        (true, _, false) => DEPTH_READ_BY_SHADERS_STENCIL_WRITTEN,
        (false, true, true) => DEPTH_AND_STENCIL_TESTED,
        (false, true, false) => DEPTH_TESTED_STENCIL_WRITTEN,
        (false, false, true) => DEPTH_WRITTEN_STENCIL_TESTED,
        (false, false, false) => DEPTH_AND_STENCIL_WRITTEN,
    }
}

#[cfg(test)]
pub(super) mod synthetic {
    //! A context and views laid out by the test, at places the test chooses.
    use super::*;

    pub const COLOUR_VIEWS: usize = 0x20;
    pub const SLOT_COUNT: usize = 4;
    pub const DEPTH_VIEW: usize = COLOUR_VIEWS + SLOT_COUNT * POINTER_BYTE_COUNT;
    pub const DEPTH_READ_BY_SHADERS: usize = DEPTH_VIEW + POINTER_BYTE_COUNT;
    pub const COLOUR_VIEW_COUNT: usize = DEPTH_READ_BY_SHADERS + 4;
    pub const CONTEXT_BYTE_COUNT: usize = COLOUR_VIEW_COUNT + 4;
    const VIEW_OF_THE_HOST: usize = 0;
    const VIEW_RESOURCE: usize = 8;
    const VIEW_FLAGS: usize = 0x12;
    const VIEW_PARTS: usize = 0x18;
    const VIEW_BYTE_COUNT: usize = 0x20;
    pub const DEPTH_READ_ONLY_FLAG: u8 = 0x20;
    pub const STENCIL_READ_ONLY_FLAG: u8 = 0x40;
    /// Other flags of a view, which say nothing about read-only planes.
    pub const OTHER_FLAGS: u8 = 0x9f;

    pub const FIELDS: [(&str, i64); 13] = [
        ("target_view_of_the_host", VIEW_OF_THE_HOST as i64),
        ("colour_views", COLOUR_VIEWS as i64),
        ("target_colour_view_count", COLOUR_VIEW_COUNT as i64),
        ("target_colour_slot_count", SLOT_COUNT as i64),
        ("depth_view", DEPTH_VIEW as i64),
        ("depth_read_by_shaders", DEPTH_READ_BY_SHADERS as i64),
        ("target_view_resource", VIEW_RESOURCE as i64),
        ("target_view_parts", VIEW_PARTS as i64),
        ("target_view_parts_last_word", VIEW_PARTS as i64 + 4),
        ("target_view_flags", VIEW_FLAGS as i64),
        ("target_view_depth_read_only_bit", DEPTH_READ_ONLY_FLAG as i64),
        ("target_view_stencil_read_only_bit", STENCIL_READ_ONLY_FLAG as i64),
        ("target_view_read_only_bits", (DEPTH_READ_ONLY_FLAG | STENCIL_READ_ONLY_FLAG) as i64),
    ];

    pub fn places_from(fields: &[(&'static str, i64)]) -> Result<TargetPlaces, PlacesError> {
        TargetPlaces::from_fields(|name| fields.iter().find(|(field, _)| *field == name).map(|(_, value)| *value))
    }

    pub fn places() -> TargetPlaces {
        places_from(&FIELDS).unwrap()
    }

    #[repr(C, align(8))]
    pub struct Bytes<const COUNT: usize>(pub [u8; COUNT]);

    impl<const COUNT: usize> Bytes<COUNT> {
        pub fn zeroed() -> Box<Self> {
            Box::new(Self([0; COUNT]))
        }

        pub fn address(&self) -> usize {
            self.0.as_ptr() as usize
        }

        pub fn write<Value: Copy>(&mut self, offset: usize, value: Value) {
            assert!(offset + std::mem::size_of::<Value>() <= COUNT);
            // SAFETY: inside the bytes, as just checked.
            unsafe { (self.0.as_mut_ptr().add(offset) as *mut Value).write_unaligned(value) }
        }
    }

    pub type View = Box<Bytes<VIEW_BYTE_COUNT>>;

    pub fn view(resource: usize, parts: [u16; 3], flags: u8) -> View {
        let mut view = Bytes::zeroed();
        view.write(VIEW_OF_THE_HOST, of_the_host(resource));
        view.write(VIEW_RESOURCE, resource);
        view.write(VIEW_PARTS, parts);
        view.write(VIEW_FLAGS, flags);
        view
    }

    /// The word these tests give the host's view of a view on `resource`.
    fn of_the_host(resource: usize) -> ViewOfTheHost {
        ViewOfTheHost(resource as u64 + 0x9000)
    }

    pub fn target(view: &View, resource: usize, parts: [u16; 3]) -> BoundTarget {
        BoundTarget {
            view: ViewObject(view.address()),
            of_the_host: of_the_host(resource),
            resource: ResourceObject(resource),
            parts: PartRange(parts),
        }
    }

    /// A context of the game as far as its targets go.
    pub struct Context(pub Box<Bytes<CONTEXT_BYTE_COUNT>>);

    impl Context {
        pub fn new() -> Self {
            Self(Bytes::zeroed())
        }

        pub fn address(&self) -> usize {
            self.0.address()
        }

        /// Binds as the game's function does: the count ends at the last view given.
        pub fn bind_colours(&mut self, views: &[Option<&View>]) {
            for (slot, view) in views.iter().enumerate() {
                self.0
                    .write(COLOUR_VIEWS + slot * POINTER_BYTE_COUNT, view.map_or(0, |view| view.address()));
            }
            self.0.write(COLOUR_VIEW_COUNT, views.len() as u32);
        }

        pub fn bind_depth(&mut self, view: Option<&View>, read_by_shaders: u8) {
            self.0.write(DEPTH_VIEW, view.map_or(0, |view| view.address()));
            self.0.write(DEPTH_READ_BY_SHADERS, read_by_shaders);
        }

        pub fn targets(&self) -> Result<BoundTargets, NotRead> {
            // SAFETY: the context and its views are the test's own bytes, laid out as `places` says.
            unsafe { bound_targets(&places(), self.address()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::synthetic::*;
    use super::*;

    const WHOLE: [u16; 3] = [0xffff; 3];
    const SECOND_LEVEL_OF_THIRD_LAYER: [u16; 3] = [2 << 5 | 1, 1 << 5 | 1, 0x4000];

    #[test]
    fn a_context_with_nothing_bound_has_no_targets() {
        assert_eq!(
            Context::new().targets(),
            Ok(BoundTargets {
                colours: vec![],
                depth: None
            })
        );
    }

    #[test]
    fn colours_are_read_in_slot_order_with_their_resources_and_parts() {
        let (first, second) = (view(0x1000, WHOLE, 0), view(0x2000, SECOND_LEVEL_OF_THIRD_LAYER, 0));
        let mut context = Context::new();
        context.bind_colours(&[Some(&first), Some(&second)]);
        let targets = context.targets().unwrap();
        assert_eq!(
            targets.colours,
            [
                Some(target(&first, 0x1000, WHOLE)),
                Some(target(&second, 0x2000, SECOND_LEVEL_OF_THIRD_LAYER))
            ]
        );
        assert_eq!(targets.depth, None);
    }

    #[test]
    fn a_slot_before_the_last_one_in_use_may_be_empty() {
        let (first, third) = (view(0x1000, WHOLE, 0), view(0x3000, WHOLE, 0));
        let mut context = Context::new();
        context.bind_colours(&[Some(&first), None, Some(&third)]);
        assert_eq!(
            context.targets().unwrap().colours,
            [Some(target(&first, 0x1000, WHOLE)), None, Some(target(&third, 0x3000, WHOLE))]
        );
    }

    #[test]
    fn views_left_in_slots_past_the_count_are_not_bound() {
        let (first, stale) = (view(0x1000, WHOLE, 0), view(0x2000, WHOLE, 0));
        let mut context = Context::new();
        context.bind_colours(&[Some(&first), Some(&stale)]);
        context.0.write(COLOUR_VIEW_COUNT, 1u32);
        assert_eq!(context.targets().unwrap().colours, [Some(target(&first, 0x1000, WHOLE))]);
    }

    #[test]
    fn a_pass_may_have_a_depth_target_and_no_colours() {
        let depth = view(0x5000, WHOLE, 0);
        let mut context = Context::new();
        context.bind_depth(Some(&depth), 0);
        assert_eq!(
            context.targets(),
            Ok(BoundTargets {
                colours: vec![],
                depth: Some(BoundDepthTarget {
                    target: target(&depth, 0x5000, WHOLE),
                    read_only: ReadOnlyPlanes {
                        depth: false,
                        stencil: false
                    },
                    read_by_shaders: false,
                }),
            })
        );
    }

    #[test]
    fn the_views_flags_say_which_planes_are_only_read_and_its_other_flags_say_nothing() {
        for (flags, depth, stencil) in [
            (0, false, false),
            (DEPTH_READ_ONLY_FLAG, true, false),
            (STENCIL_READ_ONLY_FLAG, false, true),
            (DEPTH_READ_ONLY_FLAG | STENCIL_READ_ONLY_FLAG, true, true),
        ] {
            let view = view(0x5000, WHOLE, flags | OTHER_FLAGS);
            let mut context = Context::new();
            context.bind_depth(Some(&view), 0);
            let read = context.targets().unwrap().depth.unwrap();
            assert_eq!(read.read_only, ReadOnlyPlanes { depth, stencil }, "flags {flags:#x}");
            assert!(!read.read_by_shaders);
        }
    }

    #[test]
    fn the_byte_beside_the_depth_view_says_that_shaders_read_it() {
        let view = view(0x5000, WHOLE, 0);
        let mut context = Context::new();
        context.bind_depth(Some(&view), 1);
        assert!(context.targets().unwrap().depth.unwrap().read_by_shaders);
        // The byte is left as it was when the depth target is taken away.
        context.bind_depth(None, 1);
        assert_eq!(context.targets().unwrap().depth, None);
    }

    #[test]
    fn what_the_game_itself_would_not_handle_one_way_is_refused() {
        let good = view(0x5000, WHOLE, 0);
        let without_resource = view(0, WHOLE, 0);
        let mut context = Context::new();
        context.bind_depth(Some(&good), 2);
        assert_eq!(context.targets(), Err(NotRead::DepthReadByShadersNotAsRead { byte: 2 }));
        context.bind_depth(Some(&without_resource), 0);
        assert_eq!(
            context.targets(),
            Err(NotRead::ViewWithoutResource {
                view: ViewObject(without_resource.address())
            })
        );
        context.bind_depth(None, 0);
        context.bind_colours(&[Some(&good), Some(&without_resource)]);
        assert_eq!(
            context.targets(),
            Err(NotRead::ViewWithoutResource {
                view: ViewObject(without_resource.address())
            })
        );
    }

    #[test]
    fn a_count_past_the_contexts_slots_is_refused_and_nothing_past_them_is_read() {
        let mut context = Context::new();
        context.0.write(COLOUR_VIEW_COUNT, SLOT_COUNT as u32 + 1);
        assert_eq!(
            context.targets(),
            Err(NotRead::MoreColoursThanSlots {
                count: SLOT_COUNT as u32 + 1
            })
        );
        context.0.write(COLOUR_VIEW_COUNT, u32::MAX);
        assert_eq!(context.targets(), Err(NotRead::MoreColoursThanSlots { count: u32::MAX }));
    }

    fn fields_with(field: &'static str, value: i64) -> Vec<(&'static str, i64)> {
        FIELDS
            .iter()
            .map(|(name, old)| (*name, if *name == field { value } else { *old }))
            .collect()
    }

    #[test]
    fn every_field_is_needed() {
        for (missing, _) in FIELDS {
            let rest: Vec<_> = FIELDS.iter().copied().filter(|(name, _)| *name != missing).collect();
            assert_eq!(places_from(&rest), Err(PlacesError::FieldNotKnown { field: missing }));
        }
    }

    #[test]
    fn places_that_do_not_fit_what_was_read_in_the_code_are_refused() {
        assert_eq!(
            places_from(&fields_with("target_view_parts_last_word", 0x18 + 6)),
            Err(PlacesError::PartsNotInOneRow)
        );
        assert_eq!(
            places_from(&fields_with("target_view_read_only_bits", 0x70)),
            Err(PlacesError::ReadOnlyFlagsNotAsRead)
        );
        assert_eq!(
            places_from(&fields_with("target_view_depth_read_only_bit", 0x60)),
            Err(PlacesError::FieldOutOfRange {
                field: "target_view_depth_read_only_bit",
                value: 0x60
            })
        );
        assert_eq!(
            places_from(&fields_with("target_colour_slot_count", SLOT_COUNT as i64 + 1)),
            Err(PlacesError::ColourViewsReachTheDepthView)
        );
        assert_eq!(
            places_from(&fields_with("colour_views", -8)),
            Err(PlacesError::FieldOutOfRange {
                field: "colour_views",
                value: -8
            })
        );
    }

    #[test]
    fn the_depth_view_may_stand_before_the_colour_views() {
        let mut fields = fields_with("depth_view", 0x10);
        fields.iter_mut().find(|(name, _)| *name == "depth_read_by_shaders").unwrap().1 = 0x18;
        assert!(places_from(&fields).is_ok());
    }

    fn depth_target(depth: bool, stencil: bool, read_by_shaders: bool) -> BoundDepthTarget {
        BoundDepthTarget {
            target: BoundTarget {
                view: ViewObject(0x10),
                of_the_host: ViewOfTheHost(0),
                resource: ResourceObject(0x20),
                parts: PartRange(WHOLE),
            },
            read_only: ReadOnlyPlanes { depth, stencil },
            read_by_shaders,
        }
    }

    #[test]
    fn the_state_of_a_depth_target_follows_the_views_planes() {
        let state = |depth, stencil| state_asked_of_depth_target(&depth_target(depth, stencil, false));
        assert_eq!(state(false, false), ResourceState(0x0f));
        assert_eq!(state(true, true), ResourceState(0x10));
        assert_eq!(state(true, false), ResourceState(0x11));
        assert_eq!(state(false, true), ResourceState(0x12));
    }

    #[test]
    fn when_shaders_read_the_depth_target_only_the_stencil_plane_of_the_view_counts() {
        let state = |depth, stencil| state_asked_of_depth_target(&depth_target(depth, stencil, true));
        assert_eq!(state(false, true), ResourceState(0x13));
        assert_eq!(state(true, true), ResourceState(0x13));
        assert_eq!(state(false, false), ResourceState(0x14));
        assert_eq!(state(true, false), ResourceState(0x14));
    }

    #[test]
    fn the_states_asked_of_targets_are_work_of_the_fragment_stage_or_of_shaders() {
        use crate::sga::Plane;
        use crate::translation::state_uses::use_in_state;
        assert!(use_in_state(STATE_ASKED_OF_A_COLOUR_TARGET, Plane::First).unwrap().writes);
        for read_by_shaders in [false, true] {
            for (depth, stencil) in [(false, false), (false, true), (true, false), (true, true)] {
                let state = state_asked_of_depth_target(&depth_target(depth, stencil, read_by_shaders));
                let written = |plane| use_in_state(state, plane).unwrap().writes;
                assert_eq!(written(Plane::First), !depth && !read_by_shaders, "{state:?}");
                assert_eq!(written(Plane::Stencil), !stencil, "{state:?}");
            }
        }
    }
}
