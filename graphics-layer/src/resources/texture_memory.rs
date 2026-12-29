//! Whether a texture is memory of the GPU or plain memory the CPU writes or reads. The game
//! makes a texture of the second sort as a run of bytes, not as a texture, and its copy goes
//! another way for it (`copy`), so a copy cannot be read without this answer.
//!
//! How it is known: the function that makes a texture tests the usage word and the memory
//! kind of the object and then asks the host for one of two kinds of plain memory; the copy
//! makes the same test on each side. Both are in the one build only; nothing was compared in
//! the running game.
use super::places::{Fields, PlacesError, read_at};
use crate::pass::bound::ResourceObject;

/// WRITTEN DOWN, NOT DERIVED: the game takes one from the memory kind before it compares, with
/// an instruction that has no operand to read. So the kinds of the CPU start at one.
const FIRST_MEMORY_KIND_OF_THE_CPU: u16 = 1;

/// Where a texture keeps what decides this, and the values the game tests for. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureMemoryPlaces {
    usage: usize,
    /// A usage of exactly this is for the CPU.
    usage_for_the_cpu_alone: u16,
    /// A usage with this bit is for the CPU too.
    usage_bit_for_the_cpu: u32,
    memory_kind_word: usize,
    memory_kind_shift: u32,
    memory_kind_bits: u16,
    /// How many memory kinds after the first are the CPU's.
    memory_kinds_of_the_cpu_after_the_first: u16,
    /// The memory kind the CPU reads; the CPU writes the others of its kinds.
    memory_kind_the_cpu_reads: u16,
}

impl TextureMemoryPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        let memory_kind_shift: u32 = fields.number("resource_memory_kind_shift")?;
        let memory_kind_bits = fields.bits16("resource_memory_kind_bits")?;
        // The game spells the kind the CPU reads without shifting the word down first.
        let bits_in_their_place = fields.bits16("resource_memory_kind_bits_in_their_place")?;
        let read_in_its_place = fields.bits16("resource_memory_kind_the_cpu_reads_in_its_place")?;
        let out_of_range = |field, value: u16| PlacesError::FieldOutOfRange {
            field,
            value: i64::from(value),
        };
        if memory_kind_shift >= u16::BITS || bits_in_their_place != memory_kind_bits << memory_kind_shift {
            return Err(out_of_range("resource_memory_kind_bits_in_their_place", bits_in_their_place));
        }
        if read_in_its_place & !bits_in_their_place != 0 {
            return Err(out_of_range("resource_memory_kind_the_cpu_reads_in_its_place", read_in_its_place));
        }
        let usage_bit_for_the_cpu: u32 = fields.number("texture_usage_bit_for_the_cpu")?;
        if usage_bit_for_the_cpu >= u16::BITS {
            return Err(out_of_range("texture_usage_bit_for_the_cpu", usage_bit_for_the_cpu as u16));
        }
        Ok(Self {
            usage: fields.place("resource_usage")?,
            usage_for_the_cpu_alone: fields.bits16("texture_usage_for_the_cpu_alone")?,
            usage_bit_for_the_cpu,
            memory_kind_word: fields.place("resource_memory_kind_word")?,
            memory_kind_shift,
            memory_kind_bits,
            memory_kinds_of_the_cpu_after_the_first: fields.number("texture_memory_kinds_of_the_cpu_after_the_first")?,
            memory_kind_the_cpu_reads: read_in_its_place >> memory_kind_shift,
        })
    }
}

/// What the CPU does with a texture that is plain memory.
///
/// WRITTEN DOWN, NOT DERIVED: which of the two is which. The game hands the host one of two
/// numbers for the kind of plain memory; that the one is memory the CPU fills for the GPU and
/// the other memory the GPU fills for the CPU is the meaning those numbers have at the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CpuUse {
    Writes,
    Reads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureMemory {
    /// A texture as the GPU keeps one.
    OfTheGpu,
    /// Plain bytes, part after part, that the CPU writes or reads; the GPU cannot sample or
    /// draw to it, only copy from or to it.
    PlainForTheCpu(CpuUse),
}

/// Which memory `texture` is.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes.
pub unsafe fn read_texture_memory(places: &TextureMemoryPlaces, texture: ResourceObject) -> TextureMemory {
    // SAFETY: two words of the caller's live texture.
    let (usage, memory_kind_word) = unsafe {
        (
            read_at::<u16>(texture.0, places.usage),
            read_at::<u16>(texture.0, places.memory_kind_word),
        )
    };
    let usage_is_for_the_cpu = usage == places.usage_for_the_cpu_alone || usage & (1 << places.usage_bit_for_the_cpu) != 0;
    let memory_kind = (memory_kind_word >> places.memory_kind_shift) & places.memory_kind_bits;
    let kinds_of_the_cpu = FIRST_MEMORY_KIND_OF_THE_CPU..=FIRST_MEMORY_KIND_OF_THE_CPU + places.memory_kinds_of_the_cpu_after_the_first;
    if !usage_is_for_the_cpu || !kinds_of_the_cpu.contains(&memory_kind) {
        return TextureMemory::OfTheGpu;
    }
    let cpu_use = if memory_kind == places.memory_kind_the_cpu_reads {
        CpuUse::Reads
    } else {
        CpuUse::Writes
    };
    TextureMemory::PlainForTheCpu(cpu_use)
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::*;

    const USAGE: usize = 6;
    const KIND_WORD: usize = 2;
    const FIELDS: &[(&str, i64)] = &[
        ("resource_usage", USAGE as i64),
        ("texture_usage_for_the_cpu_alone", 0x40),
        ("texture_usage_bit_for_the_cpu", 11),
        ("resource_memory_kind_word", KIND_WORD as i64),
        ("resource_memory_kind_shift", 5),
        ("resource_memory_kind_bits", 3),
        ("resource_memory_kind_bits_in_their_place", 3 << 5),
        ("texture_memory_kinds_of_the_cpu_after_the_first", 1),
        ("resource_memory_kind_the_cpu_reads_in_its_place", 2 << 5),
    ];

    fn memory_of(usage: u16, memory_kind: u16) -> TextureMemory {
        let places = TextureMemoryPlaces::from_fields(value_of(FIELDS)).unwrap();
        // Bits beside the memory kind are set, as in a word of the game.
        let texture = Object::new(8).put(USAGE, usage).put(KIND_WORD, memory_kind << 5 | 0x1F | 0x8000);
        // SAFETY: the object lives here and is as long as the places need.
        unsafe { read_texture_memory(&places, ResourceObject(texture.address())) }
    }

    #[test]
    fn the_usage_and_the_memory_kind_decide_together() {
        assert_eq!(memory_of(0x40, 1), TextureMemory::PlainForTheCpu(CpuUse::Writes));
        assert_eq!(memory_of(0x40, 2), TextureMemory::PlainForTheCpu(CpuUse::Reads));
        assert_eq!(memory_of(0x800 | 0x3, 2), TextureMemory::PlainForTheCpu(CpuUse::Reads));
        // The usage alone is not enough, and neither is the memory kind.
        assert_eq!(memory_of(0x40, 0), TextureMemory::OfTheGpu);
        assert_eq!(memory_of(0x40, 3), TextureMemory::OfTheGpu);
        assert_eq!(memory_of(0x8, 1), TextureMemory::OfTheGpu);
        // The usage for the CPU alone counts only when no other bit stands beside it.
        assert_eq!(memory_of(0x40 | 0x8, 1), TextureMemory::OfTheGpu);
    }

    #[test]
    fn two_spellings_of_the_memory_kind_bits_that_do_not_fit_are_refused() {
        const UNFIT: &[(&str, i64)] = &[
            ("resource_usage", 6),
            ("texture_usage_for_the_cpu_alone", 0x40),
            ("texture_usage_bit_for_the_cpu", 11),
            ("resource_memory_kind_word", 2),
            ("resource_memory_kind_shift", 5),
            ("resource_memory_kind_bits", 3),
            ("resource_memory_kind_bits_in_their_place", 3 << 4),
            ("texture_memory_kinds_of_the_cpu_after_the_first", 1),
            ("resource_memory_kind_the_cpu_reads_in_its_place", 2 << 4),
        ];
        let field = "resource_memory_kind_bits_in_their_place";
        assert_eq!(
            TextureMemoryPlaces::from_fields(value_of(UNFIT)),
            Err(PlacesError::FieldOutOfRange { field, value: 3 << 4 })
        );
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let field = "texture_usage_bit_for_the_cpu";
        let places = TextureMemoryPlaces::from_fields(value_of_without(FIELDS, field));
        assert_eq!(places, Err(PlacesError::FieldNotKnown { field }));
    }
}
