//! One render pass as one list: the recorder of the layer for draws, the counterpart of
//! `compute_run`.
//!
//! In: the targets the context has bound with what is proven of them, then draw by draw what
//! the context has bound and what was asked. Out: one list for the whole pass, whole: every
//! address in it is the layer's own, and every record of counts is read by a step of the
//! list that bounds it.
//!
//! The run keeps what its list has set already and records only what differs. That is the
//! layer's own tracking, against its own list; the game's notes of what changed are not read.
//!
//! A draw is resolved whole before anything of it is recorded (`draws`, then its argument
//! bytes here). A refused draw therefore leaves the list as it stood, readable, and what
//! becomes of the pass is the caller's to decide.
//!
//! A draw that does nothing is left out and counted (`DrawsNothing` says when a draw without
//! a pixel is one), and so is, by its kind, state of a recorded draw that Metal is not told
//! (`translation::not_expressed`).
mod draws;
mod memory_of_a_draw;
mod primitives_and_meshes;
mod rectangles_drawn;
mod targets;
mod tracking;

pub use draws::{
    DrawRefused, DrawsNothing, GamesIndexLists, MemoryAskedFor, NoPixel, ReadBesideTheState, RecordAsTheGameWroteIt, RectanglesRefused,
    WritersOfTheRecord,
};
pub use targets::{
    ColourFacts, DepthFacts, NoAreaWithoutTargets, TargetSlot, TargetsAsked, TargetsRefused, TextureOfATarget, area_without_targets,
};

use super::argument_bytes::{HeapsOfTheLayer, Staged, WordsOfTheCommand, staged_arguments};
use super::bound::{AskedDraw, BoundDrawState, BoundTargets, PipelineObject};
use super::host::{PassHost, RenderPipeline};
use crate::pipelines::{NoPipeline, PipelineOfDraws};
use crate::translation::not_expressed::{NotExpressedKind, depth_bounds_tested, not_expressed};
use crate::translation::pipeline_state::AttachedFormats;
use draws::{DrawOfTheList, DrawnByTheResults, Resolved, ResolvedDraw, StepOfTheDraw, resolve};
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Command, RecordedList, RenderStage, UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT, UploadOffset};
use graphics_layer_metal::pass_list::{InPass, PassListRecorder};
use graphics_layer_metal::render_pass::{PassTargets, AreaWithoutTargets, DepthBounds, PassCommand, STEP_RESULTS_ALIGNMENT_BYTE_COUNT, StepKernel};
use targets::{TargetsOfThePass, targets_of_the_pass};
use std::ops::Range;
use tracking::{SetInTheList, differs};

/// The most upload bytes a list can have: what an offset into them can name.
pub const MOST_UPLOAD_BYTE_COUNT: usize = u32::MAX as usize;

/// What a pass did with the draws it was given, beside recording them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub draws_recorded: u32,
    pub left_out_for_an_empty_viewport: u32,
    pub left_out_for_an_empty_scissor: u32,
    pub left_out_with_nothing_asked: u32,
    /// Recorded draws under depth bounds that cut, which the list tests.
    pub depth_bounds_tested: u32,
    /// Recorded draws whose shading rate or sample mask Metal was not told.
    pub shading_rate_not_expressed: u32,
    pub quad_mask_not_expressed: u32,
}

/// What came of a draw that was not refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Recorded,
    LeftOut(DrawsNothing),
}

#[derive(Debug)]
pub struct RenderRun {
    recorder: PassListRecorder,
    bound_targets: BoundTargets,
    targets: TargetsOfThePass,
    sample_count: Option<u32>,
    set: SetInTheList,
    /// Of the draw before.
    pipeline: Option<PipelineOfDraws>,
    /// The argument bytes of one draw, kept to be made again without new memory.
    staged_bytes: Vec<u8>,
    /// A draw of the pass has a stage that writes to a buffer or a texture, or may.
    stages_may_have_written: bool,
    upload_byte_count: usize,
    most_upload_byte_count: usize,
    counts: Counts,
}

/// A finished pass: its list, to be put in its place among the lists of the game.
#[derive(Debug)]
pub struct FinishedPass {
    pub list: RecordedList,
    pub counts: Counts,
}

/// The arguments of one stage of a draw, staged and not yet in the list: `bytes` of the
/// staged bytes of the draw.
struct StageArguments {
    stage: RenderStage,
    staged: Staged,
    bytes: Range<usize>,
}

/// By the place of the stage among those of the pipeline.
type ArgumentsOfTheStages = [Option<StageArguments>; RenderStage::ALL.len()];

impl RenderRun {
    /// A pass on the targets asked. A pass without draws is a whole pass too: its list clears,
    /// keeps and stores as its targets say.
    pub fn begin(asked: &TargetsAsked) -> Result<Self, TargetsRefused> {
        let targets = targets_of_the_pass(asked)?;
        let recorder = PassListRecorder::new(&targets.for_metal);
        Ok(Self::of(recorder, asked.bound.clone(), targets, asked.sample_count))
    }

    /// A pass of a context with no target bound, over `area`: what its programs write to
    /// buffers and textures is all it leaves.
    pub fn begin_without_targets(area: AreaWithoutTargets) -> Self {
        let bound = BoundTargets {
            colours: Vec::new(),
            depth: None,
        };
        let recorder = PassListRecorder::without_targets(area);
        Self::of(recorder, bound, TargetsOfThePass::without_targets(area), Some(area.sample_count))
    }

    fn of(recorder: PassListRecorder, bound_targets: BoundTargets, targets: TargetsOfThePass, sample_count: Option<u32>) -> Self {
        Self {
            recorder,
            bound_targets,
            targets,
            sample_count,
            set: SetInTheList::default(),
            pipeline: None,
            staged_bytes: Vec::new(),
            stages_may_have_written: false,
            upload_byte_count: 0,
            most_upload_byte_count: MOST_UPLOAD_BYTE_COUNT,
            counts: Counts::default(),
        }
    }

    /// Of a pass without targets, and only of one.
    pub fn area_without_targets(&self) -> Option<AreaWithoutTargets> {
        self.targets.area_without_targets
    }

    /// A smaller bound on the upload bytes of one list than an offset can name.
    pub fn with_room_for_upload_bytes(mut self, byte_count: usize) -> Self {
        self.most_upload_byte_count = byte_count.min(MOST_UPLOAD_BYTE_COUNT);
        self
    }

    /// The bounds the list tests for a draw, where the GPU has the test.
    fn depth_bounds_of(&self, host: &dyn PassHost, state: &BoundDrawState) -> Result<DepthBounds, DrawRefused> {
        let bounds = depth_bounds_tested(state.depth_bounds).ok_or(DrawRefused::DepthBoundsThatAreNone)?;
        if bounds != DepthBounds::OFF && !host.the_gpu_tests_depth_bounds() {
            return Err(DrawRefused::GpuTestsNoDepthBounds);
        }
        Ok(bounds)
    }

    pub fn bound_targets(&self) -> &BoundTargets {
        &self.bound_targets
    }

    /// The formats the colour targets of the pass are attached in.
    pub fn attached_formats(&self) -> &AttachedFormats {
        &self.targets.attached_formats
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// From here on the samples of the pass's draws that pass are counted at `place` of the
    /// host's counts (`PassCommand::CountSamples`).
    pub fn count_samples_from_here_at(&mut self, place: u32) {
        self.recorder.record(PassCommand::CountSamples { place });
    }

    /// What a draw of the game's `pipeline` runs with in this pass.
    pub fn pipeline_of(&mut self, host: &dyn PassHost, pipeline: PipelineObject) -> Result<&PipelineOfDraws, NoPipeline> {
        if self.pipeline.as_ref().is_none_or(|held| held.object != pipeline) {
            self.pipeline = Some(PipelineOfDraws::look_up(host, pipeline, &self.targets.attached_formats)?);
        }
        self.pipeline.as_ref().ok_or(NoPipeline::NoneWithTheObject)
    }

    /// One draw of the game into the pass. On a refusal the list is as it was.
    pub fn draw(
        &mut self,
        host: &dyn PassHost,
        state: &BoundDrawState,
        asked: AskedDraw,
        beside: &ReadBesideTheState,
    ) -> Result<Drawn, DrawRefused> {
        // Taken out for the draw, so that the pass can be written to while it is read.
        let pipeline = self.pipeline_of(host, state.pipeline).is_ok().then(|| self.pipeline.take()).flatten();
        let drawn = self.draw_with(host, pipeline.as_ref(), state, asked, beside);
        self.pipeline = pipeline;
        drawn
    }

    fn draw_with(
        &mut self,
        host: &dyn PassHost,
        pipeline: Option<&PipelineOfDraws>,
        state: &BoundDrawState,
        asked: AskedDraw,
        beside: &ReadBesideTheState,
    ) -> Result<Drawn, DrawRefused> {
        let resolved = match resolve(host, pipeline.map(|pipeline| &*pipeline.render), &self.targets, state, asked, beside)? {
            Resolved::Draw(resolved) => resolved,
            Resolved::Nothing(why) => {
                let count = match why {
                    DrawsNothing::NoPixel(NoPixel::EmptyViewport) => &mut self.counts.left_out_for_an_empty_viewport,
                    DrawsNothing::NoPixel(NoPixel::EmptyScissor) => &mut self.counts.left_out_for_an_empty_scissor,
                    DrawsNothing::NothingAsked => &mut self.counts.left_out_with_nothing_asked,
                };
                *count += 1;
                return Ok(Drawn::LeftOut(why));
            }
        };
        // A step reads the record in front of the pass.
        if matches!(resolved.draw, DrawOfTheList::ByAStep(_)) && self.stages_may_have_written {
            match beside.writers_of_the_record {
                WritersOfTheRecord::NoStageOfTheList => {}
                WritersOfTheRecord::NotKnown => return Err(DrawRefused::RecordAfterStagesThatWrite),
                WritersOfTheRecord::TheBufferStandsInAnotherState => return Err(DrawRefused::RecordAfterStagesThatWriteInAnotherState),
            }
        }
        let depth_bounds = self.depth_bounds_of(host, state)?;
        let pipeline = pipeline.ok_or(DrawRefused::NoPipeline)?;
        let arguments = self.stage_every_stage(pipeline, state, &resolved, beside.heaps_of_the_layer)?;
        self.record(&pipeline.render, &resolved, depth_bounds, &arguments);
        self.counts.depth_bounds_tested += u32::from(depth_bounds != DepthBounds::OFF);
        self.stages_may_have_written |=
            pipeline.render.writes_before_the_fragment_stage() || pipeline.render.the_fragment_stage_writes();
        self.counts.draws_recorded += 1;
        for not_told in not_expressed(state, self.sample_count) {
            let count = match not_told.kind() {
                // The list tests them (`depth_bounds_of`).
                NotExpressedKind::DepthBounds => continue,
                NotExpressedKind::ShadingRate => &mut self.counts.shading_rate_not_expressed,
                NotExpressedKind::QuadMask => &mut self.counts.quad_mask_not_expressed,
            };
            *count += 1;
        }
        Ok(Drawn::Recorded)
    }

    /// The argument bytes of every stage of the draw's pipeline, once it is known that the
    /// list has room for all of them.
    fn stage_every_stage(
        &mut self,
        pipeline: &PipelineOfDraws,
        state: &BoundDrawState,
        resolved: &ResolvedDraw,
        heaps: HeapsOfTheLayer,
    ) -> Result<ArgumentsOfTheStages, DrawRefused> {
        let mut arguments = ArgumentsOfTheStages::default();
        self.staged_bytes.clear();
        let mut upload_byte_count = self.upload_byte_count;
        for (arguments, stage) in arguments.iter_mut().zip(pipeline.render.stages.iter().copied()) {
            let start = self.staged_bytes.len().next_multiple_of(UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT);
            self.staged_bytes.resize(start, 0);
            let command = WordsOfTheCommand {
                quad_mask: state.quad_mask,
            };
            let staged = staged_arguments(pipeline.layout_of(stage), &state.arguments, command, &mut self.staged_bytes, heaps)
                .map_err(|why| DrawRefused::NotStaged(stage, why))?;
            let bytes = start..self.staged_bytes.len();
            if !bytes.is_empty() {
                upload_byte_count = upload_byte_count
                    .next_multiple_of(UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT)
                    .checked_add(bytes.len())
                    .filter(|end| *end <= self.most_upload_byte_count)
                    .ok_or(DrawRefused::ListIsFull)?;
            }
            *arguments = Some(StageArguments { stage, staged, bytes });
        }
        for told in &resolved.told_to_stages {
            upload_byte_count = upload_byte_count
                .next_multiple_of(UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT)
                .checked_add(told.bytes.len())
                .filter(|end| *end <= self.most_upload_byte_count)
                .ok_or(DrawRefused::ListIsFull)?;
        }
        if let DrawOfTheList::ByAStep(step) = &resolved.draw {
            // The parameters as a piece, then the results apart from every other piece.
            upload_byte_count
                .next_multiple_of(UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT)
                .checked_add(step.parameters.len())
                .and_then(|end| end.checked_next_multiple_of(STEP_RESULTS_ALIGNMENT_BYTE_COUNT))
                .and_then(|start| start.checked_add(step.kernel.results_byte_count()))
                .and_then(|end| end.checked_next_multiple_of(STEP_RESULTS_ALIGNMENT_BYTE_COUNT))
                .filter(|end| *end <= self.most_upload_byte_count)
                .ok_or(DrawRefused::ListIsFull)?;
        }
        Ok(arguments)
    }

    /// Everything of a resolved draw that the list does not hold yet, then the draw.
    fn record(&mut self, pipeline: &RenderPipeline, resolved: &ResolvedDraw, depth_bounds: DepthBounds, arguments: &ArgumentsOfTheStages) {
        if differs(&mut self.set.pipeline, pipeline.handle) {
            self.recorder.record(PassCommand::SetPipeline(pipeline.handle));
        }
        if differs(&mut self.set.fixed_state, resolved.fixed_state) {
            self.recorder.record(PassCommand::SetFixedState(resolved.fixed_state));
        }
        if differs(&mut self.set.viewport, resolved.viewport) {
            self.recorder.record(PassCommand::SetViewport(resolved.viewport));
        }
        if differs(&mut self.set.scissor, resolved.scissor) {
            self.recorder.record(PassCommand::SetScissor(resolved.scissor));
        }
        if differs(&mut self.set.stencil_reference, resolved.stencil_reference) {
            self.recorder.record(PassCommand::SetStencilReference(resolved.stencil_reference));
        }
        if differs(&mut self.set.blend_colour, resolved.blend_colour) {
            self.recorder.record(PassCommand::SetBlendColour(resolved.blend_colour));
        }
        // A pass starts with the test off.
        if self.set.depth_bounds.unwrap_or(DepthBounds::OFF) != depth_bounds {
            self.set.depth_bounds = Some(depth_bounds);
            self.recorder.record(PassCommand::SetDepthBounds(depth_bounds));
        }
        for buffer in &resolved.vertex_buffers {
            if differs(
                &mut self.set.vertex_buffers[buffer.binding as usize],
                (buffer.buffer, buffer.stride),
            ) {
                self.recorder.record(PassCommand::SetVertexBuffer {
                    binding: buffer.binding,
                    address: buffer.address,
                    stride: buffer.stride,
                });
            }
        }
        for StageArguments { stage, staged, bytes } in arguments.iter().flatten() {
            let stage = *stage;
            let bytes = &self.staged_bytes[bytes.clone()];
            if staged.traces {
                self.recorder.a_program_traces();
            }
            if differs(&mut self.set.heaps[stage as usize], staged.heaps) {
                let heaps = [
                    (ArgumentTableIndex::ResourceHeap, staged.heaps.views),
                    (ArgumentTableIndex::SamplerHeap, staged.heaps.samplers),
                ];
                for (index, address) in heaps {
                    if address.0 != 0 {
                        self.recorder
                            .record_render(Command::SetStageArgumentAddress { stage, index, address });
                    }
                }
            }
            let set = &mut self.set.arguments[stage as usize];
            let is_set = set.is_some_and(|(offset, byte_count)| self.recorder.uploaded(offset, byte_count) == bytes);
            if bytes.is_empty() || is_set {
                continue;
            }
            let (upload, offset) = self
                .recorder
                .upload(bytes.len())
                .expect("the room for these bytes was reckoned before the draw was recorded");
            upload[..bytes.len()].copy_from_slice(bytes);
            *set = Some((offset, bytes.len()));
            self.upload_byte_count = offset.0 as usize + bytes.len();
            self.recorder.record_render(Command::SetStageArgumentToUpload {
                stage,
                index: ArgumentTableIndex::ArgumentBuffer,
                offset,
            });
        }
        for told in &resolved.told_to_stages {
            let (upload, offset) = self
                .recorder
                .upload(told.bytes.len())
                .expect("the room for these bytes was reckoned before the draw was recorded");
            upload[..told.bytes.len()].copy_from_slice(&told.bytes);
            self.upload_byte_count = offset.0 as usize + told.bytes.len();
            for stage in told.stages.iter().copied() {
                self.recorder.record_render(Command::SetStageArgumentToUpload {
                    stage,
                    index: told.index,
                    offset,
                });
            }
        }
        match &resolved.draw {
            DrawOfTheList::Command(InPass::Pass(draw)) => {
                self.recorder.record(*draw);
            }
            DrawOfTheList::Command(InPass::Render(draw)) => self.recorder.record_render(*draw),
            DrawOfTheList::ByAStep(step) => self.record_by_a_step(step),
        }
    }

    /// The step that makes the counts of a draw from its record, the numbers of the draw for
    /// the stages that read them, and the draw by the step's results.
    fn record_by_a_step(&mut self, step: &StepOfTheDraw) {
        const RECKONED: &str = "the room for these bytes was reckoned before the draw was recorded";
        // The bounds of most records are the same: those of the step before are read again.
        let before = self.set.step_parameters.filter(|(offset, byte_count)| self.recorder.uploaded(*offset, *byte_count) == step.parameters);
        let parameters = match before {
            Some((offset, _)) => offset,
            None => {
                let (upload, offset) = self.recorder.upload(step.parameters.len()).expect(RECKONED);
                upload[..step.parameters.len()].copy_from_slice(&step.parameters);
                self.set.step_parameters = Some((offset, step.parameters.len()));
                offset
            }
        };
        let results = self.recorder.upload_for_the_results_of_a_step(step.kernel).expect(RECKONED);
        self.upload_byte_count = results.0 as usize + step.kernel.results_byte_count().next_multiple_of(STEP_RESULTS_ALIGNMENT_BYTE_COUNT);
        self.recorder.record(PassCommand::StepBeforeThePass {
            kernel: step.kernel,
            reads: step.reads,
            parameters,
            results,
        });
        for stage in step.numbers_told_to.iter().copied() {
            self.recorder.record_render(Command::SetStageArgumentToUpload {
                stage,
                index: ArgumentTableIndex::GeometryDraw,
                offset: UploadOffset(results.0 + StepKernel::NUMBERS_OF_THE_DRAW_IN_RESULTS),
            });
        }
        self.recorder.record(match step.draws {
            DrawnByTheResults::MeshThreadgroups {
                threads_per_object_threadgroup,
                threads_per_mesh_threadgroup,
            } => PassCommand::DrawMeshThreadgroupsOfAStep {
                results,
                threads_per_object_threadgroup,
                threads_per_mesh_threadgroup,
            },
            DrawnByTheResults::Primitives { primitive, index_buffer } => PassCommand::DrawOfAStep {
                primitive,
                index_buffer,
                results,
            },
        });
    }

    /// The targets as the list of the pass says them.
    pub fn targets(&self) -> &PassTargets {
        &self.targets.for_metal
    }

    /// The clear of `clear`, the targets of a pass that only clears, becomes the start of this
    /// pass, if it may (`super::clear_pass::started_by_the_clear`). Whether it did; if not,
    /// nothing has changed.
    pub fn starts_with_the_clear(&mut self, clear: &PassTargets) -> bool {
        let Some(started) = super::clear_pass::started_by_the_clear(&self.targets.for_metal, clear) else {
            return false;
        };
        let done = self.recorder.start_as(&self.targets.for_metal, &started);
        if done {
            self.targets.for_metal = started;
        }
        done
    }

    pub fn finish(self) -> FinishedPass {
        FinishedPass {
            list: self.recorder.finish(),
            counts: self.counts,
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod time_of_a_draw;
