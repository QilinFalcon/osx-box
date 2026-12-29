//! The game's pipelines from the call that asks for one to the layer's pipeline of it.
//!
//! The call copies the programs and goes on. The steps run in the workshop; a part that is
//! kept on the disk skips the first two. Every pipeline is built once and its finished code kept
//! (`built_ahead`). The game asks for some 58,000 and has drawn with 2,200 of them in all runs,
//! and Metal's cost 25 KB each before their code. So one that no run has drawn with rests when
//! its code is kept, and the first draw that asks for it finds that. What a draw asks of a pipeline that is not that far is counted and brings it to the front
//! of the line, and every pipeline a draw asked for is written down for the next run.
use super::built_ahead::BuiltAhead;
use super::converter::Target;
use super::description::{self, Named, RECTANGLES, RenderDescription};
use super::known_keys::{KnownKeys, Key};
use super::kept_parts::KeptParts;
use super::line::Step;
use super::part::{Container, ConvertedProgram, NotConverted, Part};
use super::stage::{NotTranslated, TranslatedStage};
use super::workshop::{Work, Workshop};
use crate::refusals::refuse;
use graphics_layer::pipelines::{NoPipeline, PipelineOfTheLayer};
use graphics_layer_metal::pipeline_description::PipelineMaker;
use graphics_layer_metal::present::PipelinesBeingMade;
use graphics_layer_metal::translated_pipeline::{DescribedState, TranslatedGeometry, TranslatedPipeline, TranslatedRenderPipeline};
use std::collections::{HashMap, HashSet};
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstStage {
    Vertex,
    Mesh,
    Rectangles,
}

/// A pipeline as the game asked for it. The programs of its parts, one behind the other, are
/// those of its stages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    Compute(Part),
    Render { first: FirstStage, parts: Vec<Part>, state: DescribedState },
}

impl Asked {
    /// `copy` copies a program out of the game's memory. The elements of the layout stand in
    /// the description's state already.
    pub fn render(described: RenderDescription, copy: impl Fn(Named) -> Container) -> Self {
        let has_a_second_source = described.has_a_second_source();
        let (state, pixel) = (described.state, described.pixel.map(&copy));
        let (first, part, pixel) = match described.first {
            description::FirstStage::Mesh(mesh) => (FirstStage::Mesh, Part::Mesh { mesh: copy(mesh), pixel, has_a_second_source }, None),
            description::FirstStage::Vertex(vertex) if state.topology == RECTANGLES => {
                (FirstStage::Rectangles, Part::Rectangles { vertex: copy(vertex), elements: state.vertex_elements.clone() }, pixel)
            }
            description::FirstStage::Vertex(vertex) => (FirstStage::Vertex, Part::Alone(copy(vertex)), pixel),
        };
        let pixel = pixel.map(|program| Part::Pixel { program, has_a_second_source });
        Self::Render { first, parts: [Some(part), pixel].into_iter().flatten().collect(), state }
    }
}

/// What the parts are put together to.
#[derive(Clone, Debug)]
enum Shape {
    Compute,
    Render(FirstStage, DescribedState),
}

#[derive(Debug)]
enum PartInWork {
    Asked(Part),
    Translated(Part, Vec<TranslatedStage>),
    Converted(Vec<ConvertedProgram>),
}

/// One pipeline of the game's. Whoever holds it can ask for the layer's.
#[derive(Debug)]
pub struct Pipeline {
    number: u64,
    key: Key,
    shape: Shape,
    /// What its parts are kept by.
    kept_by: Vec<blake3::Hash>,
    in_work: Mutex<Vec<PartInWork>>,
    /// An earlier run drew with it, or it is for a dispatch, of which there are few.
    is_made_ahead: bool,
    /// Its finished code is kept by this.
    code_key: Key,
    /// It is the one of its kind that is built for the disk.
    is_built_ahead: bool,
    /// Its finished code and all its parts are kept, and the first draw makes it.
    is_at_rest: AtomicBool,
    /// Nothing inside for one that was refused.
    made: OnceLock<Option<Arc<PipelineOfTheLayer>>>,
    was_asked_for: AtomicBool,
}

#[derive(Debug, thiserror::Error)]
enum Refused {
    #[error(transparent)]
    NotTranslated(#[from] NotTranslated),
    #[error(transparent)]
    NotConverted(#[from] NotConverted),
    #[error("a program of it is missing")]
    NoProgram,
    #[error("the layer: {0:?}")]
    ByTheLayer(NoPipeline),
}

fn put_together(shape: &Shape, programs: Vec<ConvertedProgram>) -> Result<TranslatedPipeline, Refused> {
    let mut programs = programs.into_iter();
    let mut next = || programs.next().ok_or(Refused::NoProgram);
    let program = next()?;
    let (first, state) = match shape {
        Shape::Compute => {
            return Ok(TranslatedPipeline::Compute { threads_per_threadgroup: program.said.threads, program: program.program()? });
        }
        Shape::Render(first, state) => (first, state.clone()),
    };
    let geometry = match first {
        FirstStage::Vertex => TranslatedGeometry::Vertex { inputs: program.said.inputs(), program: program.program()? },
        FirstStage::Mesh => TranslatedGeometry::Mesh { threads_per_threadgroup: program.said.threads, program: program.program()? },
        FirstStage::Rectangles => TranslatedGeometry::Rectangles(program.rectangles(next()?)?),
    };
    let fragment = programs.next().map(ConvertedProgram::program).transpose()?;
    Ok(TranslatedPipeline::Render(TranslatedRenderPipeline { geometry, fragment, state }))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The parts that are converted now: many pipelines share one, and it is converted once.
#[derive(Default)]
struct BeingConverted {
    parts: Mutex<HashSet<blake3::Hash>>,
    changed: Condvar,
}

struct AloneWith<'a>(&'a BeingConverted, blake3::Hash);

impl BeingConverted {
    fn alone_with(&self, part: blake3::Hash) -> AloneWith<'_> {
        let mut parts = lock(&self.parts);
        while !parts.insert(part) {
            parts = self.changed.wait(parts).unwrap_or_else(PoisonError::into_inner);
        }
        AloneWith(self, part)
    }
}

impl Drop for AloneWith<'_> {
    fn drop(&mut self) {
        lock(&self.0.parts).remove(&self.1);
        self.0.changed.notify_all();
    }
}

/// What the workshop's threads share.
struct Steps {
    target: Target,
    maker: &'static dyn PipelineMaker,
    kept: KeptParts,
    being_converted: BeingConverted,
    /// Nothing where finished code cannot be kept.
    ahead: Option<Mutex<BuiltAhead>>,
    in_work: Mutex<HashMap<u64, Arc<Pipeline>>>,
}

impl Steps {
    /// `next`, unless that is to be made and the pipeline waits for a draw with that.
    fn or_rest(pipeline: &Pipeline, next: Step) -> Option<Step> {
        if next != Step::Make || pipeline.is_made_ahead || pipeline.is_built_ahead {
            return Some(next);
        }
        Self::rest(pipeline);
        None
    }

    fn rest(pipeline: &Pipeline) {
        lock(&pipeline.in_work).clear();
        pipeline.is_at_rest.store(true, Ordering::Release);
    }

    /// `pipeline` was built for the disk, or refused, which it would be again.
    fn is_built(&self, pipeline: &Pipeline) {
        let Some(ahead) = self.ahead.as_ref().filter(|_| pipeline.is_built_ahead) else { return };
        let finished = {
            let mut ahead = lock(ahead);
            ahead.is_built(pipeline.code_key);
            ahead.finished()
        };
        self.write(ahead, finished);
    }

    fn is_not_wanted(&self, pipeline: &Pipeline) {
        let Some(ahead) = self.ahead.as_ref().filter(|_| pipeline.is_built_ahead) else { return };
        lock(ahead).is_not_wanted(pipeline.code_key);
    }

    /// The keys are written after the code, so that a run that ends in between only looks again.
    fn write(&self, ahead: &Mutex<BuiltAhead>, finished: Option<HashSet<Key>>) {
        let Some(keys) = finished else { return };
        let Some(built_count) = self.maker.write_finished_code() else {
            return refuse("keeping finished code", "it could not be written");
        };
        eprintln!("host: {} pipelines are ready, {built_count} of all built in this run", keys.len());
        if let Err(why) = lock(ahead).are_kept(&keys) {
            refuse("writing down what is built", why.kind());
        }
    }

    /// Of the parts on the disk.
    fn put_together_again(&self, pipeline: &Pipeline) -> Result<TranslatedPipeline, Refused> {
        let parts: Option<Vec<_>> = pipeline.kept_by.iter().map(|kept_by| self.kept.get(*kept_by)).collect();
        put_together(&pipeline.shape, parts.ok_or(Refused::NoProgram)?.concat())
    }

    fn of_the_layer(&self, translated: TranslatedPipeline) -> Result<Arc<PipelineOfTheLayer>, Refused> {
        PipelineOfTheLayer::make(self.maker, translated).map(Arc::new).map_err(Refused::ByTheLayer)
    }

    fn translate(&self, pipeline: &Pipeline) -> Result<Step, Refused> {
        let mut next = Step::Make;
        for (part, kept_by) in lock(&pipeline.in_work).iter_mut().zip(&pipeline.kept_by) {
            let PartInWork::Asked(asked) = &*part else { continue };
            let began = std::time::Instant::now();
            let kept = self.kept.get(*kept_by);
            let which = usize::from(kept.is_none());
            let translated = match kept {
                Some(programs) => Ok(PartInWork::Converted(programs)),
                None => asked.translated().map(|stages| PartInWork::Translated(asked.clone(), stages)),
            };
            TRANSLATE_STEP[which][0].fetch_add(1, Ordering::Relaxed);
            TRANSLATE_STEP[which][1].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
            if translated.is_err() {
                TRANSLATE_STEP[2][0].fetch_add(1, Ordering::Relaxed);
            }
            if which == 1 {
                next = Step::Convert;
            }
            *part = translated?;
        }
        Ok(next)
    }

    fn convert(&self, pipeline: &Pipeline) -> Result<Step, Refused> {
        for (part, kept_by) in lock(&pipeline.in_work).iter_mut().zip(&pipeline.kept_by) {
            let PartInWork::Translated(asked, stages) = part else { continue };
            // Another pipeline with the same part may be converted now, or have been since.
            let _alone = self.being_converted.alone_with(*kept_by);
            let programs = match self.kept.get(*kept_by) {
                Some(programs) => programs,
                None => {
                    let programs = asked.converted(std::mem::take(stages), self.target)?;
                    self.kept.keep(*kept_by, &programs);
                    programs
                }
            };
            *part = PartInWork::Converted(programs);
        }
        Ok(Step::Make)
    }

    fn make(&self, pipeline: &Pipeline) -> Result<Arc<PipelineOfTheLayer>, Refused> {
        let parts = std::mem::take(&mut *lock(&pipeline.in_work));
        let programs = parts.into_iter().flat_map(|part| if let PartInWork::Converted(programs) = part { programs } else { vec![] });
        self.of_the_layer(put_together(&pipeline.shape, programs.collect())?)
    }
}

/// The step that translates, counted: parts read from what is kept, parts translated anew, each with its
/// microseconds, and translations refused.
static TRANSLATE_STEP: [[std::sync::atomic::AtomicU64; 2]; 3] = [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; 3];

impl Work for Steps {
    fn run(&self, number: u64, step: Step) -> Option<Step> {
        // Gone where the game has let go of it.
        let pipeline = lock(&self.in_work).get(&number).cloned()?;
        let done = match step {
            Step::Translate => self.translate(&pipeline).map(|next| Self::or_rest(&pipeline, next)),
            Step::Convert => self.convert(&pipeline).map(|next| Self::or_rest(&pipeline, next)),
            Step::Make => self.make(&pipeline).map(|made| {
                if pipeline.is_made_ahead {
                    let _ = pipeline.made.set(Some(made));
                } else {
                    Self::rest(&pipeline);
                }
                None
            }),
        };
        let next = done.unwrap_or_else(|why| {
            refuse("a pipeline", why);
            lock(&pipeline.in_work).clear();
            let _ = pipeline.made.set(None);
            None
        });
        if next.is_none() {
            lock(&self.in_work).remove(&number);
            self.is_built(&pipeline);
        }
        next
    }
}

/// Of the hashes of its parts, in their order, and what they are put together to.
fn key_of(parts: impl Iterator<Item = blake3::Hash>, shape: &Shape) -> Key {
    let mut hash = blake3::Hasher::new();
    for part in parts {
        hash.update(part.as_bytes());
    }
    hash.update(format!("{shape:?}").as_bytes());
    let mut key = [0; size_of::<Key>()];
    hash.finalize_xof().fill(&mut key);
    Key::from_le_bytes(key)
}

pub struct Pipelines {
    steps: Arc<Steps>,
    workshop: Workshop,
    drawn_before: Mutex<KnownKeys>,
    /// When, and how long the draw waited.
    made_in_a_draw: Mutex<Vec<(SystemTime, Duration)>>,
    last_number: AtomicU64,
    /// Also those no run has drawn with are built for the disk.
    everything_ahead: bool,
}

impl Pipelines {
    /// `folder` is the host's own, for what is kept from run to run.
    pub fn open(folder: &Path, target: Target, converters: NonZeroUsize, maker: &'static dyn PipelineMaker, everything_ahead: bool) -> io::Result<Self> {
        let kept = KeptParts::open(&folder.join("programs"))?;
        let drawn_before = Mutex::new(KnownKeys::open(&folder.join("drawn_before"))?);
        let ahead = match maker.keep_finished_code_in(&folder.join("finished")) {
            Some(code) => Some(Mutex::new(BuiltAhead::open(&code.folder.join("keys"), code.is_whole)?)),
            None => {
                refuse("keeping finished code", "Metal has no folder for it");
                None
            }
        };
        let steps = Arc::new(Steps { target, maker, kept, ahead, being_converted: BeingConverted::default(), in_work: Mutex::default() });
        Ok(Self { workshop: Workshop::open(steps.clone(), converters)?, steps, drawn_before, made_in_a_draw: Mutex::default(), last_number: AtomicU64::new(0), everything_ahead })
    }

    /// The game asks for a pipeline and does not wait for it.
    pub fn ask(&self, asked: Asked) -> Arc<Pipeline> {
        let (shape, parts) = match asked {
            Asked::Compute(part) => (Shape::Compute, vec![part]),
            Asked::Render { first, parts, state } => (Shape::Render(first, state), parts),
        };
        let key = key_of(parts.iter().map(Part::identity), &shape);
        let kept_by: Vec<_> = parts.iter().map(|part| part.key(self.steps.target)).collect();
        let code_key = key_of(kept_by.iter().copied(), &shape);
        let was_drawn_before = lock(&self.drawn_before).contains(key);
        let is_made_ahead = was_drawn_before || matches!(shape, Shape::Compute);
        let is_built_ahead = (self.everything_ahead || is_made_ahead) && self.steps.ahead.as_ref().is_some_and(|ahead| lock(ahead).is_to_be_built(code_key));
        // Nothing is left to do for it before a draw asks, as for nearly all from the second start on.
        let rests = !is_made_ahead && !is_built_ahead && kept_by.iter().all(|part| self.steps.kept.has(*part));
        let pipeline = Arc::new(Pipeline {
            number: self.last_number.fetch_add(1, Ordering::Relaxed) + 1,
            key,
            is_made_ahead,
            is_built_ahead,
            code_key,
            is_at_rest: AtomicBool::new(rests),
            shape,
            kept_by,
            in_work: Mutex::new(if rests { vec![] } else { parts.into_iter().map(PartInWork::Asked).collect() }),
            made: OnceLock::new(),
            was_asked_for: AtomicBool::new(false),
        });
        if rests {
            return pipeline;
        }
        lock(&self.steps.in_work).insert(pipeline.number, pipeline.clone());
        self.workshop.ask(pipeline.number, was_drawn_before);
        pipeline
    }

    /// The game has let go of its object.
    pub fn forget(&self, pipeline: &Pipeline) {
        if lock(&self.steps.in_work).remove(&pipeline.number).is_some() {
            self.steps.is_not_wanted(pipeline);
        }
        self.workshop.forget(pipeline.number);
    }

    /// For a draw or a dispatch, which is left out where this is nothing.
    pub fn of_the_layer(&self, pipeline: &Pipeline) -> Option<Arc<PipelineOfTheLayer>> {
        if !pipeline.was_asked_for.swap(true, Ordering::Relaxed)
            && let Err(why) = lock(&self.drawn_before).note(pipeline.key)
        {
            refuse("writing down a pipeline that is drawn with", why.kind());
        }
        if pipeline.is_at_rest.load(Ordering::Acquire) {
            let make = || self.steps.put_together_again(pipeline).and_then(|translated| self.steps.of_the_layer(translated));
            let make_and_note = || {
                let start = Instant::now();
                let made = make().inspect_err(|why| refuse("a pipeline", why)).ok();
                lock(&self.made_in_a_draw).push((SystemTime::now(), start.elapsed()));
                made
            };
            return pipeline.made.get_or_init(make_and_note).clone();
        }
        let made = pipeline.made.get().cloned().flatten();
        if made.is_none() {
            self.workshop.miss(pipeline.number);
        }
        made
    }

    /// For the layer, to make a render pipeline once more for other targets.
    pub fn translated_again(&self, pipeline: &Pipeline) -> Option<TranslatedRenderPipeline> {
        match self.steps.put_together_again(pipeline) {
            Ok(TranslatedPipeline::Render(translated)) => Some(translated),
            _ => None,
        }
    }

    /// How many are still to be built once and for all.
    pub fn building(&self) -> (usize, usize) {
        self.steps.ahead.as_ref().map_or((0, 0), |ahead| lock(ahead).progress())
    }

    /// How far the shaders are, for a script that waits for them: the numbers of the loading window, and what is in work.
    pub fn status(&self) -> String {
        let ((built, all), counts) = (self.building(), self.workshop.counts());
        let step = |which: usize, what: usize| TRANSLATE_STEP[which][what].load(Ordering::Relaxed);
        format!(
            "built {built} of {all}\nmade {} of {}\nleft out {}\nparts read from what is kept {} in {} ms\nparts translated anew {} in {} ms, refused {}\n",
            counts.made,
            counts.asked,
            counts.left_out,
            step(0, 0),
            step(0, 1) / 1000,
            step(1, 0),
            step(1, 1) / 1000,
            step(2, 0)
        )
    }

    /// The pipelines a draw waited for, a line each: the time in milliseconds, and how long.
    pub fn report(&self) -> String {
        let line = |(when, took): &(SystemTime, Duration)| {
            let when = when.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
            format!("{when} {took:.1?}\n")
        };
        lock(&self.made_in_a_draw).iter().map(line).collect()
    }

    pub fn being_made(&self) -> PipelinesBeingMade {
        // Only what is built for the first time: the others are found in no time.
        match self.building() {
            (built, all) if built < all => PipelinesBeingMade { made: built as _, asked: all as _ },
            _ => PipelinesBeingMade::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::list::{PipelineHandle, Size};
    use graphics_layer_metal::pipeline_description::{FinishedCode, FunctionInALibrary, MadeRenderPipeline, PipelineNotMade, RenderPipelineDescription};
    use std::time::Duration;

    #[derive(Debug)]
    struct MakesComputeOnly;

    impl PipelineMaker for MakesComputeOnly {
        fn make_compute_pipeline(&self, _: FunctionInALibrary, _: Size) -> Result<PipelineHandle, PipelineNotMade> {
            Ok(PipelineHandle(7))
        }

        fn make_render_pipeline(&self, _: &RenderPipelineDescription) -> Result<MadeRenderPipeline, PipelineNotMade> {
            Err(PipelineNotMade("only compute".into()))
        }

        fn let_a_pipeline_go(&self, _: PipelineHandle) {}
    }

    fn until(what: impl Fn() -> bool) {
        let mut waits = 0;
        while !what() {
            std::thread::sleep(Duration::from_millis(1));
            waits += 1;
            assert!(waits < 20_000, "it does not come");
        }
    }

    #[test]
    fn a_kept_pipeline_is_made_without_the_converter_and_a_broken_one_is_refused() {
        let folder = std::env::temp_dir().join(format!("host-pipelines-{}", std::process::id()));
        let target = Target { converter: 1, gpu_family: 1009 };
        let part = |byte: u8| Part::Alone([byte; 40].into());
        KeptParts::open(&folder.join("programs")).unwrap().keep(part(1).key(target), &vec![ConvertedProgram::default()]);

        let pipelines = Pipelines::open(&folder, target, NonZeroUsize::MIN, &MakesComputeOnly, true).unwrap();
        let [good, broken] = [part(1), part(2)].map(|part| pipelines.ask(Asked::Compute(part)));
        until(|| good.made.get().is_some() && broken.made.get().is_some());
        assert!(matches!(pipelines.of_the_layer(&good).as_deref(), Some(PipelineOfTheLayer::Compute(_))));
        assert!(pipelines.of_the_layer(&broken).is_none());
        until(|| lock(&pipelines.steps.in_work).is_empty());

        let next_run = KnownKeys::open(&folder.join("drawn_before")).unwrap();
        let again = pipelines.ask(Asked::Compute(part(1)));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(next_run.contains(again.key) && next_run.contains(broken.key));
    }

    #[test]
    fn a_pipeline_no_run_has_drawn_with_is_made_in_its_first_draw_and_ahead_in_the_next_run() {
        let folder = std::env::temp_dir().join(format!("host-pipelines-at-rest-{}", std::process::id()));
        let target = Target { converter: 1, gpu_family: 1009 };
        let part = Part::Alone([3; 40].into());
        KeptParts::open(&folder.join("programs")).unwrap().keep(part.key(target), &vec![ConvertedProgram::default()]);
        let asked = || Asked::Render { first: FirstStage::Vertex, parts: vec![part.clone()], state: DescribedState::default() };

        let open = || Pipelines::open(&folder, target, NonZeroUsize::MIN, &MakesComputeOnly, true).unwrap();
        let pipelines = open();
        let pipeline = pipelines.ask(asked());
        assert!(pipeline.is_at_rest.load(Ordering::Acquire), "nothing is left to do for it");
        assert!(lock(&pipelines.steps.in_work).is_empty());
        assert!(pipeline.made.get().is_none());
        assert!(pipelines.of_the_layer(&pipeline).is_none(), "this maker refuses it");
        assert!(pipeline.made.get().is_some());
        let ahead = open().ask(asked());
        until(|| ahead.made.get().is_some());
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(ahead.is_made_ahead);
    }

    /// Like the library, it has a place for finished code.
    #[derive(Debug)]
    struct KeepsCode;

    impl PipelineMaker for KeepsCode {
        fn make_compute_pipeline(&self, function: FunctionInALibrary, threads: Size) -> Result<PipelineHandle, PipelineNotMade> {
            MakesComputeOnly.make_compute_pipeline(function, threads)
        }

        fn make_render_pipeline(&self, described: &RenderPipelineDescription) -> Result<MadeRenderPipeline, PipelineNotMade> {
            MakesComputeOnly.make_render_pipeline(described)
        }

        fn let_a_pipeline_go(&self, _: PipelineHandle) {}

        fn keep_finished_code_in(&self, folder: &Path) -> Option<FinishedCode> {
            std::fs::create_dir_all(folder).ok()?;
            Some(FinishedCode { folder: folder.to_path_buf(), is_whole: true })
        }
    }

    #[test]
    fn one_no_run_has_drawn_with_is_built_ahead_only_where_everything_is() {
        let folder = std::env::temp_dir().join(format!("host-pipelines-everything-{}", std::process::id()));
        let target = Target { converter: 1, gpu_family: 1009 };
        let part = Part::Alone([4; 40].into());
        KeptParts::open(&folder.join("programs")).unwrap().keep(part.key(target), &vec![ConvertedProgram::default()]);
        let asked = || Asked::Render { first: FirstStage::Vertex, parts: vec![part.clone()], state: DescribedState::default() };
        let open = |everything| Pipelines::open(&folder, target, NonZeroUsize::MIN, &KeepsCode, everything).unwrap();

        let is_built_ahead = [false, true].map(|everything| open(everything).ask(asked()).is_built_ahead);
        let run = open(false);
        run.of_the_layer(&run.ask(asked()));
        let once_drawn = open(false).ask(asked()).is_built_ahead;
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((is_built_ahead, once_drawn), ([false, true], true));
    }

    #[test]
    fn a_described_pipeline_is_asked_for_in_its_parts() {
        let [first, pixel] = [1, 2].map(|at| Named { at, count: 1 });
        let asked = |first, topology| {
            let state = DescribedState { topology, ..DescribedState::default() };
            let described = RenderDescription { first, pixel: Some(pixel), elements: None, state };
            match Asked::render(described, |named| [named.at as u8].into()) {
                Asked::Render { first, parts, .. } => (first, parts),
                Asked::Compute(_) => panic!("a render pipeline"),
            }
        };
        let [first_program, pixel_program]: [Container; 2] = [[1].into(), [2].into()];
        let behind = Part::Pixel { program: pixel_program.clone(), has_a_second_source: false };
        let vertex = description::FirstStage::Vertex(first);
        assert_eq!(asked(vertex, 3), (FirstStage::Vertex, vec![Part::Alone(first_program.clone()), behind.clone()]));
        let rectangles = Part::Rectangles { vertex: first_program.clone(), elements: vec![] };
        assert_eq!(asked(vertex, RECTANGLES), (FirstStage::Rectangles, vec![rectangles, behind]));
        let together = Part::Mesh { mesh: first_program, pixel: Some(pixel_program), has_a_second_source: false };
        assert_eq!(asked(description::FirstStage::Mesh(first), 3), (FirstStage::Mesh, vec![together]));
    }

    #[test]
    fn the_programs_of_the_parts_are_put_to_their_stages_in_order() {
        let programs = |count| vec![ConvertedProgram::default(); count];
        let shape = |first| Shape::Render(first, DescribedState::default());
        let has_pixels = |first, count| match put_together(&shape(first), programs(count)) {
            Ok(TranslatedPipeline::Render(render)) => Some(render.fragment.is_some()),
            _ => None,
        };
        assert_eq!([1, 2].map(|count| has_pixels(FirstStage::Vertex, count)), [Some(false), Some(true)]);
        assert_eq!([1, 2, 3].map(|count| has_pixels(FirstStage::Rectangles, count)), [None, Some(false), Some(true)]);
    }
}
