//! Bottom levels kept as bytes, and loaded from them when the game asks for the same one again.
//!
//! The driver hands a built bottom level out as bytes and makes it again of them, ten to forty times faster
//! than it builds one (`docs/todo.md`, 25 Dec; `local/tools/work/rays-kept/NOTES.md`). The game streams the
//! city out and in while it drives, so it asks again for bottom levels it had before. With
//! `GRAPHICS_LAYER_RAYS_KEPT_MIB=<n>` the layer keeps the bytes of those it built, in `n` MiB of its own, and
//! a build of inputs with a key it knows (`inputs_key`) becomes a load.
//!
//! **Which bottom levels.** Only those that are never refitted and are not an update: of the others the
//! processor cannot know the vertices when the game calls (`inputs_key`).
//!
//! **The steps, each in a piece of work the game's calls make anyway.**
//! 1. A build whose key is not kept has the GPU write, behind the build, how many bytes it would be.
//! 2. Once that list has run, a later call records the save into a range of the arena, and behind it the
//!    size a load of those bytes takes, written into the eight bytes behind them.
//! 3. Once that list has run the bytes are there. They are ready if the size is one, the device says it
//!    takes them, and nothing let them go since.
//! 4. A build of the same key, usage and geometries then makes its triangles as ever (a tracing program
//!    reads the corners of a hit in the pool) and loads the structure. A loaded structure is already as
//!    small as a compacted one, so the layer does not compact it.
//!
//! **Whenever something is not as expected a bottom level is built as before:** a device without the calls
//! (`StructureMaker::keeps_structures`), a key that cannot be read, a size that is none or larger than the
//! built structure, bytes the device does not take, no room.
//!
//! **Memory.** The arena is memory of the layer's that the GPU reads and writes, like the pool of
//! triangles, and comes in the pool's steps: it is the GPU's whole as far as it was reached. What is kept
//! longest without use goes first (`kept_bytes`); a range that goes is taken again only when every list
//! that could read it has run.

use super::base::{Base, Moment};
use super::builder::{Pool, PoolMemory, Rays};
use super::inputs_key::InputsKey;
use super::kept_bytes::KeptBytes;
use super::piece_of_work::PieceOfWork;
use super::pool::{PoolRange, PoolRanges, RANGE_ALIGNMENT_BYTE_COUNT};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::fast_hash::Set as HashSet;
use graphics_layer_metal::ray_structures::{GeometryTriangles, StructureHandle, StructureUsage};
use graphics_layer_metal::ray_words::RayCommand;
use std::collections::VecDeque;
use std::sync::OnceLock;

/// Saves recorded in one call of the game's at most. A save costs the GPU about what a load does (0.002 to
/// 0.05 ms for 512 to 131,072 triangles); the bound is a choice, twice the batch of sixteen the game hands
/// the builder, so that the saves keep up with the builds and a slow frame gets no long tail of them.
const MOST_SAVES_IN_A_CALL: usize = 32;
/// The part of the arena the kept bytes may fill, as (of, parts). The rest is room for ranges that were let
/// go and wait for their lists, and for the gaps between ranges of unlike sizes. A choice.
const PART_OF_THE_ARENA_KEPT: (u64, u64) = (7, 8);
/// A size the GPU writes.
const SIZE_BYTE_COUNT: u64 = 8;
/// The arena in MiB, at least and at most: a step of the pool, and what a range's offset of 32 bits holds.
const ARENA_MIB: std::ops::RangeInclusive<u64> = 32..=2048;

/// The bytes of the arena the run asked for; nothing where it asked for none. Never in the tests of the
/// builds, which turn the keeping on where they want it.
pub(super) fn byte_count_asked() -> Option<u32> {
    static ASKED: OnceLock<Option<u32>> = OnceLock::new();
    *ASKED.get_or_init(|| {
        if cfg!(test) {
            return None;
        }
        let said = std::env::var("GRAPHICS_LAYER_RAYS_KEPT_MIB").ok()?;
        match said.parse::<u64>() {
            Ok(0) => None,
            Ok(mib) if ARENA_MIB.contains(&mib) => u32::try_from(mib << 20).ok(),
            _ => {
                eprintln!(
                    "layer: GRAPHICS_LAYER_RAYS_KEPT_MIB={said} is no size from {} to {} MiB: no ray structures are kept",
                    ARENA_MIB.start(),
                    ARENA_MIB.end()
                );
                None
            }
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The save is recorded and has not run (`Kept::being_written` says when it has).
    BeingWritten,
    /// A load takes a structure of this many bytes.
    Ready { structure_byte_count: u64 },
}

/// The bytes of one bottom level in the arena.
#[derive(Clone, Debug)]
struct KeptStructure {
    /// The bytes, filled up to eight, and eight more for the size of a load.
    range: PoolRange,
    byte_count: u64,
    /// What it was built by and of: a load stands for a build of exactly these.
    usage: StructureUsage,
    geometries: Vec<GeometryTriangles>,
    /// The size its build had: a load that says it takes more is no load.
    built_byte_count: u64,
    state: State,
}

impl KeptStructure {
    /// Where the size of a load is written, from the start of the arena.
    fn size_of_a_load_at(&self) -> u64 {
        u64::from(self.range.offset) + self.byte_count.next_multiple_of(SIZE_BYTE_COUNT)
    }
}

/// A build whose bytes may be kept: the GPU writes their count.
#[derive(Clone, Debug)]
pub(super) struct SizeAsked {
    pub key: InputsKey,
    /// The game's address, the number of the name the build gave, and the structure built.
    pub target: u64,
    pub named_as: u64,
    pub structure: StructureHandle,
    pub built_byte_count: u64,
    pub usage: StructureUsage,
    pub geometries: Vec<GeometryTriangles>,
}

/// What a load needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Loadable {
    pub bytes: GpuAddress,
    pub byte_count: u64,
    pub structure_byte_count: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeptCounts {
    pub loaded: u64,
    pub triangles_loaded: u64,
    pub sizes_asked: u64,
    pub saves: u64,
    pub ready: u64,
    pub let_go_for_room: u64,
    /// Not kept, by why.
    pub no_size: u64,
    pub gone_before_the_save: u64,
    pub larger_than_the_arena: u64,
    pub no_room: u64,
    pub no_size_of_a_load: u64,
    pub not_taken_by_the_device: u64,
}

pub(super) struct Kept {
    arena: Pool,
    entries: KeptBytes<InputsKey, KeptStructure>,
    /// The keys whose size is asked and not answered: no second build of one asks again.
    asked: HashSet<InputsKey>,
    /// Each with the eight bytes of the arena the GPU writes and the moment after its build, oldest first.
    sizes_asked: VecDeque<(SizeAsked, PoolRange, Moment)>,
    /// The saves recorded, oldest first: the key, its range, and the moment after the save.
    being_written: VecDeque<(InputsKey, PoolRange, Moment)>,
    pub(super) counts: KeptCounts,
}

impl Kept {
    fn new(arena: Pool, byte_count: u32) -> Self {
        let (of, parts) = PART_OF_THE_ARENA_KEPT;
        Self {
            arena,
            entries: KeptBytes::new(u64::from(byte_count) / parts * of),
            asked: HashSet::default(),
            sizes_asked: VecDeque::new(),
            being_written: VecDeque::new(),
            counts: KeptCounts::default(),
        }
    }

    /// The kept bytes of a bottom level built by `usage` of `geometries` under `key`, if they are ready:
    /// used now.
    pub(super) fn ready(&mut self, key: &InputsKey, usage: StructureUsage, geometries: &[GeometryTriangles]) -> Option<Loadable> {
        let kept = self.entries.held(key)?;
        let State::Ready { structure_byte_count } = kept.state else {
            return None;
        };
        if kept.usage != usage || kept.geometries != geometries {
            return None;
        }
        let loadable = Loadable {
            bytes: self.arena.address_of(kept.range),
            byte_count: kept.byte_count,
            structure_byte_count,
        };
        self.entries.used(key);
        Some(loadable)
    }

    /// Whether a build under `key` should ask for the size of its bytes: nothing is kept or on its way
    /// under it.
    pub(super) fn wants(&self, key: &InputsKey) -> bool {
        self.entries.held(key).is_none() && !self.asked.contains(key)
    }

    /// Eight zeroed bytes of the arena for the GPU to write the size of `asked`'s bytes to, behind its
    /// build; `after` is the moment after that build. Nothing where the arena has no room for them.
    pub(super) fn ask_for_the_size(&mut self, base: &mut (impl Base + ?Sized), asked: SizeAsked, after: Moment) -> Option<GpuAddress> {
        let slot = self.arena.take(base, SIZE_BYTE_COUNT)?;
        // A fresh range, which no list names yet: the processor may write it.
        self.arena.buffer.write(u64::from(slot.offset), &[0; SIZE_BYTE_COUNT as usize]);
        self.asked.insert(asked.key);
        self.sizes_asked.push_back((asked, slot, after));
        self.counts.sizes_asked += 1;
        Some(self.arena.address_of(slot))
    }

    fn let_go(&mut self, range: PoolRange, after: Moment) {
        self.arena.ranges.give_back_after(range, after);
    }

    /// The save under `key` into `range` has run: its bytes are ready, or go.
    fn the_bytes_are_written(&mut self, base: &mut (impl Base + ?Sized), key: InputsKey, range: PoolRange) {
        // Let go for room since, or kept anew: that one is not this.
        let Some(kept) = self.entries.held(&key).filter(|kept| kept.range == range) else {
            return;
        };
        let size_of_a_load = self
            .arena
            .buffer
            .u64_at(kept.size_of_a_load_at())
            .filter(|size| (1..=kept.built_byte_count).contains(size));
        let first_bytes = self.arena.buffer.u64_at(u64::from(range.offset));
        let taken = first_bytes.is_some_and(|first_bytes| base.takes_kept_bytes(first_bytes));
        match size_of_a_load.filter(|_| taken) {
            Some(structure_byte_count) => {
                if let Some(kept) = self.entries.held_mut(&key) {
                    kept.state = State::Ready { structure_byte_count };
                    self.counts.ready += 1;
                }
            }
            None => {
                let count = if size_of_a_load.is_none() {
                    &mut self.counts.no_size_of_a_load
                } else {
                    &mut self.counts.not_taken_by_the_device
                };
                *count += 1;
                // Its save has run and no load of it was recorded: nothing names the range.
                self.entries.take_out(&key);
                self.let_go(range, Moment::BEFORE_ALL_LISTS);
            }
        }
    }

    pub(super) fn commits_finished(&mut self, finished: Moment) {
        self.arena.ranges.commits_finished(finished);
    }

    /// The MiB of the arena ever reached, the MiB of the bytes kept now, and how many bottom levels they are.
    pub(super) fn reached_and_kept(&self) -> (u64, u64, u64) {
        (
            u64::from(self.arena.ranges.highest_end()) >> 20,
            self.entries.byte_count() >> 20,
            self.entries.count() as u64,
        )
    }
}

impl Rays {
    /// From now on bottom levels that are never refitted are kept as bytes, in an arena of `byte_count`
    /// bytes. False, and nothing is kept, where the device has no calls for it or the base no memory.
    pub fn keep_bottom_levels(&mut self, base: &mut (impl Base + ?Sized), byte_count: u32) -> bool {
        if !base.keeps_structures() {
            return false;
        }
        let Some(buffer) = PoolMemory::new(base, u64::from(byte_count)) else {
            return false;
        };
        let arena = Pool {
            buffer,
            ranges: PoolRanges::new(byte_count),
        };
        self.kept = Some(Kept::new(arena, byte_count));
        true
    }

    pub fn kept_counts(&self) -> Option<KeptCounts> {
        self.kept.as_ref().map(|kept| kept.counts)
    }

    /// The rows of the layer's report; none where nothing is kept.
    pub fn kept_in_words(&self) -> Vec<(&'static str, u64)> {
        let Some(kept) = &self.kept else {
            return Vec::new();
        };
        let counts = &kept.counts;
        let (reached, kept_now, count) = kept.reached_and_kept();
        vec![
            ("kept: bottom levels loaded from kept bytes in place of a build", counts.loaded),
            ("kept: triangles of the bottom levels loaded", counts.triangles_loaded),
            ("kept: builds whose size as bytes was asked", counts.sizes_asked),
            ("kept: saves recorded", counts.saves),
            ("kept: bottom levels whose bytes became ready", counts.ready),
            ("kept: bottom levels kept now", count),
            ("kept: MiB of bytes kept now", kept_now),
            ("kept: MiB of the arena ever reached", reached),
            ("kept: let go for room, the least recently used first", counts.let_go_for_room),
            ("kept: not kept, the GPU wrote no size or one beyond the structure", counts.no_size),
            (
                "kept: not kept, the structure was gone or another before its save",
                counts.gone_before_the_save,
            ),
            ("kept: not kept, larger than the whole arena may hold", counts.larger_than_the_arena),
            ("kept: not kept, no free range of the arena yet", counts.no_room),
            (
                "kept: not kept, no size of a load or one beyond the built structure",
                counts.no_size_of_a_load,
            ),
            ("kept: not kept, the device does not take the bytes", counts.not_taken_by_the_device),
        ]
    }

    /// Before the builds of the call in hand: the bytes whose save has run become ready, and the saves of
    /// the builds whose size the GPU has written are recorded.
    pub(super) fn keep_what_is_ready(&mut self, base: &mut (impl Base + ?Sized), piece: &mut PieceOfWork) {
        let Some(kept) = &mut self.kept else {
            return;
        };
        let run = base.lists_run_up_to();
        while let Some((key, range, _)) = kept.being_written.pop_front_if(|(_, _, after)| *after <= run) {
            kept.the_bytes_are_written(base, key, range);
        }
        for _ in 0..MOST_SAVES_IN_A_CALL {
            let Some((asked, slot, _)) = kept.sizes_asked.pop_front_if(|(_, _, after)| *after <= run) else {
                break;
            };
            kept.asked.remove(&asked.key);
            // The list that wrote it has run, and nothing else names it.
            let written = kept.arena.buffer.u64_at(u64::from(slot.offset));
            kept.let_go(slot, Moment::BEFORE_ALL_LISTS);
            let Some(byte_count) = written.filter(|size| (1..=asked.built_byte_count).contains(size)) else {
                kept.counts.no_size += 1;
                continue;
            };
            // Built again, copied over, compacted or gone since: the structure may not stand any more.
            let stands = self.structures.number_of_the_name_at(asked.target) == asked.named_as
                && self
                    .structures
                    .bottom_level_at(asked.target)
                    .is_some_and(|standing| standing.structure.handle == asked.structure);
            if !stands {
                kept.counts.gone_before_the_save += 1;
                continue;
            }
            let room = byte_count.next_multiple_of(SIZE_BYTE_COUNT) + SIZE_BYTE_COUNT;
            let Some(gone) = kept.entries.make_room_for(room.next_multiple_of(RANGE_ALIGNMENT_BYTE_COUNT)) else {
                kept.counts.larger_than_the_arena += 1;
                continue;
            };
            if !gone.is_empty() {
                // Lists recorded so far may load them.
                let after = base.moment();
                for (_, let_go) in gone {
                    kept.let_go(let_go.range, after);
                    kept.counts.let_go_for_room += 1;
                }
            }
            let Some(range) = kept.arena.take(base, room) else {
                kept.counts.no_room += 1;
                continue;
            };
            let entry = KeptStructure {
                range,
                byte_count,
                usage: asked.usage,
                geometries: asked.geometries,
                built_byte_count: asked.built_byte_count,
                state: State::BeingWritten,
            };
            // A fresh range: the size of a load is none until the GPU has written it.
            kept.arena.buffer.write(entry.size_of_a_load_at(), &[0; SIZE_BYTE_COUNT as usize]);
            let bytes = kept.arena.address_of(range);
            piece.build([RayCommand::KeepBottomLevel {
                structure: asked.structure,
                bytes,
                byte_count,
            }]);
            piece.write_behind_the_builds(RayCommand::WriteSizeOfALoad {
                bytes,
                byte_count,
                at: kept.arena.buffer.address.offset_by(entry.size_of_a_load_at()),
            });
            let after = base.moment();
            // Room was made, and `wants` saw to it that nothing stood under the key: nothing goes here.
            for (_, let_go) in kept.entries.keep(asked.key, entry, u64::from(range.byte_count)).unwrap_or_default() {
                kept.let_go(let_go.range, after);
            }
            kept.being_written.push_back((asked.key, range, after));
            kept.counts.saves += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::memory::PiecesOfMemory;
    use crate::rays::written_down::*;

    /// A base whose device keeps, and rays that keep in an arena of `byte_count` bytes.
    fn keeping(byte_count: u32) -> (Rays, WrittenDown) {
        let (mut rays, mut base) = started();
        base.keeps_structures = true;
        assert!(rays.keep_bottom_levels(&mut base, byte_count));
        (rays, base)
    }

    fn build(rays: &mut Rays, base: &mut WrittenDown, memory: &mut PiecesOfMemory, target: u64) {
        build_bottom(rays, base, memory, target, 0, (0, 0));
    }

    /// What the GPU does when the lists recorded so far run: it writes `size` at `at`, an address of a
    /// buffer of the base's, and the base has then run everything recorded up to now.
    fn the_gpu_writes(base: &mut WrittenDown, at: GpuAddress, size: u64) {
        let (_, bytes) = base
            .buffers
            .iter_mut()
            .find(|(handle, _)| handle.0 == at.0 >> 32)
            .expect("a buffer of the base's");
        bytes[(at.0 & 0xFFFF_FFFF) as usize..][..8].copy_from_slice(&size.to_le_bytes());
    }

    fn the_lists_run(base: &mut WrittenDown) {
        base.has_run_up_to = base.now;
        base.now += 1;
    }

    /// Where the last build asked for the size of its bytes, and of which structure.
    fn size_asked(base: &WrittenDown) -> (StructureHandle, GpuAddress) {
        let asked = base.ray_commands().into_iter().rev().find_map(|command| match command {
            RayCommand::WriteSizeOfKeptBytes { structure, at } => Some((structure, at)),
            _ => None,
        });
        asked.expect("a size of kept bytes was asked")
    }

    /// The last save: the structure, its bytes and their count, and where the size of a load goes.
    fn save(base: &WrittenDown) -> (StructureHandle, GpuAddress, u64, GpuAddress) {
        let commands = base.ray_commands();
        let saved = commands.iter().rev().find_map(|command| match command {
            RayCommand::KeepBottomLevel {
                structure,
                bytes,
                byte_count,
            } => Some((*structure, *bytes, *byte_count)),
            _ => None,
        });
        let (structure, bytes, byte_count) = saved.expect("a save");
        let size_at = commands.iter().rev().find_map(|command| match command {
            RayCommand::WriteSizeOfALoad {
                bytes: of,
                byte_count: count,
                at,
            } if (*of, *count) == (bytes, byte_count) => Some(*at),
            _ => None,
        });
        (structure, bytes, byte_count, size_at.expect("the size of a load of the save"))
    }

    fn count_of(base: &WrittenDown, is_one: impl Fn(&RayCommand) -> bool) -> usize {
        base.ray_commands().iter().filter(|command| is_one(command)).count()
    }

    fn builds(base: &WrittenDown) -> usize {
        count_of(base, |command| matches!(command, RayCommand::BuildBottomLevel { .. }))
    }

    fn loads(base: &WrittenDown) -> usize {
        count_of(base, |command| matches!(command, RayCommand::LoadBottomLevel { .. }))
    }

    /// Builds the mesh of `memory` at `target`, lets the GPU say its bytes are 700, has the next call
    /// (a build of `next` at `next_target`) record the save, and lets the GPU say a load takes 650.
    fn kept_after_two_calls(
        rays: &mut Rays,
        base: &mut WrittenDown,
        memory: &mut PiecesOfMemory,
        target: u64,
        next: &mut PiecesOfMemory,
        next_target: u64,
    ) -> GpuAddress {
        build(rays, base, memory, target);
        let (_, size_at) = size_asked(base);
        the_gpu_writes(base, size_at, 700);
        the_lists_run(base);
        build(rays, base, next, next_target);
        let (_, bytes, _, load_size_at) = save(base);
        the_gpu_writes(base, load_size_at, 650);
        the_lists_run(base);
        bytes
    }

    #[test]
    fn a_mesh_built_again_is_loaded_from_the_bytes_kept_of_its_first_build() {
        let (mut rays, mut base) = keeping(1 << 16);
        let mut memory = scene_with_its_buffers(1);
        build(&mut rays, &mut base, &mut memory, 0x7000);
        let first = rays.structures().bottom_level_at(0x7000).unwrap().clone();
        let (structure, size_at) = size_asked(&base);
        assert_eq!(structure, first.structure.handle);
        assert!(
            matches!(base.ray_commands().last(), Some(RayCommand::WriteSizeOfKeptBytes { .. })),
            "the size is asked behind the build"
        );
        // Before the list has run nothing is saved, and the same mesh is built.
        build(&mut rays, &mut base, &mut memory, 0x7100);
        assert_eq!((builds(&base), rays.kept_counts().unwrap().saves), (1 + 2, 0));
        the_gpu_writes(&mut base, size_at, 700);
        the_lists_run(&mut base);
        // The next call records the save. The mesh is still built: its bytes are not there yet, and its
        // size is not asked a second time.
        build(&mut rays, &mut base, &mut memory, 0x7400);
        let (saved, bytes, byte_count, load_size_at) = save(&base);
        assert_eq!((saved, byte_count), (first.structure.handle, 700));
        assert_eq!(load_size_at, bytes.offset_by(704), "behind the bytes, filled up to eight");
        let counts = rays.kept_counts().unwrap();
        assert_eq!(
            (counts.sizes_asked, counts.saves, counts.ready, builds(&base), loads(&base)),
            (1, 1, 0, 1 + 3, 0)
        );
        the_gpu_writes(&mut base, load_size_at, 650);
        the_lists_run(&mut base);
        // Now it is loaded: its triangles made as ever, no build, a structure of the size a load takes.
        let triangles_made = count_of(&base, |command| matches!(command, RayCommand::MakeTriangles { .. }));
        // This time the game may compact it, and asks for the compacted size at 0xA000.
        memory.put(0x400, 0xA000u64.to_le_bytes().into_iter().chain([0; 8]).collect());
        build_bottom(&mut rays, &mut base, &mut memory, 0x7800, 2, (1, 0x400));
        let loaded = rays.structures().bottom_level_at(0x7800).unwrap().clone();
        assert_eq!((builds(&base), loads(&base)), (1 + 3, 1));
        assert_eq!(
            count_of(&base, |command| matches!(command, RayCommand::MakeTriangles { .. })),
            triangles_made + 2
        );
        assert!(base.ray_commands().contains(&RayCommand::LoadBottomLevel {
            structure: loaded.structure.handle,
            bytes,
            byte_count: 700,
        }));
        assert_eq!(base.made_structures.last(), Some(&(loaded.structure.handle, 650)));
        assert_eq!((loaded.structure_byte_count, loaded.compacted_size), (650, None));
        assert_eq!((&loaded.geometries, loaded.usage), (&first.geometries, first.usage));
        assert_ne!(loaded.triangles, first.triangles, "triangles of its own in the pool");
        // The game asked for the compacted size: the GPU writes the loaded structure's, behind the load.
        assert!(matches!(
            base.ray_commands().last(),
            Some(RayCommand::WriteCompactedSize { structure, .. }) if *structure == loaded.structure.handle
        ));
        let counts = rays.kept_counts().unwrap();
        assert_eq!((counts.loaded, counts.triangles_loaded, counts.ready), (1, 5, 1));
        assert_eq!(rays.counts().bottom_levels_built, 4, "a load is a build the game asked for");
        assert!(
            rays.kept_in_words()
                .contains(&("kept: bottom levels loaded from kept bytes in place of a build", 1))
        );
        assert!(rays.inputs_keys_in_words().contains(&("keys of inputs made", 4)));
    }

    #[test]
    fn only_the_same_mesh_by_the_same_usage_is_loaded_and_nothing_that_may_be_refitted_is_kept() {
        let (mut rays, mut base) = keeping(1 << 16);
        let mut memory = scene_with_its_buffers(1);
        let mut other = scene_with_its_buffers(2);
        kept_after_two_calls(&mut rays, &mut base, &mut memory, 0x7000, &mut other, 0x7100);
        let before = builds(&base);
        // Other vertices, and the same mesh for fast builds: each is built.
        build(&mut rays, &mut base, &mut other, 0x7200);
        build_bottom(&mut rays, &mut base, &mut memory, 0x7300, 8, (0, 0));
        assert_eq!((builds(&base), loads(&base)), (before + 2, 0));
        // One that may be refitted is built, with no key and no size asked.
        let (keys, asked) = (rays.inputs_keys.made, rays.kept_counts().unwrap().sizes_asked);
        build_bottom(&mut rays, &mut base, &mut memory, 0x7400, 1, (0, 0));
        assert_eq!(
            (builds(&base), rays.inputs_keys.made, rays.kept_counts().unwrap().sizes_asked),
            (before + 3, keys, asked)
        );
        // The mesh itself is loaded.
        build(&mut rays, &mut base, &mut memory, 0x7500);
        assert_eq!((builds(&base), loads(&base)), (before + 3, 1));
    }

    #[test]
    fn a_device_without_the_calls_keeps_nothing_and_reads_no_key() {
        let (mut rays, mut base) = started();
        assert!(!rays.keep_bottom_levels(&mut base, 1 << 16));
        let mut memory = scene_with_its_buffers(1);
        build(&mut rays, &mut base, &mut memory, 0x7000);
        build(&mut rays, &mut base, &mut memory, 0x7100);
        assert_eq!((builds(&base), rays.inputs_keys.made), (1 + 2, 0));
        assert!(rays.kept_counts().is_none() && rays.kept_in_words().is_empty());
        assert!(
            !base
                .ray_commands()
                .iter()
                .any(|command| matches!(command, RayCommand::WriteSizeOfKeptBytes { .. }))
        );
    }

    #[test]
    fn a_size_that_is_none_or_a_structure_that_is_gone_keeps_nothing_and_the_mesh_is_built() {
        let (mut rays, mut base) = keeping(1 << 16);
        let mut memory = scene_with_its_buffers(1);
        // The GPU wrote no size.
        build(&mut rays, &mut base, &mut memory, 0x7000);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut memory, 0x7100);
        assert_eq!(rays.kept_counts().unwrap().no_size, 1);
        // A size beyond the structure that was built (1,500 bytes) is none either.
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 1501);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut memory, 0x7200);
        assert_eq!(rays.kept_counts().unwrap().no_size, 2);
        // Something else is built at its address before the save.
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 700);
        build(&mut rays, &mut base, &mut scene_with_its_buffers(9), 0x7200);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut scene_with_its_buffers(8), 0x7300);
        let counts = rays.kept_counts().unwrap();
        assert_eq!((counts.gone_before_the_save, counts.saves), (1, 0));
        assert!(
            !base
                .ray_commands()
                .iter()
                .any(|command| matches!(command, RayCommand::KeepBottomLevel { .. }))
        );
        assert_eq!(loads(&base), 0);
    }

    #[test]
    fn bytes_whose_load_has_no_size_or_that_the_device_does_not_take_go_and_the_mesh_is_asked_again() {
        let (mut rays, mut base) = keeping(1 << 16);
        let mut memory = scene_with_its_buffers(1);
        let mut other = scene_with_its_buffers(2);
        // The size of a load is none.
        build(&mut rays, &mut base, &mut memory, 0x7000);
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 700);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut other, 0x7100);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut memory, 0x7200);
        let counts = rays.kept_counts().unwrap();
        assert_eq!((counts.no_size_of_a_load, counts.ready, loads(&base)), (1, 0, 0));
        // That build asked again, and this time the device does not take the bytes.
        assert_eq!(counts.sizes_asked, 3);
        base.takes_no_kept_bytes = true;
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 700);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut scene_with_its_buffers(3), 0x7300);
        let (_, _, _, load_size_at) = save(&base);
        the_gpu_writes(&mut base, load_size_at, 650);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut memory, 0x7400);
        let counts = rays.kept_counts().unwrap();
        assert_eq!((counts.not_taken_by_the_device, counts.ready, loads(&base)), (1, 0, 0));
        assert_eq!(rays.kept.as_ref().unwrap().reached_and_kept().2, 0, "the bytes went");
    }

    /// An arena of 2,048 bytes keeps 1,792: two bottom levels of 720 bytes each.
    #[test]
    fn what_was_used_longest_ago_goes_for_room_and_its_range_is_free_only_when_its_lists_have_run() {
        let (mut rays, mut base) = keeping(2048);
        let (mut first, mut second, mut third) = (scene_with_its_buffers(1), scene_with_its_buffers(2), scene_with_its_buffers(3));
        // The first is kept and loaded once; the second is kept behind it.
        kept_after_two_calls(&mut rays, &mut base, &mut first, 0x7000, &mut second, 0x7100);
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 700);
        build(&mut rays, &mut base, &mut first, 0x7200);
        let (_, _, _, load_size_at) = save(&base);
        the_gpu_writes(&mut base, load_size_at, 650);
        the_lists_run(&mut base);
        assert_eq!((loads(&base), rays.kept_counts().unwrap().saves), (1, 2));
        // The third finds no room: the second, used longest ago, goes, but its range is not free yet.
        build(&mut rays, &mut base, &mut third, 0x7300);
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 700);
        the_lists_run(&mut base);
        build(&mut rays, &mut base, &mut first, 0x7400);
        let counts = rays.kept_counts().unwrap();
        assert_eq!((counts.ready, counts.let_go_for_room, counts.no_room, counts.saves), (2, 1, 1, 2));
        assert_eq!(loads(&base), 2, "the first is still there");
        // The second is built again, and asks again.
        let before = builds(&base);
        build(&mut rays, &mut base, &mut second, 0x7500);
        assert_eq!(
            (builds(&base), loads(&base), rays.kept_counts().unwrap().sizes_asked),
            (before + 1, 2, 4)
        );
        // Once the lists have run its old range is free, and its save finds room.
        let (_, size_at) = size_asked(&base);
        the_gpu_writes(&mut base, size_at, 700);
        the_lists_run(&mut base);
        rays.commits_finished(&mut base);
        build(&mut rays, &mut base, &mut first, 0x7600);
        let counts = rays.kept_counts().unwrap();
        assert_eq!((counts.saves, counts.no_room, loads(&base)), (3, 1, 3));
    }
}
