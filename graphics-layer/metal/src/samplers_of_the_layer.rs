//! The samplers of the layer: every different sampler made once and kept, the heap of
//! samplers a translated program indexes, and the tables of the samplers fixed in programs.
//!
//! Both the heap and the tables are memory the GPU reads while the layer writes it; an
//! entry is written whole and never taken away, and a sampler is never let go of.
use crate::GpuAddress;
use crate::sampler::{SAMPLER_ENTRY_BYTE_COUNT, SAMPLER_WORD_COUNT, SamplerDescription, SamplerStatus, sampler_entry};
use crate::fast_hash::{Map as HashMap};
use std::ptr::NonNull;

/// Whoever has the device. The sampler itself is made by the layer's own native code
/// (`native/metal4_samplers.m`).
pub trait SamplerMaker: Sync + std::fmt::Debug {
    /// The resource id of a sampler of these words, which stands for ever.
    fn sampler(&self, words: [u64; SAMPLER_WORD_COUNT]) -> Result<u64, SamplerStatus>;
    /// Zeroed memory the GPU reads for every list from now on, where the layer writes it.
    fn memory_for_entries(&self, byte_count: usize) -> Option<EntriesMemory>;
}

#[derive(Clone, Copy, Debug)]
pub struct EntriesMemory {
    pub bytes: NonNull<u8>,
    pub gpu_address: GpuAddress,
}

// SAFETY: the memory stands for ever and is written only through the book that holds it.
unsafe impl Send for EntriesMemory {}

/// What the translated programs do with samplers: one answer for the whole translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramsReadSamplers {
    /// A program clamps the index of a sampler in the heap below this.
    pub heap_entry_count: u32,
    /// The programs add the third word of an entry to the level themselves, so the sampler
    /// must have no bias of its own; otherwise the sampler has it and the word is 0.
    pub adding_the_bias_of_the_entry: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotNamed {
    PastTheHeap,
    NoSampler(SamplerStatus),
    /// The memory of the tables of fixed samplers is used up.
    NoRoomForTheTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotMade {
    NoMemoryForEntries,
    NoPlainSampler(SamplerStatus),
}

type Entry = [u8; SAMPLER_ENTRY_BYTE_COUNT];

pub struct SamplersOfTheLayer {
    maker: &'static dyn SamplerMaker,
    programs: ProgramsReadSamplers,
    /// By the description the sampler was made from, the bias placed.
    made: HashMap<SamplerDescription, u64>,
    heap: EntriesMemory,
    tables: EntriesMemory,
    table_entries_left: usize,
    table_entries_used: usize,
    tables_made: HashMap<Vec<Entry>, GpuAddress>,
}

impl SamplersOfTheLayer {
    /// The heap with every entry the plain sampler, and room for `table_entry_count` entries
    /// of tables of fixed samplers.
    pub fn new(maker: &'static dyn SamplerMaker, programs: ProgramsReadSamplers, table_entry_count: usize) -> Result<Self, NotMade> {
        let memory = |entry_count: usize| {
            maker
                .memory_for_entries(entry_count * SAMPLER_ENTRY_BYTE_COUNT)
                .ok_or(NotMade::NoMemoryForEntries)
        };
        let mut samplers = Self {
            maker,
            programs,
            made: HashMap::default(),
            heap: memory(programs.heap_entry_count as usize)?,
            tables: memory(table_entry_count)?,
            table_entries_left: table_entry_count,
            table_entries_used: 0,
            tables_made: HashMap::default(),
        };
        let plain = samplers.entry_of(SamplerDescription::PLAIN).map_err(|not_named| match not_named {
            NotNamed::NoSampler(status) => NotMade::NoPlainSampler(status),
            NotNamed::PastTheHeap | NotNamed::NoRoomForTheTable => NotMade::NoMemoryForEntries,
        })?;
        for index in 0..programs.heap_entry_count as usize {
            // SAFETY: inside the heap's memory, which has this many entries.
            unsafe { write(samplers.heap, index, &plain) };
        }
        Ok(samplers)
    }

    fn entry_of(&mut self, description: SamplerDescription) -> Result<Entry, NotNamed> {
        let (placed, bias_the_program_adds) = description.placed(self.programs.adding_the_bias_of_the_entry);
        let resource_id = match self.made.get(&placed) {
            Some(resource_id) => *resource_id,
            None => {
                let resource_id = self.maker.sampler(placed.words()).map_err(NotNamed::NoSampler)?;
                self.made.insert(placed, resource_id);
                resource_id
            }
        };
        Ok(sampler_entry(resource_id, bias_the_program_adds))
    }

    /// Entry `index` of the heap is this sampler from now on.
    pub fn name(&mut self, index: u32, description: SamplerDescription) -> Result<(), NotNamed> {
        if index >= self.programs.heap_entry_count {
            return Err(NotNamed::PastTheHeap);
        }
        let entry = self.entry_of(description)?;
        // SAFETY: the index is inside the heap.
        unsafe { write(self.heap, index as usize, &entry) };
        Ok(())
    }

    pub fn heap(&self) -> GpuAddress {
        self.heap.gpu_address
    }

    /// Where the table of these samplers, in this order, is for the GPU: one table for
    /// every equal list.
    pub fn table_of(&mut self, fixed: &[SamplerDescription]) -> Result<GpuAddress, NotNamed> {
        let entries = fixed
            .iter()
            .map(|description| self.entry_of(*description))
            .collect::<Result<Vec<Entry>, NotNamed>>()?;
        if let Some(address) = self.tables_made.get(&entries) {
            return Ok(*address);
        }
        if entries.len() > self.table_entries_left {
            return Err(NotNamed::NoRoomForTheTable);
        }
        for (place, entry) in entries.iter().enumerate() {
            // SAFETY: `table_entries_left` more entries fit behind those used.
            unsafe { write(self.tables, self.table_entries_used + place, entry) };
        }
        let address = self
            .tables
            .gpu_address
            .offset_by((self.table_entries_used * SAMPLER_ENTRY_BYTE_COUNT) as u64);
        self.table_entries_used += entries.len();
        self.table_entries_left -= entries.len();
        self.tables_made.insert(entries, address);
        Ok(address)
    }

    pub fn counts(&self) -> SamplerCounts {
        SamplerCounts {
            samplers_made: self.made.len() as u64,
            tables_made: self.tables_made.len() as u64,
            table_entries_used: self.table_entries_used as u64,
            table_entries_left: self.table_entries_left as u64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SamplerCounts {
    pub samplers_made: u64,
    pub tables_made: u64,
    pub table_entries_used: u64,
    pub table_entries_left: u64,
}

/// # Safety
/// `memory` must have room for entry `index`.
unsafe fn write(memory: EntriesMemory, index: usize, entry: &Entry) {
    // SAFETY: by the contract; the memory is plain bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(entry.as_ptr(), memory.bytes.as_ptr().add(index * SAMPLER_ENTRY_BYTE_COUNT), entry.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::MinMagFilter;
    use std::sync::Mutex;

    const HEAP_AT: u64 = 0x10_0000;

    /// Gives ids from 100 on, and memory at rising addresses.
    #[derive(Debug, Default)]
    struct Maker {
        asked: Mutex<Vec<[u64; SAMPLER_WORD_COUNT]>>,
        memories: Mutex<Vec<(usize, usize)>>,
        gives_no_memory: bool,
    }

    impl SamplerMaker for Maker {
        fn sampler(&self, words: [u64; SAMPLER_WORD_COUNT]) -> Result<u64, SamplerStatus> {
            if words[10] != 0 {
                return Err(SamplerStatus::WithABiasTheGpuHasNot);
            }
            let mut asked = self.asked.lock().unwrap();
            asked.push(words);
            Ok(99 + asked.len() as u64)
        }

        fn memory_for_entries(&self, byte_count: usize) -> Option<EntriesMemory> {
            if self.gives_no_memory {
                return None;
            }
            let bytes = Box::leak(vec![0u8; byte_count].into_boxed_slice());
            let mut memories = self.memories.lock().unwrap();
            memories.push((bytes.as_ptr() as usize, byte_count));
            Some(EntriesMemory {
                bytes: NonNull::new(bytes.as_mut_ptr())?,
                gpu_address: GpuAddress(HEAP_AT * memories.len() as u64),
            })
        }
    }

    fn book(heap_entry_count: u32, table_entry_count: usize) -> (&'static Maker, SamplersOfTheLayer) {
        let maker: &'static Maker = Box::leak(Box::default());
        let programs = ProgramsReadSamplers {
            heap_entry_count,
            adding_the_bias_of_the_entry: true,
        };
        (maker, SamplersOfTheLayer::new(maker, programs, table_entry_count).unwrap())
    }

    fn entries(maker: &Maker, memory: usize) -> Vec<(u64, u32)> {
        let (address, byte_count) = maker.memories.lock().unwrap()[memory];
        // SAFETY: the leaked bytes of the test's maker.
        let bytes = unsafe { std::slice::from_raw_parts(address as *const u8, byte_count) };
        bytes
            .chunks(SAMPLER_ENTRY_BYTE_COUNT)
            .map(|entry| {
                (
                    u64::from_le_bytes(entry[..8].try_into().unwrap()),
                    u32::from_le_bytes(entry[16..20].try_into().unwrap()),
                )
            })
            .collect()
    }

    fn nearest() -> SamplerDescription {
        SamplerDescription {
            when_minified: MinMagFilter::Nearest,
            ..SamplerDescription::PLAIN
        }
    }

    #[test]
    fn every_entry_of_a_new_heap_is_the_plain_sampler() {
        let (maker, samplers) = book(4, 0);
        assert_eq!(entries(maker, 0), [(100, 0); 4]);
        assert_eq!(samplers.heap(), GpuAddress(HEAP_AT));
        assert_eq!(*maker.asked.lock().unwrap(), [SamplerDescription::PLAIN.words()]);
    }

    #[test]
    fn a_named_entry_holds_its_sampler_and_the_bias_the_programs_add() {
        let (maker, mut samplers) = book(4, 0);
        assert_eq!(samplers.name(2, nearest().with_level_bias(-0.5)), Ok(()));
        assert_eq!(samplers.name(3, nearest()), Ok(()));
        assert_eq!(samplers.name(1, SamplerDescription::PLAIN.with_level_bias(1.0)), Ok(()));
        let half_down = (-0.5f32).to_bits();
        assert_eq!(entries(maker, 0), [(100, 0), (100, 1.0f32.to_bits()), (101, half_down), (101, 0)]);
        assert_eq!(samplers.counts().samplers_made, 2);
        // Named again: the entry changes in its place.
        assert_eq!(samplers.name(2, SamplerDescription::PLAIN), Ok(()));
        assert_eq!(entries(maker, 0)[2], (100, 0));
        assert_eq!(samplers.name(4, nearest()), Err(NotNamed::PastTheHeap));
    }

    #[test]
    fn a_sampler_the_device_does_not_make_leaves_the_entry_as_it_was() {
        let maker: &'static Maker = Box::leak(Box::default());
        let programs = ProgramsReadSamplers {
            heap_entry_count: 2,
            adding_the_bias_of_the_entry: false,
        };
        let mut samplers = SamplersOfTheLayer::new(maker, programs, 0).unwrap();
        let biased = nearest().with_level_bias(-1.0);
        assert_eq!(samplers.name(0, biased), Err(NotNamed::NoSampler(SamplerStatus::WithABiasTheGpuHasNot)));
        assert_eq!(entries(maker, 0), [(100, 0); 2]);
    }

    #[test]
    fn equal_lists_of_fixed_samplers_are_one_table() {
        let (maker, mut samplers) = book(1, 5);
        let first = samplers.table_of(&[nearest(), SamplerDescription::PLAIN]).unwrap();
        let second = samplers.table_of(&[SamplerDescription::PLAIN, nearest().with_level_bias(2.0)]).unwrap();
        assert_eq!(first, GpuAddress(2 * HEAP_AT));
        assert_eq!(second, GpuAddress(2 * HEAP_AT + 2 * SAMPLER_ENTRY_BYTE_COUNT as u64));
        assert_eq!(samplers.table_of(&[nearest(), SamplerDescription::PLAIN]), Ok(first));
        assert_eq!(
            entries(maker, 1),
            [(101, 0), (100, 0), (100, 0), (101, 2.0f32.to_bits()), (0, 0)]
        );
        assert_eq!(samplers.table_of(&[nearest(), nearest()]), Err(NotNamed::NoRoomForTheTable));
        let counts = samplers.counts();
        assert_eq!((counts.tables_made, counts.table_entries_used, counts.table_entries_left), (2, 4, 1));
    }

    #[test]
    fn without_memory_there_is_no_book() {
        let maker: &'static Maker = Box::leak(Box::new(Maker {
            gives_no_memory: true,
            ..Maker::default()
        }));
        let programs = ProgramsReadSamplers {
            heap_entry_count: 2,
            adding_the_bias_of_the_entry: true,
        };
        assert_eq!(SamplersOfTheLayer::new(maker, programs, 0).err(), Some(NotMade::NoMemoryForEntries));
    }
}
