//! What the numbers of the game's memory calls mean, and what Windows is asked for instead.
//!
//! The values are those of the public `winnt.h`. The large pages and the GPU's rights are left
//! out of what Windows is asked: the GPU here has no page table of the game's, and the layer
//! is told of every commit.
use bitflags::bitflags;
use std::ops::Range;

pub const PAGE_64K: u64 = 64 << 10;
pub const PAGE_2M: u64 = 2 << 20;
const FOUR_GIB: u64 = 1 << 32;
/// Wine leaves the first 64 KiB alone, as Windows does.
const LOW: Range<u64> = PAGE_64K..FOUR_GIB;
/// The bits of an address where the game names no number of them.
const ADDRESS_BITS: u64 = 40;

/// The word of attributes of `XMemVirtualAlloc` [told by the behaviour of the host before]: bit
/// 2 asks for an address of 32 bits; without it bits 12 to 14 take so many off the 47 there
/// are, and none there stands for 40. What needs no low address keeps out of the low 4 GiB, so
/// that there is room for what does.
fn may_lie(attributes: u64) -> Range<u64> {
    const IS_LOW: u64 = 1 << 2;
    if attributes & IS_LOW != 0 {
        return LOW;
    }
    let bits = match attributes >> 12 & 7 {
        0 => ADDRESS_BITS,
        fewer => 47 - fewer,
    };
    FOUR_GIB..1 << bits
}

bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Kind: u32 {
        const COMMIT = 0x1000;
        const RESERVE = 0x2000;
        const REPLACE_PLACEHOLDER = 0x4000;
        const RESERVE_PLACEHOLDER = 0x4_0000;
        const PAGES_64K = 0x2040_0000;
        const LARGE_PAGES = 0x2000_0000;
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Protection: u32 {
        const NO_ACCESS = 0x1;
        const READ_WRITE = 0x4;
        const WRITE_COMBINED = 0x400;
        const GPU_NO_ACCESS = 0x800;
        const GPU_READS = 0x1000;
        const GPU_READS_AND_WRITES = 0x2000;
        const GPU_EXECUTES = 0x8000;
        const GPU_COHERENT = 0x2_0000;
        const GPU_NOT_CACHED = 0x4_0000;
    }
}

/// What Windows is asked for in the game's place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub byte_count: u64,
    pub kind: u32,
    pub protection: u32,
    /// Of the address, where the game names none.
    pub alignment: u64,
    /// Where it may lie, if the game names no address.
    pub lies: Range<u64>,
    /// The game asked for memory, and not only for addresses.
    pub is_committed: bool,
    /// The game shows its physical pages here. The addresses can be used from the start and are
    /// zeros where no page is shown, so Windows is asked for memory all the same.
    pub shows_pages: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotAsked {
    #[error("the kind {0:#x} has a bit the game was not seen to use")]
    KindNotKnown(u32),
    #[error("the protection {0:#x} has a bit the game was not seen to use")]
    ProtectionNotKnown(u32),
    #[error("no bytes")]
    Nothing,
}

pub fn asked_of_windows(byte_count: u64, kind: u32, attributes: u64, protection: u32) -> Result<Asked, NotAsked> {
    let of_the_game = Kind::from_bits(kind).ok_or(NotAsked::KindNotKnown(kind))?;
    let rights = Protection::from_bits(protection).ok_or(NotAsked::ProtectionNotKnown(protection))?;
    if byte_count == 0 {
        return Err(NotAsked::Nothing);
    }
    let page = if of_the_game.contains(Kind::PAGES_64K) || !of_the_game.contains(Kind::LARGE_PAGES) { PAGE_64K } else { PAGE_2M };
    let is_committed = of_the_game.contains(Kind::COMMIT);
    let shows_pages = of_the_game.contains(Kind::RESERVE | Kind::PAGES_64K) && !is_committed;
    let for_the_processor = if shows_pages { Protection::READ_WRITE } else { rights & (Protection::NO_ACCESS | Protection::READ_WRITE) };
    let also = if shows_pages { Kind::COMMIT } else { Kind::empty() };
    Ok(Asked {
        byte_count: byte_count.next_multiple_of(page),
        kind: (of_the_game - Kind::PAGES_64K | also).bits(),
        protection: for_the_processor.bits(),
        alignment: page,
        lies: may_lie(attributes),
        is_committed,
        shows_pages,
    })
}

/// The word of attributes of `XMemAlloc`, as far as an allocation depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes(pub u64);

impl Attributes {
    /// Bits 24 to 28: the alignment as a power of two, or none said.
    pub fn alignment(self) -> u64 {
        const WITHOUT_ONE: u64 = 16;
        match self.0 >> 24 & 0x1f {
            0 => WITHOUT_ONE,
            power => (1 << power).max(WITHOUT_ONE),
        }
    }

    /// Bits 14 and 15: pages of 4 KiB, 64 KiB, or larger ones. Memory in larger pages than
    /// the smallest is taken from the system and not from a heap; so is what must lie low,
    /// which a heap cannot promise.
    pub fn is_of_whole_pages(self) -> bool {
        self.0 >> 14 & 0x3 != 0 || self.is_low()
    }

    /// Bit 33: an address of 32 bits.
    fn is_low(self) -> bool {
        self.0 >> 33 & 1 != 0
    }

    pub fn lies(self) -> Range<u64> {
        if self.is_low() { LOW } else { FOUR_GIB..1 << ADDRESS_BITS }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_seen_in_the_game_asks_windows_for_plain_memory() {
        // Bytes, kind, protection; then bytes, kind, protection and alignment asked.
        let calls = [
            ((0x1_0001, 0x2040_2000, 0x4), (0x2_0000, 0x3000, 0x4, PAGE_64K)),
            ((0x1_0000, 0x2040_2000, 0x801), (0x1_0000, 0x3000, 0x4, PAGE_64K)),
            ((0x1_0000, 0x2040_6000, 0x8404), (0x1_0000, 0x7000, 0x4, PAGE_64K)),
            ((0x1_0000, 0x4_2000, 0x1), (0x1_0000, 0x4_2000, 0x1, PAGE_64K)),
            ((0x1_0000, 0x2040_1000, 0x4_2404), (0x1_0000, 0x1000, 0x4, PAGE_64K)),
            ((0x20_0001, 0x2000_3000, 0x2_2004), (0x40_0000, 0x3000, 0x4, PAGE_2M)),
        ];
        for ((bytes, kind, protection), (byte_count, asked_kind, asked_protection, alignment)) in calls {
            assert_eq!(
                asked_of_windows(bytes, kind, 0, protection),
                Ok(Asked {
                    byte_count,
                    kind: asked_kind,
                    protection: asked_protection,
                    alignment,
                    lies: 1 << 32..1 << 40,
                    is_committed: kind & 0x1000 != 0,
                    shows_pages: kind & 0x2040_3000 == 0x2040_2000
                })
            );
        }
    }

    #[test]
    fn only_what_asks_for_it_lies_low() {
        assert_eq!(may_lie(7), 0x1_0000..1 << 32);
        assert_eq!([0x283, 0x1000, 0x7000].map(may_lie), [40, 46, 40].map(|bits| 1 << 32..1 << bits));
        assert_eq!((Attributes(1 << 33).lies(), Attributes(0xF081_4000).lies()), (0x1_0000..1 << 32, 1 << 32..1 << 40));
    }

    #[test]
    fn a_bit_nobody_saw_is_refused() {
        assert_eq!(asked_of_windows(1, 0x1000_2000, 0, 0x4), Err(NotAsked::KindNotKnown(0x1000_2000)));
        assert_eq!(asked_of_windows(1, 0x2000, 0, 0x40), Err(NotAsked::ProtectionNotKnown(0x40)));
    }

    #[test]
    fn the_word_the_game_gives_for_sound_asks_for_64_kib() {
        let sound = Attributes(0xF081_4000);
        assert_eq!((sound.alignment(), sound.is_of_whole_pages()), (PAGE_64K, true));
        assert_eq!((Attributes(0).alignment(), Attributes(0).is_of_whole_pages()), (16, false));
    }
}
