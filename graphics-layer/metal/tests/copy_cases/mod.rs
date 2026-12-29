//! Cases of `gpu_pass` about the copies between textures of a compute list
//! (`native/metal4_texture_copies.h`): a box, a box of a picture that is not of one colour, a
//! whole level of one slice, a whole texture of several slices, a copy that reads what the
//! copy before it wrote, and copies the native side refuses before anything is encoded.
//! What a copy wrote is read back on the CPU and held against what the case put there.
use crate::gpu_host::{SeamsTestList, SeamsTestRun, TIMEOUT_MILLISECONDS, TestHost};
use crate::header_values;
use crate::pass_host::{
    TEXTURE_BLOCKS, TEXTURE_COLOUR, TEXTURE_DEPTH, TEXTURE_UNSIGNED_COLOUR, TEXTURE_WIDE_UNSIGNED, assert_picture, gpu_has_bc_textures,
    render_target, run, texture, wide_pixels_in,
};
use crate::pass_scene::{LAYER_COUNT, SAMPLE_COUNT, Scene, part_of};
use crate::picture::{Area, BLACK, BLUE, GREEN, LEFT_HALF, Picture, Pixel, RED, SIDE, WHITE, YELLOW, as_doubles};
use graphics_layer_metal::list::{Barrier, BarrierScope, Command, ListRecorder, RecordedList, Size, TextureLevel};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, PassTargets, TextureHandle};
use graphics_layer_metal::stages::{Stages, Visibility};
use std::ffi::c_void;

unsafe extern "C" {
    fn graphics_layer_test_host_run_compute_list(host: *mut c_void, list: SeamsTestList, timeout_milliseconds: u32) -> SeamsTestRun;
}

pub fn run_copies(host: &TestHost, commands: &[Command]) -> SeamsTestRun {
    let list = recorded(commands);
    // SAFETY: a live host and a list that outlives the call.
    unsafe { graphics_layer_test_host_run_compute_list(host.native(), SeamsTestList::crossing(&list), TIMEOUT_MILLISECONDS) }
}

fn recorded(commands: &[Command]) -> RecordedList {
    let mut recorder = ListRecorder::new();
    for command in commands {
        recorder.record(*command);
    }
    recorder.finish()
}

/// A pass of the host's own that gives one slice of a colour target one colour.
pub fn fill(host: &TestHost, target: TextureHandle, slice: u32, colour: Pixel) {
    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part: part_of(target, slice),
            at_start: AtStart::Cleared(as_doubles(colour)),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    run(host, &PassListRecorder::new(&targets).finish()).assert_ran_to_the_end();
}

pub const fn level(texture: TextureHandle, slice: u32) -> TextureLevel {
    TextureLevel {
        texture,
        slice,
        mip_level: 0,
    }
}

fn origin_of(area: Area) -> Size {
    [area.x, area.y, 0]
}

fn size_of(area: Area) -> Size {
    [area.width, area.height, 1]
}

fn a_box(source: TextureHandle, area: Area, target: TextureHandle, target_origin: Size) -> Command {
    Command::CopyTextureBox {
        source: level(source, 0),
        source_origin: origin_of(area),
        size: size_of(area),
        target: level(target, 0),
        target_origin,
    }
}

/// Later blit work of the encoder waits for its earlier blit work and sees what it wrote.
pub const BETWEEN_COPIES: Command = Command::Barrier(Barrier {
    scope: BarrierScope::EncoderToEncoder,
    after_stages: Stages::BLIT,
    before_stages: Stages::BLIT,
    visibility: Visibility::Device,
});

pub fn copies_between_textures_move_the_texels_asked(scene: &Scene) {
    let host = &scene.host;
    let colour = || render_target(host, TEXTURE_COLOUR, 0);
    let (red, picture, blue) = (colour(), colour(), colour());
    fill(host, red, 0, RED);
    fill(host, picture, 0, BLACK);
    fill(host, blue, 0, BLUE);

    // A box to the same place of another texture.
    run_copies(host, &[a_box(red, LEFT_HALF, picture, origin_of(LEFT_HALF))]).assert_ran_to_the_end();
    let black_with_a_red_half = Picture::of_one_colour(BLACK).with(LEFT_HALF, RED);
    assert_picture(host, picture, 0, &black_with_a_red_half, "a box of red in black");
    assert_picture(host, red, 0, &Picture::of_one_colour(RED), "the source of a copy stays as it was");

    // A box that holds both colours, moved: its origin in the source and in the target count.
    let across_the_border = Area {
        x: SIDE / 4,
        y: SIDE / 4,
        width: SIDE / 2,
        height: SIDE / 4,
    };
    let moved_to = Area {
        x: 0,
        y: SIDE / 2,
        ..across_the_border
    };
    run_copies(host, &[a_box(picture, across_the_border, blue, origin_of(moved_to))]).assert_ran_to_the_end();
    let red_part = Area {
        width: SIDE / 4,
        ..moved_to
    };
    let black_part = Area { x: SIDE / 4, ..red_part };
    let expected = Picture::of_one_colour(BLUE).with(red_part, RED).with(black_part, BLACK);
    assert_picture(host, blue, 0, &expected, "a box of two colours moved into blue");

    // Slices: one whole level of one slice, then every slice of a texture.
    let slices = render_target(host, TEXTURE_COLOUR, LAYER_COUNT);
    let copy_of_the_slices = render_target(host, TEXTURE_COLOUR, LAYER_COUNT);
    let colours_of_the_slices = [GREEN, YELLOW, WHITE];
    for (slice, colour) in (0..LAYER_COUNT).zip(colours_of_the_slices) {
        fill(host, slices, slice, colour);
        fill(host, copy_of_the_slices, slice, BLACK);
    }
    let a_whole_level = Command::CopyTextureLevel {
        source: level(slices, 1),
        target: level(picture, 0),
    };
    run_copies(host, &[a_whole_level]).assert_ran_to_the_end();
    assert_picture(host, picture, 0, &Picture::of_one_colour(YELLOW), "the second slice, whole");
    let every_slice = Command::CopyTexture {
        source: slices,
        target: copy_of_the_slices,
    };
    run_copies(host, &[every_slice]).assert_ran_to_the_end();
    for (slice, colour) in (0..LAYER_COUNT).zip(colours_of_the_slices) {
        assert_picture(
            host,
            copy_of_the_slices,
            slice,
            &Picture::of_one_colour(colour),
            "every slice of a texture",
        );
    }

    // Two copies of one list, the second of what the first wrote, with a barrier between them.
    let red_to_picture = Command::CopyTextureLevel {
        source: level(red, 0),
        target: level(picture, 0),
    };
    let picture_to_a_slice = Command::CopyTextureLevel {
        source: level(picture, 0),
        target: level(copy_of_the_slices, 2),
    };
    run_copies(host, &[red_to_picture, BETWEEN_COPIES, picture_to_a_slice]).assert_ran_to_the_end();
    assert_picture(
        host,
        copy_of_the_slices,
        2,
        &Picture::of_one_colour(RED),
        "a copy of what the copy before it wrote",
    );
    assert_picture(
        host,
        copy_of_the_slices,
        1,
        &Picture::of_one_colour(YELLOW),
        "the slice beside it stays as it was",
    );
}

pub fn copies_that_cannot_be_made_never_reach_the_gpu(scene: &Scene) {
    const DO_NOT_FIT: &str = "GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY";
    let host = &scene.host;
    let colour = render_target(host, TEXTURE_COLOUR, 0);
    let another = render_target(host, TEXTURE_COLOUR, 0);
    let slices = render_target(host, TEXTURE_COLOUR, LAYER_COUNT);
    let unsigned = render_target(host, TEXTURE_UNSIGNED_COLOUR, 0);
    let multisampled = texture(host, TEXTURE_COLOUR, 0, SAMPLE_COUNT, true);
    let unknown = TextureHandle(1000);
    let whole = |source, target| Command::CopyTexture { source, target };
    let levels = |source, target| Command::CopyTextureLevel { source, target };
    let boxed = |source_origin: Size, size: Size, target_origin: Size| Command::CopyTextureBox {
        source: level(colour, 0),
        source_origin,
        size,
        target: level(another, 0),
        target_origin,
    };
    let refusals = [
        (
            "a source the host does not know",
            whole(unknown, colour),
            "GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE",
        ),
        (
            "a target the host does not know",
            levels(level(colour, 0), level(unknown, 0)),
            "GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE",
        ),
        ("whole textures of different counts of slices", whole(colour, slices), DO_NOT_FIT),
        ("textures of two formats", whole(colour, unsigned), DO_NOT_FIT),
        ("levels of two formats", levels(level(colour, 0), level(unsigned, 0)), DO_NOT_FIT),
        (
            "a multisampled source",
            levels(level(multisampled, 0), level(colour, 0)),
            DO_NOT_FIT,
        ),
        (
            "a slice there is none of",
            levels(level(slices, LAYER_COUNT), level(colour, 0)),
            DO_NOT_FIT,
        ),
        (
            "a level there is none of",
            levels(
                TextureLevel {
                    mip_level: 1,
                    ..level(colour, 0)
                },
                level(another, 0),
            ),
            DO_NOT_FIT,
        ),
        (
            "a box that leaves its source",
            boxed([SIDE - 1, 0, 0], [2, 1, 1], [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a box that leaves its target",
            boxed([0, 0, 0], [2, 2, 1], [0, SIDE - 1, 0]),
            DO_NOT_FIT,
        ),
        ("a box deeper than a flat level", boxed([0, 0, 0], [1, 1, 2], [0, 0, 0]), DO_NOT_FIT),
    ];
    for (what, command, status_name) in refusals {
        // A sound copy in front of it: nothing of a list with one mistake is encoded.
        let run = run_copies(host, &[levels(level(colour, 0), level(another, 0)), command]);
        let status = header_values::header_value(include_str!("../../native/metal4_encoder.h"), status_name) as u32;
        assert_eq!((run.list_status, run.sent_to_the_gpu), (status, false), "{what}");
    }
}

fn a_box_as_bytes(source: TextureHandle, area: Area, target: TextureHandle, target_origin: Size) -> Command {
    Command::CopyTextureBoxAsBytes {
        source: level(source, 0),
        source_origin: origin_of(area),
        size: size_of(area),
        target: level(target, 0),
        target_origin,
    }
}

const WHOLE: Area = Area {
    x: 0,
    y: 0,
    width: SIDE,
    height: SIDE,
};

/// A copy between two formats goes through bytes (`native/metal4_texture_copies.h`): between
/// two plain formats of four bytes a texel there and back, and through a format of blocks.
pub fn a_box_between_two_formats_moves_its_bytes(scene: &Scene) {
    let host = &scene.host;
    let colour = || render_target(host, TEXTURE_COLOUR, 0);
    let (two_colours, red, back) = (colour(), colour(), colour());
    fill(host, two_colours, 0, BLACK);
    fill(host, red, 0, RED);
    fill(host, back, 0, BLUE);
    run_copies(host, &[a_box(red, LEFT_HALF, two_colours, origin_of(LEFT_HALF))]).assert_ran_to_the_end();

    // There and back in one list: the second copy reads what the first wrote, and both use the
    // one scratch of the list.
    let unsigned = render_target(host, TEXTURE_UNSIGNED_COLOUR, 0);
    let there_and_back = [
        a_box_as_bytes(two_colours, WHOLE, unsigned, [0, 0, 0]),
        BETWEEN_COPIES,
        a_box_as_bytes(unsigned, WHOLE, back, [0, 0, 0]),
    ];
    run_copies(host, &there_and_back).assert_ran_to_the_end();
    assert_picture(
        host,
        back,
        0,
        &Picture::of_one_colour(BLACK).with(LEFT_HALF, RED),
        "the bytes of a picture, through another format and back",
    );

    if !gpu_has_bc_textures(host) {
        eprintln!("the GPU has no BC formats: a copy through bytes into blocks is not run");
        return;
    }
    // Sixteen bytes a texel and sixteen bytes a block: four by four texels become four by four
    // blocks, which are sixteen by sixteen texels, and come back as four by four texels.
    let wide = || render_target(host, TEXTURE_WIDE_UNSIGNED, 0);
    let (wide_two_colours, wide_red, wide_target) = (wide(), wide(), wide());
    fill(host, wide_two_colours, 0, BLACK);
    fill(host, wide_red, 0, RED);
    fill(host, wide_target, 0, BLUE);
    run_copies(host, &[a_box(wide_red, LEFT_HALF, wide_two_colours, origin_of(LEFT_HALF))]).assert_ran_to_the_end();
    let blocks = texture(host, TEXTURE_BLOCKS, 0, 1, false);
    // Two columns of each colour.
    let across_the_colours = Area {
        x: SIDE / 2 - 2,
        y: 0,
        width: 4,
        height: 4,
    };
    run_copies(host, &[a_box_as_bytes(wide_two_colours, across_the_colours, blocks, [0, 0, 0])]).assert_ran_to_the_end();
    // Back out of the blocks into another place of a blue texture. Read on the CPU: the four
    // by four texels that went through the blocks hold what the source holds there, two
    // columns of each colour, and every other texel is as it was.
    let landing = Area {
        x: 4,
        y: 8,
        ..across_the_colours
    };
    let before = wide_pixels_in(host, wide_target);
    run_copies(host, &[a_box_as_bytes(blocks, WHOLE, wide_target, origin_of(landing))]).assert_ran_to_the_end();
    let (source, after) = (wide_pixels_in(host, wide_two_colours), wide_pixels_in(host, wide_target));
    let at = |pixels: &[[u32; 4]], x: u32, y: u32| pixels[(y * SIDE + x) as usize];
    assert_ne!(
        at(&source, across_the_colours.x, 0),
        at(&source, across_the_colours.x + 3, 0),
        "the box holds both colours, so a column moved would show"
    );
    for y in 0..SIDE {
        for x in 0..SIDE {
            let inside = (landing.x..landing.x + landing.width).contains(&x) && (landing.y..landing.y + landing.height).contains(&y);
            let expected = match inside {
                true => at(&source, across_the_colours.x + x - landing.x, across_the_colours.y + y - landing.y),
                false => at(&before, x, y),
            };
            assert_eq!(at(&after, x, y), expected, "through blocks and back, the texel at {x}, {y}");
        }
    }
}

/// What a copy through bytes is refused for, beyond what every box is.
pub fn a_box_between_formats_that_do_not_share_their_bytes_never_reaches_the_gpu(scene: &Scene) {
    const DO_NOT_FIT: &str = "GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY";
    let host = &scene.host;
    let colour = render_target(host, TEXTURE_COLOUR, 0);
    let another = render_target(host, TEXTURE_COLOUR, 0);
    let unsigned = render_target(host, TEXTURE_UNSIGNED_COLOUR, 0);
    let wide = render_target(host, TEXTURE_WIDE_UNSIGNED, 0);
    let depth = texture(host, TEXTURE_DEPTH, 0, 1, true);
    let another_depth = texture(host, TEXTURE_DEPTH, 0, 1, true);
    let a_corner = Area {
        x: 0,
        y: 0,
        width: 4,
        height: 4,
    };
    let mut refusals = vec![
        (
            "four bytes a texel into sixteen",
            a_box_as_bytes(colour, a_corner, wide, [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a plane of depth into numbers of other bytes",
            a_box_as_bytes(depth, a_corner, wide, [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a plane on both sides",
            a_box_as_bytes(depth, a_corner, another_depth, [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a box that leaves its target",
            a_box_as_bytes(colour, a_corner, unsigned, [SIDE - 2, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a source the host does not know",
            a_box_as_bytes(TextureHandle(1000), a_corner, unsigned, [0, 0, 0]),
            "GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE",
        ),
    ];
    if gpu_has_bc_textures(host) {
        let blocks = texture(host, TEXTURE_BLOCKS, 0, 1, false);
        refusals.push((
            "blocks that do not start at a corner of a block",
            a_box_as_bytes(wide, a_corner, blocks, [2, 0, 0]),
            DO_NOT_FIT,
        ));
        refusals.push((
            "more blocks than the level has room for",
            a_box_as_bytes(wide, a_corner, blocks, [4, 0, 0]),
            DO_NOT_FIT,
        ));
    }
    for (what, command, status_name) in refusals {
        // A sound copy in front of it: nothing of a list with one mistake is encoded.
        let sound = Command::CopyTextureLevel {
            source: level(colour, 0),
            target: level(another, 0),
        };
        let run = run_copies(host, &[sound, command]);
        let status = header_values::header_value(include_str!("../../native/metal4_encoder.h"), status_name) as u32;
        assert_eq!((run.list_status, run.sent_to_the_gpu), (status, false), "{what}");
    }
}
