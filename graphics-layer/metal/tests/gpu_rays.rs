//! Ray structures made on the GPU through the native encoder, with a host made for the test:
//! triangles from the console's two forms held against the same work on the CPU, a bottom and
//! a top level built from them, traced, compacted, traced again, refitted, traced again.
//!
//! Short and bounded on purpose: one process, one test that runs its cases one after the
//! other, a memory cap, at most eight rays and seven triangles, and a stop at the first GPU
//! error or timeout.
//!   cargo test --offline --features gpu-tests --test gpu_rays
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

// Shared with the tests of dispatches and passes, which use more of it.
#[allow(dead_code)]
mod gpu_host;

use gpu_host::{SeamsTestList, SeamsTestRun, SharedBuffer, TIMEOUT_MILLISECONDS, TestHost, compute_pipeline};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Barrier, BarrierScope, Command, ListRecorder, PipelineHandle};
use graphics_layer_metal::ray_structures::{
    GeometryTriangles, HEADER_BYTE_COUNT, InstanceRecord, MadeStructure, StructureHandle, StructureShape, StructureSizes, StructureUsage,
    write_header,
};
use graphics_layer_metal::ray_triangles::{
    IndexForm, NO_TRANSFORM, PositionForm, TRIANGLE_BYTE_COUNT, Transform, TriangleSource, triangles_on_the_cpu, written,
};
use graphics_layer_metal::ray_words::{RayCommand, Scratch};
use graphics_layer_metal::stages::{Stages, Visibility};
use std::ffi::c_void;

const LIST_UNKNOWN_STRUCTURE: u32 = 40;
const LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD: u32 = 42;
const RAY_COUNT: usize = 5;
const WORDS_OF_A_HIT: usize = 6;
const MOST_INSTANCES: u32 = 64;
const COUNT_AT: usize = 64;
const CONTRIBUTIONS_AT: usize = 128;
const RECORDS_AT: usize = 192;
const NOISE: u32 = 0xA5A5_A5A5;

/// Shoots the rays at the top level a header names, as a translated program finds it: the
/// structure's resource id and the address of one dword an instance.
const TRACE_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;
using namespace raytracing;
struct Header { instance_acceleration_structure top; device const uint *contributions; };
struct Arguments { device const float *rays; device uint *hits; uint ray_count; };
kernel void trace(constant Header &header [[buffer(0)]], constant Arguments &arguments [[buffer(2)]],
                  uint index [[thread_position_in_grid]]) {
    if (index >= arguments.ray_count) { return; }
    ray r;
    r.origin = float3(arguments.rays[6 * index], arguments.rays[6 * index + 1], arguments.rays[6 * index + 2]);
    r.direction = float3(arguments.rays[6 * index + 3], arguments.rays[6 * index + 4], arguments.rays[6 * index + 5]);
    r.min_distance = 0.0f;
    r.max_distance = 1000.0f;
    intersector<triangle_data, instancing> tracer;
    auto hit = tracer.intersect(r, header.top, 0xFF);
    bool met = hit.type == intersection_type::triangle;
    device uint *out = arguments.hits + 6 * index;
    out[0] = met ? 1 : 0;
    out[1] = met ? hit.instance_id : 0;
    out[2] = met ? hit.user_instance_id : 0;
    out[3] = met ? hit.geometry_id : 0;
    out[4] = met ? hit.primitive_id : 0;
    out[5] = met ? header.contributions[hit.instance_id] : 0;
}
"#;

unsafe extern "C" {
    fn graphics_layer_test_host_run_compute_list(host: *mut c_void, list: SeamsTestList, timeout_milliseconds: u32) -> SeamsTestRun;
    fn graphics_layer_test_host_builds_ray_structures(host: *mut c_void) -> bool;
    fn graphics_layer_test_host_ray_structure_sizes(host: *mut c_void, words: *const u64, word_count: usize, sizes: *mut u64) -> bool;
    fn graphics_layer_test_host_ray_structure(host: *mut c_void, byte_count: u64, resource_id: *mut u64) -> u64;
}

fn sizes_of(host: &TestHost, shape: &StructureShape) -> StructureSizes {
    assert!(shape.is_within_bounds());
    let words = shape.to_words();
    let mut sizes = [0u64; 3];
    // SAFETY: a live host, the words of the shape and room for three sizes.
    let answered = unsafe { graphics_layer_test_host_ray_structure_sizes(host.native(), words.as_ptr(), words.len(), sizes.as_mut_ptr()) };
    assert!(answered, "the device gave no sizes for {shape:?}");
    StructureSizes {
        structure_byte_count: sizes[0],
        build_scratch_byte_count: sizes[1],
        refit_scratch_byte_count: sizes[2],
    }
}

fn structure(host: &TestHost, byte_count: u64) -> MadeStructure {
    let mut resource_id = 0;
    // SAFETY: a live host and a place for the id.
    let handle = unsafe { graphics_layer_test_host_ray_structure(host.native(), byte_count, &mut resource_id) };
    assert_ne!(handle, 0, "no structure of {byte_count} bytes inside the memory cap");
    MadeStructure {
        handle: StructureHandle(handle),
        resource_id,
    }
}

fn run(host: &TestHost, commands: impl FnOnce(&mut ListRecorder)) -> SeamsTestRun {
    let mut recorder = ListRecorder::new();
    commands(&mut recorder);
    let list = recorder.finish();
    // SAFETY: a live host; the list outlives the call, which returns when the GPU is done or
    // the time is over.
    unsafe { graphics_layer_test_host_run_compute_list(host.native(), SeamsTestList::crossing(&list), TIMEOUT_MILLISECONDS) }
}

fn barrier(after_stages: Stages, before_stages: Stages) -> Command {
    Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToEncoder,
        after_stages,
        before_stages,
        visibility: Visibility::Device,
    })
}

fn put(buffer: &mut SharedBuffer, at: usize, bytes: &[u8]) {
    buffer.numbers::<u8>()[at..at + bytes.len()].copy_from_slice(bytes);
}

fn translated(x: f32, y: f32, z: f32) -> Transform {
    let mut transform = NO_TRANSFORM;
    transform[3] = x.to_bits();
    transform[7] = y.to_bits();
    transform[11] = z.to_bits();
    transform
}

/// A quad in the console's two forms at z = 5, from (`left`, 0) to (`left` + 4, 4).
fn quad_positions(left: f32) -> Vec<u8> {
    let corner = |x: u32, y: u32| [x * 256, y * 256, 80];
    written::quantised_positions(
        [left, 0.0, 0.0],
        2,
        [1.0 / 256.0, 1.0 / 256.0, 1.0 / 16.0],
        &[corner(0, 0), corner(4, 0), corner(4, 4), corner(0, 4)],
        4,
        NOISE,
    )
}

struct Scene {
    host: TestHost,
    packed_indices: SharedBuffer,
    quad: SharedBuffer,
    triangle: SharedBuffer,
    /// The triangles of the bottom level: the quad's two, then the triangle's one.
    pool: SharedBuffer,
    scratch: SharedBuffer,
    top: SharedBuffer,
    compacted_size: SharedBuffer,
    rays: SharedBuffer,
    hits: SharedBuffer,
    arguments: SharedBuffer,
    trace: PipelineHandle,
}

impl Scene {
    fn sources(&self) -> [(TriangleSource, GpuAddress, GpuAddress); 2] {
        let quad = TriangleSource {
            triangle_count: 2,
            index_form: IndexForm::Packed,
            swaps_first_and_last_corner: true,
            vertex_count: 4,
            index_dword_count: (self.packed_indices.byte_count / 4) as u32,
            position_form: PositionForm::Quantised,
            stride_dword_count: 4,
            position_dword_count: (self.quad.byte_count / 4) as u32,
            transform: NO_TRANSFORM,
        };
        let triangle = TriangleSource {
            triangle_count: 1,
            index_form: IndexForm::None,
            swaps_first_and_last_corner: false,
            vertex_count: 3,
            index_dword_count: 0,
            position_form: PositionForm::Float3,
            stride_dword_count: 3,
            position_dword_count: 9,
            transform: translated(0.0, 0.0, 1.0),
        };
        [
            (quad, self.packed_indices.gpu_address, self.quad.gpu_address),
            (triangle, self.triangle.gpu_address, self.triangle.gpu_address),
        ]
    }

    fn record_triangles(&self, recorder: &mut ListRecorder) {
        let mut first_triangle = 0;
        for (source, indices, positions) in self.sources() {
            let (bytes, parameters) = recorder.upload(source.to_bytes().len()).expect("room in the upload bytes");
            bytes[..source.to_bytes().len()].copy_from_slice(&source.to_bytes());
            recorder.record(Command::Ray(RayCommand::MakeTriangles {
                indices,
                positions,
                triangles: self.pool.gpu_address.offset_by(first_triangle * TRIANGLE_BYTE_COUNT),
                parameters,
                threadgroup_count: source.threadgroup_count(),
            }));
            first_triangle += u64::from(source.triangle_count);
        }
    }

    fn expected_triangles(&mut self) -> Vec<f32> {
        let sources = self.sources();
        let mut expected = triangles_on_the_cpu(&sources[0].0, self.packed_indices.numbers::<u8>(), self.quad.numbers::<u8>());
        expected.extend(triangles_on_the_cpu(&sources[1].0, &[], self.triangle.numbers::<u8>()));
        expected
    }

    /// The top level's buffer: the header, the count, the contributions, the records. Three
    /// instances: the bottom level, one that names nothing built (the stand-in, a mask no ray
    /// has), the bottom level again a hundred to the right.
    fn write_top(&mut self, top: MadeStructure, bottom: MadeStructure, stand_in: MadeStructure) {
        let contributions = self.top.gpu_address.offset_by(CONTRIBUTIONS_AT as u64);
        let mut header = [0; HEADER_BYTE_COUNT];
        write_header(&mut header, top.resource_id, contributions);
        put(&mut self.top, 0, &header);
        put(&mut self.top, COUNT_AT, &3u32.to_le_bytes());
        let instances = [
            (NO_TRANSFORM, 0xFF, 0x111, bottom.resource_id, 7u32),
            (NO_TRANSFORM, 0, 0x999, stand_in.resource_id, 8),
            (translated(100.0, 0.0, 0.0), 0xFF, 0x222, bottom.resource_id, 9),
        ];
        for (index, (transform, mask, user_id, bottom_level_resource_id, contribution)) in instances.into_iter().enumerate() {
            put(&mut self.top, CONTRIBUTIONS_AT + 4 * index, &contribution.to_le_bytes());
            let mut record = [0; InstanceRecord::BYTE_COUNT];
            InstanceRecord {
                transform,
                options: 1,
                mask,
                user_id,
                bottom_level_resource_id,
            }
            .write_to(&mut record);
            put(&mut self.top, RECORDS_AT + InstanceRecord::BYTE_COUNT * index, &record);
        }
    }

    fn build_top(&self, top: MadeStructure, scratch_byte_count: u64) -> Command {
        Command::Ray(RayCommand::BuildTopLevel {
            structure: top.handle,
            records: self.top.gpu_address.offset_by(RECORDS_AT as u64),
            instance_count: self.top.gpu_address.offset_by(COUNT_AT as u64),
            most_instance_count: MOST_INSTANCES,
            usage: StructureUsage::NONE,
            scratch: Scratch {
                address: self.scratch.gpu_address,
                byte_count: scratch_byte_count,
            },
        })
    }

    /// Shoots the rays and gives, for each, what it met.
    fn traced(&mut self) -> Vec<[u32; WORDS_OF_A_HIT]> {
        self.hits.numbers::<u32>().fill(0xDEAD);
        let ran = run(&self.host, |recorder| {
            recorder.record(Command::SetComputePipeline(self.trace));
            recorder.record(Command::SetArgumentAddress {
                index: ArgumentTableIndex::ResourceHeap,
                address: self.top.gpu_address,
            });
            recorder.record(Command::SetArgumentAddress {
                index: ArgumentTableIndex::ArgumentBuffer,
                address: self.arguments.gpu_address,
            });
            recorder.record(Command::Dispatch {
                threadgroup_counts: [1, 1, 1],
                threads_per_threadgroup: [8, 1, 1],
            });
        });
        ran.assert_ran_to_the_end();
        self.hits.numbers::<u32>()[..RAY_COUNT * WORDS_OF_A_HIT]
            .as_chunks::<WORDS_OF_A_HIT>()
            .0
            .to_vec()
    }
}

const MISS: [u32; WORDS_OF_A_HIT] = [0; WORDS_OF_A_HIT];

#[test]
fn triangles_are_made_and_structures_built_traced_compacted_and_refitted() {
    let host = TestHost::new();
    // SAFETY: a live host.
    assert!(
        unsafe { graphics_layer_test_host_builds_ray_structures(host.native()) },
        "this Mac's device builds no ray structures"
    );

    let bottom_usage = StructureUsage::REFIT;
    let bottom_sizes = sizes_of(
        &host,
        &StructureShape::Bottom {
            usage: bottom_usage,
            triangle_counts: vec![2, 1],
        },
    );
    let stand_in_sizes = sizes_of(
        &host,
        &StructureShape::Bottom {
            usage: StructureUsage::NONE,
            triangle_counts: vec![1],
        },
    );
    let top_sizes = sizes_of(
        &host,
        &StructureShape::Top {
            usage: StructureUsage::NONE,
            most_instance_count: MOST_INSTANCES,
        },
    );
    let bottom_scratch = bottom_sizes
        .build_scratch_byte_count
        .max(bottom_sizes.refit_scratch_byte_count)
        .next_multiple_of(256);
    let stand_in_scratch = stand_in_sizes.build_scratch_byte_count.next_multiple_of(256);
    let scratch_byte_count = (bottom_scratch + stand_in_scratch).max(top_sizes.build_scratch_byte_count).max(256);

    let packed = written::packed_indices(&[0], &[(0, [0, 1, 2]), (0, [0, 2, 3])], &[0, 1, 2, 3], NOISE);
    let quad = quad_positions(0.0);
    let buffer = |byte_count: usize| {
        host.buffer(byte_count)
            .unwrap_or_else(|| panic!("no buffer of {byte_count} bytes inside the memory cap"))
    };
    let mut scene = Scene {
        packed_indices: buffer(packed.len()),
        quad: buffer(quad.len()),
        triangle: buffer(36),
        // One triangle more than the bottom level has: the stand-in's, which stays zeros.
        pool: buffer(4 * TRIANGLE_BYTE_COUNT as usize),
        scratch: buffer(scratch_byte_count as usize),
        top: buffer(RECORDS_AT + InstanceRecord::BYTE_COUNT * MOST_INSTANCES as usize),
        compacted_size: buffer(8),
        rays: buffer(RAY_COUNT * 6 * 4),
        hits: buffer(8 * WORDS_OF_A_HIT * 4),
        arguments: buffer(24),
        trace: compute_pipeline(&host, TRACE_SOURCE, "trace"),
        host,
    };
    put(&mut scene.packed_indices, 0, &packed);
    put(&mut scene.quad, 0, &quad);
    scene
        .triangle
        .numbers::<f32>()
        .copy_from_slice(&[0.0, 100.0, 5.0, 4.0, 100.0, 5.0, 0.0, 104.0, 5.0]);
    // Rays along z: into the quad, into the quad a hundred to the right, into the triangle,
    // into nothing, and where the quad will be once it has moved by twenty.
    let origins = [[3.0, 1.0], [103.0, 1.0], [1.0, 101.0], [50.0, 50.0], [23.0, 1.0]];
    for (index, [x, y]) in origins.into_iter().enumerate() {
        scene.rays.numbers::<f32>()[6 * index..6 * index + 6].copy_from_slice(&[x, y, 0.0, 0.0, 0.0, 1.0]);
    }
    let (rays, hits) = (scene.rays.gpu_address.0, scene.hits.gpu_address.0);
    put(&mut scene.arguments, 0, &rays.to_le_bytes());
    put(&mut scene.arguments, 8, &hits.to_le_bytes());
    put(&mut scene.arguments, 16, &(RAY_COUNT as u32).to_le_bytes());

    // 1. The kernel against the same work on the CPU, bit for bit, and nothing past its end.
    scene.pool.numbers::<u32>().fill(NOISE);
    run(&scene.host, |recorder| scene.record_triangles(recorder)).assert_ran_to_the_end();
    let expected = scene.expected_triangles();
    assert_eq!(
        expected[..3],
        [4.0, 4.0, 5.0],
        "the first corner is the last where corners change places"
    );
    let made: Vec<u32> = scene.pool.numbers::<u32>()[..27].to_vec();
    assert_eq!(made, expected.iter().map(|value| value.to_bits()).collect::<Vec<_>>());
    assert!(
        scene.pool.numbers::<u32>()[27..].iter().all(|word| *word == NOISE),
        "the kernel wrote past its triangles"
    );
    scene.pool.numbers::<u32>()[27..].fill(0);

    // 2. A list the native side refuses is not sent: a structure nobody made, and a build
    // without its geometries in front of it.
    let build_bottom =
        |structure: StructureHandle, triangles: GpuAddress, geometry_count: u32, scratch: Scratch, refits: bool, usage: StructureUsage| {
            Command::Ray(RayCommand::BuildBottomLevel {
                structure,
                triangles,
                geometry_count,
                usage,
                scratch,
                refits,
            })
        };
    let geometries = [
        GeometryTriangles {
            first_triangle: 0,
            triangle_count: 2,
            is_opaque: true,
        },
        GeometryTriangles {
            first_triangle: 2,
            triangle_count: 1,
            is_opaque: true,
        },
    ];
    let pool = scene.pool.gpu_address;
    let scratch_for_bottom = Scratch {
        address: scene.scratch.gpu_address,
        byte_count: bottom_scratch,
    };
    let scratch_for_stand_in = Scratch {
        address: scene.scratch.gpu_address.offset_by(bottom_scratch),
        byte_count: stand_in_scratch,
    };
    let refused = run(&scene.host, |recorder| {
        recorder.record(Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(geometries[0])));
        recorder.record(build_bottom(StructureHandle(99), pool, 1, scratch_for_bottom, false, bottom_usage));
    });
    assert_eq!((refused.list_status, refused.sent_to_the_gpu), (LIST_UNKNOWN_STRUCTURE, false));

    let bottom = structure(&scene.host, bottom_sizes.structure_byte_count);
    let stand_in = structure(&scene.host, stand_in_sizes.structure_byte_count);
    let top = structure(&scene.host, top_sizes.structure_byte_count);
    let refused = run(&scene.host, |recorder| {
        recorder.record(Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(geometries[0])));
        recorder.record(build_bottom(bottom.handle, pool, 2, scratch_for_bottom, false, bottom_usage));
    });
    assert_eq!(
        (refused.list_status, refused.sent_to_the_gpu),
        (LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD, false)
    );

    // 3. Bottom level, stand-in and top level in one list, and the size the bottom level
    // could be compacted to.
    scene.write_top(top, bottom, stand_in);
    let acceleration = Stages::ACCELERATION_STRUCTURE;
    run(&scene.host, |recorder| {
        for geometry in geometries {
            recorder.record(Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(geometry)));
        }
        recorder.record(build_bottom(bottom.handle, pool, 2, scratch_for_bottom, false, bottom_usage));
        recorder.record(Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
            first_triangle: 0,
            triangle_count: 1,
            is_opaque: true,
        })));
        recorder.record(build_bottom(
            stand_in.handle,
            pool.offset_by(3 * TRIANGLE_BYTE_COUNT),
            1,
            scratch_for_stand_in,
            false,
            StructureUsage::NONE,
        ));
        recorder.record(barrier(acceleration, acceleration));
        recorder.record(scene.build_top(top, top_sizes.build_scratch_byte_count));
        recorder.record(Command::Ray(RayCommand::WriteCompactedSize {
            structure: bottom.handle,
            at: scene.compacted_size.gpu_address,
        }));
    })
    .assert_ran_to_the_end();
    let compacted_byte_count = u64::from_le_bytes(scene.compacted_size.numbers::<u8>()[..8].try_into().unwrap());
    assert!(
        (1..=bottom_sizes.structure_byte_count).contains(&compacted_byte_count),
        "a compacted size of {compacted_byte_count}"
    );

    // 4. Traced as a translated program does: instance, the id the game gave it, geometry,
    // triangle, and the contribution found through the header.
    let quad_met = [1, 0, 0x111, 0, 0, 7];
    let triangle_met = [1, 0, 0x111, 1, 0, 7];
    let before = [quad_met, [1, 2, 0x222, 0, 0, 9], triangle_met, MISS, MISS];
    assert_eq!(scene.traced(), before);

    // 5. Copied into a structure of the compacted size; the top level built over the copy.
    let compacted = structure(&scene.host, compacted_byte_count);
    scene.write_top(top, compacted, stand_in);
    run(&scene.host, |recorder| {
        recorder.record(Command::Ray(RayCommand::CopyStructure {
            source: bottom.handle,
            target: compacted.handle,
            compacts: true,
        }));
        recorder.record(barrier(acceleration, acceleration));
        recorder.record(scene.build_top(top, top_sizes.build_scratch_byte_count));
    })
    .assert_ran_to_the_end();
    assert_eq!(scene.traced(), before);

    // 6. The quad moves by twenty: its triangles are made anew where they lie and the first
    // bottom level is fitted to them.
    put(&mut scene.quad, 0, &quad_positions(20.0));
    scene.write_top(top, bottom, stand_in);
    run(&scene.host, |recorder| {
        scene.record_triangles(recorder);
        recorder.record(barrier(Stages::DISPATCH, acceleration));
        for geometry in geometries {
            recorder.record(Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(geometry)));
        }
        recorder.record(build_bottom(bottom.handle, pool, 2, scratch_for_bottom, true, bottom_usage));
        recorder.record(barrier(acceleration, acceleration));
        recorder.record(scene.build_top(top, top_sizes.build_scratch_byte_count));
    })
    .assert_ran_to_the_end();
    assert_eq!(scene.traced(), [MISS, MISS, triangle_met, MISS, quad_met]);
}

/// Also on GPUs before Apple9, which build none of the layer's structures: without rays the game
/// is still told how large they would be.
#[test]
fn sizes_are_told_on_every_gpu_that_traces_and_grow_with_what_is_built() {
    let host = TestHost::new();
    let bottom = |triangle_count| StructureShape::Bottom { usage: StructureUsage::REFIT, triangle_counts: vec![triangle_count] };
    let top = |most_instance_count| StructureShape::Top { usage: StructureUsage::NONE, most_instance_count };
    for [small, large] in [[bottom(1), bottom(10_000)], [top(1), top(10_000)]] {
        let [small, large] = [sizes_of(&host, &small), sizes_of(&host, &large)];
        assert!(small.structure_byte_count > 0 && small.build_scratch_byte_count > 0);
        assert!(large.structure_byte_count > 100 * 256, "{large:?}");
        assert!(large.structure_byte_count > small.structure_byte_count);
    }
}
