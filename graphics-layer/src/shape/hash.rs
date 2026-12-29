//! FNV-1a over 64-bit words: small, the same on every target, and good enough to tell functions apart.

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShapeHash(pub u64);

impl std::fmt::Display for ShapeHash {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:016x}", self.0)
    }
}

impl std::str::FromStr for ShapeHash {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        u64::from_str_radix(text, 16).map(ShapeHash)
    }
}

pub(super) struct ShapeHasher {
    state: u64,
}

impl ShapeHasher {
    pub(super) fn new() -> Self {
        Self { state: FNV_OFFSET_BASIS }
    }

    pub(super) fn write_u64(&mut self, word: u64) {
        for byte in word.to_le_bytes() {
            self.state = (self.state ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
        }
    }

    pub(super) fn finish(self) -> ShapeHash {
        ShapeHash(self.state)
    }
}
