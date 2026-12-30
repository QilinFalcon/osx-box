//! The words of the commands inside a render pass (`crate::render_pass::PassCommand`), written
//! and read back. `native/metal4_pass_encoder.h` holds the same numbers for the native side; a
//! test compares the two files.
//!
//! Reading checks everything that can be known without the host: the values each operand may
//! take and what Metal asks of them. What only the host knows (whether a pipeline exists,
//! whether a scissor lies inside the targets) the native side checks.
use crate::arguments::ArgumentTableIndex;
use crate::list::{PipelineHandle, RenderStage, Size, UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT};
use crate::render_pass::{
    CullMode, DepthBounds, DepthClip, DepthStencilStateHandle, FillMode, FixedState, IndexBuffer, IndexType,
    MOST_ARGUMENT_TABLE_BUFFER_BINDINGS, MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS, PassBarrier, PassCommand, PrimitiveType,
    SAMPLE_COUNT_PLACES, STEP_RESULTS_ALIGNMENT_BYTE_COUNT, ScissorRectangle, StepKernel, TextureHandle, Viewport, Winding,
};
use crate::stages::{Stages, Visibility};
use crate::words::{LateWords, ListError, ListWriter, OperandWords, RawCommand};
use crate::{Address, GpuAddress};

const KIND_SET_RENDER_PIPELINE: u64 = 11;
const KIND_SET_FIXED_STATE: u64 = 12;
const KIND_SET_VIEWPORT: u64 = 13;
const KIND_SET_SCISSOR: u64 = 14;
const KIND_SET_STENCIL_REFERENCE: u64 = 15;
const KIND_SET_BLEND_COLOUR: u64 = 16;
const KIND_SET_VERTEX_BUFFER: u64 = 17;
const KIND_DRAW: u64 = 18;
const KIND_DRAW_INDEXED: u64 = 19;
const KIND_DRAW_OF_A_STEP: u64 = 20;
const KIND_DRAW_INDEXED_OF_A_STEP: u64 = 21;
const KIND_PASS_BARRIER: u64 = 23;
const KIND_SET_DEPTH_BOUNDS: u64 = 24;
const KIND_STEP_BEFORE_THE_PASS: u64 = 25;
const KIND_DRAW_MESH_THREADGROUPS_OF_A_STEP: u64 = 26;
const KIND_SET_STAGE_TEXTURE: u64 = 30;
const KIND_COUNT_SAMPLES: u64 = 35;

/// Which operand of a command is an address: of the vertex buffer, of the index buffer of
/// either indexed draw.
const ADDRESS_OPERAND_OF_SET_VERTEX_BUFFER: usize = 1;
const ADDRESS_OPERAND_OF_AN_INDEXED_DRAW: usize = 2;

/// The address of the record a step reads is a multiple of this.
const RECORD_ALIGNMENT_BYTE_COUNT: u64 = 4;

fn index_buffer_words(index_buffer: IndexBuffer) -> [u64; 3] {
    [index_buffer.index_type as u64, index_buffer.address.word(), index_buffer.byte_count]
}

fn float_words<const COUNT: usize>(values: [f32; COUNT]) -> [u64; COUNT] {
    values.map(|value| u64::from(value.to_bits()))
}

/// Appends one command of a pass as its words.
pub(crate) fn write_pass_command(writer: &mut ListWriter, command: PassCommand) -> LateWords {
    let operands = match command {
        PassCommand::SetPipeline(pipeline) => writer.push_command(KIND_SET_RENDER_PIPELINE, &[pipeline.0]),
        PassCommand::SetFixedState(state) => {
            let [bias, slope_scale, clamp] = float_words(state.depth_bias);
            let words = [
                state.cull_mode as u64,
                state.front_facing as u64,
                state.fill_mode as u64,
                state.depth_clip as u64,
                bias,
                slope_scale,
                clamp,
                state.depth_stencil.map_or(0, |state| state.0.get()),
            ];
            writer.push_command(KIND_SET_FIXED_STATE, &words)
        }
        PassCommand::SetViewport(viewport) => {
            let [x, y] = viewport.origin.map(f64::to_bits);
            let [width, height] = viewport.size.map(f64::to_bits);
            let depths = [viewport.nearest_depth.to_bits(), viewport.farthest_depth.to_bits()];
            writer.push_command(KIND_SET_VIEWPORT, &[x, y, width, height, depths[0], depths[1]])
        }
        PassCommand::SetScissor(scissor) => {
            let [x, y] = scissor.origin.map(u64::from);
            let [width, height] = scissor.size.map(u64::from);
            writer.push_command(KIND_SET_SCISSOR, &[x, y, width, height])
        }
        PassCommand::SetStencilReference(reference) => writer.push_command(KIND_SET_STENCIL_REFERENCE, &[u64::from(reference)]),
        PassCommand::SetBlendColour(colour) => writer.push_command(KIND_SET_BLEND_COLOUR, &float_words(colour)),
        PassCommand::SetDepthBounds(bounds) => writer.push_command(KIND_SET_DEPTH_BOUNDS, &float_words([bounds.least(), bounds.most()])),
        PassCommand::SetStageTexture { stage, binding, texture } => {
            writer.push_command(KIND_SET_STAGE_TEXTURE, &[stage as u64, u64::from(binding), texture.0])
        }
        PassCommand::CountSamples { place } => writer.push_command(KIND_COUNT_SAMPLES, &[u64::from(place)]),
        PassCommand::Barrier(barrier) => writer.push_command(
            KIND_PASS_BARRIER,
            &[
                barrier.after_stages().bits(),
                barrier.before_stages().bits(),
                barrier.visibility().bits(),
            ],
        ),
        PassCommand::SetVertexBuffer { binding, address, stride } => {
            writer.push_command(KIND_SET_VERTEX_BUFFER, &[u64::from(binding), address.word(), u64::from(stride)])
        }
        PassCommand::Draw {
            primitive,
            first_vertex,
            vertex_count,
            instance_count,
            first_instance,
        } => {
            let counts = [first_vertex, vertex_count, instance_count, first_instance].map(u64::from);
            writer.push_command(KIND_DRAW, &[primitive as u64, counts[0], counts[1], counts[2], counts[3]])
        }
        PassCommand::DrawIndexed {
            primitive,
            index_buffer,
            index_count,
            instance_count,
            base_vertex,
            first_instance,
        } => {
            let [index_type, address, byte_count] = index_buffer_words(index_buffer);
            let base_vertex_bits = u64::from(base_vertex as u32);
            let counts = [index_count, instance_count, first_instance].map(u64::from);
            writer.push_command(
                KIND_DRAW_INDEXED,
                &[
                    primitive as u64,
                    index_type,
                    address,
                    byte_count,
                    counts[0],
                    counts[1],
                    base_vertex_bits,
                    counts[2],
                ],
            )
        }
        PassCommand::DrawOfAStep {
            primitive,
            index_buffer: None,
            results,
        } => writer.push_command(KIND_DRAW_OF_A_STEP, &[primitive as u64, u64::from(results.0)]),
        PassCommand::DrawOfAStep {
            primitive,
            index_buffer: Some(index_buffer),
            results,
        } => {
            let [index_type, address, byte_count] = index_buffer_words(index_buffer);
            writer.push_command(
                KIND_DRAW_INDEXED_OF_A_STEP,
                &[primitive as u64, index_type, address, byte_count, u64::from(results.0)],
            )
        }
        PassCommand::StepBeforeThePass {
            kernel,
            reads,
            parameters,
            results,
        } => writer.push_command(
            KIND_STEP_BEFORE_THE_PASS,
            &[kernel as u64, reads.0, u64::from(parameters.0), u64::from(results.0)],
        ),
        PassCommand::DrawMeshThreadgroupsOfAStep {
            results,
            threads_per_object_threadgroup,
            threads_per_mesh_threadgroup,
        } => {
            let [object_x, object_y, object_z] = threads_per_object_threadgroup.map(u64::from);
            let [mesh_x, mesh_y, mesh_z] = threads_per_mesh_threadgroup.map(u64::from);
            writer.push_command(
                KIND_DRAW_MESH_THREADGROUPS_OF_A_STEP,
                &[u64::from(results.0), object_x, object_y, object_z, mesh_x, mesh_y, mesh_z],
            )
        }
    };
    late_words(operands, command)
}

/// Where the operands `command` left open stand, `operands` being where its words went.
fn late_words(operands: OperandWords, command: PassCommand) -> LateWords {
    let index_buffer = |index_buffer: IndexBuffer| operands.late(ADDRESS_OPERAND_OF_AN_INDEXED_DRAW, index_buffer.address);
    match command {
        PassCommand::SetVertexBuffer { address, .. } => LateWords {
            vertex_buffer: operands.late(ADDRESS_OPERAND_OF_SET_VERTEX_BUFFER, address),
            ..LateWords::default()
        },
        PassCommand::DrawIndexed { index_buffer: indices, .. } => LateWords {
            index_buffer: index_buffer(indices),
            ..LateWords::default()
        },
        PassCommand::DrawOfAStep {
            index_buffer: Some(indices),
            ..
        } => LateWords {
            index_buffer: index_buffer(indices),
            ..LateWords::default()
        },
        PassCommand::DrawOfAStep { index_buffer: None, .. } => LateWords::default(),
        PassCommand::StepBeforeThePass { .. } => LateWords::default(),
        PassCommand::DrawMeshThreadgroupsOfAStep { .. } => LateWords::default(),
        PassCommand::SetPipeline(_)
        | PassCommand::SetFixedState(_)
        | PassCommand::SetViewport(_)
        | PassCommand::SetScissor(_)
        | PassCommand::SetStencilReference(_)
        | PassCommand::SetBlendColour(_)
        | PassCommand::SetDepthBounds(_)
        | PassCommand::SetStageTexture { .. }
        | PassCommand::CountSamples { .. }
        | PassCommand::Barrier(_)
        | PassCommand::Draw { .. } => LateWords::default(),
    }
}

fn read_primitive(raw: &RawCommand, word: u64) -> Result<PrimitiveType, ListError> {
    use PrimitiveType::{Line, LineStrip, Point, Triangle, TriangleStrip};
    raw.one_of(word, &[Point, Line, LineStrip, Triangle, TriangleStrip], |primitive| {
        primitive as u64
    })
}

/// Metal asks that the address and the length are multiples of the size of one index. An
/// address still open is whatever its submitter fills in.
fn read_index_buffer(raw: &RawCommand, index_type: u64, address: u64, byte_count: u64) -> Result<IndexBuffer, ListError> {
    let index_type = raw.one_of(index_type, &[IndexType::Sixteen, IndexType::ThirtyTwo], |index_type| {
        index_type as u64
    })?;
    let index_byte_count = index_type.index_byte_count();
    let address = Address::from_word(address);
    let sized = byte_count != 0 && byte_count.is_multiple_of(index_byte_count);
    if !(address.is_aligned_to(index_byte_count) && sized) {
        return raw.refuse();
    }
    Ok(IndexBuffer {
        address,
        byte_count,
        index_type,
    })
}

/// Where a step reads the record of counts.
fn read_record(raw: &RawCommand, address: u64) -> Result<GpuAddress, ListError> {
    let address = GpuAddress(address);
    if address.0.is_multiple_of(RECORD_ALIGNMENT_BYTE_COUNT) {
        Ok(address)
    } else {
        raw.refuse()
    }
}

/// Threads per threadgroup: three counts, none of them zero.
fn read_thread_counts(raw: &RawCommand, words: &[u64]) -> Result<Size, ListError> {
    let [x, y, z] = words else {
        return raw.refuse();
    };
    let counts = [raw.count(*x)?, raw.count(*y)?, raw.count(*z)?];
    if counts.contains(&0) { raw.refuse() } else { Ok(counts) }
}

/// One command of a pass from its words, or nothing if the kind is none of this file's.
pub(crate) fn read_pass_command(raw: &RawCommand, upload_byte_count: usize) -> Option<Result<PassCommand, ListError>> {
    let command = match (raw.kind, raw.operands) {
        (KIND_SET_RENDER_PIPELINE, [pipeline]) => Ok(PassCommand::SetPipeline(PipelineHandle(*pipeline))),
        (
            KIND_SET_FIXED_STATE,
            [
                cull_mode,
                front_facing,
                fill_mode,
                depth_clip,
                bias,
                slope_scale,
                clamp,
                depth_stencil,
            ],
        ) => read_fixed_state(
            raw,
            [*cull_mode, *front_facing, *fill_mode, *depth_clip],
            [*bias, *slope_scale, *clamp],
            *depth_stencil,
        )
        .map(PassCommand::SetFixedState),
        (KIND_SET_VIEWPORT, [x, y, width, height, nearest_depth, farthest_depth]) => {
            read_viewport(raw, [*x, *y, *width, *height, *nearest_depth, *farthest_depth]).map(PassCommand::SetViewport)
        }
        (KIND_SET_SCISSOR, [x, y, width, height]) => read_scissor(raw, [*x, *y, *width, *height]).map(PassCommand::SetScissor),
        (KIND_SET_STENCIL_REFERENCE, [reference]) => raw.count(*reference).map(PassCommand::SetStencilReference),
        (KIND_SET_BLEND_COLOUR, [red, green, blue, alpha]) => {
            read_floats(raw, [*red, *green, *blue, *alpha]).map(PassCommand::SetBlendColour)
        }
        (KIND_SET_VERTEX_BUFFER, [binding, address, stride]) => read_vertex_buffer(raw, *binding, *address, *stride),
        (KIND_DRAW, [primitive, first_vertex, vertex_count, instance_count, first_instance]) => {
            read_draw(raw, *primitive, [*first_vertex, *vertex_count, *instance_count, *first_instance])
        }
        (
            KIND_DRAW_INDEXED,
            [
                primitive,
                index_type,
                address,
                byte_count,
                index_count,
                instance_count,
                base_vertex,
                first_instance,
            ],
        ) => read_draw_indexed(
            raw,
            *primitive,
            [*index_type, *address, *byte_count],
            [*index_count, *instance_count, *base_vertex, *first_instance],
        ),
        (KIND_DRAW_OF_A_STEP, [primitive, results]) => read_draw_of_a_step(raw, *primitive, None, *results, upload_byte_count),
        (KIND_DRAW_INDEXED_OF_A_STEP, [primitive, index_type, address, byte_count, results]) => read_draw_of_a_step(
            raw,
            *primitive,
            Some([*index_type, *address, *byte_count]),
            *results,
            upload_byte_count,
        ),
        (KIND_PASS_BARRIER, [after, before, visibility]) => read_barrier(raw, *after, *before, *visibility).map(PassCommand::Barrier),
        (KIND_SET_DEPTH_BOUNDS, [least, most]) => read_depth_bounds(raw, *least, *most).map(PassCommand::SetDepthBounds),
        (KIND_STEP_BEFORE_THE_PASS, [kernel, reads, parameters, results]) => {
            read_step(raw, [*kernel, *reads, *parameters, *results], upload_byte_count)
        }
        (KIND_DRAW_MESH_THREADGROUPS_OF_A_STEP, [results, threads @ ..]) if threads.len() == 6 => {
            read_mesh_draw_of_a_step(raw, *results, threads, upload_byte_count)
        }
        (KIND_SET_STAGE_TEXTURE, [stage, binding, texture]) => read_stage_texture(raw, *stage, *binding, *texture),
        (KIND_COUNT_SAMPLES, [place]) => read_sample_count_place(raw, *place),
        (
            KIND_SET_RENDER_PIPELINE..=KIND_DRAW_INDEXED_OF_A_STEP
            | KIND_PASS_BARRIER..=KIND_DRAW_MESH_THREADGROUPS_OF_A_STEP
            | KIND_SET_STAGE_TEXTURE
            | KIND_COUNT_SAMPLES,
            _,
        ) => Err(raw.wrong_operand_count()),
        _ => return None,
    };
    Some(command)
}

fn read_floats<const COUNT: usize>(raw: &RawCommand, words: [u64; COUNT]) -> Result<[f32; COUNT], ListError> {
    let mut values = [0.0; COUNT];
    for (value, word) in values.iter_mut().zip(words) {
        *value = raw.finite_float(word)?;
    }
    Ok(values)
}

/// Bounds Metal takes; any other pair is a bad operand.
fn read_depth_bounds(raw: &RawCommand, least: u64, most: u64) -> Result<DepthBounds, ListError> {
    let [least, most] = read_floats(raw, [least, most])?;
    DepthBounds::new(least, most).ok_or(raw.bad_operand())
}

/// A barrier Metal takes inside a pass; any other is a bad operand.
fn read_barrier(raw: &RawCommand, after: u64, before: u64, visibility: u64) -> Result<PassBarrier, ListError> {
    let stages = |bits: u64| Stages::from_bits(bits).ok_or(raw.bad_operand());
    let visibility = Visibility::from_bits(visibility).ok_or(raw.bad_operand())?;
    PassBarrier::new(stages(after)?, stages(before)?, visibility).or_else(|_| raw.refuse())
}

fn read_fixed_state(raw: &RawCommand, mode_words: [u64; 4], bias_words: [u64; 3], depth_stencil: u64) -> Result<FixedState, ListError> {
    let [cull_mode, front_facing, fill_mode, depth_clip] = mode_words;
    Ok(FixedState {
        depth_stencil: std::num::NonZeroU64::new(depth_stencil).map(DepthStencilStateHandle),
        cull_mode: raw.one_of(cull_mode, &[CullMode::None, CullMode::Front, CullMode::Back], |mode| mode as u64)?,
        front_facing: raw.one_of(front_facing, &[Winding::Clockwise, Winding::CounterClockwise], |winding| {
            winding as u64
        })?,
        fill_mode: raw.one_of(fill_mode, &[FillMode::Fill, FillMode::Lines], |mode| mode as u64)?,
        depth_clip: raw.one_of(depth_clip, &[DepthClip::Clip, DepthClip::Clamp], |clip| clip as u64)?,
        depth_bias: read_floats(raw, bias_words)?,
    })
}

fn read_viewport(raw: &RawCommand, words: [u64; 6]) -> Result<Viewport, ListError> {
    let mut values = [0.0; 6];
    for (value, word) in values.iter_mut().zip(words) {
        *value = raw.finite_double(word)?;
    }
    let [x, y, width, height, nearest_depth, farthest_depth] = values;
    if width < 0.0 || height < 0.0 {
        return raw.refuse();
    }
    Ok(Viewport {
        origin: [x, y],
        size: [width, height],
        nearest_depth,
        farthest_depth,
    })
}

fn read_scissor(raw: &RawCommand, words: [u64; 4]) -> Result<ScissorRectangle, ListError> {
    let [x, y, width, height] = words;
    Ok(ScissorRectangle {
        origin: [raw.count(x)?, raw.count(y)?],
        size: [raw.count(width)?, raw.count(height)?],
    })
}

fn read_vertex_buffer(raw: &RawCommand, binding: u64, address: u64, stride: u64) -> Result<PassCommand, ListError> {
    let binding = raw.count(binding)?;
    let free_for_vertex_buffers = u64::from(binding) >= ArgumentTableIndex::COUNT && binding < MOST_ARGUMENT_TABLE_BUFFER_BINDINGS;
    if !free_for_vertex_buffers {
        return raw.refuse();
    }
    Ok(PassCommand::SetVertexBuffer {
        binding,
        address: Address::from_word(address),
        stride: raw.count(stride)?,
    })
}

fn read_stage_texture(raw: &RawCommand, stage: u64, binding: u64, texture: u64) -> Result<PassCommand, ListError> {
    let binding = raw.count(binding)?;
    if binding >= MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS {
        return raw.refuse();
    }
    Ok(PassCommand::SetStageTexture {
        stage: raw.one_of(stage, &RenderStage::ALL, |stage| stage as u64)?,
        binding,
        texture: TextureHandle(texture),
    })
}

fn read_sample_count_place(raw: &RawCommand, place: u64) -> Result<PassCommand, ListError> {
    let place = raw.count(place)?;
    if place >= SAMPLE_COUNT_PLACES {
        return raw.refuse();
    }
    Ok(PassCommand::CountSamples { place })
}

fn read_draw(raw: &RawCommand, primitive: u64, counts: [u64; 4]) -> Result<PassCommand, ListError> {
    let [first_vertex, vertex_count, instance_count, first_instance] = counts;
    Ok(PassCommand::Draw {
        primitive: read_primitive(raw, primitive)?,
        first_vertex: raw.count(first_vertex)?,
        vertex_count: raw.count(vertex_count)?,
        instance_count: raw.count(instance_count)?,
        first_instance: raw.count(first_instance)?,
    })
}

fn read_draw_indexed(raw: &RawCommand, primitive: u64, index_buffer: [u64; 3], counts: [u64; 4]) -> Result<PassCommand, ListError> {
    let [index_type, address, byte_count] = index_buffer;
    let [index_count, instance_count, base_vertex_bits, first_instance] = counts;
    Ok(PassCommand::DrawIndexed {
        primitive: read_primitive(raw, primitive)?,
        index_buffer: read_index_buffer(raw, index_type, address, byte_count)?,
        index_count: raw.count(index_count)?,
        instance_count: raw.count(instance_count)?,
        base_vertex: raw.count(base_vertex_bits)? as i32,
        first_instance: raw.count(first_instance)?,
    })
}

fn read_draw_of_a_step(
    raw: &RawCommand,
    primitive: u64,
    index_buffer: Option<[u64; 3]>,
    results: u64,
    upload_byte_count: usize,
) -> Result<PassCommand, ListError> {
    // The numbers of `MTLDrawPrimitivesIndirectArguments` and of its indexed kind.
    const DRAW_COUNTS_BYTE_COUNT: usize = 16;
    const INDEXED_DRAW_COUNTS_BYTE_COUNT: usize = 20;
    let (index_buffer, counts_byte_count) = match index_buffer {
        Some([index_type, address, byte_count]) => (
            Some(read_index_buffer(raw, index_type, address, byte_count)?),
            INDEXED_DRAW_COUNTS_BYTE_COUNT,
        ),
        None => (None, DRAW_COUNTS_BYTE_COUNT),
    };
    Ok(PassCommand::DrawOfAStep {
        primitive: read_primitive(raw, primitive)?,
        index_buffer,
        results: read_results(raw, results, counts_byte_count, upload_byte_count)?,
    })
}

/// The results of a step: a piece apart from every other, as long as the kernel's results or,
/// for a draw, as the counts it reads at their start.
fn read_results(
    raw: &RawCommand,
    results: u64,
    byte_count: usize,
    upload_byte_count: usize,
) -> Result<crate::list::UploadOffset, ListError> {
    raw.upload_piece(results, byte_count, STEP_RESULTS_ALIGNMENT_BYTE_COUNT, upload_byte_count)
}

fn read_step(raw: &RawCommand, words: [u64; 4], upload_byte_count: usize) -> Result<PassCommand, ListError> {
    let [kernel, reads, parameters, results] = words;
    let kernel = raw.one_of(
        kernel,
        &[
            StepKernel::ThreadgroupsOfRectanglesInOrder,
            StepKernel::BoundedCopyOfARecord,
            StepKernel::ThreadgroupsOfRectanglesByIndices,
        ],
        |kernel| kernel as u64,
    )?;
    Ok(PassCommand::StepBeforeThePass {
        kernel,
        reads: read_record(raw, reads)?,
        parameters: raw.upload_piece(
            parameters,
            kernel.parameters_byte_count(),
            UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT,
            upload_byte_count,
        )?,
        results: read_results(raw, results, kernel.results_byte_count(), upload_byte_count)?,
    })
}

fn read_mesh_draw_of_a_step(raw: &RawCommand, results: u64, threads: &[u64], upload_byte_count: usize) -> Result<PassCommand, ListError> {
    const THREADGROUP_COUNTS_BYTE_COUNT: usize = 12;
    let (object_threads, mesh_threads) = threads.split_at(3);
    Ok(PassCommand::DrawMeshThreadgroupsOfAStep {
        results: read_results(raw, results, THREADGROUP_COUNTS_BYTE_COUNT, upload_byte_count)?,
        threads_per_object_threadgroup: read_thread_counts(raw, object_threads)?,
        threads_per_mesh_threadgroup: read_thread_counts(raw, mesh_threads)?,
    })
}
