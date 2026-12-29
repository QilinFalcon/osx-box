//! A top level's own memory: what its build reads and what a tracing program reads of it.
//!
//! The translated programs fix this: a program's structure slot points at the converter's
//! header (the top level's resource id and the address of one dword an instance, its
//! contribution), and a program that reads the corners of the triangle it hit finds, by the
//! index of the instance, the offset of that bottom level's triangles in the pool. So per top
//! level there is one buffer that is **shown**, at one address while the top level stands:
//!
//! | at | what |
//! |---|---|
//! | 0 | the header, 64 bytes |
//! | 64 | the count of instances, a dword |
//! | 128 | the contributions, a dword an instance |
//! | then | the offsets into the pool, a dword an instance (`NO_TRIANGLES`: none) |
//!
//! A program may run, by the queue's order, before or after the next build of the same top
//! level, so the CPU never writes what is shown. Each build writes a **fresh** buffer, the same
//! bytes followed by Metal's instance records, and a copy on the GPU, in the list of the
//! build, makes them the shown ones.
//!
//! An instance that names nothing built keeps its place with a mask no ray has, over a
//! stand-in bottom level, so the instances behind it keep their numbers.

use super::builder_formats::Instance;
use super::pool::NO_TRIANGLES;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::ray_structures::{HEADER_BYTE_COUNT, InstanceRecord, write_header};

const COUNT_AT: u64 = 64;
const CONTRIBUTIONS_AT: u64 = 128;
const LEAST_CAPACITY: u32 = 64;

/// What programs are given for a top level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// For the structure slot.
    pub header: GpuAddress,
    /// For the slot of the instances' offsets into the pool.
    pub pool_offsets: GpuAddress,
}

/// The top levels that stand, by the game's address for each: few, and asked for at every
/// dispatch that traces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownToPrograms {
    pub top_levels: Vec<(u64, Shown)>,
    /// Without anything to hit.
    pub stand_in: Shown,
}

impl ShownToPrograms {
    /// The top level that stands at `game_address`, or the stand-in where none stands there or
    /// the program names none.
    pub fn at(&self, game_address: Option<u64>) -> Shown {
        let named = |address| self.top_levels.iter().find(|(stands_at, _)| *stands_at == address);
        game_address.and_then(named).map_or(self.stand_in, |(_, shown)| *shown)
    }
}

/// A bottom level as an instance names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedBottomLevel {
    pub resource_id: u64,
    pub pool_offset: u32,
}

/// Where everything lies in the buffers of a top level of `capacity` instances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopLevelLayout {
    pub capacity: u32,
}

impl TopLevelLayout {
    /// Room for `instance_count` instances, in steps that keep a top level whose count moves
    /// a little at one size: the next power of two.
    pub fn holding(instance_count: u32) -> Self {
        Self {
            capacity: instance_count.max(LEAST_CAPACITY).next_power_of_two(),
        }
    }

    pub const fn count_at(&self) -> u64 {
        COUNT_AT
    }

    fn pool_offsets_at(&self) -> u64 {
        CONTRIBUTIONS_AT + 4 * u64::from(self.capacity)
    }

    pub fn shown_byte_count(&self) -> u64 {
        self.pool_offsets_at() + 4 * u64::from(self.capacity)
    }

    pub fn records_at(&self) -> u64 {
        self.shown_byte_count()
            .next_multiple_of(InstanceRecord::ALIGNMENT_BYTE_COUNT as u64)
    }

    pub fn fresh_byte_count(&self) -> u64 {
        self.records_at() + InstanceRecord::BYTE_COUNT as u64 * u64::from(self.capacity)
    }

    pub fn shown_at(&self, shown_buffer: GpuAddress) -> Shown {
        Shown {
            header: shown_buffer,
            pool_offsets: shown_buffer.offset_by(self.pool_offsets_at()),
        }
    }

    /// The bytes of a fresh buffer for these instances, and how many of them name nothing
    /// built. The header names the contributions where they will be shown. A top level
    /// without instances gets one that no ray meets: Metal builds none of nothing.
    pub fn fresh_bytes(
        &self,
        top_level_resource_id: u64,
        shown_buffer: GpuAddress,
        instances: &[Instance],
        bottom_level_named: impl Fn(u64) -> Option<NamedBottomLevel>,
        stand_in_resource_id: u64,
    ) -> (Vec<u8>, u32) {
        debug_assert!(instances.len() <= self.capacity as usize);
        let mut bytes = vec![0u8; self.fresh_byte_count() as usize];
        let (header, rest) = bytes
            .split_first_chunk_mut::<HEADER_BYTE_COUNT>()
            .expect("the layout starts with the header");
        write_header(header, top_level_resource_id, shown_buffer.offset_by(CONTRIBUTIONS_AT));
        let built_count = instances.len().max(1) as u32;
        rest[..4].copy_from_slice(&built_count.to_le_bytes());
        let nothing = Instance {
            transform: [0; 12],
            id: 0,
            mask: 0,
            contribution: 0,
            options: 0,
            bottom_level: 0,
        };
        let mut named_nothing = 0;
        for index in 0..built_count as usize {
            let instance = instances.get(index).unwrap_or(&nothing);
            let named = bottom_level_named(instance.bottom_level);
            named_nothing += u32::from(named.is_none() && index < instances.len());
            let contribution_at = CONTRIBUTIONS_AT as usize + 4 * index;
            bytes[contribution_at..contribution_at + 4].copy_from_slice(&instance.contribution.to_le_bytes());
            let pool_offset_at = self.pool_offsets_at() as usize + 4 * index;
            bytes[pool_offset_at..pool_offset_at + 4].copy_from_slice(&named.map_or(NO_TRIANGLES, |named| named.pool_offset).to_le_bytes());
            let record = InstanceRecord {
                transform: instance.transform,
                options: u32::from(instance.options),
                mask: if named.is_some() { u32::from(instance.mask) } else { 0 },
                user_id: instance.id,
                bottom_level_resource_id: named.map_or(stand_in_resource_id, |named| named.resource_id),
            };
            let record_at = self.records_at() as usize + InstanceRecord::BYTE_COUNT * index;
            record.write_to(
                (&mut bytes[record_at..record_at + InstanceRecord::BYTE_COUNT])
                    .try_into()
                    .expect("a record's bytes"),
            );
        }
        (bytes, named_nothing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(bottom_level: u64, mask: u8) -> Instance {
        Instance {
            transform: std::array::from_fn(|index| index as u32),
            id: 0x12_3456,
            mask,
            contribution: 0x77,
            options: 9,
            bottom_level,
        }
    }

    #[test]
    fn the_layout_keeps_metals_alignment_and_grows_in_powers_of_two() {
        assert_eq!(TopLevelLayout::holding(0).capacity, 64);
        assert_eq!(TopLevelLayout::holding(4342).capacity, 8192);
        let layout = TopLevelLayout::holding(100);
        assert_eq!(
            (layout.shown_byte_count(), layout.records_at(), layout.fresh_byte_count()),
            (128 + 8 * 128, 1152, 1152 + 72 * 128)
        );
        assert_eq!(
            layout.shown_at(GpuAddress(0x10000)),
            Shown {
                header: GpuAddress(0x10000),
                pool_offsets: GpuAddress(0x10000 + 128 + 4 * 128)
            }
        );
    }

    #[test]
    fn an_instance_that_names_nothing_keeps_its_place_with_a_mask_no_ray_has() {
        let layout = TopLevelLayout::holding(2);
        let named = |address: u64| {
            (address == 0xB000).then_some(NamedBottomLevel {
                resource_id: 0xAA,
                pool_offset: 4096,
            })
        };
        let (bytes, named_nothing) = layout.fresh_bytes(
            0x70,
            GpuAddress(0x10000),
            &[instance(0xB000, 0xFF), instance(0xC000, 0xFF)],
            named,
            0x55,
        );
        let word = |at: u64| u32::from_le_bytes(bytes[at as usize..at as usize + 4].try_into().unwrap());
        let long = |at: u64| u64::from_le_bytes(bytes[at as usize..at as usize + 8].try_into().unwrap());
        assert_eq!(named_nothing, 1);
        assert_eq!((long(0), long(8), word(64)), (0x70, 0x10000 + 128, 2));
        assert_eq!((word(128), word(132)), (0x77, 0x77));
        assert_eq!((word(128 + 256), word(128 + 260)), (4096, NO_TRIANGLES));
        let records = layout.records_at();
        assert_eq!(
            (word(records + 48), word(records + 52), word(records + 60), long(records + 64)),
            (9, 0xFF, 0x12_3456, 0xAA)
        );
        assert_eq!((word(records + 72 + 52), long(records + 72 + 64)), (0, 0x55));
    }

    #[test]
    fn a_top_level_without_instances_is_built_of_one_no_ray_meets() {
        let layout = TopLevelLayout::holding(0);
        let (bytes, named_nothing) = layout.fresh_bytes(0x70, GpuAddress(0x10000), &[], |_| None, 0x55);
        let records = layout.records_at() as usize;
        assert_eq!(named_nothing, 0);
        assert_eq!(u32::from_le_bytes(bytes[64..68].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(bytes[records + 52..records + 56].try_into().unwrap()), 0);
        assert_eq!(u64::from_le_bytes(bytes[records + 64..records + 72].try_into().unwrap()), 0x55);
    }
}
