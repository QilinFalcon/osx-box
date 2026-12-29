//! Triangles for a bottom level: three positions of three floats each, 36 bytes a triangle,
//! made on the GPU from a geometry as a console title describes it.
//!
//! A bottom level of the layer is built from such triangles alone, and a tracing program reads
//! the corners of the triangle it hit from the same bytes. One kernel
//! (`native/metal4_ray_triangles.m`) makes them, in the order of the queue, since the bytes it
//! reads may be written by the GPU itself just before. This file is its parameters and what it
//! does, as plain code a test holds the kernel against.
//!
//! **Indices.** None (three vertices in a row), 16 bits, 32 bits, or the console's packed
//! form. Packed, in dwords: word 0 holds the count of blocks in its low 17 bits, word 1 the
//! count of triangles, word 2 is not read; then four words a block, one word a triangle, then
//! 16-bit indices. A block's first index is bit 14 of its word 0 as bit 16 with the low 16
//! bits of its word 1. A triangle names its block in bits 31:21 and three 7-bit offsets at
//! bits 0, 7 and 14; a corner's index is the 16-bit index at the block's first index plus the
//! offset. The first and last corner change places where the geometry says so.
//!
//! **Positions.** Three floats, or the console's quantised form: in the 32 bytes before the
//! first vertex an offset (three floats), a mode, a scale (three floats) and a word that is
//! not read; a vertex is two dwords holding three integers, a in word 0 bits 31:8, b in word 1
//! bits 15:0 above word 0 bits 7:0, c in word 1 bits 31:16. Each is multiplied by its scale
//! and then added to its offset, as two rounded steps. The mode orders them as x, y, z: 0
//! gives c, b, a; 1 gives b, c, a; any other a, b, c.
//!
//! **Bounds.** Every read is held against the count of dwords the source was given with: a
//! triangle that names a dword past it, a triangle the packed buffer does not hold, or a
//! vertex past the count of vertices, becomes three corners at the origin, which no ray meets.

pub const TRIANGLE_BYTE_COUNT: u64 = 36;
pub const PARAMETERS_BYTE_COUNT: usize = 80;
/// Threads of one threadgroup of the kernel; a thread makes one triangle.
pub const THREADS_PER_THREADGROUP: u32 = 64;
pub const QUANTISED_HEADER_BYTE_COUNT: u64 = 32;

/// The places of the kernel's four buffers.
pub const BUFFER_INDEX_OF_INDICES: u32 = 0;
pub const BUFFER_INDEX_OF_POSITIONS: u32 = 1;
pub const BUFFER_INDEX_OF_TRIANGLES: u32 = 2;
pub const BUFFER_INDEX_OF_PARAMETERS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexForm {
    None = 0,
    Bits16 = 1,
    Bits32 = 2,
    Packed = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionForm {
    Float3 = 0,
    /// The buffer of positions starts with the 32 bytes of the header.
    Quantised = 1,
}

impl PositionForm {
    pub const fn header_byte_count(self) -> u64 {
        match self {
            Self::Float3 => 0,
            Self::Quantised => QUANTISED_HEADER_BYTE_COUNT,
        }
    }

    pub const fn vertex_byte_count(self) -> u64 {
        match self {
            Self::Float3 => 12,
            Self::Quantised => 8,
        }
    }
}

/// Twelve floats in rows, as bits: what places a geometry in its bottom level.
pub type Transform = [u32; 12];

pub const NO_TRANSFORM: Transform = {
    let one = 1.0f32.to_bits();
    [one, 0, 0, 0, 0, one, 0, 0, 0, 0, one, 0]
};

/// What the kernel is told of one geometry: twenty dwords in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriangleSource {
    pub triangle_count: u32,
    pub index_form: IndexForm,
    pub swaps_first_and_last_corner: bool,
    pub vertex_count: u32,
    /// The dwords of the buffer of indices that may be read.
    pub index_dword_count: u32,
    pub position_form: PositionForm,
    /// From one vertex to the next, in dwords.
    pub stride_dword_count: u32,
    /// The dwords of the buffer of positions that may be read, its header counted.
    pub position_dword_count: u32,
    pub transform: Transform,
}

impl TriangleSource {
    pub fn to_bytes(&self) -> [u8; PARAMETERS_BYTE_COUNT] {
        let head = [
            self.triangle_count,
            self.index_form as u32,
            u32::from(self.swaps_first_and_last_corner),
            self.vertex_count,
            self.index_dword_count,
            self.position_form as u32,
            self.stride_dword_count,
            self.position_dword_count,
        ];
        let mut bytes = [0; PARAMETERS_BYTE_COUNT];
        for (target, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(head.into_iter().chain(self.transform)) {
            *target = word.to_le_bytes();
        }
        bytes
    }

    /// The threadgroups of the dispatch that makes every triangle.
    pub fn threadgroup_count(&self) -> u32 {
        self.triangle_count.div_ceil(THREADS_PER_THREADGROUP)
    }
}

/// The first index of the packed block whose two first words are these.
pub fn first_index_of_packed_block(word_0: u32, word_1: u32) -> u32 {
    ((word_0 >> 14) & 1) << 16 | (word_1 & 0xFFFF)
}

fn dword(bytes: &[u8], index: u64, readable_dword_count: u32) -> Option<u32> {
    if index >= u64::from(readable_dword_count) {
        return None;
    }
    let at = usize::try_from(index * 4).ok()?;
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn corners(source: &TriangleSource, indices: &[u8], triangle: u32) -> Option<[u32; 3]> {
    let word = |index: u64| dword(indices, index, source.index_dword_count);
    let half = |first_word: u64, at: u64| Some((word(first_word + at / 2)? >> ((at & 1) * 16)) & 0xFFFF);
    let first = u64::from(triangle) * 3;
    let mut corners = match source.index_form {
        IndexForm::None => [first as u32, first as u32 + 1, first as u32 + 2],
        IndexForm::Bits16 => [half(0, first)?, half(0, first + 1)?, half(0, first + 2)?],
        IndexForm::Bits32 => [word(first)?, word(first + 1)?, word(first + 2)?],
        IndexForm::Packed => {
            let block_count = u64::from(word(0)? & 0x1_FFFF);
            let held_triangle_count = u64::from(word(1)?);
            if u64::from(triangle) >= held_triangle_count {
                return None;
            }
            let first_triangle_word = 3 + 4 * block_count;
            let packed = word(first_triangle_word + u64::from(triangle))?;
            let block_word = 3 + 4 * u64::from(packed >> 21);
            let first_index = u64::from(first_index_of_packed_block(word(block_word)?, word(block_word + 1)?));
            let first_index_word = first_triangle_word + held_triangle_count;
            let offset = |shift: u32| u64::from((packed >> shift) & 0x7F);
            [
                half(first_index_word, first_index + offset(0))?,
                half(first_index_word, first_index + offset(7))?,
                half(first_index_word, first_index + offset(14))?,
            ]
        }
    };
    if source.swaps_first_and_last_corner {
        corners.swap(0, 2);
    }
    corners.iter().all(|corner| *corner < source.vertex_count).then_some(corners)
}

fn position(source: &TriangleSource, positions: &[u8], vertex: u32) -> Option<[f32; 3]> {
    let word = |index: u64| dword(positions, index, source.position_dword_count);
    let float = |index: u64| word(index).map(f32::from_bits);
    let first = source.position_form.header_byte_count() / 4 + u64::from(vertex) * u64::from(source.stride_dword_count);
    match source.position_form {
        PositionForm::Float3 => Some([float(first)?, float(first + 1)?, float(first + 2)?]),
        PositionForm::Quantised => {
            let (word_0, word_1) = (word(first)?, word(first + 1)?);
            let integers = [word_0 >> 8, (word_1 & 0xFFFF) << 8 | (word_0 & 0xFF), word_1 >> 16];
            let mut placed = [0.0; 3];
            for axis in 0..3 {
                let scaled = integers[axis] as f32 * float(4 + axis as u64)?;
                placed[axis] = scaled + float(axis as u64)?;
            }
            Some(match word(3)? {
                0 => [placed[2], placed[1], placed[0]],
                1 => [placed[1], placed[2], placed[0]],
                _ => placed,
            })
        }
    }
}

fn transformed(transform: &Transform, position: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| {
        let at = |column: usize| f32::from_bits(transform[4 * row + column]);
        let mut sum = at(0) * position[0];
        sum += at(1) * position[1];
        sum += at(2) * position[2];
        sum + at(3)
    })
}

/// What the kernel writes for `source` from these two buffers: nine floats a triangle.
pub fn triangles_on_the_cpu(source: &TriangleSource, indices: &[u8], positions: &[u8]) -> Vec<f32> {
    (0..source.triangle_count)
        .flat_map(|triangle| {
            let made = corners(source, indices, triangle).and_then(|corners| {
                let mut triangle = [0.0; 9];
                for (corner, vertex) in corners.into_iter().enumerate() {
                    let placed = transformed(&source.transform, position(source, positions, vertex)?);
                    triangle[3 * corner..3 * corner + 3].copy_from_slice(&placed);
                }
                Some(triangle)
            });
            made.unwrap_or([0.0; 9])
        })
        .collect()
}

/// Buffers in the console's two forms made from the description above, for the tests of
/// whatever reads them.
pub mod written {
    /// `triangles`: (block, the three offsets). `unread_bits` fills every bit the form does
    /// not name, so a reader of one is found out.
    pub fn packed_indices(first_indices_of_blocks: &[u32], triangles: &[(u32, [u32; 3])], indices: &[u16], unread_bits: u32) -> Vec<u8> {
        let mut words = vec![
            first_indices_of_blocks.len() as u32 | unread_bits << 17,
            triangles.len() as u32,
            unread_bits,
        ];
        for first in first_indices_of_blocks {
            words.extend([
                ((first >> 16) & 1) << 14 | (unread_bits & !(1 << 14)),
                (first & 0xFFFF) | unread_bits << 16,
                unread_bits,
                unread_bits,
            ]);
        }
        words.extend(
            triangles
                .iter()
                .map(|(block, offsets)| offsets[0] | offsets[1] << 7 | offsets[2] << 14 | block << 21),
        );
        let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        bytes.extend(indices.iter().flat_map(|index| index.to_le_bytes()));
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    /// The header and then a vertex every `stride_dword_count` dwords, of integers of 24, 24
    /// and 16 bits.
    pub fn quantised_positions(
        offset: [f32; 3],
        mode: u32,
        scale: [f32; 3],
        vertices: &[[u32; 3]],
        stride_dword_count: usize,
        unread_bits: u32,
    ) -> Vec<u8> {
        let mut words: Vec<u32> = offset.iter().map(|value| value.to_bits()).collect();
        words.push(mode);
        words.extend(scale.iter().map(|value| value.to_bits()));
        words.push(unread_bits);
        for [a, b, c] in vertices {
            words.extend([a << 8 | (b & 0xFF), c << 16 | b >> 8]);
            words.extend(std::iter::repeat_n(unread_bits, stride_dword_count.saturating_sub(2)));
        }
        words.into_iter().flat_map(u32::to_le_bytes).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|value| value.to_le_bytes()).collect()
    }

    fn plain(triangle_count: u32, index_form: IndexForm, vertex_count: u32, indices: &[u8], positions: &[u8]) -> TriangleSource {
        TriangleSource {
            triangle_count,
            index_form,
            swaps_first_and_last_corner: false,
            vertex_count,
            index_dword_count: (indices.len() / 4) as u32,
            position_form: PositionForm::Float3,
            stride_dword_count: 3,
            position_dword_count: (positions.len() / 4) as u32,
            transform: NO_TRANSFORM,
        }
    }

    #[test]
    fn indices_of_16_bits_name_vertices_and_a_vertex_past_the_count_empties_the_triangle() {
        let positions = floats(&[0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        let indices: Vec<u8> = [3u16, 1, 2, 0, 1, 4, 0, 0].iter().flat_map(|index| index.to_le_bytes()).collect();
        let source = plain(2, IndexForm::Bits16, 4, &indices, &positions);
        let made = triangles_on_the_cpu(&source, &indices, &positions);
        assert_eq!(&made[..9], &[7.0, 8.0, 9.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(&made[9..], &[0.0; 9]);
    }

    #[test]
    fn a_read_past_the_dwords_given_empties_the_triangle() {
        let positions = floats(&[1.0; 9]);
        let mut source = plain(1, IndexForm::None, 3, &[], &positions);
        assert_eq!(triangles_on_the_cpu(&source, &[], &positions), vec![1.0; 9]);
        source.position_dword_count = 8;
        assert_eq!(triangles_on_the_cpu(&source, &[], &positions), vec![0.0; 9]);
    }

    #[test]
    fn packed_corners_come_from_their_block_and_change_places_when_told() {
        let indices: Vec<u16> = (0..66_200u32).map(|index| (index % 5) as u16).collect();
        let packed = written::packed_indices(&[0, 66_000], &[(0, [0, 1, 2]), (1, [3, 127, 4])], &indices, 0x5A5A_5A5A);
        let positions = floats(&(0..15).map(|value| value as f32).collect::<Vec<_>>());
        let mut source = plain(3, IndexForm::Packed, 5, &packed, &positions);
        let made = triangles_on_the_cpu(&source, &packed, &positions);
        assert_eq!(&made[..9], &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        let corner = |index: u32| (3 * (index % 5)) as f32;
        assert_eq!((made[9], made[12], made[15]), (corner(66_003), corner(66_127), corner(66_004)));
        assert_eq!(&made[18..], &[0.0; 9], "a triangle the buffer does not hold");
        source.swaps_first_and_last_corner = true;
        let swapped = triangles_on_the_cpu(&source, &packed, &positions);
        assert_eq!(
            (swapped[9], swapped[12], swapped[15]),
            (corner(66_004), corner(66_127), corner(66_003))
        );
    }

    #[test]
    fn quantised_positions_are_scaled_placed_ordered_and_then_transformed() {
        let positions = written::quantised_positions(
            [10.0, 20.0, 30.0],
            1,
            [0.5, 0.25, 2.0],
            &[[0xAB_CDEF, 0x12_3456, 0x789A]; 3],
            4,
            0xFFFF_FFFF,
        );
        let mut transform = NO_TRANSFORM;
        transform[3] = 100.0f32.to_bits();
        let source = TriangleSource {
            triangle_count: 1,
            index_form: IndexForm::None,
            swaps_first_and_last_corner: false,
            vertex_count: 3,
            index_dword_count: 0,
            position_form: PositionForm::Quantised,
            stride_dword_count: 4,
            position_dword_count: (positions.len() / 4) as u32,
            transform,
        };
        let placed = [
            0xAB_CDEF as f32 * 0.5 + 10.0,
            0x12_3456 as f32 * 0.25 + 20.0,
            0x789A as f32 * 2.0 + 30.0,
        ];
        let made = triangles_on_the_cpu(&source, &[], &positions);
        assert_eq!(&made[..3], &[placed[1] + 100.0, placed[2], placed[0]]);
    }

    #[test]
    fn the_parameters_are_twenty_dwords_in_order() {
        let source = plain(65, IndexForm::Bits32, 9, &[0; 16], &[0; 24]);
        let bytes = source.to_bytes();
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 65);
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 3);
        assert_eq!(u32::from_le_bytes(bytes[32..36].try_into().unwrap()), 1.0f32.to_bits());
        assert_eq!(source.threadgroup_count(), 2);
    }
}
