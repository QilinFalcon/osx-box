//! Whether a texture of 32-bit whole numbers that programs write is read by a program as
//! floats with a shared exponent through a view of the same texture, as the game reads the
//! textures it writes whole numbers into (`native/test_host_shared_exponent.h`): flat, six
//! layers seen as a cube, a volume. The texture has the usages the layer gives such a
//! texture, the atomic one among them.
//!
//! One process, one test: three textures of two texels a side, one command buffer with
//! three dispatches of one thread without a loop, waited for no longer than
//! `TIMEOUT_MILLISECONDS`. After "out of time" the process ends without touching the GPU
//! again.
//!   cargo test --offline --features gpu-tests --test gpu_shared_exponent -- --nocapture
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

// The native side is linked with the crate.
use graphics_layer_metal as _;

const TIMEOUT_MILLISECONDS: u32 = 3_000;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    stopped: u32,
    shape: u32,
    read: [[f32; 4]; 3],
}

const STOPPED_NAMES: [&str; 7] = [
    "ran to its end",
    "no Metal 4 device or queue",
    "something was not made (texture, buffer, table or compiler)",
    "a program was not compiled",
    "the GPU reported an error",
    "out of time",
    "the device gave no view as floats with a shared exponent",
];
const SHAPE_NAMES: [&str; 3] = ["flat", "six layers seen as a cube", "a volume"];

unsafe extern "C" {
    fn graphics_layer_shared_exponent_test_run(timeout_milliseconds: u32) -> Answers;
}

/// What the word of the test at (x, y) of `slice` reads as (the header says the word): red
/// its mantissa over 512, green a half, blue nothing, and 1 where the format has no alpha.
fn read_as(x: u32, y: u32, slice: u32) -> [f32; 4] {
    [(16 * (1 + x + 2 * y + 4 * slice)) as f32 / 512.0, 0.5, 0.0, 1.0]
}

#[test]
fn whole_numbers_a_program_writes_are_read_as_floats_with_a_shared_exponent_through_a_view() {
    // SAFETY: takes a number and returns plain values.
    let answers = unsafe { graphics_layer_shared_exponent_test_run(TIMEOUT_MILLISECONDS) };
    println!("read: {:?}", answers.read);
    assert_eq!(
        answers.stopped, 0,
        "the test stopped at {}: {}",
        SHAPE_NAMES[answers.shape as usize], STOPPED_NAMES[answers.stopped as usize]
    );
    // The texel (1, 0): of the flat texture, of the second face, of the second slice.
    let expected = [read_as(1, 0, 0), read_as(1, 0, 1), read_as(1, 0, 1)];
    for (shape, (read, expected)) in answers.read.iter().zip(expected).enumerate() {
        assert_eq!(*read, expected, "{}", SHAPE_NAMES[shape]);
    }
}
