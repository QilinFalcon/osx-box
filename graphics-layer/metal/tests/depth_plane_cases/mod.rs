//! Cases of `gpu_pass` about a plane of a depth texture as bytes
//! (`Command::CopyTextureBoxAsBytes` with a plane on one side): numbers go into one layer of
//! a depth texture and come back byte for byte, for a depth of 16 bits, a depth of floats,
//! and both planes of a depth with stencil; a pass tests against depth that a compute list in
//! front of it wrote that way; and a compute list reads through bytes the depth a pass in
//! front of it drew.
//!
//! A program cannot write a depth or stencil format, so a view programs write on such a plane
//! is a texture of numbers of the same bytes for the layer, copied out of the plane before
//! the dispatch and back after it. These cases hold the two copies, not the dispatch.
use crate::buffer_copy_cases::NamedBuffer;
use crate::copy_cases::{BETWEEN_COPIES, level, run_copies};
use crate::gpu_host::TestHost;
use crate::pass_host::{
    TEXTURE_DEPTH, TEXTURE_DEPTH_AND_STENCIL, TEXTURE_DEPTH_OF_16_BITS, TEXTURE_FLOATS, TEXTURE_NUMBERS_OF_8_BITS,
    TEXTURE_NUMBERS_OF_16_BITS, assert_picture, render_target, run_after_a_compute_list, run_before_a_compute_list, texture,
};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, LAYER_COUNT, Paint, Scene, record_paint, strip};
use crate::picture::{BLACK, GREEN, Picture, RIGHT_HALF, SIDE, as_doubles};
use graphics_layer_metal::list::{Barrier, BarrierScope, BoxBytes, Command, ListRecorder, RenderStage, TextureLevel};
use graphics_layer_metal::render_pass::{AtStart, TextureHandle};
use graphics_layer_metal::stages::{Stages, Visibility};

const WHOLE_LEVEL: [u32; 3] = [SIDE, SIDE, 1];
pub const TEXEL_COUNT: usize = (SIDE * SIDE) as usize;

/// The numbers of a whole level in the bytes of a buffer, row after row.
fn rows(buffer: &NamedBuffer, texel_byte_count: u32) -> BoxBytes {
    BoxBytes {
        bytes: buffer.from(0),
        row_byte_count: SIDE * texel_byte_count,
        image_byte_count: SIDE * SIDE * texel_byte_count,
    }
}

/// A texture of numbers that holds `bytes`.
pub fn numbers_holding(host: &TestHost, format: u32, bytes: &[u8]) -> TextureHandle {
    let numbers = texture(host, format, 0, 1, false);
    let buffer = NamedBuffer::holding(host, bytes);
    let into_the_texture = Command::CopyBufferToTexture {
        source: rows(&buffer, (bytes.len() / TEXEL_COUNT) as u32),
        size: WHOLE_LEVEL,
        target: level(numbers, 0),
        target_origin: [0; 3],
    };
    run_copies(host, &[into_the_texture]).assert_ran_to_the_end();
    numbers
}

pub fn bytes_of(host: &TestHost, numbers: TextureHandle, texel_byte_count: u32) -> Vec<u8> {
    let mut buffer = NamedBuffer::holding(host, &vec![0xEE; TEXEL_COUNT * texel_byte_count as usize]);
    let out_of_the_texture = Command::CopyTextureToBuffer {
        source: level(numbers, 0),
        source_origin: [0; 3],
        size: WHOLE_LEVEL,
        target: rows(&buffer, texel_byte_count),
    };
    run_copies(host, &[out_of_the_texture]).assert_ran_to_the_end();
    buffer.bytes().to_vec()
}

pub fn whole_level_as_bytes(source: TextureLevel, target: TextureLevel) -> Command {
    Command::CopyTextureBoxAsBytes {
        source,
        source_origin: [0; 3],
        size: WHOLE_LEVEL,
        target,
        target_origin: [0; 3],
    }
}

/// Bytes no two texels share, different for each `seed`.
pub fn any_bytes(texel_byte_count: usize, seed: usize) -> Vec<u8> {
    (0..TEXEL_COUNT * texel_byte_count)
        .map(|index| (index * 37 + index / 251 + seed * 101) as u8)
        .collect()
}

/// Depths between 0 and 1 with many bits set, different for each `seed`.
pub fn any_depths(seed: usize) -> Vec<u8> {
    (0..TEXEL_COUNT)
        .flat_map(|texel| ((texel + seed * 7) as f32 * 0.618_034).fract().to_le_bytes())
        .collect()
}

/// A plane of one format of depth and the numbers that take its bytes.
struct PlaneAsNumbers {
    what: &'static str,
    depth_format: u32,
    numbers_format: u32,
    texel_byte_count: u32,
    are_depths_of_floats: bool,
}

const PLANES: [PlaneAsNumbers; 4] = [
    PlaneAsNumbers {
        what: "a depth of 16 bits",
        depth_format: TEXTURE_DEPTH_OF_16_BITS,
        numbers_format: TEXTURE_NUMBERS_OF_16_BITS,
        texel_byte_count: 2,
        are_depths_of_floats: false,
    },
    PlaneAsNumbers {
        what: "a depth of floats",
        depth_format: TEXTURE_DEPTH,
        numbers_format: TEXTURE_FLOATS,
        texel_byte_count: 4,
        are_depths_of_floats: true,
    },
    PlaneAsNumbers {
        what: "the depth plane of a depth with stencil",
        depth_format: TEXTURE_DEPTH_AND_STENCIL,
        numbers_format: TEXTURE_FLOATS,
        texel_byte_count: 4,
        are_depths_of_floats: true,
    },
    PlaneAsNumbers {
        what: "the stencil plane of a depth with stencil",
        depth_format: TEXTURE_DEPTH_AND_STENCIL,
        numbers_format: TEXTURE_NUMBERS_OF_8_BITS,
        texel_byte_count: 1,
        are_depths_of_floats: false,
    },
];

impl PlaneAsNumbers {
    fn bytes(&self, seed: usize) -> Vec<u8> {
        if self.are_depths_of_floats {
            any_depths(seed)
        } else {
            any_bytes(self.texel_byte_count as usize, seed)
        }
    }
}

/// Numbers into the middle layer of a depth texture of three and back, in one list, every
/// byte compared; the layers on both sides keep what they held. Then both planes of one layer
/// of a depth with stencil: each keeps its own.
pub fn a_plane_of_a_depth_texture_goes_through_bytes_and_comes_back(scene: &Scene) {
    let host = &scene.host;
    const MIDDLE: u32 = 1;
    for plane in &PLANES {
        let depth = render_target(host, plane.depth_format, LAYER_COUNT);
        let (around, written) = (plane.bytes(1), plane.bytes(2));
        let numbers_around = numbers_holding(host, plane.numbers_format, &around);
        for layer in [0, 2] {
            run_copies(host, &[whole_level_as_bytes(level(numbers_around, 0), level(depth, layer))]).assert_ran_to_the_end();
        }
        let numbers_in = numbers_holding(host, plane.numbers_format, &written);
        let numbers_out = texture(host, plane.numbers_format, 0, 1, false);
        let there_and_back = [
            whole_level_as_bytes(level(numbers_in, 0), level(depth, MIDDLE)),
            BETWEEN_COPIES,
            whole_level_as_bytes(level(depth, MIDDLE), level(numbers_out, 0)),
        ];
        run_copies(host, &there_and_back).assert_ran_to_the_end();
        assert!(
            bytes_of(host, numbers_out, plane.texel_byte_count) == written,
            "{}: the bytes that went into the middle layer came back",
            plane.what
        );
        for layer in [0, 2] {
            run_copies(host, &[whole_level_as_bytes(level(depth, layer), level(numbers_out, 0))]).assert_ran_to_the_end();
            assert!(
                bytes_of(host, numbers_out, plane.texel_byte_count) == around,
                "{}: layer {layer} kept what it held",
                plane.what
            );
        }
    }

    let both_planes = render_target(host, TEXTURE_DEPTH_AND_STENCIL, LAYER_COUNT);
    let (depths, stencils) = (any_depths(3), any_bytes(1, 4));
    let depths_in = numbers_holding(host, TEXTURE_FLOATS, &depths);
    let stencils_in = numbers_holding(host, TEXTURE_NUMBERS_OF_8_BITS, &stencils);
    let depths_out = texture(host, TEXTURE_FLOATS, 0, 1, false);
    let stencils_out = texture(host, TEXTURE_NUMBERS_OF_8_BITS, 0, 1, false);
    let one_plane_after_the_other = [
        whole_level_as_bytes(level(depths_in, 0), level(both_planes, MIDDLE)),
        BETWEEN_COPIES,
        whole_level_as_bytes(level(stencils_in, 0), level(both_planes, MIDDLE)),
        BETWEEN_COPIES,
        whole_level_as_bytes(level(both_planes, MIDDLE), level(depths_out, 0)),
        BETWEEN_COPIES,
        whole_level_as_bytes(level(both_planes, MIDDLE), level(stencils_out, 0)),
    ];
    run_copies(host, &one_plane_after_the_other).assert_ran_to_the_end();
    assert!(
        bytes_of(host, depths_out, 4) == depths,
        "the depth plane kept its bytes under a written stencil plane"
    );
    assert!(
        bytes_of(host, stencils_out, 1) == stencils,
        "the stencil plane beside a written depth plane"
    );
}

/// The order a view programs write needs on its far side: a compute list writes depth through
/// bytes, nearest in the left half and farthest in the right, and says that later fragment
/// work of the queue waits for its blit work. The pass after it keeps that depth and draws
/// over the whole target at a depth between the two: only the right half is drawn.
pub fn a_pass_tests_against_the_depth_a_compute_list_wrote_through_bytes(scene: &Scene) {
    let host = &scene.host;
    let nearest_left_farthest_right: Vec<u8> = (0..TEXEL_COUNT as u32)
        .flat_map(|texel| if texel % SIDE < SIDE / 2 { 0.0f32 } else { 1.0f32 }.to_le_bytes())
        .collect();
    let depths = numbers_holding(host, TEXTURE_FLOATS, &nearest_left_farthest_right);
    let mut compute_recorder = ListRecorder::new();
    compute_recorder.record(whole_level_as_bytes(level(depths, 0), level(scene.depth_and_stencil, 0)));
    compute_recorder.record(Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToQueue,
        after_stages: Stages::BLIT,
        before_stages: Stages::FRAGMENT,
        visibility: Visibility::Device,
    }));

    let targets = scene.targets(AtStart::Cleared(as_doubles(BLACK)), AtStart::Kept, AtStart::Kept);
    let mut recorder = scene.pass_of_strips(&targets, scene.plain_pipeline, Some(scene.depth_less_and_written));
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    run_after_a_compute_list(host, &compute_recorder.finish(), &recorder.finish()).assert_ran_to_the_end();

    let expected = Picture::of_one_colour(BLACK).with(RIGHT_HALF, GREEN);
    assert_picture(
        host,
        scene.colour,
        0,
        &expected,
        "drawn only where the depth written through bytes is farther",
    );
}

/// The order on the near side, the usual one in the game: a pass draws depth, nearer in the
/// left half than what it cleared to, and the compute list behind it in the same command
/// buffer says that its blit work waits for fragment work of the queue. The numbers it
/// copies out of the depth plane are what the pass drew.
pub fn a_compute_list_reads_through_bytes_the_depth_a_pass_before_it_drew(scene: &Scene) {
    let host = &scene.host;
    let (cleared_to, drawn_at) = (1.0f32, 0.25f32);
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, Some(scene.depth_less_and_written));
    let nearer = Paint {
        depth: drawn_at,
        ..Paint::plain(GREEN)
    };
    record_paint(&mut recorder, RenderStage::Vertex, &nearer);
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));

    let depths = texture(host, TEXTURE_FLOATS, 0, 1, false);
    let mut compute_recorder = ListRecorder::new();
    compute_recorder.record(Command::Barrier(Barrier {
        scope: BarrierScope::QueueToEncoder,
        after_stages: Stages::FRAGMENT,
        before_stages: Stages::BLIT,
        visibility: Visibility::Device,
    }));
    compute_recorder.record(whole_level_as_bytes(level(scene.depth_and_stencil, 0), level(depths, 0)));
    run_before_a_compute_list(host, &recorder.finish(), &compute_recorder.finish()).assert_ran_to_the_end();

    let drawn_left_cleared_right: Vec<u8> = (0..TEXEL_COUNT as u32)
        .flat_map(|texel| if texel % SIDE < SIDE / 2 { drawn_at } else { cleared_to }.to_le_bytes())
        .collect();
    assert!(
        bytes_of(host, depths, 4) == drawn_left_cleared_right,
        "the depth a pass drew, read through bytes behind it"
    );
}
