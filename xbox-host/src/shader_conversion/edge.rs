//! The device's two makers of a pipeline as the game calls them, the object the game holds
//! for each, and what the layer asks of it.
use super::description::{self, COMPUTE_BYTE_COUNT, Named, NotDescribed};
use super::part::{Container, Part};
use super::pipelines::{Asked, Pipeline, Pipelines};
use crate::refusals::refuse;
use crate::xbox_system::answers::{Method, table};
use crate::xbox_system::codes::{Code, DONE, WRONG_ARGUMENT};
use graphics_layer::pass::bound::PipelineObject;
use graphics_layer::pass::host::PassHost;
use graphics_layer::pipelines::PipelineOfTheLayer;
use graphics_layer::platform::device::PipelinesOfTheHost;
use graphics_layer::platform::device_object::InterfaceName;
use graphics_layer_metal::present::PipelinesBeingMade;
use graphics_layer_metal::translated_pipeline::TranslatedRenderPipeline;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

static PIPELINES: OnceLock<Pipelines> = OnceLock::new();

/// Before the game asks for its first pipeline. False where they stood before.
pub fn stand(pipelines: Pipelines) -> bool {
    PIPELINES.set(pipelines).is_ok()
}

/// Pipelines are still built for the first time, and the player had better wait.
pub fn is_building() -> bool {
    let (built, all) = building();
    built < all
}

/// How many are built, and of how many.
pub fn building() -> (usize, usize) {
    PIPELINES.get().map_or((0, 0), Pipelines::building)
}

/// For the record of a run.
pub fn report() -> String {
    PIPELINES.get().map(Pipelines::report).unwrap_or_default()
}

pub fn status() -> String {
    PIPELINES.get().map(Pipelines::status).unwrap_or_default()
}

/// What the game holds: it counts its references and calls nothing else.
#[repr(C)]
struct Object {
    methods: &'static Method,
    references: AtomicU32,
    pipeline: Arc<Pipeline>,
}

static METHODS: [Method; 16] = table(&[(0x08, Method(add_reference as *const c_void)), (0x10, Method(release as *const c_void))]);

unsafe extern "system" fn add_reference(this: *const Object) -> u32 {
    // SAFETY: the game calls it on an object it holds.
    unsafe { &*this }.references.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn release(this: *mut Object) -> u32 {
    // SAFETY: as above.
    let left = unsafe { &*this }.references.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: made by `Box::into_raw` in `give`, and nobody holds it any more.
        let object = unsafe { Box::from_raw(this) };
        PIPELINES.get().inspect(|pipelines| pipelines.forget(&object.pipeline));
    }
    left
}

/// # Safety
/// `out` is the game's place for the object, or null.
unsafe fn give(asked: Result<Asked, NotDescribed>, out: *mut *mut c_void) -> Code {
    let (asked, pipelines) = match (asked, PIPELINES.get()) {
        (Ok(asked), Some(pipelines)) if !out.is_null() => (asked, pipelines),
        (Err(why), _) => {
            refuse("a description of a pipeline", why);
            return WRONG_ARGUMENT;
        }
        _ => {
            refuse("a pipeline", "there is no place for it, or nobody makes any yet");
            return WRONG_ARGUMENT;
        }
    };
    let object = Object { methods: &METHODS[0], references: AtomicU32::new(1), pipeline: pipelines.ask(asked) };
    // SAFETY: as the caller says.
    unsafe { out.write(Box::into_raw(Box::new(object)).cast()) };
    DONE
}

/// # Safety
/// The bytes are the game's and stand during its call.
unsafe fn copy(program: Named) -> Container {
    // SAFETY: as the caller says.
    unsafe { std::slice::from_raw_parts(program.at as *const u8, program.count as usize) }.into()
}

/// # Safety
/// The game's call.
unsafe extern "system" fn compute(
    _device: usize,
    description: *const c_void,
    _flags: u32,
    _: *const u8,
    _: *const InterfaceName,
    out: *mut *mut c_void,
) -> Code {
    // SAFETY: the game's description, and the program it names.
    unsafe {
        let program = description::compute(&*description.cast::<[u8; COMPUTE_BYTE_COUNT]>());
        give(program.map(|program| Asked::Compute(Part::Alone(copy(program)))), out)
    }
}

/// # Safety
/// The game's call.
unsafe extern "system" fn from_a_stream(
    _device: usize,
    description: *const c_void,
    _: *const InterfaceName,
    out: *mut *mut c_void,
) -> Code {
    // SAFETY: the game's stream, and the programs, elements and names its parts name.
    unsafe {
        let [byte_count, stream] = description.cast::<[usize; 2]>().read();
        let described = description::render(std::slice::from_raw_parts(stream as *const u8, byte_count)).map(|mut described| {
            described.state.vertex_elements = described.elements.map_or(vec![], |elements| description::vertex_elements(elements));
            Asked::render(described, |program| copy(program))
        });
        give(described, out)
    }
}

pub const MAKERS: PipelinesOfTheHost = PipelinesOfTheHost {
    compute,
    from_a_stream,
    being_made: || PIPELINES.get().map_or(PipelinesBeingMade { made: 0, asked: 0 }, Pipelines::being_made),
};

/// The pipelines behind the game's objects, for the passes of the layer.
#[derive(Debug)]
pub struct BehindTheObjects;

/// Every pipeline the game binds is one the device gave it, so it is an `Object`.
fn behind(object: PipelineObject) -> Option<(&'static Pipelines, Arc<Pipeline>)> {
    let object = object.0 as *const Object;
    // SAFETY: the game binds only what it holds, and holds it until the GPU has done with it.
    let pipeline = unsafe { object.as_ref() }?.pipeline.clone();
    Some((PIPELINES.get()?, pipeline))
}

impl PassHost for BehindTheObjects {
    fn pipeline_of_the_layer(&self, object: PipelineObject) -> Option<Arc<PipelineOfTheLayer>> {
        let (pipelines, pipeline) = behind(object)?;
        pipelines.of_the_layer(&pipeline)
    }

    fn translated_again(&self, object: PipelineObject) -> Option<TranslatedRenderPipeline> {
        let (pipelines, pipeline) = behind(object)?;
        pipelines.translated_again(&pipeline)
    }
}
