//! What the programs of a pipeline load and write of memory, as whoever translated them says.

/// Which sorts of instruction the programs of some stages have for one class of the game's
/// memory (textures, or buffers and memory at an address). Whether one of them runs, and on
/// which texture or buffer, is not in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UseOfMemory {
    pub loads: bool,
    /// Writes that are no atomic instructions.
    pub stores: bool,
    /// Atomic instructions that leave the same in memory when done again with the same
    /// operand: and, or, a minimum, a maximum.
    pub atomics_that_repeat: bool,
    /// Every other atomic instruction.
    pub atomics_that_count: bool,
}

impl UseOfMemory {
    pub const NONE: Self = Self {
        loads: false,
        stores: false,
        atomics_that_repeat: false,
        atomics_that_count: false,
    };

    pub fn writes(self) -> bool {
        self.stores || self.atomics_that_repeat || self.atomics_that_count
    }

    fn with(self, other: Self) -> Self {
        Self {
            loads: self.loads || other.loads,
            stores: self.stores || other.stores,
            atomics_that_repeat: self.atomics_that_repeat || other.atomics_that_repeat,
            atomics_that_count: self.atomics_that_count || other.atomics_that_count,
        }
    }
}

/// What the programs of some stages of a pipeline load and write of the game's memory beside
/// the targets, as the shader pipeline reads it from the game's programs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUseOfStages {
    pub textures: UseOfMemory,
    pub buffers: UseOfMemory,
    /// The host does not know: a program may write anything.
    pub not_known: bool,
}

impl MemoryUseOfStages {
    pub const NOT_KNOWN: Self = Self {
        textures: UseOfMemory::NONE,
        buffers: UseOfMemory::NONE,
        not_known: true,
    };

    /// A buffer or a texture is written, or the host does not know that none is.
    pub fn writes(self) -> bool {
        self.textures.writes() || self.buffers.writes() || self.not_known
    }

    pub fn with(self, other: Self) -> Self {
        Self {
            textures: self.textures.with(other.textures),
            buffers: self.buffers.with(other.buffers),
            not_known: self.not_known || other.not_known,
        }
    }
}
