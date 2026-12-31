//! Metal's acceleration structures as the layer has them, with the values Metal gives them.
//!
//! - A **bottom level** is geometries of triangles that lie as nine floats each in one buffer
//!   of the layer (`crate::ray_triangles`), one geometry behind the other.
//! - A **top level** is instances by records of Metal's own layout that name a bottom level by
//!   its resource id (an indirect instance structure), so nothing has to list the bottom
//!   levels, and the count of instances is read on the GPU from a dword.
//! - What a translated program's structure slot points at is the header the shader converter
//!   reads: the top level's resource id and the address of one dword an instance.
//!
//! Who has the device makes structures and says their sizes (`StructureMaker`); builds,
//! copies and the question of a compacted size are commands of a list (`crate::ray_words`).

use crate::GpuAddress;

/// A structure, by the name its maker has for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StructureHandle(pub u64);

/// A structure as the device made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeStructure {
    pub handle: StructureHandle,
    /// What an instance record and a header name it by.
    pub resource_id: u64,
}

/// `MTLAccelerationStructureUsage`, the bits the layer sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StructureUsage(u64);

impl StructureUsage {
    pub const NONE: Self = Self(0);
    /// The structure may be refitted to moved triangles.
    pub const REFIT: Self = Self(1);
    pub const PREFER_FAST_BUILD: Self = Self(1 << 1);
    pub const PREFER_FAST_INTERSECTION: Self = Self(1 << 4);
    const ALL: u64 = 1 | 1 << 1 | 1 << 4;

    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn bits(self) -> u64 {
        self.0
    }

    /// Fast build and fast intersection exclude each other in Metal.
    pub fn from_bits(bits: u64) -> Option<Self> {
        let both_preferences = Self::PREFER_FAST_BUILD.0 | Self::PREFER_FAST_INTERSECTION.0;
        (bits & !Self::ALL == 0 && bits & both_preferences != both_preferences).then_some(Self(bits))
    }
}

/// One geometry of a bottom level: a run of the triangles of its buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GeometryTriangles {
    pub first_triangle: u32,
    /// Never 0: Metal is given no geometry without a triangle.
    pub triangle_count: u32,
    pub is_opaque: bool,
}

/// The geometries one bottom level may have, and the instances one top level.
pub const MOST_GEOMETRIES: u32 = 4096;
pub const MOST_INSTANCES: u32 = 1 << 16;

/// What decides the sizes of a structure.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StructureShape {
    Bottom { usage: StructureUsage, triangle_counts: Vec<u32> },
    Top { usage: StructureUsage, most_instance_count: u32 },
}

impl StructureShape {
    /// As the question of sizes crosses to the native side: level (0 top, 1 bottom), usage,
    /// then the most instances, or the triangles of each geometry.
    pub fn to_words(&self) -> Vec<u64> {
        match self {
            Self::Top {
                usage,
                most_instance_count,
            } => vec![0, usage.bits(), u64::from(*most_instance_count)],
            Self::Bottom { usage, triangle_counts } => [1, usage.bits()]
                .into_iter()
                .chain(triangle_counts.iter().map(|count| u64::from(*count)))
                .collect(),
        }
    }

    /// Whether the device may be asked: the counts are within what a build is allowed.
    pub fn is_within_bounds(&self) -> bool {
        match self {
            Self::Top { most_instance_count, .. } => (1..=MOST_INSTANCES).contains(most_instance_count),
            Self::Bottom { triangle_counts, .. } => {
                (1..=MOST_GEOMETRIES as usize).contains(&triangle_counts.len()) && triangle_counts.iter().all(|count| *count != 0)
            }
        }
    }
}

/// Metal's sizes for a shape, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StructureSizes {
    pub structure_byte_count: u64,
    pub build_scratch_byte_count: u64,
    pub refit_scratch_byte_count: u64,
}

/// Whoever has the device.
pub trait StructureMaker {
    /// Nothing where the device refuses the shape or has no ray tracing.
    fn sizes_of(&mut self, shape: &StructureShape) -> Option<StructureSizes>;
    /// A structure of that many bytes with nothing built in it, resident for every list from
    /// now on.
    fn make_structure(&mut self, byte_count: u64) -> Option<MadeStructure>;
    /// Whether the device hands a built bottom level out as bytes and makes it again of them
    /// (`crate::ray_words::RayCommand::KeepBottomLevel`, `LoadBottomLevel`). The calls are the driver's
    /// own and no header names them: a maker that was not asked, or has none, says no, and nothing is kept.
    fn keeps_structures(&mut self) -> bool {
        false
    }
    /// Whether the device makes a bottom level of kept bytes that begin with these eight.
    fn takes_kept_bytes(&mut self, _first_bytes: u64) -> bool {
        false
    }
}

/// Metal's record of one instance of an indirect instance structure
/// (`MTLIndirectAccelerationStructureInstanceDescriptor`): twelve floats in rows, options,
/// mask, the offset of intersection functions (none here), the id a hit reports, the bottom
/// level's resource id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstanceRecord {
    pub transform: [u32; 12],
    /// `MTLAccelerationStructureInstanceOptions`: 1 no culling, 2 front facing winding
    /// counter-clockwise, 4 opaque, 8 non-opaque.
    pub options: u32,
    pub mask: u32,
    pub user_id: u32,
    pub bottom_level_resource_id: u64,
}

impl InstanceRecord {
    pub const BYTE_COUNT: usize = 72;
    /// Metal's validation asks this of where the records of a build begin.
    pub const ALIGNMENT_BYTE_COUNT: usize = 64;

    pub fn write_to(&self, bytes: &mut [u8; Self::BYTE_COUNT]) {
        let words = self.transform.into_iter().chain([self.options, self.mask, 0, self.user_id]);
        for (target, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *target = word.to_le_bytes();
        }
        bytes[64..72].copy_from_slice(&self.bottom_level_resource_id.to_le_bytes());
    }
}

/// What a translated program's structure slot points at: 64 bytes, the top level's resource
/// id, the address of the contributions (one dword an instance), the rest unread.
pub const HEADER_BYTE_COUNT: usize = 64;

pub fn write_header(bytes: &mut [u8; HEADER_BYTE_COUNT], top_level_resource_id: u64, contributions: GpuAddress) {
    bytes.fill(0);
    bytes[0..8].copy_from_slice(&top_level_resource_id.to_le_bytes());
    bytes[8..16].copy_from_slice(&contributions.0.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_metals_72_bytes() {
        let record = InstanceRecord {
            transform: std::array::from_fn(|index| index as u32 + 1),
            options: 5,
            mask: 0xFF,
            user_id: 0x12_3456,
            bottom_level_resource_id: 0xAABB_CCDD_EEFF,
        };
        let mut bytes = [0xEE; InstanceRecord::BYTE_COUNT];
        record.write_to(&mut bytes);
        let word = |index: usize| u32::from_le_bytes(bytes[4 * index..4 * index + 4].try_into().unwrap());
        assert_eq!(
            (word(0), word(11), word(12), word(13), word(14), word(15)),
            (1, 12, 5, 0xFF, 0, 0x12_3456)
        );
        assert_eq!(u64::from_le_bytes(bytes[64..72].try_into().unwrap()), 0xAABB_CCDD_EEFF);
    }

    #[test]
    fn usage_takes_one_preference_at_most() {
        assert_eq!(
            StructureUsage::from_bits(1 | 1 << 4),
            Some(StructureUsage::REFIT.with(StructureUsage::PREFER_FAST_INTERSECTION))
        );
        assert_eq!(StructureUsage::from_bits(1 << 1 | 1 << 4), None);
        assert_eq!(StructureUsage::from_bits(1 << 2), None);
    }

    #[test]
    fn a_shape_is_asked_about_only_within_bounds() {
        let bottom = |triangle_counts: Vec<u32>| StructureShape::Bottom {
            usage: StructureUsage::NONE,
            triangle_counts,
        };
        assert!(bottom(vec![3, 1]).is_within_bounds());
        assert!(!bottom(vec![]).is_within_bounds());
        assert!(!bottom(vec![3, 0]).is_within_bounds());
        assert!(
            !StructureShape::Top {
                usage: StructureUsage::NONE,
                most_instance_count: MOST_INSTANCES + 1
            }
            .is_within_bounds()
        );
        assert_eq!(bottom(vec![3, 1]).to_words(), vec![1, 0, 3, 1]);
    }
}
