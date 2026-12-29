//! Reading the game's memory at the builder's calls.

/// The game's memory as the calling thread may read it now. A read of memory that is not there
/// gives `None` and never faults: every address here comes from the game's own records.
pub trait GameMemory {
    /// Fills `into` from `address` on; false if any byte of the range cannot be read.
    fn read(&self, address: u64, into: &mut [u8]) -> bool;

    fn u32_at(&self, address: u64) -> Option<u32> {
        let mut bytes = [0; 4];
        self.read(address, &mut bytes).then(|| u32::from_le_bytes(bytes))
    }

    fn u64_at(&self, address: u64) -> Option<u64> {
        let mut bytes = [0; 8];
        self.read(address, &mut bytes).then(|| u64::from_le_bytes(bytes))
    }

    fn bytes_at(&self, address: u64, byte_count: usize) -> Option<Vec<u8>> {
        let mut bytes = vec![0; byte_count];
        self.read(address, &mut bytes).then_some(bytes)
    }
}

/// A record of the game's as one read brought it: the builder's records are looked at field by
/// field, and every read is a call of the system.
pub struct Record<const BYTE_COUNT: usize>([u8; BYTE_COUNT]);

impl<const BYTE_COUNT: usize> Record<BYTE_COUNT> {
    pub fn read(memory: &(impl GameMemory + ?Sized), address: u64) -> Option<Self> {
        let mut bytes = [0; BYTE_COUNT];
        memory.read(address, &mut bytes).then_some(Self(bytes))
    }

    /// The records of an array that lies whole at `address`. None of them is no read.
    pub fn read_all(memory: &(impl GameMemory + ?Sized), address: u64, count: u32) -> Option<Vec<Self>> {
        if count == 0 {
            return Some(Vec::new());
        }
        let bytes = memory.bytes_at(address, count as usize * BYTE_COUNT)?;
        Some(bytes.as_chunks::<BYTE_COUNT>().0.iter().map(|record| Self(*record)).collect())
    }

    /// The four bytes at `offset`, which lie inside the record.
    pub fn u32_at(&self, offset: usize) -> u32 {
        u32::from_le_bytes(std::array::from_fn(|index| self.0[offset + index]))
    }

    /// The eight bytes at `offset`, which lie inside the record.
    pub fn u64_at(&self, offset: usize) -> u64 {
        u64::from_le_bytes(std::array::from_fn(|index| self.0[offset + index]))
    }
}

/// A range of the game's memory, by its own address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GameRange {
    pub address: u64,
    pub byte_count: u64,
}

impl GameRange {
    pub fn holds(&self, address: u64) -> bool {
        address >= self.address && address - self.address < self.byte_count
    }
}

/// Memory for tests: pieces at addresses.
#[cfg(test)]
#[derive(Default)]
pub struct PiecesOfMemory(pub Vec<(u64, Vec<u8>)>);

#[cfg(test)]
impl PiecesOfMemory {
    pub fn put(&mut self, address: u64, bytes: Vec<u8>) {
        self.0.push((address, bytes));
    }
}

#[cfg(test)]
impl GameMemory for PiecesOfMemory {
    fn read(&self, address: u64, into: &mut [u8]) -> bool {
        self.0.iter().any(|(start, bytes)| {
            let Some(from) = address.checked_sub(*start).and_then(|from| usize::try_from(from).ok()) else {
                return false;
            };
            let Some(piece) = from.checked_add(into.len()).and_then(|end| bytes.get(from..end)) else {
                return false;
            };
            into.copy_from_slice(piece);
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_read_whole_or_not_at_all() {
        let mut memory = PiecesOfMemory::default();
        memory.put(0x100, (0..24).collect());
        let records = Record::<12>::read_all(&memory, 0x100, 2).unwrap();
        assert_eq!((records[1].u32_at(0), records[1].u64_at(4)), (0x0F0E_0D0C, 0x1716_1514_1312_1110));
        assert!(Record::<12>::read_all(&memory, 0x100, 3).is_none());
        assert!(Record::<12>::read(&memory, 0x110).is_none());
        assert_eq!(Record::<12>::read_all(&memory, 0x900, 0).map(|none| none.len()), Some(0));
    }
}
