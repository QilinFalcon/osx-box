//! The book of the heap of views: what every slot holds and its mark, the records that lie in
//! no heap, and how a record that is made or copied comes to stand in it.
#[allow(clippy::wildcard_imports)]
use super::*;
use std::collections::BTreeSet;

/// A choice: how many records that lie in no heap are kept by their address.
pub(super) const ROOM_FOR_RECORDS_OUTSIDE: usize = 1 << 16;

/// In the word of a table: a fill of the table that begins at the slot was heard.
pub(super) const A_FILL_WAS_HEARD: u32 = 1 << 31;
/// A call that makes or copies a record wrote the slot last.
pub(super) const A_CALL_WROTE_IT: u32 = 1 << 30;
/// A fill copied a record to the slot last, as a slot of a table that begins before it.
pub(super) const A_FILL_COPIED_INTO_IT: u32 = 1 << 29;
/// With `A_CALL_WROTE_IT`: the call made the record there, so the slot is a view's own
/// and no copy in a table.
pub(super) const A_RECORD_WAS_MADE_THERE: u32 = 1 << 28;
pub(super) const MARKS_OF_A_TABLE: u32 = (1 << 16) - 1;
const _: () = assert!(Mark::COUNT <= 16);

/// In the byte of a slot's mark, beside the mark's code: the slot is a view's own and shows
/// a texture of an owner (`textures`).
pub(super) const SHOWS_A_TEXTURE: u8 = 1 << 7;
const _: () = assert!(Mark::COUNT < SHOWS_A_TEXTURE as usize);

/// Why the layer has no heap: said in the report.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub(super) enum BookNotMade {
    TheLayerIsNotStarted,
    /// The host has no translation to ask yet.
    TheHostHasNoDevice,
    /// The game's heap of views was not made when its first record was heard.
    TheGamesHeapIsNotMade,
    /// The slots the game's heap has leave no room for a pair below the null buffers.
    NoRoomAboveTheGamesSlots,
    TheHeap(NotMade),
    TheTableOfPages(memory_by_address::NotMade),
}

/// What a slot holds, or a record outside the heap stands for.
#[derive(Clone, Copy)]
pub(super) struct Held {
    pub(super) in_the_slot: InASlot,
    pub(super) mark: Mark,
    /// The game's address of the ray structure the record names; 0: it names none.
    pub(super) ray_structure: u64,
}

pub(super) struct Book {
    pub(super) heap: ViewHeap,
    pub(super) memory_by_address: MemoryByAddress,
    /// The first slot above those the game's heap has and the pair of nothing.
    pub(super) first_pair: u32,
    /// The code of the mark of every slot, and `SHOWS_A_TEXTURE`.
    pub(super) marks: Box<[AtomicU8]>,
    /// For the table that begins at a slot: whether a fill was heard and the marks in it.
    /// 0 from every write to the slot.
    pub(super) tables: Box<[AtomicU32]>,
    /// For a slot a fill or a build last wrote as a slot of a table: the first slot of that
    /// table and one more; else 0.
    pub(super) first_slot_of_its_table: Box<[AtomicU32]>,
    /// Which slots hold a copy of a view's own slot that shows a texture.
    pub(super) copies: CopiesOfSlots,
    /// For a slot whose record names a ray structure: the game's address of it; else 0.
    pub(super) ray_structures: Box<[AtomicU64]>,
    /// The slots that named a ray structure when they were written last, or did before.
    pub(super) slots_of_ray_structures: Mutex<BTreeSet<u32>>,
    /// The highest slot written: no copy lies above it.
    pub(super) highest_slot_written: AtomicU32,
    /// How many slots that are a view's own hold what a stage is refused for
    /// (`Mark::refuses_a_stage`).
    pub(super) own_slots_of_no_known_shape: AtomicU32,
    /// The word the game names the heap's first entry with; 0 until a record in it is heard.
    pub(super) start: AtomicU64,
}

pub(super) static BOOK: OnceLock<Book> = OnceLock::new();
pub(super) static MAKING_THE_BOOK: Mutex<()> = Mutex::new(());
pub(super) static BOOK_NOT_MADE: OnceLock<BookNotMade> = OnceLock::new();
pub(super) static OUTSIDE: WordsByKey<ROOM_FOR_RECORDS_OUTSIDE, 7> = WordsByKey::new();

pub(super) fn bit_of(mark: Mark) -> u32 {
    1 << mark.code()
}

impl Book {
    pub(super) fn made(on: &On) -> Result<Book, BookNotMade> {
        let programs = (on.host.programs_read_views)().ok_or(BookNotMade::TheHostHasNoDevice)?;
        let programs_read_memory = (on.host.programs_read_memory)().ok_or(BookNotMade::TheHostHasNoDevice)?;
        let slots_of_the_game = visible_heap_of(KindOfRecords::Views)
            .ok_or(BookNotMade::TheGamesHeapIsNotMade)?
            .record_count;
        let pair_of_nothing = slots_of_the_game;
        let first_pair = pair_of_nothing
            .checked_add(SLOTS_OF_A_PAIR)
            .filter(|first| *first < programs.null_buffer_for_reading.min(programs.null_buffer_for_writing))
            .ok_or(BookNotMade::NoRoomAboveTheGamesSlots)?;
        let library = crate::platform::start::started()
            .ok_or(BookNotMade::TheLayerIsNotStarted)?
            .queue
            .library();
        let heap = ViewHeap::new(library, programs).map_err(BookNotMade::TheHeap)?;
        for slot in pair_of_nothing..first_pair {
            let _ = heap.write(slot, heap.no_buffer());
        }
        let memory_by_address =
            MemoryByAddress::new(library, programs_read_memory, pair_of_nothing).map_err(BookNotMade::TheTableOfPages)?;
        let slot_count = programs.heap_entry_count;
        Ok(Book {
            heap,
            memory_by_address,
            first_pair,
            marks: (0..slot_count).map(|_| AtomicU8::new(0)).collect(),
            tables: (0..slot_count).map(|_| AtomicU32::new(0)).collect(),
            first_slot_of_its_table: (0..slot_count).map(|_| AtomicU32::new(0)).collect(),
            copies: CopiesOfSlots::of_slots(slot_count),
            ray_structures: (0..slot_count).map(|_| AtomicU64::new(0)).collect(),
            slots_of_ray_structures: Mutex::default(),
            highest_slot_written: AtomicU32::new(0),
            own_slots_of_no_known_shape: AtomicU32::new(0),
            start: AtomicU64::new(0),
        })
    }

    pub(super) fn memory(&self) -> MemoryInTheHeap<'_> {
        MemoryInTheHeap {
            heap: &self.heap,
            by_address: &self.memory_by_address,
            first_pair: self.first_pair,
        }
    }

    /// The slot the game's `word` names, if it names a slot of the game's in the heap.
    pub(super) fn slot_of_word(&self, on: &On, word: u64) -> Option<u32> {
        let start = match self.start.load(Ordering::Acquire) {
            0 => return None,
            start => start,
        };
        let bytes = word.checked_sub(start)?;
        let slots_of_the_game = u64::from(self.first_pair - SLOTS_OF_A_PAIR);
        (bytes % on.record_byte_count == 0 && bytes / on.record_byte_count < slots_of_the_game)
            .then(|| (bytes / on.record_byte_count) as u32)
    }

    /// The slot of the record at `address`. A record of views teaches where the heap begins;
    /// only this is asked with one, never a table of a stage, which may be of samplers.
    pub(super) fn slot_of_a_record(&self, on: &On, address: u64) -> Option<u32> {
        let word = on.word_of(address);
        if self.start.load(Ordering::Acquire) == 0
            && let Some(start) = start_of_the_visible_heap_holding(word)
        {
            let _ = self.start.compare_exchange(0, start, Ordering::AcqRel, Ordering::Acquire);
        }
        self.slot_of_word(on, word)
    }

    /// A slot that is not the layer's holds nothing a program could be hurt by.
    pub(super) fn not_the_layers(&self, reason: NotTheLayers, read_as_numbers: [u32; WORDS_READ_AS_NUMBERS]) -> Held {
        Held {
            in_the_slot: InASlot {
                read_as_numbers,
                ..self.heap.nothing()
            },
            mark: Mark::NotTheLayers(reason),
            ray_structure: 0,
        }
    }

    /// A view of a texture that is not the layer's: nothing of the view's own shape and kind,
    /// so that no program reads there through a texture of another shape.
    pub(super) fn nothing_of_a_texture(
        &self,
        reason: NotTheLayers,
        shape: graphics_layer_metal::view_heap::TextureShape,
        kind: graphics_layer_metal::view_heap::KindOfNumbers,
        read_as_numbers: [u32; WORDS_READ_AS_NUMBERS],
    ) -> Held {
        Held {
            in_the_slot: InASlot {
                entry: self.heap.entry_of_nothing_of(shape, kind),
                stride_word: 0,
                read_as_numbers,
            },
            mark: Mark::NotTheLayers(reason),
            ray_structure: 0,
        }
    }

    /// A view of a buffer that is not the layer's: no bytes, and zeros of `kind` for a typed
    /// read. The words a program reads as numbers say no address and no count.
    pub(super) fn no_bytes_of_a_buffer(&self, reason: NotTheLayers, kind: graphics_layer_metal::view_heap::KindOfNumbers) -> Held {
        Held {
            in_the_slot: InASlot {
                entry: self.heap.entry_of_a_buffer_read_as(GpuAddress::NONE, 0, kind),
                stride_word: 0,
                read_as_numbers: [0; WORDS_READ_AS_NUMBERS],
            },
            mark: Mark::NotTheLayers(reason),
            ray_structure: 0,
        }
    }

    pub(super) fn of_the_layer(entry: HeapEntry, stride_word: u32, read_as_numbers: [u32; WORDS_READ_AS_NUMBERS]) -> Held {
        Held {
            in_the_slot: InASlot {
                entry,
                stride_word,
                read_as_numbers,
            },
            mark: Mark::TheLayers,
            ray_structure: 0,
        }
    }

    /// What a slot holds for bytes of the game: they are looked up as bytes a list reads, so
    /// their buffer is resident from now on.
    pub(super) fn held_of_a_buffer(&self, shown: BufferShown, read_as_numbers: [u32; WORDS_READ_AS_NUMBERS]) -> Held {
        let numbers = shown
            .format
            .map_or(graphics_layer_metal::view_heap::KindOfNumbers::Fractions, |format| format.numbers);
        if shown.byte_count == 0 || shown.address == 0 {
            let entry = self.heap.entry_of_a_buffer_read_as(GpuAddress::NONE, 0, numbers);
            return Self::of_the_layer(entry, shown.stride_word, read_as_numbers);
        }
        let bytes = BytesOfTheGame {
            address: shown.address,
            byte_count: shown.byte_count,
        };
        // A view that declares more than the game has memory for shows what is there. The
        // last three: the whole pages around the bytes do not stand, or the device made no
        // buffer over their run (counted by the book of the memory).
        let (address, byte_count) = match super::super::memory_of_the_game::for_the_gpu_as_far_as_memory_stands(bytes) {
            Ok(standing) => standing,
            Err(NotForTheGpu::InNoMemoryOfTheBook) => return self.no_bytes_of_a_buffer(NotTheLayers::InNoMemoryOfTheLayers, numbers),
            Err(NotForTheGpu::RunsIntoNoMemory | NotForTheGpu::RunsIntoAnotherBuffer | NotForTheGpu::RunsIntoPagesThatDoNotFollow) => {
                return self.no_bytes_of_a_buffer(NotTheLayers::PastTheEndOfItsMemory, numbers);
            }
        };
        let shown = BufferShown { byte_count, ..shown };
        let entry = self.heap.entry_of_a_buffer(address, shown.byte_count);
        if shown.format.is_none() {
            return Self::of_the_layer(entry, shown.stride_word, read_as_numbers);
        }
        match typed_view_of(&shown) {
            Ok(texture_id) => Self::of_the_layer(HeapEntry { texture_id, ..entry }, shown.stride_word, read_as_numbers),
            Err(reason) => self.no_bytes_of_a_buffer(reason, numbers),
        }
    }

    /// What the view's own slot of a texture holds: what its texture shows now, or nothing
    /// of its shape.
    pub(super) fn held_of_a_texture(
        &self,
        shown: ShownInASlot,
        entry: Option<HeapEntry>,
        read_as_numbers: [u32; WORDS_READ_AS_NUMBERS],
    ) -> Held {
        let entry = entry.unwrap_or_else(|| self.heap.entry_of_nothing_of(shown.shape, shown.numbers));
        Self::of_the_layer(entry, 0, read_as_numbers)
    }

    /// `written_by`: `A_CALL_WROTE_IT`, with `A_RECORD_WAS_MADE_THERE` or not, or
    /// `A_FILL_COPIED_INTO_IT`. `shows`: `SHOWS_A_TEXTURE` or 0. Whoever writes an own slot
    /// that shows a texture, or a copy of one, holds that own slot (`CopiesOfSlots::hold`).
    fn put_in_slot(&self, slot: u32, held: Held, written_by: u32, shows: u8) {
        let at = slot as usize;
        self.highest_slot_written.fetch_max(slot, Ordering::Relaxed);
        let in_the_slot = match held.ray_structure {
            0 => held.in_the_slot,
            structure => {
                // Noted before the header is asked for: a header that changes after this finds
                // the slot, and one that changed before is the one asked for.
                self.slots_of_ray_structures.lock().unwrap_or_else(PoisonError::into_inner).insert(slot);
                naming_the_structure(structure, held.in_the_slot)
            }
        };
        let written = self.heap.write(slot, in_the_slot);
        let mark = match written {
            Ok(()) => held.mark,
            Err(_) => {
                count(&NOT_WRITTEN);
                Mark::NotTheLayers(NotTheLayers::NotHeard)
            }
        };
        let table_before = self.tables[at].swap(written_by, Ordering::AcqRel);
        if written_by & A_FILL_COPIED_INTO_IT == 0 {
            self.a_call_wrote_a_slot_of_a_table(slot, table_before, mark);
        }
        let mark_before = Mark::of_code(self.marks[at].swap(mark.code() | shows, Ordering::AcqRel) & !SHOWS_A_TEXTURE);
        self.ray_structures[at].store(held.ray_structure, Ordering::Release);
        let stood_in_the_way = |table: u32, mark: Mark| table & A_RECORD_WAS_MADE_THERE != 0 && mark.refuses_a_stage();
        match (stood_in_the_way(table_before, mark_before), stood_in_the_way(written_by, mark)) {
            (false, true) => {
                self.own_slots_of_no_known_shape.fetch_add(1, Ordering::AcqRel);
            }
            (true, false) => {
                self.own_slots_of_no_known_shape.fetch_sub(1, Ordering::AcqRel);
            }
            _ => {}
        }
    }

    /// A call of the game's made or copied a record at `slot`, which a fill or a build last
    /// wrote as a slot of a table (the game writes single slots of a table object after
    /// its build, through the device): the note of that table stands and takes the mark of
    /// what the slot holds now. The mark of what the slot held before stays noted until the
    /// table is written whole again; `noted_before` is what stood at `slot` itself.
    fn a_call_wrote_a_slot_of_a_table(&self, slot: u32, noted_before: u32, mark: Mark) {
        let Some(first) = self.first_slot_of_its_table[slot as usize].load(Ordering::Acquire).checked_sub(1) else {
            return;
        };
        let noted = if first == slot {
            noted_before
        } else {
            self.tables[first as usize].load(Ordering::Acquire)
        };
        self.tables[first as usize].fetch_or(added_to_the_note_by_a_call(noted, mark), Ordering::AcqRel);
    }

    pub(super) fn mark_byte(&self, slot: u32) -> u8 {
        self.marks[slot as usize].load(Ordering::Acquire)
    }

    pub(super) fn in_slot(&self, slot: u32) -> Held {
        let mark = Mark::of_code(self.mark_byte(slot) & !SHOWS_A_TEXTURE);
        match self.heap.at(slot) {
            Some(in_the_slot) => Held {
                in_the_slot,
                mark,
                ray_structure: self.ray_structures[slot as usize].load(Ordering::Acquire),
            },
            None => self.not_the_layers(NotTheLayers::NotHeard, [0; WORDS_READ_AS_NUMBERS]),
        }
    }

    /// The view's own slot whose texture slot `slot` shows: itself or the one it is a copy
    /// of; nothing where it shows no texture of an owner.
    pub(super) fn own_slot_shown_in(&self, slot: u32) -> Option<u32> {
        match self.mark_byte(slot) & SHOWS_A_TEXTURE {
            0 => self.copies.copied_from(slot),
            _ => Some(slot),
        }
    }

    pub(super) fn put_outside(&self, address: u64, held: Held) {
        let InASlot {
            entry,
            stride_word,
            read_as_numbers: [first, second, third, fourth],
        } = held.in_the_slot;
        let words = [
            entry.address,
            entry.texture_id,
            entry.metadata,
            u64::from(stride_word) | u64::from(held.mark.code()) << 32,
            u64::from(first) | u64::from(second) << 32,
            u64::from(third) | u64::from(fourth) << 32,
            held.ray_structure,
        ];
        if !OUTSIDE.set(address, words) {
            count(&NO_ROOM_OUTSIDE);
        }
    }

    pub(super) fn outside(&self, address: u64) -> Held {
        match OUTSIDE.get(address) {
            Some(
                [
                    address,
                    texture_id,
                    metadata,
                    stride_and_mark,
                    first_numbers,
                    last_numbers,
                    ray_structure,
                ],
            ) => Held {
                ray_structure,
                in_the_slot: InASlot {
                    entry: HeapEntry {
                        address,
                        texture_id,
                        metadata,
                    },
                    stride_word: stride_and_mark as u32,
                    read_as_numbers: [
                        first_numbers as u32,
                        (first_numbers >> 32) as u32,
                        last_numbers as u32,
                        (last_numbers >> 32) as u32,
                    ],
                },
                mark: Mark::of_code((stride_and_mark >> 32) as u8),
            },
            None => self.not_the_layers(NotTheLayers::NotHeard, [0; WORDS_READ_AS_NUMBERS]),
        }
    }

    /// The record the game made at `address`, whose slot is `slot`, shows `shown`; `texture`:
    /// whose its texture is, for a view of one.
    pub(super) fn a_record_is_made(
        &self,
        address: u64,
        slot: Option<u32>,
        shown: Result<ViewShown, NotTheLayers>,
        numbers: [u32; WORDS_READ_AS_NUMBERS],
        texture: Option<textures::TextureOfAnOwner>,
    ) -> Mark {
        const MADE_THERE: u32 = A_CALL_WROTE_IT | A_RECORD_WAS_MADE_THERE;
        if let Ok(ViewShown::Texture { shape, numbers: kind }) = shown {
            let held = match (slot, texture) {
                (Some(slot), Some(texture)) => {
                    let shown = ShownInASlot {
                        texture,
                        shape,
                        numbers: kind,
                    };
                    let _being_written = self.copies.write(slot);
                    let mut textures = textures::locked();
                    let entry = textures.a_slot_shows(slot, shown);
                    let held = self.held_of_a_texture(shown, entry, numbers);
                    let _own_slot = self.copies.hold(slot);
                    self.put_in_slot(slot, held, MADE_THERE, SHOWS_A_TEXTURE);
                    return held.mark;
                }
                (None, Some(_)) => self.nothing_of_a_texture(NotTheLayers::ATextureWhoseRecordLiesInNoHeap, shape, kind, numbers),
                (_, None) => self.nothing_of_a_texture(NotTheLayers::ATextureOfNoOwner, shape, kind, numbers),
            };
            self.put_what_shows_no_texture(address, slot, held, MADE_THERE);
            return held.mark;
        }
        let held = match shown {
            Ok(ViewShown::Buffer(buffer)) => self.held_of_a_buffer(buffer, numbers),
            Ok(ViewShown::NothingOfATexture { shape, numbers: kind }) => {
                Self::of_the_layer(self.heap.entry_of_nothing_of(shape, kind), 0, numbers)
            }
            // The slot gets the header of the structure when it is written (`put_in_slot`).
            Ok(ViewShown::RayStructure { address }) => Held {
                ray_structure: address,
                ..Self::of_the_layer(self.heap.nothing().entry, 0, numbers)
            },
            Ok(ViewShown::Texture { .. }) => unreachable!("answered above"),
            // Neither says a format the layer knows: zeros of fractions for a typed read.
            Err(reason @ (NotTheLayers::ABufferOfAResource | NotTheLayers::ABufferOfNoElementSize)) => {
                self.no_bytes_of_a_buffer(reason, graphics_layer_metal::view_heap::KindOfNumbers::Fractions)
            }
            Err(reason) => self.not_the_layers(reason, numbers),
        };
        self.put_what_shows_no_texture(address, slot, held, MADE_THERE);
        held.mark
    }

    pub(super) fn put_what_shows_no_texture(&self, address: u64, slot: Option<u32>, held: Held, written_by: u32) {
        let Some(slot) = slot else {
            return self.put_outside(address, held);
        };
        let _being_written = self.shows_no_texture_from_now_on(slot);
        self.put_in_slot(slot, held, written_by, 0);
    }

    /// Something else is about to be written at `slot`: no change of the texture it showed,
    /// as a view's own slot or as a copy of one, is written there after this, and nobody
    /// else writes the slot until what is returned is dropped. The locks in this order
    /// everywhere: the slot being written, the textures, an own slot.
    fn shows_no_texture_from_now_on(&self, slot: u32) -> SlotBeingWritten<'_> {
        let being_written = self.copies.write(slot);
        if self.mark_byte(slot) & SHOWS_A_TEXTURE != 0 {
            textures::locked().a_slot_shows_no_texture(slot);
        }
        being_written
    }

    /// The game copied the record at `from` to `to`: what stands for the one stands for the
    /// other. The mark of what was copied.
    pub(super) fn a_record_is_copied(&self, on: &On, from: u64, to: u64, to_slot: Option<u32>, written_by: u32) -> Mark {
        let Some(from_slot) = self.slot_of_a_record(on, from) else {
            let held = self.outside(from);
            self.put_what_shows_no_texture(to, to_slot, held, written_by);
            return held.mark;
        };
        let Some(own_slot) = self.own_slot_shown_in(from_slot) else {
            let held = self.in_slot(from_slot);
            self.put_what_shows_no_texture(to, to_slot, held, written_by);
            return held.mark;
        };
        match to_slot {
            Some(to_slot) if to_slot == from_slot => self.in_slot(from_slot).mark,
            Some(to_slot) => {
                let being_written = self.shows_no_texture_from_now_on(to_slot);
                // Read, written and noted with the own slot held, so that a change of the
                // texture finds either the copy or its source already changed.
                let own_slot = self.copies.hold(own_slot);
                let held = self.in_slot(from_slot);
                self.put_in_slot(to_slot, held, written_by, 0);
                own_slot.put_in(&being_written);
                held.mark
            }
            None => {
                // A copy kept by its address is found by no change of the texture: nothing of
                // the shape its source shows.
                let numbers = self.in_slot(from_slot).in_the_slot.read_as_numbers;
                let held = match textures::locked().shown_in_its_own_slot(own_slot) {
                    Some(shown) => {
                        self.nothing_of_a_texture(NotTheLayers::ATextureWhoseRecordLiesInNoHeap, shown.shape, shown.numbers, numbers)
                    }
                    None => self.not_the_layers(NotTheLayers::NotHeard, numbers),
                };
                self.put_outside(to, held);
                held.mark
            }
        }
    }
}

/// What a slot holds whose record names the ray structure at the game's address `structure`.
fn naming_the_structure(structure: u64, in_the_slot: InASlot) -> InASlot {
    let Some(header) = crate::rays::live::header_of(structure) else { return in_the_slot };
    InASlot {
        entry: HeapEntry {
            address: header.0,
            ..in_the_slot.entry
        },
        ..in_the_slot
    }
}

/// Other top levels stand than before: every slot that names one is written again. Called
/// with no slot held by this thread.
pub(crate) fn write_again_the_slots_of_ray_structures() {
    let Some(book) = BOOK.get() else { return };
    let slots = || book.slots_of_ray_structures.lock().unwrap_or_else(PoisonError::into_inner);
    let noted: Vec<u32> = slots().iter().copied().collect();
    for slot in noted {
        let _nobody_writes_it = book.copies.keep(slot);
        match book.ray_structures[slot as usize].load(Ordering::Acquire) {
            0 => {
                slots().remove(&slot);
            }
            structure => {
                let Some(before) = book.heap.at(slot) else { continue };
                if book.heap.write(slot, naming_the_structure(structure, before)).is_err() {
                    count(&NOT_WRITTEN);
                }
            }
        }
    }
}

/// The texture of the view's own slots in `slots` shows `entry` from now on (nothing: none):
/// those slots and every copy of them are written again. Called with the lock of `textures`
/// held, which `_locked` is the witness of: two changes of a texture come one after the other.
pub(in crate::live) fn write_again_the_slots_showing(_locked: &TexturesShown, slots: &[(u32, ShownInASlot)], entry: Option<HeapEntry>) {
    let Some(book) = BOOK.get() else { return };
    let write_again = |slot: u32, shown: &ShownInASlot| {
        let Some(before) = book.heap.at(slot) else { return };
        let entry = entry.unwrap_or_else(|| book.heap.entry_of_nothing_of(shown.shape, shown.numbers));
        if book.heap.write(slot, InASlot { entry, ..before }).is_err() {
            count(&NOT_WRITTEN);
        }
        count(&ENTRIES_OF_TEXTURES_WRITTEN_AGAIN);
    };
    for (slot, shown) in slots {
        let own_slot = book.copies.hold(*slot);
        write_again(*slot, shown);
        own_slot.copies().for_each(|copy| write_again(copy, shown));
    }
}

/// The book, made at the first record heard once the host has a device.
/// The id of the texture buffer a program reads a view with a format through: over the
/// buffer the book of the game's memory has the bytes in, where the view begins.
pub(super) fn typed_view_of(shown: &BufferShown) -> Result<u64, NotTheLayers> {
    let (format, texel_count) = shown.texture_buffer().ok_or(NotTheLayers::ATypedBufferWithoutATextureBuffer)?;
    match super::super::memory_of_the_game::typed_view(shown.address, texel_count, format) {
        // Id 0 hangs the GPU that reads through it: never into the heap.
        Ok(0) | Err(NoTypedView::NotForTheGpu(_)) => Err(NotTheLayers::ATypedBufferNotInACommit),
        Ok(texture_id) => Ok(texture_id),
        Err(NoTypedView::NoTextureBuffer(_)) => Err(NotTheLayers::ATypedBufferWithoutATextureBuffer),
    }
}

pub(super) fn book(on: &On) -> Option<&'static Book> {
    if let Some(book) = BOOK.get() {
        return Some(book);
    }
    let _making = MAKING_THE_BOOK.lock().unwrap_or_else(PoisonError::into_inner);
    if BOOK.get().is_none() {
        match Book::made(on) {
            Ok(book) => {
                let _ = BOOK.set(book);
            }
            Err(why) => {
                let _ = BOOK_NOT_MADE.set(why);
            }
        }
    }
    BOOK.get()
}

/// What the note `noted` of a table gains when a call writes one of its slots, which then
/// holds what `mark` says: nothing where no fill or build of the table was heard, else the
/// note as it stood (the write to the first slot took it away) with the mark.
fn added_to_the_note_by_a_call(noted: u32, mark: Mark) -> u32 {
    if noted & A_FILL_WAS_HEARD == 0 {
        return 0;
    }
    let of_the_mark = if mark == Mark::TheLayers { 0 } else { 1 << mark.code() };
    noted & (A_FILL_WAS_HEARD | MARKS_OF_A_TABLE) | of_the_mark
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_writes_a_slot_of_a_built_table_leaves_the_note_and_adds_its_mark() {
        let past_the_end = Mark::NotTheLayers(NotTheLayers::PastTheEndOfItsMemory);
        let not_heard = Mark::NotTheLayers(NotTheLayers::NotHeard);
        let built = A_FILL_WAS_HEARD | 1 << past_the_end.code();
        assert_eq!(added_to_the_note_by_a_call(built, Mark::TheLayers), built);
        assert_eq!(added_to_the_note_by_a_call(built, not_heard), built | 1 << not_heard.code());
        // The flags of who wrote the slot itself are not the table's.
        assert_eq!(added_to_the_note_by_a_call(built | A_FILL_COPIED_INTO_IT, Mark::TheLayers), built);
    }

    #[test]
    fn a_call_that_writes_a_slot_of_no_table_heard_notes_nothing() {
        let not_heard = Mark::NotTheLayers(NotTheLayers::NotHeard);
        assert_eq!(added_to_the_note_by_a_call(0, not_heard), 0);
        assert_eq!(added_to_the_note_by_a_call(A_CALL_WROTE_IT | A_RECORD_WAS_MADE_THERE, not_heard), 0);
    }
}
