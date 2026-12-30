//! Which bytes of the game's memory hold textures whose levels were put otherwise than the
//! console has them, ahead of time (`asset-converter`): the host says of all it brings from a
//! file how it lies.
//!
//! The game maps the same pages at several addresses, and a file is read to the pages. So a byte
//! of a section is known here by where the section itself is in this process, and only a byte in
//! no section by the game's address.
use crate::memory::pieces::InABuffer;
use crate::pass::host::BytesOfTheGame;
use graphics_layer_metal::list::BufferHandle;
use rangemap::RangeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PutAheadOfTime {
    /// Each level's elements row after row, inside the bytes its blocks had
    /// (`TiledLayout::byte_offset_in_rows`).
    InRows,
    /// As Metal keeps them (`crate::resources::tiles_of_metal`).
    InTiles,
}

#[derive(Debug, Default)]
pub struct HowBytesLie {
    /// Where each section's bytes are in this process.
    sections: HashMap<BufferHandle, Range<u64>>,
    put_so: RangeMap<u64, PutAheadOfTime>,
}

impl HowBytesLie {
    pub fn a_section_is_made(&mut self, section: BufferHandle, bytes: BytesOfTheGame) {
        self.sections.insert(section, bytes.address..bytes.address + bytes.byte_count);
    }

    pub fn a_section_is_freed(&mut self, section: BufferHandle) {
        if let Some(bytes) = self.sections.remove(&section).filter(|bytes| !bytes.is_empty()) {
            self.put_so.remove(bytes);
        }
    }

    /// Where a byte of a section is known by; nothing for one of any other buffer.
    pub fn place_in_a_section(&self, lies: InABuffer) -> Option<u64> {
        Some(self.sections.get(&lies.buffer)?.start + lies.offset)
    }

    /// Where the bytes the game has at `address` are known by: `lies` is their place in a buffer.
    pub fn place(&self, address: u64, lies: Option<InABuffer>) -> u64 {
        lies.and_then(|lies| self.place_in_a_section(lies)).unwrap_or(address)
    }

    /// Other bytes lie at `place` from now on; nothing: as the console has them.
    pub fn came(&mut self, place: u64, byte_count: u64, put: Option<PutAheadOfTime>) {
        match (byte_count, put) {
            (0, _) => {}
            (_, Some(put)) => self.put_so.insert(place..place + byte_count, put),
            (_, None) => self.put_so.remove(place..place + byte_count),
        }
    }

    pub fn at(&self, place: u64) -> Option<PutAheadOfTime> {
        self.put_so.get(&place).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::PutAheadOfTime::{InRows, InTiles};
    use super::*;

    #[test]
    fn bytes_lie_so_at_every_address_of_their_pages_until_others_come() {
        let section = BufferHandle(7);
        let mut book = HowBytesLie::default();
        book.a_section_is_made(section, BytesOfTheGame { address: 0x10_0000, byte_count: 0x2_0000 });
        book.came(0x10_1000, 0x1000, Some(InRows));
        let seen_at = |book: &HowBytesLie, offset| book.at(book.place(0xdead_0000, Some(InABuffer { buffer: section, offset })));
        assert_eq!([0, 0x1000, 0x1fff, 0x2000].map(|offset| seen_at(&book, offset)), [None, Some(InRows), Some(InRows), None]);
        book.came(0x10_1000, 0x800, None);
        assert_eq!([0x1000, 0x1800].map(|offset| seen_at(&book, offset)), [None, Some(InRows)]);
        book.came(0x10_1800, 0x400, Some(InTiles));
        assert_eq!([0x1800, 0x1c00].map(|offset| seen_at(&book, offset)), [Some(InTiles), Some(InRows)]);
        book.came(0x5000, 0x1000, Some(InRows));
        assert_eq!(book.at(book.place(0x5000, None)), Some(InRows), "in no section");
        book.a_section_is_freed(section);
        assert_eq!([0x10_1800, 0x5000].map(|place| book.at(place)), [None, Some(InRows)]);
    }
}
