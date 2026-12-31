#import "test_host_streamed_textures.h"
#import "metal4_encoder.h"
#import "metal4_format_bytes.h"
#import "metal4_streamed_textures.h"
#import "metal4_tile_heaps.h"
#include <stdio.h>
#include <unistd.h>

enum { STATUS_OF_A_STEP_NOT_FINISHED = 70 };

@interface SeamsStreamedHostTextureMade : NSObject
@property(nonatomic) id<MTLTexture> texture;
@property(nonatomic) SeamsStreamedTextureMadeAs madeAs;
@end
@implementation SeamsStreamedHostTextureMade
@end

@interface SeamsStreamedHostState : NSObject
@property(nonatomic) id<MTLDevice> device;
@property(nonatomic) id<MTL4CommandQueue> queue;
@property(nonatomic) id<MTL4CommandAllocator> allocator;
@property(nonatomic) id<MTL4CommandBuffer> commandBuffer;
@property(nonatomic) id<MTLResidencySet> residencySet;
// A handle is a key of these; a thing let go leaves them.
@property(nonatomic) NSMutableDictionary<NSNumber *, id<MTLHeap>> *heaps;
@property(nonatomic) NSMutableDictionary<NSNumber *, SeamsStreamedHostTextureMade *> *textures;
@property(nonatomic) NSMutableDictionary<NSNumber *, id<MTLBuffer>> *stagings;
@property(nonatomic) uint64_t newestHandle;
@property(nonatomic) id<MTL4ArgumentTable> argumentTable;
// The bytes of the levels of one writing or reading, made larger when more is asked.
@property(nonatomic) id<MTLBuffer> bytes;
@property(nonatomic) uint32_t stepTimeoutMilliseconds;
@property(nonatomic) uint32_t commandBuffersSent;
@end
@implementation SeamsStreamedHostState
@end

static SeamsStreamedHostState *stateOf(const SeamsStreamedHost *host) {
    return (__bridge SeamsStreamedHostState *)(const void *)host;
}

SeamsStreamedHost *graphics_layer_streamed_host_create(uint32_t stepTimeoutMilliseconds) {
    SeamsStreamedHostState *state = [SeamsStreamedHostState new];
    state.device = MTLCreateSystemDefaultDevice();
    state.queue = [state.device newMTL4CommandQueueWithDescriptor:[MTL4CommandQueueDescriptor new] error:nil];
    state.allocator = [state.device newCommandAllocator];
    state.commandBuffer = [state.device newCommandBuffer];
    state.residencySet = [state.device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    MTL4ArgumentTableDescriptor *tableDescriptor = [MTL4ArgumentTableDescriptor new];
    tableDescriptor.maxBufferBindCount = GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT;
    state.argumentTable = [state.device newArgumentTableWithDescriptor:tableDescriptor error:nil];
    if (!state.queue || !state.allocator || !state.commandBuffer || !state.residencySet || !state.argumentTable) return NULL;
    [state.queue addResidencySet:state.residencySet];
    state.heaps = [NSMutableDictionary new];
    state.textures = [NSMutableDictionary new];
    state.stagings = [NSMutableDictionary new];
    state.stepTimeoutMilliseconds = stepTimeoutMilliseconds;
    return (SeamsStreamedHost *)CFBridgingRetain(state);
}

void graphics_layer_streamed_host_destroy(SeamsStreamedHost *host) {
    if (host) CFBridgingRelease(host);
}

uint32_t graphics_layer_streamed_host_command_buffers_sent(const SeamsStreamedHost *host) {
    return stateOf(host).commandBuffersSent;
}

SeamsStreamedHostMeasures graphics_layer_streamed_host_measures(SeamsStreamedHost *host, uint32_t pageKibibyteCount) {
    SeamsStreamedHostState *state = stateOf(host);
    SeamsTileMeasures measures = seamsTileMeasuresOf(state.device, pageKibibyteCount);
    return (SeamsStreamedHostMeasures){measures.givesPagesOfAHeap, measures.tileByteCount};
}

uint64_t graphics_layer_streamed_host_heap(SeamsStreamedHost *host, uint32_t tileCount, uint32_t pageKibibyteCount) {
    SeamsStreamedHostState *state = stateOf(host);
    id<MTLHeap> heap = seamsMakeTileHeap(state.device, tileCount, pageKibibyteCount);
    if (!heap) return 0;
    [state.residencySet addAllocation:heap];
    [state.residencySet commit];
    state.newestHandle += 1;
    state.heaps[@(state.newestHandle)] = heap;
    return state.newestHandle;
}

void graphics_layer_streamed_host_let_a_heap_go(SeamsStreamedHost *host, uint64_t heap) {
    SeamsStreamedHostState *state = stateOf(host);
    id<MTLHeap> made = state.heaps[@(heap)];
    if (!made) return;
    [state.residencySet removeAllocation:made];
    [state.residencySet commit];
    [state.heaps removeObjectForKey:@(heap)];
}

uint64_t graphics_layer_streamed_host_allocated_byte_count(SeamsStreamedHost *host) {
    return stateOf(host).device.currentAllocatedSize;
}

SeamsStreamedHostTexture graphics_layer_streamed_host_texture(SeamsStreamedHost *host, const uint64_t *words, uint32_t pageKibibyteCount) {
    SeamsStreamedHostState *state = stateOf(host);
    SeamsStreamedHostTextureMade *made = [SeamsStreamedHostTextureMade new];
    SeamsStreamedTextureMadeAs madeAs;
    made.texture = seamsMakeStreamedTexture(state.device, words, pageKibibyteCount, false, &madeAs);
    made.madeAs = madeAs;
    SeamsStreamedHostTexture answer = {0};
    answer.status = madeAs.status;
    if (!made.texture) return answer;
    [state.residencySet addAllocation:made.texture];
    [state.residencySet commit];
    state.newestHandle += 1;
    state.textures[@(state.newestHandle)] = made;
    answer.handle = state.newestHandle;
    answer.isSparse = madeAs.isSparse;
    answer.tileWidth = madeAs.tileWidth;
    answer.tileHeight = madeAs.tileHeight;
    answer.firstLevelInTheTail = madeAs.firstLevelInTheTail;
    answer.tailTileCount = madeAs.tailTileCount;
    answer.sparseTier = madeAs.isSparse ? (uint32_t)made.texture.sparseTextureTier : 0;
    answer.allocatedByteCount = made.texture.allocatedSize;
    return answer;
}

void graphics_layer_streamed_host_let_a_texture_go(SeamsStreamedHost *host, uint64_t texture) {
    SeamsStreamedHostState *state = stateOf(host);
    SeamsStreamedHostTextureMade *made = state.textures[@(texture)];
    if (!made) return;
    [state.residencySet removeAllocation:made.texture];
    [state.residencySet commit];
    [state.textures removeObjectForKey:@(texture)];
}

uint32_t graphics_layer_streamed_host_tile_count_of_a_level(SeamsStreamedHost *host, uint64_t texture, uint32_t level) {
    SeamsStreamedHostTextureMade *made = stateOf(host).textures[@(texture)];
    if (!made) return 0;
    SeamsStreamedTextureMadeAs madeAs = made.madeAs;
    return seamsTileCountOfALevel(made.texture, &madeAs, level);
}

uint32_t graphics_layer_streamed_host_change_the_tiles(SeamsStreamedHost *host, uint64_t texture, uint64_t heap, const uint32_t *gives,
                                              uint32_t giveCount, const uint32_t *takenLevels, uint32_t takeCount) {
    SeamsStreamedHostState *state = stateOf(host);
    SeamsStreamedHostTextureMade *made = state.textures[@(texture)];
    id<MTLHeap> madeHeap = state.heaps[@(heap)];
    if (!made || (giveCount && !madeHeap) || giveCount > 32) return 0;
    SeamsStreamedTextureMadeAs madeAs = made.madeAs;
    SeamsTilesOfALevel tiles[32];
    for (uint32_t give = 0; give < giveCount; give++) tiles[give] = (SeamsTilesOfALevel){gives[2 * give], gives[2 * give + 1]};
    return seamsChangeTheTilesOfATexture(state.queue, made.texture, &madeAs, madeHeap, tiles, giveCount, takenLevels, takeCount);
}

SeamsStreamedHostView graphics_layer_streamed_host_view_from(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel) {
    SeamsStreamedHostTextureMade *made = stateOf(host).textures[@(texture)];
    id<MTLTexture> view = made ? seamsViewOfAStreamedTextureFrom(made.texture, firstLevel) : nil;
    if (!view) return (SeamsStreamedHostView){0};
    return (SeamsStreamedHostView){1, (uint32_t)view.width, (uint32_t)view.height, (uint32_t)view.mipmapLevelCount};
}

// One level's bytes as a copy between a buffer and the texture counts them.
typedef struct LevelBytes {
    NSUInteger width, height, rowByteCount, byteCount;
} LevelBytes;

static LevelBytes bytesOfALevel(id<MTLTexture> texture, SeamsBytesOfAFormat format, uint32_t level) {
    LevelBytes bytes;
    bytes.width = MAX(texture.width >> level, (NSUInteger)1);
    bytes.height = MAX(texture.height >> level, (NSUInteger)1);
    bytes.rowByteCount = ((bytes.width + format.blockSide - 1) / format.blockSide) * format.blockByteCount;
    bytes.byteCount = bytes.rowByteCount * ((bytes.height + format.blockSide - 1) / format.blockSide);
    return bytes;
}

// The byte a writing of `seed` puts at `place` of all the bytes of its levels.
static uint8_t byteOf(uint32_t seed, size_t place) {
    uint32_t value = (uint32_t)place * 2654435761u + seed * 40503u;
    value ^= value >> 15;
    return (uint8_t)(value * 2246822519u >> 24);
}

// Sends the command buffer and waits for the GPU. A wait that runs out ends the process.
static bool commitAndWait(SeamsStreamedHostState *state) {
    [state.commandBuffer endCommandBuffer];
    dispatch_semaphore_t feedbackCame = dispatch_semaphore_create(0);
    __block bool gpuReportedAnError = false;
    MTL4CommitOptions *options = [MTL4CommitOptions new];
    [options addFeedbackHandler:^(id<MTL4CommitFeedback> feedback) {
        gpuReportedAnError = feedback.error != nil;
        dispatch_semaphore_signal(feedbackCame);
    }];
    id<MTL4CommandBuffer> commandBuffer = state.commandBuffer;
    [state.queue commit:&commandBuffer count:1 options:options];
    state.commandBuffersSent += 1;
    dispatch_time_t until = dispatch_time(DISPATCH_TIME_NOW, (int64_t)state.stepTimeoutMilliseconds * NSEC_PER_MSEC);
    if (dispatch_semaphore_wait(feedbackCame, until) != 0) {
        fprintf(stderr, "seams streamed textures test: command buffer %u was not finished by the GPU in %u ms; the process ends here\n",
                state.commandBuffersSent, state.stepTimeoutMilliseconds);
        _exit(STATUS_OF_A_STEP_NOT_FINISHED);
    }
    [state.allocator reset];
    return !gpuReportedAnError;
}

bool graphics_layer_streamed_host_wait_for_the_queue(SeamsStreamedHost *host) {
    SeamsStreamedHostState *state = stateOf(host);
    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    return commitAndWait(state);
}

// The levels copied between the host's buffer and the texture, level after level in the buffer.
static SeamsStreamedHostLevels copyLevels(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel, uint32_t endLevel,
                                          uint32_t seed, bool intoTheTexture) {
    SeamsStreamedHostState *state = stateOf(host);
    SeamsStreamedHostTextureMade *made = state.textures[@(texture)];
    if (!made || firstLevel >= endLevel || endLevel > made.texture.mipmapLevelCount) {
        return (SeamsStreamedHostLevels){SeamsStreamedHostLevelsOfNoSuchTexture, 0, 0};
    }
    SeamsBytesOfAFormat format = seamsBytesOf(made.texture.pixelFormat);
    if (format.blockByteCount == 0) return (SeamsStreamedHostLevels){SeamsStreamedHostLevelsOfAFormatTheHostCannotCount, 0, 0};
    size_t byteCount = 0;
    for (uint32_t level = firstLevel; level < endLevel; level++) byteCount += bytesOfALevel(made.texture, format, level).byteCount;
    if (state.bytes.length < byteCount) {
        if (state.bytes) [state.residencySet removeAllocation:state.bytes];
        state.bytes = [state.device newBufferWithLength:byteCount options:MTLResourceStorageModeShared];
        if (!state.bytes) return (SeamsStreamedHostLevels){SeamsStreamedHostLevelsWithoutABuffer, 0, 0};
        [state.residencySet addAllocation:state.bytes];
        [state.residencySet commit];
    }
    uint8_t *bytes = state.bytes.contents;
    for (size_t place = 0; place < byteCount; place++) bytes[place] = intoTheTexture ? byteOf(seed, place) : 0;

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    id<MTL4ComputeCommandEncoder> encoder = [state.commandBuffer computeCommandEncoder];
    [encoder barrierAfterQueueStages:MTLStageResourceState beforeStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionNone];
    size_t offset = 0;
    for (uint32_t level = firstLevel; level < endLevel; level++) {
        LevelBytes of = bytesOfALevel(made.texture, format, level);
        if (intoTheTexture) {
            [encoder copyFromBuffer:state.bytes
                       sourceOffset:offset
                  sourceBytesPerRow:of.rowByteCount
                sourceBytesPerImage:of.byteCount
                         sourceSize:MTLSizeMake(of.width, of.height, 1)
                          toTexture:made.texture
                   destinationSlice:0
                   destinationLevel:level
                  destinationOrigin:MTLOriginMake(0, 0, 0)];
        } else {
            [encoder copyFromTexture:made.texture
                         sourceSlice:0
                         sourceLevel:level
                        sourceOrigin:MTLOriginMake(0, 0, 0)
                          sourceSize:MTLSizeMake(of.width, of.height, 1)
                            toBuffer:state.bytes
                   destinationOffset:offset
              destinationBytesPerRow:of.rowByteCount
            destinationBytesPerImage:of.byteCount];
        }
        offset += of.byteCount;
    }
    [encoder endEncoding];
    if (!commitAndWait(state)) return (SeamsStreamedHostLevels){SeamsStreamedHostLevelsWithAGpuError, byteCount, 0};
    SeamsStreamedHostLevels answer = {SeamsStreamedHostLevelsDone, byteCount, 0};
    if (!intoTheTexture) {
        for (size_t place = 0; place < byteCount; place++) answer.differentByteCount += bytes[place] != byteOf(seed, place);
    }
    return answer;
}

uint64_t graphics_layer_streamed_host_staging(SeamsStreamedHost *host, uint64_t byteCount, uint8_t **bytes) {
    SeamsStreamedHostState *state = stateOf(host);
    id<MTLBuffer> staging = [state.device newBufferWithLength:byteCount options:MTLResourceStorageModeShared];
    if (!staging) return 0;
    [state.residencySet addAllocation:staging];
    [state.residencySet commit];
    state.newestHandle += 1;
    state.stagings[@(state.newestHandle)] = staging;
    *bytes = staging.contents;
    return state.newestHandle;
}

void graphics_layer_streamed_host_let_a_staging_go(SeamsStreamedHost *host, uint64_t staging) {
    SeamsStreamedHostState *state = stateOf(host);
    id<MTLBuffer> made = state.stagings[@(staging)];
    if (!made) return;
    [state.residencySet removeAllocation:made];
    [state.residencySet commit];
    [state.stagings removeObjectForKey:@(staging)];
}

static id<MTLComputePipelineState> noPipeline(void *context, uint64_t handle) {
    (void)context, (void)handle;
    return nil;
}

static id<MTLTexture> textureOfAHandle(void *context, uint64_t handle) {
    SeamsStreamedHostTextureMade *made = ((__bridge SeamsStreamedHostState *)context).textures[@(handle)];
    return made.texture;
}

static id<MTLBuffer> stagingOfAHandle(void *context, uint64_t handle) {
    return ((__bridge SeamsStreamedHostState *)context).stagings[@(handle)];
}

uint32_t graphics_layer_streamed_host_commit_a_list(SeamsStreamedHost *host, const uint64_t *words, uint64_t wordCount) {
    SeamsStreamedHostState *state = stateOf(host);
    SeamsHost encoderHost = {(__bridge void *)state, noPipeline, textureOfAHandle, NULL, stagingOfAHandle, nil, NULL, nil, NULL, NULL};
    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    id<MTL4ComputeCommandEncoder> encoder = [state.commandBuffer computeCommandEncoder];
    size_t skippedDispatchCount;
    SeamsListStatus status = graphics_layer_metal4_encode_compute_list(encoder, state.argumentTable, words, (size_t)wordCount,
                                                              (SeamsListUpload){0, 0}, &encoderHost, &skippedDispatchCount);
    [encoder endEncoding];
    if (!commitAndWait(state)) return SeamsStreamedHostListWithAGpuError;
    return status;
}

SeamsStreamedHostLevels graphics_layer_streamed_host_write_levels(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel,
                                                         uint32_t endLevel, uint32_t seed) {
    return copyLevels(host, texture, firstLevel, endLevel, seed, true);
}

SeamsStreamedHostLevels graphics_layer_streamed_host_read_levels(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel,
                                                        uint32_t endLevel, uint32_t seed) {
    return copyLevels(host, texture, firstLevel, endLevel, seed, false);
}
