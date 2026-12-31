//! The words of an upscale and of its results: the native header and the Rust side agree on
//! their count and order. No GPU.
mod header_values;

use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::upscale::{UPSCALE_RESULT_WORD_COUNT, UPSCALE_WORD_COUNT, Upscale, UpscaleResultWords, ViewOfAFrame};
use std::sync::atomic::{AtomicU64, Ordering};

const HEADER_TEXT: &str = include_str!("../native/metal4_upscale.h");

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

#[test]
fn every_word_of_an_upscale_stands_where_the_header_reads_it() {
    assert_eq!(header_value("GRAPHICS_LAYER_UPSCALE_WORD_COUNT"), UPSCALE_WORD_COUNT as u64);
    let upscale = Upscale {
        colour: TextureHandle(21),
        depth: TextureHandle(22),
        motion: TextureHandle(23),
        output: TextureHandle(24),
        input_size: [1344, 840],
        output_size: [2304, 1440],
        jitter: [0.25, -0.25],
        motion_scale: [1.0, 2.0],
        depth_is_reversed: true,
        exposure_is_found_by_the_scaler: true,
        history_is_dropped: true,
        view: ViewOfAFrame {
            near_plane: 0.5,
            far_plane: 900.0,
            vertical_angle: 1.25,
            seconds_since_the_frame_before: 0.02,
        },
    };
    let words = upscale.words();
    let word = |name: &str| words[header_value(name) as usize];
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_COLOUR"), 21);
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_DEPTH"), 22);
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_MOTION"), 23);
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_OUTPUT"), 24);
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_INPUT_SIZE"), 1344 | 840 << 32);
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE"), 2304 | 1440 << 32);
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_JITTER") as u32, 0.25f32.to_bits());
    assert_eq!((word("GRAPHICS_LAYER_UPSCALE_MOTION_SCALE") >> 32) as u32, 2.0f32.to_bits());
    let flag = |name: &str| header_value(&format!("GRAPHICS_LAYER_UPSCALE_{name}"));
    let all = flag("HISTORY_IS_DROPPED") | flag("DEPTH_IS_REVERSED") | flag("EXPOSURE_IS_FOUND_BY_THE_SCALER");
    assert_eq!(word("GRAPHICS_LAYER_UPSCALE_FLAGS"), all);
    assert_eq!(all.count_ones(), 3);
    assert_eq!(
        word("GRAPHICS_LAYER_UPSCALE_CAMERA_PLANES"),
        u64::from(0.5f32.to_bits()) | u64::from(900.0f32.to_bits()) << 32
    );
    assert_eq!(
        word("GRAPHICS_LAYER_UPSCALE_ANGLE_AND_FRAME_TIME"),
        u64::from(1.25f32.to_bits()) | u64::from(0.02f32.to_bits()) << 32
    );
}

#[test]
fn every_result_is_read_from_the_word_the_header_counts_it_in() {
    assert_eq!(header_value("GRAPHICS_LAYER_UPSCALE_RESULT_WORD_COUNT"), UPSCALE_RESULT_WORD_COUNT as u64);
    static WORDS: UpscaleResultWords = UpscaleResultWords::new();
    // SAFETY: the words are atomics in a row, which is what the native side counts into.
    let words = unsafe { std::slice::from_raw_parts(WORDS.address() as *const AtomicU64, UPSCALE_RESULT_WORD_COUNT) };
    let names = [
        "ENCODED",
        "SCALERS_MADE",
        "REFUSED_WORDS",
        "REFUSED_NO_TEXTURE",
        "REFUSED_SIZE_OF_A_TEXTURE",
        "REFUSED_NO_SCALER",
        "REFUSED_USAGE_OF_A_TEXTURE",
        "REFUSED_AFTER_A_FAILED_COMMIT",
    ];
    for (at, name) in names.iter().enumerate() {
        words[header_value(&format!("GRAPHICS_LAYER_UPSCALE_{name}")) as usize].store(100 + at as u64, Ordering::Relaxed);
    }
    let read = WORDS.read();
    let refused = read.refused;
    assert_eq!(
        [
            read.encoded,
            read.scalers_made,
            refused.words,
            refused.no_texture,
            refused.size_of_a_texture,
            refused.no_scaler,
            refused.usage_of_a_texture,
            refused.after_a_failed_commit,
        ],
        std::array::from_fn(|at| 100 + at as u64)
    );
}
