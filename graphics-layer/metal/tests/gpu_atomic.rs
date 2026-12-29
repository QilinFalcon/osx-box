//! Whether a program's atomic operation works on a texture of 32-bit whole numbers made with
//! the usages the layer asks (`native/test_host_atomic.h`). Metal does not report the atomic
//! usage back on such a texture, so the usage word proves nothing; the sum does.
//!
//! One process, one test: one texel, one dispatch of 64 x 64 threads without a loop, one
//! command buffer waited for no longer than `TIMEOUT_MILLISECONDS`. After "out of time" the
//! process ends without touching the GPU again.
//!   cargo test --offline --features gpu-tests --test gpu_atomic -- --nocapture
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

// The native side is linked with the crate.
use graphics_layer_metal as _;

const TIMEOUT_MILLISECONDS: u32 = 3_000;
const THREADS: u32 = 64 * 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    stopped: u32,
    usage_reported: u32,
    sum: u32,
}

const STOPPED_NAMES: [&str; 6] = [
    "ran to its end",
    "no Metal 4 device or queue",
    "something was not made (texture, buffer, table or compiler)",
    "the program with the atomic operation was not compiled",
    "the GPU reported an error",
    "out of time",
];

unsafe extern "C" {
    fn graphics_layer_atomic_test_run(timeout_milliseconds: u32) -> Answers;
}

#[test]
fn every_atomic_addition_of_a_program_counts_on_a_texture_made_as_the_layer_makes_it() {
    // SAFETY: takes a number and returns plain values.
    let answers = unsafe { graphics_layer_atomic_test_run(TIMEOUT_MILLISECONDS) };
    println!("usage the texture reports: {:#x}; sum: {}", answers.usage_reported, answers.sum);
    assert_eq!(answers.stopped, 0, "the test stopped: {}", STOPPED_NAMES[answers.stopped as usize]);
    assert_eq!(answers.sum, THREADS);
}
