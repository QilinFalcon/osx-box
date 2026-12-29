//! The game's present, as its queue object hears it (`queue_object.rs`, method +0x100): the
//! planes the game hands the console.
//!
//! The console's display lays the planes over each other, and so does the layer in its window.
//! The game has two: the scene, and its interface alone on a clear ground, sRGB and multiplied by
//! its alpha. It names the scene first, but for a scene of the wide range, which it names last.
//!
//! The frame is one commit of the layer's queue, behind every list committed before it; the
//! native side takes the drawable, draws and presents (`metal4/native/metal4_present.h`).
use super::metal_queue::Frame;
use crate::pass::bound::ResourceObject;
use crate::report::StageReport;
use graphics_layer_metal::list::RecordedList;
use graphics_layer_metal::present::{PipelinesBeingMade, PresentResultWords, SaidOfAFrame, present_list};
use graphics_layer_metal::render_pass::TextureHandle;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A plane as the console's present takes it: 72 bytes, of which the layer reads how many
/// resources it has, where they stand and the colour space. The first resource is the plane's
/// picture.
const PLANE_BYTE_COUNT: usize = 72;
const RESOURCE_COUNT_AT: usize = 8;
const RESOURCES_AT: usize = 16;
const COLOUR_SPACE_AT: usize = 40;
/// `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`; every other is shown as sRGB.
const BT2100_PQ: u32 = 12;
/// The game's packet has room for two.
const MOST_PLANES: u32 = 2;

/// A texture of the layer's that holds what a resource of the game's shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub texture: TextureHandle,
    pub size: [u32; 2],
}

/// The layer's textures by the game's resources.
pub trait Pictures: Sync {
    /// Nothing where the layer has no whole texture for the resource.
    fn picture_of(&self, resource: ResourceObject) -> Option<Picture>;
}

/// What the layer takes from a plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plane {
    resource: ResourceObject,
    is_pq: bool,
}

/// Each plane with a resource.
///
/// # Safety
/// `planes` is what the game gave its queue's present: null, or `plane_count` planes that can
/// be read during the call.
unsafe fn planes_with_a_resource(plane_count: u32, planes: *const c_void) -> Vec<Plane> {
    if planes.is_null() {
        return Vec::new();
    }
    let read = |plane: usize| {
        // SAFETY: as the caller says; the fields are read where they stand, aligned or not.
        unsafe {
            let plane = planes.cast::<u8>().add(plane * PLANE_BYTE_COUNT);
            let count = plane.add(RESOURCE_COUNT_AT).cast::<u32>().read_unaligned();
            let resources = plane.add(RESOURCES_AT).cast::<*const usize>().read_unaligned();
            let is_pq = plane.add(COLOUR_SPACE_AT).cast::<u32>().read_unaligned() == BT2100_PQ;
            let resource = (count != 0 && !resources.is_null()).then(|| resources.read_unaligned()).filter(|resource| *resource != 0)?;
            Some(Plane { resource: ResourceObject(resource), is_pq })
        }
    };
    (0..plane_count.min(MOST_PLANES) as usize).filter_map(read).collect()
}

/// The scene, and the interface where the game gave it a plane.
fn scene_and_interface(planes: &[Plane]) -> Option<(Plane, Option<Plane>)> {
    match *planes {
        [interface, scene] if scene.is_pq => Some((scene, Some(interface))),
        [scene, interface] => Some((scene, Some(interface))),
        [scene] => Some((scene, None)),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct Counts {
    asked: AtomicU64,
    no_picture_of_the_scene: AtomicU64,
    no_picture_of_the_interface: AtomicU64,
}

pub struct Presenting {
    pictures: &'static dyn Pictures,
    results: &'static PresentResultWords,
    pipelines: fn() -> PipelinesBeingMade,
    list: Arc<RecordedList>,
    counts: Counts,
}

impl Presenting {
    pub fn new(pictures: &'static dyn Pictures, results: &'static PresentResultWords, pipelines: fn() -> PipelinesBeingMade) -> Self {
        Self {
            pictures,
            results,
            pipelines,
            list: Arc::new(present_list()),
            counts: Counts::default(),
        }
    }

    /// The game's present: the frame it asks for, or nothing without a picture.
    ///
    /// # Safety
    /// `planes` is what the game gave its queue's present: null, or `plane_count` planes that
    /// can be read during the call.
    pub unsafe fn frame(&self, plane_count: u32, planes: *const c_void) -> Option<Frame> {
        super::frame_seconds::a_frame_is_shown();
        self.counts.asked.fetch_add(1, Ordering::Relaxed);
        // SAFETY: as the caller says.
        let planes = unsafe { planes_with_a_resource(plane_count, planes) };
        let texture_of = |plane: Plane| self.pictures.picture_of(plane.resource).map(|picture| picture.texture);
        let shown = scene_and_interface(&planes).and_then(|(scene, interface)| Some((scene.is_pq, texture_of(scene)?, interface)));
        let Some((picture_is_pq, picture, interface_plane)) = shown else {
            self.counts.no_picture_of_the_scene.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let interface = interface_plane.and_then(texture_of);
        if interface.is_none() {
            self.counts.no_picture_of_the_interface.fetch_add(1, Ordering::Relaxed);
        }
        Some(Frame {
            picture,
            interface,
            picture_is_pq,
            list: self.list.clone(),
            results: self.results,
            said: self.said_of_the_last_frame(),
        })
    }

    fn said_of_the_last_frame(&self) -> SaidOfAFrame {
        let sums = crate::frame_book::last_frame();
        SaidOfAFrame {
            draws: sums.counts.draws,
            triangles: sums.counts.triangles,
            render_passes: sums.render_passes,
            compute_passes: sums.compute_pieces,
            pipelines: (self.pipelines)(),
        }
    }

    pub fn report(&self) -> StageReport {
        let counted = self.results.read();
        let not_shown = counted.not_shown;
        let between = counted.frames_between;
        let count = |count: &AtomicU64| count.load(Ordering::Relaxed);
        let rows = vec![
            ("frames the game presented", count(&self.counts.asked)),
            ("shown: committed and presented", counted.shown),
            (
                "not shown: the layer has no picture of the scene",
                count(&self.counts.no_picture_of_the_scene),
            ),
            ("not shown: the present list refused", not_shown.list_refused),
            ("not shown: no drawable came", not_shown.no_drawable),
            ("not shown: no pipeline for the drawable's format", not_shown.no_pipeline),
            ("not shown: the queue gave no command buffer", not_shown.no_command_buffer),
            (
                "shown without a picture of the game's interface",
                count(&self.counts.no_picture_of_the_interface),
            ),
            ("frames in between: shown", between.shown),
            ("frames in between: made, not shown", between.not_shown),
            ("frames in between: a history begun", between.history_begun),
            ("frames in between: interpolators made", between.interpolators_made),
            ("frames in between: none, no upscale kept depth and motion", between.nothing_kept),
            (
                "frames in between: none, no interpolator for these textures",
                between.no_interpolator,
            ),
            (
                "frames in between: none, a texture lacks a usage or differs in size",
                between.usage_of_a_texture,
            ),
            ("frames in between: none, a texture of ours was not made", between.no_texture),
        ];
        StageReport {
            name: "present".to_string(),
            counts: rows,
            first_difference: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePictures;

    impl Pictures for FakePictures {
        fn picture_of(&self, resource: ResourceObject) -> Option<Picture> {
            let size = match resource.0 {
                0x1000 => [1920, 1080],
                0x2000 | 0x3000 => [3840, 2160],
                _ => return None,
            };
            Some(Picture {
                texture: TextureHandle(resource.0 as u64),
                size,
            })
        }
    }

    /// Planes as the game gives them, each with the resources named.
    fn planes_of(resources: &[&[usize]]) -> Vec<u8> {
        let mut planes = vec![0xEE_u8; resources.len() * PLANE_BYTE_COUNT];
        for (plane, resources) in resources.iter().enumerate() {
            let at = plane * PLANE_BYTE_COUNT;
            planes[at + RESOURCE_COUNT_AT..][..4].copy_from_slice(&(resources.len() as u32).to_le_bytes());
            planes[at + RESOURCES_AT..][..8].copy_from_slice(&(resources.as_ptr() as usize).to_le_bytes());
        }
        planes
    }

    fn presenting() -> Presenting {
        static RESULTS: PresentResultWords = PresentResultWords::new();
        Presenting::new(&FakePictures, &RESULTS, PipelinesBeingMade::default)
    }

    fn shown(presenting: &Presenting, resources: &[&[usize]]) -> Option<u64> {
        let planes = planes_of(resources);
        // SAFETY: the planes are as many as said and name resources that live through the call.
        unsafe { presenting.frame(resources.len() as u32, planes.as_ptr().cast()) }.map(|frame| frame.picture.0)
    }

    #[test]
    fn the_scene_is_the_first_plane_or_the_one_of_the_wide_range_and_the_other_is_the_interface() {
        let presenting = presenting();
        const SRGB: u32 = 0;
        for (colour_spaces, scene, interface) in [([SRGB, SRGB], 0x1000, 0x2000), ([SRGB, BT2100_PQ], 0x2000, 0x1000)] {
            let resources: &[&[usize]] = &[&[0x1000], &[0x2000]];
            let mut planes = planes_of(resources);
            for (plane, colour_space) in colour_spaces.iter().enumerate() {
                planes[plane * PLANE_BYTE_COUNT + COLOUR_SPACE_AT..][..4].copy_from_slice(&colour_space.to_le_bytes());
            }
            // SAFETY: two planes, whose resources live through the call.
            let frame = unsafe { presenting.frame(2, planes.as_ptr().cast()) }.expect("a frame");
            assert_eq!((frame.picture, frame.interface), (TextureHandle(scene), Some(TextureHandle(interface))));
            assert_eq!(frame.picture_is_pq, colour_spaces.contains(&BT2100_PQ));
        }
    }

    #[test]
    fn a_scene_without_a_picture_of_the_interface_is_shown_and_counted() {
        let presenting = presenting();
        assert_eq!(shown(&presenting, &[&[0x1000, 0x7000]]), Some(0x1000));
        assert_eq!(shown(&presenting, &[&[0x1000], &[0x9000]]), Some(0x1000));
        assert_eq!(presenting.counts.no_picture_of_the_interface.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_present_without_a_picture_of_the_layers_shows_nothing_and_is_counted() {
        let presenting = presenting();
        assert_eq!(shown(&presenting, &[&[0x9000]]), None);
        assert_eq!(shown(&presenting, &[&[]]), None);
        // SAFETY: no planes are read.
        assert!(unsafe { presenting.frame(0, std::ptr::null()) }.is_none());
        let counts = &presenting.counts;
        let counted = (
            counts.asked.load(Ordering::Relaxed),
            counts.no_picture_of_the_scene.load(Ordering::Relaxed),
        );
        assert_eq!(counted, (3, 3));
    }
}
