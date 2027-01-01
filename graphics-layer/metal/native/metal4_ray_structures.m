#import "metal4_ray_structures.h"

static const MTLAccelerationStructureUsage knownUsage =
    MTLAccelerationStructureUsageRefit | MTLAccelerationStructureUsagePreferFastBuild | MTLAccelerationStructureUsagePreferFastIntersection;

static bool isUsage(uint64_t bits) {
    MTLAccelerationStructureUsage bothPreferences = MTLAccelerationStructureUsagePreferFastBuild | MTLAccelerationStructureUsagePreferFastIntersection;
    return !(bits & ~(uint64_t)knownUsage) && (bits & bothPreferences) != bothPreferences;
}

bool graphics_layer_metal4_device_builds_ray_structures(id<MTLDevice> device) {
    return device.supportsRaytracing && [device supportsFamily:MTLGPUFamilyApple9] && [device supportsFamily:MTLGPUFamilyMetal4];
}

// The driver's calls that no header names, as its encoder and its device answer them (the type encodings
// of the M6's, macOS 27.3: v40@0:8@16{MTL4BufferRange=QQ}24 for the three with a structure,
// v48@0:8{MTL4BufferRange=QQ}16{MTL4BufferRange=QQ}32 for the size of a load, B24@0:8{?=II}16 for the
// device's question, whose two words are the first eight bytes of kept bytes).
@protocol SeamsEncoderThatKeepsStructures
- (void)writeSerializedAccelerationStructureSize:(id<MTLAccelerationStructure>)structure toBuffer:(MTL4BufferRange)eightBytes;
- (void)serializePrimitiveAccelerationStructure:(id<MTLAccelerationStructure>)structure toBuffer:(MTL4BufferRange)bytes;
- (void)writeDeserializedAccelerationStructureSize:(MTL4BufferRange)bytes toBuffer:(MTL4BufferRange)eightBytes;
- (void)deserializePrimitiveAccelerationStructure:(id<MTLAccelerationStructure>)structure fromBuffer:(MTL4BufferRange)bytes;
@end

typedef struct SeamsFirstWordsOfKeptBytes {
    uint32_t first, second;
} SeamsFirstWordsOfKeptBytes;

@protocol SeamsDeviceThatKeepsStructures
- (BOOL)isCompatibleWithAccelerationStructure:(SeamsFirstWordsOfKeptBytes)words;
@end

// Written once, by the first question; read by every check of a list after it.
static bool deviceKeepsStructures;

bool graphics_layer_metal4_device_keeps_ray_structures(id<MTLDevice> device) {
    static dispatch_once_t asked;
    dispatch_once(&asked, ^{
        if (!graphics_layer_metal4_device_builds_ray_structures(device)) return;
        if (![device respondsToSelector:@selector(isCompatibleWithAccelerationStructure:)]) return;
        id<MTL4CommandAllocator> allocator = [device newCommandAllocator];
        id<MTL4CommandBuffer> list = [device newCommandBuffer];
        if (!allocator || !list) return;
        [list beginCommandBufferWithAllocator:allocator];
        id<MTL4ComputeCommandEncoder> encoder = [list computeCommandEncoder];
        deviceKeepsStructures = [encoder respondsToSelector:@selector(writeSerializedAccelerationStructureSize:toBuffer:)] &&
                                [encoder respondsToSelector:@selector(serializePrimitiveAccelerationStructure:toBuffer:)] &&
                                [encoder respondsToSelector:@selector(writeDeserializedAccelerationStructureSize:toBuffer:)] &&
                                [encoder respondsToSelector:@selector(deserializePrimitiveAccelerationStructure:fromBuffer:)];
        [encoder endEncoding];
        [list endCommandBuffer];
    });
    return deviceKeepsStructures;
}

bool graphics_layer_metal4_device_takes_kept_bytes(id<MTLDevice> device, uint64_t firstBytes) {
    if (!graphics_layer_metal4_device_keeps_ray_structures(device)) return false;
    SeamsFirstWordsOfKeptBytes words = {(uint32_t)firstBytes, (uint32_t)(firstBytes >> 32)};
    return [(id<SeamsDeviceThatKeepsStructures>)device isCompatibleWithAccelerationStructure:words];
}

// The kernel. What it does is said, and done again on the CPU for the tests, in
// src/ray_triangles.rs: this source and that file are kept the same by tests/gpu_rays.rs.
// Every read is held against the count of dwords the source was given with, and a triangle
// that names anything outside becomes three corners at the origin.
static NSString *const kernelSource =
    @"#include <metal_stdlib>\n"
     "#pragma METAL fp contract(off)\n"
     "using namespace metal;\n"
     "struct Source { uint triangleCount, indexForm, swaps, vertexCount, indexWords, positionForm, strideWords, positionWords; float transform[12]; };\n"
     "static bool word(device const uint *p, ulong i, uint n, thread uint &out) { if (i >= n) return false; out = p[i]; return true; }\n"
     "static bool sixteenBits(device const uint *p, ulong first, ulong at, uint n, thread uint &out) {\n"
     "    uint w; if (!word(p, first + at / 2, n, w)) return false; out = (w >> ((at & 1) * 16)) & 0xffff; return true; }\n"
     "static bool corners(device const uint *p, constant Source &s, uint triangle, thread uint3 &out) {\n"
     "    ulong first = ulong(triangle) * 3; uint n = s.indexWords; uint c[3] = {0, 0, 0};\n"
     "    if (s.indexForm == 0) { for (uint k = 0; k < 3; k++) c[k] = uint(first) + k; }\n"
     "    else if (s.indexForm == 1) { for (uint k = 0; k < 3; k++) if (!sixteenBits(p, 0, first + k, n, c[k])) return false; }\n"
     "    else if (s.indexForm == 2) { for (uint k = 0; k < 3; k++) if (!word(p, first + k, n, c[k])) return false; }\n"
     "    else {\n"
     "        uint blocks, held, offsets, b0, b1;\n"
     "        if (!word(p, 0, n, blocks) || !word(p, 1, n, held) || triangle >= held) return false;\n"
     "        ulong firstTriangle = 3 + 4 * ulong(blocks & 0x1ffff);\n"
     "        if (!word(p, firstTriangle + triangle, n, offsets)) return false;\n"
     "        ulong block = 3 + 4 * ulong(offsets >> 21);\n"
     "        if (!word(p, block, n, b0) || !word(p, block + 1, n, b1)) return false;\n"
     "        ulong firstIndex = ((b0 >> 14) & 1) << 16 | (b1 & 0xffff);\n"
     "        for (uint k = 0; k < 3; k++) if (!sixteenBits(p, firstTriangle + held, firstIndex + ((offsets >> (7 * k)) & 0x7f), n, c[k])) return false;\n"
     "    }\n"
     "    if (s.swaps != 0) { uint t = c[0]; c[0] = c[2]; c[2] = t; }\n"
     "    out = uint3(c[0], c[1], c[2]);\n"
     "    return all(out < uint3(s.vertexCount));\n"
     "}\n"
     "static bool position(device const uint *p, constant Source &s, uint vertexIndex, thread float3 &out) {\n"
     "    uint n = s.positionWords; ulong first = (s.positionForm == 1 ? 8 : 0) + ulong(vertexIndex) * s.strideWords; uint w[3] = {0, 0, 0};\n"
     "    if (s.positionForm == 0) {\n"
     "        for (uint k = 0; k < 3; k++) if (!word(p, first + k, n, w[k])) return false;\n"
     "        out = float3(as_type<float>(w[0]), as_type<float>(w[1]), as_type<float>(w[2])); return true;\n"
     "    }\n"
     "    uint h[7] = {0, 0, 0, 0, 0, 0, 0};\n"
     "    if (!word(p, first, n, w[0]) || !word(p, first + 1, n, w[1])) return false;\n"
     "    for (uint k = 0; k < 7; k++) if (!word(p, k, n, h[k])) return false;\n"
     "    float3 integers = float3(uint3(w[0] >> 8, (w[1] & 0xffff) << 8 | (w[0] & 0xff), w[1] >> 16));\n"
     "    float3 scaled = integers * float3(as_type<float>(h[4]), as_type<float>(h[5]), as_type<float>(h[6]));\n"
     "    float3 placed = scaled + float3(as_type<float>(h[0]), as_type<float>(h[1]), as_type<float>(h[2]));\n"
     "    out = h[3] == 0 ? placed.zyx : h[3] == 1 ? placed.yzx : placed; return true;\n"
     "}\n"
     "kernel void seamsRayTriangles(device const uint *indices [[buffer(0)]], device const uint *positions [[buffer(1)]],\n"
     "                              device packed_float3 *triangles [[buffer(2)]], constant Source &s [[buffer(3)]],\n"
     "                              uint triangle [[thread_position_in_grid]]) {\n"
     "    if (triangle >= s.triangleCount) return;\n"
     "    float3 made[3] = {float3(0), float3(0), float3(0)}; uint3 c; bool whole = corners(indices, s, triangle, c);\n"
     "    for (uint k = 0; whole && k < 3; k++) {\n"
     "        float3 at;\n"
     "        whole = position(positions, s, c[k], at);\n"
     "        for (uint row = 0; whole && row < 3; row++) {\n"
     "            float sum = s.transform[4 * row] * at.x; sum += s.transform[4 * row + 1] * at.y; sum += s.transform[4 * row + 2] * at.z;\n"
     "            made[k][row] = sum + s.transform[4 * row + 3];\n"
     "        }\n"
     "    }\n"
     "    for (uint k = 0; k < 3; k++) triangles[ulong(triangle) * 3 + k] = whole ? made[k] : float3(0);\n"
     "}\n";

@implementation SeamsRayTriangles {
  @package
    id<MTLComputePipelineState> _kernel;
    id<MTL4ArgumentTable> _table;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self = [super init]) || !graphics_layer_metal4_device_builds_ray_structures(device)) return nil;
    MTLCompileOptions *options = [MTLCompileOptions new];
    options.mathMode = MTLMathModeSafe;
    id<MTLLibrary> library = [device newLibraryWithSource:kernelSource options:options error:nil];
    id<MTLFunction> function = [library newFunctionWithName:@"seamsRayTriangles"];
    if (!function) return nil;
    _kernel = [device newComputePipelineStateWithFunction:function error:nil];
    MTL4ArgumentTableDescriptor *table = [MTL4ArgumentTableDescriptor new];
    table.maxBufferBindCount = GRAPHICS_LAYER_RAY_BUFFER_INDEX_COUNT;
    _table = [device newArgumentTableWithDescriptor:table error:nil];
    return _kernel && _table ? self : nil;
}
@end

static MTL4PrimitiveAccelerationStructureDescriptor *bottomLevel(const SeamsRayGeometries *geometries, MTLGPUAddress triangles,
                                                                 MTLAccelerationStructureUsage usage) {
    NSMutableArray<MTL4AccelerationStructureGeometryDescriptor *> *descriptors = [NSMutableArray arrayWithCapacity:geometries->count];
    for (uint32_t index = 0; index < geometries->count; index++) {
        MTL4AccelerationStructureTriangleGeometryDescriptor *geometry = [MTL4AccelerationStructureTriangleGeometryDescriptor new];
        uint64_t byteCount = (uint64_t)geometries->of[index].triangleCount * GRAPHICS_LAYER_RAY_TRIANGLE_BYTE_COUNT;
        geometry.vertexBuffer = MTL4BufferRangeMake(triangles + (uint64_t)geometries->of[index].firstTriangle * GRAPHICS_LAYER_RAY_TRIANGLE_BYTE_COUNT, byteCount);
        geometry.vertexFormat = MTLAttributeFormatFloat3;
        geometry.vertexStride = GRAPHICS_LAYER_RAY_TRIANGLE_BYTE_COUNT / 3;
        geometry.triangleCount = geometries->of[index].triangleCount;
        geometry.opaque = geometries->of[index].isOpaque;
        [descriptors addObject:geometry];
    }
    MTL4PrimitiveAccelerationStructureDescriptor *descriptor = [MTL4PrimitiveAccelerationStructureDescriptor new];
    descriptor.geometryDescriptors = descriptors;
    descriptor.usage = usage;
    return descriptor;
}

static MTL4IndirectInstanceAccelerationStructureDescriptor *topLevel(MTLGPUAddress records, MTLGPUAddress instanceCount, uint64_t mostInstances,
                                                                     MTLAccelerationStructureUsage usage) {
    MTL4IndirectInstanceAccelerationStructureDescriptor *descriptor = [MTL4IndirectInstanceAccelerationStructureDescriptor new];
    descriptor.instanceDescriptorBuffer = MTL4BufferRangeMake(records, mostInstances * GRAPHICS_LAYER_RAY_INSTANCE_RECORD_BYTE_COUNT);
    descriptor.instanceDescriptorStride = GRAPHICS_LAYER_RAY_INSTANCE_RECORD_BYTE_COUNT;
    descriptor.instanceDescriptorType = MTLAccelerationStructureInstanceDescriptorTypeIndirect;
    descriptor.instanceTransformationMatrixLayout = MTLMatrixLayoutRowMajor;
    descriptor.maxInstanceCount = mostInstances;
    descriptor.instanceCountBuffer = MTL4BufferRangeMake(instanceCount, sizeof(uint32_t));
    descriptor.usage = usage;
    return descriptor;
}

// Before Apple9 the device answers the Metal 4 descriptors without looking at their counts (an M1 Max,
// macOS 27: 1536 bytes for 10,000 triangles); it does look at those of Metal 3.
static MTLAccelerationStructureDescriptor *bottomLevelOfMetal3(const SeamsRayGeometries *geometries) {
    NSMutableArray<MTLAccelerationStructureGeometryDescriptor *> *descriptors = [NSMutableArray arrayWithCapacity:geometries->count];
    for (uint32_t index = 0; index < geometries->count; index++) {
        MTLAccelerationStructureTriangleGeometryDescriptor *geometry = [MTLAccelerationStructureTriangleGeometryDescriptor new];
        geometry.vertexFormat = MTLAttributeFormatFloat3;
        geometry.vertexStride = GRAPHICS_LAYER_RAY_TRIANGLE_BYTE_COUNT / 3;
        geometry.triangleCount = geometries->of[index].triangleCount;
        [descriptors addObject:geometry];
    }
    MTLPrimitiveAccelerationStructureDescriptor *descriptor = [MTLPrimitiveAccelerationStructureDescriptor new];
    descriptor.geometryDescriptors = descriptors;
    return descriptor;
}

static MTLAccelerationStructureDescriptor *topLevelOfMetal3(uint64_t mostInstances) {
    MTLInstanceAccelerationStructureDescriptor *descriptor = [MTLInstanceAccelerationStructureDescriptor new];
    descriptor.instanceCount = mostInstances;
    return descriptor;
}

bool graphics_layer_metal4_ray_structure_sizes(id<MTLDevice> device, const uint64_t *words, size_t wordCount, uint64_t sizes[3]) {
    // Also asked of GPUs before Apple9, which build none of these: the game is told sizes all the same.
    bool answers = device.supportsRaytracing && [device supportsFamily:MTLGPUFamilyMetal4];
    if (wordCount < 3 || words[0] > 1 || !isUsage(words[1]) || !answers) return false;
    bool readsMetal4 = graphics_layer_metal4_device_builds_ray_structures(device);
    // Whether to prefer a fast trace is an option of Apple9; the counts and refits give the size.
    MTLAccelerationStructureUsage usageBefore9 = words[1] & ~(uint64_t)MTLAccelerationStructureUsagePreferFastIntersection;
    MTLAccelerationStructureDescriptor *descriptor;
    if (words[0] == 0) {
        if (wordCount != 3 || words[2] == 0 || words[2] > GRAPHICS_LAYER_RAY_MOST_INSTANCES) return false;
        // Sizes depend on the counts alone; the addresses are those of no buffer.
        descriptor = readsMetal4 ? topLevel(0, 0, words[2], (MTLAccelerationStructureUsage)words[1]) : topLevelOfMetal3(words[2]);
    } else {
        size_t count = wordCount - 2;
        if (count > GRAPHICS_LAYER_RAY_MOST_GEOMETRIES) return false;
        SeamsRayGeometries geometries = {.count = (uint32_t)count};
        for (size_t index = 0; index < count; index++) {
            if (words[2 + index] == 0 || words[2 + index] > UINT32_MAX) return false;
            geometries.of[index].triangleCount = (uint32_t)words[2 + index];
        }
        descriptor = readsMetal4 ? bottomLevel(&geometries, 0, (MTLAccelerationStructureUsage)words[1]) : bottomLevelOfMetal3(&geometries);
    }
    if (!readsMetal4) descriptor.usage = usageBefore9;
    MTLAccelerationStructureSizes metal = [device accelerationStructureSizesWithDescriptor:descriptor];
    sizes[0] = metal.accelerationStructureSize;
    sizes[1] = metal.buildScratchBufferSize;
    sizes[2] = metal.refitScratchBufferSize;
    return sizes[0] != 0;
}

static id<MTLAccelerationStructure> _Nullable structureOf(const SeamsHost *host, uint64_t handle) {
    return host->accelerationStructure ? host->accelerationStructure(host->context, handle) : nil;
}

static bool isAFlag(uint64_t word) { return word <= 1; }

SeamsListStatus seamsCheckRayCommand(const SeamsCommand *command, size_t uploadByteCount, const SeamsHost *host, SeamsRayGeometries *geometries) {
    const uint64_t *operands = command->operands;
    // Geometries stand right in front of their build: any other ray command between is refused.
    if (geometries->count && command->kind != GRAPHICS_LAYER_COMMAND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL && command->kind != GRAPHICS_LAYER_COMMAND_BUILD_BOTTOM_LEVEL)
        return GRAPHICS_LAYER_LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD;
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES: {
        if (command->operandCount != 5) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!host->rayTriangles) return GRAPHICS_LAYER_LIST_NO_RAY_TRIANGLES;
        bool placed = seamsIsPlacedInUpload(operands[3], uploadByteCount) && GRAPHICS_LAYER_RAY_TRIANGLE_PARAMETERS_BYTE_COUNT <= uploadByteCount - operands[3];
        bool counted = operands[4] != 0 && operands[4] <= GRAPHICS_LAYER_RAY_MOST_THREADGROUPS_OF_TRIANGLES;
        return operands[0] && operands[1] && operands[2] && placed && counted ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    }
    case GRAPHICS_LAYER_COMMAND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL:
        if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (operands[0] > UINT32_MAX || operands[1] == 0 || operands[1] > UINT32_MAX || !isAFlag(operands[2])) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        if (geometries->count == GRAPHICS_LAYER_RAY_MOST_GEOMETRIES) return GRAPHICS_LAYER_LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD;
        geometries->of[geometries->count].firstTriangle = (uint32_t)operands[0];
        geometries->of[geometries->count].triangleCount = (uint32_t)operands[1];
        geometries->of[geometries->count].isOpaque = operands[2] != 0;
        geometries->count += 1;
        return GRAPHICS_LAYER_LIST_OK;
    case GRAPHICS_LAYER_COMMAND_BUILD_BOTTOM_LEVEL: {
        if (command->operandCount != 7) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        bool fits = operands[2] != 0 && operands[2] == geometries->count;
        geometries->count = 0;
        if (!fits) return GRAPHICS_LAYER_LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD;
        if (!operands[1] || !isUsage(operands[3]) || !operands[4] || !operands[5] || !isAFlag(operands[6])) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return structureOf(host, operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE;
    }
    case GRAPHICS_LAYER_COMMAND_BUILD_TOP_LEVEL: {
        if (command->operandCount != 7) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        bool recordsPlaced = operands[1] && operands[1] % GRAPHICS_LAYER_RAY_INSTANCE_RECORDS_ALIGNMENT_BYTE_COUNT == 0;
        bool counted = operands[3] != 0 && operands[3] <= GRAPHICS_LAYER_RAY_MOST_INSTANCES;
        if (!recordsPlaced || !operands[2] || !counted || !isUsage(operands[4]) || !operands[5] || !operands[6]) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return structureOf(host, operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE;
    }
    case GRAPHICS_LAYER_COMMAND_COPY_STRUCTURE:
        if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (operands[0] == operands[1] || !isAFlag(operands[2])) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return structureOf(host, operands[0]) && structureOf(host, operands[1]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE;
    case GRAPHICS_LAYER_COMMAND_WRITE_COMPACTED_SIZE:
        if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!operands[1]) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return structureOf(host, operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE;
    case GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_KEPT_BYTES:
        // A device that has no such call knows no such command.
        if (!deviceKeepsStructures) return GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND;
        if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!operands[1]) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return structureOf(host, operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE;
    case GRAPHICS_LAYER_COMMAND_KEEP_BOTTOM_LEVEL:
    case GRAPHICS_LAYER_COMMAND_LOAD_BOTTOM_LEVEL:
        if (!deviceKeepsStructures) return GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND;
        if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!operands[1] || !operands[2]) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return structureOf(host, operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE;
    case GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_A_LOAD:
        if (!deviceKeepsStructures) return GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND;
        if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return operands[0] && operands[1] && operands[2] ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    default:
        return GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND;
    }
}

// How many timed commands wait for their commit to run: a frame has some hundreds.
// The driver makes a heap of 4,096 stamps at most (a larger one is refused, and on the M6 it faults): several.
enum { kRayCommandsAHeap = 2048, kRayHeaps = 8, kRayCommandsTimed = kRayCommandsAHeap * kRayHeaps };

typedef struct SeamsRayTimeRow {
    const char *what;
    uint64_t triangles;
    // 0: not committed yet.
    uint64_t commit;
    bool isDropped;
} SeamsRayTimeRow;

@implementation SeamsRayTimes {
    @public
    id<MTL4CounterHeap> _stamps[kRayHeaps];
    @private
    FILE *_file;
    double _millisecondsATick;
    SeamsRayTimeRow _rows[kRayCommandsTimed];
    // A ring: rows from `_written` up to `_taken` wait, those from `_committed` on for their commit.
    uint32_t _written, _committed, _taken;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device {
    const char *path = getenv("GRAPHICS_LAYER_RAY_TIMES");
    if (!path || !(self = [super init])) return nil;
    if ([device sizeOfCounterHeapEntry:MTL4CounterHeapTypeTimestamp] != sizeof(uint64_t)) return nil;
    MTL4CounterHeapDescriptor *described = [MTL4CounterHeapDescriptor new];
    described.type = MTL4CounterHeapTypeTimestamp;
    described.count = 2 * kRayCommandsAHeap;
    for (int heap = 0; heap < kRayHeaps; heap++) {
        if (!(_stamps[heap] = [device newCounterHeapWithDescriptor:described error:NULL])) return nil;
    }
    _file = fopen(path, "w");
    if (!_file) return nil;
    _millisecondsATick = 1e3 / (double)[device queryTimestampFrequency];
    fprintf(_file, "commit,began ms,what,triangles,gpu ms\n");
    return self;
}

// The row whose two stamps the next command writes, or -1 where the ring is full.
- (int)rowOf:(const char *)what triangles:(uint64_t)triangles {
    const uint32_t next = (_taken + 1) % kRayCommandsTimed;
    if (next == _written) return -1;
    const int row = (int)_taken;
    _rows[row] = (SeamsRayTimeRow){what, triangles, 0, false};
    _taken = next;
    return row;
}

- (void)theCommandsSinceAreOf:(uint64_t)commit finished:(uint64_t)finishedCommit {
    for (; _committed != _taken; _committed = (_committed + 1) % kRayCommandsTimed) {
        _rows[_committed].commit = commit;
        _rows[_committed].isDropped = commit == 0;
    }
    bool wrote = false;
    while (_written != _committed && (_rows[_written].isDropped || _rows[_written].commit <= finishedCommit)) {
        const SeamsRayTimeRow *row = &_rows[_written];
        NSData *resolved = row->isDropped ? nil : [_stamps[_written / kRayCommandsAHeap] resolveCounterRange:NSMakeRange(2 * (_written % kRayCommandsAHeap), 2)];
        if (resolved.length == 2 * sizeof(uint64_t)) {
            const uint64_t *stamps = resolved.bytes;
            fprintf(_file, "%llu,%.3f,%s,%llu,%.4f\n", (unsigned long long)row->commit, (double)stamps[0] * _millisecondsATick, row->what,
                    (unsigned long long)row->triangles, (double)(stamps[1] - stamps[0]) * _millisecondsATick);
            wrote = true;
        }
        _written = (_written + 1) % kRayCommandsTimed;
    }
    if (wrote) fflush(_file);
}
@end

static uint64_t trianglesOf(const SeamsRayGeometries *geometries) {
    uint64_t triangles = 0;
    for (uint32_t index = 0; index < geometries->count; index++) triangles += geometries->of[index].triangleCount;
    return triangles;
}

// What a ray command is to the meter and of how many triangles, or NULL: it is no work of the GPU's.
static const char *workOf(const SeamsCommand *command, const SeamsRayGeometries *geometries, uint64_t *triangles) {
    const uint64_t *operands = command->operands;
    *triangles = 0;
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES:
        // At most: the last threadgroup may be part empty.
        *triangles = operands[4] * GRAPHICS_LAYER_RAY_TRIANGLE_THREADS_PER_THREADGROUP;
        return "triangles made";
    case GRAPHICS_LAYER_COMMAND_BUILD_BOTTOM_LEVEL:
        *triangles = trianglesOf(geometries);
        return operands[6] ? "refit" : "build";
    case GRAPHICS_LAYER_COMMAND_BUILD_TOP_LEVEL:
        return "top level";
    case GRAPHICS_LAYER_COMMAND_COPY_STRUCTURE:
        return operands[2] ? "compaction" : "copy";
    case GRAPHICS_LAYER_COMMAND_KEEP_BOTTOM_LEVEL:
        return "kept";
    case GRAPHICS_LAYER_COMMAND_LOAD_BOTTOM_LEVEL:
        return "loaded";
    default:
        return NULL;
    }
}

static void encodeRayCommand(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, SeamsListUpload upload, const SeamsHost *host,
                             SeamsRayGeometries *geometries);

void seamsEncodeRayCommand(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, SeamsListUpload upload, const SeamsHost *host,
                           SeamsRayGeometries *geometries) {
    SeamsRayTimes *times = host->rayTimes;
    uint64_t triangles;
    const char *what = times ? workOf(command, geometries, &triangles) : NULL;
    const int row = what ? [times rowOf:what triangles:triangles] : -1;
    if (row >= 0) [encoder writeTimestampWithGranularity:MTL4TimestampGranularityPrecise intoHeap:times->_stamps[row / kRayCommandsAHeap] atIndex:2 * (NSUInteger)(row % kRayCommandsAHeap)];
    encodeRayCommand(encoder, command, upload, host, geometries);
    if (row >= 0) [encoder writeTimestampWithGranularity:MTL4TimestampGranularityPrecise intoHeap:times->_stamps[row / kRayCommandsAHeap] atIndex:2 * (NSUInteger)(row % kRayCommandsAHeap) + 1];
}

static void encodeRayCommand(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, SeamsListUpload upload, const SeamsHost *host,
                             SeamsRayGeometries *geometries) {
    const uint64_t *operands = command->operands;
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES: {
        SeamsRayTriangles *triangles = host->rayTriangles;
        [triangles->_table setAddress:operands[0] atIndex:GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_INDICES];
        [triangles->_table setAddress:operands[1] atIndex:GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_POSITIONS];
        [triangles->_table setAddress:operands[2] atIndex:GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_TRIANGLES];
        [triangles->_table setAddress:upload.gpuAddress + operands[3] atIndex:GRAPHICS_LAYER_RAY_BUFFER_INDEX_OF_PARAMETERS];
        [encoder setComputePipelineState:triangles->_kernel];
        [encoder setArgumentTable:triangles->_table];
        [encoder dispatchThreadgroups:MTLSizeMake((NSUInteger)operands[4], 1, 1)
                threadsPerThreadgroup:MTLSizeMake(GRAPHICS_LAYER_RAY_TRIANGLE_THREADS_PER_THREADGROUP, 1, 1)];
        break;
    }
    case GRAPHICS_LAYER_COMMAND_GEOMETRY_OF_THE_NEXT_BOTTOM_LEVEL:
        geometries->of[geometries->count].firstTriangle = (uint32_t)operands[0];
        geometries->of[geometries->count].triangleCount = (uint32_t)operands[1];
        geometries->of[geometries->count].isOpaque = operands[2] != 0;
        geometries->count += 1;
        break;
    case GRAPHICS_LAYER_COMMAND_BUILD_BOTTOM_LEVEL: {
        id<MTLAccelerationStructure> structure = structureOf(host, operands[0]);
        MTL4PrimitiveAccelerationStructureDescriptor *descriptor = bottomLevel(geometries, operands[1], (MTLAccelerationStructureUsage)operands[3]);
        geometries->count = 0;
        MTL4BufferRange scratch = MTL4BufferRangeMake(operands[4], operands[5]);
        if (operands[6])
            [encoder refitAccelerationStructure:structure
                                     descriptor:descriptor
                                    destination:nil
                                  scratchBuffer:scratch
                                        options:MTLAccelerationStructureRefitOptionVertexData];
        else
            [encoder buildAccelerationStructure:structure descriptor:descriptor scratchBuffer:scratch];
        break;
    }
    case GRAPHICS_LAYER_COMMAND_BUILD_TOP_LEVEL:
        [encoder buildAccelerationStructure:structureOf(host, operands[0])
                                 descriptor:topLevel(operands[1], operands[2], operands[3], (MTLAccelerationStructureUsage)operands[4])
                              scratchBuffer:MTL4BufferRangeMake(operands[5], operands[6])];
        break;
    case GRAPHICS_LAYER_COMMAND_COPY_STRUCTURE: {
        id<MTLAccelerationStructure> source = structureOf(host, operands[0]), target = structureOf(host, operands[1]);
        if (operands[2]) [encoder copyAndCompactAccelerationStructure:source toAccelerationStructure:target];
        else [encoder copyAccelerationStructure:source toAccelerationStructure:target];
        break;
    }
    case GRAPHICS_LAYER_COMMAND_WRITE_COMPACTED_SIZE:
        [encoder writeCompactedAccelerationStructureSize:structureOf(host, operands[0]) toBuffer:MTL4BufferRangeMake(operands[1], sizeof(uint64_t))];
        break;
    case GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_KEPT_BYTES:
        [(id<SeamsEncoderThatKeepsStructures>)encoder writeSerializedAccelerationStructureSize:structureOf(host, operands[0])
                                                                                      toBuffer:MTL4BufferRangeMake(operands[1], sizeof(uint64_t))];
        break;
    case GRAPHICS_LAYER_COMMAND_KEEP_BOTTOM_LEVEL:
        [(id<SeamsEncoderThatKeepsStructures>)encoder serializePrimitiveAccelerationStructure:structureOf(host, operands[0])
                                                                                     toBuffer:MTL4BufferRangeMake(operands[1], operands[2])];
        break;
    case GRAPHICS_LAYER_COMMAND_WRITE_SIZE_OF_A_LOAD:
        [(id<SeamsEncoderThatKeepsStructures>)encoder writeDeserializedAccelerationStructureSize:MTL4BufferRangeMake(operands[0], operands[1])
                                                                                        toBuffer:MTL4BufferRangeMake(operands[2], sizeof(uint64_t))];
        break;
    case GRAPHICS_LAYER_COMMAND_LOAD_BOTTOM_LEVEL:
        [(id<SeamsEncoderThatKeepsStructures>)encoder deserializePrimitiveAccelerationStructure:structureOf(host, operands[0])
                                                                                     fromBuffer:MTL4BufferRangeMake(operands[1], operands[2])];
        break;
    }
}
