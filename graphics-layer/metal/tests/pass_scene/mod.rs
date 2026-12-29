//! What the cases of `gpu_pass` share: the shaders, the pipelines and states made of them, the
//! targets, the buffers with a few rectangles, and the words every case records alike.
use crate::gpu_host::{SharedBuffer, TestHost, record_writer_pipeline};
use crate::pass_host::{
    Blending, DepthOfPipeline, Geometry, PipelineDescription, TEXTURE_COLOUR, TEXTURE_DEPTH_AND_STENCIL, VERTEX_BUFFER_BINDING, depth_and_stencil_target_viewed_in_other_formats, depth_stencil_state, render_pipeline,
    render_target, texture,
};
use crate::picture::{BLACK, LEFT_HALF, Pixel, RIGHT_HALF, SIDE, TOP_HALF, WHOLE, as_doubles, as_floats};
use graphics_layer_metal::arguments::{Argument, ArgumentLayout, ArgumentTableIndex, ArgumentValue};
use graphics_layer_metal::list::{Command, PipelineHandle, RenderStage};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{
    AtEnd, AtStart, ColourTarget, CompareFunction, CullMode, DepthClip, DepthStencilDescription, DepthStencilStateHandle, DepthTarget,
    FillMode, FixedState, IndexBuffer, IndexType, PassCommand, PassTargets, PrimitiveType, StencilFace, StencilOperation, TextureHandle,
    TexturePart, Winding,
};
use graphics_layer_metal::{Address, GpuAddress};

pub const LAYER_COUNT: u32 = 3;

/// Every draw places a rectangle, moved by `offset`, at one depth and in one colour. A mesh
/// threadgroup places a square block, the threadgroups side by side from the top left corner.
/// No loop anywhere.
const SHADER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Paint { float4 colour; float2 offset; float depth; uint unused; };
struct Rasterized { float4 position [[position]]; float4 colour; };
struct RasterizedInLayer { float4 position [[position]]; float4 colour; uint layer [[render_target_array_index]]; };
struct Corner { float2 position [[attribute(0)]]; };

vertex Rasterized place(Corner corner [[stage_in]], constant Paint &paint [[buffer(2)]]) {
    return { float4(corner.position + paint.offset, paint.depth, 1.0), paint.colour };
}

vertex RasterizedInLayer place_in_the_layer_of_the_instance(Corner corner [[stage_in]], constant Paint &paint [[buffer(2)]],
                                                             uint instance [[instance_id]]) {
    return { float4(corner.position + paint.offset, paint.depth, 1.0), paint.colour, instance };
}

// Two draws of one pass, the second of which reads in its vertex stage what the vertex stage of
// the first wrote: where to move its rectangle.
struct Note { float2 offset; };
struct PaintAndNote { Paint paint; device Note *note; };

vertex Rasterized place_and_note_the_offset(Corner corner [[stage_in]], constant PaintAndNote &arguments [[buffer(2)]]) {
    arguments.note->offset = arguments.paint.offset;
    return { float4(corner.position, arguments.paint.depth, 1.0), arguments.paint.colour };
}

vertex Rasterized place_by_the_noted_offset(Corner corner [[stage_in]], constant PaintAndNote &arguments [[buffer(2)]]) {
    return { float4(corner.position + arguments.note->offset, arguments.paint.depth, 1.0), arguments.paint.colour };
}

fragment float4 paint_it(Rasterized rasterized [[stage_in]]) { return rasterized.colour; }

// The colour in the even columns of the target; the fragments of the others are discarded.
fragment float4 paint_the_even_columns(Rasterized rasterized [[stage_in]]) {
    if (uint(rasterized.position.x) & 1) discard_fragment();
    return rasterized.colour;
}

// The pixel a texture holds where the fragment is.
fragment float4 show_the_texture(Rasterized rasterized [[stage_in]], texture2d<float> shown [[texture(0)]]) {
    return shown.read(uint2(rasterized.position.xy));
}

// For a pipeline without a colour target.
fragment void paint_nothing() {}

// The colour as the four bytes of a pixel, into a target of unsigned integers.
fragment uint4 paint_it_in_integers(Rasterized rasterized [[stage_in]]) { return uint4(rasterized.colour * 255.0 + 0.5); }

// The colour into the first target, its opposite into the second.
struct TwoColours { float4 first [[color(0)]]; float4 second [[color(1)]]; };
fragment TwoColours paint_it_and_its_opposite(Rasterized rasterized [[stage_in]]) {
    return { rasterized.colour, float4(1.0 - rasterized.colour.rgb, 1.0) };
}

using Block = mesh<Rasterized, void, 4, 2, topology::triangle>;
static void set_block(Block block, float left, float side, constant Paint &paint) {
    float top = 1.0 + paint.offset.y;
    block.set_primitive_count(2);
    block.set_vertex(0, Rasterized{ float4(left, top, paint.depth, 1.0), paint.colour });
    block.set_vertex(1, Rasterized{ float4(left + side, top, paint.depth, 1.0), paint.colour });
    block.set_vertex(2, Rasterized{ float4(left, top - side, paint.depth, 1.0), paint.colour });
    block.set_vertex(3, Rasterized{ float4(left + side, top - side, paint.depth, 1.0), paint.colour });
    block.set_index(0, 0); block.set_index(1, 1); block.set_index(2, 2);
    block.set_index(3, 2); block.set_index(4, 1); block.set_index(5, 3);
}

// A block a quarter of the target wide and high.
[[mesh]] void block_of_the_threadgroup(Block block, constant Paint &paint [[buffer(2)]],
                                       uint3 place_in_grid [[threadgroup_position_in_grid]]) {
    set_block(block, -1.0 + 0.5 * float(place_in_grid.x) + paint.offset.x, 0.5, paint);
}

// A pipeline with an object stage, as the host makes of a geometry program: the object stage
// reads the numbers of the draw at buffer 4, both stages read sizes at buffer 5. The layouts
// are this test's.
struct BlocksOfTheDraw { uint first_block; uint block_count; };
struct BlockSizes { float side; };
struct Handed { float left; };

[[object]] void hand_on_the_draw(object_data Handed &handed [[payload]], mesh_grid_properties grid,
                                 constant BlocksOfTheDraw &draw [[buffer(4)]], constant BlockSizes &sizes [[buffer(5)]]) {
    handed.left = -1.0 + sizes.side * float(draw.first_block);
    grid.set_threadgroups_per_grid(uint3(draw.block_count, 1, 1));
}

[[mesh]] void block_of_the_object(Block block, const object_data Handed &handed [[payload]], constant Paint &paint [[buffer(2)]],
                                  constant BlockSizes &sizes [[buffer(5)]], uint3 place_in_grid [[threadgroup_position_in_grid]]) {
    set_block(block, handed.left + sizes.side * float(place_in_grid.x), sizes.side, paint);
}

// A pipeline as the translation makes of a vertex program that reads a vertex buffer and a
// program that completes rectangles given by three corners. The object stage fetches the
// corners itself: the numbers of the draw at buffer 4, the kind and the start of the indices
// at buffer 5, and at buffer 6 for every vertex buffer slot its address, byte count and stride
// (this stage reads slot 1). The layouts are the translation's
// (seams, translation/stages_that_complete_rectangles.rs); one rectangle an object threadgroup.
struct VertexBufferOfTheTable { const device packed_float2 *corners; uint byte_count; uint stride; };
struct VertexBuffersOfTheDraw { VertexBufferOfTheTable slots[31]; };
struct NumbersOfTheDraw { uint count; uint instance_count; uint first; int base_vertex_of_indices; uint unused; };
struct ToldOfTheDraw {
    ushort index_type; uchar topology; uchar threads_per_patch;
    ushort most_primitives; ushort corners_per_object_threadgroup; ushort primitives_per_mesh_threadgroup;
    ushort runs_of_the_mesh_stage; ushort patches; ushort control_points;
    const device ushort *indices;
};
struct CornersOfARectangle { packed_float2 corners[3]; };
constant float2 OUTSIDE_THE_TARGET = float2(4.0, 4.0);

static float2 corner_fetched(uint corner, constant NumbersOfTheDraw &draw, constant ToldOfTheDraw &told,
                             constant VertexBuffersOfTheDraw &buffers) {
    uint number = draw.first + corner;
    if (told.index_type == 1) number = uint(int(told.indices[number]) + draw.base_vertex_of_indices);
    VertexBufferOfTheTable read = buffers.slots[1];
    uint at = number * read.stride;
    bool inside = corner < draw.count && at + 8 <= read.byte_count;
    return inside ? float2(read.corners[at / 8]) : OUTSIDE_THE_TARGET;
}

[[object]] void corners_of_a_rectangle(object_data CornersOfARectangle &handed [[payload]], mesh_grid_properties grid,
                                       constant NumbersOfTheDraw &draw [[buffer(4)]], constant ToldOfTheDraw &told [[buffer(5)]],
                                       constant VertexBuffersOfTheDraw &buffers [[buffer(6)]],
                                       uint3 place_in_grid [[threadgroup_position_in_grid]]) {
    uint first_corner = place_in_grid.x * 3;
    handed.corners[0] = corner_fetched(first_corner, draw, told, buffers);
    handed.corners[1] = corner_fetched(first_corner + 1, draw, told, buffers);
    handed.corners[2] = corner_fetched(first_corner + 2, draw, told, buffers);
    grid.set_threadgroups_per_grid(uint3(1, 1, 1));
}

// The fourth corner continues the three in a straight line: first + third - second.
[[mesh]] void rectangle_of_three_corners(Block block, const object_data CornersOfARectangle &handed [[payload]],
                                         constant Paint &paint [[buffer(2)]]) {
    float2 first = handed.corners[0], second = handed.corners[1], third = handed.corners[2];
    float2 fourth = first + third - second;
    block.set_primitive_count(2);
    block.set_vertex(0, Rasterized{ float4(first, paint.depth, 1.0), paint.colour });
    block.set_vertex(1, Rasterized{ float4(second, paint.depth, 1.0), paint.colour });
    block.set_vertex(2, Rasterized{ float4(third, paint.depth, 1.0), paint.colour });
    block.set_vertex(3, Rasterized{ float4(fourth, paint.depth, 1.0), paint.colour });
    block.set_index(0, 0); block.set_index(1, 1); block.set_index(2, 2);
    block.set_index(3, 0); block.set_index(4, 2); block.set_index(5, 3);
}
"#;

/// `Paint` of the shaders as root parameters: eight constant words.
const PAINT_ARGUMENTS: [Argument; 1] = [Argument::Constants { word_count: 8 }];
/// `PaintAndNote` of the shaders: `Paint`, then the address of the note.
const PAINT_AND_NOTE_ARGUMENTS: [Argument; 2] = [Argument::Constants { word_count: 8 }, Argument::Address];
/// How many samples a pixel of the multisampled targets has.
pub const SAMPLE_COUNT: u32 = 4;

/// The numbers of the vertices in `narrow_vertices`, eight bytes a vertex.
pub const FIRST_VERTEX_OF_THE_LEFT_HALF: u32 = 0;
pub const FIRST_VERTEX_OF_THE_WHOLE: u32 = 4;
pub const STRIP_VERTEX_COUNT: u32 = 4;
/// After the two strips: one line through the middles of the pixels of `ROW_OF_THE_LINE`, from
/// beyond the left edge to beyond the right edge, so that it covers the whole row beyond doubt.
pub const FIRST_VERTEX_OF_THE_LINE: u32 = 8;
pub const LINE_VERTEX_COUNT: u32 = 2;
pub const ROW_OF_THE_LINE: u32 = 3;
const BEYOND_AN_EDGE: f32 = 1.25;
pub const NARROW_STRIDE: u32 = 8;
/// `wide_vertices` holds the top half with two more floats after every corner.
pub const WIDE_STRIDE: u32 = 16;
/// A corner's position that would be read if the stride were not honoured.
pub const BETWEEN_WIDE_VERTICES: f32 = 99.0;
/// Two triangles out of the four corners of a strip.
pub const STRIP_AS_TRIANGLES: [u16; 6] = [0, 1, 2, 2, 1, 3];
/// The indices in `wide_indices` are the same, each this much higher: more than sixteen bits
/// hold, so a draw has to take this much off again as its base vertex.
pub const WIDE_INDEX_START: u32 = 70_000;

/// Where the records stand in `records`, in 32-bit words: `MTLDrawPrimitivesIndirectArguments`,
/// `MTLDrawIndexedPrimitivesIndirectArguments`, three threadgroup counts.
pub const STRIP_RECORD_WORD: usize = 0;
pub const STRIP_RECORD: [u32; 4] = [STRIP_VERTEX_COUNT, 1, 0, 0];
pub const TRIANGLES_RECORD_WORD: usize = 4;
pub const TRIANGLES_RECORD: [u32; 5] = [STRIP_AS_TRIANGLES.len() as u32, 1, 0, 0, 0];
pub const THREADGROUPS_RECORD_WORD: usize = 9;
pub const THREADGROUPS_RECORD: [u32; 3] = [3, 1, 1];
/// A record no case fills in from the CPU: it says "no vertices" until a dispatch writes it.
pub const RECORD_WRITTEN_ON_THE_GPU_WORD: usize = 12;
/// A record of mesh threadgroups that asks for none.
pub const NO_THREADGROUPS_RECORD_WORD: usize = 16;
pub const NO_THREADGROUPS_RECORD: [u32; 3] = [0, 0, 0];
/// Records of draws of rectangles given by three corners each: eleven corners (three whole
/// rectangles) once; one rectangle twice; and no corner at all.
pub const RECTANGLES_RECORD_WORD: usize = 20;
pub const RECTANGLES_RECORD: [u32; 4] = [11, 1, 0, 0];
pub const RECTANGLE_TWICE_RECORD_WORD: usize = 24;
pub const RECTANGLE_TWICE_RECORD: [u32; 4] = [3, 2, 0, 0];
pub const NO_RECTANGLE_RECORD_WORD: usize = 28;
pub const NO_RECTANGLE_RECORD: [u32; 4] = [0, 1, 0, 0];
/// A record of a row of mesh threadgroups as a game may write it: the count, and behind it
/// numbers that are not counts.
pub const ROW_OF_THREADGROUPS_RECORD_WORD: usize = 32;
pub const ROW_OF_THREADGROUPS_RECORD: [u32; 3] = [3, 0, 0];
/// The record of an indexed draw of one rectangle, by `RECTANGLE_INDICES` from the second on.
pub const RECTANGLE_BY_INDICES_RECORD_WORD: usize = 36;
pub const RECTANGLE_BY_INDICES_RECORD: [u32; 5] = [3, 1, FIRST_INDEX_OF_THE_RECTANGLE, BASE_VERTEX_OF_THE_RECTANGLE.cast_unsigned(), 0];
pub const RECORDS_WORD_COUNT: usize = 44;

/// `rectangle_corners`: a vertex no rectangle uses, then the right half as the game gives a
/// rectangle (top left, bottom left, bottom right), sixteen bytes a corner.
pub const FIRST_CORNER_OF_THE_RECTANGLE: u32 = 1;
/// `rectangle_indices` names the left half in `narrow_vertices` the same way, behind an index
/// no rectangle uses, each index this much above its vertex.
pub const FIRST_INDEX_OF_THE_RECTANGLE: u32 = 1;
pub const BASE_VERTEX_OF_THE_RECTANGLE: i32 = -5;
const RECTANGLE_INDICES: [u16; 4] = [9, 5, 7, 8];

/// Everything the cases share.
pub struct Scene {
    pub host: TestHost,
    pub plain_pipeline: PipelineHandle,
    pub blending_pipeline: PipelineHandle,
    /// As `plain_pipeline`, but the fragments in odd columns of the target are discarded.
    pub even_columns_pipeline: PipelineHandle,
    /// Draws into one colour target and no depth target.
    pub colour_alone_pipeline: PipelineHandle,
    /// As `colour_alone_pipeline`, but every pixel is what the texture at texture binding 0 of
    /// the fragment stage holds there.
    pub showing_pipeline: PipelineHandle,
    pub layered_pipeline: PipelineHandle,
    pub mesh_pipeline: PipelineHandle,
    /// An object and a mesh stage that read the places of a geometry pipeline.
    pub geometry_pipeline: PipelineHandle,
    /// An object stage that fetches three corners from a vertex buffer it is told of, and a
    /// mesh stage that completes the rectangle.
    pub rectangles_pipeline: PipelineHandle,
    pub two_colour_pipeline: PipelineHandle,
    /// No colour target, a depth target without stencil.
    pub depth_alone_pipeline: PipelineHandle,
    /// No colour target, a depth target of 16 bits.
    pub depth_of_16_bits_alone_pipeline: PipelineHandle,
    pub multisampled_pipeline: PipelineHandle,
    pub noting_pipeline: PipelineHandle,
    pub pipeline_by_the_note: PipelineHandle,
    /// A compute pipeline: `gpu_host::record_the_writing_of_a_record`.
    pub record_writer: PipelineHandle,
    pub depth_less_and_written: DepthStencilStateHandle,
    /// No depth test; every fragment puts the reference into stencil.
    pub stencil_replaced: DepthStencilStateHandle,
    /// No depth test; only fragments where stencil equals the reference pass.
    pub stencil_equal: DepthStencilStateHandle,
    pub colour: TextureHandle,
    pub depth_and_stencil: TextureHandle,
    pub second_colour: TextureHandle,
    pub multisampled_colour: TextureHandle,
    pub multisampled_depth_and_stencil: TextureHandle,
    pub layered_colour: TextureHandle,
    pub layered_depth_and_stencil: TextureHandle,
    pub narrow_vertices: SharedBuffer,
    pub rectangle_corners: SharedBuffer,
    pub rectangle_indices: SharedBuffer,
    pub wide_vertices: SharedBuffer,
    pub indices: SharedBuffer,
    pub wide_indices: SharedBuffer,
    pub records: SharedBuffer,
    /// `Note` of the shaders.
    pub note: SharedBuffer,
}

impl Scene {
    pub fn new() -> Self {
        let host = TestHost::new();
        let buffer = |byte_count| host.buffer(byte_count).expect("inside the memory cap");
        let pipeline_of = |geometry, fragment_function, colour_target_count, sample_count, blending, depth_target| {
            render_pipeline(
                &host,
                PipelineDescription {
                    source: SHADER_SOURCE,
                    geometry,
                    fragment_function,
                    colour_target_count,
                    sample_count,
                    blending,
                    depth_target,
                    first_colour_is_unsigned: fragment_function == "paint_it_in_integers",
                },
            )
        };
        let pipeline = |geometry, fragment_function, colour_target_count, sample_count, blending, has_depth_target: bool| {
            let depth_target = if has_depth_target {
                DepthOfPipeline::WithStencil
            } else {
                DepthOfPipeline::None
            };
            pipeline_of(
                geometry,
                fragment_function,
                colour_target_count,
                sample_count,
                blending,
                depth_target,
            )
        };
        let plain = |geometry| pipeline(geometry, "paint_it", 1, 1, Blending::None, true);
        let vertices = |function| Geometry::Vertices {
            function,
            is_layered: false,
        };
        let mut scene = Scene {
            plain_pipeline: plain(vertices("place")),
            blending_pipeline: pipeline(vertices("place"), "paint_it", 1, 1, Blending::WithTheBlendColour, true),
            even_columns_pipeline: pipeline(vertices("place"), "paint_the_even_columns", 1, 1, Blending::None, true),
            colour_alone_pipeline: pipeline(vertices("place"), "paint_it", 1, 1, Blending::None, false),
            showing_pipeline: pipeline(vertices("place"), "show_the_texture", 1, 1, Blending::None, false),
            layered_pipeline: plain(Geometry::Vertices {
                function: "place_in_the_layer_of_the_instance",
                is_layered: true,
            }),
            mesh_pipeline: plain(Geometry::Mesh {
                function: "block_of_the_threadgroup",
                object_function: None,
            }),
            geometry_pipeline: plain(Geometry::Mesh {
                function: "block_of_the_object",
                object_function: Some("hand_on_the_draw"),
            }),
            rectangles_pipeline: plain(Geometry::Mesh {
                function: "rectangle_of_three_corners",
                object_function: Some("corners_of_a_rectangle"),
            }),
            two_colour_pipeline: pipeline(vertices("place"), "paint_it_and_its_opposite", 2, 1, Blending::None, true),
            depth_alone_pipeline: pipeline_of(
                vertices("place"),
                "paint_nothing",
                0,
                1,
                Blending::None,
                DepthOfPipeline::WithoutStencil,
            ),
            depth_of_16_bits_alone_pipeline: pipeline_of(
                vertices("place"),
                "paint_nothing",
                0,
                1,
                Blending::None,
                DepthOfPipeline::Of16BitsWithoutStencil,
            ),
            multisampled_pipeline: pipeline(vertices("place"), "paint_it", 1, SAMPLE_COUNT, Blending::None, true),
            noting_pipeline: plain(vertices("place_and_note_the_offset")),
            pipeline_by_the_note: plain(vertices("place_by_the_noted_offset")),
            record_writer: record_writer_pipeline(&host),
            depth_less_and_written: depth_stencil_state(
                &host,
                &DepthStencilDescription {
                    depth_compare: CompareFunction::Less,
                    depth_write: true,
                    ..DepthStencilDescription::NOTHING_TESTED
                },
            ),
            stencil_replaced: depth_stencil_state(&host, &stencil_on_both_faces(CompareFunction::Always, StencilOperation::Replace)),
            stencil_equal: depth_stencil_state(&host, &stencil_on_both_faces(CompareFunction::Equal, StencilOperation::Keep)),
            colour: render_target(&host, TEXTURE_COLOUR, 0),
            depth_and_stencil: depth_and_stencil_target_viewed_in_other_formats(&host),
            second_colour: render_target(&host, TEXTURE_COLOUR, 0),
            multisampled_colour: texture(&host, TEXTURE_COLOUR, 0, SAMPLE_COUNT, true),
            multisampled_depth_and_stencil: texture(&host, TEXTURE_DEPTH_AND_STENCIL, 0, SAMPLE_COUNT, true),
            layered_colour: render_target(&host, TEXTURE_COLOUR, LAYER_COUNT),
            layered_depth_and_stencil: render_target(&host, TEXTURE_DEPTH_AND_STENCIL, LAYER_COUNT),
            narrow_vertices: buffer((2 * STRIP_VERTEX_COUNT + LINE_VERTEX_COUNT) as usize * NARROW_STRIDE as usize),
            wide_vertices: buffer(STRIP_VERTEX_COUNT as usize * WIDE_STRIDE as usize),
            rectangle_corners: buffer(4 * WIDE_STRIDE as usize),
            rectangle_indices: buffer(size_of_val(&RECTANGLE_INDICES)),
            indices: buffer(size_of_val(&STRIP_AS_TRIANGLES)),
            wide_indices: buffer(STRIP_AS_TRIANGLES.len() * size_of::<u32>()),
            records: buffer(RECORDS_WORD_COUNT * size_of::<u32>()),
            note: buffer(size_of::<[f32; 2]>()),
            host,
        };
        let middle_of_the_row = 1.0 - (ROW_OF_THE_LINE as f32 + 0.5) * 2.0 / SIDE as f32;
        let line = [[-BEYOND_AN_EDGE, middle_of_the_row], [BEYOND_AN_EDGE, middle_of_the_row]];
        let narrow: Vec<f32> = [LEFT_HALF, WHOLE]
            .iter()
            .flat_map(|area| area.strip_corners())
            .chain(line)
            .flatten()
            .collect();
        scene.narrow_vertices.numbers::<f32>().copy_from_slice(&narrow);
        let wide: Vec<f32> = TOP_HALF
            .strip_corners()
            .iter()
            .flat_map(|[x, y]| [*x, *y, BETWEEN_WIDE_VERTICES, BETWEEN_WIDE_VERTICES])
            .collect();
        scene.wide_vertices.numbers::<f32>().copy_from_slice(&wide);
        let [top_left, _, bottom_left, bottom_right] = RIGHT_HALF.strip_corners();
        let corners: Vec<f32> = [[BETWEEN_WIDE_VERTICES; 2], top_left, bottom_left, bottom_right]
            .iter()
            .flat_map(|[x, y]| [*x, *y, BETWEEN_WIDE_VERTICES, BETWEEN_WIDE_VERTICES])
            .collect();
        scene.rectangle_corners.numbers::<f32>().copy_from_slice(&corners);
        scene.rectangle_indices.numbers::<u16>().copy_from_slice(&RECTANGLE_INDICES);
        scene.indices.numbers::<u16>().copy_from_slice(&STRIP_AS_TRIANGLES);
        let wide_indices = STRIP_AS_TRIANGLES.map(|index| WIDE_INDEX_START + u32::from(index));
        scene.wide_indices.numbers::<u32>().copy_from_slice(&wide_indices);
        let records = scene.records.numbers::<u32>();
        records[STRIP_RECORD_WORD..][..STRIP_RECORD.len()].copy_from_slice(&STRIP_RECORD);
        records[TRIANGLES_RECORD_WORD..][..TRIANGLES_RECORD.len()].copy_from_slice(&TRIANGLES_RECORD);
        records[THREADGROUPS_RECORD_WORD..][..THREADGROUPS_RECORD.len()].copy_from_slice(&THREADGROUPS_RECORD);
        records[NO_THREADGROUPS_RECORD_WORD..][..NO_THREADGROUPS_RECORD.len()].copy_from_slice(&NO_THREADGROUPS_RECORD);
        records[RECTANGLES_RECORD_WORD..][..RECTANGLES_RECORD.len()].copy_from_slice(&RECTANGLES_RECORD);
        records[RECTANGLE_TWICE_RECORD_WORD..][..RECTANGLE_TWICE_RECORD.len()].copy_from_slice(&RECTANGLE_TWICE_RECORD);
        records[NO_RECTANGLE_RECORD_WORD..][..NO_RECTANGLE_RECORD.len()].copy_from_slice(&NO_RECTANGLE_RECORD);
        records[RECTANGLE_BY_INDICES_RECORD_WORD..][..RECTANGLE_BY_INDICES_RECORD.len()].copy_from_slice(&RECTANGLE_BY_INDICES_RECORD);
        records[ROW_OF_THREADGROUPS_RECORD_WORD..][..ROW_OF_THREADGROUPS_RECORD.len()].copy_from_slice(&ROW_OF_THREADGROUPS_RECORD);
        scene
    }

    pub fn record_at(&self, word: usize) -> GpuAddress {
        self.records.gpu_address.offset_by((word * size_of::<u32>()) as u64)
    }

    pub fn index_buffer(&self) -> IndexBuffer {
        IndexBuffer {
            address: Address::known(self.indices.gpu_address),
            byte_count: self.indices.byte_count as u64,
            index_type: IndexType::Sixteen,
        }
    }

    pub fn wide_index_buffer(&self) -> IndexBuffer {
        IndexBuffer {
            address: Address::known(self.wide_indices.gpu_address),
            byte_count: self.wide_indices.byte_count as u64,
            index_type: IndexType::ThirtyTwo,
        }
    }

    pub fn narrow_vertex_buffer(&self) -> PassCommand {
        PassCommand::SetVertexBuffer {
            binding: VERTEX_BUFFER_BINDING,
            address: Address::known(self.narrow_vertices.gpu_address),
            stride: NARROW_STRIDE,
        }
    }

    /// The colour target and the depth target of most cases, each with the same start for
    /// every plane, all stored.
    pub fn targets(&self, colour_at_start: AtStart<[f64; 4]>, depth_at_start: AtStart<f64>, stencil_at_start: AtStart<u32>) -> PassTargets {
        PassTargets {
            colours: vec![Some(ColourTarget {
                part: first_part_of(self.colour),
                at_start: colour_at_start,
                at_end: AtEnd::Stored,
            })],
            depth: Some(DepthTarget {
                part: first_part_of(self.depth_and_stencil),
                depth_at_start,
                depth_at_end: AtEnd::Stored,
                stencil: Some((stencil_at_start, AtEnd::Stored)),
            }),
            array_length: 0,
        }
    }

    /// A pass on `targets` that is ready for strips of `narrow_vertices`: the pipeline, the
    /// plain state with this depth and stencil state, the whole target as viewport and scissor.
    pub fn pass_of_strips(
        &self,
        targets: &PassTargets,
        pipeline: PipelineHandle,
        depth_stencil: Option<DepthStencilStateHandle>,
    ) -> PassListRecorder {
        let mut recorder = PassListRecorder::new(targets);
        recorder.record(PassCommand::SetPipeline(pipeline));
        recorder.record(fixed_state(depth_stencil));
        recorder.record(PassCommand::SetViewport(WHOLE.viewport()));
        recorder.record(PassCommand::SetScissor(WHOLE.scissor()));
        recorder.record(self.narrow_vertex_buffer());
        recorder
    }

    pub fn cleared_targets(&self) -> PassTargets {
        self.targets(AtStart::Cleared(as_doubles(BLACK)), AtStart::Cleared(1.0), AtStart::Cleared(0))
    }

    pub fn kept_targets(&self) -> PassTargets {
        self.targets(AtStart::Kept, AtStart::Kept, AtStart::Kept)
    }
}

pub fn first_part_of(texture: TextureHandle) -> TexturePart {
    part_of(texture, 0)
}

pub fn part_of(texture: TextureHandle, layer: u32) -> TexturePart {
    TexturePart {
        texture,
        mip_level: 0,
        layer,
    }
}

fn stencil_on_both_faces(compare: CompareFunction, when_both_pass: StencilOperation) -> DepthStencilDescription {
    let face = Some(StencilFace {
        when_the_stencil_test_fails: StencilOperation::Keep,
        when_the_depth_test_fails: StencilOperation::Keep,
        when_both_pass,
        compare,
        read_mask: u32::MAX,
        write_mask: u32::MAX,
    });
    DepthStencilDescription {
        front: face,
        back: face,
        ..DepthStencilDescription::NOTHING_TESTED
    }
}

/// Nothing culled, nothing biased, depth clipped, no depth and stencil state.
pub const PLAIN_STATE: FixedState = FixedState {
    depth_stencil: None,
    cull_mode: CullMode::None,
    front_facing: Winding::Clockwise,
    fill_mode: FillMode::Fill,
    depth_clip: DepthClip::Clip,
    depth_bias: [0.0; 3],
};

pub fn fixed_state(depth_stencil: Option<DepthStencilStateHandle>) -> PassCommand {
    PassCommand::SetFixedState(FixedState {
        depth_stencil,
        ..PLAIN_STATE
    })
}

pub struct Paint {
    pub colour: Pixel,
    pub offset: [f32; 2],
    pub depth: f32,
}

impl Paint {
    pub fn plain(colour: Pixel) -> Self {
        Self {
            colour,
            offset: [0.0; 2],
            depth: 0.5,
        }
    }
}

impl Paint {
    /// `Paint` of the shaders.
    fn words(&self) -> [u32; 8] {
        let [red, green, blue, alpha] = as_floats(self.colour).map(f32::to_bits);
        let [offset_x, offset_y] = self.offset.map(f32::to_bits);
        [red, green, blue, alpha, offset_x, offset_y, self.depth.to_bits(), 0]
    }
}

/// Writes argument values into the list's own upload bytes and records the command that hands
/// them to a stage as its argument buffer.
fn record_arguments(recorder: &mut PassListRecorder, stage: RenderStage, arguments: &[Argument], values: &[ArgumentValue]) {
    let layout = ArgumentLayout::of(arguments).unwrap();
    let (piece, offset) = recorder.upload(layout.byte_count()).expect("room in the list's upload bytes");
    layout.write(values, piece).unwrap();
    recorder.record_render(Command::SetStageArgumentToUpload {
        stage,
        index: ArgumentTableIndex::ArgumentBuffer,
        offset,
    });
}

/// The arguments of the next draws of a pipeline that reads `Paint`.
pub fn record_paint(recorder: &mut PassListRecorder, stage: RenderStage, paint: &Paint) {
    record_arguments(recorder, stage, &PAINT_ARGUMENTS, &[ArgumentValue::Constants(&paint.words())]);
}

/// The arguments of the next draws of a pipeline whose vertex stage reads `PaintAndNote`.
pub fn record_paint_and_note(recorder: &mut PassListRecorder, paint: &Paint, note: GpuAddress) {
    let values = [ArgumentValue::Constants(&paint.words()), ArgumentValue::Address(note)];
    record_arguments(recorder, RenderStage::Vertex, &PAINT_AND_NOTE_ARGUMENTS, &values);
}

/// Hands a stage a few 32-bit words of the list's own upload bytes at a place of its table.
pub fn record_words_at(recorder: &mut PassListRecorder, stage: RenderStage, index: ArgumentTableIndex, words: &[u32]) {
    let (piece, offset) = recorder.upload(size_of_val(words)).expect("room in the list's upload bytes");
    for (bytes, word) in piece.as_chunks_mut::<{ size_of::<u32>() }>().0.iter_mut().zip(words) {
        *bytes = word.to_ne_bytes();
    }
    recorder.record_render(Command::SetStageArgumentToUpload { stage, index, offset });
}

pub fn strip(first_vertex: u32) -> PassCommand {
    PassCommand::Draw {
        primitive: PrimitiveType::TriangleStrip,
        first_vertex,
        vertex_count: STRIP_VERTEX_COUNT,
        instance_count: 1,
        first_instance: 0,
    }
}
