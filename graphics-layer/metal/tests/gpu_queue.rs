//! The queue of the layer on the GPU: small bounded copies, one a commit.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

#[repr(C)]
struct QueueRun {
    made: bool,
    finished_in_time: bool,
    gpu_reported_an_error: bool,
    wrong_words: u32,
    last_commit: u64,
}

unsafe extern "C" {
    fn graphics_layer_test_queue_runs_in_order(commit_count: u32, timeout_milliseconds: u32) -> QueueRun;
    fn graphics_layer_test_queue_takes_allocations_while_it_maps(mapping_count: u32) -> bool;
}

#[test]
fn commits_run_in_their_order_and_a_resource_given_back_lives_until_then() {
    // Referenced so that the native library is linked.
    let _ = graphics_layer_metal::library_memory::NoBufferOverPages::ALL;
    let commit_count = 256;
    let run = unsafe { graphics_layer_test_queue_runs_in_order(commit_count, 2_000) };
    assert!(run.made, "no Metal 4 queue");
    assert!(run.finished_in_time);
    assert!(!run.gpu_reported_an_error);
    assert_eq!((run.wrong_words, run.last_commit), (0, u64::from(commit_count)));
}

#[test]
fn a_queue_takes_allocations_while_it_maps() {
    assert!(unsafe { graphics_layer_test_queue_takes_allocations_while_it_maps(1 << 16) });
}
