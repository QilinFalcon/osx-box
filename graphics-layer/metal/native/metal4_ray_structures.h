// The commands of a compute list that make ray structures (src/ray_words.rs), checked and then
// encoded, and Metal's sizes for a structure (src/ray_structures.rs). The numbers below are the
// same as there (tests/native_header.rs compares the two files).
//
// A bottom level is built from triangles of nine floats that lie in a buffer of the layer; the
// kernel of SeamsRayTriangles makes them (src/ray_triangles.rs says from what and how). A top
// level is built from Metal's own indirect instance records, in rows, and reads its count of
// instances on the GPU.
//
// Checked before anything is encoded: a structure the host does not know, an empty address, a
// count beyond its bound, a build of a bottom level without exactly its geometries in front of
// it. Whether the memory behind an address is there this file cannot know: whoever recorded the
// list holds it resident.
#pragma once
#import "metal4_list_words.h"

NS_ASSUME_NONNULL_BEGIN

enum {
    // GPU addresses of indices, positions and triangles, offset of the kernel's parameters in the
    // list's upload bytes (GRAPHICS_LAYER_RAY_TRIANGLE_PARAMETERS_BYTE_COUNT of them), threadgroups
    GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES = 48,
    // structure, GPU address of the triangles, count of geometries, usage, scratch address,
    // scratch bytes, whether it refits
    GRAPHICS_LAYER_COMMAND_BUILD_BOTTOM_LEVEL = 49,
    // structure, GPU address of the records, GPU address of the count of instances, most
    // instances, usage, scratch address, scratch bytes
    GRAPHICS_LAYER_COMMAND_BUILD_TOP_LEVEL = 50,
    // source structure, target structure, whether it compacts
    GRAPHICS_LAYER_COMMAND_COPY_STRUCTURE = 51,
    // structure, GPU address of eight bytes
    GRAPHICS_LAYER_COMMAND_WRITE_COMPACTED_SIZE = 52,
    // first triangle, count of triangles, whether opaque
    GRAPHICS_LAYER_COMMAND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL = 53,
    // The four below keep a bottom level as bytes and make it again of them, by calls of the driver that
    // no header names. A list with one of them is refused unless the device was asked and has the calls
    // (graphics_layer_metal4_device_keeps_ray_structures).
    // structure, GPU address of eight bytes: how many bytes KEEP_BOTTOM_LEVEL writes for it
    GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_KEPT_BYTES = 54,
    // structure, GPU address of the bytes, their count (what WRITE_SIZE_OF_KEPT_BYTES said)
    GRAPHICS_LAYER_COMMAND_KEEP_BOTTOM_LEVEL = 55,
    // GPU address of kept bytes, their count, GPU address of eight bytes: the size of the structure a
    // load of them takes
    GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_A_LOAD = 56,
    // structure, GPU address of kept bytes, their count
    GRAPHICS_LAYER_COMMAND_LOAD_BOTTOM_LEVEL = 57,
};

enum {
    GRAPHICS_LAYER_RAY_TRIANGLE_BYTE_COUNT = 36,
    GRAPHICS_LAYER_RAY_TRIANGLE_PARAMETERS_BYTE_COUNT = 80,
    GRAPHICS_LAYER_RAY_TRIANGLE_THREADS_PER_THREADGROUP = 64,
    GRAPHICS_LAYER_RAY_MOST_THREADGROUPS_OF_TRIANGLES = 262144,
    GRAPHICS_LAYER_RAY_MOST_GEOMETRIES = 4096,
    GRAPHICS_LAYER_RAY_MOST_INSTANCES = 65536,
    GRAPHICS_LAYER_RAY_INSTANCE_RECORD_BYTE_COUNT = 72,
    GRAPHICS_LAYER_RAY_INSTANCE_RECORDS_ALIGNMENT_BYTE_COUNT = 64,
};

// The places of the kernel's buffers.
enum {
    GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_INDICES = 0,
    GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_POSITIONS = 1,
    GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_TRIANGLES = 2,
    GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_PARAMETERS = 3,
    GRAPHICS_LAYER_RAY_BUFFER_INDEX_COUNT = 4,
};

// Whether the device builds the structures of this file: ray tracing, and the family that
// builds from addresses and reads instance transforms in rows (Apple9, by Apple's tables).
bool graphics_layer_metal4_device_builds_ray_structures(id<MTLDevice> device);

// Whether the driver has the four calls of the compute encoder that keep a bottom level as bytes and load
// it again, and the device's own question whether it takes such bytes. Seen on the M6 with macOS 27.3
// (prototypes/metal-experiments/ray-structure-saved.m); no header names them, so every one is asked for by
// name, once, of an encoder of a list that is never committed. Without any of them: no, and a list with a
// command that needs them is refused.
bool graphics_layer_metal4_device_keeps_ray_structures(id<MTLDevice> device);

// Whether the device says it makes a bottom level of kept bytes that begin with these eight. Bytes the same
// device wrote in the same run are taken; the question is the driver's guard against bytes of another one.
bool graphics_layer_metal4_device_takes_kept_bytes(id<MTLDevice> device, uint64_t firstBytes);

// The kernel that makes triangles, with an argument table of its own.
API_AVAILABLE(macos(26.0))
@interface SeamsRayTriangles : NSObject
// Nothing where the device builds no ray structures or does not compile the kernel.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
@end

// `GRAPHICS_LAYER_RAY_TIMES=<file>`: the GPU's clock in front of and behind every ray command that is work
// (triangles made, a build, a refit, a copy, bytes kept or loaded), a row for each: the commit it ran in, when
// it began, what it was, of how many triangles, and the milliseconds. The stamps are precise ones, which may
// cost time themselves: a meter for a run that measures, not for play.
API_AVAILABLE(macos(26.0))
@interface SeamsRayTimes : NSObject
// Nothing where the file is not asked for or the device has no such stamps.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// The commands timed since the last call ran in this commit, or in none (0): they are dropped. Writes down
// the rows of the commits that have run by now.
- (void)theCommandsSinceAreOf:(uint64_t)commit finished:(uint64_t)finishedCommit;
@end

// The geometries recorded in front of a build of a bottom level, while a list is walked.
typedef struct SeamsRayGeometries {
    uint32_t count;
    struct {
        uint32_t firstTriangle, triangleCount;
        bool isOpaque;
    } of[GRAPHICS_LAYER_RAY_MOST_GEOMETRIES];
} SeamsRayGeometries;

static inline bool seamsIsARayCommand(const SeamsCommand *command) {
    return command->kind >= GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES && command->kind <= GRAPHICS_LAYER_COMMAND_LOAD_BOTTOM_LEVEL;
}

// Only for a ray command. `geometries` follows the list from its start, zeroed there.
SeamsListStatus seamsCheckRayCommand(const SeamsCommand *command, size_t uploadByteCount, const SeamsHost *host,
                                     SeamsRayGeometries *geometries);

// Only for a command of a list that was checked. Making triangles leaves the kernel and its
// argument table in the encoder: the caller sets the list's own again.
void seamsEncodeRayCommand(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, SeamsListUpload upload,
                           const SeamsHost *host, SeamsRayGeometries *geometries) API_AVAILABLE(macos(26.0));

// Metal's sizes for the shape in `words` (src/ray_structures.rs, StructureShape::to_words):
// structure, scratch of a build, scratch of a refit, in bytes. False where the words are no
// shape within the bounds or the device builds no ray structures.
bool graphics_layer_metal4_ray_structure_sizes(id<MTLDevice> device, const uint64_t *words, size_t wordCount, uint64_t sizes[_Nonnull 3]);

NS_ASSUME_NONNULL_END
