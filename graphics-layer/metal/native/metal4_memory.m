#import "metal4_memory_tally.h"
#import "metal4_memory.h"
#import "metal4_stalls.h"
#import <unistd.h>

id<MTLBuffer> seamsMakeBufferOverPages(id<MTLDevice> device, uint64_t address, uint64_t byteCount, SeamsBufferOverPagesStatus *status) {
    const uint64_t pageByteCount = (uint64_t)getpagesize();
    if (byteCount == 0 || address % pageByteCount || byteCount % pageByteCount) {
        *status = SeamsBufferOverPagesNotWholePages;
        return nil;
    }
    if (byteCount > device.maxBufferLength) {
        *status = SeamsBufferOverPagesTooLongForTheDevice;
        return nil;
    }
    id<MTLBuffer> buffer = [device newBufferWithBytesNoCopy:(void *)(uintptr_t)address
                                                     length:(NSUInteger)byteCount
                                                    options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked
                                                deallocator:nil];
    seamsMemoryNote(SeamsMemoryOverTheGamesPages, buffer, device, byteCount);
    *status = buffer ? SeamsBufferOverPagesMade : SeamsBufferOverPagesRefusedByTheDevice;
    return buffer;
}

id<MTLBuffer> seamsMakeASection(id<MTLDevice> device, uint64_t byteCount) {
    if (byteCount == 0 || byteCount % GRAPHICS_LAYER_TILE_OF_A_RANGE_BYTE_COUNT || byteCount > device.maxBufferLength) return nil;
    MTLHeapDescriptor *descriptor = [MTLHeapDescriptor new];
    descriptor.type = MTLHeapTypePlacement;
    descriptor.storageMode = MTLStorageModeShared;
    descriptor.hazardTrackingMode = MTLHazardTrackingModeUntracked;
    descriptor.maxCompatiblePlacementSparsePageSize = MTLSparsePageSize64;
    descriptor.size = byteCount;
    id<MTLBuffer> section = [[device newHeapWithDescriptor:descriptor] newBufferWithLength:byteCount
                                                                                  options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked
                                                                                   offset:0];
    seamsMemoryNote(SeamsMemorySections, section, device, byteCount);
    return section;
}

id<MTLBuffer> seamsMakeARangeOfAddresses(id<MTLDevice> device, uint64_t byteCount) {
    if (byteCount == 0 || byteCount > device.maxBufferLength) return nil;
    id<MTLBuffer> range = [device newBufferWithLength:byteCount
                                              options:MTLResourceStorageModePrivate | MTLResourceHazardTrackingModeUntracked
                              placementSparsePageSize:MTLSparsePageSize64];
    seamsMemoryNote(SeamsMemoryRanges, range, device, range.allocatedSize);
    return range;
}

static bool areTilesOf(id<MTLBuffer> buffer, uint64_t first, uint64_t count) {
    const uint64_t tileCount = buffer.length / GRAPHICS_LAYER_TILE_OF_A_RANGE_BYTE_COUNT;
    return first <= tileCount && count <= tileCount - first;
}

bool seamsMapTiles(id<MTL4CommandQueue> queue, id<MTLBuffer> range, id<MTLBuffer> section, const SeamsTilesMapped *tiles, size_t count) {
    for (size_t index = 0; index < count; index++) {
        if (!areTilesOf(range, tiles[index].firstTile, tiles[index].tileCount)) return false;
        if (section && !areTilesOf(section, tiles[index].firstTileInTheSection, tiles[index].tileCount)) return false;
    }
    if (count == 0) return true;
    MTL4UpdateSparseBufferMappingOperation *operations = calloc(count, sizeof *operations);
    if (!operations) return false;
    for (size_t index = 0; index < count; index++) {
        operations[index] = (MTL4UpdateSparseBufferMappingOperation){
            .mode = section ? MTLSparseTextureMappingModeMap : MTLSparseTextureMappingModeUnmap,
            .bufferRange = NSMakeRange(tiles[index].firstTile, tiles[index].tileCount),
            .heapOffset = section ? tiles[index].firstTileInTheSection : 0,
        };
    }
    seamsNoteMappedBuffers((uint32_t)count);
    [queue updateBufferMappings:range heap:section.heap operations:operations count:count];
    free(operations);
    return true;
}

id<MTLTexture> seamsMakeTextureBuffer(id<MTLBuffer> buffer, uint64_t byteOffset, uint64_t texelCount, uint64_t texelByteCount,
                                      MTLPixelFormat pixelFormat, bool written, SeamsTextureBufferStatus *status) {
    const uint64_t length = buffer.length;
    if (texelCount == 0 || texelByteCount == 0 || byteOffset > length || texelCount > (length - byteOffset) / texelByteCount) {
        *status = SeamsTextureBufferOutsideItsBuffer;
        return nil;
    }
    if (byteOffset % [buffer.device minimumTextureBufferAlignmentForPixelFormat:pixelFormat] != 0) {
        *status = SeamsTextureBufferNotWhereOneCanBegin;
        return nil;
    }
    MTLTextureDescriptor *descriptor =
        [MTLTextureDescriptor textureBufferDescriptorWithPixelFormat:pixelFormat
                                                               width:(NSUInteger)texelCount
                                                     resourceOptions:buffer.resourceOptions
                                                               usage:MTLTextureUsageShaderRead | (written ? MTLTextureUsageShaderWrite : 0)];
    id<MTLTexture> texture = [buffer newTextureWithDescriptor:descriptor
                                                       offset:(NSUInteger)byteOffset
                                                  bytesPerRow:(NSUInteger)(texelCount * texelByteCount)];
    *status = texture ? SeamsTextureBufferMade : SeamsTextureBufferRefusedByTheDevice;
    return texture;
}
