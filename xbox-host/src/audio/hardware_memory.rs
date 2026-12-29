//! The memory the sound hardware reads: one block, which the hardware names by 32-bit
//! addresses of its own.
use range_alloc::RangeAllocator;
use std::ops::Range;

/// Memory is handed out in pieces of this size, the coarsest alignment the hardware asks for.
const PIECE: u32 = 0x800;

#[derive(Debug)]
pub struct HardwareMemory {
    base: usize,
    free: RangeAllocator<u32>,
    taken: Vec<Range<u32>>,
}

impl HardwareMemory {
    /// `base` is where the block of `byte_count` bytes lies.
    pub fn new(base: usize, byte_count: u32) -> Self {
        Self { base, free: RangeAllocator::new(0..byte_count / PIECE), taken: Vec::new() }
    }

    pub fn take(&mut self, byte_count: u32) -> Option<usize> {
        let pieces = self.free.allocate_range(byte_count.div_ceil(PIECE).max(1)).ok()?;
        let address = self.base + (pieces.start * PIECE) as usize;
        self.taken.push(pieces);
        Some(address)
    }

    /// Whether `address` was taken and is free now.
    pub fn give_back(&mut self, address: usize) -> bool {
        let Some(at) = self.taken.iter().position(|pieces| self.base + (pieces.start * PIECE) as usize == address) else {
            return false;
        };
        self.free.free_range(self.taken.swap_remove(at));
        true
    }

    /// The hardware's address of `address`; its addresses begin after 0, which names nothing.
    pub fn address_of_the_hardware(&self, address: usize) -> Option<u32> {
        let offset = u32::try_from(address.checked_sub(self.base)?).ok()?;
        (offset < self.free.initial_range().end * PIECE).then_some(offset + PIECE)
    }

    pub fn address_of_the_program(&self, address: u32) -> Option<usize> {
        let offset = address.checked_sub(PIECE)?;
        (offset < self.free.initial_range().end * PIECE).then_some(self.base + offset as usize)
    }

    /// `byte_count` bytes from the hardware's `address` on.
    pub fn bytes(&self, address: u32, byte_count: usize) -> Option<*mut u8> {
        let first = self.address_of_the_program(address)?;
        let last = address.checked_add(u32::try_from(byte_count.checked_sub(1)?).ok()?)?;
        self.address_of_the_program(last).map(|_| std::ptr::with_exposed_provenance_mut(first))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_go_both_ways_inside_the_block_alone() {
        let mut memory = HardwareMemory::new(0x10_0000, 0x4000);
        let first = memory.take(1).unwrap();
        let second = memory.take(0x3800).unwrap();
        assert_eq!(second - first, PIECE as usize);
        assert_eq!(memory.take(1), None);
        for address in [first, second + 0x37FF] {
            let named = memory.address_of_the_hardware(address).unwrap();
            assert_ne!(named, 0);
            assert_eq!(memory.address_of_the_program(named), Some(address));
        }
        assert_eq!(memory.address_of_the_hardware(0x10_4000), None);
        assert_eq!(memory.address_of_the_hardware(0xF_FFFF), None);
        assert_eq!(memory.address_of_the_program(0), None);
        assert!(memory.give_back(first) && !memory.give_back(first));
        assert_eq!(memory.take(0x800), Some(first));
    }
}
