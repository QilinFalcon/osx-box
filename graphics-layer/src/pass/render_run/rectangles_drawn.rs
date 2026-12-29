//! A draw of rectangles as its list says it: mesh threadgroups of a pipeline whose stages
//! complete them, and what those stages are told of the draw
//! (`crate::translation::rectangles`, `crate::translation::stages_that_complete_rectangles`).
use super::draws::{
    DrawOfTheList, DrawRefused, DrawnByTheResults, MemoryAskedFor, RecordAsTheGameWroteIt, RectanglesRefused, StepOfTheDraw, ToldToStages,
};
use super::memory_of_a_draw::{DRAW_RECORD_BYTE_COUNT, INDEXED_DRAW_RECORD_BYTE_COUNT, Keeper, index_buffer_from};
use crate::pass::bound::BoundDrawState;
use crate::pass::host::{BytesOfTheGame, RenderPipeline};
use crate::translation::rectangles::{
    CornersFrom, FormOfTheAsk, RectanglesAsked, numbers_of_corners_by_indices, numbers_of_corners_in_order,
    parameters_of_the_kernel_for_corners_in_a_record, parameters_of_the_kernel_for_indices_of_corners_in_a_record,
    threadgroups_of_stages_that_complete,
};
use crate::translation::stages_that_complete_rectangles::{
    BytesOfAnIndex, IndicesOfTheDraw, VertexBufferOfTheTable, table_of_vertex_buffers, told_of_the_draw,
};
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Command, RenderStage};
use graphics_layer_metal::pass_list::InPass;
use graphics_layer_metal::render_pass::{IndexBuffer, IndexType, StepKernel};
/// Rectangles as they are drawn: the draw and what the stages are told of it.
pub(super) struct RectanglesDraw {
    pub(super) draw: DrawOfTheList,
    pub(super) told_to_stages: Vec<ToldToStages>,
}

/// The bound index list as the object stage of a pipeline that completes rectangles reads it:
/// from its start, and how many indices it holds.
struct IndexListOfTheStages {
    told: IndicesOfTheDraw,
    index_count: u64,
}

fn index_list_of_the_stages(keeper: &Keeper, state: &BoundDrawState) -> Result<IndexListOfTheStages, DrawRefused> {
    let bound = state.index_buffer.ok_or(DrawRefused::NoIndexBuffer)?;
    let IndexBuffer {
        address,
        byte_count,
        index_type,
    } = index_buffer_from(keeper, bound, 0, None)?;
    let gpu_address = address
        .filled()
        .ok_or(DrawRefused::InNoMemoryTheLayerHasAnAddressFor(MemoryAskedFor::IndexBuffer))?;
    Ok(IndexListOfTheStages {
        told: IndicesOfTheDraw {
            bytes_of_an_index: match index_type {
                IndexType::Sixteen => BytesOfAnIndex::Two,
                IndexType::ThirtyTwo => BytesOfAnIndex::Four,
            },
            gpu_address: gpu_address.0,
        },
        index_count: byte_count / index_type.index_byte_count(),
    })
}

/// The table the object stage fetches its vertices by, for a vertex program that reads vertex
/// buffers; nothing for one that reads none.
fn table_of_vertex_buffers_read(
    keeper: &Keeper,
    pipeline: &RenderPipeline,
    state: &BoundDrawState,
    form: FormOfTheAsk,
) -> Result<Option<Vec<u8>>, DrawRefused> {
    let read = &pipeline.vertex_buffer_bindings;
    if read.iter().all(Option::is_none) {
        return Ok(None);
    }
    let mut slots = Vec::with_capacity(read.len());
    for (slot, is_read) in read.iter().map(Option::is_some).enumerate() {
        if !is_read {
            slots.push(None);
            continue;
        }
        let bound = state
            .vertex_buffers
            .get(slot)
            .copied()
            .flatten()
            .ok_or(DrawRefused::NoVertexBuffer { slot })?;
        let asked = MemoryAskedFor::VertexBuffer { slot };
        let whole = BytesOfTheGame {
            address: bound.buffer.address,
            byte_count: u64::from(bound.buffer.byte_count),
        };
        let gpu_address = keeper
            .address_of(whole, asked)?
            .filled()
            .ok_or(DrawRefused::InNoMemoryTheLayerHasAnAddressFor(asked))?;
        slots.push(Some(VertexBufferOfTheTable {
            gpu_address: gpu_address.0,
            byte_count: bound.buffer.byte_count,
            stride: bound.stride,
        }));
    }
    table_of_vertex_buffers(&slots)
        .map(Some)
        .ok_or(DrawRefused::Rectangles(RectanglesRefused::VertexBufferSlotBeyondTheTable, form))
}

/// Rectangles as mesh threadgroups of a pipeline whose stages complete them, and what those
/// stages are told of the draw. `record_lies`: where the caller says the record of the draw
/// lies, for a draw with one.
pub(super) fn rectangles_draw(
    keeper: &Keeper,
    pipeline: &RenderPipeline,
    state: &BoundDrawState,
    rectangles: RectanglesAsked,
    record_lies: Option<RecordAsTheGameWroteIt>,
) -> Result<RectanglesDraw, DrawRefused> {
    const OBJECT: &[RenderStage] = &[RenderStage::Object];
    let form = rectangles.form();
    let refused = |why| DrawRefused::Rectangles(why, form);
    // The sizes are those the pipeline was made with: whole rectangles an object
    // threadgroup, and nothing the stages cannot be told.
    let sizes = pipeline
        .completes_rectangles
        .ok_or(refused(RectanglesRefused::PipelineDoesNotCompleteThem))?;
    let [threads_per_object_threadgroup, threads_per_mesh_threadgroup] = sizes.threads();
    let corners_per_object_threadgroup = sizes.corners_per_object_threadgroup();
    let told_of_the_draw_with = |indices| ToldToStages {
        stages: &[RenderStage::Object, RenderStage::Mesh],
        index: ArgumentTableIndex::GeometryDrawInfo,
        bytes: told_of_the_draw(sizes, indices).to_vec(),
    };
    let numbers = |numbers: [u32; 5]| ToldToStages {
        stages: OBJECT,
        index: ArgumentTableIndex::GeometryDraw,
        bytes: numbers.into_iter().flat_map(u32::to_le_bytes).collect(),
    };
    let threadgroups = |corner_count, instance_count| {
        DrawOfTheList::Command(InPass::Render(Command::DrawMeshThreadgroups {
            threadgroup_counts: threadgroups_of_stages_that_complete(corner_count, instance_count, corners_per_object_threadgroup),
            threads_per_object_threadgroup,
            threads_per_mesh_threadgroup,
        }))
    };
    // The record is a record of a draw: a step before the pass reads it where the game wrote
    // it and makes the threadgroup counts of it, by the rule of the counts above, and the
    // numbers the object stage reads.
    let by_a_step = |kernel, parameters: &[u32], record_byte_count| -> Result<DrawOfTheList, DrawRefused> {
        Ok(DrawOfTheList::ByAStep(StepOfTheDraw {
            kernel,
            reads: keeper.address_of_a_record(record_lies, record_byte_count)?,
            parameters: parameters.iter().copied().flat_map(u32::to_le_bytes).collect(),
            numbers_told_to: OBJECT,
            draws: DrawnByTheResults::MeshThreadgroups {
                threads_per_object_threadgroup,
                threads_per_mesh_threadgroup,
            },
        }))
    };
    let (draw, mut told_to_stages) = match rectangles {
        RectanglesAsked::Counted {
            corner_count,
            instance_count,
            corners: CornersFrom::VerticesInOrder { first_corner },
        } => (
            threadgroups(corner_count, instance_count),
            vec![
                numbers(numbers_of_corners_in_order(corner_count, instance_count, first_corner)),
                told_of_the_draw_with(None),
            ],
        ),
        RectanglesAsked::Counted {
            corner_count,
            instance_count,
            corners: CornersFrom::BoundIndices { first_index, base_vertex },
        } => {
            let list = index_list_of_the_stages(keeper, state)?;
            if u64::from(first_index) + u64::from(corner_count) > list.index_count {
                return Err(DrawRefused::IndicesOutsideTheBuffer);
            }
            (
                threadgroups(corner_count, instance_count),
                vec![
                    numbers(numbers_of_corners_by_indices(
                        corner_count,
                        instance_count,
                        first_index,
                        base_vertex,
                    )),
                    told_of_the_draw_with(Some(list.told)),
                ],
            )
        }
        RectanglesAsked::CornersInRecord(_) => (
            by_a_step(
                StepKernel::ThreadgroupsOfRectanglesInOrder,
                &parameters_of_the_kernel_for_corners_in_a_record(corners_per_object_threadgroup),
                DRAW_RECORD_BYTE_COUNT,
            )?,
            vec![told_of_the_draw_with(None)],
        ),
        RectanglesAsked::IndicesOfCornersInRecord(_) => {
            let list = index_list_of_the_stages(keeper, state)?;
            // A list of more indices than the number holds bounds no record of 32 bits.
            let indices_in_the_list = u32::try_from(list.index_count).unwrap_or(u32::MAX);
            (
                by_a_step(
                    StepKernel::ThreadgroupsOfRectanglesByIndices,
                    &parameters_of_the_kernel_for_indices_of_corners_in_a_record(corners_per_object_threadgroup, indices_in_the_list),
                    INDEXED_DRAW_RECORD_BYTE_COUNT,
                )?,
                vec![told_of_the_draw_with(Some(list.told))],
            )
        }
    };
    if let Some(table) = table_of_vertex_buffers_read(keeper, pipeline, state, form)? {
        told_to_stages.push(ToldToStages {
            stages: OBJECT,
            index: ArgumentTableIndex::GeometryVertexBuffers,
            bytes: table,
        });
    }
    Ok(RectanglesDraw { draw, told_to_stages })
}
