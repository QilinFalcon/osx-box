//! What a draw function of sga is asked to draw, read from its call.
use crate::compute::dispatch::CountsRecord;

/// What a draw asks to be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawCall {
    Plain {
        vertex_count: u32,
        instance_count: u32,
        first_vertex: u32,
        first_instance: u32,
    },
    Indexed {
        index_count: u32,
        instance_count: u32,
        first_index: u32,
        base_vertex: i32,
        first_instance: u32,
    },
    /// Threadgroups of a mesh pipeline, along x, y and z.
    Mesh { threadgroup_counts: [u32; 3] },
    /// What is drawn stands in one record the GPU reads.
    InRecord { kind: RecordKind, record: CountsRecord },
}

/// What a record the GPU reads describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    Plain,
    Indexed,
    Mesh,
}

impl RecordKind {
    pub const ALL: [RecordKind; 3] = [RecordKind::Plain, RecordKind::Indexed, RecordKind::Mesh];
}
