//! Cases of `gpu_pass` about the list that draws the picture of a frame into its drawable
//! (`native/metal4_present.h`). A texture of the host stands for the drawable.
use crate::gpu_host::{SeamsTestList, SeamsTestRun, TIMEOUT_MILLISECONDS, TestHost};
use crate::pass_host::{assert_picture, run};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, Paint, Scene, first_part_of, record_paint, strip};
use crate::picture::{BLACK, BLUE, LEFT_HALF, Picture, Pixel, RED, as_doubles};
use graphics_layer_metal::list::RecordedList;
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::present::{NotShown, PresentResultWords, PresentResults, present_list};
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, PassTargets, TextureHandle};
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SeamsTestFrameEnd {
    said_shown: bool,
    ran_in_time: bool,
    gpu_reported_an_error: bool,
}

unsafe extern "C" {
    fn graphics_layer_test_host_draw_picture(
        host: *mut c_void,
        picture: u64,
        target: u64,
        list: SeamsTestList,
        timeout_milliseconds: u32,
    ) -> SeamsTestRun;
    fn graphics_layer_test_host_show_frame(
        host: *mut c_void,
        picture: u64,
        list: SeamsTestList,
        results: *mut u64,
        timeout_milliseconds: u32,
    ) -> SeamsTestFrameEnd;
}

fn one_colour_target(texture: TextureHandle, at_start: AtStart<[f64; 4]>) -> PassTargets {
    PassTargets {
        colours: vec![Some(ColourTarget {
            part: first_part_of(texture),
            at_start,
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    }
}

fn fill(host: &TestHost, texture: TextureHandle, colour: Pixel) {
    let targets = one_colour_target(texture, AtStart::Cleared(as_doubles(colour)));
    run(host, &PassListRecorder::new(&targets).finish()).assert_ran_to_the_end();
}

/// The picture of every case: its left half red, its right half black.
fn paint_the_picture(scene: &Scene) {
    let targets = one_colour_target(scene.colour, AtStart::Cleared(as_doubles(BLACK)));
    let mut painted = scene.pass_of_strips(&targets, scene.colour_alone_pipeline, None);
    record_paint(&mut painted, RenderStage::Vertex, &Paint::plain(RED));
    painted.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &painted.finish()).assert_ran_to_the_end();
}

fn fresh_results() -> &'static PresentResultWords {
    Box::leak(Box::new(PresentResultWords::new()))
}

/// Has the list draw the picture into the second texture, which stands for the drawable.
/// Whether anything was sent to the GPU.
fn drawn(scene: &Scene, list: &RecordedList) -> bool {
    // SAFETY: a live host and a list that outlives the call.
    let run = unsafe {
        graphics_layer_test_host_draw_picture(
            scene.host.native(),
            scene.colour.0,
            scene.second_colour.0,
            SeamsTestList::crossing(list),
            TIMEOUT_MILLISECONDS,
        )
    };
    if run.sent_to_the_gpu {
        run.assert_ran_to_the_end();
    }
    run.sent_to_the_gpu
}

/// As `SeamsPlaceOfThePicture` of `native/metal4_present.h`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

unsafe extern "C" {
    safe fn graphics_layer_metal4_place_of_the_picture(picture_width: u32, picture_height: u32, drawable_width: u32, drawable_height: u32) -> Place;
}

/// The picture keeps its shape in the middle of the drawable. The first case is the game's
/// picture in a window a little wider, with the place the host's own arithmetic gives it.
pub fn the_picture_keeps_its_shape_in_the_middle_of_the_drawable() {
    let place = |picture: [u32; 2], drawable: [u32; 2]| {
        let place = graphics_layer_metal4_place_of_the_picture(picture[0], picture[1], drawable[0], drawable[1]);
        (place.x, place.y, place.width, place.height)
    };
    assert_eq!(
        place([2304, 1440], [2412, 1450]),
        (46, 0, 2320, 1450),
        "a drawable wider than the picture"
    );
    assert_eq!(
        place([2304, 1440], [2304, 1600]),
        (0, 80, 2304, 1440),
        "a drawable higher than the picture"
    );
    assert_eq!(place([2304, 1440], [1152, 720]), (0, 0, 1152, 720), "the picture's shape, smaller");
    assert_eq!(
        place([1920, 1080], [1001, 1001]),
        (0, 219, 1001, 563),
        "a part of a pixel is left out"
    );
    assert_eq!(place([4000, 1], [16, 16]), (0, 7, 16, 1), "one pixel at least");
}

/// A picture of the drawable's shape covers the drawable, drawn by the layer's own program;
/// a list that is no present list is refused and nothing reaches the GPU.
pub fn a_present_list_draws_the_picture_into_the_drawable(scene: &Scene) {
    paint_the_picture(scene);

    fill(&scene.host, scene.second_colour, BLUE);
    assert!(drawn(scene, &present_list()), "a picture of the drawable's shape");
    let stretched = Picture::of_one_colour(BLACK).with(LEFT_HALF, RED);
    assert_picture(&scene.host, scene.second_colour, 0, &stretched, "a picture of the drawable's shape");

    // A pass on a texture of the host's own, by its handle: not the drawable of the frame.
    let on_another_texture = PassListRecorder::new(&one_colour_target(scene.second_colour, AtStart::Cleared(as_doubles(RED)))).finish();
    assert!(!drawn(scene, &on_another_texture), "no present list");
    assert_picture(&scene.host, scene.second_colour, 0, &stretched, "the drawable after a refused list");
}

fn shown(scene: &Scene, list: &RecordedList) -> (SeamsTestFrameEnd, PresentResults) {
    let results = fresh_results();
    // SAFETY: a live host, a list that outlives the call, and result words that live for good.
    let end = unsafe {
        graphics_layer_test_host_show_frame(
            scene.host.native(),
            scene.colour.0,
            SeamsTestList::crossing(list),
            results.address() as *mut u64,
            TIMEOUT_MILLISECONDS,
        )
    };
    (end, results.read())
}

/// A frame with a list that is refused is not shown, and nothing is committed.
pub fn a_frame_with_a_refused_list_is_not_shown_and_ends_at_once(scene: &Scene) {
    paint_the_picture(scene);
    let on_another_texture = PassListRecorder::new(&one_colour_target(scene.second_colour, AtStart::Cleared(as_doubles(RED)))).finish();
    let (end, counted) = shown(scene, &on_another_texture);
    if counted.not_shown.no_drawable == 1 {
        println!("the layer on no screen gave no drawable: no frame was shown here");
        return;
    }
    let not_shown = SeamsTestFrameEnd {
        said_shown: false,
        ran_in_time: false,
        gpu_reported_an_error: false,
    };
    let refused_once = PresentResults {
        not_shown: NotShown {
            list_refused: 1,
            ..NotShown::default()
        },
        ..PresentResults::default()
    };
    assert_eq!((end, counted), (not_shown, refused_once));
}

/// A frame on a layer on no screen: it is a commit of the layer's queue, which runs without an
/// error, and is presented. Where the layer gives no drawable no frame is shown, which is said.
pub fn a_frame_is_committed_and_presented_and_its_end_told_once(scene: &Scene) {
    paint_the_picture(scene);
    let (end, counted) = shown(scene, &present_list());
    if counted.not_shown.no_drawable == 1 {
        println!("the layer on no screen gave no drawable: no frame was shown here");
        assert!(!end.said_shown);
        return;
    }
    let shown_and_run = SeamsTestFrameEnd {
        said_shown: true,
        ran_in_time: true,
        gpu_reported_an_error: false,
    };
    let once = PresentResults {
        shown: 1,
        ..PresentResults::default()
    };
    assert_eq!((end, counted), (shown_and_run, once));
    // The host's own queue and buffer are as they were.
    fill(&scene.host, scene.second_colour, BLUE);
    assert_picture(&scene.host, scene.second_colour, 0, &Picture::of_one_colour(BLUE), "after a frame");
}
