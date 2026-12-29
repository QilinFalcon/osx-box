//! The walk between a slice of a tiled level and plain rows, whatever layout names the places:
//! block after block, so that the memory of one is read once and not again for every row, and
//! as many elements at a time as lie side by side in both.

/// One flat slice of a level: where its blocks lie and how a block weaves x and y.
#[derive(Clone, Copy, Debug)]
pub(super) struct SliceInBlocks<'a> {
    /// Of its first block, with what the slice's place in a deep block adds.
    pub byte_offset: usize,
    pub blocks_across: usize,
    pub block_byte_count_power: u32,
    /// For each x and each y inside a block, the bits it gives the address.
    pub address_bits_of_x: &'a [u32],
    pub address_bits_of_y: &'a [u32],
    /// Where in its block a level of the tail begins, at a whole run; else 0, 0.
    pub first_element: (u32, u32),
    /// In elements.
    pub width: usize,
    pub height: usize,
    pub element_byte_count: usize,
}

impl SliceInBlocks<'_> {
    /// The elements side by side in a row that lie side by side in memory too, as bytes.
    fn run_byte_count(&self) -> usize {
        let places = self.address_bits_of_x.iter().enumerate();
        places
            .take_while(|(x, bits)| **bits as usize == x * self.element_byte_count)
            .count()
            * self.element_byte_count
    }

    /// Every run of the slice: where it begins in the texture's memory, where in the slice's
    /// rows, and its bytes. The length is a constant where the run is whole, so that a copy is
    /// a register or two and no call.
    pub fn each_run(&self, each: impl FnMut(usize, usize, usize)) {
        match self.run_byte_count() {
            1 => self.runs_of::<1>(each),
            2 => self.runs_of::<2>(each),
            4 => self.runs_of::<4>(each),
            8 => self.runs_of::<8>(each),
            16 => self.runs_of::<16>(each),
            32 => self.runs_of::<32>(each),
            other => unreachable!("no mode has runs of {other} bytes"),
        }
    }

    #[inline(always)]
    fn runs_of<const RUN: usize>(&self, mut each: impl FnMut(usize, usize, usize)) {
        let (element, elements_in_a_run) = (self.element_byte_count, RUN / self.element_byte_count);
        let (block_width, block_height) = (self.address_bits_of_x.len(), self.address_bits_of_y.len());
        let (first_x, first_y) = (self.first_element.0 as usize, self.first_element.1 as usize);
        for (block_y, top) in (0..self.height).step_by(block_height).enumerate() {
            for (block_x, left) in (0..self.width).step_by(block_width).enumerate() {
                let block = self.byte_offset + ((block_y * self.blocks_across + block_x) << self.block_byte_count_power);
                let across = (self.width - left).min(block_width);
                let places_across = &self.address_bits_of_x[first_x..first_x + across];
                for y in 0..(self.height - top).min(block_height) {
                    let row_of_the_block = block + self.address_bits_of_y[first_y + y] as usize;
                    let row = ((top + y) * self.width + left) * element;
                    for (run, places) in places_across.chunks_exact(elements_in_a_run).enumerate() {
                        each(row_of_the_block + places[0] as usize, row + run * RUN, RUN);
                    }
                    for x in across - across % elements_in_a_run..across {
                        each(row_of_the_block + places_across[x] as usize, row + x * element, element);
                    }
                }
            }
        }
    }
}
