//! The test host of `native/test_host.h` as the GPU tests use it: its bounds, its buffers, and
//! what a run reports.
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::{Argument, ArgumentLayout, ArgumentTableIndex, ArgumentValue};
use graphics_layer_metal::list::{Command, ListRecorder, PipelineHandle, RecordedList};
use std::ffi::{CString, c_char, c_void};
use std::ptr::NonNull;

pub const MEMORY_CAP_BYTE_COUNT: u64 = 4 << 20;
pub const TIMEOUT_MILLISECONDS: u32 = 5_000;
pub const LIST_OK: u32 = 0;
pub const ERROR_CAPACITY: usize = 1024;

/// A recorded list as it crosses to the native side.
#[repr(C)]
pub struct SeamsTestList {
    words: *const u64,
    word_count: usize,
    upload_bytes: *const u8,
    upload_byte_count: usize,
}

impl SeamsTestList {
    /// Borrows the list: the result is only good while the list lives.
    pub fn crossing(list: &RecordedList) -> Self {
        Self {
            words: list.words().as_ptr(),
            word_count: list.words().len(),
            upload_bytes: list.upload_bytes().as_ptr(),
            upload_byte_count: list.upload_bytes().len(),
        }
    }
}

#[repr(C)]
pub struct SeamsTestRun {
    pub list_upload_did_not_fit: bool,
    pub list_status: u32,
    /// How many dispatches or draws the encoder left out for an address nobody filled in.
    pub skipped_count: u32,
    pub sent_to_the_gpu: bool,
    pub finished_in_time: bool,
    pub gpu_reported_an_error: bool,
}

impl SeamsTestRun {
    /// For a list that must reach the GPU and finish there without an error. A test that fails
    /// here sends nothing more to the GPU.
    pub fn assert_ran_to_the_end(&self) {
        self.assert_ran_to_the_end_leaving_out(0);
    }

    /// The same for a list of which the encoder left out `skipped_count` dispatches or draws.
    pub fn assert_ran_to_the_end_leaving_out(&self, skipped_count: u32) {
        assert_eq!(self.skipped_count, skipped_count);
        assert_eq!(self.list_status, LIST_OK);
        assert!(self.sent_to_the_gpu);
        assert!(
            self.finished_in_time,
            "the GPU did not finish in {TIMEOUT_MILLISECONDS} ms: stopping here"
        );
        assert!(!self.gpu_reported_an_error, "the GPU reported an error: stopping here");
    }
}

unsafe extern "C" {
    fn graphics_layer_test_host_create(memory_cap_byte_count: u64) -> *mut c_void;
    fn graphics_layer_test_host_destroy(host: *mut c_void);
    fn graphics_layer_test_host_buffer(host: *mut c_void, byte_count: u64, contents: *mut *mut c_void, gpu_address: *mut u64) -> bool;
}

/// A number a shared buffer may be seen as an array of: any bits are a value of it.
pub trait PlainNumber: Copy {}
impl PlainNumber for u8 {}
impl PlainNumber for u16 {}
impl PlainNumber for u32 {}
impl PlainNumber for f32 {}

/// Memory of the test host that both the test and the GPU see.
pub struct SharedBuffer {
    pub contents: NonNull<u8>,
    pub byte_count: usize,
    pub gpu_address: GpuAddress,
}

impl SharedBuffer {
    pub fn numbers<Number: PlainNumber>(&mut self) -> &mut [Number] {
        // SAFETY: the host made the buffer this long and page-aligned; the test is its only user
        // on the CPU, and reads it only after the GPU finished.
        unsafe { std::slice::from_raw_parts_mut(self.contents.as_ptr().cast::<Number>(), self.byte_count / size_of::<Number>()) }
    }
}

pub struct TestHost {
    host: NonNull<c_void>,
}

impl TestHost {
    pub fn new() -> Self {
        // SAFETY: creates a host of its own; nothing is shared.
        let host = unsafe { graphics_layer_test_host_create(MEMORY_CAP_BYTE_COUNT) };
        Self {
            host: NonNull::new(host).expect("this Mac has a Metal 4 device"),
        }
    }

    /// The host as the native functions take it; live as long as `self`.
    pub fn native(&self) -> *mut c_void {
        self.host.as_ptr()
    }

    pub fn buffer(&self, byte_count: usize) -> Option<SharedBuffer> {
        let mut contents = std::ptr::null_mut();
        let mut gpu_address = 0;
        // SAFETY: a live host and two places to write the results to.
        let made = unsafe { graphics_layer_test_host_buffer(self.native(), byte_count as u64, &mut contents, &mut gpu_address) };
        made.then(|| SharedBuffer {
            contents: NonNull::new(contents.cast()).expect("a made buffer has contents"),
            byte_count,
            gpu_address: GpuAddress(gpu_address),
        })
    }
}

impl Drop for TestHost {
    fn drop(&mut self) {
        // SAFETY: the host made in `new`, not used after this.
        unsafe { graphics_layer_test_host_destroy(self.native()) }
    }
}

/// The message a native function left in `error`, which started as zeroes.
pub fn message_in(error: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = error.iter().take_while(|byte| **byte != 0).map(|byte| *byte as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

unsafe extern "C" {
    fn graphics_layer_test_host_pipeline(
        host: *mut c_void,
        source: *const c_char,
        function_name: *const c_char,
        error: *mut c_char,
        error_capacity: usize,
    ) -> u64;
}

pub fn compute_pipeline(host: &TestHost, source: &str, function_name: &str) -> PipelineHandle {
    let source = CString::new(source).unwrap();
    let function_name = CString::new(function_name).unwrap();
    let mut error = [0 as c_char; ERROR_CAPACITY];
    // SAFETY: a live host, two terminated strings, and room for the message.
    let handle = unsafe {
        graphics_layer_test_host_pipeline(
            host.native(),
            source.as_ptr(),
            function_name.as_ptr(),
            error.as_mut_ptr(),
            error.len(),
        )
    };
    assert_ne!(handle, 0, "the shader did not compile: {}", message_in(&error));
    PipelineHandle(handle)
}

/// How many words `write_a_record` writes: as many as the longest record a draw without
/// indices or a dispatch reads.
pub const WRITTEN_RECORD_WORD_COUNT: usize = 4;

/// A dispatch of one thread that writes a record another command of the GPU reads its counts
/// from. No loop.
const RECORD_WRITER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct RecordToWrite { uint words[4]; device uint *record; };
kernel void write_a_record(constant RecordToWrite &arguments [[buffer(2)]]) {
    arguments.record[0] = arguments.words[0];
    arguments.record[1] = arguments.words[1];
    arguments.record[2] = arguments.words[2];
    arguments.record[3] = arguments.words[3];
}
"#;
/// `RecordToWrite` of the shader as root parameters.
const RECORD_TO_WRITE: [Argument; 2] = [
    Argument::Constants {
        word_count: WRITTEN_RECORD_WORD_COUNT as u32,
    },
    Argument::Address,
];

pub fn record_writer_pipeline(host: &TestHost) -> PipelineHandle {
    compute_pipeline(host, RECORD_WRITER_SOURCE, "write_a_record")
}

/// Records the dispatch that writes `words` to `record`, its arguments in the list's own
/// upload bytes. The pipeline of the list is `record_writer` afterwards.
pub fn record_the_writing_of_a_record(
    recorder: &mut ListRecorder,
    record_writer: PipelineHandle,
    words: [u32; WRITTEN_RECORD_WORD_COUNT],
    record: GpuAddress,
) {
    let layout = ArgumentLayout::of(&RECORD_TO_WRITE).unwrap();
    let (piece, offset) = recorder.upload(layout.byte_count()).expect("room in the list's upload bytes");
    layout
        .write(&[ArgumentValue::Constants(&words), ArgumentValue::Address(record)], piece)
        .unwrap();
    recorder.record(Command::SetComputePipeline(record_writer));
    recorder.record(Command::SetArgumentToUpload {
        index: ArgumentTableIndex::ArgumentBuffer,
        offset,
    });
    recorder.record(Command::Dispatch {
        threadgroup_counts: [1, 1, 1],
        threads_per_threadgroup: [1, 1, 1],
    });
}
