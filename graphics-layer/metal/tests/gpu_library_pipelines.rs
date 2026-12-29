//! Pipelines made by the layer's native library from the bytes of Metal libraries, each seen
//! by what one dispatch or one draw with it leaves. No program here loops over more than three.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer_metal::Address;
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{BoxBytes, BufferBytes, BufferHandle, Command, ListRecorder, TextureLevel};
use graphics_layer_metal::native_library::{Committed, NativeLibrary, SharedBuffer, Work};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::pipeline_description::{
    Blending, EmulatedGeometry, FunctionInALibrary, GeometryStages, PipelineColour, PipelineMaker, RenderPipelineDescription, VertexAttribute,
};
use graphics_layer_metal::render_pass::{
    AtEnd, AtStart, ColourTarget, PassCommand, PassTargets, PrimitiveType, TextureHandle, TexturePart,
};
use std::path::Path;
use std::process::Command as Process;
use std::sync::OnceLock;
use std::time::Duration;

const SIDE: u32 = 4;
const ROW_BYTE_COUNT: u32 = 256;
const BUFFER_BYTE_COUNT: u64 = 4096;
const TIMEOUT: Duration = Duration::from_secs(2);
/// `MTLPixelFormatRGBA8Unorm`, the format of the test host's texture.
const RGBA8_UNORM: u64 = 70;
const ALL_CHANNELS: u64 = 15;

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

/// The bytes of a Metal library, as the shader converter would give them.
fn built(source: &str) -> Vec<u8> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pipeline_cases").join(source);
    let library = Path::new(env!("CARGO_TARGET_TMPDIR")).join(source.with_extension("metallib").file_name().unwrap());
    let status = Process::new("xcrun").arg("metal").arg(&source).arg("-o").arg(&library).status().expect("the Metal compiler");
    assert!(status.success(), "{source:?}");
    std::fs::read(library).unwrap()
}

fn programs() -> &'static [u8] {
    static PROGRAMS: OnceLock<Vec<u8>> = OnceLock::new();
    PROGRAMS.get_or_init(|| built("programs.metal"))
}

fn program(name: &std::ffi::CStr) -> FunctionInALibrary<'_> {
    FunctionInALibrary { library: programs(), name }
}

fn library() -> NativeLibrary {
    NativeLibrary::linked()
}

fn opaque() -> PipelineColour {
    PipelineColour { pixel_format: RGBA8_UNORM, blending: None, write_mask: ALL_CHANNELS }
}

fn drawn_by(geometry: GeometryStages<'_>, colour: PipelineColour) -> RenderPipelineDescription<'_> {
    let mut colours = [None; 8];
    colours[0] = Some(colour);
    RenderPipelineDescription {
        geometry,
        fragment: Some(program(c"colour_of_the_corner")),
        colours,
        raster_sample_count: 1,
        alpha_to_coverage: false,
    }
}

fn run(library: &NativeLibrary, works: &[Work]) {
    // SAFETY: the callers name only live, resident objects made by the library or made resident.
    let committed = unsafe { library.commit(works) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
}

/// The first texel after `draw` over a target cleared to a fifth of red.
fn texel_after(library: &NativeLibrary, draw: impl FnOnce(&mut PassListRecorder)) -> [u8; 4] {
    // SAFETY: two new objects, held for this test.
    let objects = unsafe { graphics_layer_test_library_objects() };
    // SAFETY: both are live.
    unsafe {
        library.make_resident(objects.texture);
        library.make_resident(objects.buffer);
    }
    let texture = TextureHandle(objects.texture);
    let mut pass = PassListRecorder::new(&PassTargets {
        colours: vec![Some(ColourTarget {
            part: TexturePart { texture, mip_level: 0, layer: 0 },
            at_start: AtStart::Cleared([0.2, 0.0, 0.0, 1.0]),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    });
    draw(&mut pass);
    let mut copy = ListRecorder::new();
    copy.record(Command::CopyTextureToBuffer {
        source: TextureLevel { texture, slice: 0, mip_level: 0 },
        source_origin: [0; 3],
        size: [SIDE, SIDE, 1],
        target: BoxBytes {
            bytes: BufferBytes { buffer: BufferHandle(objects.buffer), first_byte: 0 },
            row_byte_count: ROW_BYTE_COUNT,
            image_byte_count: ROW_BYTE_COUNT * SIDE,
        },
    });
    run(library, &[Work::Pass(pass.finish()), Work::Compute(copy.finish())]);
    // SAFETY: the buffer's own bytes; the copy into them has run.
    let texel = unsafe { objects.bytes.cast::<[u8; 4]>().read_volatile() };
    // SAFETY: the lists that name them have run.
    unsafe {
        library.give_back(objects.texture);
        library.give_back(objects.buffer);
    }
    texel
}

fn buffer_with<T: Copy>(library: &NativeLibrary, values: &[T]) -> SharedBuffer {
    let buffer = library.make_shared_buffer(BUFFER_BYTE_COUNT).expect("a buffer");
    assert!(size_of_val(values) as u64 <= BUFFER_BYTE_COUNT);
    // SAFETY: room for the values, in memory no list names yet.
    unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), buffer.bytes.as_ptr().cast(), values.len()) };
    buffer
}

#[test]
fn a_compute_pipeline_runs_its_program() {
    let library = library();
    let pipeline = library.make_compute_pipeline(program(c"numbers"), [8, 1, 1]).expect("a pipeline");
    let buffer = buffer_with::<u32>(&library, &[]);
    let mut list = ListRecorder::new();
    list.record(Command::SetComputePipeline(pipeline));
    list.record(Command::SetArgumentAddress { index: ArgumentTableIndex::ArgumentBuffer, address: buffer.address });
    list.record(Command::Dispatch { threadgroup_counts: [1, 1, 1], threads_per_threadgroup: [8, 1, 1] });
    run(&library, &[Work::Compute(list.finish())]);
    // SAFETY: the buffer's own bytes; the dispatch has run.
    let numbers = unsafe { buffer.bytes.cast::<[u32; 9]>().read_volatile() };
    assert_eq!(numbers, [1, 4, 7, 10, 13, 16, 19, 22, 0]);
    library.let_a_pipeline_go(pipeline);
}

/// Attributes from a buffer whose stride only the draw says, and a colour added to the target.
#[test]
fn a_vertex_stage_reads_its_attributes_and_the_target_is_blended() {
    const FLOAT2: u64 = 29;
    const FLOAT4: u64 = 31;
    const TRIANGLES: u64 = 3;
    const ONCE_A_VERTEX: u64 = 1;
    const ONE: u64 = 1;
    const ADD: u64 = 0;
    const BINDING: u32 = 7;
    let library = library();
    let attribute = |attribute, format, offset| VertexAttribute {
        attribute,
        format,
        offset,
        buffer_binding: BINDING.into(),
        step_function: ONCE_A_VERTEX,
        step_rate: 1,
    };
    let attributes = [attribute(11, FLOAT2, 0), attribute(12, FLOAT4, 8)];
    let geometry = GeometryStages::Vertex { program: program(c"corner_of_buffers"), attributes: &attributes, topology: TRIANGLES };
    let added = Blending { colour: [ONE, ONE, ADD], alpha: [ONE, ONE, ADD] };
    let made = library.make_render_pipeline(&drawn_by(geometry, PipelineColour { blending: Some(added), ..opaque() })).expect("a pipeline");
    assert_eq!(made.most_threads_per_object_threadgroup, 0);
    // Position, colour, and two words no attribute names.
    let corner = |x: f32, y: f32| [x, y, 0.4, 0.2, 0.0, 0.0, 9.0, 9.0];
    let buffer = buffer_with(&library, &[corner(-1.0, -1.0), corner(3.0, -1.0), corner(-1.0, 3.0)]);
    let texel = texel_after(&library, |pass| {
        pass.record(PassCommand::SetPipeline(made.handle));
        pass.record(PassCommand::SetVertexBuffer { binding: BINDING, address: Address::known(buffer.address), stride: 32 });
        pass.record(PassCommand::Draw {
            primitive: PrimitiveType::Triangle,
            first_vertex: 0,
            vertex_count: 3,
            instance_count: 1,
            first_instance: 0,
        });
    });
    assert_eq!(texel, [153, 51, 0, 255]);
    library.let_a_pipeline_go(made.handle);
}

#[test]
fn a_mesh_stage_draws_without_an_object_stage() {
    let library = library();
    let geometry = GeometryStages::Mesh { program: program(c"covering_triangle"), threads_per_threadgroup: [3, 1, 1] };
    let made = library.make_render_pipeline(&drawn_by(geometry, opaque())).expect("a pipeline");
    let texel = texel_after(&library, |pass| {
        pass.record(PassCommand::SetPipeline(made.handle));
        pass.record_render(Command::DrawMeshThreadgroups {
            threadgroup_counts: [1, 1, 1],
            threads_per_object_threadgroup: [1, 1, 1],
            threads_per_mesh_threadgroup: [3, 1, 1],
        });
    });
    assert_eq!(texel, [0, 0, 255, 255]);
    library.let_a_pipeline_go(made.handle);
}

/// The converter's emulation: both stages get the constants, and the object stage calls the
/// function of the other library.
#[test]
fn an_emulated_geometry_stage_has_its_constants_and_its_fetch() {
    let library = library();
    let fetch = built("fetch.metal");
    let geometry = GeometryStages::Emulated(EmulatedGeometry {
        object: program(c"emulated_object"),
        fetch_of_a_vertex: Some(FunctionInALibrary { library: &fetch, name: c"irconverter_stage_in_shader" }),
        mesh: program(c"emulated_mesh"),
        vertex_output_byte_count: 48,
    });
    let made = library.make_render_pipeline(&drawn_by(geometry, opaque())).expect("a pipeline");
    assert!(made.most_threads_per_object_threadgroup > 0);
    let texel = texel_after(&library, |pass| {
        pass.record(PassCommand::SetPipeline(made.handle));
        pass.record_render(Command::DrawMeshThreadgroups {
            threadgroup_counts: [1, 1, 1],
            threads_per_object_threadgroup: [1, 1, 1],
            threads_per_mesh_threadgroup: [3, 1, 1],
        });
    });
    assert_eq!(texel, [48, 48, 0, 255]);
    library.let_a_pipeline_go(made.handle);
}

#[test]
fn what_cannot_be_made_says_why() {
    let library = library();
    let refused = library.make_compute_pipeline(FunctionInALibrary { library: b"no library", name: c"numbers" }, [8, 1, 1]);
    assert!(refused.as_ref().is_err_and(|why| !why.0.is_empty()), "{refused:?}");
}

#[test]
fn a_pipeline_that_was_built_once_is_found_again() {
    let library = library();
    let folder = std::env::temp_dir().join(format!("finished-code-{}", std::process::id()));
    let code = library.keep_finished_code_in(&folder).expect("a folder");
    let make = || library.make_compute_pipeline(program(c"numbers"), [16, 1, 1]).expect("a pipeline");
    library.let_a_pipeline_go(make());
    let built = library.write_finished_code();
    library.let_a_pipeline_go(make());
    let after_the_second = library.write_finished_code();
    let opened_again = library.keep_finished_code_in(&folder);
    library.let_a_pipeline_go(make());
    let after_opening = library.write_finished_code();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(built > Some(0));
    assert_eq!((after_the_second, after_opening), (built, built));
    assert_eq!(opened_again, Some(code));
}
