//! What the game says of a resource it wants made: the 56 bytes it hands the device, in
//! words, with a name for each thing the layer reads of them.

/// The words of a description: 56 bytes. The longer form some methods take has the same 56
/// first and a region behind them that nothing here reads.
pub const WORD_COUNT: usize = 14;
pub const BYTE_COUNT_OF_THE_LONGER_FORM: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    Buffer,
    /// One row of texels.
    Line,
    Flat,
    Volume,
}

/// The flags of a description the layer reads.
pub const FLAG_COLOUR_TARGET: u32 = 1;
pub const FLAG_DEPTH_TARGET: u32 = 2;
pub const FLAG_WRITTEN_BY_PROGRAMS: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceDescription {
    pub words: [u32; WORD_COUNT],
}

impl ResourceDescription {
    /// # Safety
    /// `description` is 56 readable bytes.
    pub unsafe fn read(description: *const u32) -> Self {
        // SAFETY: as the caller says; the game aligns it or not.
        Self {
            words: unsafe { description.cast::<[u32; WORD_COUNT]>().read_unaligned() },
        }
    }

    /// Nothing for a number that names no dimension.
    pub fn dimension(&self) -> Option<Dimension> {
        [Dimension::Buffer, Dimension::Line, Dimension::Flat, Dimension::Volume]
            .get(self.words[0].wrapping_sub(1) as usize)
            .copied()
    }

    pub fn alignment(&self) -> u64 {
        u64::from(self.words[2]) | u64::from(self.words[3]) << 32
    }

    /// The bytes of a buffer; the texels along a row of a texture.
    pub fn width(&self) -> u64 {
        u64::from(self.words[4]) | u64::from(self.words[5]) << 32
    }

    pub fn height(&self) -> u32 {
        self.words[6]
    }

    /// The slices of a volume, the layers of any other texture.
    pub fn depth_or_layer_count(&self) -> u32 {
        self.words[7] & 0xFFFF
    }

    /// As said: 0 stands for every level the extent has (`level_count`).
    fn level_count_said(&self) -> u32 {
        self.words[7] >> 16
    }

    pub fn level_count(&self) -> u32 {
        let depth = if self.dimension() == Some(Dimension::Volume) {
            u64::from(self.depth_or_layer_count())
        } else {
            1
        };
        match self.level_count_said() {
            0 => u64::BITS - self.width().max(u64::from(self.height())).max(depth).max(1).leading_zeros(),
            said => said,
        }
    }

    /// The console's number of the format.
    pub fn format(&self) -> u32 {
        self.words[8]
    }

    pub fn sample_count(&self) -> u32 {
        self.words[9].max(1)
    }

    /// How the texels lie in memory, as the game numbers it (`resource_memory`).
    pub fn layout(&self) -> u32 {
        self.words[11]
    }

    pub fn flags(&self) -> u32 {
        self.words[12]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A description as the game writes it.
    pub(crate) fn described(
        dimension: u32,
        width: u64,
        height: u32,
        depth_or_layers: u16,
        levels: u16,
        format: u32,
        layout: u32,
        flags: u32,
    ) -> ResourceDescription {
        let mut words = [0; WORD_COUNT];
        words[0] = dimension;
        (words[4], words[5]) = (width as u32, (width >> 32) as u32);
        words[6] = height;
        words[7] = u32::from(depth_or_layers) | u32::from(levels) << 16;
        (words[8], words[9], words[11], words[12]) = (format, 1, layout, flags);
        ResourceDescription { words }
    }

    #[test]
    fn no_level_count_said_is_every_level_of_the_extent() {
        assert_eq!(described(3, 1024, 512, 1, 0, 28, 0, 0).level_count(), 11);
        assert_eq!(described(3, 1024, 512, 6, 3, 28, 0, 0).level_count(), 3);
        // The depth of a volume counts, the layers of another texture do not.
        assert_eq!(described(4, 4, 4, 64, 0, 28, 0, 0).level_count(), 7);
        assert_eq!(described(3, 4, 4, 64, 0, 28, 0, 0).level_count(), 3);
    }

    #[test]
    fn a_number_that_names_no_dimension_has_none() {
        assert_eq!(described(1, 64, 1, 1, 1, 0, 0, 0).dimension(), Some(Dimension::Buffer));
        assert_eq!(described(4, 4, 4, 4, 1, 28, 0, 0).dimension(), Some(Dimension::Volume));
        assert_eq!(described(0, 4, 4, 4, 1, 28, 0, 0).dimension(), None);
        assert_eq!(described(5, 4, 4, 4, 1, 28, 0, 0).dimension(), None);
    }
}
