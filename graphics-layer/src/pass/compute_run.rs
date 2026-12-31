//! A run of compute dispatches as one list: the recorder of the layer for compute work.
//!
//! The run keeps what its list has set already and records only what differs: that is the
//! layer's own tracking, against its own list. Every dispatch brings its own argument bytes.
//! The run does not know what a dispatch reads or writes; the game does, and says where its
//! dispatches have to wait (`ComputeRun::later_dispatches_wait`). There stands a barrier of the
//! list's own, and dispatches between two such places may run side by side.
//!
//! A run may hold copies between textures as well. The barriers around them follow from what
//! the run's commands touched (`NotWaitedFor`): the layer makes them, and no barrier of the
//! game speaks of them. A dispatch waits for every copy before it, and a copy for every
//! dispatch before it. A
//! copy waits for an earlier copy only where the two meet: it reads or writes a texture the
//! earlier one wrote, or writes one the earlier one read. Textures are told apart whole, not
//! by level, which gives a barrier too many where two copies touch different levels of one
//! texture and never one too few.
//!
//! A dispatch may leave its threadgroup counts to the GPU, which reads them from a record when
//! the dispatch runs. The GPU is never given the game's record but a bounded copy
//! (`crate::translation::record_bounds`): a step of the run's own list makes the copy
//! (`CountsOfTheDispatch::InRecordCopiedByTheRun`). It reads the record at the layer's own
//! address, so such a dispatch stands anywhere in a run.
//!
//! The steps of all dispatches between two waits stand together in front of them, with one
//! barrier behind them, and run side by side. A step may stand in front of dispatches that the
//! game recorded before its own, because none of those writes its record: what a dispatch
//! writes and a later one reads its counts from changes its state in between, which is a
//! barrier of the game and so a wait of the run.
use super::argument_bytes::Staged;
use super::host::{ComputePipeline, Heaps};
use crate::pass::bound::ThreadgroupCounts;
use crate::translation::record_bounds::BOUNDS_OF_A_DISPATCH_RECORD;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Barrier, BarrierScope, Command, ListRecorder, PipelineHandle, RecordedList, TextureCopy};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::stages::{Stages, Visibility};

/// Set once textures of the layer lie at places they share (`live::target_textures_of_the_layer`, `takes_turns`):
/// a texture the layer made has then no longer one owner of its memory, and the plain wait between dispatches does
/// not show a dispatch what another wrote through the texture it shares with (run memory-x-9: squares of 128
/// texels with what was there before).
pub static TEXTURES_SHARE_MEMORY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRecorded {
    /// The list's upload bytes cannot take these argument bytes as well: the run is full.
    RunIsFull,
}

/// How many threadgroups a dispatch of a run has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountsOfTheDispatch {
    Given(ThreadgroupCounts),
    /// Three counts the GPU reads from a copy of the record at this address, which a step of
    /// the run's own list makes and bounds in front of the dispatch.
    InRecordCopiedByTheRun(GpuAddress),
}

/// What the run's list has set, for the commands after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SetInTheList {
    pipeline: Option<PipelineHandle>,
    heaps: Option<Heaps>,
}

/// What the run's commands did since the last barrier that made work of one stage wait: the
/// next command of that stage has to wait for these, if they touch what it touches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NotWaitedFor {
    a_dispatch: bool,
    read_by_copies: Vec<TextureHandle>,
    written_by_copies: Vec<TextureHandle>,
    /// Copies whose textures the run was not told: they meet every copy.
    copies_given_whole: bool,
}

impl NotWaitedFor {
    fn holds_a_copy(&self) -> bool {
        self.copies_given_whole || !self.read_by_copies.is_empty() || !self.written_by_copies.is_empty()
    }

    fn is_nothing(&self) -> bool {
        !self.a_dispatch && !self.holds_a_copy()
    }

    /// Whether `copy` meets a copy of these.
    fn meets(&self, copy: &TextureCopy) -> bool {
        let (source, target) = (copy.source(), copy.target());
        self.copies_given_whole
            || self
                .written_by_copies
                .iter()
                .any(|written| *written == source || *written == target)
            || self.read_by_copies.contains(&target)
    }

    fn stages(&self) -> Stages {
        match (self.a_dispatch, self.holds_a_copy()) {
            (true, true) => Stages::DISPATCH | Stages::BLIT,
            (false, true) => Stages::BLIT,
            (true, false) | (false, false) => Stages::DISPATCH,
        }
    }

    fn note_a_dispatch(&mut self) {
        self.a_dispatch = true;
    }

    fn note_a_copy(&mut self, copy: &TextureCopy) {
        self.read_by_copies.push(copy.source());
        self.written_by_copies.push(copy.target());
    }
}

#[derive(Debug)]
pub struct ComputeRun {
    recorder: ListRecorder,
    /// The dispatches since the last wait with what they set, not in the list yet, and the
    /// steps that go in front of them.
    side_by_side: Vec<Command>,
    steps: Vec<Command>,
    set: SetInTheList,
    /// What a dispatch recorded next has to wait for, and what a copy has to.
    before_a_dispatch: NotWaitedFor,
    before_a_copy: NotWaitedFor,
    /// The game asked that dispatches from here on wait for the ones before.
    order_is_asked: bool,
    /// The order asked is the layer's own, for dispatches that meet in one texture: the plain wait.
    only_the_plain_wait_is_asked: bool,
    /// The dispatch recorded next writes through nothing but textures the layer made, which stand
    /// at one address: told for one dispatch, and forgotten with it.
    the_next_writes_own_textures_only: bool,
    /// A dispatch since the last wait that showed writes at other addresses may have written
    /// memory that stands at a second address, or that another object shows.
    written_at_other_addresses: bool,
    copy_count: u32,
    dispatch_count: u32,
    dispatch_from_record_count: u32,
    /// Copies back of planes of depth that wait for more of their kind (`copies_back_may_wait`).
    held_back: HeldBack,
    /// The planes whose copies back are the last thing the run recorded, each with its texture of numbers,
    /// mip and layers: until the run records anything else, the numbers hold these planes.
    just_copied_back: Vec<(TextureHandle, TextureHandle, u32, u32, u32)>,
}

/// The copies behind dispatches of one pipeline that each wrote other planes, given together behind the last
/// of them: one pair of barriers towards the queue for all (a gamble, 29 Dec: `docs/todo.md`).
#[derive(Debug, Default)]
struct HeldBack {
    of: Option<PipelineHandle>,
    planes: Vec<TextureHandle>,
    commands: Vec<Command>,
    /// The dispatch recorded next may stand in front of them.
    the_next_dispatch_may_pass: bool,
}

/// A finished run: its list, for `PassHost::insert`.
#[derive(Debug)]
pub struct FinishedRun {
    pub list: RecordedList,
    pub dispatch_count: u32,
    pub copy_count: u32,
    /// How many of the dispatches read their counts from a record.
    pub dispatch_from_record_count: u32,
}

impl Default for ComputeRun {
    fn default() -> Self {
        Self::new()
    }
}

impl ComputeRun {
    pub fn new() -> Self {
        Self {
            recorder: ListRecorder::new(),
            side_by_side: Vec::new(),
            steps: Vec::new(),
            set: SetInTheList::default(),
            before_a_dispatch: NotWaitedFor::default(),
            before_a_copy: NotWaitedFor::default(),
            order_is_asked: false,
            only_the_plain_wait_is_asked: false,
            the_next_writes_own_textures_only: false,
            written_at_other_addresses: false,
            copy_count: 0,
            dispatch_count: 0,
            dispatch_from_record_count: 0,
            held_back: HeldBack::default(),
            just_copied_back: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.dispatch_count == 0 && self.copy_count == 0
    }

    pub fn dispatch_count(&self) -> u32 {
        self.dispatch_count
    }

    /// The game asks here that later dispatches see what the ones before wrote.
    pub fn later_dispatches_wait(&mut self) {
        self.give_the_held_copies_back();
        self.order_is_asked = true;
        self.only_the_plain_wait_is_asked = false;
    }

    /// The layer asks that the next dispatch runs after the ones before it, which touch the same
    /// texture or the same bytes: a wait as the game's own, which shows what was written at other
    /// addresses. Where the game asked already, its wait stands. The game let these dispatches run side by
    /// side, so none of them writes a record another reads its counts from: the steps of all of
    /// them stay together in front.
    pub fn later_dispatches_run_after(&mut self) {
        self.give_the_held_copies_back();
        self.only_the_plain_wait_is_asked = !self.order_is_asked;
        self.order_is_asked = true;
    }

    /// Whether a wait between dispatches would, as the run stands, have to show writes at other
    /// addresses: then what the next dispatch writes changes nothing, and nobody need find it out.
    pub fn has_written_at_other_addresses(&self) -> bool {
        self.written_at_other_addresses
    }

    /// The dispatch recorded next writes through textures of the layer's own alone: nothing of
    /// the game's memory, which may stand at two addresses or under a second object.
    pub fn the_next_dispatch_writes_own_textures_only(&mut self) {
        self.the_next_writes_own_textures_only = true;
    }

    /// One dispatch of `pipeline` with the argument bytes staged for it. On an error the run
    /// is as it was.
    pub fn dispatch(
        &mut self,
        pipeline: &ComputePipeline,
        staged: Staged,
        argument_bytes: &[u8],
        counts: CountsOfTheDispatch,
    ) -> Result<(), NotRecorded> {
        if !std::mem::take(&mut self.held_back.the_next_dispatch_may_pass) {
            self.give_the_held_copies_back();
        }
        self.just_copied_back.clear();
        let arguments = match argument_bytes.is_empty() {
            true => None,
            false => {
                let (upload, offset) = self.recorder.upload(argument_bytes.len()).ok_or(NotRecorded::RunIsFull)?;
                upload.copy_from_slice(argument_bytes);
                Some(offset)
            }
        };
        let threads_per_threadgroup = pipeline.threads_per_threadgroup;
        let places_of_the_copy = match counts {
            CountsOfTheDispatch::InRecordCopiedByTheRun(_) => Some(
                self.recorder
                    .places_of_a_bounded_record(threads_per_threadgroup, BOUNDS_OF_A_DISPATCH_RECORD)
                    .ok_or(NotRecorded::RunIsFull)?,
            ),
            CountsOfTheDispatch::Given(_) => None,
        };
        if staged.traces {
            self.recorder.a_program_traces();
        }
        let order_is_asked = std::mem::take(&mut self.order_is_asked);
        let only_the_plain_wait_is_asked = std::mem::take(&mut self.only_the_plain_wait_is_asked);
        let writes_own_textures_only = std::mem::take(&mut self.the_next_writes_own_textures_only);
        if self.before_a_dispatch.holds_a_copy() || order_is_asked && !only_the_plain_wait_is_asked && self.before_a_dispatch.a_dispatch {
            let waited_for = std::mem::take(&mut self.before_a_dispatch);
            self.wait(waited_for.stages(), Stages::DISPATCH);
        } else if order_is_asked && self.before_a_dispatch.a_dispatch {
            // The layer's own wait stands among the dispatches the game let run side by side: their steps stay
            // together in front of them all. What was written at other addresses is shown as at a wait of the
            // game's: the one that waits may read the same bytes through another view.
            let visibility = match self.written_at_other_addresses || TEXTURES_SHARE_MEMORY.load(std::sync::atomic::Ordering::Relaxed) {
                true => Visibility::DeviceAndResourceAlias,
                false => Visibility::Device,
            };
            self.written_at_other_addresses = false;
            self.side_by_side.push(Command::Barrier(Barrier {
                scope: BarrierScope::EncoderToEncoder,
                after_stages: Stages::DISPATCH,
                before_stages: Stages::DISPATCH,
                visibility,
            }));
        }
        self.written_at_other_addresses |= !writes_own_textures_only;
        self.before_a_dispatch.note_a_dispatch();
        self.before_a_copy.note_a_dispatch();
        if self.set.pipeline != Some(pipeline.handle) {
            self.side_by_side.push(Command::SetComputePipeline(pipeline.handle));
            self.set.pipeline = Some(pipeline.handle);
        }
        if self.set.heaps != Some(staged.heaps) {
            let heaps = [
                (ArgumentTableIndex::ResourceHeap, staged.heaps.views),
                (ArgumentTableIndex::SamplerHeap, staged.heaps.samplers),
            ];
            for (index, address) in heaps {
                if address.0 != 0 {
                    self.side_by_side.push(Command::SetArgumentAddress { index, address });
                }
            }
            self.set.heaps = Some(staged.heaps);
        }
        if let Some(offset) = arguments {
            self.side_by_side.push(Command::SetArgumentToUpload {
                index: ArgumentTableIndex::ArgumentBuffer,
                offset,
            });
        }
        match counts {
            CountsOfTheDispatch::Given(threadgroup_counts) => {
                self.side_by_side.push(Command::Dispatch {
                    threadgroup_counts,
                    threads_per_threadgroup,
                });
            }
            CountsOfTheDispatch::InRecordCopiedByTheRun(record) => {
                self.dispatch_from_record_count += 1;
                let places = places_of_the_copy.expect("made above for these counts");
                self.steps.push(Command::BoundARecord { record, places });
                self.side_by_side.push(Command::DispatchByABoundedRecord {
                    threads_per_threadgroup,
                    results: places.results,
                });
            }
        }
        self.dispatch_count += 1;
        Ok(())
    }

    /// One copy between two textures, after everything the run holds.
    pub fn copy(&mut self, copy: TextureCopy) {
        self.give_the_held_copies_back();
        self.just_copied_back.clear();
        if self.before_a_copy.a_dispatch || self.before_a_copy.meets(&copy) {
            let waited_for = std::mem::take(&mut self.before_a_copy);
            self.wait(waited_for.stages(), Stages::BLIT);
        }
        self.record_what_runs_side_by_side();
        self.before_a_dispatch.note_a_copy(&copy);
        self.before_a_copy.note_a_copy(&copy);
        self.recorder.record(copy.into());
        self.copy_count += 1;
    }

    /// Copies and the barriers between them, given whole (the copies around a dispatch that
    /// writes a plane of depth, which bring their own barriers towards the queue): they wait
    /// for everything the run holds, and whatever the run records next waits for them.
    pub fn copies_given_whole(&mut self, commands: &[Command]) {
        if commands.is_empty() {
            return;
        }
        self.give_the_held_copies_back();
        self.given_whole(commands);
    }

    /// The copies back of a dispatch of `pipeline` that wrote `planes` wait: for a dispatch of the same pipeline
    /// that writes other planes (`the_next_dispatch_may_stand_in_front`), and are given with its own; anything
    /// else the run records, and its end, gives them first. `commands` as `copies_back` makes them: a barrier,
    /// the copies, a barrier.
    pub fn copies_back_may_wait(&mut self, pipeline: PipelineHandle, planes: &[TextureHandle], commands: &[Command]) {
        if commands.len() < 3 {
            return self.copies_given_whole(commands);
        }
        if self.held_back.of != Some(pipeline) {
            self.give_the_held_copies_back();
        }
        let held = &mut self.held_back;
        if held.commands.is_empty() {
            held.commands.extend_from_slice(commands);
        } else {
            // Before the barrier that ends them.
            let last = held.commands.pop();
            held.commands.extend_from_slice(&commands[1..commands.len() - 1]);
            held.commands.extend(last);
        }
        held.of = Some(pipeline);
        held.planes.extend_from_slice(planes);
    }

    /// Whether the dispatch recorded next may stand in front of the copies that wait: it is of their
    /// pipeline and writes none of their planes. Said for one dispatch.
    pub fn the_next_dispatch_may_stand_in_front(&mut self, pipeline: PipelineHandle, planes: &[TextureHandle]) {
        let held = &mut self.held_back;
        held.the_next_dispatch_may_pass =
            !held.commands.is_empty() && held.of == Some(pipeline) && planes.iter().all(|plane| !held.planes.contains(plane));
    }

    fn give_the_held_copies_back(&mut self) {
        let held = std::mem::take(&mut self.held_back);
        if !held.commands.is_empty() {
            self.given_whole(&held.commands);
        }
    }

    /// The copies back of `planes` (each with its texture of numbers, mip, first layer and layer count) were the
    /// last thing given to the run. Forgotten with whatever the run records next.
    pub fn these_were_just_copied_back(&mut self, planes: Vec<(TextureHandle, TextureHandle, u32, u32, u32)>) {
        self.just_copied_back = planes;
    }

    /// Whether the copy back of this plane was the last thing the run recorded: its numbers hold it.
    pub fn was_just_copied_back(&self, plane: &(TextureHandle, TextureHandle, u32, u32, u32)) -> bool {
        self.just_copied_back.contains(plane)
    }

    fn given_whole(&mut self, commands: &[Command]) {
        self.just_copied_back.clear();
        if !self.before_a_copy.is_nothing() {
            let waited_for = std::mem::take(&mut self.before_a_copy);
            self.wait(waited_for.stages(), Stages::BLIT);
        }
        self.record_what_runs_side_by_side();
        self.before_a_dispatch.copies_given_whole = true;
        self.before_a_copy.copies_given_whole = true;
        for command in commands {
            self.recorder.record(*command);
        }
        self.copy_count += 1;
    }

    /// Later work of `before_stages` in the list waits for its earlier work of `after_stages`
    /// and sees what that wrote. The heavy kind of wait, which also shows writes to memory that
    /// another object or address shows, is asked wherever a copy is on either side, and between
    /// dispatches where one of them since the last such wait wrote through anything but a texture
    /// of the layer's own: the game's memory stands at two addresses, and every view of a buffer
    /// has a texture buffer over it. A texture the layer made has one address and one owner, so a
    /// dispatch that reads what dispatches wrote into such textures needs the plain wait only.
    /// Work of other lists is behind the heavy wait every list begins with.
    fn wait(&mut self, after_stages: Stages, before_stages: Stages) {
        self.record_what_runs_side_by_side();
        let between_dispatches = after_stages == Stages::DISPATCH && before_stages == Stages::DISPATCH;
        let visibility = match between_dispatches && !self.written_at_other_addresses && !TEXTURES_SHARE_MEMORY.load(std::sync::atomic::Ordering::Relaxed) {
            true => Visibility::Device,
            false => Visibility::DeviceAndResourceAlias,
        };
        if between_dispatches {
            self.written_at_other_addresses = false;
        }
        self.recorder.record(Command::Barrier(Barrier {
            scope: BarrierScope::EncoderToEncoder,
            after_stages,
            before_stages,
            visibility,
        }));
    }

    /// The dispatches since the last wait go into the list, their steps first.
    fn record_what_runs_side_by_side(&mut self) {
        if !self.steps.is_empty() {
            for step in self.steps.drain(..) {
                self.recorder.record(step);
            }
            // What a step writes is the layer's own and is read where it was written.
            self.recorder.record(Command::Barrier(Barrier {
                scope: BarrierScope::EncoderToEncoder,
                after_stages: Stages::DISPATCH,
                before_stages: Stages::DISPATCH,
                visibility: Visibility::Device,
            }));
        }
        for command in self.side_by_side.drain(..) {
            self.recorder.record(command);
        }
    }

    pub fn finish(mut self) -> FinishedRun {
        self.give_the_held_copies_back();
        self.record_what_runs_side_by_side();
        FinishedRun {
            list: self.recorder.finish(),
            dispatch_count: self.dispatch_count,
            copy_count: self.copy_count,
            dispatch_from_record_count: self.dispatch_from_record_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::list::read_list;

    #[test]
    fn copies_given_whole_wait_for_the_run_and_everything_after_waits_for_them() {
        let level = |texture| graphics_layer_metal::list::TextureLevel {
            texture: TextureHandle(texture),
            slice: 0,
            mip_level: 0,
        };
        let copy = |source, target| TextureCopy::Level {
            source: level(source),
            target: level(target),
        };
        let given: Command = copy(5, 6).into();
        let mut run = ComputeRun::new();
        run.copy(copy(1, 2));
        run.copies_given_whole(&[given]);
        // A copy of other textures, which would not wait for a copy the run was told of.
        run.copy(copy(3, 4));
        let waits = |after_stages| {
            Command::Barrier(Barrier {
                scope: BarrierScope::EncoderToEncoder,
                after_stages,
                before_stages: Stages::BLIT,
                visibility: Visibility::DeviceAndResourceAlias,
            })
        };
        let finished = run.finish();
        assert_eq!(
            read_list(finished.list.words(), 0),
            Ok(vec![
                copy(1, 2).into(),
                waits(Stages::BLIT),
                given,
                waits(Stages::BLIT),
                copy(3, 4).into()
            ])
        );
        assert_eq!(finished.copy_count, 3);
    }

    fn pipeline(handle: u64) -> ComputePipeline {
        ComputePipeline {
            handle: PipelineHandle(handle),
            threads_per_threadgroup: [8, 8, 1],
        }
    }

    fn staged(_: u32, views: u64, samplers: u64) -> Staged {
        Staged {
            traces: false,
            heaps: Heaps {
                views: GpuAddress(views),
                samplers: GpuAddress(samplers),
            },
        }
    }

    const GIVEN: fn(ThreadgroupCounts) -> CountsOfTheDispatch = CountsOfTheDispatch::Given;

    fn commands_of(run: ComputeRun) -> (Vec<Command>, FinishedRun) {
        let finished = run.finish();
        let commands = read_list(finished.list.words(), finished.list.upload_bytes().len()).expect("a list the native side takes");
        (commands, finished)
    }

    fn whole(source: u64, target: u64) -> TextureCopy {
        TextureCopy::Whole {
            source: TextureHandle(source),
            target: TextureHandle(target),
        }
    }

    /// The commands of a run as letters: D a dispatch, C a copy, and a barrier as the stages
    /// waited for and the stage that waits, in brackets.
    fn order_of(run: ComputeRun) -> String {
        let letter = |stages: Stages| match stages {
            stages if stages == Stages::DISPATCH => "d",
            stages if stages == Stages::BLIT => "c",
            stages if stages == Stages::DISPATCH | Stages::BLIT => "dc",
            _ => "?",
        };
        commands_of(run)
            .0
            .iter()
            .filter_map(|command| match command {
                Command::Dispatch { .. } => Some("D".to_string()),
                Command::BoundARecord { .. } => Some("s".to_string()),
                Command::DispatchByABoundedRecord { .. } => Some("R".to_string()),
                Command::CopyTexture { .. } => Some("C".to_string()),
                Command::Barrier(barrier) => Some(format!("[{}>{}]", letter(barrier.after_stages), letter(barrier.before_stages))),
                _ => None,
            })
            .collect()
    }

    fn dispatch_into(run: &mut ComputeRun) {
        run.dispatch(&pipeline(7), staged(0, 0x1000, 0x2000), &[], GIVEN([1, 1, 1]))
            .unwrap();
    }

    #[test]
    fn a_copy_waits_for_the_copies_it_meets_and_for_every_dispatch() {
        // Copies that touch nothing of each other, and two that read one texture: no barrier.
        let mut run = ComputeRun::new();
        assert!(run.is_empty());
        run.copy(whole(1, 2));
        run.copy(whole(3, 4));
        run.copy(whole(1, 5));
        assert!(!run.is_empty());
        assert_eq!(order_of(run), "CCC");

        // Reading what an earlier copy wrote, writing what it wrote, writing what it read.
        for second in [whole(2, 3), whole(4, 2), whole(4, 1)] {
            let mut run = ComputeRun::new();
            run.copy(whole(1, 2));
            run.copy(second);
            assert_eq!(order_of(run), "C[c>c]C");
        }

        // After the barrier only what came since counts.
        let mut run = ComputeRun::new();
        run.copy(whole(1, 2));
        run.copy(whole(2, 3));
        run.copy(whole(5, 6));
        run.copy(whole(3, 7));
        assert_eq!(order_of(run), "C[c>c]CC[c>c]C");
    }

    #[test]
    fn dispatches_and_copies_of_one_run_wait_for_each_other() {
        let mut run = ComputeRun::new();
        dispatch_into(&mut run);
        run.copy(whole(1, 2));
        dispatch_into(&mut run);
        run.later_dispatches_wait();
        dispatch_into(&mut run);
        run.copy(whole(3, 4));
        let finished_counts = (run.dispatch_count(), run.copy_count);
        assert_eq!(finished_counts, (3, 2));
        // The second dispatch waits for the first and the copy; the last copy for everything
        // since the barrier in front of the copy before it: the two dispatches, and with them
        // that copy, which it does not meet.
        assert_eq!(order_of(run), "D[d>c]C[dc>d]D[d>d]D[dc>c]C");
    }

    #[test]
    fn only_a_run_with_a_program_that_traces_waits_for_the_ray_structures() {
        for traces in [false, true] {
            let mut run = ComputeRun::new();
            dispatch_into(&mut run);
            let of_the_last = Staged { traces, ..staged(0, 0x1000, 0x2000) };
            run.dispatch(&pipeline(7), of_the_last, &[], GIVEN([1, 1, 1])).unwrap();
            assert_eq!(run.finish().list.waits_for_ray_structures(), traces);
        }
    }

    #[test]
    fn a_wait_between_dispatches_is_the_heavy_one_only_behind_a_write_at_other_addresses() {
        let visibilities = |own_textures_only: [bool; 4]| -> Vec<Visibility> {
            let mut run = ComputeRun::new();
            for own in own_textures_only {
                run.later_dispatches_wait();
                if own {
                    run.the_next_dispatch_writes_own_textures_only();
                }
                dispatch_into(&mut run);
            }
            let (commands, _) = commands_of(run);
            let waits = commands.into_iter().filter_map(|command| match command {
                Command::Barrier(barrier) => Some(barrier.visibility),
                _ => None,
            });
            waits.collect()
        };
        let (plain, heavy) = (Visibility::Device, Visibility::DeviceAndResourceAlias);
        // Nobody says what the dispatches write: every wait is the heavy one, as before.
        assert_eq!(visibilities([false; 4]), [heavy; 3]);
        assert_eq!(visibilities([true; 4]), [plain; 3]);
        // The wait behind the write at other addresses is heavy, and the ones after it are not.
        assert_eq!(visibilities([true, false, true, true]), [plain, heavy, plain]);
        // What the last dispatch writes is behind every wait of the run.
        assert_eq!(visibilities([true, true, true, false]), [plain; 3]);
    }

    #[test]
    fn a_wait_with_a_copy_on_either_side_stays_heavy() {
        let mut run = ComputeRun::new();
        run.the_next_dispatch_writes_own_textures_only();
        dispatch_into(&mut run);
        run.copy(whole(1, 2));
        run.the_next_dispatch_writes_own_textures_only();
        dispatch_into(&mut run);
        let (commands, _) = commands_of(run);
        let waits: Vec<Visibility> = commands
            .into_iter()
            .filter_map(|command| match command {
                Command::Barrier(barrier) => Some(barrier.visibility),
                _ => None,
            })
            .collect();
        assert_eq!(waits, [Visibility::DeviceAndResourceAlias; 2]);
    }

    #[test]
    fn dispatches_wait_for_each_other_only_where_the_game_asks_for_order() {
        let mut run = ComputeRun::new();
        // Asked in front of the first: the encoder waits for all work before the run.
        run.later_dispatches_wait();
        dispatch_into(&mut run);
        dispatch_into(&mut run);
        run.later_dispatches_wait();
        run.later_dispatches_wait();
        dispatch_into(&mut run);
        dispatch_into(&mut run);
        assert_eq!(order_of(run), "DD[d>d]DD");
    }

    #[test]
    fn a_dispatch_waits_for_a_copy_of_the_layers_without_being_asked() {
        let mut run = ComputeRun::new();
        dispatch_into(&mut run);
        run.copies_given_whole(&[whole(1, 2).into()]);
        dispatch_into(&mut run);
        dispatch_into(&mut run);
        assert_eq!(order_of(run), "D[d>c]C[dc>d]DD");
    }

    #[test]
    fn a_run_sets_what_differs_only() {
        let mut run = ComputeRun::new();
        run.dispatch(&pipeline(7), staged(0, 0x1000, 0x2000), &[1; 24], GIVEN([4, 4, 1]))
            .unwrap();
        run.dispatch(&pipeline(7), staged(1, 0x1000, 0x2000), &[2; 8], GIVEN([1, 1, 1]))
            .unwrap();
        run.dispatch(&pipeline(9), staged(2, 0x1000, 0), &[3; 8], GIVEN([2, 1, 1])).unwrap();
        assert_eq!(run.dispatch_count(), 3);
        let (commands, finished) = commands_of(run);
        let count_of = |wanted: fn(&Command) -> bool| commands.iter().filter(|command| wanted(command)).count();
        assert_eq!(count_of(|command| matches!(command, Command::Dispatch { .. })), 3);
        assert_eq!(count_of(|command| matches!(command, Command::SetComputePipeline(_))), 2);
        // Both heaps for the first dispatch, nothing for the second, the one heap left for the third.
        assert_eq!(count_of(|command| matches!(command, Command::SetArgumentAddress { .. })), 3);
        assert_eq!(count_of(|command| matches!(command, Command::SetArgumentToUpload { .. })), 3);
        assert_eq!(count_of(|command| matches!(command, Command::Barrier(_))), 0);
        assert!(matches!(commands[0], Command::SetComputePipeline(PipelineHandle(7))));
        let placed = commands.iter().filter_map(|command| match command {
            Command::SetArgumentToUpload { offset, .. } => Some(offset.0 as usize),
            _ => None,
        });
        let upload = finished.list.upload_bytes();
        for (at, (byte, byte_count)) in placed.zip([(1u8, 24usize), (2, 8), (3, 8)]) {
            assert_eq!(&upload[at..at + byte_count], vec![byte; byte_count].as_slice());
        }
    }

    #[test]
    fn a_dispatch_without_argument_bytes_names_no_upload() {
        let mut run = ComputeRun::new();
        run.dispatch(&pipeline(7), staged(0, 0, 0), &[], GIVEN([1, 1, 1])).unwrap();
        let (commands, finished) = commands_of(run);
        assert_eq!(commands.len(), 2);
        assert!(finished.list.upload_bytes().is_empty());
    }

    #[test]
    fn the_steps_of_dispatches_between_two_waits_stand_together_in_front_of_them() {
        let from_a_record = |run: &mut ComputeRun| {
            let counts = CountsOfTheDispatch::InRecordCopiedByTheRun(GpuAddress(0x7000_0010));
            run.dispatch(&pipeline(7), staged(0, 0x1000, 0x2000), &[], counts).unwrap();
        };
        let mut run = ComputeRun::new();
        dispatch_into(&mut run);
        from_a_record(&mut run);
        from_a_record(&mut run);
        run.later_dispatches_wait();
        from_a_record(&mut run);
        dispatch_into(&mut run);
        run.copy(whole(1, 2));
        from_a_record(&mut run);
        run.copies_given_whole(&[whole(3, 4).into()]);
        assert_eq!(order_of(run), "ss[d>d]DRR[d>d]s[d>d]RD[d>c]C[dc>d]s[d>d]R[dc>c]C");
    }

    #[test]
    fn a_wait_of_the_layers_own_stands_among_the_dispatches_and_their_steps_stay_in_front() {
        let from_a_record = |run: &mut ComputeRun| {
            let counts = CountsOfTheDispatch::InRecordCopiedByTheRun(GpuAddress(0x7000_0010));
            run.dispatch(&pipeline(7), staged(0, 0x1000, 0x2000), &[], counts).unwrap();
        };
        let mut run = ComputeRun::new();
        from_a_record(&mut run);
        run.later_dispatches_run_after();
        from_a_record(&mut run);
        run.later_dispatches_wait();
        from_a_record(&mut run);
        // Where the game asked as well, its wait stands.
        run.later_dispatches_run_after();
        run.later_dispatches_wait();
        dispatch_into(&mut run);
        assert_eq!(order_of(run), "ss[d>d]R[d>d]R[d>d]s[d>d]R[d>d]D");
    }

    #[test]
    fn dispatches_from_records_the_run_copies_stand_anywhere_in_it() {
        let copied = |address| CountsOfTheDispatch::InRecordCopiedByTheRun(GpuAddress(address));
        let mut run = ComputeRun::new();
        run.dispatch(&pipeline(7), staged(0, 0x1000, 0x2000), &[1; 8], GIVEN([4, 4, 1]))
            .unwrap();
        run.later_dispatches_wait();
        run.dispatch(&pipeline(7), staged(1, 0x1000, 0x2000), &[2; 8], copied(0x7000_0010))
            .unwrap();
        run.later_dispatches_wait();
        run.dispatch(&pipeline(7), staged(2, 0x1000, 0x2000), &[3; 8], copied(0x7000_0010))
            .unwrap();
        let (commands, finished) = commands_of(run);
        assert_eq!((finished.dispatch_count, finished.dispatch_from_record_count), (3, 2));
        let order: Vec<&str> = commands
            .iter()
            .filter_map(|command| match command {
                Command::Dispatch { .. } => Some("given"),
                Command::BoundARecord { record, .. } if *record == GpuAddress(0x7000_0010) => Some("step"),
                Command::DispatchByABoundedRecord { .. } => Some("copied"),
                Command::Barrier(_) => Some("barrier"),
                _ => None,
            })
            .collect();
        assert_eq!(
            order,
            [
                "given", "barrier", "step", "barrier", "copied", "barrier", "step", "barrier", "copied"
            ]
        );
        let bounds = |command: &Command| match command {
            Command::BoundARecord { places, .. } => {
                let bytes = &finished.list.upload_bytes()[places.parameters.0 as usize..][..12];
                Some(
                    bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        };
        // The most threadgroups, the threads of one (8 by 8 by 1), the most threads of the list.
        assert!(commands.iter().filter_map(bounds).all(|numbers| numbers == [1 << 20, 64, 1 << 27]));
    }
}
