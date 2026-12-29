//! A draw of Metal's own primitives, or of mesh threadgroups, as its list says it. Counts in
//! a record are never read by the draw itself: a step before the pass copies the game's
//! record within its bounds (`crate::translation::record_bounds`), and the draw reads the copy.
use super::draws::{DrawOfTheList, DrawRefused, DrawnByTheResults, RecordAsTheGameWroteIt, StepOfTheDraw};
use super::memory_of_a_draw::{
    DRAW_RECORD_BYTE_COUNT, INDEXED_DRAW_RECORD_BYTE_COUNT, Keeper, MESH_THREADGROUPS_RECORD_BYTE_COUNT, index_buffer_from,
};
use crate::pass::bound::{AskedDraw, BoundIndexBuffer};
use crate::pass::host::RenderPipeline;
use crate::translation::record_bounds::{parameters_for_a_draw, parameters_for_an_indexed_draw, parameters_for_mesh_threadgroups};
use graphics_layer_metal::list::Command;
use graphics_layer_metal::pass_list::InPass;
use graphics_layer_metal::render_pass::{PassCommand, PrimitiveType, StepKernel};

/// The step that copies a record within `parameters`, and what is drawn by the copy.
fn by_a_bounded_copy(
    keeper: &Keeper,
    record_lies: Option<RecordAsTheGameWroteIt>,
    record_byte_count: u64,
    parameters: [u32; 3],
    draws: DrawnByTheResults,
) -> Result<DrawOfTheList, DrawRefused> {
    Ok(DrawOfTheList::ByAStep(StepOfTheDraw {
        kernel: StepKernel::BoundedCopyOfARecord,
        reads: keeper.address_of_a_record(record_lies, record_byte_count)?,
        parameters: parameters.into_iter().flat_map(u32::to_le_bytes).collect(),
        numbers_told_to: &[],
        draws,
    }))
}

/// `record_lies`: where the caller says the record of the draw lies, for a draw with one.
pub(super) fn primitives_draw(
    keeper: &Keeper,
    primitive: PrimitiveType,
    asked: AskedDraw,
    indices: Option<BoundIndexBuffer>,
    record_lies: Option<RecordAsTheGameWroteIt>,
) -> Result<DrawOfTheList, DrawRefused> {
    const FIRST_INSTANCE: u32 = 0;
    let command = |draw| DrawOfTheList::Command(InPass::Pass(draw));
    Ok(match asked {
        AskedDraw::Vertices {
            vertex_count,
            instance_count,
            first_vertex,
        } => command(PassCommand::Draw {
            primitive,
            first_vertex,
            vertex_count,
            instance_count,
            first_instance: FIRST_INSTANCE,
        }),
        AskedDraw::Indexed {
            index_count,
            instance_count,
            first_index,
            base_vertex,
        } => {
            let bound = indices.ok_or(DrawRefused::NoIndexBuffer)?;
            let index_buffer = index_buffer_from(keeper, bound, first_index, Some(index_count))?;
            command(PassCommand::DrawIndexed {
                primitive,
                index_buffer,
                index_count,
                instance_count,
                base_vertex,
                first_instance: FIRST_INSTANCE,
            })
        }
        AskedDraw::VerticesInRecord(_) => by_a_bounded_copy(
            keeper,
            record_lies,
            DRAW_RECORD_BYTE_COUNT,
            parameters_for_a_draw(),
            DrawnByTheResults::Primitives {
                primitive,
                index_buffer: None,
            },
        )?,
        AskedDraw::IndexedInRecord(_) => {
            // The record holds the first index; the GPU counts it from the buffer's start.
            let index_buffer = index_buffer_from(keeper, indices.ok_or(DrawRefused::NoIndexBuffer)?, 0, None)?;
            // A buffer of more indices than the number holds bounds no record of 32 bits.
            let indices_held = u32::try_from(index_buffer.byte_count / index_buffer.index_type.index_byte_count()).unwrap_or(u32::MAX);
            by_a_bounded_copy(
                keeper,
                record_lies,
                INDEXED_DRAW_RECORD_BYTE_COUNT,
                parameters_for_an_indexed_draw(indices_held),
                DrawnByTheResults::Primitives {
                    primitive,
                    index_buffer: Some(index_buffer),
                },
            )?
        }
        AskedDraw::MeshThreadgroups(_) | AskedDraw::MeshThreadgroupsInRecord(_) => return Err(DrawRefused::NoMeshPipeline),
    })
}

/// A draw of mesh threadgroups, by the counts in the call or by those in a record.
///
/// The game's record holds the three threadgroup counts and nothing else: its two functions
/// hand the list one record, without a count of records, by a signature of one argument of
/// twelve bytes. Nothing tells the stages the counts of a mesh draw, so nothing has to be
/// told again for bounded ones.
pub(super) fn mesh_draw(
    keeper: &Keeper,
    pipeline: &RenderPipeline,
    asked: AskedDraw,
    record_lies: Option<RecordAsTheGameWroteIt>,
) -> Result<DrawOfTheList, DrawRefused> {
    let [threads_per_object_threadgroup, threads_per_mesh_threadgroup] = pipeline.mesh_threads.ok_or(DrawRefused::NoMeshPipeline)?;
    if threads_per_object_threadgroup.contains(&0) || threads_per_mesh_threadgroup.contains(&0) {
        return Err(DrawRefused::MeshThreadsWithoutThreads);
    }
    match asked {
        AskedDraw::MeshThreadgroups(threadgroup_counts) => Ok(DrawOfTheList::Command(InPass::Render(Command::DrawMeshThreadgroups {
            threadgroup_counts,
            threads_per_object_threadgroup,
            threads_per_mesh_threadgroup,
        }))),
        AskedDraw::MeshThreadgroupsInRecord(_) => by_a_bounded_copy(
            keeper,
            record_lies,
            MESH_THREADGROUPS_RECORD_BYTE_COUNT,
            parameters_for_mesh_threadgroups(),
            DrawnByTheResults::MeshThreadgroups {
                threads_per_object_threadgroup,
                threads_per_mesh_threadgroup,
            },
        ),
        AskedDraw::Vertices { .. } | AskedDraw::Indexed { .. } | AskedDraw::VerticesInRecord(_) | AskedDraw::IndexedInRecord(_) => {
            Err(DrawRefused::MeshPipelineForPrimitives)
        }
    }
}
