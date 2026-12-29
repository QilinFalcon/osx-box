//! What the game hands the console's structure builder, read into values of ours.
//!
//! The builder's calls take records in the layout of the console's graphics interface. They
//! are read here and nowhere else: past this file a structure is described in our own terms.
//! The layouts are those of the public interface the builder was written for; they are not
//! places in the game's image.
//!
//! - Inputs (24 bytes): level (0 top), options, count, layout (0 an array), address of the
//!   geometry descriptions or instance records.
//! - Geometry description (56 bytes): kind (0 triangles), options, address of a transform or
//!   0, index format, vertex format, index count, vertex count, index address, vertex address,
//!   stride (low 15 bits; bit 15 swaps the first and last corner of packed triangles).
//! - Build description (80 bytes): target address, inputs at +8, source at +0x20, scratch at
//!   +0x28, count and address of what is asked back at +0x30 and +0x38.
//! - Asked back (16 bytes): where the answer goes, and what (0: the compacted size).
//! - Rehydration description (48 bytes): target address, inputs at +8.
//! - Instance record (64 bytes): twelve floats in rows, id (24 bits) and mask, contribution (24
//!   bits) and options, address of the bottom level.

use super::memory::{GameMemory, GameRange, Record};
use super::packed_indices;
use super::refusal::Refusal;
use super::vertex_formats::{index_form_of_format, position_form_of_format};
use graphics_layer_metal::ray_triangles::{IndexForm, PositionForm};

const INPUTS_BYTE_COUNT: usize = 24;
const GEOMETRY_DESCRIPTION_BYTE_COUNT: usize = 56;
const BUILD_DESCRIPTION_BYTE_COUNT: usize = 80;
const REHYDRATION_DESCRIPTION_BYTE_COUNT: usize = 48;
const ASKED_BACK_BYTE_COUNT: usize = 16;
const INSTANCE_RECORD_BYTE_COUNT: usize = 64;

/// The geometries of one bottom level at most. The game's largest were far below.
pub const MOST_GEOMETRIES: u32 = 4096;
/// The instances of one top level at most (the largest seen in a street: 4,342).
pub const MOST_INSTANCES: u32 = 1 << 16;
/// The triangles of one bottom level at most: its copy stays below 2 GiB of the pool.
pub const MOST_TRIANGLES: u64 = 1 << 24;
/// The structures of one call at most (the game sends bottom levels in batches of 16).
pub const MOST_STRUCTURES_OF_A_CALL: u32 = 4096;
const MOST_ASKED_BACK: u32 = 16;

const OPTION_ALLOW_UPDATE: u32 = 1;
const OPTION_ALLOW_COMPACTION: u32 = 2;
const OPTION_PREFER_FAST_TRACE: u32 = 4;
const OPTION_PREFER_FAST_BUILD: u32 = 8;
const OPTION_UPDATE: u32 = 0x20;

/// What the game asked of a build, of the builder's options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BuildOptions {
    pub may_be_updated: bool,
    pub may_be_compacted: bool,
    pub prefers_fast_trace: bool,
    pub prefers_fast_build: bool,
    /// The build is an update of what stands at the target.
    pub is_update: bool,
}

impl BuildOptions {
    fn of_word(word: u32) -> Self {
        Self {
            may_be_updated: word & OPTION_ALLOW_UPDATE != 0,
            may_be_compacted: word & OPTION_ALLOW_COMPACTION != 0,
            prefers_fast_trace: word & OPTION_PREFER_FAST_TRACE != 0,
            prefers_fast_build: word & OPTION_PREFER_FAST_BUILD != 0,
            is_update: word & OPTION_UPDATE != 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Top,
    Bottom,
}

/// The inputs of one structure: what both the question of sizes and a build start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inputs {
    pub level: Level,
    pub options: BuildOptions,
    /// Geometries of a bottom level, instances of a top level.
    pub count: u32,
    /// Where the geometry descriptions or the instance records lie.
    pub records: u64,
}

impl Inputs {
    pub fn read(memory: &(impl GameMemory + ?Sized), address: u64) -> Result<Self, Refusal> {
        let inputs = Record::<INPUTS_BYTE_COUNT>::read(memory, address).ok_or(Refusal::Unreadable)?;
        let level = if inputs.u32_at(0) == 0 { Level::Top } else { Level::Bottom };
        let (options, count, layout) = (BuildOptions::of_word(inputs.u32_at(4)), inputs.u32_at(8), inputs.u32_at(12));
        let records = inputs.u64_at(16);
        if count > 0 && layout != 0 {
            return Err(Refusal::DescriptionsByPointer);
        }
        let most = match level {
            Level::Top => MOST_INSTANCES,
            Level::Bottom => MOST_GEOMETRIES,
        };
        if count > most {
            return Err(Refusal::TooMany);
        }
        Ok(Self {
            level,
            options,
            count,
            records,
        })
    }
}

/// One geometry of a bottom level as its description alone gives it: no buffer is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub is_opaque: bool,
    pub positions: PositionForm,
    pub indices: IndexForm,
    /// Where twelve floats in rows lie that place the geometry in its bottom level, or 0.
    pub transform: u64,
    pub index_count: u32,
    pub vertex_count: u32,
    pub index_address: u64,
    pub vertex_address: u64,
    pub stride: u64,
    pub swaps_first_and_last_corner: bool,
}

impl Geometry {
    fn of(described: &Record<GEOMETRY_DESCRIPTION_BYTE_COUNT>) -> Result<Self, Refusal> {
        if described.u32_at(0) != 0 {
            return Err(Refusal::NotTriangles);
        }
        let options = described.u32_at(4);
        let indices = index_form_of_format(described.u32_at(16)).ok_or(Refusal::IndexFormatWithNoForm)?;
        let positions = position_form_of_format(described.u32_at(20)).ok_or(Refusal::VertexFormatWithNoForm)?;
        let stride_word = described.u64_at(48);
        let geometry = Self {
            is_opaque: options & 1 != 0,
            positions,
            indices,
            transform: described.u64_at(8),
            index_count: described.u32_at(24),
            vertex_count: described.u32_at(28),
            index_address: described.u64_at(32),
            vertex_address: described.u64_at(40),
            stride: stride_word & 0x7FFF,
            swaps_first_and_last_corner: stride_word & 0x8000 != 0,
        };
        // The kernel reads whole dwords at multiples of four from the first vertex and index.
        let lies_on_dwords =
            geometry.stride.is_multiple_of(4) && geometry.vertex_address.is_multiple_of(4) && geometry.index_address.is_multiple_of(4);
        if geometry.triangle_count() > 0 && (geometry.stride < positions.vertex_byte_count() || !lies_on_dwords) {
            return Err(Refusal::Stride);
        }
        Ok(geometry)
    }

    pub fn triangle_count(&self) -> u32 {
        if self.vertex_count == 0 || self.vertex_address == 0 {
            0
        } else if self.indices == IndexForm::None {
            self.vertex_count / 3
        } else if self.index_address == 0 {
            0
        } else {
            self.index_count / 3
        }
    }

    /// The game's memory the kernel reads for the positions: the header of the format, then
    /// every vertex to the end of the last.
    pub fn vertex_range(&self) -> GameRange {
        let header = self.positions.header_byte_count();
        GameRange {
            address: self.vertex_address.wrapping_sub(header),
            byte_count: header + u64::from(self.vertex_count - 1) * self.stride + self.positions.vertex_byte_count(),
        }
    }

    /// The game's memory the kernel reads for the indices; nothing for a geometry without. A
    /// packed buffer says its own length, which is read here.
    pub fn index_range(&self, memory: &(impl GameMemory + ?Sized)) -> Result<Option<GameRange>, Refusal> {
        let byte_count = match self.indices {
            IndexForm::None => return Ok(None),
            IndexForm::Bits16 => (u64::from(self.triangle_count()) * 6).next_multiple_of(4),
            IndexForm::Bits32 => u64::from(self.triangle_count()) * 12,
            IndexForm::Packed => packed_indices::byte_count(memory, self.index_address, self.triangle_count())
                .ok_or(Refusal::PackedIndicesOutsideTheirBuffer)?,
        };
        Ok(Some(GameRange {
            address: self.index_address,
            byte_count,
        }))
    }
}

/// The geometries of a bottom level's inputs, in the game's order: a geometry's number in a
/// hit is its place here, so one refusal refuses them all.
pub fn geometries(memory: &(impl GameMemory + ?Sized), inputs: &Inputs) -> Result<Vec<Geometry>, Refusal> {
    let geometries = Record::read_all(memory, inputs.records, inputs.count)
        .ok_or(Refusal::Unreadable)?
        .iter()
        .map(Geometry::of)
        .collect::<Result<Vec<_>, _>>()?;
    let triangle_count: u64 = geometries.iter().map(|geometry| u64::from(geometry.triangle_count())).sum();
    if triangle_count > MOST_TRIANGLES {
        return Err(Refusal::TooMany);
    }
    Ok(geometries)
}

/// One instance of a top level as the game wrote it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    /// Twelve floats in rows, as bits: they are passed on and never reckoned with.
    pub transform: [u32; 12],
    pub id: u32,
    pub mask: u8,
    pub contribution: u32,
    /// Four bits: no culling, front counter-clockwise, all opaque, none opaque.
    pub options: u8,
    /// The game's address of the bottom level, its name.
    pub bottom_level: u64,
}

/// The instance records of a top level's inputs, as they lie at the call.
pub fn instances(memory: &(impl GameMemory + ?Sized), inputs: &Inputs) -> Result<Vec<Instance>, Refusal> {
    let records = Record::<INSTANCE_RECORD_BYTE_COUNT>::read_all(memory, inputs.records, inputs.count).ok_or(Refusal::Unreadable)?;
    Ok(records
        .iter()
        .map(|record| Instance {
            transform: std::array::from_fn(|index| record.u32_at(4 * index)),
            id: record.u32_at(48) & 0x00FF_FFFF,
            mask: (record.u32_at(48) >> 24) as u8,
            contribution: record.u32_at(52) & 0x00FF_FFFF,
            options: ((record.u32_at(52) >> 24) & 0xF) as u8,
            bottom_level: record.u64_at(56),
        })
        .collect())
}

/// One structure of a build call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// The game's address for the structure: its name.
    pub target: u64,
    /// Where the inputs lie; read with `Inputs::read`, which may refuse them.
    pub inputs_address: u64,
    /// What an update reads; the target itself for an update in place.
    pub source: u64,
    pub scratch: u64,
    /// Where the game wants the compacted size written, eight bytes each.
    pub compacted_size_wanted_at: Vec<u64>,
}

/// The structures of a build call, in its order. A description that cannot be read or names
/// no target is left out: nothing can be refused by name there.
pub fn builds(memory: &(impl GameMemory + ?Sized), descriptions: u64, count: u32) -> Vec<Build> {
    (0..u64::from(count.min(MOST_STRUCTURES_OF_A_CALL)))
        .filter_map(|index| {
            let at = descriptions + index * BUILD_DESCRIPTION_BYTE_COUNT as u64;
            let described = Record::<BUILD_DESCRIPTION_BYTE_COUNT>::read(memory, at).filter(|described| described.u64_at(0) != 0)?;
            let asked_count = described.u32_at(0x30).min(MOST_ASKED_BACK);
            let compacted_size_wanted_at = Record::<ASKED_BACK_BYTE_COUNT>::read_all(memory, described.u64_at(0x38), asked_count)
                .unwrap_or_default()
                .iter()
                .filter(|asked| asked.u64_at(0) != 0 && asked.u32_at(8) == 0)
                .map(|asked| asked.u64_at(0))
                .collect();
            Some(Build {
                target: described.u64_at(0),
                inputs_address: at + 8,
                source: described.u64_at(0x20),
                scratch: described.u64_at(0x28),
                compacted_size_wanted_at,
            })
        })
        .collect()
}

/// The structures of a rehydration call: (target, where its inputs lie).
pub fn rehydrations(memory: &(impl GameMemory + ?Sized), descriptions: u64, count: u32) -> Vec<(u64, u64)> {
    (0..u64::from(count.min(MOST_STRUCTURES_OF_A_CALL)))
        .filter_map(|index| {
            let at = descriptions + index * REHYDRATION_DESCRIPTION_BYTE_COUNT as u64;
            Some((memory.u64_at(at).filter(|target| *target != 0)?, at + 8))
        })
        .collect()
}

/// How a copy call wants its copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyMode {
    Clone,
    Compact,
}

impl CopyMode {
    /// The game was seen to ask for compaction only; any other number is taken as a clone.
    pub fn of_word(word: u32) -> Self {
        if word == 1 { Self::Compact } else { Self::Clone }
    }
}

/// Records in the builder's layout, for tests here and of what reads them.
#[cfg(test)]
pub mod written {
    pub fn inputs(level_word: u32, options: u32, count: u32, layout: u32, records: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        for word in [level_word, options, count, layout] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(records.to_le_bytes());
        bytes
    }

    #[allow(clippy::too_many_arguments)]
    pub fn geometry(
        options: u32,
        transform: u64,
        formats: (u32, u32),
        counts: (u32, u32),
        index_address: u64,
        vertex_address: u64,
        stride_word: u64,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(options.to_le_bytes());
        bytes.extend(transform.to_le_bytes());
        for word in [formats.0, formats.1, counts.0, counts.1] {
            bytes.extend(word.to_le_bytes());
        }
        for long in [index_address, vertex_address, stride_word] {
            bytes.extend(long.to_le_bytes());
        }
        bytes
    }

    pub fn instance(transform: [f32; 12], id: u32, mask: u8, contribution: u32, options: u8, bottom_level: u64) -> Vec<u8> {
        let mut bytes: Vec<u8> = transform.iter().flat_map(|value| value.to_le_bytes()).collect();
        bytes.extend((id | u32::from(mask) << 24).to_le_bytes());
        bytes.extend((contribution | u32::from(options) << 24).to_le_bytes());
        bytes.extend(bottom_level.to_le_bytes());
        bytes
    }

    /// A build description whose inputs are `inputs` (24 bytes).
    pub fn build(target: u64, inputs: &[u8], source: u64, scratch: u64, asked: (u32, u64)) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(target.to_le_bytes());
        bytes.extend(inputs);
        bytes.extend(source.to_le_bytes());
        bytes.extend(scratch.to_le_bytes());
        bytes.extend(u64::from(asked.0).to_le_bytes());
        bytes.extend(asked.1.to_le_bytes());
        bytes.resize(80, 0);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::memory::PiecesOfMemory;

    fn read_geometry(memory: &PiecesOfMemory, address: u64) -> Result<Geometry, Refusal> {
        Geometry::of(&Record::read(memory, address).unwrap())
    }

    #[test]
    fn inputs_give_level_options_count_and_records() {
        let mut memory = PiecesOfMemory::default();
        memory.put(0x100, written::inputs(1, 0x23, 7, 0, 0x9000));
        memory.put(0x200, written::inputs(0, 0, 5, 1, 0x9000));
        memory.put(0x300, written::inputs(0, 0, MOST_INSTANCES + 1, 0, 0x9000));
        let inputs = Inputs::read(&memory, 0x100).unwrap();
        assert_eq!((inputs.level, inputs.count, inputs.records), (Level::Bottom, 7, 0x9000));
        assert!(inputs.options.may_be_updated && inputs.options.may_be_compacted && inputs.options.is_update);
        assert!(!inputs.options.prefers_fast_trace);
        assert_eq!(Inputs::read(&memory, 0x200), Err(Refusal::DescriptionsByPointer));
        assert_eq!(Inputs::read(&memory, 0x300), Err(Refusal::TooMany));
        assert_eq!(Inputs::read(&memory, 0x400), Err(Refusal::Unreadable));
    }

    #[test]
    fn a_geometry_gives_the_ranges_its_triangles_are_read_from() {
        let mut memory = PiecesOfMemory::default();
        memory.put(0x100, written::geometry(1, 0, (57, 16), (30, 100), 0x5000, 0x6000, 0x8010));
        let geometry = read_geometry(&memory, 0x100).unwrap();
        assert!(geometry.is_opaque && geometry.swaps_first_and_last_corner);
        assert_eq!((geometry.stride, geometry.triangle_count()), (16, 10));
        assert_eq!(
            geometry.vertex_range(),
            GameRange {
                address: 0x6000 - 32,
                byte_count: 32 + 99 * 16 + 8
            }
        );
        assert_eq!(
            geometry.index_range(&memory),
            Ok(Some(GameRange {
                address: 0x5000,
                byte_count: 60
            }))
        );
    }

    #[test]
    fn a_geometry_the_kernel_cannot_read_is_refused_by_why() {
        let mut memory = PiecesOfMemory::default();
        memory.put(0x100, written::geometry(0, 0, (57, 10), (30, 100), 0x5000, 0x6000, 16));
        memory.put(0x200, written::geometry(0, 0, (41, 6), (30, 100), 0x5000, 0x6000, 16));
        memory.put(0x300, written::geometry(0, 0, (57, 6), (30, 100), 0x5000, 0x6000, 8));
        memory.put(0x400, written::geometry(0, 0, (57, 6), (30, 100), 0x5002, 0x6000, 12));
        memory.put(0x500, written::geometry(0, 0, (53, 6), (30, 100), 0x5000, 0x6000, 12));
        assert_eq!(read_geometry(&memory, 0x100), Err(Refusal::VertexFormatWithNoForm));
        assert_eq!(read_geometry(&memory, 0x200), Err(Refusal::IndexFormatWithNoForm));
        assert_eq!(read_geometry(&memory, 0x300), Err(Refusal::Stride));
        assert_eq!(read_geometry(&memory, 0x400), Err(Refusal::Stride));
        let packed = read_geometry(&memory, 0x500).unwrap();
        assert_eq!(packed.index_range(&memory), Err(Refusal::PackedIndicesOutsideTheirBuffer));
    }

    #[test]
    fn instances_are_read_as_they_lie() {
        let mut memory = PiecesOfMemory::default();
        let transform: [f32; 12] = std::array::from_fn(|index| index as f32);
        let mut records = written::instance(transform, 0x12_3456, 0xFE, 0x00_0789, 0x9, 0x1_4000_0000);
        records.extend(written::instance(transform, 1, 0, 2, 4, 0));
        memory.put(0x9000, records);
        memory.put(0x100, written::inputs(0, 0, 2, 0, 0x9000));
        let read = instances(&memory, &Inputs::read(&memory, 0x100).unwrap()).unwrap();
        assert_eq!(
            (
                read[0].id,
                read[0].mask,
                read[0].contribution,
                read[0].options,
                read[0].bottom_level
            ),
            (0x12_3456, 0xFE, 0x789, 9, 0x1_4000_0000)
        );
        assert_eq!(read[0].transform[5], 5.0f32.to_bits());
        assert_eq!((read[1].options, read[1].bottom_level), (4, 0));
    }

    #[test]
    fn a_build_call_gives_its_structures_and_where_compacted_sizes_are_wanted() {
        let mut memory = PiecesOfMemory::default();
        let inputs = written::inputs(1, 2, 1, 0, 0x9000);
        let mut descriptions = written::build(0x7000, &inputs, 0, 0x8000, (2, 0x400));
        descriptions.extend(written::build(0, &inputs, 0, 0, (0, 0)));
        descriptions.extend(written::build(0x7100, &inputs, 0x7100, 0x8100, (0, 0)));
        memory.put(0x100, descriptions);
        let mut asked = Vec::new();
        for (answer_at, what) in [(0xA000u64, 0u64), (0xA008, 1)] {
            asked.extend(answer_at.to_le_bytes());
            asked.extend(what.to_le_bytes());
        }
        memory.put(0x400, asked);
        let builds = builds(&memory, 0x100, 3);
        assert_eq!(builds.len(), 2);
        assert_eq!(
            (builds[0].target, builds[0].inputs_address, builds[0].scratch),
            (0x7000, 0x108, 0x8000)
        );
        assert_eq!(builds[0].compacted_size_wanted_at, vec![0xA000]);
        assert_eq!((builds[1].target, builds[1].source), (0x7100, 0x7100));
        assert!(Inputs::read(&memory, builds[1].inputs_address).unwrap().options.may_be_compacted);
    }
}
