//! Recorded lists of the layer on its own queue: every list sees what all lists before it wrote.
//! Small bounded work only.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use std::ffi::c_void;

use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{BoxBytes, BufferBytes, BufferHandle, Command, ListRecorder, PipelineHandle, RecordedList, TextureLevel};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, PassTargets, TextureHandle, TexturePart};

#[repr(C)]
struct Work {
    kind: u64,
    words: *const u64,
    word_count: usize,
    upload_bytes: *const u8,
    upload_byte_count: usize,
    results: *const c_void,
    place: u64,
    waits_for_ray_structures: u64,
}

#[repr(C)]
struct Scene {
    state: *mut c_void,
    buffer_address: u64,
    buffer_words: *const u32,
}

unsafe extern "C" {
    fn graphics_layer_test_work_open() -> Scene;
    fn graphics_layer_test_work_commit(state: *mut c_void, works: *const Work, count: usize, commit: *mut u64) -> i32;
    fn graphics_layer_test_work_finish(state: *mut c_void, timeout_milliseconds: u32) -> i32;
    fn graphics_layer_test_work_close(state: *mut c_void);
}

const KERNEL: PipelineHandle = PipelineHandle(1);
const SHARED: BufferHandle = BufferHandle(2);
const TARGET: TextureHandle = TextureHandle(3);
const TARGET_SIDE: u32 = 4;
const ROW_BYTE_COUNT: u32 = 256;
const FIRST_BYTE_OF_THE_PICTURE: u64 = 4096;
const TIMEOUT_MILLISECONDS: u32 = 2_000;

struct Recorded {
    is_pass: bool,
    list: RecordedList,
}

impl Scene {
    fn open() -> Self {
        let scene = unsafe { graphics_layer_test_work_open() };
        assert!(!scene.state.is_null(), "no Metal 4 queue");
        scene
    }

    fn commit(&self, lists: &[Recorded]) -> (i32, u64) {
        let works: Vec<Work> = lists
            .iter()
            .map(|Recorded { is_pass, list }| Work {
                kind: u64::from(*is_pass),
                words: list.words().as_ptr(),
                word_count: list.words().len(),
                upload_bytes: list.upload_bytes().as_ptr(),
                upload_byte_count: list.upload_bytes().len(),
                results: std::ptr::null(),
                place: list.place(),
                waits_for_ray_structures: u64::from(list.waits_for_ray_structures()),
            })
            .collect();
        let mut commit = 0;
        let status = unsafe { graphics_layer_test_work_commit(self.state, works.as_ptr(), works.len(), &mut commit) };
        (status, commit)
    }

    fn finish(&self) {
        assert_eq!(unsafe { graphics_layer_test_work_finish(self.state, TIMEOUT_MILLISECONDS) }, 0);
    }

    /// Only after `finish`.
    fn word(&self, byte: u64) -> u32 {
        unsafe { self.buffer_words.add(byte as usize / 4).read_volatile() }
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        unsafe { graphics_layer_test_work_close(self.state) };
    }
}

fn step(scene: &Scene, number: u32, unused_upload_byte_count: usize) -> Recorded {
    let mut list = ListRecorder::new();
    let (bytes, offset) = list.upload(16 + unused_upload_byte_count).expect("a small piece");
    bytes[..8].copy_from_slice(&scene.buffer_address.to_le_bytes());
    bytes[8..12].copy_from_slice(&number.to_le_bytes());
    list.record(Command::SetComputePipeline(KERNEL));
    list.record(Command::SetArgumentToUpload { index: ArgumentTableIndex::ArgumentBuffer, offset });
    list.record(Command::Dispatch { threadgroup_counts: [1; 3], threads_per_threadgroup: [1; 3] });
    Recorded { is_pass: false, list: list.finish() }
}

fn clear(red: f64) -> Recorded {
    let part = TexturePart { texture: TARGET, mip_level: 0, layer: 0 };
    let target = ColourTarget { part, at_start: AtStart::Cleared([red, 0.0, 0.0, 1.0]), at_end: AtEnd::Stored };
    let targets = PassTargets { colours: vec![Some(target)], depth: None, array_length: 0 };
    Recorded { is_pass: true, list: PassListRecorder::new(&targets).finish() }
}

fn picture_to_the_buffer(index: u64) -> Recorded {
    let mut list = ListRecorder::new();
    let picture_byte_count = u64::from(ROW_BYTE_COUNT * TARGET_SIDE);
    list.record(Command::CopyTextureToBuffer {
        source: TextureLevel { texture: TARGET, slice: 0, mip_level: 0 },
        source_origin: [0; 3],
        size: [TARGET_SIDE, TARGET_SIDE, 1],
        target: BoxBytes {
            bytes: BufferBytes { buffer: SHARED, first_byte: FIRST_BYTE_OF_THE_PICTURE + index * picture_byte_count },
            row_byte_count: ROW_BYTE_COUNT,
            image_byte_count: ROW_BYTE_COUNT * TARGET_SIDE,
        },
    });
    Recorded { is_pass: false, list: list.finish() }
}

#[test]
fn every_list_sees_what_the_lists_before_it_wrote() {
    let scene = Scene::open();
    let mut expected = 0_u32;
    let mut number = 0;
    for commit in 1..=100 {
        let lists: Vec<Recorded> = (0..8)
            .map(|_| {
                number += 1;
                expected = expected.wrapping_mul(3).wrapping_add(number);
                step(&scene, number, 0)
            })
            .collect();
        assert_eq!(scene.commit(&lists), (0, commit));
    }
    scene.finish();
    assert_eq!(scene.word(0), expected);
}

#[test]
fn a_pass_and_the_copies_around_it_keep_their_order() {
    let scene = Scene::open();
    let lists: Vec<Recorded> = [1.0, 0.0, 1.0].into_iter().zip(0..).flat_map(|(red, index)| [clear(red), picture_to_the_buffer(index)]).collect();
    assert_eq!(scene.commit(&lists).0, 0);
    scene.finish();
    let pictures = [0xff00_00ff_u32, 0xff00_0000, 0xff00_00ff];
    for (index, texel) in (0_u64..).zip(pictures) {
        let start = FIRST_BYTE_OF_THE_PICTURE + index * u64::from(ROW_BYTE_COUNT * TARGET_SIDE);
        let last = start + u64::from(ROW_BYTE_COUNT * (TARGET_SIDE - 1) + (TARGET_SIDE - 1) * 4);
        assert_eq!((scene.word(start), scene.word(last)), (texel, texel));
    }
}

#[test]
fn upload_bytes_larger_than_a_block_are_carried() {
    let scene = Scene::open();
    let lists = [step(&scene, 1, 0), step(&scene, 2, 5 << 20), step(&scene, 3, 3 << 20), step(&scene, 4, 3 << 20)];
    for commit in 1..=3 {
        assert_eq!(scene.commit(&lists), (0, commit));
    }
    scene.finish();
    let expected = (0..3).flat_map(|_| 1..=4_u32).fold(0_u32, |value, number| value.wrapping_mul(3).wrapping_add(number));
    assert_eq!(scene.word(0), expected);
}

#[test]
fn a_refused_list_leaves_its_whole_commit_out() {
    let scene = Scene::open();
    let mut unknown = ListRecorder::new();
    unknown.record(Command::SetComputePipeline(PipelineHandle(99)));
    let refused = Recorded { is_pass: false, list: unknown.finish() };
    let (status, commit) = scene.commit(&[step(&scene, 5, 0), refused]);
    assert_ne!(status, 0);
    assert_eq!(commit, 0);
    assert_eq!(scene.commit(&[step(&scene, 7, 0)]), (0, 1));
    scene.finish();
    assert_eq!(scene.word(0), 7);
}
