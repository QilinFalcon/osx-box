//! The commands of a compute list that make ray structures, written as words and read back.
//! `native/metal4_ray_structures.h` holds the same numbers for the native side; a test
//! compares the two files.
//!
//! Reading checks what can be known of one command without the host: no address is empty,
//! counts are within their bounds. Whether a structure exists, and whether a build of a bottom
//! level has its geometries right in front of it, the native side checks. Nothing here can know whether
//! the memory behind an address is there: whoever records these commands has made it resident
//! for the list (`graphics_layer::rays`).

use crate::GpuAddress;
use crate::ray_structures::{GeometryTriangles, MOST_GEOMETRIES, MOST_INSTANCES, StructureHandle, StructureUsage};
use crate::ray_triangles::PARAMETERS_BYTE_COUNT;
use crate::words::{ListError, ListWriter, OperandWords, RawCommand, UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT, UploadOffset};

pub(crate) const KIND_MAKE_TRIANGLES: u64 = 48;
pub(crate) const KIND_BUILD_BOTTOM_LEVEL: u64 = 49;
pub(crate) const KIND_BUILD_TOP_LEVEL: u64 = 50;
pub(crate) const KIND_COPY_STRUCTURE: u64 = 51;
pub(crate) const KIND_WRITE_COMPACTED_SIZE: u64 = 52;
pub(crate) const KIND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL: u64 = 53;
pub(crate) const KIND_WRITE_SIZE_OF_KEPT_BYTES: u64 = 54;
pub(crate) const KIND_KEEP_BOTTOM_LEVEL: u64 = 55;
pub(crate) const KIND_WRITE_SIZE_OF_A_LOAD: u64 = 56;
pub(crate) const KIND_LOAD_BOTTOM_LEVEL: u64 = 57;

/// The threadgroups one dispatch of the triangle kernel may have: 2^24 triangles.
pub const MOST_THREADGROUPS_OF_TRIANGLES: u32 = 1 << 18;

/// Memory a build may use and leave in any state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Scratch {
    pub address: GpuAddress,
    pub byte_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RayCommand {
    /// A dispatch of the triangle kernel (`crate::ray_triangles`): `parameters` are its
    /// eighty bytes in the list's upload bytes. A geometry without indices names its
    /// positions as indices too; the kernel then reads none.
    MakeTriangles {
        indices: GpuAddress,
        positions: GpuAddress,
        triangles: GpuAddress,
        parameters: UploadOffset,
        threadgroup_count: u32,
    },
    /// One geometry of the bottom level the next build makes: a build takes the geometries
    /// recorded since the build before it, in their order.
    GeometryOfTheNextBottomLevel(GeometryTriangles),
    /// Builds `structure` from the `geometry_count` geometries recorded in front of it, of the
    /// triangles at `triangles`. With `refits` the structure stands built from geometries of
    /// the same counts and is fitted to where their triangles are now.
    BuildBottomLevel {
        structure: StructureHandle,
        triangles: GpuAddress,
        geometry_count: u32,
        usage: StructureUsage,
        scratch: Scratch,
        refits: bool,
    },
    /// Builds `structure` from the instance records at `records`, as many as the dword at
    /// `instance_count` says when the build runs, `most_instance_count` at most.
    BuildTopLevel {
        structure: StructureHandle,
        records: GpuAddress,
        instance_count: GpuAddress,
        most_instance_count: u32,
        usage: StructureUsage,
        scratch: Scratch,
    },
    CopyStructure {
        source: StructureHandle,
        target: StructureHandle,
        /// The target need only be as large as the source's compacted size.
        compacts: bool,
    },
    /// Eight bytes at `at`: the size `structure` can be compacted to.
    WriteCompactedSize { structure: StructureHandle, at: GpuAddress },
    /// Eight bytes at `at`: how many bytes `KeepBottomLevel` writes for the bottom level `structure`.
    /// This and the three below are calls of the driver that no header names: recorded only where the
    /// device was asked and has them (`StructureMaker::keeps_structures`).
    WriteSizeOfKeptBytes { structure: StructureHandle, at: GpuAddress },
    /// Writes the bottom level `structure` out as `byte_count` bytes at `bytes`, the count
    /// `WriteSizeOfKeptBytes` said. The bytes name no address: `LoadBottomLevel` makes the same bottom
    /// level of them in any structure.
    KeepBottomLevel {
        structure: StructureHandle,
        bytes: GpuAddress,
        byte_count: u64,
    },
    /// Eight bytes at `at`: the size of the structure a load of the kept bytes at `bytes` takes.
    WriteSizeOfALoad {
        bytes: GpuAddress,
        byte_count: u64,
        at: GpuAddress,
    },
    /// Makes `structure` the bottom level the kept bytes at `bytes` are of, in place of a build. The
    /// structure has at least the size `WriteSizeOfALoad` said.
    LoadBottomLevel {
        structure: StructureHandle,
        bytes: GpuAddress,
        byte_count: u64,
    },
}

fn scratch_words(scratch: Scratch) -> [u64; 2] {
    [scratch.address.0, scratch.byte_count]
}

pub(crate) fn write_ray_command(writer: &mut ListWriter, command: RayCommand) -> OperandWords {
    match command {
        RayCommand::MakeTriangles {
            indices,
            positions,
            triangles,
            parameters,
            threadgroup_count,
        } => writer.push_command(
            KIND_MAKE_TRIANGLES,
            &[
                indices.0,
                positions.0,
                triangles.0,
                u64::from(parameters.0),
                u64::from(threadgroup_count),
            ],
        ),
        RayCommand::GeometryOfTheNextBottomLevel(geometry) => writer.push_command(
            KIND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL,
            &[
                u64::from(geometry.first_triangle),
                u64::from(geometry.triangle_count),
                u64::from(geometry.is_opaque),
            ],
        ),
        RayCommand::BuildBottomLevel {
            structure,
            triangles,
            geometry_count,
            usage,
            scratch,
            refits,
        } => {
            let [scratch_address, scratch_byte_count] = scratch_words(scratch);
            writer.push_command(
                KIND_BUILD_BOTTOM_LEVEL,
                &[
                    structure.0,
                    triangles.0,
                    u64::from(geometry_count),
                    usage.bits(),
                    scratch_address,
                    scratch_byte_count,
                    u64::from(refits),
                ],
            )
        }
        RayCommand::BuildTopLevel {
            structure,
            records,
            instance_count,
            most_instance_count,
            usage,
            scratch,
        } => {
            let [scratch_address, scratch_byte_count] = scratch_words(scratch);
            writer.push_command(
                KIND_BUILD_TOP_LEVEL,
                &[
                    structure.0,
                    records.0,
                    instance_count.0,
                    u64::from(most_instance_count),
                    usage.bits(),
                    scratch_address,
                    scratch_byte_count,
                ],
            )
        }
        RayCommand::CopyStructure { source, target, compacts } => {
            writer.push_command(KIND_COPY_STRUCTURE, &[source.0, target.0, u64::from(compacts)])
        }
        RayCommand::WriteCompactedSize { structure, at } => writer.push_command(KIND_WRITE_COMPACTED_SIZE, &[structure.0, at.0]),
        RayCommand::WriteSizeOfKeptBytes { structure, at } => writer.push_command(KIND_WRITE_SIZE_OF_KEPT_BYTES, &[structure.0, at.0]),
        RayCommand::KeepBottomLevel {
            structure,
            bytes,
            byte_count,
        } => writer.push_command(KIND_KEEP_BOTTOM_LEVEL, &[structure.0, bytes.0, byte_count]),
        RayCommand::WriteSizeOfALoad { bytes, byte_count, at } => {
            writer.push_command(KIND_WRITE_SIZE_OF_A_LOAD, &[bytes.0, byte_count, at.0])
        }
        RayCommand::LoadBottomLevel {
            structure,
            bytes,
            byte_count,
        } => writer.push_command(KIND_LOAD_BOTTOM_LEVEL, &[structure.0, bytes.0, byte_count]),
    }
}

/// Nothing for a command that is none of this file's.
pub(crate) fn read_ray_command(raw: &RawCommand, upload_byte_count: usize) -> Option<Result<RayCommand, ListError>> {
    let bad_operand = raw.bad_operand();
    let address = |word: &u64| if *word == 0 { Err(bad_operand) } else { Ok(GpuAddress(*word)) };
    let usage = |word: &u64| StructureUsage::from_bits(*word).ok_or(bad_operand);
    let scratch = |address_word: &u64, byte_count: &u64| {
        if *byte_count == 0 {
            return Err(bad_operand);
        }
        Ok(Scratch {
            address: address(address_word)?,
            byte_count: *byte_count,
        })
    };
    let some_bytes = |word: &u64| if *word == 0 { Err(bad_operand) } else { Ok(*word) };
    let count_within = |word: &u64, most: u32| raw.count(*word).ok().filter(|count| (1..=most).contains(count)).ok_or(bad_operand);
    let command = match (raw.kind, raw.operands) {
        (KIND_MAKE_TRIANGLES, [indices, positions, triangles, parameters, threadgroup_count]) => (|| {
            Ok(RayCommand::MakeTriangles {
                indices: address(indices)?,
                positions: address(positions)?,
                triangles: address(triangles)?,
                parameters: raw.upload_piece(
                    *parameters,
                    PARAMETERS_BYTE_COUNT,
                    UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT,
                    upload_byte_count,
                )?,
                threadgroup_count: count_within(threadgroup_count, MOST_THREADGROUPS_OF_TRIANGLES)?,
            })
        })(),
        (KIND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL, [first_triangle, triangle_count, is_opaque]) => (|| {
            Ok(RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
                first_triangle: raw.count(*first_triangle)?,
                triangle_count: raw.count(*triangle_count).ok().filter(|count| *count != 0).ok_or(bad_operand)?,
                is_opaque: raw.flag(*is_opaque)?,
            }))
        })(),
        (
            KIND_BUILD_BOTTOM_LEVEL,
            [
                structure,
                triangles,
                geometry_count,
                usage_bits,
                scratch_address,
                scratch_byte_count,
                refits,
            ],
        ) => (|| {
            Ok(RayCommand::BuildBottomLevel {
                structure: StructureHandle(*structure),
                triangles: address(triangles)?,
                geometry_count: count_within(geometry_count, MOST_GEOMETRIES)?,
                usage: usage(usage_bits)?,
                scratch: scratch(scratch_address, scratch_byte_count)?,
                refits: raw.flag(*refits)?,
            })
        })(),
        (
            KIND_BUILD_TOP_LEVEL,
            [
                structure,
                records,
                instance_count,
                most_instance_count,
                usage_bits,
                scratch_address,
                scratch_byte_count,
            ],
        ) => (|| {
            Ok(RayCommand::BuildTopLevel {
                structure: StructureHandle(*structure),
                records: address(records)
                    .ok()
                    .filter(|records| records.0.is_multiple_of(64))
                    .ok_or(bad_operand)?,
                instance_count: address(instance_count)?,
                most_instance_count: count_within(most_instance_count, MOST_INSTANCES)?,
                usage: usage(usage_bits)?,
                scratch: scratch(scratch_address, scratch_byte_count)?,
            })
        })(),
        (KIND_COPY_STRUCTURE, [source, target, compacts]) if source != target => (|| {
            Ok(RayCommand::CopyStructure {
                source: StructureHandle(*source),
                target: StructureHandle(*target),
                compacts: raw.flag(*compacts)?,
            })
        })(),
        (KIND_COPY_STRUCTURE, [_, _, _]) => Err(bad_operand),
        (KIND_WRITE_COMPACTED_SIZE, [structure, at]) => (|| {
            Ok(RayCommand::WriteCompactedSize {
                structure: StructureHandle(*structure),
                at: address(at)?,
            })
        })(),
        (KIND_WRITE_SIZE_OF_KEPT_BYTES, [structure, at]) => (|| {
            Ok(RayCommand::WriteSizeOfKeptBytes {
                structure: StructureHandle(*structure),
                at: address(at)?,
            })
        })(),
        (KIND_KEEP_BOTTOM_LEVEL, [structure, bytes, byte_count]) => (|| {
            Ok(RayCommand::KeepBottomLevel {
                structure: StructureHandle(*structure),
                bytes: address(bytes)?,
                byte_count: some_bytes(byte_count)?,
            })
        })(),
        (KIND_WRITE_SIZE_OF_A_LOAD, [bytes, byte_count, at]) => (|| {
            Ok(RayCommand::WriteSizeOfALoad {
                bytes: address(bytes)?,
                byte_count: some_bytes(byte_count)?,
                at: address(at)?,
            })
        })(),
        (KIND_LOAD_BOTTOM_LEVEL, [structure, bytes, byte_count]) => (|| {
            Ok(RayCommand::LoadBottomLevel {
                structure: StructureHandle(*structure),
                bytes: address(bytes)?,
                byte_count: some_bytes(byte_count)?,
            })
        })(),
        (
            KIND_MAKE_TRIANGLES
            | KIND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL
            | KIND_BUILD_BOTTOM_LEVEL
            | KIND_BUILD_TOP_LEVEL
            | KIND_COPY_STRUCTURE
            | KIND_WRITE_COMPACTED_SIZE
            | KIND_WRITE_SIZE_OF_KEPT_BYTES
            | KIND_KEEP_BOTTOM_LEVEL
            | KIND_WRITE_SIZE_OF_A_LOAD
            | KIND_LOAD_BOTTOM_LEVEL,
            _,
        ) => Err(raw.wrong_operand_count()),
        _ => return None,
    };
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::{Command, ListRecorder, read_list};

    fn scratch() -> Scratch {
        Scratch {
            address: GpuAddress(0x9000),
            byte_count: 4096,
        }
    }

    fn recorded(make: impl FnOnce(UploadOffset) -> Vec<RayCommand>) -> (Vec<RayCommand>, Result<Vec<Command>, ListError>) {
        let mut recorder = ListRecorder::new();
        let parameters = recorder.upload(PARAMETERS_BYTE_COUNT).unwrap().1;
        let commands = make(parameters);
        for command in &commands {
            recorder.record(Command::Ray(*command));
        }
        let list = recorder.finish();
        (commands, read_list(list.words(), list.upload_bytes().len()))
    }

    #[test]
    fn every_ray_command_reads_back_as_it_was_recorded() {
        let (commands, read) = recorded(|parameters| {
            vec![
                RayCommand::MakeTriangles {
                    indices: GpuAddress(0x1000),
                    positions: GpuAddress(0x2000),
                    triangles: GpuAddress(0x3000),
                    parameters,
                    threadgroup_count: 7,
                },
                RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
                    first_triangle: 0,
                    triangle_count: 400,
                    is_opaque: true,
                }),
                RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
                    first_triangle: 400,
                    triangle_count: 1,
                    is_opaque: false,
                }),
                RayCommand::BuildBottomLevel {
                    structure: StructureHandle(5),
                    triangles: GpuAddress(0x3000),
                    geometry_count: 2,
                    usage: StructureUsage::REFIT,
                    scratch: scratch(),
                    refits: true,
                },
                RayCommand::BuildTopLevel {
                    structure: StructureHandle(6),
                    records: GpuAddress(0x4000),
                    instance_count: GpuAddress(0x3F40),
                    most_instance_count: 4342,
                    usage: StructureUsage::PREFER_FAST_BUILD,
                    scratch: scratch(),
                },
                RayCommand::CopyStructure {
                    source: StructureHandle(5),
                    target: StructureHandle(8),
                    compacts: true,
                },
                RayCommand::WriteCompactedSize {
                    structure: StructureHandle(5),
                    at: GpuAddress(0x5000),
                },
                RayCommand::WriteSizeOfKeptBytes {
                    structure: StructureHandle(5),
                    at: GpuAddress(0x5008),
                },
                RayCommand::KeepBottomLevel {
                    structure: StructureHandle(5),
                    bytes: GpuAddress(0x6000),
                    byte_count: 700,
                },
                RayCommand::WriteSizeOfALoad {
                    bytes: GpuAddress(0x6000),
                    byte_count: 700,
                    at: GpuAddress(0x62C0),
                },
                RayCommand::LoadBottomLevel {
                    structure: StructureHandle(9),
                    bytes: GpuAddress(0x6000),
                    byte_count: 700,
                },
            ]
        });
        assert_eq!(read, Ok(commands.into_iter().map(Command::Ray).collect()));
    }

    fn is_refused(command: impl FnOnce(UploadOffset) -> RayCommand) -> bool {
        matches!(
            recorded(|parameters| vec![command(parameters)]).1,
            Err(ListError::BadOperand { .. })
        )
    }

    #[test]
    fn an_empty_address_is_refused_wherever_it_stands() {
        assert!(is_refused(|parameters| RayCommand::MakeTriangles {
            indices: GpuAddress(0x1000),
            positions: GpuAddress::NONE,
            triangles: GpuAddress(0x3000),
            parameters,
            threadgroup_count: 1,
        }));
        assert!(is_refused(|_| RayCommand::WriteCompactedSize {
            structure: StructureHandle(1),
            at: GpuAddress::NONE
        }));
        assert!(is_refused(|_| RayCommand::LoadBottomLevel {
            structure: StructureHandle(1),
            bytes: GpuAddress::NONE,
            byte_count: 700,
        }));
        assert!(is_refused(|_| RayCommand::KeepBottomLevel {
            structure: StructureHandle(1),
            bytes: GpuAddress(0x6000),
            byte_count: 0,
        }));
        assert!(is_refused(|_| RayCommand::WriteSizeOfALoad {
            bytes: GpuAddress(0x6000),
            byte_count: 700,
            at: GpuAddress::NONE,
        }));
        assert!(is_refused(|_| RayCommand::BuildBottomLevel {
            structure: StructureHandle(1),
            triangles: GpuAddress(0x3000),
            geometry_count: 2,
            usage: StructureUsage::NONE,
            scratch: Scratch {
                address: GpuAddress::NONE,
                byte_count: 64
            },
            refits: false,
        }));
    }

    #[test]
    fn counts_beyond_their_bounds_are_refused() {
        assert!(is_refused(|parameters| RayCommand::MakeTriangles {
            indices: GpuAddress(0x1000),
            positions: GpuAddress(0x1000),
            triangles: GpuAddress(0x3000),
            parameters,
            threadgroup_count: MOST_THREADGROUPS_OF_TRIANGLES + 1,
        }));
        assert!(is_refused(|_| RayCommand::BuildBottomLevel {
            structure: StructureHandle(1),
            triangles: GpuAddress(0x3000),
            geometry_count: MOST_GEOMETRIES + 1,
            usage: StructureUsage::NONE,
            scratch: scratch(),
            refits: false,
        }));
        assert!(is_refused(|_| RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
            first_triangle: 0,
            triangle_count: 0,
            is_opaque: true
        })));
        let top = |records: u64, most_instance_count: u32, scratch: Scratch| RayCommand::BuildTopLevel {
            structure: StructureHandle(1),
            records: GpuAddress(records),
            instance_count: GpuAddress(0x40),
            most_instance_count,
            usage: StructureUsage::NONE,
            scratch,
        };
        assert!(is_refused(|_| top(0x4000, MOST_INSTANCES + 1, scratch())));
        assert!(is_refused(|_| top(0x4010, 1, scratch())), "records off Metal's alignment");
        assert!(is_refused(|_| top(
            0x4000,
            1,
            Scratch {
                address: GpuAddress(0x9000),
                byte_count: 0
            }
        )));
        assert!(is_refused(|_| RayCommand::CopyStructure {
            source: StructureHandle(3),
            target: StructureHandle(3),
            compacts: false
        }));
    }
}
