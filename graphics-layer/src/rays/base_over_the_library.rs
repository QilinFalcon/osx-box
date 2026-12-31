//! The base of the ray structures in the game: what they make is made by the layer's native
//! library, and what a call of the builder records becomes one piece of work of the game's
//! list, put there when the call is answered.
//!
//! **Who holds what.** Every structure and buffer made here is held here, by its handle, until
//! `Rays` gives it back; a handle that was not made here, or is given back twice, is not
//! handed to the library.
//!
//! **When something may go.** A recorded list has no commit yet, so `Rays` asks for the
//! moment (`ListsOfTheGame::moment`) and waits until every list recorded by then has run
//! (`ListsRun`). The list of the call in hand is made known to the game's lists before its
//! first command, so that it counts. A list whose programs trace counts from where the game
//! begins it (`ListsOfTheGame::begun_anew`).
use super::base::{Base, LayerBuffer, ListOfTheGame, Moment, UseOnTheGpu};
use super::memory::GameRange;
use crate::pass::host::ListObject;
use crate::platform::metal_queue::WorkOfTheLayer;
use crate::submission::lists_of_the_game::ListsOfTheGame;
use crate::submission::lists_run::ListsRun;
use crate::submission::owed::CommitNumber;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::{BufferHandle, Command, ListRecorder, UploadOffset};
use graphics_layer_metal::native_library::{NativeLibrary, SharedBuffer, Work};
use graphics_layer_metal::ray_structures::{MadeStructure, StructureHandle, StructureMaker, StructureShape, StructureSizes};
use graphics_layer_metal::fast_hash::{Set as HashSet};
use graphics_layer_metal::library_memory::{TILE_BYTE_COUNT, TilesMapped};
use std::ptr::NonNull;
use std::sync::{Mutex, PoisonError};

/// The game's memory as the GPU has it: of whoever keeps the layer's memory over the game's
/// pages.
pub trait GameMemoryOnTheGpu {
    /// Where the GPU has the whole range: resident from the first address given until the
    /// game takes the memory away and every list recorded before that has run, whichever
    /// list reads it. For `UseOnTheGpu::Written` the GPU may write the range, and the game
    /// reads what it wrote at the game's address. Nothing if any byte of the range is not
    /// memory the GPU has.
    fn resident(&mut self, range: GameRange, how: UseOnTheGpu) -> Option<GpuAddress>;
}

impl<M: GameMemoryOnTheGpu + ?Sized> GameMemoryOnTheGpu for Box<M> {
    fn resident(&mut self, range: GameRange, how: UseOnTheGpu) -> Option<GpuAddress> {
        (**self).resident(range, how)
    }
}

/// What makes and gives back on the device: the native library in the game.
/// Steps of a stepped buffer whose memory is made and which the buffer does not show yet: the queue maps them
/// before its next commit (`map_the_steps_that_wait`), where nothing is committed at the same time. A list that
/// names a step is recorded after the step was made, so it is committed behind the mapping.
static STEPS_TO_MAP: Mutex<Vec<(BufferHandle, BufferHandle, TilesMapped)>> = Mutex::new(Vec::new());

/// Called by the queue before everything it commits.
pub fn map_the_steps_that_wait(library: &NativeLibrary) {
    let waiting = std::mem::take(&mut *STEPS_TO_MAP.lock().unwrap_or_else(PoisonError::into_inner));
    for (stepped, memory, tiles) in waiting {
        // SAFETY: both were made by this library and are never given back.
        if !unsafe { library.map_tiles(stepped, Some(memory), &[tiles]) } {
            eprintln!("layer: ERROR: a step of a stepped buffer was not mapped ({tiles:?})");
        }
    }
}

pub trait Device: StructureMaker {
    fn make_shared_buffer(&mut self, byte_count: u64) -> Option<SharedBuffer>;
    /// As `Base::make_stepped_buffer` and `Base::make_step`. Neither is ever given back.
    fn make_stepped_buffer(&mut self, _byte_count: u64) -> Option<(BufferHandle, GpuAddress)> {
        None
    }
    fn make_step(&mut self, _stepped: BufferHandle, _first_byte: u64, _byte_count: u64) -> Option<NonNull<u8>> {
        None
    }
    /// # Safety
    /// `allocation` is the number of a handle this device made and has not been given back,
    /// and no list that is not committed names it.
    unsafe fn give_back(&mut self, allocation: u64);
    fn finished_commit(&self) -> CommitNumber;
}

impl Device for NativeLibrary {
    fn make_shared_buffer(&mut self, byte_count: u64) -> Option<SharedBuffer> {
        NativeLibrary::make_shared_buffer(self, byte_count)
    }

    fn make_stepped_buffer(&mut self, byte_count: u64) -> Option<(BufferHandle, GpuAddress)> {
        if byte_count % TILE_BYTE_COUNT != 0 || byte_count > self.longest_range_of_addresses() {
            return None;
        }
        let made = self.range_of_addresses(byte_count)?;
        Some((made.buffer, made.gpu_address))
    }

    fn make_step(&mut self, stepped: BufferHandle, first_byte: u64, byte_count: u64) -> Option<NonNull<u8>> {
        if first_byte % TILE_BYTE_COUNT != 0 || byte_count % TILE_BYTE_COUNT != 0 {
            return None;
        }
        let memory = self.section(byte_count)?;
        // SAFETY: a buffer this library just made.
        unsafe { self.make_resident(memory.handle.0) };
        let tiles = TilesMapped {
            first_tile: first_byte / TILE_BYTE_COUNT,
            tile_count: byte_count / TILE_BYTE_COUNT,
            first_tile_in_the_section: 0,
        };
        STEPS_TO_MAP.lock().unwrap_or_else(PoisonError::into_inner).push((stepped, memory.handle, tiles));
        Some(memory.bytes)
    }

    unsafe fn give_back(&mut self, allocation: u64) {
        // SAFETY: the caller's promise is the library's.
        unsafe { NativeLibrary::give_back(self, allocation) }
    }

    fn finished_commit(&self) -> CommitNumber {
        CommitNumber(self.progress().finished_commit)
    }
}

pub struct BaseOverTheLibrary<D, M> {
    device: D,
    memory_on_the_gpu: M,
    lists: &'static ListsOfTheGame<WorkOfTheLayer>,
    lists_run: &'static ListsRun,
    /// The work of the call in hand.
    recording: Option<(ListOfTheGame, ListRecorder)>,
    /// The handles of what was made here and not given back.
    held: HashSet<u64>,
}

impl<D: Device, M: GameMemoryOnTheGpu> BaseOverTheLibrary<D, M> {
    /// `lists` and `lists_run` are those of the game's queues (`GameQueues`).
    pub fn new(device: D, memory_on_the_gpu: M, lists: &'static ListsOfTheGame<WorkOfTheLayer>, lists_run: &'static ListsRun) -> Self {
        Self {
            device,
            memory_on_the_gpu,
            lists,
            lists_run,
            recording: None,
            held: HashSet::default(),
        }
    }

    /// The recorder of the call on `list`. Nothing for no list at all.
    fn recorder_of(&mut self, list: ListOfTheGame) -> Option<&mut ListRecorder> {
        if list.0 == 0 {
            return None;
        }
        if let Some(not_ended) = self.recording.as_ref().map(|(of, _)| *of).filter(|of| *of != list) {
            // Its work keeps its place before the next call's.
            self.call_ended(not_ended);
        }
        if self.recording.is_none() {
            // Known to the game's lists from here on: a moment asked during the call counts it.
            self.lists.record(object_of(list), |_| {});
        }
        Some(&mut self.recording.get_or_insert_with(|| (list, ListRecorder::new())).1)
    }

    fn give_back(&mut self, allocation: u64) {
        if self.held.remove(&allocation) {
            // SAFETY: made here and still held, so never given back before; `Base` is promised
            // that every list that may name it has run.
            unsafe { self.device.give_back(allocation) };
        }
    }
}

fn object_of(list: ListOfTheGame) -> ListObject {
    ListObject(list.0 as usize)
}

impl<D: Device, M: GameMemoryOnTheGpu> StructureMaker for BaseOverTheLibrary<D, M> {
    fn sizes_of(&mut self, shape: &StructureShape) -> Option<StructureSizes> {
        self.device.sizes_of(shape)
    }

    fn make_structure(&mut self, byte_count: u64) -> Option<MadeStructure> {
        let made = self.device.make_structure(byte_count)?;
        self.held.insert(made.handle.0);
        Some(made)
    }

    fn keeps_structures(&mut self) -> bool {
        self.device.keeps_structures()
    }

    fn takes_kept_bytes(&mut self, first_bytes: u64) -> bool {
        self.device.takes_kept_bytes(first_bytes)
    }
}

impl<D: Device, M: GameMemoryOnTheGpu> Base for BaseOverTheLibrary<D, M> {
    fn resident(&mut self, _: ListOfTheGame, range: GameRange, how: UseOnTheGpu) -> Option<GpuAddress> {
        self.memory_on_the_gpu.resident(range, how)
    }

    fn make_stepped_buffer(&mut self, byte_count: u64) -> Option<(BufferHandle, GpuAddress)> {
        self.device.make_stepped_buffer(byte_count)
    }

    fn make_step(&mut self, stepped: BufferHandle, first_byte: u64, byte_count: u64) -> Option<NonNull<u8>> {
        self.device.make_step(stepped, first_byte, byte_count)
    }

    fn make_buffer(&mut self, byte_count: u64) -> Option<LayerBuffer> {
        let made = self.device.make_shared_buffer(byte_count)?;
        self.held.insert(made.handle.0);
        Some(LayerBuffer {
            handle: made.handle,
            address: made.address,
            byte_count,
            bytes: made.bytes,
        })
    }

    fn give_back_buffer(&mut self, buffer: BufferHandle) {
        self.give_back(buffer.0);
    }

    fn give_back_structure(&mut self, structure: StructureHandle) {
        self.give_back(structure.0);
    }

    fn record(&mut self, list: ListOfTheGame, command: Command) -> bool {
        self.recorder_of(list).map(|recorder| recorder.record(command)).is_some()
    }

    fn upload(&mut self, list: ListOfTheGame, bytes: &[u8]) -> Option<UploadOffset> {
        let (place, offset) = self.recorder_of(list)?.upload(bytes.len())?;
        place.copy_from_slice(bytes);
        Some(offset)
    }

    fn call_ended(&mut self, list: ListOfTheGame) {
        let Some((_, recorder)) = self.recording.take_if(|(of, _)| *of == list) else {
            return;
        };
        if !recorder.is_empty() {
            let work = WorkOfTheLayer::Recorded(Work::Compute(recorder.finish()));
            self.lists.record(object_of(list), |list| list.work(work));
        }
    }

    fn moment(&mut self) -> Moment {
        self.lists.moment()
    }

    fn lists_run_up_to(&self) -> Moment {
        self.lists_run.run_up_to(self.device.finished_commit())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::list::{Barrier, BarrierScope, read_list};
    use graphics_layer_metal::stages::{Stages, Visibility};
    use std::ptr::NonNull;

    const LIST: ListOfTheGame = ListOfTheGame(0x40);

    #[derive(Default)]
    struct MadeUp {
        made: u64,
        given_back: Vec<u64>,
        finished: u64,
    }

    impl StructureMaker for &mut MadeUp {
        fn sizes_of(&mut self, _: &StructureShape) -> Option<StructureSizes> {
            None
        }
        fn make_structure(&mut self, _: u64) -> Option<MadeStructure> {
            self.made += 1;
            Some(MadeStructure {
                handle: StructureHandle(self.made),
                resource_id: 0,
            })
        }
    }

    impl Device for &mut MadeUp {
        fn make_shared_buffer(&mut self, _: u64) -> Option<SharedBuffer> {
            self.made += 1;
            Some(SharedBuffer {
                handle: BufferHandle(self.made),
                address: GpuAddress(0x1000),
                bytes: NonNull::dangling(),
            })
        }
        unsafe fn give_back(&mut self, allocation: u64) {
            self.given_back.push(allocation);
        }
        fn finished_commit(&self) -> CommitNumber {
            CommitNumber(self.finished)
        }
    }

    struct NoMemory;

    impl GameMemoryOnTheGpu for NoMemory {
        fn resident(&mut self, _: GameRange, _: UseOnTheGpu) -> Option<GpuAddress> {
            None
        }
    }

    type Recorded = (&'static ListsOfTheGame<WorkOfTheLayer>, &'static ListsRun);

    fn base(device: &mut MadeUp) -> (BaseOverTheLibrary<&mut MadeUp, NoMemory>, Recorded) {
        let lists: &ListsOfTheGame<WorkOfTheLayer> = Box::leak(Box::default());
        let lists_run: &ListsRun = Box::leak(Box::default());
        (BaseOverTheLibrary::new(device, NoMemory, lists, lists_run), (lists, lists_run))
    }

    fn barrier() -> Command {
        Command::Barrier(Barrier {
            scope: BarrierScope::EncoderToEncoder,
            after_stages: Stages::DISPATCH,
            before_stages: Stages::DISPATCH,
            visibility: Visibility::Device,
        })
    }

    fn command_counts(lists: &ListsOfTheGame<WorkOfTheLayer>) -> Vec<usize> {
        let works = lists.take(object_of(LIST)).into_parts().into_iter().flat_map(|part| part.work);
        works
            .map(|work| match work {
                WorkOfTheLayer::Recorded(Work::Compute(list)) => read_list(list.words(), list.upload_bytes().len()).unwrap().len(),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_work_of_a_call_is_one_piece_of_the_games_list_once_the_call_has_ended() {
        let mut device = MadeUp::default();
        let (mut base, (lists, _)) = base(&mut device);
        assert!(base.record(LIST, barrier()) && base.record(LIST, barrier()));
        assert_eq!(base.upload(LIST, &[7; 24]).map(|offset| offset.0 % 8), Some(0));
        base.call_ended(LIST);
        assert!(base.record(LIST, barrier()));
        base.call_ended(LIST);
        // A call that recorded nothing leaves nothing, and there is no list without an object.
        base.call_ended(LIST);
        assert!(!base.record(ListOfTheGame(0), barrier()));
        assert_eq!(command_counts(lists), [2, 1]);
    }

    #[test]
    fn the_list_of_the_call_in_hand_counts_for_a_moment_asked_during_the_call() {
        let mut device = MadeUp::default();
        let (mut base, (lists, lists_run)) = base(&mut device);
        base.record(LIST, barrier());
        let during_the_call = base.moment();
        base.call_ended(LIST);
        // Nothing waits and the GPU has run everything committed, but the list is not submitted.
        lists_run.committed(lists.all_taken_up_to(), CommitNumber(0));
        assert!(base.lists_run_up_to() < during_the_call);
        lists.take(object_of(LIST));
        lists_run.committed(lists.all_taken_up_to(), CommitNumber(3));
        assert!(base.lists_run_up_to() < during_the_call, "committed, not run");
        base.device.finished = 3;
        assert!(base.lists_run_up_to() >= during_the_call);
    }

    #[test]
    fn the_base_in_the_game_may_stand_behind_the_lock_of_the_live_rays() {
        fn may_be_sent<T: Send>() {}
        may_be_sent::<BaseOverTheLibrary<NativeLibrary, Box<dyn GameMemoryOnTheGpu + Send>>>();
    }

    #[test]
    fn only_what_was_made_here_is_given_back_and_only_once() {
        let mut device = MadeUp::default();
        let (mut base, _) = base(&mut device);
        let structure = base.make_structure(64).unwrap().handle;
        let buffer = base.make_buffer(64).unwrap().handle;
        base.give_back_structure(StructureHandle(99));
        base.give_back_buffer(buffer);
        base.give_back_buffer(buffer);
        base.give_back_structure(structure);
        drop(base);
        assert_eq!(device.given_back, [buffer.0, structure.0]);
    }
}
