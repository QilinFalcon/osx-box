//! What the test host makes for render passes (`native/test_host_pass.h`): textures, render
//! pipelines, depth and stencil states, the run of a pass list, and the picture a colour
//! texture holds afterwards.
use crate::gpu_host::{ERROR_CAPACITY, SeamsTestList, SeamsTestRun, TIMEOUT_MILLISECONDS, TestHost, message_in};
use crate::picture::{PIXEL_COUNT, Picture, Pixel, SIDE};
use graphics_layer_metal::list::{PipelineHandle, RecordedList};
use graphics_layer_metal::render_pass::{DepthStencilDescription, DepthStencilStateHandle, TextureHandle};
use std::ffi::{CString, c_char, c_void};

/// Where the pipelines read their vertices: a binding after the three places of the arguments.
pub const VERTEX_BUFFER_BINDING: u32 = 6;
/// How many buffer bindings the vertex table of the test host has.
pub const VERTEX_TABLE_BUFFER_BINDING_COUNT: u32 = 8;
/// As `GRAPHICS_LAYER_TEST_FRAGMENT_TABLE_TEXTURE_BINDING_COUNT`; the tables of the other stages have none.
pub const FRAGMENT_TABLE_TEXTURE_BINDING_COUNT: u32 = 2;

pub const TEXTURE_COLOUR: u32 = 0;
pub const TEXTURE_DEPTH_AND_STENCIL: u32 = 1;
pub const TEXTURE_DEPTH: u32 = 2;
pub const TEXTURE_UNSIGNED_COLOUR: u32 = 3;
/// Sixteen bytes a pixel.
pub const TEXTURE_WIDE_UNSIGNED: u32 = 4;
/// BC3: sixteen bytes a block of four by four pixels. No render target.
pub const TEXTURE_BLOCKS: u32 = 5;
/// Depth without stencil, two bytes a pixel.
pub const TEXTURE_DEPTH_OF_16_BITS: u32 = 6;
/// One number of two bytes a pixel.
pub const TEXTURE_NUMBERS_OF_16_BITS: u32 = 7;
/// One float of four bytes a pixel.
pub const TEXTURE_FLOATS: u32 = 8;
/// One unsigned integer of one byte a pixel.
pub const TEXTURE_NUMBERS_OF_8_BITS: u32 = 9;

#[repr(C)]
struct SeamsTestTexture {
    format: u32,
    width: u32,
    height: u32,
    layer_count: u32,
    sample_count: u32,
    is_render_target: bool,
    is_not_read_by_shaders: bool,
    is_viewed_in_other_formats: bool,
}

#[repr(C)]
struct SeamsTestRenderPipeline {
    source: *const c_char,
    vertex_function: *const c_char,
    mesh_function: *const c_char,
    object_function: *const c_char,
    fragment_function: *const c_char,
    colour_target_count: u32,
    sample_count: u32,
    vertex_buffer_binding: u32,
    blending: u32,
    has_no_depth_target: bool,
    depth_target_has_no_stencil: bool,
    depth_target_is_of_16_bits: bool,
    first_colour_is_unsigned: bool,
    is_layered: bool,
    reads_no_vertex_buffer: bool,
}

/// How often the encoder of pass lists has called the host for the order of a pass.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassOrder {
    pub opened_count: u32,
    pub ended_count: u32,
    pub out_of_turn: bool,
}

/// What the encoder of pass lists says a list's pass is opened on.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescribedPass {
    pub list_status: u32,
    pub colour_target_count: u32,
    pub has_depth_target: bool,
    pub first_colour_is_the_texture: bool,
}

unsafe extern "C" {
    fn graphics_layer_test_host_describe_pass_list(host: *mut c_void, list: SeamsTestList, first_colour: u64) -> DescribedPass;
    fn graphics_layer_test_host_texture(host: *mut c_void, texture: *const SeamsTestTexture) -> u64;
    fn graphics_layer_test_host_read_colour(host: *mut c_void, texture: u64, layer: u32, pixels: *mut u8, pixel_byte_count: usize) -> bool;
    fn graphics_layer_test_host_read_wide_unsigned(host: *mut c_void, texture: u64, pixels: *mut u8, pixel_byte_count: usize) -> bool;
    fn graphics_layer_test_host_depth_stencil_state(host: *mut c_void, words: *const u64) -> u64;
    fn graphics_layer_test_host_render_pipeline(
        host: *mut c_void,
        pipeline: *const SeamsTestRenderPipeline,
        error: *mut c_char,
        error_capacity: usize,
    ) -> u64;
    fn graphics_layer_test_host_run_pass_list(host: *mut c_void, list: SeamsTestList, timeout_milliseconds: u32) -> SeamsTestRun;
    fn graphics_layer_test_host_run_compute_list_then_pass_list(
        host: *mut c_void,
        compute_list: SeamsTestList,
        pass_list: SeamsTestList,
        timeout_milliseconds: u32,
    ) -> SeamsTestRun;
    fn graphics_layer_test_host_run_pass_list_then_compute_list(
        host: *mut c_void,
        pass_list: SeamsTestList,
        compute_list: SeamsTestList,
        timeout_milliseconds: u32,
    ) -> SeamsTestRun;
    fn graphics_layer_test_host_run_two_pass_lists(
        host: *mut c_void,
        first: SeamsTestList,
        second: SeamsTestList,
        timeout_milliseconds: u32,
    ) -> SeamsTestRun;
    fn graphics_layer_test_host_sample_count(host: *mut c_void, place: u32) -> u64;
    fn graphics_layer_test_host_gpu_has_depth_bounds_test(host: *mut c_void) -> bool;
    fn graphics_layer_test_host_gpu_has_bc_textures(host: *mut c_void) -> bool;
    fn graphics_layer_test_host_say_the_gpu_has_no_depth_bounds_test(host: *mut c_void, says_so: bool);
    fn graphics_layer_test_host_pass_order(host: *mut c_void) -> PassOrder;
    fn graphics_layer_test_host_give_no_steps(host: *mut c_void, gives_none: bool);
    fn graphics_layer_test_host_cut_draw_count(host: *mut c_void) -> u32;
    fn graphics_layer_test_host_records_over_the_bound_count(host: *mut c_void) -> u32;
    fn graphics_layer_test_host_rows_above_the_watched_count(host: *mut c_void) -> u32;
    fn graphics_layer_test_host_resolve_colour(host: *mut c_void, multisampled: u64, resolved: u64, timeout_milliseconds: u32) -> SeamsTestRun;
}

/// A texture of the side of every target.
pub fn texture(host: &TestHost, format: u32, layer_count: u32, sample_count: u32, is_render_target: bool) -> TextureHandle {
    made(
        host,
        SeamsTestTexture {
            format,
            width: SIDE,
            height: SIDE,
            layer_count,
            sample_count,
            is_render_target,
            is_not_read_by_shaders: false,
            is_viewed_in_other_formats: false,
        },
    )
}

/// A colour target made without the usage that lets a shader read it.
pub fn colour_target_no_shader_reads(host: &TestHost) -> TextureHandle {
    made(
        host,
        SeamsTestTexture {
            format: TEXTURE_COLOUR,
            width: SIDE,
            height: SIDE,
            layer_count: 0,
            sample_count: 1,
            is_render_target: true,
            is_not_read_by_shaders: true,
            is_viewed_in_other_formats: false,
        },
    )
}

/// A target with depth and stencil that allows views of it in other formats, as a read of its
/// stencil needs one.
pub fn depth_and_stencil_target_viewed_in_other_formats(host: &TestHost) -> TextureHandle {
    made(
        host,
        SeamsTestTexture {
            format: TEXTURE_DEPTH_AND_STENCIL,
            width: SIDE,
            height: SIDE,
            layer_count: 0,
            sample_count: 1,
            is_render_target: true,
            is_not_read_by_shaders: false,
            is_viewed_in_other_formats: true,
        },
    )
}

fn made(host: &TestHost, description: SeamsTestTexture) -> TextureHandle {
    // SAFETY: a live host and a description that outlives the call.
    let handle = unsafe { graphics_layer_test_host_texture(host.native(), &description) };
    assert_ne!(handle, 0, "the texture is inside the memory cap and the device makes it");
    TextureHandle(handle)
}

pub fn render_target(host: &TestHost, format: u32, layer_count: u32) -> TextureHandle {
    texture(host, format, layer_count, 1, true)
}

pub enum Geometry {
    Vertices {
        function: &'static str,
        is_layered: bool,
    },
    /// A vertex function that reads no vertex buffer: it places its vertices by their numbers.
    VerticesByTheirNumbers {
        function: &'static str,
    },
    /// With an object function the pipeline has an object stage before its mesh stage.
    Mesh {
        function: &'static str,
        object_function: Option<&'static str>,
    },
}

/// The depth target a pipeline draws into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthOfPipeline {
    /// A `TEXTURE_DEPTH_AND_STENCIL`.
    WithStencil,
    /// A `TEXTURE_DEPTH`.
    WithoutStencil,
    /// A `TEXTURE_DEPTH_OF_16_BITS`.
    Of16BitsWithoutStencil,
    None,
}

/// A pipeline of the functions of `source`, for colour targets and a depth target.
pub struct PipelineDescription<'a> {
    pub source: &'a str,
    pub geometry: Geometry,
    pub fragment_function: &'a str,
    pub colour_target_count: u32,
    pub sample_count: u32,
    pub blending: Blending,
    pub depth_target: DepthOfPipeline,
    /// The first colour target is a `TEXTURE_UNSIGNED_COLOUR`.
    pub first_colour_is_unsigned: bool,
}

/// How a pipeline writes its first colour target (`GRAPHICS_LAYER_TEST_BLENDING_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blending {
    None = 0,
    /// The colour written is the fragment's times the blend colour.
    WithTheBlendColour = 1,
}

pub fn render_pipeline(host: &TestHost, pipeline: PipelineDescription) -> PipelineHandle {
    let terminated = |text: &str| CString::new(text).unwrap();
    let source = terminated(pipeline.source);
    let fragment_function = terminated(pipeline.fragment_function);
    let reads_no_vertex_buffer = matches!(pipeline.geometry, Geometry::VerticesByTheirNumbers { .. });
    let (vertex_function, mesh_function, object_function, is_layered) = match pipeline.geometry {
        Geometry::VerticesByTheirNumbers { function } => (Some(terminated(function)), None, None, false),
        Geometry::Vertices { function, is_layered } => (Some(terminated(function)), None, None, is_layered),
        Geometry::Mesh { function, object_function } => (None, Some(terminated(function)), object_function.map(terminated), false),
    };
    let name_or_null = |name: &Option<CString>| name.as_ref().map_or(std::ptr::null(), |name| name.as_ptr());
    let description = SeamsTestRenderPipeline {
        source: source.as_ptr(),
        vertex_function: name_or_null(&vertex_function),
        mesh_function: name_or_null(&mesh_function),
        object_function: name_or_null(&object_function),
        fragment_function: fragment_function.as_ptr(),
        colour_target_count: pipeline.colour_target_count,
        sample_count: pipeline.sample_count,
        vertex_buffer_binding: VERTEX_BUFFER_BINDING,
        blending: pipeline.blending as u32,
        has_no_depth_target: pipeline.depth_target == DepthOfPipeline::None,
        depth_target_has_no_stencil: matches!(
            pipeline.depth_target,
            DepthOfPipeline::WithoutStencil | DepthOfPipeline::Of16BitsWithoutStencil
        ),
        depth_target_is_of_16_bits: pipeline.depth_target == DepthOfPipeline::Of16BitsWithoutStencil,
        first_colour_is_unsigned: pipeline.first_colour_is_unsigned,
        is_layered,
        reads_no_vertex_buffer,
    };
    let mut error = [0 as c_char; ERROR_CAPACITY];
    // SAFETY: a live host, terminated strings that outlive the call, and room for the message.
    let handle = unsafe { graphics_layer_test_host_render_pipeline(host.native(), &description, error.as_mut_ptr(), error.len()) };
    assert_ne!(handle, 0, "the pipeline was not made: {}", message_in(&error));
    PipelineHandle(handle)
}

/// The state the layer's native code makes of `description`, as a recorder of lists has it made.
pub fn depth_stencil_state(host: &TestHost, description: &DepthStencilDescription) -> DepthStencilStateHandle {
    let words = description.words();
    // SAFETY: a live host and as many words as the native side reads.
    let handle = unsafe { graphics_layer_test_host_depth_stencil_state(host.native(), words.as_ptr()) };
    DepthStencilStateHandle(std::num::NonZeroU64::new(handle).expect("the device makes the state"))
}

pub fn run(host: &TestHost, list: &RecordedList) -> SeamsTestRun {
    // SAFETY: a live host and a list that outlives the call.
    unsafe { graphics_layer_test_host_run_pass_list(host.native(), SeamsTestList::crossing(list), TIMEOUT_MILLISECONDS) }
}

/// Runs a pass and then a compute list in one command buffer. Nothing of the host orders the
/// two: the compute list says with a barrier what of the pass it waits for.
pub fn run_before_a_compute_list(host: &TestHost, pass_list: &RecordedList, compute_list: &RecordedList) -> SeamsTestRun {
    // SAFETY: a live host and two lists that outlive the call.
    unsafe {
        graphics_layer_test_host_run_pass_list_then_compute_list(
            host.native(),
            SeamsTestList::crossing(pass_list),
            SeamsTestList::crossing(compute_list),
            TIMEOUT_MILLISECONDS,
        )
    }
}

/// Runs a compute list and then a pass in one command buffer, the pass after the dispatches in
/// the host's order.
pub fn run_after_a_compute_list(host: &TestHost, compute_list: &RecordedList, pass_list: &RecordedList) -> SeamsTestRun {
    // SAFETY: a live host and two lists that outlive the call.
    unsafe {
        graphics_layer_test_host_run_compute_list_then_pass_list(
            host.native(),
            SeamsTestList::crossing(compute_list),
            SeamsTestList::crossing(pass_list),
            TIMEOUT_MILLISECONDS,
        )
    }
}

/// Runs two passes in one command buffer.
pub fn run_two(host: &TestHost, first: &RecordedList, second: &RecordedList) -> SeamsTestRun {
    // SAFETY: a live host and two lists that outlive the call.
    unsafe {
        graphics_layer_test_host_run_two_pass_lists(
            host.native(),
            SeamsTestList::crossing(first),
            SeamsTestList::crossing(second),
            TIMEOUT_MILLISECONDS,
        )
    }
}

/// What the host's counts of samples hold at `place`.
pub fn sample_count(host: &TestHost, place: u32) -> u64 {
    assert!(place < graphics_layer_metal::render_pass::SAMPLE_COUNT_PLACES);
    // SAFETY: a live host and a place its counts have.
    unsafe { graphics_layer_test_host_sample_count(host.native(), place) }
}

/// The targets of a list's pass as the encoder describes them; nothing is encoded.
pub fn describe(host: &TestHost, list: &RecordedList, first_colour: TextureHandle) -> DescribedPass {
    // SAFETY: a live host and a list that outlives the call.
    unsafe { graphics_layer_test_host_describe_pass_list(host.native(), SeamsTestList::crossing(list), first_colour.0) }
}

pub fn gpu_has_bc_textures(host: &TestHost) -> bool {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_gpu_has_bc_textures(host.native()) }
}

pub fn gpu_has_depth_bounds_test(host: &TestHost) -> bool {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_gpu_has_depth_bounds_test(host.native()) }
}

/// Makes the host tell the encoder that its GPU has no depth bounds test, or the truth again.
pub fn say_the_gpu_has_no_depth_bounds_test(host: &TestHost, says_so: bool) {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_say_the_gpu_has_no_depth_bounds_test(host.native(), says_so) }
}

/// Makes the host give the encoder no steps for a pass, or its steps again.
pub fn give_no_steps(host: &TestHost, gives_none: bool) {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_give_no_steps(host.native(), gives_none) }
}

/// How many draws the kernels of the host's steps have cut, in everything the GPU has run.
pub fn cut_draw_count(host: &TestHost) -> u32 {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_cut_draw_count(host.native()) }
}

/// How many records the kernels of the host's steps have copied as zeros, in everything the
/// GPU has run.
pub fn rows_above_the_watched_count(host: &TestHost) -> u32 {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_rows_above_the_watched_count(host.native()) }
}

pub fn records_over_the_bound_count(host: &TestHost) -> u32 {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_records_over_the_bound_count(host.native()) }
}

pub fn pass_order(host: &TestHost) -> PassOrder {
    // SAFETY: a live host.
    unsafe { graphics_layer_test_host_pass_order(host.native()) }
}

/// Resolves a multisampled colour texture into one that is not, by the host's own pass.
pub fn resolve(host: &TestHost, multisampled: TextureHandle, resolved: TextureHandle) {
    // SAFETY: a live host.
    let run = unsafe { graphics_layer_test_host_resolve_colour(host.native(), multisampled.0, resolved.0, TIMEOUT_MILLISECONDS) };
    run.assert_ran_to_the_end();
}

pub fn picture_in(host: &TestHost, colour: TextureHandle, layer: u32) -> Picture {
    let mut bytes = vec![0u8; PIXEL_COUNT * size_of::<Pixel>()];
    // SAFETY: a live host and room for the pixels of one layer.
    let read = unsafe { graphics_layer_test_host_read_colour(host.native(), colour.0, layer, bytes.as_mut_ptr(), bytes.len()) };
    assert!(read, "a colour texture of the test with that layer");
    Picture {
        pixels: bytes.as_chunks::<4>().0.to_vec(),
    }
}

/// The pixels of a texture of `TEXTURE_WIDE_UNSIGNED`, rows from the top: four unsigned
/// integers each.
pub fn wide_pixels_in(host: &TestHost, wide: TextureHandle) -> Vec<[u32; 4]> {
    let mut bytes = vec![0u8; PIXEL_COUNT * size_of::<[u32; 4]>()];
    // SAFETY: a live host and room for the pixels of the texture.
    let read = unsafe { graphics_layer_test_host_read_wide_unsigned(host.native(), wide.0, bytes.as_mut_ptr(), bytes.len()) };
    assert!(read, "a wide texture of the test with one layer");
    bytes
        .as_chunks::<16>()
        .0
        .iter()
        .map(|pixel| std::array::from_fn(|channel| u32::from_ne_bytes(*pixel[channel * 4..].first_chunk().expect("four bytes"))))
        .collect()
}

pub fn assert_picture(host: &TestHost, colour: TextureHandle, layer: u32, expected: &Picture, what: &str) {
    let found = picture_in(host, colour, layer);
    assert!(
        found == *expected,
        "{what}: the target holds\n{}\nand not\n{}",
        found.drawn(),
        expected.drawn()
    );
}
