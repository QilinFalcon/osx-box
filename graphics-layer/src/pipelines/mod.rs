//! The layer's own pipelines: made from what the shader translation hands over for a pipeline
//! of the game, kept with the game's object, and gone with it.
//!
//! The translation makes no Metal object and the layer translates no shader. Between them
//! stands `graphics_layer_metal::translated_pipeline`.
mod compute;
pub mod names;
mod ready_made;
mod render;

pub use compute::ComputePipelineOfTheLayer;
pub use render::RenderPipelineOfTheLayer;

use crate::pass::bound::PipelineObject;
use crate::pass::host::{ComputePipeline, PassHost, RenderPipeline};
use crate::translation::pipeline_state::{AttachedFormats, StateNotKnown};
use graphics_layer_metal::arguments::LaidOutStage;
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pipeline_description::{PipelineMaker, PipelineNotMade};
use graphics_layer_metal::translated_pipeline::TranslatedPipeline;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoPipeline {
    /// The game's description has something the layer has no word of Metal's for.
    State(StateNotKnown),
    /// A stage of rectangles that takes not even one of them.
    NoRoomForARectangle,
    /// Metal does not make it, in its own words.
    NotMade(PipelineNotMade),
    /// Asked again for other targets, the translation had it no more.
    NotTranslatedAgain,
    /// The game's object holds none: not made yet, or refused when it was made.
    NoneWithTheObject,
    /// A draw with a compute pipeline's object, or a dispatch with a render pipeline's.
    OfTheOtherKind,
}

impl From<StateNotKnown> for NoPipeline {
    fn from(why: StateNotKnown) -> Self {
        Self::State(why)
    }
}

impl From<PipelineNotMade> for NoPipeline {
    fn from(why: PipelineNotMade) -> Self {
        Self::NotMade(why)
    }
}

/// What the game's pipeline object holds of the layer's. Dropped with the object, it lets
/// Metal's pipelines go: the game frees no pipeline a frame still on the GPU uses.
#[derive(Debug)]
pub enum PipelineOfTheLayer {
    Compute(ComputePipelineOfTheLayer),
    Render(RenderPipelineOfTheLayer),
}

impl PipelineOfTheLayer {
    /// Takes as long as Metal's compiler does: for a thread no draw waits for. A render
    /// pipeline is made for the target formats the game named.
    pub fn make(maker: &'static dyn PipelineMaker, translated: TranslatedPipeline) -> Result<Self, NoPipeline> {
        match translated {
            TranslatedPipeline::Compute {
                program,
                threads_per_threadgroup,
            } => ComputePipelineOfTheLayer::make(maker, program, threads_per_threadgroup).map(Self::Compute),
            TranslatedPipeline::Render(translated) => RenderPipelineOfTheLayer::make(maker, translated).map(Self::Render),
        }
    }
}

/// The pipeline a dispatch of the game's `pipeline` runs.
pub fn compute_pipeline(host: &dyn PassHost, pipeline: PipelineObject) -> Result<ComputePipeline, NoPipeline> {
    match &*host.pipeline_of_the_layer(pipeline).ok_or(NoPipeline::NoneWithTheObject)? {
        PipelineOfTheLayer::Compute(compute) => Ok(ComputePipeline {
            handle: compute.handle,
            threads_per_threadgroup: compute.threads_per_threadgroup,
        }),
        PipelineOfTheLayer::Render(_) => Err(NoPipeline::OfTheOtherKind),
    }
}

/// What the program of the game's compute `pipeline` loads and writes of memory; not known where the layer has
/// no such pipeline.
pub fn memory_use_of_a_compute_pipeline(host: &dyn PassHost, pipeline: PipelineObject) -> graphics_layer_metal::memory_use::MemoryUseOfStages {
    match host.pipeline_of_the_layer(pipeline).as_deref() {
        Some(PipelineOfTheLayer::Compute(compute)) => compute.memory_use,
        _ => graphics_layer_metal::memory_use::MemoryUseOfStages::NOT_KNOWN,
    }
}

/// The pipeline a draw of the game's `pipeline` runs in a pass with `attached`.
pub fn render_pipeline(
    host: &dyn PassHost,
    pipeline: PipelineObject,
    attached: &AttachedFormats,
) -> Result<Arc<RenderPipeline>, NoPipeline> {
    match &*host.pipeline_of_the_layer(pipeline).ok_or(NoPipeline::NoneWithTheObject)? {
        PipelineOfTheLayer::Render(render) => render.for_a_pass(attached, || host.translated_again(pipeline)),
        PipelineOfTheLayer::Compute(_) => Err(NoPipeline::OfTheOtherKind),
    }
}

/// What the draws of one pass with one pipeline of the game run with, looked up for the first
/// of them. The threads that record share the counts and the lock of a pipeline, so each draw
/// that asks again waits for the others. The game lets go of no pipeline an open list uses.
#[derive(Clone, Debug)]
pub struct PipelineOfDraws {
    pub object: PipelineObject,
    of_the_layer: Arc<PipelineOfTheLayer>,
    pub render: Arc<RenderPipeline>,
}

impl PipelineOfDraws {
    pub fn look_up(host: &dyn PassHost, object: PipelineObject, attached: &AttachedFormats) -> Result<Self, NoPipeline> {
        let of_the_layer = host.pipeline_of_the_layer(object).ok_or(NoPipeline::NoneWithTheObject)?;
        let render = match &*of_the_layer {
            PipelineOfTheLayer::Render(render) => render.for_a_pass(attached, || host.translated_again(object))?,
            PipelineOfTheLayer::Compute(_) => return Err(NoPipeline::OfTheOtherKind),
        };
        Ok(Self {
            object,
            of_the_layer,
            render,
        })
    }

    /// Where the bytes `stage` reads its arguments from get each word, as the shader
    /// translation said it.
    pub fn layout_of(&self, stage: RenderStage) -> Option<&LaidOutStage> {
        match &*self.of_the_layer {
            PipelineOfTheLayer::Render(render) => render.layout_of(stage),
            PipelineOfTheLayer::Compute(_) => None,
        }
    }
}

/// The same of the one program of a compute pipeline.
pub fn layout_of_a_compute_pipeline(host: &dyn PassHost, pipeline: PipelineObject) -> Option<Arc<LaidOutStage>> {
    match &*host.pipeline_of_the_layer(pipeline)? {
        PipelineOfTheLayer::Compute(compute) => compute.layout.clone(),
        PipelineOfTheLayer::Render(_) => None,
    }
}

#[cfg(test)]
pub(crate) mod made_up;
