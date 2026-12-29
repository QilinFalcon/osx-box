//! The seam of the game's copy function (`copy_body`): the call is read from the two records
//! the game hands it, and the layer answers it whole (`super::copy_pass`). The game's
//! function is not run.
use super::answering::LocatedGame;
use super::copy_pass::{
    Asked, AskedByteCopy, CopiesAnsweredWhole, NotAnswered, SourceOfBytes, memory_of_a_texture_in_plain_memory, rows_of,
};
use crate::pass::bound::ResourceObject;
use crate::pass::copy_host::{ObjectOfTheDevice, SideOfACopy};
use crate::pass::host::BytesOfTheGame;
use crate::platform::place_in_a_list::PlaceInAList;
use crate::platform::resource_object::said_of;
use crate::report::StageReport;
use crate::resources::buffer::{BufferAddress, BufferFacts, BufferPlaces, read_buffer};
use crate::resources::copy::{AskedCopy, CopyPlaces, CopySource, CopyTarget, SpanLength, TextureSide, read_copy};
use crate::resources::places::PlacesError;
use crate::resources::resource::{ResourcePlaces, read_resource};
use crate::resources::row_copy::RowsAre;
use crate::resources::texture::{TexturePlaces, read_texture};
use crate::resources::texture_memory::{TextureMemory, TextureMemoryPlaces, read_texture_memory};
use crate::takeover::Seam;
use std::sync::OnceLock;

pub const COPY_BODY: &str = "copy_body";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRouted {
    Places(PlacesError),
    NotAnswered(NotAnswered),
    RoutedBefore,
}

struct RoutedCopy {
    resources: ResourcePlaces,
    buffers: BufferPlaces,
    textures: TexturePlaces,
    memory: TextureMemoryPlaces,
    places: CopyPlaces,
    answer: CopiesAnsweredWhole,
}

static ROUTED_COPY: OnceLock<RoutedCopy> = OnceLock::new();

/// A buffer as a copy names it.
#[derive(Clone, Copy)]
struct BufferOfACopy {
    facts: BufferFacts,
    /// Where the game placed the object the device made for the buffer; nothing for a buffer
    /// without one.
    placed_at: Option<u64>,
}

/// The copy of bytes into a buffer that `asked` is; nothing for another form, or a buffer of
/// constants the device made no object for. A part of a larger buffer lies where the game's
/// own function for the CPU's address puts it: at the address word plus the part's start.
///
/// A buffer of constants keeps the place of its record in the address word. The game's
/// function hands its list the object the device made for each buffer and a place inside it
/// (the part's start plus the first byte), so the bytes begin where the game placed that
/// object: the address it gave the device with the buffer, which is also the address its
/// record of constants says.
fn asked_byte_copy(asked: &AskedCopy, buffer_of: impl Fn(ResourceObject) -> BufferOfACopy) -> Option<AskedByteCopy> {
    let CopyTarget::Buffer(target) = asked.target else { return None };
    let address_of_byte = |buffer: &BufferOfACopy, first_byte: u64| {
        let address = match buffer.facts.address {
            BufferAddress::OfItsMemory(address) => address,
            BufferAddress::OfItsConstantsEntry(_) => buffer.placed_at?,
        };
        Some(
            address
                .wrapping_add(u64::from(buffer.facts.start_in_larger_buffer.unwrap_or(0)))
                .wrapping_add(first_byte),
        )
    };
    let target_buffer = buffer_of(target.buffer);
    let target_facts = target_buffer.facts;
    let address = address_of_byte(&target_buffer, target.first_byte)?;
    let (source, byte_count) = match asked.source {
        CopySource::Memory(memory) => (SourceOfBytes::MemoryOfTheCpu(memory.address as u64), memory.byte_count),
        CopySource::Buffer(source) => {
            let source_buffer = buffer_of(source.buffer);
            let source_facts = source_buffer.facts;
            let byte_count = match source.length {
                SpanLength::Bytes(byte_count) => byte_count,
                SpanLength::WhatBothSidesHaveLeft => {
                    let left = |facts: &BufferFacts, first_byte| facts.byte_count().saturating_sub(first_byte);
                    left(&source_facts, source.first_byte).min(left(&target_facts, target.first_byte))
                }
            };
            (
                SourceOfBytes::Buffer(address_of_byte(&source_buffer, source.first_byte)?),
                byte_count,
            )
        }
        CopySource::Texture(_) => return None,
    };
    Some(AskedByteCopy {
        source,
        target: BytesOfTheGame { address, byte_count },
    })
}

impl RoutedCopy {
    /// What the call is for the answer of the whole function.
    ///
    /// # Safety
    /// The resources `asked` names must be live resources of sga.
    unsafe fn asked_of_the_whole_answer(&self, asked: Option<&AskedCopy>) -> Asked {
        let Some(asked) = asked else {
            return Asked::NotRead;
        };
        match (asked.target, asked.source) {
            (CopyTarget::Texture(target), CopySource::Texture(source)) => {
                // SAFETY: the caller's textures.
                let (source, target) = unsafe { (self.side_of_a_copy(source), self.side_of_a_copy(target)) };
                match rows_of(&source, &target) {
                    Some(rows_are) => {
                        let object = match rows_are {
                            RowsAre::TheSource => source.of_the_device.0,
                            RowsAre::TheTarget => target.of_the_device.0,
                        };
                        // SAFETY: the object the caller's live texture keeps is one the
                        // device made and the game has not given back.
                        let bytes_of_its_object = (object != 0).then(|| unsafe { said_of(ResourceObject(object)) }.address);
                        Asked::WithRows {
                            source,
                            target,
                            rows_are,
                            memory_address: memory_of_a_texture_in_plain_memory(bytes_of_its_object),
                        }
                    }
                    None if source.is_plain_memory => Asked::BothSidesInPlainMemory,
                    None => Asked::BetweenTextures { source, target },
                }
            }
            (CopyTarget::Texture(_), CopySource::Memory(_)) => Asked::MemoryToATexture,
            (CopyTarget::Texture(_), CopySource::Buffer(_)) | (CopyTarget::Buffer(_), CopySource::Texture(_)) => {
                Asked::BetweenABufferAndATexture
            }
            // SAFETY: the caller's resources.
            (CopyTarget::Buffer(_), _) => match asked_byte_copy(asked, |buffer| unsafe { self.buffer_of_a_copy(buffer) }) {
                Some(bytes) => Asked::Bytes(bytes),
                None => Asked::BytesOfABufferWithoutAnAddress,
            },
        }
    }

    /// # Safety
    /// `buffer` must be a live buffer of sga.
    unsafe fn buffer_of_a_copy(&self, buffer: ResourceObject) -> BufferOfACopy {
        // SAFETY: the caller's buffer; the object it keeps is one the device made and the
        // game has not given back.
        unsafe {
            let object = read_resource(&self.resources, buffer).object_of_the_host;
            BufferOfACopy {
                facts: read_buffer(&self.buffers, buffer),
                placed_at: (object != 0).then(|| said_of(ResourceObject(object)).address),
            }
        }
    }

    /// A side of a copy between textures.
    ///
    /// # Safety
    /// The side's texture must be a live texture of sga.
    unsafe fn side_of_a_copy(&self, side: TextureSide) -> SideOfACopy {
        // SAFETY: the caller's texture; discovery read the places from this image.
        unsafe {
            SideOfACopy {
                side,
                of_the_device: ObjectOfTheDevice(read_resource(&self.resources, side.texture).object_of_the_host),
                facts: read_texture(&self.textures, side.texture),
                is_plain_memory: matches!(read_texture_memory(&self.memory, side.texture), TextureMemory::PlainForTheCpu(_)),
            }
        }
    }
}

extern "system" fn copy_body(list_block: usize, target_record: usize, source_record: usize, _: usize) -> usize {
    let routed = ROUTED_COPY.get().expect("the seam is routed here only after this was set");
    // Read before anything of the game is called. The game's `copy` jumps here, so this is
    // where its caller goes on.
    let returns_to = super::places_of_passes::where_the_call_returns_to();
    // SAFETY: the two records the game hands its copy, and the live resources they name;
    // discovery read the places from this image.
    let asked = unsafe { read_copy(&routed.places, &routed.resources, target_record, source_record) };
    // SAFETY: the game calls its copy function on the thread that records into the context
    // of this list block, with records whose resources are live.
    unsafe {
        let asked = routed.asked_of_the_whole_answer(asked.as_ref().ok());
        if let Asked::WithRows {
            target,
            rows_are: RowsAre::TheTarget,
            ..
        } = &asked
        {
            super::rows_read_back::asked_from(returns_to, &target.facts);
        }
        routed.answer.answer(list_block, &asked);
    }
    // The game's function gives nothing back that its callers read.
    0
}

/// Routes the seam of the game's copy function to the layer's answer. On an error nothing is
/// routed and the game's code keeps every call.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `COPY_BODY` in it.
pub unsafe fn route(game: &LocatedGame<'_>, seam: &Seam, lists: &'static dyn PlaceInAList) -> Result<(), NotRouted> {
    let field = |name: &'static str| game.field(name);
    let routed = RoutedCopy {
        resources: ResourcePlaces::from_fields(field).map_err(NotRouted::Places)?,
        buffers: BufferPlaces::from_fields(field).map_err(NotRouted::Places)?,
        textures: TexturePlaces::from_fields(field).map_err(NotRouted::Places)?,
        memory: TextureMemoryPlaces::from_fields(field).map_err(NotRouted::Places)?,
        places: CopyPlaces::from_fields(field).map_err(NotRouted::Places)?,
        // SAFETY: passed on from the caller.
        answer: unsafe { CopiesAnsweredWhole::new(game, lists) }.map_err(NotRouted::NotAnswered)?,
    };
    ROUTED_COPY.set(routed).map_err(|_| NotRouted::RoutedBefore)?;
    seam.route_to(copy_body as extern "system" fn(usize, usize, usize, usize) -> usize as *const () as usize);
    Ok(())
}

/// What the answer has done so far.
pub fn report() -> Option<StageReport> {
    ROUTED_COPY.get().map(|routed| routed.answer.report())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::copy::{BufferSide, MemorySource};
    use crate::resources::resource::Usage;

    const TARGET: ResourceObject = ResourceObject(0x10);
    const SOURCE: ResourceObject = ResourceObject(0x20);

    fn buffer(address: BufferAddress, element_count: u32, start_in_larger_buffer: Option<u32>) -> BufferOfACopy {
        BufferOfACopy {
            facts: BufferFacts {
                element_count,
                element_byte_count: 4,
                usage: Usage(0),
                address,
                start_in_larger_buffer,
            },
            placed_at: None,
        }
    }

    fn side(buffer: ResourceObject, first_byte: u64, length: SpanLength) -> BufferSide {
        BufferSide {
            buffer,
            first_byte,
            length,
        }
    }

    #[test]
    fn bytes_between_buffers_lie_at_the_address_word_plus_the_parts_start_plus_the_first_byte() {
        let buffer_of = |resource| match resource {
            TARGET => buffer(BufferAddress::OfItsMemory(0x4000), 16, Some(0x100)),
            _ => buffer(BufferAddress::OfItsMemory(0x9000), 8, None),
        };
        let asked = AskedCopy {
            target: CopyTarget::Buffer(side(TARGET, 8, SpanLength::WhatBothSidesHaveLeft)),
            source: CopySource::Buffer(side(SOURCE, 4, SpanLength::Bytes(12))),
        };
        let copy = asked_byte_copy(&asked, buffer_of).expect("both have an address");
        assert_eq!(copy.source, SourceOfBytes::Buffer(0x9004));
        assert_eq!(
            copy.target,
            BytesOfTheGame {
                address: 0x4108,
                byte_count: 12
            }
        );
        // Without a count: what both sides have left behind their first byte.
        let asked = AskedCopy {
            source: CopySource::Buffer(side(SOURCE, 4, SpanLength::WhatBothSidesHaveLeft)),
            ..asked
        };
        assert_eq!(asked_byte_copy(&asked, buffer_of).map(|copy| copy.target.byte_count), Some(28));
    }

    #[test]
    fn bytes_from_the_cpus_memory_keep_their_address_and_a_buffer_of_constants_lies_where_its_object_was_placed() {
        let memory = CopySource::Memory(MemorySource {
            address: 0x7000,
            byte_count: 24,
            row_byte_count: 0,
        });
        let asked = AskedCopy {
            target: CopyTarget::Buffer(side(TARGET, 0, SpanLength::WhatBothSidesHaveLeft)),
            source: memory,
        };
        let copy = asked_byte_copy(&asked, |_| buffer(BufferAddress::OfItsMemory(0x4000), 16, None)).expect("an address");
        assert_eq!(copy.source, SourceOfBytes::MemoryOfTheCpu(0x7000));
        assert_eq!(
            copy.target,
            BytesOfTheGame {
                address: 0x4000,
                byte_count: 24
            }
        );
        // The address word of a buffer of constants is the place of its record, never read as an address.
        let constants = buffer(BufferAddress::OfItsConstantsEntry(0x66_0000), 16, Some(0x40));
        assert_eq!(asked_byte_copy(&asked, |_| constants), None, "the device made no object for it");
        let placed = BufferOfACopy {
            placed_at: Some(0x5000),
            ..constants
        };
        assert_eq!(
            asked_byte_copy(&asked, |_| placed).map(|copy| copy.target),
            Some(BytesOfTheGame {
                address: 0x5040,
                byte_count: 24
            })
        );
        // As a source too.
        let from_constants = AskedCopy {
            target: CopyTarget::Buffer(side(TARGET, 0, SpanLength::WhatBothSidesHaveLeft)),
            source: CopySource::Buffer(side(SOURCE, 8, SpanLength::Bytes(16))),
        };
        let buffer_of = |resource| match resource {
            SOURCE => placed,
            _ => buffer(BufferAddress::OfItsMemory(0x4000), 16, None),
        };
        assert_eq!(
            asked_byte_copy(&from_constants, buffer_of).map(|copy| copy.source),
            Some(SourceOfBytes::Buffer(0x5048))
        );
    }
}
