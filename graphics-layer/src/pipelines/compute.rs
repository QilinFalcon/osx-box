//! A compute pipeline of the layer.
use super::{NoPipeline, names, ready_made};
use graphics_layer_metal::arguments::LaidOutStage;
use graphics_layer_metal::list::{PipelineHandle, Size};
use graphics_layer_metal::memory_use::MemoryUseOfStages;
use graphics_layer_metal::pipeline_description::PipelineMaker;
use graphics_layer_metal::translated_pipeline::TranslatedProgram;
use std::sync::Arc;

#[derive(Debug)]
pub struct ComputePipelineOfTheLayer {
    maker: &'static dyn PipelineMaker,
    pub handle: PipelineHandle,
    pub threads_per_threadgroup: Size,
    pub layout: Option<Arc<LaidOutStage>>,
    /// What the program loads and writes of memory, by class.
    pub memory_use: MemoryUseOfStages,
}

impl ComputePipelineOfTheLayer {
    pub(super) fn make(
        maker: &'static dyn PipelineMaker,
        program: TranslatedProgram,
        threads_per_threadgroup: Size,
    ) -> Result<Self, NoPipeline> {
        let handle = maker.make_compute_pipeline(ready_made::of_this_run().function_of(&program), threads_per_threadgroup)?;
        names::a_pipeline_is_made(handle, vec![program.name]);
        Ok(Self {
            maker,
            handle,
            threads_per_threadgroup,
            memory_use: program.memory_use,
            layout: program.layout,
        })
    }
}

impl Drop for ComputePipelineOfTheLayer {
    fn drop(&mut self) {
        names::a_pipeline_goes(self.handle);
        self.maker.let_a_pipeline_go(self.handle);
    }
}

#[cfg(test)]
mod tests {
    use super::super::made_up::{MadeUpMaker, program};
    use super::*;

    #[test]
    fn the_pipeline_goes_with_its_holder() {
        let maker = MadeUpMaker::leaked();
        let made = ComputePipelineOfTheLayer::make(maker, program("numbers"), [8, 8, 1]).unwrap();
        assert_eq!((made.handle, made.threads_per_threadgroup), (PipelineHandle(1), [8, 8, 1]));
        assert_eq!(maker.let_go(), []);
        drop(made);
        assert_eq!(maker.let_go(), [PipelineHandle(1)]);
    }
}
