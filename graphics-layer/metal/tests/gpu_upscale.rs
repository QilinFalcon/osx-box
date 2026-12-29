//! The layer's upscale on the GPU (`native/metal4_upscale.h`), held against Metal's scaler
//! alone by bytes (`native/test_host_upscale.h`): eight frames, with the output a texture of
//! words that the scaler writes as shared-exponent colour, once with the exposure found by the
//! scaler, as the game asks, and once with an exposure of one.
//!
//! One process, one test. Textures of 224x140 and 384x240, a few megabytes in all. Every
//! command buffer is waited for before the next is sent; one the GPU does not finish in
//! `STEP_TIMEOUT_MILLISECONDS` ends the process (status 70).
//!
//! The scaler wants a process with a valid code signature (the host of the game found GPU work
//! that never ends without one). The test asks the system before it makes a device and sends
//! nothing without one. A test binary linked for arm64 is signed ad hoc by the linker;
//! `codesign -dv <binary>` shows it, and `codesign -f -s - <binary>` signs one that is not.
//!   cargo test --offline --features gpu-tests --test gpu_upscale -- --nocapture
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

// The native side is linked with the crate.
use graphics_layer_metal as _;

const FRAME_COUNT: u32 = 8;
const FRAME_COUNT_OF_THE_FRAMES_BETWEEN: u64 = 4;
const STEP_TIMEOUT_MILLISECONDS: u32 = 3_000;
const WHOLE_TIMEOUT_MILLISECONDS: u32 = 25_000;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Run {
    the_picture_is_written_and_changes: bool,
    equal_frame_count: u32,
    encoded: u64,
    scalers_made: u64,
    refused: u64,
}

/// As `SeamsFramesBetweenTestRun`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FramesBetween {
    made: u64,
    interpolators_made: u64,
    history_begun: u64,
    nothing_kept: u64,
    no_interpolator: u64,
    usage_of_a_texture: u64,
    no_texture: u64,
    the_last_made_frame_is_written: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    stopped: u32,
    steps_sent_to_the_gpu: u32,
    with_the_exposure_found: Run,
    with_an_exposure_of_one: Run,
    frames_between: FramesBetween,
    a_scaler_is_made_for_a_depth_of_16_bits: bool,
    usage_of_a_depth_of_16_bits: u32,
}

const STOPPED_NAMES: [&str; 7] = [
    "ran to its end",
    "the process has no valid code signature; nothing was sent to the GPU",
    "no Metal 4 device",
    "the device has no temporal scaler for Metal 4",
    "something was not made (queue, compiler, scaler, buffer or texture), or the encoder refused an upscale",
    "the GPU reported an error",
    "out of time",
];

unsafe extern "C" {
    fn graphics_layer_upscale_test_run(step_timeout_milliseconds: u32, whole_timeout_milliseconds: u32) -> Answers;
}

#[test]
fn the_layers_upscale_gives_the_bytes_of_the_scaler_alone() {
    // SAFETY: takes two numbers and returns plain values.
    let answers = unsafe { graphics_layer_upscale_test_run(STEP_TIMEOUT_MILLISECONDS, WHOLE_TIMEOUT_MILLISECONDS) };
    println!("command buffers sent to the GPU: {}", answers.steps_sent_to_the_gpu);
    assert_eq!(answers.stopped, 0, "the test stopped: {}", STOPPED_NAMES[answers.stopped as usize]);
    // An answer, not a condition: which form the game's depth of 16 bits with stencil takes
    // waits for it (`docs/textures/texture-memory.md`, depth textures of the layer, step 4).
    println!(
        "a scaler whose depth input is a depth of 16 bits: made {}, usage of that texture {:#x}",
        answers.a_scaler_is_made_for_a_depth_of_16_bits, answers.usage_of_a_depth_of_16_bits
    );
    for (name, run) in [
        ("the exposure found by the scaler", answers.with_the_exposure_found),
        ("an exposure of one", answers.with_an_exposure_of_one),
    ] {
        println!("{name}: {run:?}");
        assert!(
            run.the_picture_is_written_and_changes,
            "{name}: the pictures of the scaler alone are all zero or do not change: nothing was compared"
        );
        assert_eq!(
            (run.equal_frame_count, run.encoded, run.scalers_made, run.refused),
            (FRAME_COUNT, u64::from(FRAME_COUNT), 1, 0),
            "{name}"
        );
    }
    // The first picture begins the history; a frame is made in front of every later one.
    println!("frames in between: {:?}", answers.frames_between);
    assert_eq!(
        answers.frames_between,
        FramesBetween {
            made: FRAME_COUNT_OF_THE_FRAMES_BETWEEN - 1,
            interpolators_made: 1,
            history_begun: 1,
            the_last_made_frame_is_written: true,
            ..FramesBetween::default()
        }
    );
}
