#import "metal4_memory_tally.h"
#import "metal4_streamed_textures.h"
#import "metal4_stalls.h"
#import "metal4_tile_heaps.h"

static NSUInteger mipCountOfAnExtent(NSUInteger width, NSUInteger height, NSUInteger depth) {
    NSUInteger longest = MAX(MAX(width, height), depth), count = 1;
    while (longest > 1) {
        longest >>= 1;
        count += 1;
    }
    return count;
}

static NSUInteger tilesAlong(NSUInteger texels, NSUInteger tileTexels) {
    return (texels + tileTexels - 1) / tileTexels;
}

id<MTLTexture> seamsMakeStreamedTexture(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_STREAMED_TEXTURE_WORD_COUNT],
                                        uint32_t pageKibibyteCount, bool overPages, SeamsStreamedTextureMadeAs *madeAs) {
    *madeAs = (SeamsStreamedTextureMadeAs){0};
    NSUInteger width = (NSUInteger)words[GRAPHICS_LAYER_STREAMED_TEXTURE_WIDTH], height = (NSUInteger)words[GRAPHICS_LAYER_STREAMED_TEXTURE_HEIGHT];
    NSUInteger mipCount = (NSUInteger)words[GRAPHICS_LAYER_STREAMED_TEXTURE_MIP_COUNT];
    NSUInteger layerCount = (NSUInteger)words[GRAPHICS_LAYER_STREAMED_TEXTURE_LAYER_COUNT];
    NSUInteger depth = (NSUInteger)words[GRAPHICS_LAYER_STREAMED_TEXTURE_DEPTH];
    bool isAVolume = depth > 1;
    if (width == 0 || height == 0 || layerCount == 0 || depth == 0 || (isAVolume && layerCount != 1) || mipCount == 0 ||
        mipCount > mipCountOfAnExtent(width, height, depth)) {
        madeAs->status = SeamsStreamedTextureOfAnExtentNotMade;
        return nil;
    }
    MTLSparsePageSize pageSize;
    SeamsTileMeasures measures = seamsTileMeasuresOf(device, pageKibibyteCount);
    if (!seamsSparsePageSizeOf(pageKibibyteCount, &pageSize) || measures.tileByteCount == 0) {
        madeAs->status = SeamsStreamedTextureOfAPageSizeNotMade;
        return nil;
    }
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor new];
    descriptor.textureType = isAVolume ? MTLTextureType3D : layerCount > 1 ? MTLTextureType2DArray : MTLTextureType2D;
    descriptor.arrayLength = layerCount;
    descriptor.depth = depth;
    descriptor.pixelFormat = (MTLPixelFormat)words[GRAPHICS_LAYER_STREAMED_TEXTURE_PIXEL_FORMAT];
    descriptor.width = width;
    descriptor.height = height;
    descriptor.mipmapLevelCount = mipCount;
    descriptor.usage = MTLTextureUsageShaderRead;
    descriptor.storageMode = MTLStorageModePrivate;
    // As for every texture a Metal 4 list names: whoever records the work says its order.
    descriptor.hazardTrackingMode = MTLHazardTrackingModeUntracked;

    // What the texture takes with all its levels, as the device counts it for a heap.
    bool isSparse = overPages || (!isAVolume && [device heapTextureSizeAndAlignWithDescriptor:descriptor].size > measures.tileByteCount);
    if (isSparse && !measures.givesPagesOfAHeap) {
        madeAs->status = SeamsStreamedTextureNeedsPagesTheDeviceDoesNotGive;
        return nil;
    }
    if (isSparse) descriptor.placementSparsePageSize = pageSize;
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    seamsMemoryNote(SeamsMemoryStreamedTextures, texture, device, texture.allocatedSize);
    if (!texture || (isSparse && !texture.isSparse)) {
        madeAs->status = SeamsStreamedTextureRefusedByTheDevice;
        return nil;
    }
    *madeAs = seamsHowAStreamedTextureWasMade(device, texture, pageKibibyteCount);
    return texture;
}

SeamsStreamedTextureMadeAs seamsHowAStreamedTextureWasMade(id<MTLDevice> device, id<MTLTexture> texture, uint32_t pageKibibyteCount) {
    SeamsStreamedTextureMadeAs madeAs = {.status = SeamsStreamedTextureMade, .isSparse = texture.isSparse};
    MTLSparsePageSize pageSize;
    uint64_t tileByteCount = seamsTileMeasuresOf(device, pageKibibyteCount).tileByteCount;
    if (!madeAs.isSparse || !seamsSparsePageSizeOf(pageKibibyteCount, &pageSize) || tileByteCount == 0) return madeAs;
    MTLSize tile = [device sparseTileSizeWithTextureType:texture.textureType
                                             pixelFormat:texture.pixelFormat
                                             sampleCount:1
                                          sparsePageSize:pageSize];
    madeAs.tileWidth = (uint32_t)tile.width;
    madeAs.tileHeight = (uint32_t)tile.height;
    madeAs.firstLevelInTheTail = (uint32_t)MIN(texture.firstMipmapInTail, texture.mipmapLevelCount);
    madeAs.tailTileCount = (uint32_t)((texture.tailSizeInBytes + tileByteCount - 1) / tileByteCount);
    return madeAs;
}

// The tiles of a level of one layer as a region of the texture counted in tiles; no tile where it
// takes none.
static MTLRegion tilesOfALevel(id<MTLTexture> texture, const SeamsStreamedTextureMadeAs *madeAs, uint32_t level) {
    if (!madeAs->isSparse || level > madeAs->firstLevelInTheTail || level >= texture.mipmapLevelCount) return MTLRegionMake2D(0, 0, 0, 0);
    // Of the tail the region is a row of its tiles.
    if (level == madeAs->firstLevelInTheTail) return MTLRegionMake2D(0, 0, madeAs->tailTileCount, madeAs->tailTileCount ? 1 : 0);
    NSUInteger width = MAX(texture.width >> level, (NSUInteger)1), height = MAX(texture.height >> level, (NSUInteger)1);
    return MTLRegionMake2D(0, 0, tilesAlong(width, madeAs->tileWidth), tilesAlong(height, madeAs->tileHeight));
}

uint32_t seamsTileCountOfALevel(id<MTLTexture> texture, const SeamsStreamedTextureMadeAs *madeAs, uint32_t level) {
    MTLRegion tiles = tilesOfALevel(texture, madeAs, level);
    return (uint32_t)(tiles.size.width * tiles.size.height * texture.arrayLength);
}


uint32_t seamsChangeTheTilesOfATexture(id<MTL4CommandQueue> queue, id<MTLTexture> texture, const SeamsStreamedTextureMadeAs *madeAs,
                                       id<MTLHeap> heap, const SeamsTilesOfALevel *gives, uint32_t giveCount,
                                       const uint32_t *takenLevels, uint32_t takeCount) {
    // One operation for each layer of each level.
    const NSUInteger layerCount = texture.arrayLength;
    MTL4UpdateSparseTextureMappingOperation *operations = calloc((giveCount + takeCount) * layerCount, sizeof *operations);
    if (!operations) return 0;
    uint32_t operationCount = 0, levelCount = 0;
    for (uint32_t give = 0; heap && give < giveCount; give++) {
        MTLRegion tiles = tilesOfALevel(texture, madeAs, gives[give].level);
        NSUInteger tilesOfALayer = tiles.size.width * tiles.size.height;
        if (tilesOfALayer == 0) continue;
        levelCount += 1;
        for (NSUInteger layer = 0; layer < layerCount; layer++) {
            operations[operationCount++] = (MTL4UpdateSparseTextureMappingOperation){
                .mode = MTLSparseTextureMappingModeMap,
                .textureRegion = tiles,
                .textureLevel = gives[give].level,
                .textureSlice = layer,
                .heapOffset = gives[give].firstTile + layer * tilesOfALayer,
            };
        }
    }
    for (uint32_t take = 0; take < takeCount; take++) {
        MTLRegion tiles = tilesOfALevel(texture, madeAs, takenLevels[take]);
        if (tiles.size.width == 0 || tiles.size.height == 0) continue;
        levelCount += 1;
        for (NSUInteger layer = 0; layer < layerCount; layer++) {
            operations[operationCount++] = (MTL4UpdateSparseTextureMappingOperation){
                .mode = MTLSparseTextureMappingModeUnmap,
                .textureRegion = tiles,
                .textureLevel = takenLevels[take],
                .textureSlice = layer,
            };
        }
    }
    if (operationCount) {
        seamsNoteMappedTextures(operationCount);
        [queue updateTextureMappings:texture heap:heap operations:operations count:operationCount];
    }
    free(operations);
    return levelCount;
}

static const uint64_t PAGE_BYTE_COUNT = 16 << 10;

bool seamsMapPagesOfATexture(id<MTL4CommandQueue> queue, id<MTLTexture> texture, const SeamsPagesOfABox *boxes, uint64_t count) {
    MTL4UpdateSparseTextureMappingOperation *operations = calloc(count, sizeof *operations);
    if (!operations) return false;
    for (uint64_t box = 0; box < count; box++) {
        const SeamsPagesOfABox of = boxes[box];
        id<MTLBuffer> section = (__bridge id<MTLBuffer>)(void *)(uintptr_t)of.section;
        if (!section.heap || (of.firstPage + (uint64_t)of.width * of.height) * PAGE_BYTE_COUNT > section.length) {
            free(operations);
            return false;
        }
        operations[box] = (MTL4UpdateSparseTextureMappingOperation){
            .mode = MTLSparseTextureMappingModeMap,
            .textureRegion = MTLRegionMake2D(of.x, of.y, of.width, of.height),
            .textureLevel = of.level,
            .heapOffset = of.firstPage,
        };
    }
    // One call takes the pages of one heap.
    for (uint64_t first = 0, next; first < count; first = next) {
        for (next = first + 1; next < count && boxes[next].section == boxes[first].section;) next++;
        id<MTLBuffer> section = (__bridge id<MTLBuffer>)(void *)(uintptr_t)boxes[first].section;
        [queue updateTextureMappings:texture heap:section.heap operations:operations + first count:next - first];
    }
    if (count) seamsNoteMappedTextures((uint32_t)count);
    free(operations);
    return true;
}

id<MTLTexture> seamsViewOfAStreamedTextureFrom(id<MTLTexture> texture, uint32_t firstLevel) {
    if (firstLevel >= texture.mipmapLevelCount) return nil;
    return [texture newTextureViewWithPixelFormat:texture.pixelFormat
                                      textureType:texture.textureType
                                           levels:NSMakeRange(firstLevel, texture.mipmapLevelCount - firstLevel)
                                           slices:NSMakeRange(0, texture.arrayLength)];
}
