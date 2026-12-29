//! A buffer of sga, read from its object: how much it holds, where the GPU finds it, and
//! whether it is a part of a larger buffer.
use super::places::{Fields, PlacesError, read_at};
use super::resource::Usage;
use crate::pass::bound::{BoundBuffer, ResourceObject};

/// Where a buffer keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferPlaces {
    element_count: usize,
    element_size_word: usize,
    element_size_bits: u16,
    usage: usize,
    /// A buffer with this usage keeps, where others keep their address, the entry of a table
    /// of constant buffers.
    constants_usage: u16,
    address: usize,
    flags: usize,
    /// A buffer with any of these flags is a part of a larger one.
    part_of_a_larger_buffer_flags: u16,
    part_start: usize,
}

impl BufferPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            element_count: fields.place("buffer_element_count")?,
            element_size_word: fields.place("buffer_element_size_word")?,
            element_size_bits: fields.bits16("buffer_element_size_bits")?,
            usage: fields.place("resource_usage")?,
            constants_usage: fields.bits16("buffer_usage_of_constants")?,
            address: fields.place("buffer_address")?,
            flags: fields.place("counts_buffer_flags")?,
            part_of_a_larger_buffer_flags: fields.bits16("counts_buffer_part_flags")?,
            part_start: fields.place("counts_buffer_part_start")?,
        })
    }
}

/// What a buffer keeps in the word for its address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferAddress {
    /// Where the GPU finds the first byte of the buffer's memory. For a part of a larger
    /// buffer that is the larger buffer's first byte, not the part's: see
    /// `BufferFacts::start_in_larger_buffer`.
    OfItsMemory(u64),
    /// The buffer holds constants: the word is the place of the record of constants the buffer
    /// had the device make of itself, in the game's stock of such records. Read in the code
    /// that makes a buffer: with the usage of constants it takes a record from the stock,
    /// asks the device for a record of constants of its address and size there, and keeps
    /// the record's place in this word. The bytes are where the game placed the object the
    /// device made for the buffer, if it had one made.
    OfItsConstantsEntry(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferFacts {
    pub element_count: u32,
    pub element_byte_count: u32,
    pub usage: Usage,
    pub address: BufferAddress,
    /// For a part of a larger buffer: how far into the larger one it starts, in bytes. The
    /// object the host knows is then the larger buffer, and so is the address word.
    ///
    /// How it is known that the address word does not hold the start already (one build, read
    /// in the code, nothing compared in the running game):
    /// - The game's function for the address the CPU finds a resource's bytes at takes, for a
    ///   buffer without an object of the host, the address word and adds this start under the
    ///   part flags; with an object of the host it adds the start to what the host mapped.
    /// - The copy, the dispatch of counts in a record (compared live for the host's object)
    ///   and the builds of ray tracing structures give the host's object and add this start
    ///   to the place inside it.
    /// - Against it stands only that the flush of a draw gives the address word of the bound
    ///   index and vertex buffers as it is and reads no start. No code that makes a part was
    ///   found (no instruction in the image sets the part flags by a constant), so whether a
    ///   part is ever bound to a draw, and with which word, is open.
    pub start_in_larger_buffer: Option<u32>,
}

impl BufferFacts {
    /// Elements times their size, as the game counts a buffer where it binds one (it rounds
    /// some usages up when it takes the memory; that is not counted here).
    pub fn byte_count(&self) -> u64 {
        u64::from(self.element_count) * u64::from(self.element_byte_count)
    }

    /// The whole buffer as a draw or a copy uses memory, when the GPU finds it by address and
    /// its length fits what a binding can say.
    ///
    /// Nothing for a part of a larger buffer: by the game's own function for the CPU's address
    /// its bytes start at the address word plus the start, but the flush of a draw would bind
    /// the word alone, and a wrong choice reads or writes other memory. It stays refused until
    /// a bound part was compared with the host's address in the running game.
    pub fn whole(&self) -> Option<BoundBuffer> {
        if self.start_in_larger_buffer.is_some() {
            return None;
        }
        let BufferAddress::OfItsMemory(address) = self.address else {
            return None;
        };
        let byte_count = u32::try_from(self.byte_count()).ok()?;
        Some(BoundBuffer { address, byte_count })
    }
}

/// What `buffer` says of itself.
///
/// # Safety
/// `buffer` must be a live buffer of sga whose layout `places` describes.
pub unsafe fn read_buffer(places: &BufferPlaces, buffer: ResourceObject) -> BufferFacts {
    let object = buffer.0;
    // SAFETY: fields of the caller's live buffer.
    let (element_count, element_size_word, usage, address, flags, part_start) = unsafe {
        (
            read_at::<u32>(object, places.element_count),
            read_at::<u16>(object, places.element_size_word),
            read_at::<u16>(object, places.usage),
            read_at::<u64>(object, places.address),
            read_at::<u16>(object, places.flags),
            read_at::<u32>(object, places.part_start),
        )
    };
    let holds_constants = usage & places.constants_usage != 0;
    let is_a_part = flags & places.part_of_a_larger_buffer_flags != 0;
    BufferFacts {
        element_count,
        element_byte_count: u32::from(element_size_word & places.element_size_bits),
        usage: Usage(usage),
        address: if holds_constants {
            BufferAddress::OfItsConstantsEntry(address)
        } else {
            BufferAddress::OfItsMemory(address)
        },
        start_in_larger_buffer: is_a_part.then_some(part_start),
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::*;

    const PART_FLAG: u16 = 0x40;
    const CONSTANTS: u16 = 0x4;
    const BUFFER_BYTE_COUNT: usize = 40;
    const BUFFER_FIELDS: &[(&str, i64)] = &[
        ("buffer_element_count", 20),
        ("buffer_element_size_word", 24),
        ("buffer_element_size_bits", 0xfff),
        ("resource_usage", 4),
        ("buffer_usage_of_constants", CONSTANTS as i64),
        ("buffer_address", 32),
        ("counts_buffer_flags", 2),
        ("counts_buffer_part_flags", PART_FLAG as i64),
        ("counts_buffer_part_start", 26),
    ];

    /// A buffer as `BUFFER_FIELDS` lays one out.
    fn buffer(element_count: u32, element_size_word: u16, address: u64) -> Object {
        Object::new(BUFFER_BYTE_COUNT)
            .put(20, element_count)
            .put(24, element_size_word)
            .put(32, address)
    }

    fn read(buffer: &Object) -> BufferFacts {
        let places = BufferPlaces::from_fields(value_of(BUFFER_FIELDS)).unwrap();
        // SAFETY: the object lives here and is as long as the places need.
        unsafe { read_buffer(&places, ResourceObject(buffer.address())) }
    }

    #[test]
    fn a_plain_buffer_gives_its_size_and_where_the_gpu_finds_it() {
        // The bits above the element size belong to something else.
        let facts = read(&buffer(100, 0x3000 | 12, 0x5_0000_1000));
        assert_eq!((facts.element_count, facts.element_byte_count, facts.byte_count()), (100, 12, 1200));
        assert_eq!(facts.address, BufferAddress::OfItsMemory(0x5_0000_1000));
        assert_eq!(facts.start_in_larger_buffer, None);
        let whole = BoundBuffer {
            address: 0x5_0000_1000,
            byte_count: 1200,
        };
        assert_eq!(facts.whole(), Some(whole));
    }

    #[test]
    fn a_part_of_a_larger_buffer_says_where_it_starts() {
        let part = buffer(4, 16, 0x1000).put(2, PART_FLAG | 1).put(26, 4096u32);
        assert_eq!(read(&part).start_in_larger_buffer, Some(4096));
        assert_eq!(read(&part).address, BufferAddress::OfItsMemory(0x1000));
        assert_eq!(read(&part).whole(), None, "not bound by address until compared live");
        // The same word without the flag is not a start.
        let whole = buffer(4, 16, 0x1000).put(26, 4096u32);
        assert_eq!(read(&whole).start_in_larger_buffer, None);
        assert!(read(&whole).whole().is_some());
    }

    #[test]
    fn a_buffer_of_constants_has_no_address_of_its_own_to_bind() {
        let constants = buffer(1, 256, 0x7700).put(4, CONSTANTS | 0x80);
        let facts = read(&constants);
        assert_eq!(facts.address, BufferAddress::OfItsConstantsEntry(0x7700));
        assert_eq!(facts.whole(), None);
    }

    #[test]
    fn a_buffer_too_long_for_a_binding_is_not_given_as_one() {
        assert_eq!(read(&buffer(u32::MAX, 0xfff, 0x1000)).whole(), None);
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let places = BufferPlaces::from_fields(value_of_without(BUFFER_FIELDS, "buffer_address"));
        assert_eq!(places, Err(PlacesError::FieldNotKnown { field: "buffer_address" }));
    }
}
