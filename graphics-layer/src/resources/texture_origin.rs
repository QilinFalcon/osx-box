//! How the game made a texture, and what it says the GPU does with it: read from the texture
//! once the function that makes textures has returned.
//!
//! Read in the code of the one build; nothing compared in the running game. The function that
//! makes a texture takes the first of these cases that fits, and each leaves its mark:
//!
//! - **a ready resource of the host is handed in** with the description (who does so was not
//!   found; the back buffers are made with an allocation of their own);
//! - **plain memory for the CPU** (`texture_memory`);
//! - **placed at once in memory the caller gave**: a flag of the texture;
//! - **only an address**: no tracking number and no object of the host afterwards. The game
//!   keeps the memory and asks for an object when a view is first made;
//! - **an allocation of its own**: another flag of the texture;
//! - everything else gets memory that is given or taken by sga, and is placed there.
//!
//! What the GPU does with a texture the game says to the console in three bits of the usage
//! word, which the function that describes a texture cuts out with one instruction; discovery
//! reads where they stand.
use super::places::{Fields, PlacesError, read_at};
use super::resource::ResourceFacts;
use super::texture_memory::{CpuUse, TextureMemory};
use crate::pass::bound::ResourceObject;

/// WRITTEN DOWN, NOT DERIVED: what the three bits mean, lowest first. They become the low
/// bits of the flags word of the console's description of a resource, whose published
/// meanings are these.
const BIT_OF_A_RENDER_TARGET: u16 = 1 << 0;
const BIT_OF_A_DEPTH_TARGET: u16 = 1 << 1;
const BIT_OF_WRITING_BY_PROGRAMS: u16 = 1 << 2;
const BIT_COUNT_SAID_TO_THE_CONSOLE: u32 = 3;

/// Where a texture and the description handed in with it keep what is read here. From
/// discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureOriginPlaces {
    usage: usize,
    /// How far up the usage word the bits said to the console start.
    usage_bits_for_the_gpu_shift: u32,
    flags: usize,
    flag_placed_at_once: u8,
    flag_own_allocation: u8,
    ready_resource_in_what_is_given: usize,
    memory_in_what_is_given: usize,
}

impl TextureOriginPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        // The control word of the instruction that cuts the bits out: where they start in its
        // low byte, how many in the next (x86's layout, not the game's).
        let control = fields.bits16("texture_usage_bits_for_the_gpu")?;
        let [shift, count] = control.to_le_bytes();
        if u32::from(count) != BIT_COUNT_SAID_TO_THE_CONSOLE || u32::from(shift) + u32::from(count) > u16::BITS {
            return Err(PlacesError::FieldOutOfRange {
                field: "texture_usage_bits_for_the_gpu",
                value: i64::from(control),
            });
        }
        Ok(Self {
            usage: fields.place("resource_usage")?,
            usage_bits_for_the_gpu_shift: u32::from(shift),
            flags: fields.place("texture_flags")?,
            flag_placed_at_once: fields.number("texture_flag_placed_at_once")?,
            flag_own_allocation: fields.number("texture_flag_own_allocation")?,
            ready_resource_in_what_is_given: fields.place("texture_given_ready_resource")?,
            memory_in_what_is_given: fields.place("texture_given_memory")?,
        })
    }
}

/// What the game says the GPU does with a texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkOfTheGpu {
    pub render_target: bool,
    pub depth_target: bool,
    pub written_by_programs: bool,
}

/// What `texture` says the GPU does with it.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes.
pub unsafe fn read_work_of_the_gpu(places: &TextureOriginPlaces, texture: ResourceObject) -> WorkOfTheGpu {
    // SAFETY: a word of the caller's live texture.
    let bits = unsafe { read_at::<u16>(texture.0, places.usage) } >> places.usage_bits_for_the_gpu_shift;
    WorkOfTheGpu {
        render_target: bits & BIT_OF_A_RENDER_TARGET != 0,
        depth_target: bits & BIT_OF_A_DEPTH_TARGET != 0,
        written_by_programs: bits & BIT_OF_WRITING_BY_PROGRAMS != 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HowATextureWasMade {
    OnAReadyResourceOfTheHost,
    PlainForTheCpu(CpuUseOfATexture),
    PlacedAtOnceInGivenMemory,
    OnlyAnAddress,
    WithAnAllocationOfItsOwn,
    PlacedInMemoryGivenOrTaken,
}

/// `CpuUse` in an order, for counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CpuUseOfATexture {
    Writes,
    Reads,
}

/// What was handed to the function that makes textures with the texture: nothing, or the
/// address of a description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GivenWithATexture(pub usize);

/// The memory handed to the function that makes textures for the texture to lie in; nothing
/// where none was handed in, and sga takes memory itself.
///
/// # Safety
/// `given` must be what the game handed the function, still alive.
pub unsafe fn read_memory_given(places: &TextureOriginPlaces, given: GivenWithATexture) -> Option<usize> {
    if given.0 == 0 {
        return None;
    }
    // SAFETY: a word of the description the caller says is alive.
    Some(unsafe { read_at::<usize>(given.0, places.memory_in_what_is_given) }).filter(|memory| *memory != 0)
}

/// Which case of the function that makes textures `texture` took, from the marks it left.
///
/// # Safety
/// `texture` must be a live texture of sga the function has just made, `facts` and `memory`
/// read from it since, and `given` what the game handed the function, still alive.
pub unsafe fn read_how_it_was_made(
    places: &TextureOriginPlaces,
    texture: ResourceObject,
    facts: &ResourceFacts,
    memory: TextureMemory,
    given: GivenWithATexture,
) -> HowATextureWasMade {
    // SAFETY: a word of the description the caller says is alive.
    if given.0 != 0 && unsafe { read_at::<u32>(given.0, places.ready_resource_in_what_is_given) } != 0 {
        return HowATextureWasMade::OnAReadyResourceOfTheHost;
    }
    if let TextureMemory::PlainForTheCpu(cpu_use) = memory {
        return HowATextureWasMade::PlainForTheCpu(match cpu_use {
            CpuUse::Writes => CpuUseOfATexture::Writes,
            CpuUse::Reads => CpuUseOfATexture::Reads,
        });
    }
    // SAFETY: a byte of the caller's live texture.
    let flags = unsafe { read_at::<u8>(texture.0, places.flags) };
    if flags & places.flag_placed_at_once != 0 {
        HowATextureWasMade::PlacedAtOnceInGivenMemory
    } else if facts.tracking_number.is_none() && facts.object_of_the_host == 0 {
        HowATextureWasMade::OnlyAnAddress
    } else if flags & places.flag_own_allocation != 0 {
        HowATextureWasMade::WithAnAllocationOfItsOwn
    } else {
        HowATextureWasMade::PlacedInMemoryGivenOrTaken
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::super::resource::{ResourceKind, TrackingNumber, Usage};
    use super::*;
    use std::num::NonZeroU16;

    const USAGE: usize = 6;
    const FLAGS: usize = 9;
    const PLACED_AT_ONCE: u8 = 0x10;
    const OWN_ALLOCATION: u8 = 0x8;
    const READY_RESOURCE: usize = 4;
    const GIVEN_MEMORY: usize = 8;
    const FIELDS: &[(&str, i64)] = &[
        ("resource_usage", USAGE as i64),
        ("texture_usage_bits_for_the_gpu", 0x304),
        ("texture_flags", FLAGS as i64),
        ("texture_flag_placed_at_once", PLACED_AT_ONCE as i64),
        ("texture_flag_own_allocation", OWN_ALLOCATION as i64),
        ("texture_given_ready_resource", READY_RESOURCE as i64),
        ("texture_given_memory", GIVEN_MEMORY as i64),
    ];

    fn places() -> TextureOriginPlaces {
        TextureOriginPlaces::from_fields(value_of(FIELDS)).unwrap()
    }

    fn facts(tracked: bool, object_of_the_host: usize) -> ResourceFacts {
        ResourceFacts {
            kind: ResourceKind::Texture,
            usage: Usage(0),
            tracking_number: tracked.then_some(TrackingNumber(NonZeroU16::new(7).unwrap())),
            memory_address: 0,
            object_of_the_host,
        }
    }

    #[test]
    fn the_three_bits_are_read_where_the_instruction_cuts_them_out() {
        let work = |usage: u16| {
            let texture = Object::new(16).put(USAGE, usage);
            // SAFETY: the object lives here and is longer than the places.
            unsafe { read_work_of_the_gpu(&places(), ResourceObject(texture.address())) }
        };
        assert_eq!(work(0x0f), WorkOfTheGpu::default());
        let target = WorkOfTheGpu {
            render_target: true,
            ..Default::default()
        };
        assert_eq!(work(0x10), target);
        let depth_written = WorkOfTheGpu {
            render_target: false,
            depth_target: true,
            written_by_programs: true,
        };
        assert_eq!(work(0x60 | 0x100), depth_written);
    }

    #[test]
    fn a_control_word_of_another_bit_count_is_refused() {
        let other = |name: &'static str| {
            if name == "texture_usage_bits_for_the_gpu" {
                Some(0x205)
            } else {
                value_of(FIELDS)(name)
            }
        };
        let refused = PlacesError::FieldOutOfRange {
            field: "texture_usage_bits_for_the_gpu",
            value: 0x205,
        };
        assert_eq!(TextureOriginPlaces::from_fields(other), Err(refused));
    }

    #[test]
    fn the_first_case_that_fits_is_the_one_taken() {
        let how = |flags: u8, facts: &ResourceFacts, memory, ready: u32| {
            let texture = Object::new(16).put(FLAGS, flags);
            let given = Object::new(8).put(READY_RESOURCE, ready);
            // SAFETY: both objects live here and are longer than the places.
            unsafe {
                read_how_it_was_made(
                    &places(),
                    ResourceObject(texture.address()),
                    facts,
                    memory,
                    GivenWithATexture(given.address()),
                )
            }
        };
        let of_the_gpu = TextureMemory::OfTheGpu;
        let for_the_cpu = TextureMemory::PlainForTheCpu(CpuUse::Reads);
        assert_eq!(
            how(PLACED_AT_ONCE, &facts(true, 9), for_the_cpu, 1),
            HowATextureWasMade::OnAReadyResourceOfTheHost
        );
        assert_eq!(
            how(PLACED_AT_ONCE, &facts(true, 9), for_the_cpu, 0),
            HowATextureWasMade::PlainForTheCpu(CpuUseOfATexture::Reads)
        );
        assert_eq!(
            how(PLACED_AT_ONCE | OWN_ALLOCATION, &facts(false, 0), of_the_gpu, 0),
            HowATextureWasMade::PlacedAtOnceInGivenMemory
        );
        assert_eq!(
            how(OWN_ALLOCATION, &facts(false, 0), of_the_gpu, 0),
            HowATextureWasMade::OnlyAnAddress
        );
        assert_eq!(
            how(OWN_ALLOCATION, &facts(true, 0), of_the_gpu, 0),
            HowATextureWasMade::WithAnAllocationOfItsOwn
        );
        assert_eq!(
            how(0, &facts(false, 9), of_the_gpu, 0),
            HowATextureWasMade::PlacedInMemoryGivenOrTaken
        );
    }

    #[test]
    fn nothing_given_is_no_ready_resource() {
        let texture = Object::new(16);
        // SAFETY: the object lives here; nothing is read of what is given.
        let how = unsafe {
            read_how_it_was_made(
                &places(),
                ResourceObject(texture.address()),
                &facts(true, 9),
                TextureMemory::OfTheGpu,
                GivenWithATexture(0),
            )
        };
        assert_eq!(how, HowATextureWasMade::PlacedInMemoryGivenOrTaken);
    }

    #[test]
    fn the_memory_given_is_read_where_something_and_memory_was_handed_in() {
        let given = Object::new(0x10).put(GIVEN_MEMORY, 0x9000usize);
        let without = Object::new(0x10);
        // SAFETY: both live in this test.
        unsafe {
            assert_eq!(read_memory_given(&places(), GivenWithATexture(given.address())), Some(0x9000));
            assert_eq!(read_memory_given(&places(), GivenWithATexture(without.address())), None);
            assert_eq!(read_memory_given(&places(), GivenWithATexture(0)), None);
        }
    }
}
