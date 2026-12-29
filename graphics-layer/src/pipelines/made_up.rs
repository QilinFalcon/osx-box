//! A maker for the tests: pipelines numbered from 1 in the order they are asked for.
use super::{PipelineOfTheLayer, RenderPipelineOfTheLayer};
use crate::pass::host::RenderPipeline;
use graphics_layer_metal::arguments::LaidOutStage;
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::list::{PipelineHandle, Size};
use graphics_layer_metal::memory_use::MemoryUseOfStages;
use graphics_layer_metal::pipeline_description::{
    FunctionInALibrary, MadeRenderPipeline, PipelineMaker, PipelineNotMade, RenderPipelineDescription,
};
use graphics_layer_metal::translated_pipeline::{TranslatedFunction, TranslatedProgram};
use std::ffi::CString;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub(super) fn function(name: &str) -> TranslatedFunction {
    TranslatedFunction {
        library: Vec::new(),
        name: CString::new(name).unwrap(),
    }
}

pub(super) fn program(name: &str) -> TranslatedProgram {
    TranslatedProgram {
        name: name.into(),
        function: function(name),
        layout: None,
        memory_use: MemoryUseOfStages::default(),
    }
}

/// What a host of the tests of the passes keeps with a pipeline object of the game: `render`
/// as it is said, whatever a pass attaches, with `layout_of` each of its stages.
pub(crate) fn render_pipeline_of_the_layer(
    render: RenderPipeline,
    layout_of: impl Fn(RenderStage) -> Option<Arc<LaidOutStage>>,
) -> Arc<PipelineOfTheLayer> {
    let layouts = RenderStage::ALL.map(|stage| (stage, layout_of(stage))).to_vec();
    Arc::new(PipelineOfTheLayer::Render(RenderPipelineOfTheLayer::made_up(render, layouts)))
}

#[derive(Debug, Default)]
pub(crate) struct MadeUpMaker {
    made: AtomicU64,
    refuses: AtomicBool,
    let_go: Mutex<Vec<PipelineHandle>>,
}

impl MadeUpMaker {
    /// The layer's maker stands as long as the process does.
    pub(crate) fn leaked() -> &'static Self {
        Box::leak(Box::default())
    }

    pub(super) fn refuse(&self) {
        self.refuses.store(true, Ordering::Relaxed);
    }

    pub(super) fn made_count(&self) -> u64 {
        self.made.load(Ordering::Relaxed)
    }

    pub(super) fn let_go(&self) -> Vec<PipelineHandle> {
        self.let_go.lock().unwrap().clone()
    }

    fn next(&self) -> Result<PipelineHandle, PipelineNotMade> {
        if self.refuses.load(Ordering::Relaxed) {
            return Err(PipelineNotMade("refused".into()));
        }
        Ok(PipelineHandle(self.made.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

impl PipelineMaker for MadeUpMaker {
    fn make_compute_pipeline(&self, _: FunctionInALibrary, _: Size) -> Result<PipelineHandle, PipelineNotMade> {
        self.next()
    }

    fn make_render_pipeline(&self, _: &RenderPipelineDescription) -> Result<MadeRenderPipeline, PipelineNotMade> {
        Ok(MadeRenderPipeline {
            handle: self.next()?,
            most_threads_per_object_threadgroup: 64,
        })
    }

    fn let_a_pipeline_go(&self, pipeline: PipelineHandle) {
        self.let_go.lock().unwrap().push(pipeline);
    }
}
