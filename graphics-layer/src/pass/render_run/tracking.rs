//! What the list of a pass has set already, for the commands after it. The layer's own
//! tracking, against its own list: a command is recorded only for what differs.
use crate::pass::bound::BoundBuffer;
use crate::pass::host::Heaps;
use graphics_layer_metal::list::{PipelineHandle, RenderStage, UploadOffset};
use graphics_layer_metal::render_pass::{DepthBounds, FixedState, MOST_ARGUMENT_TABLE_BUFFER_BINDINGS, ScissorRectangle, Viewport};

/// A vertex buffer as a binding holds it: the memory of the game, and its stride. Not where
/// that memory is for the GPU, which is not known before the list is submitted.
pub type VertexBufferSet = (BoundBuffer, u32);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetInTheList {
    pub pipeline: Option<PipelineHandle>,
    pub fixed_state: Option<FixedState>,
    pub viewport: Option<Viewport>,
    pub scissor: Option<ScissorRectangle>,
    pub stencil_reference: Option<u32>,
    pub blend_colour: Option<[f32; 4]>,
    pub depth_bounds: Option<DepthBounds>,
    /// By the buffer binding of the vertex stage's argument table.
    pub vertex_buffers: [Option<VertexBufferSet>; MOST_ARGUMENT_TABLE_BUFFER_BINDINGS as usize],
    /// Where in the upload bytes of the list the arguments of each stage lie, and how many
    /// bytes they are. By stage, in the order of `RenderStage::ALL`.
    pub arguments: [Option<(UploadOffset, usize)>; RenderStage::ALL.len()],
    /// The same of the parameters of the last step.
    pub step_parameters: Option<(UploadOffset, usize)>,
    /// By stage, in the same order.
    pub heaps: [Option<Heaps>; RenderStage::ALL.len()],
}

/// Notes `value` as set. True if the list has to be told, because it holds another value or none.
pub fn differs<Value: PartialEq>(set: &mut Option<Value>, value: Value) -> bool {
    if set.as_ref() == Some(&value) {
        return false;
    }
    *set = Some(value);
    true
}
