//! One read as the game's record says it.
use super::unpacking::Packing;
use crate::memory::physical_pages::NoPages;
use bitflags::bitflags;

bitflags! {
    /// The record's first word. Other bits are not in the game.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Options: u64 {
        const DEFLATED = 1;
        /// Three bits: the number of the block format, for BCPack.
        const BLOCK_FORMAT = 0b1110;
        /// Bytes put in another order once unpacked, in ways no file of the game uses.
        const SHUFFLED = 0b1110_0000;
        const TO_PHYSICAL_PAGES = 1 << 21;
        const FROM_MEMORY = 1 << 22;
    }
}

/// The record of the console's `EnqueueRequest`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Record {
    pub options: u64,
    /// An address, or that of the words of physical pages.
    pub target: u64,
    /// Where in the first physical page it begins.
    pub offset_in_page: u16,
    pub _not_seen: [u16; 3],
    pub byte_count: u32,
    /// The file's object, or an address.
    pub source: u64,
    pub source_offset: u64,
    pub packed_byte_count: u32,
    pub unused: u32,
}

impl std::fmt::Display for Record {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { options, target, offset_in_page, byte_count, source, source_offset, packed_byte_count, .. } = self;
        write!(
            formatter,
            "{packed_byte_count:#x} bytes at {source_offset:#x} of {source:#x}, options {options:#x}, \
             to {byte_count:#x} bytes at {target:#x} +{offset_in_page:#x}"
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotRead {
    #[error("options of the request that are not known: {0:#x}")]
    UnknownOptions(u64),
    #[error("a shuffle of the bytes, which no file of the game uses")]
    Shuffled,
    #[error("packed in two ways at once")]
    PackedTwice,
    #[error("not packed, but of two sizes")]
    TwoSizes,
    #[error("no file and no memory to read from")]
    NoFile,
    #[error(transparent)]
    NoPages(#[from] NoPages),
}

impl Record {
    pub fn options(&self) -> Result<Options, NotRead> {
        let options = Options::from_bits(self.options).ok_or(NotRead::UnknownOptions(self.options))?;
        if options.intersects(Options::SHUFFLED) { Err(NotRead::Shuffled) } else { Ok(options) }
    }

    pub fn packing(&self) -> Result<Packing, NotRead> {
        let options = self.options()?;
        let block_format = ((options & Options::BLOCK_FORMAT).bits() >> 1) as u8;
        match (options.contains(Options::DEFLATED), block_format) {
            (false, 0) if self.packed_byte_count != self.byte_count => Err(NotRead::TwoSizes),
            (false, 0) => Ok(Packing::Not),
            (true, 0) => Ok(Packing::Deflated),
            (false, number) => Ok(Packing::Blocks(number)),
            (true, _) => Err(NotRead::PackedTwice),
        }
    }
}

const _: () = {
    assert!(std::mem::offset_of!(Record, byte_count) == 0x18);
    assert!(std::mem::offset_of!(Record, source) == 0x20);
    assert!(std::mem::offset_of!(Record, packed_byte_count) == 0x30);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_word_says_how_a_piece_is_packed() {
        let packing = |options, byte_count| {
            let record = Record {
                options,
                target: 0,
                offset_in_page: 0,
                _not_seen: [0; 3],
                byte_count,
                source: 0,
                source_offset: 0,
                packed_byte_count: 8,
                unused: 0,
            };
            record.packing()
        };
        for (options, byte_count, expected) in [
            (0, 8, Ok(Packing::Not)),
            (0, 16, Err(NotRead::TwoSizes)),
            (1, 16, Ok(Packing::Deflated)),
            (0x20_0000 | 7 << 1, 16, Ok(Packing::Blocks(7))),
            (0x40_0001, 16, Ok(Packing::Deflated)),
            (1 | 3 << 1, 16, Err(NotRead::PackedTwice)),
            (0x61, 16, Err(NotRead::Shuffled)),
            (1 << 40, 8, Err(NotRead::UnknownOptions(1 << 40))),
        ] {
            assert_eq!(packing(options, byte_count), expected, "{options:#x}");
        }
    }
}
