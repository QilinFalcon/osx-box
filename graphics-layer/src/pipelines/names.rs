//! Which programs of the game a pipeline of the layer runs, by the pipeline's handle: for
//! whoever writes down what a frame did (`frame_book::written`). A program's name is the
//! translation's, the same in every run.
use graphics_layer_metal::list::PipelineHandle;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

static NAMES: Mutex<Option<HashMap<u64, Vec<Arc<str>>>>> = Mutex::new(None);

fn names() -> MutexGuard<'static, Option<HashMap<u64, Vec<Arc<str>>>>> {
    NAMES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn a_pipeline_is_made(pipeline: PipelineHandle, programs: Vec<Arc<str>>) {
    names().get_or_insert_default().insert(pipeline.0, programs);
}

/// To be called before the pipeline is let go: its handle may be another's from then on.
pub(super) fn a_pipeline_goes(pipeline: PipelineHandle) {
    if let Some(names) = names().as_mut() {
        names.remove(&pipeline.0);
    }
}

/// The names of its programs, the pixel program last; nothing for a pipeline of the layer's own.
pub fn programs_of(pipeline: u64) -> Option<String> {
    names().as_ref()?.get(&pipeline).map(|programs| programs.join("+"))
}

/// The pipelines that run `programs`, as `programs_of` says them: one for each set of formats.
pub fn pipelines_of(programs: &str) -> Vec<u64> {
    let names = names();
    let run_them = |names: &&Vec<Arc<str>>| names.iter().map(|name| &**name).eq(programs.split('+'));
    names.iter().flatten().filter(|(_, names)| run_them(names)).map(|(pipeline, _)| *pipeline).collect()
}
