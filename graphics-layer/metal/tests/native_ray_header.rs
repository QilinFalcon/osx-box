//! The ray commands and their bounds are written down twice: in `src/ray_words.rs`,
//! `src/ray_structures.rs` and `src/ray_triangles.rs` for the Windows side and in
//! `native/metal4_ray_structures.h` for the native side. They must hold the same numbers. No GPU.
mod header_values;

use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::{Command, ListRecorder};
use graphics_layer_metal::ray_structures::{GeometryTriangles, InstanceRecord, MOST_GEOMETRIES, MOST_INSTANCES, StructureHandle, StructureUsage};
use graphics_layer_metal::ray_triangles::{
    BUFFER_INDEX_OF_INDICES, BUFFER_INDEX_OF_PARAMETERS, BUFFER_INDEX_OF_POSITIONS, BUFFER_INDEX_OF_TRIANGLES, PARAMETERS_BYTE_COUNT,
    THREADS_PER_THREADGROUP, TRIANGLE_BYTE_COUNT,
};
use graphics_layer_metal::ray_words::{MOST_THREADGROUPS_OF_TRIANGLES, RayCommand, Scratch};

const HEADER_TEXT: &str = include_str!("../native/metal4_ray_structures.h");
const FIRST_COMMAND_WORD_INDEX: usize = 2;
const OPERAND_COUNT_SHIFT: u32 = 32;

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

/// The kind of a command and its operands, as they cross.
fn words_of(command: RayCommand, upload_byte_count: usize) -> (u64, Vec<u64>) {
    let mut recorder = ListRecorder::new();
    recorder.upload(upload_byte_count.max(1)).expect("room in the upload bytes");
    recorder.record(Command::Ray(command));
    let words = recorder.finish().words()[FIRST_COMMAND_WORD_INDEX..].to_vec();
    assert_eq!((words[0] >> OPERAND_COUNT_SHIFT) as usize, words.len() - 1);
    (words[0] & u64::from(u32::MAX), words[1..].to_vec())
}

#[test]
fn every_ray_command_has_the_headers_number_and_its_operands_in_the_headers_order() {
    let scratch = Scratch {
        address: GpuAddress(0x51),
        byte_count: 0x52,
    };
    let parameters = graphics_layer_metal::list::UploadOffset(0);
    let cases = [
        (
            "GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES",
            RayCommand::MakeTriangles {
                indices: GpuAddress(1),
                positions: GpuAddress(2),
                triangles: GpuAddress(3),
                parameters,
                threadgroup_count: 5,
            },
            vec![1, 2, 3, 0, 5],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL",
            RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
                first_triangle: 11,
                triangle_count: 12,
                is_opaque: true,
            }),
            vec![11, 12, 1],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_BUILD_BOTTOM_LEVEL",
            RayCommand::BuildBottomLevel {
                structure: StructureHandle(21),
                triangles: GpuAddress(22),
                geometry_count: 23,
                usage: StructureUsage::REFIT,
                scratch,
                refits: true,
            },
            vec![21, 22, 23, 1, 0x51, 0x52, 1],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_BUILD_TOP_LEVEL",
            RayCommand::BuildTopLevel {
                structure: StructureHandle(31),
                records: GpuAddress(64),
                instance_count: GpuAddress(33),
                most_instance_count: 34,
                usage: StructureUsage::PREFER_FAST_INTERSECTION,
                scratch,
            },
            vec![31, 64, 33, 34, 16, 0x51, 0x52],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_STRUCTURE",
            RayCommand::CopyStructure {
                source: StructureHandle(41),
                target: StructureHandle(42),
                compacts: true,
            },
            vec![41, 42, 1],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_WRITE_COMPACTED_SIZE",
            RayCommand::WriteCompactedSize {
                structure: StructureHandle(51),
                at: GpuAddress(52),
            },
            vec![51, 52],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_KEPT_BYTES",
            RayCommand::WriteSizeOfKeptBytes {
                structure: StructureHandle(61),
                at: GpuAddress(62),
            },
            vec![61, 62],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_KEEP_BOTTOM_LEVEL",
            RayCommand::KeepBottomLevel {
                structure: StructureHandle(71),
                bytes: GpuAddress(72),
                byte_count: 73,
            },
            vec![71, 72, 73],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_A_LOAD",
            RayCommand::WriteSizeOfALoad {
                bytes: GpuAddress(81),
                byte_count: 82,
                at: GpuAddress(83),
            },
            vec![81, 82, 83],
        ),
        (
            "GRAPHICS_LAYER_COMMAND_LOAD_BOTTOM_LEVEL",
            RayCommand::LoadBottomLevel {
                structure: StructureHandle(91),
                bytes: GpuAddress(92),
                byte_count: 93,
            },
            vec![91, 92, 93],
        ),
    ];
    for (name, command, operands) in cases {
        assert_eq!(words_of(command, PARAMETERS_BYTE_COUNT), (header_value(name), operands), "{name}");
    }
}

#[test]
fn the_bounds_and_sizes_are_the_headers() {
    assert_eq!(header_value("GRAPHICS_LAYER_RAY_TRIANGLE_BYTE_COUNT"), TRIANGLE_BYTE_COUNT);
    assert_eq!(
        header_value("GRAPHICS_LAYER_RAY_TRIANGLE_PARAMETERS_BYTE_COUNT"),
        PARAMETERS_BYTE_COUNT as u64
    );
    assert_eq!(
        header_value("GRAPHICS_LAYER_RAY_TRIANGLE_THREADS_PER_THREADGROUP"),
        u64::from(THREADS_PER_THREADGROUP)
    );
    assert_eq!(
        header_value("GRAPHICS_LAYER_RAY_MOST_THREADGROUPS_OF_TRIANGLES"),
        u64::from(MOST_THREADGROUPS_OF_TRIANGLES)
    );
    assert_eq!(header_value("GRAPHICS_LAYER_RAY_MOST_GEOMETRIES"), u64::from(MOST_GEOMETRIES));
    assert_eq!(header_value("GRAPHICS_LAYER_RAY_MOST_INSTANCES"), u64::from(MOST_INSTANCES));
    assert_eq!(
        header_value("GRAPHICS_LAYER_RAY_INSTANCE_RECORD_BYTE_COUNT"),
        InstanceRecord::BYTE_COUNT as u64
    );
    assert_eq!(
        header_value("GRAPHICS_LAYER_RAY_INSTANCE_RECORDS_ALIGNMENT_BYTE_COUNT"),
        InstanceRecord::ALIGNMENT_BYTE_COUNT as u64
    );
    for (name, index) in [
        ("GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_INDICES", BUFFER_INDEX_OF_INDICES),
        ("GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_POSITIONS", BUFFER_INDEX_OF_POSITIONS),
        ("GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_TRIANGLES", BUFFER_INDEX_OF_TRIANGLES),
        ("GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_PARAMETERS", BUFFER_INDEX_OF_PARAMETERS),
    ] {
        assert_eq!(header_value(name), u64::from(index));
    }
}
