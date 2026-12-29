//! The heap of views a translated program indexes by the game's own slot number, and beside
//! every slot the word of strides and the four words a program finds that reads a view as
//! numbers. All three are memory the GPU reads while the layer writes it: a slot is written
//! whole by whoever records the list that reads it first.
//!
//! No slot ever holds the texture id 0: a program that makes a typed read through such an
//! entry faults the GPU. A slot nobody named holds a texture of one texel of zeros, a view
//! of nothing holds such a texture of the view's own shape and kind of numbers, and an entry
//! of a buffer holds a texture buffer over zeros beside its address
//! (`native/metal4_heap_textures.m`).
use crate::GpuAddress;
use crate::heap::{HEAP_ENTRY_BYTE_COUNT, HeapEntry};
use std::ptr::NonNull;

/// What became of a texture asked of whoever has the device. The first two are the native
/// side's numbers (`SeamsHeapTextureStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeapTextureStatus {
    Made = 0,
    RefusedByTheDevice = 1,
    /// A texture buffer that does not lie in its buffer, or begins where none can.
    OutsideItsBuffer = 2,
    /// Whoever has the device did not answer, or answered with a number not known here.
    NotAnswered = 3,
}

impl HeapTextureStatus {
    pub const ALL: [HeapTextureStatus; 4] = [Self::Made, Self::RefusedByTheDevice, Self::OutsideItsBuffer, Self::NotAnswered];

    pub fn of_word(word: u64) -> Self {
        Self::ALL
            .into_iter()
            .find(|status| *status as u64 == word)
            .unwrap_or(Self::NotAnswered)
    }
}

/// The bytes of one texel of the texture buffer over zeros: four numbers of 32 bits.
pub const TEXTURE_BUFFER_TEXEL_BYTE_COUNT: usize = 16;
/// How many texels of zeros a typed read through an entry of a buffer finds. A choice.
const TEXELS_OF_ZEROS: usize = 1 << 12;
const STRIDE_WORD_BYTE_COUNT: usize = size_of::<u32>();
/// The words beside a slot for a program that reads the view there as numbers.
pub const WORDS_READ_AS_NUMBERS: usize = 4;

/// The shape of a texture as a program declares what it reads (`SeamsHeapTextureShape`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureShape {
    Flat = 0,
    FlatLayers = 1,
    FlatOfSamples = 2,
    FlatLayersOfSamples = 3,
    Volume = 4,
    Cube = 5,
    CubeLayers = 6,
}

impl TextureShape {
    pub const ALL: [TextureShape; 7] = [
        Self::Flat,
        Self::FlatLayers,
        Self::FlatOfSamples,
        Self::FlatLayersOfSamples,
        Self::Volume,
        Self::Cube,
        Self::CubeLayers,
    ];
}

/// What a program reads a texel as (`SeamsHeapTextureNumbers`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindOfNumbers {
    Fractions = 0,
    WholeWithoutSign = 1,
    WholeWithSign = 2,
}

impl KindOfNumbers {
    pub const ALL: [KindOfNumbers; 3] = [Self::Fractions, Self::WholeWithoutSign, Self::WholeWithSign];
}

/// What one slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InASlot {
    pub entry: HeapEntry,
    pub stride_word: u32,
    pub read_as_numbers: [u32; WORDS_READ_AS_NUMBERS],
}

/// Shared memory of a buffer the GPU reads for every list from the moment it is given.
#[derive(Clone, Copy, Debug)]
pub struct HeapMemory {
    pub bytes: NonNull<u8>,
    pub gpu_address: GpuAddress,
    /// The buffer, as whoever has the device names it to a list that copies into it.
    pub buffer: u64,
}

// SAFETY: the memory stands for ever; the heap writes it through `&self` one slot at a time.
unsafe impl Send for HeapMemory {}
unsafe impl Sync for HeapMemory {}

/// Whoever has the device. The textures are made by the layer's own native code.
pub trait ViewHeapMaker: Sync + std::fmt::Debug {
    /// Zeroed memory of that many bytes, never taken away.
    fn memory(&self, byte_count: usize) -> Option<HeapMemory>;
    /// The resource id of a texture of that shape and kind of numbers with one texel of
    /// zeros in every layer, which stands for ever.
    fn texture_of_nothing(&self, shape: TextureShape, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus>;
    /// The resource id of a texture buffer of `texel_count` texels of that kind of numbers
    /// over the first bytes of `memory`, which stands for ever.
    fn texture_buffer_over(&self, memory: &HeapMemory, texel_count: usize, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus>;
}

/// What the translated programs do with the heap of views: one answer for the whole
/// translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramsReadViews {
    /// A program clamps the index of a view in the heap below this.
    pub heap_entry_count: u32,
    /// The slot a program reads instead of one whose stride word says "no buffer here".
    pub null_buffer_for_reading: u32,
    pub null_buffer_for_writing: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotMade {
    NoMemory,
    NoTextureOfNothing(HeapTextureStatus),
    NoTextureBufferOverZeros(HeapTextureStatus),
    /// The two slots of the null buffers are not inside the heap.
    NullBuffersOutsideTheHeap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotWritten {
    PastTheHeap,
    /// One of the two slots the programs read for "no buffer here".
    ASlotOfTheNullBuffers,
    /// An entry with the texture id 0: a typed read through it faults the GPU.
    WithoutATexture,
}

pub struct ViewHeap {
    entries: HeapMemory,
    strides: HeapMemory,
    read_as_numbers: HeapMemory,
    programs: ProgramsReadViews,
    /// By shape, then by kind of numbers.
    textures_of_nothing: [[u64; KindOfNumbers::ALL.len()]; TextureShape::ALL.len()],
    /// By kind of numbers.
    texture_buffers_over_zeros: [u64; KindOfNumbers::ALL.len()],
}

impl ViewHeap {
    /// The heap with every slot holding nothing, and the two null buffers.
    pub fn new(maker: &dyn ViewHeapMaker, programs: ProgramsReadViews) -> Result<Self, NotMade> {
        let entry_count = programs.heap_entry_count as usize;
        if programs.null_buffer_for_reading >= programs.heap_entry_count || programs.null_buffer_for_writing >= programs.heap_entry_count {
            return Err(NotMade::NullBuffersOutsideTheHeap);
        }
        let memory = |byte_count: usize| maker.memory(byte_count).ok_or(NotMade::NoMemory);
        let zeros = memory(TEXELS_OF_ZEROS * TEXTURE_BUFFER_TEXEL_BYTE_COUNT)?;
        let mut textures_of_nothing = [[0; KindOfNumbers::ALL.len()]; TextureShape::ALL.len()];
        for shape in TextureShape::ALL {
            for numbers in KindOfNumbers::ALL {
                textures_of_nothing[shape as usize][numbers as usize] = match maker.texture_of_nothing(shape, numbers) {
                    Ok(0) => return Err(NotMade::NoTextureOfNothing(HeapTextureStatus::NotAnswered)),
                    Ok(id) => id,
                    Err(status) => return Err(NotMade::NoTextureOfNothing(status)),
                };
            }
        }
        let mut texture_buffers_over_zeros = [0; KindOfNumbers::ALL.len()];
        for numbers in KindOfNumbers::ALL {
            texture_buffers_over_zeros[numbers as usize] = match maker.texture_buffer_over(&zeros, TEXELS_OF_ZEROS, numbers) {
                Ok(0) => return Err(NotMade::NoTextureBufferOverZeros(HeapTextureStatus::NotAnswered)),
                Ok(id) => id,
                Err(status) => return Err(NotMade::NoTextureBufferOverZeros(status)),
            };
        }
        let heap = Self {
            entries: memory(entry_count * HEAP_ENTRY_BYTE_COUNT)?,
            strides: memory(entry_count * STRIDE_WORD_BYTE_COUNT)?,
            read_as_numbers: memory(entry_count * WORDS_READ_AS_NUMBERS * size_of::<u32>())?,
            programs,
            textures_of_nothing,
            texture_buffers_over_zeros,
        };
        for slot in 0..programs.heap_entry_count {
            heap.put(slot, heap.nothing());
        }
        for slot in [programs.null_buffer_for_reading, programs.null_buffer_for_writing] {
            heap.put(slot, heap.no_buffer());
        }
        Ok(heap)
    }

    /// What the programs do with this heap, as it was made for.
    pub fn programs(&self) -> ProgramsReadViews {
        self.programs
    }

    /// What a slot holds that names nothing a program reads.
    pub fn entry_of_nothing(&self) -> HeapEntry {
        self.entry_of_nothing_of(TextureShape::Flat, KindOfNumbers::Fractions)
    }

    /// What a slot holds whose view shows nothing, for a program that reads a texture of
    /// that shape and kind of numbers there.
    pub fn entry_of_nothing_of(&self, shape: TextureShape, numbers: KindOfNumbers) -> HeapEntry {
        HeapEntry {
            address: 0,
            texture_id: self.textures_of_nothing[shape as usize][numbers as usize],
            metadata: 0,
        }
    }

    /// A slot nobody named.
    pub fn nothing(&self) -> InASlot {
        InASlot {
            entry: self.entry_of_nothing(),
            stride_word: 0,
            read_as_numbers: [0; WORDS_READ_AS_NUMBERS],
        }
    }

    /// What the slots of the null buffers hold: a buffer of no bytes.
    pub fn no_buffer(&self) -> InASlot {
        InASlot {
            entry: self.entry_of_a_buffer(GpuAddress::NONE, 0),
            stride_word: 0,
            read_as_numbers: [0; WORDS_READ_AS_NUMBERS],
        }
    }

    /// The entry of `byte_count` bytes at `address`; a program reads at most 2^32 - 1 of them.
    pub fn entry_of_a_buffer(&self, address: GpuAddress, byte_count: u64) -> HeapEntry {
        self.entry_of_a_buffer_read_as(address, byte_count, KindOfNumbers::Fractions)
    }

    /// As `entry_of_a_buffer`, for a view whose format a program reads as `numbers`: a
    /// typed read through the entry finds zeros of that kind.
    pub fn entry_of_a_buffer_read_as(&self, address: GpuAddress, byte_count: u64, numbers: KindOfNumbers) -> HeapEntry {
        HeapEntry {
            address: address.0,
            texture_id: self.texture_buffers_over_zeros[numbers as usize],
            metadata: byte_count.min(u64::from(u32::MAX)),
        }
    }

    /// Slot `slot` holds `held` from now on. An entry with the texture id 0 is never
    /// taken, whoever made it.
    pub fn write(&self, slot: u32, held: InASlot) -> Result<(), NotWritten> {
        if held.entry.texture_id == 0 {
            return Err(NotWritten::WithoutATexture);
        }
        self.writable(slot)?;
        self.put(slot, held);
        Ok(())
    }

    fn writable(&self, slot: u32) -> Result<(), NotWritten> {
        if slot >= self.programs.heap_entry_count {
            return Err(NotWritten::PastTheHeap);
        }
        if slot == self.programs.null_buffer_for_reading || slot == self.programs.null_buffer_for_writing {
            return Err(NotWritten::ASlotOfTheNullBuffers);
        }
        Ok(())
    }

    fn put(&self, slot: u32, held: InASlot) {
        // SAFETY: `slot` is below the count the three buffers were made for, and the memory
        // stands for ever. The GPU may read while this writes: only a list that names the
        // slot reads it, and the slot is written before that list is committed.
        unsafe {
            self.strides.bytes.cast::<u32>().add(slot as usize).write_volatile(held.stride_word);
            self.numbers_of(slot).write_volatile(held.read_as_numbers);
            self.entries.bytes.cast::<HeapEntry>().add(slot as usize).write_volatile(held.entry);
        }
    }

    fn numbers_of(&self, slot: u32) -> *mut [u32; WORDS_READ_AS_NUMBERS] {
        // SAFETY: as in `put`, which says what `slot` is.
        unsafe { self.read_as_numbers.bytes.cast::<[u32; WORDS_READ_AS_NUMBERS]>().add(slot as usize).as_ptr() }
    }

    /// What slot `slot` holds now; nothing past the heap.
    pub fn at(&self, slot: u32) -> Option<InASlot> {
        (slot < self.programs.heap_entry_count).then(|| {
            // SAFETY: as in `put`.
            unsafe {
                InASlot {
                    entry: self.entries.bytes.cast::<HeapEntry>().add(slot as usize).read_volatile(),
                    stride_word: self.strides.bytes.cast::<u32>().add(slot as usize).read_volatile(),
                    read_as_numbers: self.numbers_of(slot).read_volatile(),
                }
            }
        })
    }

    /// The ids of the texture buffers that a slot up to `last_slot` shows: an entry of one has
    /// an address too, that of a texture has none.
    pub fn texture_buffers_shown(&self, last_slot: u32) -> impl Iterator<Item = u64> + '_ {
        (0..=last_slot.min(self.programs.heap_entry_count - 1)).filter_map(|slot| {
            // SAFETY: as in `put`.
            let entry = unsafe { self.entries.bytes.cast::<HeapEntry>().add(slot as usize).read_volatile() };
            (entry.address != 0 && entry.texture_id != 0).then_some(entry.texture_id)
        })
    }

    /// Buffers and texture buffers go: every slot up to `last_slot` of whose entry `goes`
    /// says so shows no bytes from now on, of the same elements: its stride word and its
    /// numbers stay, and a typed read finds zeros of the kind `read_as` says for its stride
    /// word. How many slots that were. One pass, however many go.
    pub fn show_no_bytes_where(&self, last_slot: u32, read_as: impl Fn(u32) -> KindOfNumbers, goes: impl Fn(&HeapEntry) -> bool) -> u32 {
        let mut slots = 0;
        for slot in 0..=last_slot.min(self.programs.heap_entry_count - 1) {
            // SAFETY: as in `put`.
            let entry = unsafe { self.entries.bytes.cast::<HeapEntry>().add(slot as usize).read_volatile() };
            if goes(&entry)
                && self.writable(slot).is_ok()
                && let Some(held) = self.at(slot)
            {
                let entry = self.entry_of_a_buffer_read_as(GpuAddress::NONE, 0, read_as(held.stride_word));
                self.put(slot, InASlot { entry, ..held });
                slots += 1;
            }
        }
        slots
    }

    pub fn entries(&self) -> GpuAddress {
        self.entries.gpu_address
    }

    pub fn strides(&self) -> GpuAddress {
        self.strides.gpu_address
    }

    /// Where the words are that a program finds which reads a view as numbers, by slot.
    pub fn read_as_numbers(&self) -> GpuAddress {
        self.read_as_numbers.gpu_address
    }

    /// The buffer of the entries and the byte in it where slot `slot` stands, for a list
    /// that changes a slot in the order of the queue.
    pub fn place_of(&self, slot: u32) -> Option<(u64, usize)> {
        (slot < self.programs.heap_entry_count).then_some((self.entries.buffer, slot as usize * HEAP_ENTRY_BYTE_COUNT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    pub(crate) struct Maker;

    impl ViewHeapMaker for Maker {
        fn memory(&self, byte_count: usize) -> Option<HeapMemory> {
            let words = vec![0u64; byte_count.div_ceil(8)].leak();
            Some(HeapMemory {
                bytes: NonNull::new(words.as_mut_ptr().cast())?,
                gpu_address: GpuAddress(0x1000_0000 + byte_count as u64),
                buffer: byte_count as u64,
            })
        }

        fn texture_of_nothing(&self, shape: TextureShape, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
            Ok(0x100 + shape as u64 * 4 + numbers as u64)
        }

        fn texture_buffer_over(&self, _memory: &HeapMemory, texel_count: usize, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
            Ok(texel_count as u64 + numbers as u64)
        }
    }

    const PROGRAMS: ProgramsReadViews = ProgramsReadViews {
        heap_entry_count: 64,
        null_buffer_for_reading: 62,
        null_buffer_for_writing: 61,
    };

    fn buffer(heap: &ViewHeap, address: u64, byte_count: u64) -> InASlot {
        InASlot {
            entry: heap.entry_of_a_buffer(GpuAddress(address), byte_count),
            stride_word: 4,
            read_as_numbers: [address as u32, 0, 9, 0],
        }
    }

    #[test]
    fn no_slot_of_a_new_heap_has_the_texture_id_zero() {
        let heap = ViewHeap::new(&Maker, PROGRAMS).unwrap();
        for slot in 0..PROGRAMS.heap_entry_count {
            let held = heap.at(slot).unwrap();
            assert_ne!(held.entry.texture_id, 0, "slot {slot}");
            assert_eq!((held.stride_word, held.read_as_numbers), (0, [0; 4]));
        }
        assert_eq!(heap.at(62).unwrap(), heap.no_buffer());
        assert_eq!(heap.at(61).unwrap(), heap.no_buffer());
        assert_eq!(heap.at(60).unwrap(), heap.nothing());
        assert_eq!(heap.at(64), None);
    }

    #[test]
    fn nothing_has_a_texture_of_its_own_for_every_shape_and_kind_of_numbers() {
        let heap = ViewHeap::new(&Maker, PROGRAMS).unwrap();
        let mut ids = Vec::new();
        for shape in TextureShape::ALL {
            for numbers in KindOfNumbers::ALL {
                let entry = heap.entry_of_nothing_of(shape, numbers);
                assert_eq!((entry.address, entry.metadata), (0, 0));
                assert_ne!(entry.texture_id, 0);
                ids.push(entry.texture_id);
            }
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 21);
        assert_eq!(heap.entry_of_nothing(), heap.entry_of_nothing_of(TextureShape::Flat, KindOfNumbers::Fractions));
    }

    #[test]
    fn a_buffer_is_written_with_its_stride_its_numbers_and_a_texture_buffer_beside_it() {
        let heap = ViewHeap::new(&Maker, PROGRAMS).unwrap();
        assert_eq!(heap.write(5, buffer(&heap, 0x4000, 1 << 40)), Ok(()));
        let held = heap.at(5).unwrap();
        assert_eq!((held.entry.address, held.entry.metadata, held.stride_word), (0x4000, u64::from(u32::MAX), 4));
        assert_eq!(held.read_as_numbers, [0x4000, 0, 9, 0]);
        assert_ne!(held.entry.texture_id, 0);
        assert_eq!(heap.write(9, held), Ok(()));
        assert_eq!(heap.at(9), heap.at(5));
        assert_eq!(heap.write(5, heap.nothing()), Ok(()));
        assert_eq!(heap.at(5).unwrap(), heap.nothing());
    }

    #[test]
    fn memory_that_goes_is_shown_by_no_slot_and_what_lies_beside_it_stays() {
        let heap = ViewHeap::new(&Maker, PROGRAMS).unwrap();
        const GONE: u64 = 0x10_0000;
        const BYTES_GONE: u64 = 0x1_0000;
        let begins = [(4, GONE), (5, GONE + BYTES_GONE - 1), (6, GONE + BYTES_GONE), (7, GONE - 1), (40, GONE + 8)];
        for (slot, address) in begins {
            heap.write(slot, buffer(&heap, address, 64)).unwrap();
        }
        let before = |slot| buffer(&heap, begins.iter().find(|(of, _)| *of == slot).unwrap().1, 64);
        let no_bytes_of = |slot, numbers| InASlot {
            entry: heap.entry_of_a_buffer_read_as(GpuAddress::NONE, 0, numbers),
            ..before(slot)
        };
        let whole_with_a_sign = |_| KindOfNumbers::WholeWithSign;
        let gone = |entry: &HeapEntry| entry.address.wrapping_sub(GONE) < BYTES_GONE;
        assert_eq!(heap.show_no_bytes_where(39, whole_with_a_sign, gone), 2);
        assert_eq!(heap.at(4).unwrap(), no_bytes_of(4, KindOfNumbers::WholeWithSign));
        assert_eq!(heap.at(5).unwrap(), no_bytes_of(5, KindOfNumbers::WholeWithSign));
        assert_ne!(heap.at(4).unwrap().entry.texture_id, 0);
        for beside in [6, 7, 40] {
            assert_eq!(heap.at(beside).unwrap(), before(beside), "slot {beside}");
        }
        assert_eq!(heap.at(3).unwrap(), heap.nothing(), "a texture's entry begins nowhere");
        let fractions = |stride_word| {
            assert_eq!(stride_word, 4, "asked with the slot's stride word");
            KindOfNumbers::Fractions
        };
        assert_eq!(heap.show_no_bytes_where(u32::MAX, fractions, gone), 1, "past the heap nothing is read");
        assert_eq!(heap.at(40).unwrap(), no_bytes_of(40, KindOfNumbers::Fractions));
        assert_eq!(heap.show_no_bytes_where(u32::MAX, fractions, |_| false), 0);
    }

    #[test]
    fn what_cannot_be_written_is_refused() {
        let heap = ViewHeap::new(&Maker, PROGRAMS).unwrap();
        let held = buffer(&heap, 1, 1);
        assert_eq!(heap.write(64, held), Err(NotWritten::PastTheHeap));
        assert_eq!(heap.write(62, held), Err(NotWritten::ASlotOfTheNullBuffers));
        assert_eq!(heap.write(61, heap.nothing()), Err(NotWritten::ASlotOfTheNullBuffers));
        let without_a_texture = InASlot {
            entry: HeapEntry {
                texture_id: 0,
                ..held.entry
            },
            ..held
        };
        assert_eq!(heap.write(3, without_a_texture), Err(NotWritten::WithoutATexture));
        assert_eq!(heap.at(3).unwrap(), heap.nothing());
    }

    #[test]
    fn a_heap_is_not_made_without_its_textures_or_with_null_buffers_outside() {
        #[derive(Debug)]
        struct NoTextures(u64);
        impl ViewHeapMaker for NoTextures {
            fn memory(&self, byte_count: usize) -> Option<HeapMemory> {
                Maker.memory(byte_count)
            }
            fn texture_of_nothing(&self, shape: TextureShape, _: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
                match shape {
                    TextureShape::Cube => Err(HeapTextureStatus::RefusedByTheDevice),
                    _ => Ok(self.0),
                }
            }
            fn texture_buffer_over(&self, _memory: &HeapMemory, _texel_count: usize, _: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
                Ok(1)
            }
        }
        assert_eq!(
            ViewHeap::new(&NoTextures(5), PROGRAMS).err(),
            Some(NotMade::NoTextureOfNothing(HeapTextureStatus::RefusedByTheDevice))
        );
        // A maker that answers the id 0 has made nothing.
        assert_eq!(
            ViewHeap::new(&NoTextures(0), PROGRAMS).err(),
            Some(NotMade::NoTextureOfNothing(HeapTextureStatus::NotAnswered))
        );
        let outside = ProgramsReadViews {
            null_buffer_for_reading: 64,
            ..PROGRAMS
        };
        assert_eq!(ViewHeap::new(&Maker, outside).err(), Some(NotMade::NullBuffersOutsideTheHeap));
    }

    #[test]
    fn a_slot_has_a_place_in_the_buffer_of_the_entries() {
        let heap = ViewHeap::new(&Maker, PROGRAMS).unwrap();
        assert_eq!(heap.place_of(2), Some((64 * 24, 48)));
        assert_eq!(heap.place_of(64), None);
        assert_eq!(HeapTextureStatus::of_word(2), HeapTextureStatus::OutsideItsBuffer);
        assert_eq!(HeapTextureStatus::of_word(9), HeapTextureStatus::NotAnswered);
    }
}
