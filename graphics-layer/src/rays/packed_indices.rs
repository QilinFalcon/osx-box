//! How many bytes of the game's memory a packed index buffer takes, from its own header and
//! blocks (the form: `graphics_layer_metal::ray_triangles`). The game writes such a buffer when it
//! loads a model, long before the build that names it, so the CPU may read it at the call.

use super::memory::GameMemory;
use graphics_layer_metal::ray_triangles::first_index_of_packed_block;

const HEADER_BYTE_COUNT: u64 = 12;
const BLOCK_BYTE_COUNT: u64 = 16;
const TRIANGLE_BYTE_COUNT: u64 = 4;

/// The bytes of the packed buffer at `address` a reader of its first `triangle_count`
/// triangles touches, in whole dwords: header, blocks, the words of all triangles the buffer
/// holds, and the indices up to the furthest one a triangle that is read names. The game's
/// buffer ends with its last index, which may be the last bytes of its memory: no index
/// past it is counted (seen in a run: a buffer that ended 12 bytes before the bound of the
/// furthest block's largest offset, at the end of a view of a section).
///
/// Nothing where header, blocks or triangles cannot be read, the buffer holds fewer
/// triangles than asked, or a triangle names a block the buffer has not. The count of blocks
/// has 17 bits and the caller bounds the triangles, which bounds the read.
pub fn byte_count(memory: &(impl GameMemory + ?Sized), address: u64, triangle_count: u32) -> Option<u64> {
    let counts = memory.u64_at(address)?;
    let (block_count, held_triangle_count) = (counts & 0x1_FFFF, (counts >> 32) as u32);
    if held_triangle_count < triangle_count {
        return None;
    }
    let block_byte_count = block_count * BLOCK_BYTE_COUNT;
    let triangle_byte_count = u64::from(triangle_count) * TRIANGLE_BYTE_COUNT;
    let bytes = memory.bytes_at(address + HEADER_BYTE_COUNT, (block_byte_count + triangle_byte_count) as usize)?;
    let (blocks, triangles) = bytes.split_at(block_byte_count as usize);
    let first_indices: Vec<u32> = blocks
        .as_chunks::<16>()
        .0
        .iter()
        .map(|block| {
            let word = |at: usize| u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]]);
            first_index_of_packed_block(word(0), word(4))
        })
        .collect();
    let mut index_count = 0;
    for triangle in triangles.as_chunks::<4>().0 {
        let packed = u32::from_le_bytes(*triangle);
        let first_index = *first_indices.get((packed >> 21) as usize)?;
        let furthest_offset = [0, 7, 14].map(|shift| (packed >> shift) & 0x7F).into_iter().max().unwrap_or(0);
        index_count = index_count.max(u64::from(first_index) + u64::from(furthest_offset) + 1);
    }
    let before_the_indices = HEADER_BYTE_COUNT + block_byte_count + u64::from(held_triangle_count) * TRIANGLE_BYTE_COUNT;
    Some((before_the_indices + index_count * 2).next_multiple_of(4))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::memory::PiecesOfMemory;
    use graphics_layer_metal::ray_triangles::written::packed_indices;

    #[test]
    fn the_bytes_end_with_the_furthest_index_a_triangle_names() {
        let indices = vec![0u16; 66_128];
        let bytes = packed_indices(
            &[0, 300, 66_000],
            &[(0, [0, 1, 2]), (1, [127, 5, 9]), (2, [3, 2, 1])],
            &indices,
            0x5A5A_5A5A,
        );
        let mut memory = PiecesOfMemory::default();
        memory.put(0x1000, bytes.clone());
        // The third triangle reaches index 66,003 of the 66,128 the buffer was written with.
        assert_eq!(byte_count(&memory, 0x1000, 3), Some(12 + 3 * 16 + 3 * 4 + 66_004 * 2));
        // Only the triangles that are read count: the second reaches index 300 + 127.
        assert_eq!(byte_count(&memory, 0x1000, 2), Some(12 + 3 * 16 + 3 * 4 + 428 * 2));
        assert_eq!(byte_count(&memory, 0x1000, 4), None, "more triangles asked than held");
        assert_eq!(byte_count(&memory, 0x2000, 1), None, "unreadable");
    }

    /// The first case of a run: 0x1b0 bytes of a buffer up to the end of its memory, of which
    /// the bound of the last block's largest offset asked 12 more.
    #[test]
    fn a_buffer_that_ends_with_its_memory_is_asked_no_byte_past_it() {
        let indices = vec![0u16; 122];
        let bytes = packed_indices(&[0], &[(0, [0, 1, 2]), (0, [119, 120, 121])], &indices, 0);
        let mut memory = PiecesOfMemory::default();
        memory.put(0x1000, bytes.clone());
        assert_eq!(byte_count(&memory, 0x1000, 2), Some(bytes.len() as u64));
        assert_eq!(bytes.len(), 12 + 16 + 2 * 4 + 122 * 2);
    }

    #[test]
    fn a_triangle_that_names_a_block_the_buffer_has_not_is_refused() {
        let bytes = packed_indices(&[0], &[(0, [0, 1, 2]), (1, [0, 1, 2])], &[0u16; 8], 0);
        let mut memory = PiecesOfMemory::default();
        memory.put(0x1000, bytes);
        assert_eq!(byte_count(&memory, 0x1000, 1), Some(12 + 16 + 2 * 4 + 3 * 2 + 2));
        assert_eq!(byte_count(&memory, 0x1000, 2), None);
    }
}
