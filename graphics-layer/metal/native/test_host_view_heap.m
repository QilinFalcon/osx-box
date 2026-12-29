#import "test_host_view_heap.h"
#import "metal4_heap_textures.h"
#import "metal4_memory.h"
#import "test_host_state.h"
#import <sys/mman.h>
#import <unistd.h>

// Kept as the host's textures are, and resident: an entry of the heap names it by its id for
// as long as the host lives.
static uint64_t keep(SeamsTestHostState *state, id<MTLTexture> made, bool hasMemoryOfItsOwn) {
    if (!made) return 0;
    [state.textures addObject:made];
    if (hasMemoryOfItsOwn) {
        [state.residencySet addAllocation:made];
        [state.residencySet commit];
    }
    return made.gpuResourceID._impl;
}

uint64_t graphics_layer_test_host_texture_of_nothing(SeamsTestHost *host, uint32_t shape, uint32_t numbers, uint32_t *status) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsHeapTextureStatus made = SeamsHeapTextureRefusedByTheDevice;
    id<MTLTexture> texture =
        seamsMakeTextureOfNothing(state.device, (SeamsHeapTextureShape)shape, (SeamsHeapTextureNumbers)numbers, &made);
    *status = made;
    return keep(state, texture, true);
}

uint64_t graphics_layer_test_host_texture_buffer_over(SeamsTestHost *host, uint64_t bufferHandle, uint64_t texelCount, uint64_t texelByteCount,
                                             uint64_t pixelFormat, uint32_t *status) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    *status = SeamsTextureBufferOutsideItsBuffer;
    if (bufferHandle == 0 || bufferHandle > state.buffers.count) return 0;
    SeamsTextureBufferStatus made = SeamsTextureBufferRefusedByTheDevice;
    id<MTLTexture> texture =
        seamsMakeTextureBuffer(state.buffers[bufferHandle - 1], 0, texelCount, texelByteCount, (MTLPixelFormat)pixelFormat, false, &made);
    *status = made;
    return keep(state, texture, false);
}

bool graphics_layer_test_host_commit(SeamsTestHost *host, uint64_t byteCount, void **memory, uint64_t *gpuAddress) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    if (byteCount == 0 || byteCount > GRAPHICS_LAYER_TEST_COMMIT_MOST_BYTE_COUNT) return false;
    if (!state.commits) state.commits = [NSMutableDictionary new];
    void *mapped = mmap(NULL, byteCount, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    if (mapped == MAP_FAILED) return false;
    SeamsBufferOverPagesStatus status;
    id<MTLBuffer> buffer = seamsMakeBufferOverPages(state.device, (uint64_t)(uintptr_t)mapped, byteCount, &status);
    if (!buffer) {
        munmap(mapped, byteCount);
        return false;
    }
    state.commits[@((uint64_t)(uintptr_t)mapped)] = [NSMutableArray arrayWithObject:buffer];
    [state.residencySet addAllocation:buffer];
    [state.residencySet commit];
    *memory = mapped;
    *gpuAddress = buffer.gpuAddress;
    return true;
}

uint64_t graphics_layer_test_host_typed_view(SeamsTestHost *host, uint64_t address, uint64_t texelCount, uint64_t texelByteCount,
                                    uint64_t pixelFormat, bool written, uint32_t *status) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    *status = GRAPHICS_LAYER_TEST_TYPED_VIEW_IN_NO_COMMIT;
    for (NSNumber *start in state.commits) {
        NSMutableArray *commit = state.commits[start];
        id<MTLBuffer> buffer = commit.firstObject;
        if (address < start.unsignedLongLongValue || address - start.unsignedLongLongValue >= buffer.length) continue;
        SeamsTextureBufferStatus made = SeamsTextureBufferRefusedByTheDevice;
        id<MTLTexture> view = seamsMakeTextureBuffer(buffer, address - start.unsignedLongLongValue, texelCount, texelByteCount,
                                                     (MTLPixelFormat)pixelFormat, written, &made);
        *status = made;
        if (!view) return 0;
        [commit addObject:view];
        return view.gpuResourceID._impl;
    }
    return 0;
}

void graphics_layer_test_host_commit_is_gone(SeamsTestHost *host, void *memory, uint64_t byteCount) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    NSNumber *address = @((uint64_t)(uintptr_t)memory);
    id<MTLBuffer> buffer = [state.commits[address] firstObject];
    if (!buffer) return;
    [state.residencySet removeAllocation:buffer];
    [state.residencySet commit];
    [state.commits removeObjectForKey:address];
    buffer = nil;
    munmap(memory, byteCount);
}
