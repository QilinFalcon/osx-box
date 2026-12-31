//! The answers to the game's calls of the console's structure builder.
//!
//! The game asks what a structure will need (`sizes_asked`), builds or updates some
//! (`build_called`), builds some from what it loaded (`rehydrate_called`), copies one to
//! compact it (`copy_called`) and gives their memory back (`Structures`). Each call becomes
//! commands of the list the game named, at the place of the call, so that the queue's order
//! is the game's.
//!
//! **What is checked before anything is recorded.** Every range of the game's memory a
//! command would read is asked of the base, which holds it resident for the list or says no.
//! Counts are held against their bounds when the records are read. A structure any of this
//! refuses is not built and what stood at its address ends: an instance that names it gets
//! the stand-in no ray meets. Nothing is recorded that names memory the layer does not hold.
//!
//! **Scratch** is the layer's own, one buffer for all builds. The game's scratch is not used,
//! so no build writes into the game's memory.
//!
//! **Calls that belong together** are one piece of work (`piece_of_work`), which goes on until
//! `piece_ends`, or a call for another list.
//!
//! **Compacted sizes.** The GPU writes the size where the game asked for it, and beside it
//! into eight bytes of the layer's that the copy reads when the game later compacts.

use super::base::{Base, LayerBuffer, ListOfTheGame, Moment};
use graphics_layer_metal::list::BufferHandle;
use std::ptr::NonNull;
use super::builder_formats::{Build, Inputs, Level, builds, rehydrations};
use super::inputs_key::InputsKeys;
use super::instances::{ShownToPrograms, TopLevelLayout};
use super::memory::{GameMemory, GameRange};
use super::piece_of_work::PieceOfWork;
use super::pool::{PoolRange, PoolRanges};
use super::refusal::Refusal;
use super::repeats::Repeats;
use super::structures::{Structures, TopLevel};
use super::triangle_copy::TriangleCopy;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::{Barrier, BarrierScope, Command};
use graphics_layer_metal::ray_structures::{MadeStructure, StructureShape, StructureSizes, StructureUsage};
use graphics_layer_metal::ray_triangles::TRIANGLE_BYTE_COUNT;
use graphics_layer_metal::ray_words::{RayCommand, Scratch};
use graphics_layer_metal::stages::{Stages, Visibility};
use graphics_layer_metal::fast_hash::{Map as HashMap};

/// What happened since the start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RayCounts {
    pub size_questions: u64,
    pub build_calls: u64,
    pub rehydrate_calls: u64,
    /// Of the bottom levels built and their triangles: what the game loaded ready-made.
    pub bottom_levels_loaded: u64,
    pub triangles_loaded: u64,
    pub triangles_built: u64,
    pub copy_calls: u64,
    pub bottom_levels_built: u64,
    pub bottom_levels_refitted: u64,
    /// Of the bottom levels built: asked as an update from another structure, which stood.
    pub bottom_levels_built_as_the_target_of_an_update: u64,
    pub top_levels_built: u64,
    /// Asked for again of what they were built of last, and left as they are.
    pub top_levels_left: u64,
    pub instances_built: u64,
    pub instances_left: u64,
    pub copies: u64,
    pub compactions: u64,
    pub instances_naming_nothing: u64,
    /// The game ended a record of a structure whose address was named anew since it let go of it.
    pub names_kept_past_an_older_record: u64,
    /// Calls whose list the base did not know: nothing of them was recorded.
    pub calls_without_a_list: u64,
    pub refused: [u64; Refusal::ALL.len()],
}

/// How many of the first updates of nothing are kept for the report.
pub(super) const UPDATES_OF_NOTHING_KEPT: usize = 4;

/// An update the layer had no structure for, at its target or at its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateOfNothing {
    pub target: u64,
    /// As the game gave it: 0 for the target itself.
    pub source: u64,
    /// Whether the address lies in a block the game set aside for structures and has not
    /// given back.
    pub target_in_a_block_set_aside: bool,
    pub source_in_a_block_set_aside: bool,
}

/// A step of the pool's memory. A buffer is the GPU's whole from its first use, and the game reaches 143 to
/// 360 MiB of the 512: so the pool is addresses alone, and memory comes behind them a step at a time, when a
/// range is first taken there. Steps stay: ranges are given out lowest first.
/// `GRAPHICS_LAYER_RAY_POOL_WHOLE=1` is one buffer as before.
pub(super) const STEP_OF_THE_POOL: u64 = 32 << 20;

pub(super) struct PoolMemory {
    pub(super) handle: BufferHandle,
    pub(super) address: GpuAddress,
    byte_count: u64,
    /// One buffer for all of it, or else the steps reached so far, in order.
    whole: Option<LayerBuffer>,
    steps: Vec<NonNull<u8>>,
}

// SAFETY: as `LayerBuffer`: memory of the base's that stays where it is, owned by no thread.
unsafe impl Send for PoolMemory {}

impl PoolMemory {
    pub(super) fn new(base: &mut (impl Base + ?Sized), byte_count: u64) -> Option<Self> {
        let whole_asked = std::env::var_os("GRAPHICS_LAYER_RAY_POOL_WHOLE").is_some();
        let stepped = if whole_asked { None } else { base.make_stepped_buffer(byte_count.next_multiple_of(STEP_OF_THE_POOL)) };
        if let Some((handle, address)) = stepped {
            return Some(Self { handle, address, byte_count, whole: None, steps: Vec::new() });
        }
        let whole = base.make_buffer(byte_count)?;
        Some(Self { handle: whole.handle, address: whole.address, byte_count, whole: Some(whole), steps: Vec::new() })
    }

    /// Memory stands behind every byte before `end`. False where the base gives none.
    fn reach(&mut self, base: &mut (impl Base + ?Sized), end: u64) -> bool {
        if self.whole.is_some() {
            return end <= self.byte_count;
        }
        while (self.steps.len() as u64) * STEP_OF_THE_POOL < end {
            let Some(bytes) = base.make_step(self.handle, self.steps.len() as u64 * STEP_OF_THE_POOL, STEP_OF_THE_POOL) else {
                return false;
            };
            self.steps.push(bytes);
        }
        true
    }

    pub(super) fn bytes_with_memory(&self) -> u64 {
        if self.whole.is_some() { self.byte_count } else { self.steps.len() as u64 * STEP_OF_THE_POOL }
    }

    /// Runs `with` over the memory of `byte_count` bytes from `offset` on, piece by piece, with where each piece
    /// begins among them. False, and nothing done, where not all of them have memory.
    fn pieces(&self, offset: u64, byte_count: u64, mut with: impl FnMut(*mut u8, usize, usize)) -> bool {
        let Some(end) = offset.checked_add(byte_count).filter(|end| *end <= self.bytes_with_memory()) else {
            return false;
        };
        if let Some(whole) = &self.whole {
            // SAFETY: inside the buffer, held against its count just now.
            with(unsafe { whole.bytes.as_ptr().add(offset as usize) }, 0, byte_count as usize);
            return true;
        }
        let mut at = offset;
        while at < end {
            let step = (at / STEP_OF_THE_POOL) as usize;
            let inside = at % STEP_OF_THE_POOL;
            let count = (STEP_OF_THE_POOL - inside).min(end - at);
            // SAFETY: the step has `STEP_OF_THE_POOL` bytes that stay, and `inside + count` is within them.
            with(unsafe { self.steps[step].as_ptr().add(inside as usize) }, (at - offset) as usize, count as usize);
            at += count;
        }
        true
    }

    /// Copies `bytes` to `offset`. False, and nothing written, if they would not lie in memory. The callers
    /// write only ranges nothing recorded names yet.
    pub(super) fn write(&self, offset: u64, bytes: &[u8]) -> bool {
        // SAFETY: `pieces` hands out memory of the pool's of that many bytes; `bytes` is not of the pool.
        self.pieces(offset, bytes.len() as u64, |to, from, count| unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr().add(from), to, count);
        })
    }

    /// The bytes as the CPU finds them: the GPU may be writing them, and whoever asks holds them against its
    /// own bounds.
    pub(super) fn read(&self, offset: u64, bytes: &mut [u8]) -> bool {
        let to = bytes.as_mut_ptr();
        // SAFETY: as in `write`, the other way.
        self.pieces(offset, bytes.len() as u64, |from, at, count| unsafe {
            std::ptr::copy_nonoverlapping(from, to.add(at), count);
        })
    }

    pub(super) fn u64_at(&self, offset: u64) -> Option<u64> {
        let mut bytes = [0; 8];
        self.read(offset, &mut bytes).then(|| u64::from_le_bytes(bytes))
    }
}

pub(super) struct Pool {
    pub(super) buffer: PoolMemory,
    pub(super) ranges: PoolRanges,
}

impl Pool {
    pub(super) fn address_of(&self, range: PoolRange) -> GpuAddress {
        self.buffer.address.offset_by(u64::from(range.offset))
    }

    /// A free range of that many bytes with memory behind it. Nothing where the pool is full or the base has
    /// no memory for its step.
    pub(super) fn take(&mut self, base: &mut (impl Base + ?Sized), byte_count: u64) -> Option<PoolRange> {
        let range = self.ranges.take(byte_count)?;
        if self.buffer.reach(base, u64::from(range.offset) + u64::from(range.byte_count)) {
            return Some(range);
        }
        self.ranges.give_back_after(range, Moment::BEFORE_ALL_LISTS);
        None
    }
}

pub struct Rays {
    pub(super) structures: Structures,
    pub(super) pool: Pool,
    pub(super) scratch: LayerBuffer,
    /// What an instance names that names nothing built, and what a program is shown where no
    /// top level stands: built by the first list a call names.
    pub(super) stand_in_bottom_level: MadeStructure,
    pub(super) stand_in_triangle: PoolRange,
    pub(super) stand_in_top_level: TopLevel,
    pub(super) stand_ins_are_built: bool,
    /// The piece of work that has not ended, and its list.
    piece: Option<(ListOfTheGame, PieceOfWork)>,
    pub(super) sizes: HashMap<StructureShape, StructureSizes>,
    pub(super) counts: RayCounts,
    pub(super) first_updates_of_nothing: Vec<UpdateOfNothing>,
    pub(super) unasked: super::compacted_unasked::CompactedUnasked,
    /// The keys of the inputs of bottom levels, for whoever asks for them.
    pub(super) inputs_keys: InputsKeys,
    /// The count of bottom levels built of inputs seen before, where the run asked for it (`repeats`).
    pub(super) repeats: Option<Repeats>,
    /// The bottom levels kept as bytes, where the run asked for that and the device can (`kept`).
    pub(super) kept: Option<super::kept::Kept>,
}

pub(super) fn barrier(scope: BarrierScope, after_stages: Stages, before_stages: Stages) -> Command {
    Command::Barrier(Barrier {
        scope,
        after_stages,
        before_stages,
        visibility: Visibility::Device,
    })
}

pub(super) const WORK_OF_A_CALL: Stages = Stages::DISPATCH.with(Stages::BLIT).with(Stages::ACCELERATION_STRUCTURE);

impl Rays {
    /// With a pool of `pool_byte_count` bytes for all triangles and `scratch_byte_count`
    /// bytes of scratch. Nothing where the base gives no memory or the device has no ray
    /// tracing: the layer then has no ray tracing, and the game's calls are answered with no
    /// structure.
    pub fn new(base: &mut (impl Base + ?Sized), pool_byte_count: u32, scratch_byte_count: u64) -> Option<Self> {
        let mut pool = Pool {
            buffer: PoolMemory::new(base, u64::from(pool_byte_count))?,
            ranges: PoolRanges::new(pool_byte_count),
        };
        let scratch = base.make_buffer(scratch_byte_count)?;
        // One triangle at the origin, which the zeroed pool holds already.
        let stand_in_triangle = pool.take(base, TRIANGLE_BYTE_COUNT)?;
        let bottom_sizes = base.sizes_of(&StructureShape::Bottom {
            usage: StructureUsage::NONE,
            triangle_counts: vec![1],
        })?;
        let stand_in_bottom_level = base.make_structure(bottom_sizes.structure_byte_count)?;
        let layout = TopLevelLayout::holding(0);
        let top_sizes = base.sizes_of(&StructureShape::Top {
            usage: StructureUsage::NONE,
            most_instance_count: layout.capacity,
        })?;
        let structure = base.make_structure(top_sizes.structure_byte_count)?;
        // Shown and read by its one build alike: nothing names it before that build is recorded.
        let shown = base.make_buffer(layout.fresh_byte_count())?;
        let (bytes, _) = layout.fresh_bytes(
            structure.resource_id,
            shown.address,
            &[],
            |_| None,
            stand_in_bottom_level.resource_id,
        );
        shown.write(0, &bytes);
        if scratch_byte_count < bottom_sizes.build_scratch_byte_count.max(top_sizes.build_scratch_byte_count) {
            return None;
        }
        let mut rays = Self {
            structures: Structures::default(),
            pool,
            scratch,
            stand_in_bottom_level,
            stand_in_triangle,
            stand_in_top_level: TopLevel {
                structure,
                usage: StructureUsage::NONE,
                layout,
                shown,
                built_of: 0,
            },
            first_updates_of_nothing: Vec::new(),
            unasked: Default::default(),
            inputs_keys: InputsKeys::default(),
            repeats: super::repeats::is_on().then(Repeats::default),
            stand_ins_are_built: false,
            piece: None,
            sizes: HashMap::default(),
            counts: RayCounts::default(),
            kept: None,
        };
        if let Some(byte_count) = super::kept::byte_count_asked() {
            if rays.keep_bottom_levels(base, byte_count) {
                eprintln!("layer: bottom levels that are never refitted are kept as bytes, in {} MiB at most", byte_count >> 20);
            } else {
                eprintln!("layer: no ray structures are kept: the device has no calls for it, or there is no memory for {} MiB", byte_count >> 20);
            }
        }
        Some(rays)
    }

    pub fn counts(&self) -> RayCounts {
        self.counts
    }

    pub fn first_updates_of_nothing(&self) -> &[UpdateOfNothing] {
        &self.first_updates_of_nothing
    }

    pub fn structures(&self) -> &Structures {
        &self.structures
    }

    /// What programs that trace are given. Nothing before the first call has been recorded: the
    /// stand-in is not built yet, and a dispatch that would trace is to be left out.
    pub fn shown_to_programs(&self) -> Option<ShownToPrograms> {
        let shown = |top: &TopLevel| top.layout.shown_at(top.shown.address);
        self.stand_ins_are_built.then(|| ShownToPrograms {
            top_levels: self.structures.top_levels().map(|(address, top)| (address, shown(top))).collect(),
            stand_in: shown(&self.stand_in_top_level),
        })
    }

    /// Another number whenever `shown_to_programs` may answer something else.
    pub fn changes_of_what_is_shown(&self) -> u64 {
        self.structures.changes_of_top_levels() + u64::from(self.stand_ins_are_built)
    }

    #[cfg(test)]
    pub(super) fn shown_at(&self, game_address: Option<u64>) -> Option<super::instances::Shown> {
        Some(self.shown_to_programs()?.at(game_address))
    }

    /// The bytes of the pool of triangles ever reached, and those free now.
    pub fn pool_reached_and_free(&self) -> (u64, u64) {
        (u64::from(self.pool.ranges.highest_end()), self.pool.ranges.free_byte_count())
    }

    pub fn pool_bytes_with_memory(&self) -> u64 {
        self.pool.buffer.bytes_with_memory()
    }

    /// How many bottom levels were compacted without the game's asking, and the MiB that freed.
    pub fn compacted_unasked(&self) -> (u64, u64) {
        (self.unasked.compacted, self.unasked.bytes_saved >> 20)
    }

    /// The rows of the count of repeats; none where the run did not ask for it.
    pub fn repeats_in_words(&self) -> Vec<(&'static str, u64)> {
        self.repeats.as_ref().map(Repeats::in_words).unwrap_or_default()
    }

    /// The rows of the keys of inputs and what they cost; none where nobody asks for keys.
    pub fn inputs_keys_in_words(&self) -> Vec<(&'static str, u64)> {
        if self.repeats.is_some() || self.kept.is_some() { self.inputs_keys.in_words().to_vec() } else { Vec::new() }
    }

    /// The pool of triangles, for the slot a program reads the corners of its hit through.
    pub fn pool_of_triangles(&self) -> GpuAddress {
        self.pool.buffer.address
    }

    /// The game set a block of memory aside for structures.
    pub fn memory_given(&mut self, block: GameRange) {
        self.structures.block_given(block);
    }

    /// The game gives the block at `address` back: what was named in it ends.
    pub fn memory_given_back(&mut self, base: &mut (impl Base + ?Sized), address: u64) {
        let after = base.moment();
        for (_, structure) in self.structures.block_given_back(address) {
            self.structures.let_go_of(&mut self.pool.ranges, structure, after);
        }
    }

    /// The number of the name at `address`, for `record_ends`; 0 where nothing stands.
    pub fn number_of_the_name_at(&self, address: u64) -> u64 {
        self.structures.number_of_the_name_at(address)
    }

    /// The game ends a record of the structure at `address`. `let_go_as` is the number of the
    /// name that stood there when the game let go of the record, if that was seen. A ready-made
    /// structure stands at the same address for every record of its asset: where a later record
    /// had it made live since, the name is that record's and stays.
    pub fn record_ends(&mut self, base: &mut (impl Base + ?Sized), address: u64, let_go_as: Option<u64>) {
        let stands = self.structures.number_of_the_name_at(address);
        if stands != 0 && let_go_as.is_some_and(|number| number != stands) {
            self.counts.names_kept_past_an_older_record += 1;
        } else {
            self.memory_given_back(base, address);
        }
    }

    /// The GPU has run more commits: what waited for them goes.
    pub fn commits_finished(&mut self, base: &mut (impl Base + ?Sized)) {
        let finished = base.lists_run_up_to();
        self.structures.commits_finished(base, finished);
        self.pool.ranges.commits_finished(finished);
        if let Some(kept) = &mut self.kept {
            kept.commits_finished(finished);
        }
    }

    /// The game builds or updates `count` structures described at `descriptions`.
    pub fn build_called(
        &mut self,
        base: &mut (impl Base + ?Sized),
        memory: &(impl GameMemory + ?Sized),
        list: ListOfTheGame,
        descriptions: u64,
        count: u32,
    ) {
        self.counts.build_calls += 1;
        let builds = builds(memory, descriptions, count);
        self.build_all(base, memory, list, &builds, false);
    }

    /// The game builds `count` structures it loaded: they are built from their inputs, as any
    /// other; the stored bytes are the console's and are not read.
    pub fn rehydrate_called(
        &mut self,
        base: &mut (impl Base + ?Sized),
        memory: &(impl GameMemory + ?Sized),
        list: ListOfTheGame,
        descriptions: u64,
        count: u32,
    ) {
        self.counts.rehydrate_calls += 1;
        let builds: Vec<Build> = rehydrations(memory, descriptions, count)
            .into_iter()
            .map(|(target, inputs_address)| Build {
                target,
                inputs_address,
                source: 0,
                scratch: 0,
                compacted_size_wanted_at: Vec::new(),
            })
            .collect();
        let before = self.counts;
        let repeats_before = self.repeats.as_ref().map(Repeats::never_refitted);
        self.build_all(base, memory, list, &builds, true);
        if let (Some(repeats), Some(before)) = (&mut self.repeats, repeats_before) {
            repeats.the_game_loaded_what_came_since(before);
        }
        self.counts.bottom_levels_loaded += self.counts.bottom_levels_built - before.bottom_levels_built;
        self.counts.triangles_loaded += self.counts.triangles_built - before.triangles_built;
    }

    pub(super) fn refuse(&mut self, base: &mut (impl Base + ?Sized), target: u64, refusal: Refusal) {
        self.counts.refused[refusal.index()] += 1;
        if let Some(stood) = self.structures.forget(target) {
            let after = base.moment();
            self.structures.let_go_of(&mut self.pool.ranges, stood, after);
        }
    }

    /// The piece of work the call on `list` adds to: the one that goes on there, or a new one,
    /// which waits for everything before it, in the queue and in its own list: the game may
    /// have written the triangles' sources just before. Nothing if the base knows no such list;
    /// nothing was recorded then and the call is given up. Whoever takes the piece puts it back.
    pub(super) fn take_the_piece(&mut self, base: &mut (impl Base + ?Sized), list: ListOfTheGame) -> Option<PieceOfWork> {
        if let Some((_, goes_on)) = self.piece.take_if(|(of, _)| *of == list) {
            return Some(goes_on);
        }
        self.piece_ends(base);
        if !base.record(list, barrier(BarrierScope::QueueToEncoder, Stages::ALL, WORK_OF_A_CALL)) {
            self.counts.calls_without_a_list += 1;
            return None;
        }
        base.record(list, barrier(BarrierScope::EncoderToEncoder, WORK_OF_A_CALL, WORK_OF_A_CALL));
        if !self.stand_ins_are_built {
            self.build_stand_ins(base, list);
        }
        Some(PieceOfWork::default())
    }

    pub(super) fn put_the_piece_back(&mut self, list: ListOfTheGame, piece: PieceOfWork) {
        self.piece = Some((list, piece));
    }

    /// No other call belongs to those answered last. Everything after them, in their list and in
    /// the queue, waits for their work.
    pub fn piece_ends(&mut self, base: &mut (impl Base + ?Sized)) {
        let Some((list, piece)) = self.piece.take() else {
            return;
        };
        piece.record(base, list);
        base.record(list, barrier(BarrierScope::EncoderToEncoder, WORK_OF_A_CALL, WORK_OF_A_CALL));
        base.record(list, barrier(BarrierScope::EncoderToQueue, WORK_OF_A_CALL, Stages::ALL));
        base.call_ended(list);
    }

    fn build_stand_ins(&mut self, base: &mut (impl Base + ?Sized), list: ListOfTheGame) {
        let copy = TriangleCopy::of([(1, true)]);
        base.record(list, Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(copy.geometries[0])));
        let top = self.stand_in_top_level;
        let scratch = |at: u64| Scratch {
            address: self.scratch.address.offset_by(at),
            byte_count: self.scratch.byte_count / 2,
        };
        base.record(
            list,
            Command::Ray(RayCommand::BuildBottomLevel {
                structure: self.stand_in_bottom_level.handle,
                triangles: self.pool.address_of(self.stand_in_triangle),
                geometry_count: 1,
                usage: StructureUsage::NONE,
                scratch: scratch(0),
                refits: false,
            }),
        );
        base.record(
            list,
            barrier(
                BarrierScope::EncoderToEncoder,
                Stages::ACCELERATION_STRUCTURE,
                Stages::ACCELERATION_STRUCTURE,
            ),
        );
        base.record(
            list,
            Command::Ray(RayCommand::BuildTopLevel {
                structure: top.structure.handle,
                records: top.shown.address.offset_by(top.layout.records_at()),
                instance_count: top.shown.address.offset_by(top.layout.count_at()),
                most_instance_count: top.layout.capacity,
                usage: StructureUsage::NONE,
                scratch: scratch(0),
            }),
        );
        base.record(
            list,
            barrier(BarrierScope::EncoderToEncoder, Stages::ACCELERATION_STRUCTURE, WORK_OF_A_CALL),
        );
        self.stand_ins_are_built = true;
    }

    pub(super) fn whole_scratch(&self) -> Scratch {
        Scratch {
            address: self.scratch.address,
            byte_count: self.scratch.byte_count,
        }
    }

    fn build_all(
        &mut self,
        base: &mut (impl Base + ?Sized),
        memory: &(impl GameMemory + ?Sized),
        list: ListOfTheGame,
        builds: &[Build],
        from_inputs_alone: bool,
    ) {
        let Some(mut piece) = self.take_the_piece(base, list) else {
            return;
        };
        // The saves before the compacting copies: a save reads the structure as it was built, which a copy
        // of the same call replaces.
        self.keep_what_is_ready(base, &mut piece);
        if super::compacted_unasked::is_on() {
            self.compact_what_is_ready(base, &mut piece);
        }
        for build in builds {
            let built = Inputs::read(memory, build.inputs_address).and_then(|mut inputs| {
                inputs.options.is_update &= !from_inputs_alone;
                match inputs.level {
                    Level::Bottom => self.build_bottom_level(base, memory, list, &mut piece, build, &inputs),
                    Level::Top => self.build_top_level(base, memory, list, &mut piece, build.target, &inputs),
                }
            });
            if let Err(refusal) = built {
                self.refuse(base, build.target, refusal);
            }
        }
        self.put_the_piece_back(list, piece);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::rays::builder_formats::written;
    use crate::rays::memory::GameRange;

    use crate::rays::written_down::*;

    #[test]
    fn a_call_on_a_list_the_base_does_not_know_records_and_changes_nothing() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        base.knows_no_list = true;
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        assert!(base.commands.is_empty() && base.calls_ended.is_empty() && rays.structures().count() == 0);
        assert_eq!(rays.counts().calls_without_a_list, 1);
        assert_eq!(rays.shown_at(Some(0x8000)), None, "nothing is shown before the stand-ins are built");
    }

    #[test]
    fn memory_given_back_ends_what_was_named_in_it_once_the_lists_that_could_use_it_have_run() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        rays.memory_given(GameRange {
            address: 0x7000,
            byte_count: 0x1000,
        });
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        build_bottom(&mut rays, &mut base, &mut memory, 0x7800, 0, (0, 0));
        build_top(&mut rays, &mut base, &mut memory, 0x8000, &[0x7000]);
        assert_eq!(
            base.calls_ended, [LIST; 3],
            "each call's work stands in its list when the call is answered"
        );
        let first = rays.structures().bottom_level_at(0x7000).unwrap().structure.handle;
        base.now = 9;
        rays.memory_given_back(&mut base, 0x7000);
        assert_eq!(rays.structures().count(), 1);
        base.has_run_up_to = 8;
        rays.commits_finished(&mut base);
        assert!(!base.given_back_structures.contains(&first));
        base.has_run_up_to = 9;
        rays.commits_finished(&mut base);
        assert!(base.given_back_structures.contains(&first) && base.given_back_structures.len() == 2);
        // A top level whose memory goes is shown no more.
        rays.memory_given_back(&mut base, 0x8000);
        assert_eq!(rays.shown_at(Some(0x8000)), rays.shown_at(None));
    }

    #[test]
    fn a_name_given_after_the_game_let_go_of_an_older_record_outlives_that_record() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 1, (0, 0));
        let older = rays.number_of_the_name_at(0x7000);
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 1, (0, 0));
        rays.record_ends(&mut base, 0x7000, Some(older));
        assert!(rays.structures().bottom_level_at(0x7000).is_some());
        assert_eq!(rays.counts().names_kept_past_an_older_record, 1);
        // A refit gives no new name: the record it belongs to still ends it.
        let newer = rays.number_of_the_name_at(0x7000);
        update_bottom_from(&mut rays, &mut base, &mut memory, 0x7000, 0x7000);
        assert_eq!(rays.counts().bottom_levels_refitted, 1);
        rays.record_ends(&mut base, 0x7000, Some(newer));
        assert_eq!(rays.structures().count(), 0);
        // Let go of and ended in one go: nobody saw the name before.
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 1, (0, 0));
        rays.record_ends(&mut base, 0x7000, None);
        assert_eq!(rays.structures().count(), 0);
        assert_eq!(rays.counts().names_kept_past_an_older_record, 1);
    }

    #[test]
    fn scratch_is_handed_out_by_a_running_sum_and_starts_again_behind_a_barrier() {
        let mut base = WrittenDown {
            resident: held(),
            ..WrittenDown::default()
        };
        let mut rays = Rays::new(&mut base, POOL_BYTE_COUNT, 1024).unwrap();
        let mut memory = scene();
        let inputs = written::inputs(1, 0, 2, 0, 0x2000);
        let mut descriptions = Vec::new();
        for target in [0x7000u64, 0x7100, 0x7200] {
            descriptions.extend(written::build(target, &inputs, 0, 0, (0, 0)));
        }
        memory.put(0x100, descriptions);
        rays.build_called(&mut base, &memory, LIST, 0x100, 3);
        rays.piece_ends(&mut base);
        let places: Vec<u64> = base
            .ray_commands()
            .iter()
            .skip(2)
            .filter_map(|command| {
                if let RayCommand::BuildBottomLevel { scratch, .. } = command {
                    Some(scratch.address.0 & 0xFFFF_FFFF)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(places, vec![0, 512, 0]);
        let restart = barrier(
            BarrierScope::EncoderToEncoder,
            Stages::ACCELERATION_STRUCTURE,
            Stages::ACCELERATION_STRUCTURE,
        );
        let last_build = base
            .commands
            .iter()
            .rposition(|command| matches!(command, Command::Ray(RayCommand::BuildBottomLevel { .. })))
            .unwrap();
        assert!(base.commands[..last_build].iter().rev().take(6).any(|command| *command == restart));
    }
}
