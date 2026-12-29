//! The layer's native library through its one door, as the game's process uses it, but for the
//! window. Small bounded work only.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer_metal::list::{Barrier, BarrierScope, BoxBytes, BufferBytes, BufferHandle, Command, ListRecorder, TextureLevel};
use graphics_layer_metal::native_library::{Committed, NativeLibrary, TimesOfACommit, Work};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::present::{PresentResultWords, present_list};
use graphics_layer_metal::ray_structures::{GeometryTriangles, StructureMaker, StructureShape, StructureUsage};
use graphics_layer_metal::ray_words::{RayCommand, Scratch};
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, PassTargets, TextureHandle, TexturePart};
use graphics_layer_metal::stages::{Stages, Visibility};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

const SIDE: u32 = 4;
const ROW_BYTE_COUNT: u32 = 256;
const TIMEOUT: Duration = Duration::from_secs(2);

/// The cases share the one library of the process and count its commits: one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

#[repr(C)]
struct Objects {
    texture: u64,
    buffer: u64,
    bytes: *const u8,
}

unsafe extern "C" {
    /// A texture of 4 x 4 RGBA8Unorm and a shared buffer, held once each for the caller.
    fn graphics_layer_test_library_objects() -> Objects;
}

fn cleared_to(texture: TextureHandle, colour: [f64; 4]) -> Work {
    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part: TexturePart { texture, mip_level: 0, layer: 0 },
            at_start: AtStart::Cleared(colour),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    Work::Pass(PassListRecorder::new(&targets).finish())
}

fn copied(texture: TextureHandle, buffer: u64, first_byte: u64) -> Work {
    let mut list = ListRecorder::new();
    list.record(Command::CopyTextureToBuffer {
        source: TextureLevel { texture, slice: 0, mip_level: 0 },
        source_origin: [0; 3],
        size: [SIDE, SIDE, 1],
        target: BoxBytes {
            bytes: BufferBytes { buffer: BufferHandle(buffer), first_byte },
            row_byte_count: ROW_BYTE_COUNT,
            image_byte_count: ROW_BYTE_COUNT * SIDE,
        },
    });
    Work::Compute(list.finish())
}

#[test]
fn work_runs_in_order_and_what_is_given_back_lives_until_it_has_run() {
    let _alone = alone();
    let library = NativeLibrary::linked();
    let objects = unsafe { graphics_layer_test_library_objects() };
    let texture = TextureHandle(objects.texture);
    let commit = unsafe {
        library.make_resident(objects.texture);
        library.make_resident(objects.buffer);
        let works = [cleared_to(texture, [1.0, 0.0, 0.0, 1.0]), copied(texture, objects.buffer, 0), cleared_to(texture, [0.0, 1.0, 0.0, 1.0])];
        library.give_back(objects.texture);
        library.commit(&works)
    };
    let Ok(Committed { commit, skipped_command_count: 0 }) = commit else { panic!("{commit:?}") };
    assert!(library.wait(commit, TIMEOUT));
    let progress = library.progress();
    assert_eq!((progress.finished_commit >= commit, progress.error), (true, None));
    let first_texel = unsafe { objects.bytes.cast::<[u8; 4]>().read_volatile() };
    assert_eq!(first_texel, [255, 0, 0, 255]);

    static RESULTS: PresentResultWords = PresentResultWords::new();
    // No window: no frame, and nothing committed.
    assert_eq!(unsafe { library.show(TextureHandle(objects.buffer), None, &present_list(), &RESULTS, Default::default()) }, None);
    assert_eq!(RESULTS.read().not_shown.no_drawable, 1);
    assert!(!library.wait(commit + 1, Duration::from_millis(1)));
}

/// One bottom level of one triangle, built from a buffer the library made into a structure the
/// library made, and both given back.
#[test]
fn what_the_rays_make_is_made_built_from_and_given_back() {
    let _alone = alone();
    const SCRATCH_AT: u64 = 4096;
    const BUFFER_BYTE_COUNT: u64 = 1 << 20;
    let mut library = NativeLibrary::linked();
    let shape = StructureShape::Bottom { usage: StructureUsage::NONE, triangle_counts: vec![1] };
    let sizes = library.sizes_of(&shape).expect("an M4 or later builds ray structures");
    assert!(sizes.structure_byte_count > 0 && sizes.build_scratch_byte_count <= BUFFER_BYTE_COUNT - SCRATCH_AT, "{sizes:?}");
    let structure = library.make_structure(sizes.structure_byte_count).expect("a structure");
    assert_ne!(structure.resource_id, 0);
    assert_eq!(library.make_shared_buffer(0), None);
    let buffer = library.make_shared_buffer(BUFFER_BYTE_COUNT).expect("a buffer");
    let corners: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    // SAFETY: the buffer's own bytes, which no list names yet.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(buffer.bytes.as_ptr(), BUFFER_BYTE_COUNT as usize);
        assert!(bytes.iter().all(|byte| *byte == 0), "made zeroed");
        for (place, corner) in bytes.chunks_exact_mut(4).zip(corners) {
            place.copy_from_slice(&corner.to_le_bytes());
        }
    }
    let mut list = ListRecorder::new();
    list.record(Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
        first_triangle: 0,
        triangle_count: 1,
        is_opaque: true,
    })));
    list.record(Command::Ray(RayCommand::BuildBottomLevel {
        structure: structure.handle,
        triangles: buffer.address,
        geometry_count: 1,
        usage: StructureUsage::NONE,
        scratch: Scratch { address: buffer.address.offset_by(SCRATCH_AT), byte_count: BUFFER_BYTE_COUNT - SCRATCH_AT },
        refits: false,
    }));
    list.record(Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToQueue,
        after_stages: Stages::ACCELERATION_STRUCTURE,
        before_stages: Stages::ALL,
        visibility: Visibility::Device,
    }));
    // SAFETY: both were made above, are resident and are given back only after the commit.
    let committed = unsafe { library.commit(&[Work::Compute(list.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    // SAFETY: made above; the one list that names them is committed.
    unsafe {
        library.give_back(structure.handle.0);
        library.give_back(buffer.handle.0);
    }
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
}

/// The streamed textures through the library: a volume made as the layer makes one, its bytes
/// brought from a staging and read back the same, a view of it from its second level, and
/// everything given back.
#[test]
fn a_volume_is_made_filled_from_a_staging_and_viewed_from_a_level() {
    let _alone = alone();
    use graphics_layer_metal::streamed_texture::StreamedTextureDescription;
    use graphics_layer_metal::streamed_textures_of_the_layer::StreamedTextureMaker;

    const SLICES: u32 = 4;
    const SIDE_OF_THE_VOLUME: u32 = 8;
    const RGBA8_UNORM: u64 = 70;
    let row = SIDE_OF_THE_VOLUME * 4;
    let byte_count = (row * SIDE_OF_THE_VOLUME * SLICES) as usize;

    let library = NativeLibrary::linked();
    assert!(library.tile_measures().is_some_and(|(_, tile_byte_count)| tile_byte_count != 0));
    assert!(library.memory_of_the_device().is_some_and(|memory| memory.recommended_working_set != 0));
    let volume = library
        .texture(StreamedTextureDescription {
            pixel_format_metal_number: RGBA8_UNORM,
            width: SIDE_OF_THE_VOLUME,
            height: SIDE_OF_THE_VOLUME,
            mip_count: 2,
            layer_count: 1,
            depth: SLICES,
        })
        .expect("a volume");
    assert!(volume.tile_counts.iter().all(|count| *count == 0), "a volume is plain");
    let filled = library.staging(byte_count).expect("a staging");
    let read_back = library.staging(byte_count).expect("a second staging");
    let bytes: Vec<u8> = (0..byte_count).map(|byte| (byte * 7 + 3) as u8).collect();
    // SAFETY: the staging is writable for the bytes asked.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), filled.bytes.as_ptr(), byte_count) };
    let level = TextureLevel { texture: volume.handle, slice: 0, mip_level: 0 };
    let of = |buffer: BufferHandle| BoxBytes {
        bytes: BufferBytes { buffer, first_byte: 0 },
        row_byte_count: row,
        image_byte_count: row * SIDE_OF_THE_VOLUME,
    };
    let size = [SIDE_OF_THE_VOLUME, SIDE_OF_THE_VOLUME, SLICES];
    let mut list = ListRecorder::new();
    list.record(Command::CopyBufferToTexture { source: of(filled.buffer), size, target: level, target_origin: [0; 3] });
    list.record(Command::CopyTextureToBuffer { source: level, source_origin: [0; 3], size, target: of(read_back.buffer) });
    // SAFETY: every handle was made by the library just now and is resident.
    let commit = unsafe { library.commit(&[Work::Compute(list.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = commit else { panic!("{commit:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the second staging is readable for as many bytes, and the copy into it has run.
    let came_back = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr(), byte_count) };
    assert!(came_back == bytes, "the bytes of every slice, as they went in");

    let view = library.view_from(volume.handle, 1).expect("a view of a volume from its second level");
    assert_ne!(view.resource_id, 0);
    library.let_a_view_go(view.handle);
    library.let_a_staging_go(filled.buffer);
    library.let_a_staging_go(read_back.buffer);
    library.let_a_texture_go(volume.handle);
}

/// A level of blocks out of the game's pages: they break inside its first row of blocks, and its
/// parts lie in the buffer in turned order, at places that are whole blocks and no more.
#[test]
fn a_level_of_blocks_is_whole_when_its_boxes_break_inside_a_row() {
    let _alone = alone();
    use graphics_layer_metal::streamed_texture::StreamedTextureDescription;
    use graphics_layer_metal::streamed_textures_of_the_layer::StreamedTextureMaker;

    const BC7: u64 = 152;
    const SIDE: u32 = 64;
    const BLOCK: u32 = 16;
    const ROW: u32 = SIDE / 4 * BLOCK;
    const BYTE_COUNT: usize = (ROW * SIDE / 4) as usize;
    let library = NativeLibrary::linked();
    let texture = library
        .texture(StreamedTextureDescription {
            pixel_format_metal_number: BC7,
            width: SIDE,
            height: SIDE,
            mip_count: 1,
            layer_count: 1,
            depth: 1,
        })
        .expect("a texture");
    assert!(texture.tile_counts.iter().all(|count| *count == 0), "one so small is plain");
    let scattered = library.staging(2 * BYTE_COUNT).expect("a staging");
    let read_back = library.staging(BYTE_COUNT).expect("a second staging");
    let bytes: Vec<u8> = (0..BYTE_COUNT).map(|byte| (byte * 7 + byte / 251) as u8).collect();
    let level = TextureLevel { texture: texture.handle, slice: 0, mip_level: 0 };
    let rows_at = |buffer: BufferHandle, first_byte: usize, row_byte_count: u32, row_count: u32| BoxBytes {
        bytes: BufferBytes { buffer, first_byte: first_byte as u64 },
        row_byte_count,
        image_byte_count: row_byte_count * row_count,
    };
    let mut list = ListRecorder::new();
    // Where a part lies in the level and in the buffer, its blocks across and rows of blocks.
    for (from, there, across, down) in [(0, 0x1810, 3, 1), (3 * BLOCK, 0x1230, 13, 1), (ROW, 0x10, 16, 15)] {
        let row_byte_count = across * BLOCK;
        let part = &bytes[from as usize..(from + row_byte_count * down) as usize];
        // SAFETY: the staging is writable for twice the bytes of the level.
        unsafe { std::ptr::copy_nonoverlapping(part.as_ptr(), scattered.bytes.as_ptr().add(there), part.len()) };
        list.record(Command::CopyBufferToTexture {
            source: rows_at(scattered.buffer, there, row_byte_count, down),
            size: [across * 4, down * 4, 1],
            target: level,
            target_origin: [from % ROW / BLOCK * 4, from / ROW * 4, 0],
        });
    }
    list.record(Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToEncoder,
        after_stages: Stages::BLIT,
        before_stages: Stages::BLIT,
        visibility: Visibility::Device,
    }));
    list.record(Command::CopyTextureToBuffer {
        source: level,
        source_origin: [0; 3],
        size: [SIDE, SIDE, 1],
        target: rows_at(read_back.buffer, 0, ROW, SIDE / 4),
    });
    // SAFETY: every handle was made by the library just now and is resident.
    let commit = unsafe { library.commit(&[Work::Compute(list.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = commit else { panic!("{commit:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the second staging is readable for as many bytes, and the copy into it has run.
    let came_back = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr(), BYTE_COUNT) };
    assert!(came_back == bytes, "every block, as it went in");
    library.let_a_staging_go(scattered.buffer);
    library.let_a_staging_go(read_back.buffer);
    library.let_a_texture_go(texture.handle);
}

#[test]
fn a_texture_programs_write_is_made_with_an_id_and_none_of_a_description_that_writes_nothing() {
    let _alone = alone();
    use graphics_layer_metal::pixel_format::{ColourPixelFormat, TargetPixelFormat};
    use graphics_layer_metal::target_texture::{StorageMode, TargetTextureDescription, TargetTextureMaking, TextureUsage};
    use graphics_layer_metal::texture_view::ViewTextureType;

    let library = NativeLibrary::linked();
    let of_usage = |usage| TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(ColourPixelFormat::R16Unorm),
        texture_type: ViewTextureType::FlatArray,
        width: SIDE,
        height: SIDE,
        depth: 1,
        layer_count: 3,
        mip_count: 1,
        sample_count: 1,
        making: TargetTextureMaking {
            usage,
            storage_mode: StorageMode::Private,
        },
    };
    let made = library
        .texture_programs_write(&of_usage(TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE)))
        .expect("a texture of numbers of 16 bits in three layers");
    assert!(made.texture.0 != 0 && made.resource_id != 0);
    assert_eq!(library.texture_programs_write(&of_usage(TextureUsage::SHADER_READ)), None);
    // SAFETY: made above, named by no list.
    unsafe { library.give_back(made.texture.0) };
}

/// Three pieces committed timed: the GPU's clock stands in front of and behind each, in
/// order, given once; a commit that was not timed has none.
#[test]
fn a_timed_commit_gives_the_gpus_clock_around_each_piece_once() {
    let _alone = alone();
    let library = NativeLibrary::linked();
    let objects = unsafe { graphics_layer_test_library_objects() };
    let texture = TextureHandle(objects.texture);
    let works = || [cleared_to(texture, [1.0, 0.0, 0.0, 1.0]), copied(texture, objects.buffer, 0), cleared_to(texture, [0.0, 1.0, 0.0, 1.0])];
    let (timed, not_timed) = unsafe {
        library.make_resident(objects.texture);
        library.make_resident(objects.buffer);
        let timed = library.commit_timed_or_not(&works(), true, Duration::ZERO, 0).expect("committed");
        let not_timed = library.commit(&works()).expect("committed");
        library.give_back(objects.texture);
        library.give_back(objects.buffer);
        (timed.commit, not_timed.commit)
    };
    assert!(library.wait(not_timed, TIMEOUT));
    assert_eq!(library.progress().error, None);
    let TimesOfACommit::Given { ticks, ticks_a_second } = library.times_of_a_commit(timed, 3) else {
        panic!("no times of a timed commit that has run");
    };
    assert!(ticks_a_second != 0);
    assert_eq!(ticks.len(), 6);
    assert!(ticks.is_sorted(), "{ticks:?}");
    assert!(ticks[5] > ticks[0], "the GPU's clock went on while the pieces ran: {ticks:?}");
    assert_eq!(library.times_of_a_commit(timed, 3), TimesOfACommit::None, "given once");
    assert_eq!(library.times_of_a_commit(not_timed, 3), TimesOfACommit::None);
    let (slowest, time) = library.what_the_gpu_did().slowest_since_asked.expect("commits have run");
    assert!(time < TIMEOUT);
    // The tests beside this one commit to the same queue.
    let told_again = library.what_the_gpu_did().slowest_since_asked.map(|(commit, _)| commit);
    assert_ne!(told_again, Some(slowest), "told once");
}

/// A frame of the game is well over a hundred commits, and the driver keeps no more than 32 counter heaps for a
/// process. With `GRAPHICS_LAYER_TIME_INSIDE=all` this also times the commands inside the pieces.
#[test]
fn every_commit_of_a_whole_frame_is_timed() {
    const COMMITS_OF_A_FRAME: usize = 150;
    let _alone = alone();
    let library = NativeLibrary::linked();
    let objects = unsafe { graphics_layer_test_library_objects() };
    let texture = TextureHandle(objects.texture);
    let commits: Vec<u64> = unsafe {
        library.make_resident(objects.texture);
        library.make_resident(objects.buffer);
        let commits = (0..COMMITS_OF_A_FRAME)
            .map(|_| library.commit_timed_or_not(&[copied(texture, objects.buffer, 0)], true, Duration::ZERO, 0).expect("committed").commit)
            .collect();
        library.give_back(objects.texture);
        library.give_back(objects.buffer);
        commits
    };
    assert!(library.wait(commits[COMMITS_OF_A_FRAME - 1], TIMEOUT));
    assert_eq!(library.progress().error, None);
    for commit in commits {
        let times = library.times_of_a_commit(commit, 1);
        assert!(matches!(times, TimesOfACommit::Given { .. }), "commit {commit}: {times:?}");
    }
}
