//! Cases of `gpu_pass` about a program that reads a depth texture: a compute program that
//! declares a texture of numbers finds, through an entry of a table, a texture of a depth
//! format (or the stencil plane of one, seen as whole numbers), and what it reads is held
//! against the same plane copied out as bytes. For a depth of 16 bits, a depth of floats, and
//! both planes of a depth of floats with stencil; each once with numbers that went in as
//! bytes (every texel another value) and once with what a pass drew and cleared.
//!
//! What it decides (`docs/textures/texture-memory.md`, "Depth textures as textures of the layer",
//! steps 1 and 2): whether one texture serves a depth texture of the game that is drawn into
//! and read by programs. No header says a program declared for numbers may read a depth
//! format; the case is to be run with Metal's checking on.
//!
//! Exact: a float read is held bit for bit; a depth of 16 bits is read as a float between 0
//! and 1 and held by the number of 16 bits it rounds back to; stencil as the whole number.
use crate::copy_cases::{level, run_copies};
use crate::depth_plane_cases::{TEXEL_COUNT, any_bytes, any_depths, bytes_of, numbers_holding, whole_level_as_bytes};
use crate::gpu_host::{SeamsTestList, SeamsTestRun, SharedBuffer, TIMEOUT_MILLISECONDS, TestHost, compute_pipeline};
use crate::pass_host::{
    TEXTURE_DEPTH, TEXTURE_DEPTH_AND_STENCIL, TEXTURE_DEPTH_OF_16_BITS, TEXTURE_FLOATS, TEXTURE_NUMBERS_OF_8_BITS,
    TEXTURE_NUMBERS_OF_16_BITS, depth_and_stencil_target_viewed_in_other_formats, render_target, run_before_a_compute_list, texture,
};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, Paint, Scene, first_part_of, record_paint, strip};
use crate::picture::{BLACK, GREEN, SIDE, as_doubles};
use graphics_layer_metal::arguments::{Argument, ArgumentLayout, ArgumentTableIndex, ArgumentValue};
use graphics_layer_metal::heap::{HEAP_ENTRY_BYTE_COUNT, HeapEntry};
use graphics_layer_metal::list::{Barrier, BarrierScope, Command, ListRecorder, PipelineHandle, RecordedList, RenderStage};
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, DepthTarget, PassTargets, TextureHandle};
use graphics_layer_metal::stages::{Stages, Visibility};
use std::ffi::c_void;

unsafe extern "C" {
    fn graphics_layer_test_host_id_for_programs(host: *mut c_void, texture: u64, of_its_stencil_plane: bool) -> u64;
    fn graphics_layer_test_host_run_compute_list(host: *mut c_void, list: SeamsTestList, timeout_milliseconds: u32) -> SeamsTestRun;
}

/// One thread a texel writes what it reads to its word of the output: a float by its bits, a
/// whole number as it is. The texture is the one an entry of the table names. No loop.
const SHADER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct EntryOfFloats { ulong address; texture2d<float> numbers; ulong metadata; };
struct EntryOfWholeNumbers { ulong address; texture2d<uint> numbers; ulong metadata; };
struct Arguments { uint slot; uint side; device uint *output; };
kernel void read_floats(device const EntryOfFloats *entries [[buffer(0)]], constant Arguments &arguments [[buffer(2)]],
                        uint2 at [[thread_position_in_grid]]) {
    if (at.x >= arguments.side || at.y >= arguments.side) { return; }
    arguments.output[at.y * arguments.side + at.x] = as_type<uint>(entries[arguments.slot].numbers.read(at).r);
}
kernel void read_whole_numbers(device const EntryOfWholeNumbers *entries [[buffer(0)]], constant Arguments &arguments [[buffer(2)]],
                               uint2 at [[thread_position_in_grid]]) {
    if (at.x >= arguments.side || at.y >= arguments.side) { return; }
    arguments.output[at.y * arguments.side + at.x] = entries[arguments.slot].numbers.read(at).r;
}
"#;
/// `Arguments` of the shader as root parameters.
const ARGUMENTS: [Argument; 2] = [Argument::Constants { word_count: 2 }, Argument::Address];
const SLOT_COUNT: usize = 4;
const SLOT_OF_THE_TEXTURE: u32 = 2;
/// What the output holds where no thread wrote.
const NOT_WRITTEN: u32 = 0xEEEE_EEEE;

/// How the numbers a program reads of a plane are held against the plane's bytes.
#[derive(Clone, Copy)]
enum Read {
    /// The bits of the float are the plane's four bytes.
    Floats,
    /// A float between 0 and 1 that rounds back to the plane's number of 16 bits.
    DepthOf16Bits,
    /// The plane's byte.
    Stencil,
}

struct PlaneRead {
    what: &'static str,
    depth_format: u32,
    numbers_format: u32,
    texel_byte_count: u32,
    read: Read,
}

const PLANES: [PlaneRead; 4] = [
    PlaneRead {
        what: "a depth of 16 bits",
        depth_format: TEXTURE_DEPTH_OF_16_BITS,
        numbers_format: TEXTURE_NUMBERS_OF_16_BITS,
        texel_byte_count: 2,
        read: Read::DepthOf16Bits,
    },
    PlaneRead {
        what: "a depth of floats",
        depth_format: TEXTURE_DEPTH,
        numbers_format: TEXTURE_FLOATS,
        texel_byte_count: 4,
        read: Read::Floats,
    },
    PlaneRead {
        what: "the depth plane of a depth with stencil",
        depth_format: TEXTURE_DEPTH_AND_STENCIL,
        numbers_format: TEXTURE_FLOATS,
        texel_byte_count: 4,
        read: Read::Floats,
    },
    PlaneRead {
        what: "the stencil plane of a depth with stencil",
        depth_format: TEXTURE_DEPTH_AND_STENCIL,
        numbers_format: TEXTURE_NUMBERS_OF_8_BITS,
        texel_byte_count: 1,
        read: Read::Stencil,
    },
];

impl PlaneRead {
    fn has_stencil(&self) -> bool {
        self.depth_format == TEXTURE_DEPTH_AND_STENCIL
    }

    fn target(&self, host: &TestHost) -> TextureHandle {
        if self.has_stencil() {
            depth_and_stencil_target_viewed_in_other_formats(host)
        } else {
            render_target(host, self.depth_format, 0)
        }
    }

    /// The targets of a pass that draws into `depth`, and the pipeline made for them: with
    /// the scene's colour target where the format has a stencil plane, depth alone otherwise.
    fn targets_and_pipeline(&self, scene: &Scene, depth: TextureHandle, stencil_cleared_to: u32) -> (PassTargets, PipelineHandle) {
        let colour = ColourTarget {
            part: first_part_of(scene.colour),
            at_start: AtStart::Cleared(as_doubles(BLACK)),
            at_end: AtEnd::Stored,
        };
        let (colours, pipeline) = match self.depth_format {
            TEXTURE_DEPTH_OF_16_BITS => (vec![], scene.depth_of_16_bits_alone_pipeline),
            TEXTURE_DEPTH => (vec![], scene.depth_alone_pipeline),
            _ => (vec![Some(colour)], scene.plain_pipeline),
        };
        let targets = PassTargets {
            colours,
            depth: Some(DepthTarget {
                part: first_part_of(depth),
                depth_at_start: AtStart::Cleared(1.0),
                depth_at_end: AtEnd::Stored,
                stencil: self.has_stencil().then_some((AtStart::Cleared(stencil_cleared_to), AtEnd::Stored)),
            }),
            array_length: 0,
        };
        (targets, pipeline)
    }

    /// The first texel at which what the program read is not what the plane holds.
    fn first_difference(&self, read: &[u32], plane: &[u8]) -> Option<String> {
        let texels = plane.chunks_exact(self.texel_byte_count as usize);
        read.iter().zip(texels).enumerate().find_map(|(texel, (read, held))| {
            let equal = match self.read {
                Read::Floats => read.to_le_bytes() == held,
                Read::DepthOf16Bits => {
                    let (as_float, held) = (f32::from_bits(*read), u16::from_le_bytes([held[0], held[1]]));
                    (0.0..=1.0).contains(&as_float) && (as_float * 65535.0).round() as u16 == held
                }
                Read::Stencil => *read == u32::from(held[0]),
            };
            (!equal).then(|| format!("texel {texel}: the program read {read:#x}, the plane holds {held:x?}"))
        })
    }
}

/// What the cases share: the two programs, the table of entries and the output.
struct Reader {
    floats: PipelineHandle,
    whole_numbers: PipelineHandle,
    entries: SharedBuffer,
    output: SharedBuffer,
}

impl Reader {
    fn new(host: &TestHost) -> Self {
        Self {
            floats: compute_pipeline(host, SHADER_SOURCE, "read_floats"),
            whole_numbers: compute_pipeline(host, SHADER_SOURCE, "read_whole_numbers"),
            entries: host.buffer(SLOT_COUNT * HEAP_ENTRY_BYTE_COUNT).expect("inside the memory cap"),
            output: host.buffer(TEXEL_COUNT * 4).expect("inside the memory cap"),
        }
    }

    /// The list of one dispatch that reads `plane` of `depth` into the output, after
    /// `in_front` (the barrier a list behind a pass needs).
    fn list_reading(&mut self, host: &TestHost, plane: &PlaneRead, depth: TextureHandle, in_front: Option<Barrier>) -> RecordedList {
        let of_its_stencil_plane = matches!(plane.read, Read::Stencil);
        // SAFETY: a live host.
        let texture_id = unsafe { graphics_layer_test_host_id_for_programs(host.native(), depth.0, of_its_stencil_plane) };
        assert_ne!(texture_id, 0, "{}: the device gives an id a program finds it by", plane.what);
        let entry = HeapEntry {
            address: 0,
            texture_id,
            metadata: 0,
        };
        // SAFETY: the buffer has room for SLOT_COUNT entries and is page-aligned.
        unsafe {
            self.entries
                .contents
                .as_ptr()
                .cast::<HeapEntry>()
                .add(SLOT_OF_THE_TEXTURE as usize)
                .write(entry)
        };
        self.output.numbers::<u32>().fill(NOT_WRITTEN);

        let mut recorder = ListRecorder::new();
        if let Some(barrier) = in_front {
            recorder.record(Command::Barrier(barrier));
        }
        let layout = ArgumentLayout::of(&ARGUMENTS).unwrap();
        let (piece, offset) = recorder.upload(layout.byte_count()).expect("room in the list's upload bytes");
        let values = [
            ArgumentValue::Constants(&[SLOT_OF_THE_TEXTURE, SIDE]),
            ArgumentValue::Address(self.output.gpu_address),
        ];
        layout.write(&values, piece).unwrap();
        recorder.record(Command::SetComputePipeline(if of_its_stencil_plane {
            self.whole_numbers
        } else {
            self.floats
        }));
        recorder.record(Command::SetArgumentAddress {
            index: ArgumentTableIndex::ResourceHeap,
            address: self.entries.gpu_address,
        });
        recorder.record(Command::SetArgumentToUpload {
            index: ArgumentTableIndex::ArgumentBuffer,
            offset,
        });
        recorder.record(Command::Dispatch {
            threadgroup_counts: [SIDE / 8, SIDE / 8, 1],
            threads_per_threadgroup: [8, 8, 1],
        });
        recorder.finish()
    }

    fn read(&mut self) -> Vec<u32> {
        self.output.numbers::<u32>().to_vec()
    }
}

/// The plane of `depth` copied out as bytes, by a list of its own.
fn plane_as_bytes(host: &TestHost, plane: &PlaneRead, depth: TextureHandle) -> Vec<u8> {
    let numbers = texture(host, plane.numbers_format, 0, 1, false);
    run_copies(host, &[whole_level_as_bytes(level(depth, 0), level(numbers, 0))]).assert_ran_to_the_end();
    bytes_of(host, numbers, plane.texel_byte_count)
}

fn assert_read_as_held(plane: &PlaneRead, how_it_came: &str, read: &[u32], held: &[u8]) {
    assert!(
        !read.contains(&NOT_WRITTEN),
        "{}, {how_it_came}: a thread for every texel",
        plane.what
    );
    if let Some(difference) = plane.first_difference(read, held) {
        panic!("{}, {how_it_came}: {difference}", plane.what);
    }
}

/// Numbers go into the plane as bytes, every texel another value; a program declared for a
/// texture of numbers reads the depth texture; the plane is copied out as bytes; both agree.
pub fn a_program_declared_for_numbers_reads_a_plane_of_a_depth_texture(scene: &Scene) {
    let host = &scene.host;
    let mut reader = Reader::new(host);
    for (seed, plane) in PLANES.iter().enumerate() {
        let depth = plane.target(host);
        let written = match plane.read {
            Read::Floats => any_depths(seed + 5),
            Read::DepthOf16Bits | Read::Stencil => any_bytes(plane.texel_byte_count as usize, seed + 5),
        };
        let numbers = numbers_holding(host, plane.numbers_format, &written);
        run_copies(host, &[whole_level_as_bytes(level(numbers, 0), level(depth, 0))]).assert_ran_to_the_end();

        let list = reader.list_reading(host, plane, depth, None);
        // SAFETY: a live host and a list that outlives the call.
        unsafe { graphics_layer_test_host_run_compute_list(host.native(), SeamsTestList::crossing(&list), TIMEOUT_MILLISECONDS) }
            .assert_ran_to_the_end();
        let read = reader.read();
        let held = plane_as_bytes(host, plane, depth);
        assert!(held == written, "{}: the plane holds the bytes that went in", plane.what);
        assert_read_as_held(plane, "numbers that went in as bytes", &read, &held);
    }
}

/// A pass clears the planes and draws the left half nearer; the compute list behind it in the
/// same command buffer waits for the pass's fragment work and reads the texture the pass drew
/// into. What it reads is what the plane holds, copied out as bytes afterwards.
pub fn a_program_declared_for_numbers_reads_what_a_pass_drew_into_a_depth_texture(scene: &Scene) {
    let host = &scene.host;
    let mut reader = Reader::new(host);
    const STENCIL_CLEARED_TO: u32 = 0x5A;
    for plane in &PLANES {
        let depth = plane.target(host);
        let (targets, pipeline) = plane.targets_and_pipeline(scene, depth, STENCIL_CLEARED_TO);
        let mut pass = scene.pass_of_strips(&targets, pipeline, Some(scene.depth_less_and_written));
        let nearer = Paint {
            depth: 0.25,
            ..Paint::plain(GREEN)
        };
        record_paint(&mut pass, RenderStage::Vertex, &nearer);
        pass.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));

        let after_the_pass = Barrier {
            scope: BarrierScope::QueueToEncoder,
            after_stages: Stages::FRAGMENT,
            before_stages: Stages::DISPATCH,
            visibility: Visibility::Device,
        };
        let list = reader.list_reading(host, plane, depth, Some(after_the_pass));
        run_before_a_compute_list(host, &pass.finish(), &list).assert_ran_to_the_end();
        let read = reader.read();
        let held = plane_as_bytes(host, plane, depth);
        let texel = plane.texel_byte_count as usize;
        match plane.read {
            Read::Stencil => assert!(
                held.iter().all(|byte| u32::from(*byte) == STENCIL_CLEARED_TO),
                "the stencil plane holds what the pass cleared it to"
            ),
            Read::Floats | Read::DepthOf16Bits => assert!(
                held[..texel] != held[(SIDE as usize - 1) * texel..SIDE as usize * texel],
                "{}: the pass drew the left half nearer than it cleared the right",
                plane.what
            ),
        }
        assert_read_as_held(plane, "what a pass drew and cleared", &read, &held);
    }
}
