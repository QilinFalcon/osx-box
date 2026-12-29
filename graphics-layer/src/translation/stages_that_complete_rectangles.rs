//! What the object and the mesh stage of a pipeline that completes rectangles read about a
//! draw, beside the numbers of the draw: the layouts of the shader translation.
//!
//! The translation runs the game's vertex program as an object stage and a program that adds
//! the fourth corner as a mesh stage, by Apple's Metal shader converter. Its runtime header
//! (`metal_irconverter_runtime.h`, read 24 Dec 2026 in the published binding of version 2.0)
//! says what such stages read: `IRRuntimeDrawInfo` at buffer 5 of both stages, and, for a
//! vertex program that reads vertex buffers, `IRRuntimeVertexBuffers` at buffer 6 of the object
//! stage, which fetches the vertices itself by a function made from the game's vertex layout.
//! Nothing here was run against a translated program: the GPU case of `graphics-layer-metal` holds the
//! way the bytes reach the stages, with stages of its own in these layouts.

use super::rectangles::CornersOfAnObjectThreadgroup;

/// The object stage runs the vertex program for corners of triangles in order.
const TRIANGLES: u8 = 3;
const NO_INDICES: u16 = 0;

/// The sizes the two stages were made with, each one the stages can be told: one corner a
/// thread of the object stage, one triangle a thread of the mesh stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizesOfTheStages {
    corners_per_object_threadgroup: CornersOfAnObjectThreadgroup,
    triangles_per_mesh_threadgroup: u16,
    /// How often the mesh stage runs for what an object threadgroup hands on.
    runs_of_the_mesh_stage: u16,
}

impl SizesOfTheStages {
    /// Nothing where a mesh threadgroup gives no triangle, or a size is more than the
    /// sixteen bits the stages are told it in.
    pub const fn of(
        corners_per_object_threadgroup: CornersOfAnObjectThreadgroup,
        triangles_per_mesh_threadgroup: u32,
        runs_of_the_mesh_stage: u16,
    ) -> Option<Self> {
        const MOST: u32 = u16::MAX as u32;
        if corners_per_object_threadgroup.count() > MOST || triangles_per_mesh_threadgroup == 0 || triangles_per_mesh_threadgroup > MOST {
            return None;
        }
        Some(Self {
            corners_per_object_threadgroup,
            triangles_per_mesh_threadgroup: triangles_per_mesh_threadgroup as u16,
            runs_of_the_mesh_stage,
        })
    }

    pub const fn corners_per_object_threadgroup(self) -> CornersOfAnObjectThreadgroup {
        self.corners_per_object_threadgroup
    }

    /// The threads of an object and of a mesh threadgroup, as Metal is told them with a draw.
    pub const fn threads(self) -> [[u32; 3]; 2] {
        [
            [self.corners_per_object_threadgroup.count(), 1, 1],
            [self.triangles_per_mesh_threadgroup as u32, 1, 1],
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BytesOfAnIndex {
    Two,
    Four,
}

/// The index list the object stage reads the numbers of the corners from: its start, which
/// the first index of the draw is counted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndicesOfTheDraw {
    pub bytes_of_an_index: BytesOfAnIndex,
    pub gpu_address: u64,
}

pub const TOLD_OF_THE_DRAW_BYTE_COUNT: usize = 24;

/// `IRRuntimeDrawInfo`: index type (0 none, 1 of two bytes, 2 of four), topology, threads a
/// patch, primitives a mesh threadgroup takes at most, vertices of an object threadgroup,
/// primitives of a mesh threadgroup, runs of the geometry program, two numbers of patches,
/// the address of the indices.
pub fn told_of_the_draw(sizes: SizesOfTheStages, indices: Option<IndicesOfTheDraw>) -> [u8; TOLD_OF_THE_DRAW_BYTE_COUNT] {
    let index_type = match indices.map(|indices| indices.bytes_of_an_index) {
        None => NO_INDICES,
        Some(BytesOfAnIndex::Two) => 1,
        Some(BytesOfAnIndex::Four) => 2,
    };
    let mut told = [0; TOLD_OF_THE_DRAW_BYTE_COUNT];
    told[0..2].copy_from_slice(&index_type.to_le_bytes());
    told[2] = TRIANGLES;
    told[4..6].copy_from_slice(&sizes.triangles_per_mesh_threadgroup.to_le_bytes());
    // Sixteen bits hold it: `SizesOfTheStages::of`.
    told[6..8].copy_from_slice(&(sizes.corners_per_object_threadgroup.count() as u16).to_le_bytes());
    told[8..10].copy_from_slice(&sizes.triangles_per_mesh_threadgroup.to_le_bytes());
    told[10..12].copy_from_slice(&sizes.runs_of_the_mesh_stage.to_le_bytes());
    told[16..24].copy_from_slice(&indices.map_or(0, |indices| indices.gpu_address).to_le_bytes());
    told
}

/// How many vertex buffer slots `IRRuntimeVertexBuffers` has.
pub const VERTEX_BUFFER_SLOT_COUNT: usize = 31;
const BYTES_OF_A_SLOT: usize = 16;
pub const TABLE_OF_VERTEX_BUFFERS_BYTE_COUNT: usize = VERTEX_BUFFER_SLOT_COUNT * BYTES_OF_A_SLOT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexBufferOfTheTable {
    pub gpu_address: u64,
    pub byte_count: u32,
    pub stride: u32,
}

/// `IRRuntimeVertexBuffers`: for every slot the address, the byte count and the stride; zeros
/// for a slot the program does not read. Nothing for more slots than the table has.
pub fn table_of_vertex_buffers(slots: &[Option<VertexBufferOfTheTable>]) -> Option<Vec<u8>> {
    if slots.len() > VERTEX_BUFFER_SLOT_COUNT {
        return None;
    }
    let mut table = vec![0; TABLE_OF_VERTEX_BUFFERS_BYTE_COUNT];
    for (bytes, buffer) in table.as_chunks_mut::<BYTES_OF_A_SLOT>().0.iter_mut().zip(slots) {
        let Some(buffer) = buffer else { continue };
        bytes[0..8].copy_from_slice(&buffer.gpu_address.to_le_bytes());
        bytes[8..12].copy_from_slice(&buffer.byte_count.to_le_bytes());
        bytes[12..16].copy_from_slice(&buffer.stride.to_le_bytes());
    }
    Some(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(corners: u32, triangles: u32) -> Option<SizesOfTheStages> {
        SizesOfTheStages::of(CornersOfAnObjectThreadgroup::of_whole_rectangles(corners)?, triangles, 1)
    }

    const SIZES: SizesOfTheStages = SizesOfTheStages {
        corners_per_object_threadgroup: CornersOfAnObjectThreadgroup::of_whole_rectangles(0x0306).unwrap(),
        triangles_per_mesh_threadgroup: 0x0102,
        runs_of_the_mesh_stage: 1,
    };

    #[test]
    fn sizes_are_those_the_stages_can_be_told_and_say_the_threads_of_a_draw() {
        assert_eq!(sizes(12, 4).map(SizesOfTheStages::threads), Some([[12, 1, 1], [4, 1, 1]]));
        assert_eq!(
            sizes(65_535, 65_535).map(SizesOfTheStages::threads),
            Some([[65_535, 1, 1], [65_535, 1, 1]])
        );
        assert_eq!(sizes(65_538, 4), None);
        assert_eq!(sizes(12, 65_536), None);
        assert_eq!(sizes(12, 0), None);
    }

    #[test]
    fn a_draw_without_indices_is_told_the_sizes_and_no_index_list() {
        let told = told_of_the_draw(SIZES, None);
        assert_eq!(told, [0, 0, 3, 0, 2, 1, 6, 3, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_draw_by_indices_is_told_their_size_and_where_they_start() {
        let indices = |bytes_of_an_index| {
            Some(IndicesOfTheDraw {
                bytes_of_an_index,
                gpu_address: 0x1122_3344_5566_7788,
            })
        };
        let told = told_of_the_draw(SIZES, indices(BytesOfAnIndex::Four));
        assert_eq!(told[0..2], [2, 0]);
        assert_eq!(told[16..24], [0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
        assert_eq!(told_of_the_draw(SIZES, indices(BytesOfAnIndex::Two))[0..2], [1, 0]);
    }

    #[test]
    fn the_table_holds_each_slot_at_its_place_and_zeros_for_a_slot_not_read() {
        let second = VertexBufferOfTheTable {
            gpu_address: 0x0102_0304_0506_0708,
            byte_count: 0x100,
            stride: 24,
        };
        let table = table_of_vertex_buffers(&[None, Some(second)]).unwrap();
        assert_eq!(table.len(), 496);
        assert!(table[0..16].iter().all(|byte| *byte == 0));
        assert_eq!(table[16..32], [8, 7, 6, 5, 4, 3, 2, 1, 0, 1, 0, 0, 24, 0, 0, 0]);
        assert!(table[32..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn more_slots_than_the_table_has_give_no_table() {
        assert!(table_of_vertex_buffers(&[None; VERTEX_BUFFER_SLOT_COUNT]).is_some());
        assert!(table_of_vertex_buffers(&[None; VERTEX_BUFFER_SLOT_COUNT + 1]).is_none());
    }
}
