//! Recorded lists run on the GPU through the native encoder, with a host made for the test.
//!
//! Short and bounded on purpose: one process, one test that runs its cases one after the
//! other, a memory cap, no loop in the shader, and a stop at the first GPU error or timeout.
//!   cargo test --offline --features gpu-tests --test gpu_compute
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

mod gpu_host;

use gpu_host::{
    MEMORY_CAP_BYTE_COUNT, SeamsTestList, SeamsTestRun, SharedBuffer, TIMEOUT_MILLISECONDS, TestHost, WRITTEN_RECORD_WORD_COUNT,
    compute_pipeline, record_the_writing_of_a_record, record_writer_pipeline,
};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::{Argument, ArgumentLayout, ArgumentTableIndex, ArgumentValue};
use graphics_layer_metal::heap::{HEAP_ENTRY_BYTE_COUNT, HeapEntry};
use graphics_layer_metal::list::{Barrier, BarrierScope, BoundsOfADispatchRecord, Command, ListRecorder, PipelineHandle, RecordedList, Size};
use graphics_layer_metal::stages::{Stages, Visibility};
use graphics_layer_metal::upload::UploadBlock;
use std::ffi::c_void;

const VALUE_COUNT: usize = 4096;
const VALUE_BYTE_COUNT: usize = 4;
const THREADS_PER_THREADGROUP: Size = [64, 1, 1];
const THREADGROUP_COUNTS: Size = [(VALUE_COUNT / 64) as u32, 1, 1];
const HEAP_SLOT_COUNT: usize = 16;
const HEAP_SLOT_OF_THE_ADDEND: u32 = 9;
const UPLOAD_BLOCK_BYTE_COUNT: usize = 64 << 10;
const LIST_UNKNOWN_PIPELINE: u32 = 7;
const LIST_DISPATCH_WITHOUT_PIPELINE: u32 = 8;

/// output[i] = input[i] * scale + (the buffer in a heap slot)[i] + bias. No loop.
const SHADER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct HeapEntry { device const uint *address; ulong texture_id; ulong metadata; };
struct Arguments { uint scale; uint heap_slot; uint bias; uint value_count; device const uint *input; device uint *output; };
kernel void scale_and_add(device const HeapEntry *heap [[buffer(0)]], constant Arguments &arguments [[buffer(2)]],
                          uint index [[thread_position_in_grid]]) {
    if (index >= arguments.value_count) { return; }
    arguments.output[index] = arguments.input[index] * arguments.scale + heap[arguments.heap_slot].address[index] + arguments.bias;
}
"#;
/// The arguments of `scale_and_add` as root parameters: four constant words, two addresses.
const ARGUMENTS: [Argument; 3] = [Argument::Constants { word_count: 4 }, Argument::Address, Argument::Address];

unsafe extern "C" {
    fn graphics_layer_test_host_run_compute_list(host: *mut c_void, list: SeamsTestList, timeout_milliseconds: u32) -> SeamsTestRun;
}

fn run_list(host: &TestHost, list: &RecordedList) -> SeamsTestRun {
    // SAFETY: a live host and a list that outlives the call.
    unsafe { graphics_layer_test_host_run_compute_list(host.native(), SeamsTestList::crossing(list), TIMEOUT_MILLISECONDS) }
}

/// Everything the cases share.
struct Scene {
    host: TestHost,
    pipeline: PipelineHandle,
    record_writer: PipelineHandle,
    heap: SharedBuffer,
    upload: SharedBuffer,
    input: SharedBuffer,
    addend: SharedBuffer,
    first_output: SharedBuffer,
    second_output: SharedBuffer,
    indirect_record: SharedBuffer,
}

/// Never zero, so that a dispatch that read a buffer nobody filled yet gives another value.
fn input_value(index: usize) -> u32 {
    index as u32 * 7 + 1
}

fn addend_value(index: usize) -> u32 {
    index as u32 ^ 0x55
}

impl Scene {
    fn new() -> Self {
        let host = TestHost::new();
        let values_byte_count = VALUE_COUNT * VALUE_BYTE_COUNT;
        let buffer = |byte_count| host.buffer(byte_count).expect("inside the memory cap");
        let mut scene = Scene {
            pipeline: compute_pipeline(&host, SHADER_SOURCE, "scale_and_add"),
            record_writer: record_writer_pipeline(&host),
            heap: buffer(HEAP_SLOT_COUNT * HEAP_ENTRY_BYTE_COUNT),
            upload: buffer(UPLOAD_BLOCK_BYTE_COUNT),
            input: buffer(values_byte_count),
            addend: buffer(values_byte_count),
            first_output: buffer(values_byte_count),
            second_output: buffer(values_byte_count),
            indirect_record: buffer(WRITTEN_RECORD_WORD_COUNT * VALUE_BYTE_COUNT),
            host,
        };
        for index in 0..VALUE_COUNT {
            scene.input.numbers::<u32>()[index] = input_value(index);
            scene.addend.numbers::<u32>()[index] = addend_value(index);
        }
        scene.indirect_record.numbers::<u32>()[..THREADGROUP_COUNTS.len()].copy_from_slice(&THREADGROUP_COUNTS);
        let entry = HeapEntry {
            address: scene.addend.gpu_address.0,
            texture_id: 0,
            metadata: values_byte_count as u64,
        };
        // SAFETY: the heap buffer has room for HEAP_SLOT_COUNT entries and is page-aligned.
        unsafe {
            scene
                .heap
                .contents
                .as_ptr()
                .cast::<HeapEntry>()
                .add(HEAP_SLOT_OF_THE_ADDEND as usize)
                .write(entry)
        };
        scene
    }

    fn clear_outputs(&mut self) {
        self.first_output.numbers::<u32>().fill(0);
        self.second_output.numbers::<u32>().fill(0);
    }

    fn upload_block(&mut self) -> UploadBlock {
        // SAFETY: the upload buffer is used through one block at a time, the GPU sees it at its
        // address, and a Metal buffer starts at a page.
        unsafe { UploadBlock::new(self.upload.contents, self.upload.gpu_address, self.upload.byte_count) }
    }
}

struct DispatchArguments {
    scale: u32,
    bias: u32,
    input: GpuAddress,
    output: GpuAddress,
}

/// Writes the argument buffer of one dispatch into the upload block and records the commands that bind it.
fn record_binding(recorder: &mut ListRecorder, upload: &mut UploadBlock, heap: GpuAddress, arguments: &DispatchArguments) {
    let layout = ArgumentLayout::of(&ARGUMENTS).unwrap();
    let piece = upload.take(layout.byte_count()).expect("room in the upload block");
    let constants = [arguments.scale, HEAP_SLOT_OF_THE_ADDEND, arguments.bias, VALUE_COUNT as u32];
    let values = [
        ArgumentValue::Constants(&constants),
        ArgumentValue::Address(arguments.input),
        ArgumentValue::Address(arguments.output),
    ];
    layout.write(&values, piece.bytes).unwrap();
    recorder.record(Command::SetArgumentAddress {
        index: ArgumentTableIndex::ResourceHeap,
        address: heap,
    });
    recorder.record(Command::SetArgumentAddress {
        index: ArgumentTableIndex::ArgumentBuffer,
        address: piece.gpu_address,
    });
}

/// As `record_binding`, with the argument buffer in the list's own upload bytes.
fn record_binding_in_the_lists_upload(recorder: &mut ListRecorder, heap: GpuAddress, arguments: &DispatchArguments) {
    let layout = ArgumentLayout::of(&ARGUMENTS).unwrap();
    let (piece, offset) = recorder.upload(layout.byte_count()).expect("room in the list's upload bytes");
    let constants = [arguments.scale, HEAP_SLOT_OF_THE_ADDEND, arguments.bias, VALUE_COUNT as u32];
    let values = [
        ArgumentValue::Constants(&constants),
        ArgumentValue::Address(arguments.input),
        ArgumentValue::Address(arguments.output),
    ];
    layout.write(&values, piece).unwrap();
    recorder.record(Command::SetArgumentAddress {
        index: ArgumentTableIndex::ResourceHeap,
        address: heap,
    });
    recorder.record(Command::SetArgumentToUpload {
        index: ArgumentTableIndex::ArgumentBuffer,
        offset,
    });
}

const FIRST_SCALE: u32 = 3;
const FIRST_BIAS: u32 = 100;
const SECOND_SCALE: u32 = 5;
const SECOND_BIAS: u32 = 200;

fn expected_first(index: usize) -> u32 {
    input_value(index) * FIRST_SCALE + addend_value(index) + FIRST_BIAS
}

fn expected_second(index: usize) -> u32 {
    expected_first(index) * SECOND_SCALE + addend_value(index) + SECOND_BIAS
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    AsMeant,
    Swapped,
}

/// Two dispatches: the first writes `first_output` from `input`; the second writes
/// `second_output` from `first_output`, after a barrier.
fn two_dependent_dispatches(scene: &mut Scene, order: Order) -> RecordedList {
    let mut upload = scene.upload_block();
    let heap = scene.heap.gpu_address;
    let first = DispatchArguments {
        scale: FIRST_SCALE,
        bias: FIRST_BIAS,
        input: scene.input.gpu_address,
        output: scene.first_output.gpu_address,
    };
    let second = DispatchArguments {
        scale: SECOND_SCALE,
        bias: SECOND_BIAS,
        input: scene.first_output.gpu_address,
        output: scene.second_output.gpu_address,
    };
    let mut recorder = ListRecorder::new();
    recorder.record(Command::SetComputePipeline(scene.pipeline));
    let record_first = |recorder: &mut ListRecorder, upload: &mut UploadBlock| {
        record_binding(recorder, upload, heap, &first);
        recorder.record(Command::Dispatch {
            threadgroup_counts: THREADGROUP_COUNTS,
            threads_per_threadgroup: THREADS_PER_THREADGROUP,
        });
    };
    let record_second = |recorder: &mut ListRecorder, upload: &mut UploadBlock| {
        record_binding(recorder, upload, heap, &second);
        recorder.record(Command::Dispatch {
            threadgroup_counts: THREADGROUP_COUNTS,
            threads_per_threadgroup: THREADS_PER_THREADGROUP,
        });
    };
    let barrier = Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToEncoder,
        after_stages: Stages::DISPATCH,
        before_stages: Stages::DISPATCH,
        visibility: Visibility::Device,
    });
    match order {
        Order::AsMeant => {
            record_first(&mut recorder, &mut upload);
            recorder.record(barrier);
            record_second(&mut recorder, &mut upload);
        }
        Order::Swapped => {
            record_second(&mut recorder, &mut upload);
            recorder.record(barrier);
            record_first(&mut recorder, &mut upload);
        }
    }
    recorder.finish()
}

fn wrong_value_count(values: &[u32], expected: fn(usize) -> u32) -> usize {
    values
        .iter()
        .enumerate()
        .filter(|(index, value)| **value != expected(*index))
        .count()
}

fn dispatches_run_in_the_recorded_order_with_their_own_arguments(scene: &mut Scene) {
    scene.clear_outputs();
    let list = two_dependent_dispatches(scene, Order::AsMeant);
    run_list(&scene.host, &list).assert_ran_to_the_end();
    assert_eq!(wrong_value_count(scene.first_output.numbers::<u32>(), expected_first), 0);
    assert_eq!(wrong_value_count(scene.second_output.numbers::<u32>(), expected_second), 0);
}

fn a_swapped_order_is_noticed(scene: &mut Scene) {
    scene.clear_outputs();
    let list = two_dependent_dispatches(scene, Order::Swapped);
    run_list(&scene.host, &list).assert_ran_to_the_end();
    assert_eq!(wrong_value_count(scene.first_output.numbers::<u32>(), expected_first), 0);
    assert_eq!(
        wrong_value_count(scene.second_output.numbers::<u32>(), expected_second),
        VALUE_COUNT,
        "the second dispatch ran before its input was written, so every value must differ"
    );
}

/// A dispatch by a bounded record without an address is left out and counted, the dispatch
/// before it runs; with the address of a record of all the threadgroups the same list runs
/// whole. The record is a constant written here and its bound is what it holds.
fn a_dispatch_whose_record_has_no_address_is_left_out(scene: &mut Scene) {
    scene.clear_outputs();
    scene.indirect_record.numbers::<u32>()[..THREADGROUP_COUNTS.len()].copy_from_slice(&THREADGROUP_COUNTS);
    let [threads_x, threads_y, threads_z] = THREADS_PER_THREADGROUP;
    let bounds = BoundsOfADispatchRecord {
        most_threadgroups: THREADGROUP_COUNTS[0],
        most_threads_of_the_list: THREADGROUP_COUNTS[0] * threads_x * threads_y * threads_z,
    };
    let first = DispatchArguments {
        scale: FIRST_SCALE,
        bias: FIRST_BIAS,
        input: scene.input.gpu_address,
        output: scene.first_output.gpu_address,
    };
    let second = DispatchArguments {
        scale: SECOND_SCALE,
        bias: SECOND_BIAS,
        input: scene.first_output.gpu_address,
        output: scene.second_output.gpu_address,
    };
    let list_with_the_record_at = |scene: &Scene, record: GpuAddress| {
        let mut recorder = ListRecorder::new();
        recorder.record(Command::SetComputePipeline(scene.pipeline));
        record_binding_in_the_lists_upload(&mut recorder, scene.heap.gpu_address, &first);
        recorder.record(Command::Dispatch {
            threadgroup_counts: THREADGROUP_COUNTS,
            threads_per_threadgroup: THREADS_PER_THREADGROUP,
        });
        recorder.record(Command::Barrier(Barrier {
            scope: BarrierScope::EncoderToEncoder,
            after_stages: Stages::DISPATCH,
            before_stages: Stages::DISPATCH,
            visibility: Visibility::Device,
        }));
        record_binding_in_the_lists_upload(&mut recorder, scene.heap.gpu_address, &second);
        recorder
            .dispatch_by_a_bounded_record(record, THREADS_PER_THREADGROUP, bounds)
            .expect("room in the list's upload bytes");
        recorder.finish()
    };
    run_list(&scene.host, &list_with_the_record_at(scene, GpuAddress::NONE)).assert_ran_to_the_end_leaving_out(1);
    assert_eq!(wrong_value_count(scene.first_output.numbers::<u32>(), expected_first), 0);
    assert!(scene.second_output.numbers::<u32>().iter().all(|value| *value == 0));

    let record = scene.indirect_record.gpu_address;
    run_list(&scene.host, &list_with_the_record_at(scene, record)).assert_ran_to_the_end();
    assert_eq!(wrong_value_count(scene.second_output.numbers::<u32>(), expected_second), 0);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoundedRecords {
    over_the_bound_count: u32,
    beyond_the_budget_count: u32,
    most_threads_of_a_record: u32,
    most_threads_of_a_list: u32,
}

unsafe extern "C" {
    fn graphics_layer_test_host_bounded_records(host: *mut c_void) -> BoundedRecords;
}

fn bounded_records(host: &TestHost) -> BoundedRecords {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_bounded_records(host.native()) }
}

/// Dispatches by bounded records, with the kernel the layer bounds with. One record of the
/// game, written anew in front of some of them: within the bound (all threadgroups run), no
/// threadgroups (nothing runs and nothing is counted), over the bound of that dispatch (nothing
/// runs, counted), within it again (half run), and the same record once more, unwritten, which
/// would take the list past its budget of threads (nothing runs, counted apart). Every record
/// is a constant of the list and no larger than the outputs, so nothing unbounded can run
/// even if a bound failed.
fn dispatches_by_bounded_records_run_within_the_bounds_and_not_beyond_them(scene: &mut Scene) {
    const ALL: u32 = THREADGROUP_COUNTS[0];
    const HALF: u32 = ALL / 2;
    const THREADS_OF_A_THREADGROUP: u32 = THREADS_PER_THREADGROUP[0] * THREADS_PER_THREADGROUP[1] * THREADS_PER_THREADGROUP[2];
    const BUDGET_OF_THE_LIST: u32 = (ALL + HALF) * THREADS_OF_A_THREADGROUP;
    scene.clear_outputs();
    scene.indirect_record.numbers::<u32>().fill(0);
    let record = scene.indirect_record.gpu_address;
    let before = bounded_records(&scene.host);
    let waits_for_what_reads_the_record = Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToEncoder,
        after_stages: Stages::DISPATCH,
        before_stages: Stages::DISPATCH,
        visibility: Visibility::DeviceAndResourceAlias,
    });
    let arguments = |scale, bias, input: &SharedBuffer, output: &SharedBuffer| DispatchArguments {
        scale,
        bias,
        input: input.gpu_address,
        output: output.gpu_address,
    };
    let from_the_input_to_the_first = arguments(FIRST_SCALE, FIRST_BIAS, &scene.input, &scene.first_output);
    // Would write the second output from the input, if it ran.
    let from_the_input_to_the_second = arguments(FIRST_SCALE, FIRST_BIAS, &scene.input, &scene.second_output);
    let from_the_first_to_the_second = arguments(SECOND_SCALE, SECOND_BIAS, &scene.first_output, &scene.second_output);
    // What is written to the record first (nothing: it stays as it is), the most threadgroups
    // of the dispatch, its arguments.
    let dispatches = [
        (Some(ALL), ALL, &from_the_input_to_the_first),
        (Some(0), ALL, &from_the_input_to_the_second),
        (Some(HALF), HALF / 2, &from_the_input_to_the_second),
        (Some(HALF), ALL, &from_the_first_to_the_second),
        (None, ALL, &from_the_input_to_the_second),
    ];
    let mut recorder = ListRecorder::new();
    for (written, most_threadgroups, arguments) in dispatches {
        if let Some(threadgroups) = written {
            recorder.record(waits_for_what_reads_the_record);
            record_the_writing_of_a_record(&mut recorder, scene.record_writer, [threadgroups, 1, 1, 0], record);
        }
        recorder.record(Command::SetComputePipeline(scene.pipeline));
        record_binding_in_the_lists_upload(&mut recorder, scene.heap.gpu_address, arguments);
        let bounds = BoundsOfADispatchRecord {
            most_threadgroups,
            most_threads_of_the_list: BUDGET_OF_THE_LIST,
        };
        recorder
            .dispatch_by_a_bounded_record(record, THREADS_PER_THREADGROUP, bounds)
            .expect("room in the list's upload bytes");
    }
    run_list(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    assert_eq!(
        wrong_value_count(scene.first_output.numbers::<u32>(), expected_first),
        0,
        "a record within the bound runs as the game wrote it"
    );
    let written_by_half = (HALF * THREADS_OF_A_THREADGROUP) as usize;
    let (written, untouched) = scene.second_output.numbers::<u32>().split_at(written_by_half);
    assert_eq!(
        wrong_value_count(written, expected_second),
        0,
        "only the record within its bound and the budget wrote the second output"
    );
    assert!(untouched.iter().all(|value| *value == 0));
    let after = bounded_records(&scene.host);
    assert_eq!(after.over_the_bound_count - before.over_the_bound_count, 1);
    assert_eq!(after.beyond_the_budget_count - before.beyond_the_budget_count, 1);
    assert_eq!(after.most_threads_of_a_record, ALL * THREADS_OF_A_THREADGROUP);
    assert_eq!(after.most_threads_of_a_list, BUDGET_OF_THE_LIST);
}

fn a_dispatch_of_no_threadgroups_runs_nothing(scene: &mut Scene) {
    scene.clear_outputs();
    let mut upload = scene.upload_block();
    let arguments = DispatchArguments {
        scale: FIRST_SCALE,
        bias: FIRST_BIAS,
        input: scene.input.gpu_address,
        output: scene.first_output.gpu_address,
    };
    let mut recorder = ListRecorder::new();
    recorder.record(Command::SetComputePipeline(scene.pipeline));
    record_binding(&mut recorder, &mut upload, scene.heap.gpu_address, &arguments);
    recorder.record(Command::Dispatch {
        threadgroup_counts: [THREADGROUP_COUNTS[0], 0, 1],
        threads_per_threadgroup: THREADS_PER_THREADGROUP,
    });
    run_list(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert!(scene.first_output.numbers::<u32>().iter().all(|value| *value == 0));
}

fn a_list_the_native_side_refuses_never_reaches_the_gpu(scene: &mut Scene) {
    scene.clear_outputs();
    let unknown_pipeline = PipelineHandle(scene.pipeline.0 + 1000);
    let mut with_unknown_pipeline = ListRecorder::new();
    with_unknown_pipeline.record(Command::SetComputePipeline(unknown_pipeline));
    let run = run_list(&scene.host, &with_unknown_pipeline.finish());
    assert_eq!((run.list_status, run.sent_to_the_gpu), (LIST_UNKNOWN_PIPELINE, false));

    // A good dispatch first, then one mistake: nothing of the list may run.
    let mut upload = scene.upload_block();
    let arguments = DispatchArguments {
        scale: FIRST_SCALE,
        bias: FIRST_BIAS,
        input: scene.input.gpu_address,
        output: scene.first_output.gpu_address,
    };
    let mut good_then_bad = ListRecorder::new();
    good_then_bad.record(Command::SetComputePipeline(scene.pipeline));
    record_binding(&mut good_then_bad, &mut upload, scene.heap.gpu_address, &arguments);
    good_then_bad.record(Command::Dispatch {
        threadgroup_counts: THREADGROUP_COUNTS,
        threads_per_threadgroup: THREADS_PER_THREADGROUP,
    });
    good_then_bad.record(Command::SetComputePipeline(unknown_pipeline));
    let run = run_list(&scene.host, &good_then_bad.finish());
    assert_eq!((run.list_status, run.sent_to_the_gpu), (LIST_UNKNOWN_PIPELINE, false));
    assert!(scene.first_output.numbers::<u32>().iter().all(|value| *value == 0));

    let mut dispatch_without_pipeline = ListRecorder::new();
    dispatch_without_pipeline.record(Command::Dispatch {
        threadgroup_counts: THREADGROUP_COUNTS,
        threads_per_threadgroup: THREADS_PER_THREADGROUP,
    });
    let run = run_list(&scene.host, &dispatch_without_pipeline.finish());
    assert_eq!((run.list_status, run.sent_to_the_gpu), (LIST_DISPATCH_WITHOUT_PIPELINE, false));
}

fn expected_second_from_the_input(index: usize) -> u32 {
    input_value(index) * SECOND_SCALE + addend_value(index) + SECOND_BIAS
}

/// Two dispatches of one list, each with its argument buffer in a piece of the list's own
/// upload bytes.
fn dispatches_read_their_arguments_from_the_lists_own_upload_bytes(scene: &mut Scene) {
    scene.clear_outputs();
    let heap = scene.heap.gpu_address;
    let outputs = [
        (FIRST_SCALE, FIRST_BIAS, scene.first_output.gpu_address),
        (SECOND_SCALE, SECOND_BIAS, scene.second_output.gpu_address),
    ];
    let mut recorder = ListRecorder::new();
    recorder.record(Command::SetComputePipeline(scene.pipeline));
    for (scale, bias, output) in outputs {
        let arguments = DispatchArguments {
            scale,
            bias,
            input: scene.input.gpu_address,
            output,
        };
        record_binding_in_the_lists_upload(&mut recorder, heap, &arguments);
        recorder.record(Command::Dispatch {
            threadgroup_counts: THREADGROUP_COUNTS,
            threads_per_threadgroup: THREADS_PER_THREADGROUP,
        });
    }
    run_list(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert_eq!(wrong_value_count(scene.first_output.numbers::<u32>(), expected_first), 0);
    assert_eq!(
        wrong_value_count(scene.second_output.numbers::<u32>(), expected_second_from_the_input),
        0
    );
}

fn a_list_with_more_upload_bytes_than_the_host_has_room_for_is_not_encoded(scene: &mut Scene) {
    const HOST_UPLOAD_CAPACITY_BYTE_COUNT: usize = 64 << 10;
    let mut recorder = ListRecorder::new();
    recorder.upload(HOST_UPLOAD_CAPACITY_BYTE_COUNT + 1).unwrap();
    let run = run_list(&scene.host, &recorder.finish());
    assert!(run.list_upload_did_not_fit && !run.sent_to_the_gpu);
}

fn the_memory_cap_holds(scene: &Scene) {
    assert!(scene.host.buffer(MEMORY_CAP_BYTE_COUNT as usize).is_none());
}

/// One test, so that the cases run one after the other on one host.
#[test]
fn recorded_compute_lists_run_on_the_gpu_as_recorded() {
    let mut scene = Scene::new();
    dispatches_run_in_the_recorded_order_with_their_own_arguments(&mut scene);
    a_swapped_order_is_noticed(&mut scene);
    a_dispatch_whose_record_has_no_address_is_left_out(&mut scene);
    dispatches_by_bounded_records_run_within_the_bounds_and_not_beyond_them(&mut scene);
    a_dispatch_of_no_threadgroups_runs_nothing(&mut scene);
    a_list_the_native_side_refuses_never_reaches_the_gpu(&mut scene);
    dispatches_read_their_arguments_from_the_lists_own_upload_bytes(&mut scene);
    a_list_with_more_upload_bytes_than_the_host_has_room_for_is_not_encoded(&mut scene);
    the_memory_cap_holds(&scene);
}
