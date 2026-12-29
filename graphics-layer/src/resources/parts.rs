//! Which parts of a texture three words of sga name, and how sga numbers a single part.
//!
//! WRITTEN DOWN, NOT DERIVED. How the three words are packed is the meaning of sga's value, not
//! a place in the image; it was read in the one build that was mapped, in the code that writes a
//! whole range out (the state request) and the code that walks one (the clear). The bit
//! positions are spelled by no single operand, so discovery cannot give them.
use crate::pass::bound::PartRange;

const MIP_BITS: u16 = 0xf;
const PLANE_BIT_SHIFT: u32 = 4;
const LAYER_SHIFT: u32 = 5;
/// The third word of explicit parts holds the layers of the whole texture in its low bits and
/// its mips above them. No texture has this many mips: the word then says "every part".
const EVERY_PART_FROM: u16 = 0xf000;
const WHOLE_LAYER_BITS: u16 = 0xfff;
const WHOLE_MIP_SHIFT: u32 = 12;

/// A box of parts: some mips of some layers, in one plane or in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PartBlock {
    pub first_mip: u32,
    pub mip_count: u32,
    pub first_layer: u32,
    pub layer_count: u32,
    /// 0, or 1 for the stencil plane.
    pub first_plane: u32,
    pub plane_count: u32,
    /// The mips and layers of the whole texture, as whoever named the parts wrote them beside.
    pub texture_mip_count: u32,
    pub texture_layer_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NamedParts {
    /// Every mip, layer and plane the resource has. sga names a whole resource so without
    /// looking at it.
    Everything,
    Block(PartBlock),
}

/// The parts `range` names.
pub fn named_parts(range: PartRange) -> NamedParts {
    let [first, count, whole] = range.0;
    if whole >= EVERY_PART_FROM {
        return NamedParts::Everything;
    }
    NamedParts::Block(PartBlock {
        first_mip: u32::from(first & MIP_BITS),
        mip_count: u32::from(count & MIP_BITS),
        first_layer: u32::from(first >> LAYER_SHIFT),
        layer_count: u32::from(count >> LAYER_SHIFT),
        first_plane: u32::from(first >> PLANE_BIT_SHIFT & 1),
        plane_count: 1 + u32::from(count >> PLANE_BIT_SHIFT & 1),
        texture_mip_count: u32::from(whole >> WHOLE_MIP_SHIFT),
        texture_layer_count: u32::from(whole & WHOLE_LAYER_BITS),
    })
}

/// One mip of one layer in one plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    pub mip: u32,
    pub layer: u32,
    pub plane: u32,
}

impl Part {
    /// The part sga means by one number where it names a single part (a side of a copy): mips
    /// are counted first, then layers, then planes. Nothing when the texture has no such part
    /// in its first two planes.
    pub fn from_number(number: u32, texture_mip_count: u32, texture_layer_count: u32) -> Option<Part> {
        let parts_per_plane = texture_mip_count.checked_mul(texture_layer_count).filter(|count| *count != 0)?;
        let plane = number / parts_per_plane;
        let in_plane = number % parts_per_plane;
        (plane < 2).then_some(Part {
            mip: in_plane % texture_mip_count,
            layer: in_plane / texture_mip_count,
            plane,
        })
    }

    /// Where the part stands among the parts sga keeps a state for: one per mip and layer, the
    /// planes together.
    pub fn number_in_its_plane(self, texture_mip_count: u32) -> u32 {
        self.layer * texture_mip_count + self.mip
    }
}

impl PartBlock {
    /// Every mip of every layer of the block, in sga's order (layer by layer), in the block's
    /// first plane.
    pub fn parts_of_first_plane(self) -> impl Iterator<Item = Part> {
        let layers = self.first_layer..self.first_layer + self.layer_count;
        layers.flat_map(move |layer| {
            (self.first_mip..self.first_mip + self.mip_count).map(move |mip| Part {
                mip,
                layer,
                plane: self.first_plane,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_with_the_mark_in_its_third_word_names_everything() {
        assert_eq!(named_parts(PartRange([0xffff, 0xffff, 0xffff])), NamedParts::Everything);
        assert_eq!(named_parts(PartRange([0, 0, 0xf000])), NamedParts::Everything);
    }

    #[test]
    fn explicit_words_give_mips_layers_and_planes() {
        // Mip 2 of layer 3, both planes, in a texture of 5 mips and 6 layers.
        let range = PartRange([3 << 5 | 2, 1 << 5 | 0x10 | 1, 5 << 12 | 6]);
        let expected = PartBlock {
            first_mip: 2,
            mip_count: 1,
            first_layer: 3,
            layer_count: 1,
            first_plane: 0,
            plane_count: 2,
            texture_mip_count: 5,
            texture_layer_count: 6,
        };
        assert_eq!(named_parts(range), NamedParts::Block(expected));
        // The stencil plane alone.
        let NamedParts::Block(stencil) = named_parts(PartRange([0x10, 1 << 5 | 1, 1 << 12 | 1])) else {
            panic!("explicit parts");
        };
        assert_eq!((stencil.first_plane, stencil.plane_count), (1, 1));
    }

    #[test]
    fn the_words_sga_writes_for_a_buffer_name_its_one_part() {
        let NamedParts::Block(block) = named_parts(PartRange([0, 0x21, 0x1001])) else {
            panic!("explicit parts");
        };
        let parts: Vec<Part> = block.parts_of_first_plane().collect();
        assert_eq!(
            parts,
            [Part {
                mip: 0,
                layer: 0,
                plane: 0
            }]
        );
    }

    #[test]
    fn a_block_is_walked_layer_by_layer() {
        let NamedParts::Block(block) = named_parts(PartRange([1 << 5 | 1, 2 << 5 | 2, 4 << 12 | 8])) else {
            panic!("explicit parts");
        };
        let numbers: Vec<u32> = block.parts_of_first_plane().map(|part| part.number_in_its_plane(4)).collect();
        assert_eq!(numbers, [5, 6, 9, 10]);
    }

    #[test]
    fn a_part_number_counts_mips_then_layers_then_planes() {
        // A third plane does not exist.
        assert_eq!(Part::from_number(2 * 15, 5, 3), None);
        assert_eq!(
            Part::from_number(7, 5, 3),
            Some(Part {
                mip: 2,
                layer: 1,
                plane: 0
            })
        );
        assert_eq!(
            Part::from_number(15 + 7, 5, 3),
            Some(Part {
                mip: 2,
                layer: 1,
                plane: 1
            })
        );
        assert_eq!(Part::from_number(0, 0, 3), None);
    }
}
