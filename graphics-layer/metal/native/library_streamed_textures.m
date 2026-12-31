#import "metal4_memory_tally.h"
#import "library_streamed_textures.h"
#import "metal4_streamed_textures.h"
#import "metal4_target_textures.h"
#import "metal4_tile_heaps.h"

static id<MTLDevice> device;
static SeamsQueue *queue;
static NSLock *committing;

void graphics_layer_library_streamed_textures_use(id<MTLDevice> theDevice, SeamsQueue *theQueue, NSLock *theLock) {
    device = theDevice;
    queue = theQueue;
    committing = theLock;
}

// Held once for whoever asked, and resident for every commit from now on.
static uint64_t handedOut(id<MTLAllocation> allocation) {
    [queue makeResident:allocation];
    return (uint64_t)CFBridgingRetain(allocation);
}

static void tileMeasures(SeamsLibraryTileMeasures *asked) {
    SeamsTileMeasures measures = seamsTileMeasuresOf(device, (uint32_t)asked->pageKibibyteCount);
    asked->givesPagesOfAHeap = measures.givesPagesOfAHeap;
    asked->tileByteCount = measures.tileByteCount;
}

static void makeStreamedTexture(SeamsLibraryStreamedTexture *asked, bool overPages) {
    asked->texture = 0;
    SeamsStreamedTextureMadeAs madeAs;
    id<MTLTexture> texture = seamsMakeStreamedTexture(device, asked->description, (uint32_t)asked->pageKibibyteCount, overPages, &madeAs);
    if (!texture || texture.mipmapLevelCount > GRAPHICS_LAYER_LIBRARY_STREAMED_MOST_LEVELS) return;
    asked->firstLevelInTheTail = madeAs.isSparse ? madeAs.firstLevelInTheTail : texture.mipmapLevelCount;
    for (uint32_t level = 0; level < texture.mipmapLevelCount; level++)
        asked->tileCounts[level] = seamsTileCountOfALevel(texture, &madeAs, level);
    asked->texture = handedOut(texture);
}

static void streamedTexture(SeamsLibraryStreamedTexture *asked) { makeStreamedTexture(asked, false); }
static void textureOverPages(SeamsLibraryStreamedTexture *asked) { makeStreamedTexture(asked, true); }

_Static_assert(sizeof(SeamsLibraryPagesOfABox) == sizeof(SeamsPagesOfABox), "the boxes are handed on as they are");

// On the queue that maps beside the drawing: every commit waits for what was mapped before it.
static void mapPages(SeamsLibraryMapPages *asked) {
    SeamsLibraryPagesOfATexture *textures = (SeamsLibraryPagesOfATexture *)asked->textures;
    uint64_t sectionBefore = 0;
    for (uint64_t texture = 0; texture < asked->count; texture++) {
        const SeamsLibraryPagesOfABox *boxes = (const SeamsLibraryPagesOfABox *)textures[texture].boxes;
        for (uint64_t box = 0; box < textures[texture].count; box++) {
            if (boxes[box].section == sectionBefore) continue;
            sectionBefore = boxes[box].section;
            id<MTLHeap> heap = ((__bridge id<MTLBuffer>)(void *)sectionBefore).heap;
            if (heap) [queue makeResident:heap];
        }
    }
    [committing lock];
    [queue mapPages:^bool(id<MTL4CommandQueue> mapping) {
        for (uint64_t texture = 0; texture < asked->count; texture++) {
            SeamsLibraryPagesOfATexture *of = &textures[texture];
            of->areMapped = seamsMapPagesOfATexture(mapping, (__bridge id<MTLTexture>)(void *)of->texture, (const SeamsPagesOfABox *)of->boxes, of->count);
        }
        return true;
    }];
    [committing unlock];
}

static void tileHeap(SeamsLibraryTileHeap *asked) {
    id<MTLHeap> heap = seamsMakeTileHeap(device, (uint32_t)asked->tileCount, (uint32_t)asked->pageKibibyteCount);
    asked->heap = heap ? handedOut(heap) : 0;
}

static void changeTiles(SeamsLibraryTilesChange *asked) {
    asked->changedCount = 0;
    if (asked->giveCount > GRAPHICS_LAYER_LIBRARY_STREAMED_MOST_LEVELS) return;
    id<MTLTexture> texture = (__bridge id<MTLTexture>)(void *)asked->texture;
    id<MTLHeap> heap = (__bridge id<MTLHeap>)(void *)asked->heap;
    SeamsStreamedTextureMadeAs madeAs = seamsHowAStreamedTextureWasMade(device, texture, (uint32_t)asked->pageKibibyteCount);
    const uint32_t *pairs = (const uint32_t *)asked->gives;
    SeamsTilesOfALevel gives[GRAPHICS_LAYER_LIBRARY_STREAMED_MOST_LEVELS];
    for (uint64_t give = 0; give < asked->giveCount; give++) gives[give] = (SeamsTilesOfALevel){pairs[2 * give], pairs[2 * give + 1]};
    [committing lock];
    asked->changedCount = seamsChangeTheTilesOfATexture(queue.metalQueue, texture, &madeAs, heap, gives, (uint32_t)asked->giveCount,
                                                        (const uint32_t *)asked->takenLevels, (uint32_t)asked->takenCount);
    [committing unlock];
}

static void streamedView(SeamsLibraryStreamedView *asked) {
    id<MTLTexture> view = seamsViewOfAStreamedTextureFrom((__bridge id<MTLTexture>)(void *)asked->texture, (uint32_t)asked->firstLevel);
    asked->resourceId = view.gpuResourceID._impl;
    asked->view = (uint64_t)CFBridgingRetain(view);
}

static void staging(SeamsLibraryStaging *asked) {
    id<MTLBuffer> buffer = [device newBufferWithLength:asked->byteCount options:MTLResourceStorageModeShared];
    seamsMemoryNote(SeamsMemoryStaging, buffer, device, buffer.allocatedSize);
    asked->bytes = (uint64_t)buffer.contents;
    asked->buffer = buffer ? handedOut(buffer) : 0;
}

static void deviceMemory(SeamsLibraryDeviceMemory *asked) {
    asked->allocated = device.currentAllocatedSize;
    asked->recommendedWorkingSet = device.recommendedMaxWorkingSetSize;
}

static void letAViewGo(SeamsLibraryView *asked) { CFBridgingRelease((void *)asked->view); }

_Static_assert(sizeof(((SeamsLibraryTextureProgramsWrite *)0)->description) == GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT * sizeof(uint64_t),
               "the entry has room for the words of a description");

static void textureProgramsWrite(SeamsLibraryTextureProgramsWrite *asked) {
    asked->texture = 0;
    asked->resourceId = 0;
    SeamsTargetTextureStatus status;
    id<MTLTexture> texture = seamsMakeTargetTexture(device, asked->description, &status);
    asked->status = status;
    if (!texture) return;
    asked->resourceId = texture.gpuResourceID._impl;
    asked->texture = handedOut(texture);
}

#define ENTRY(name, function, words) \
    int32_t name(void *arguments) { \
        @autoreleasepool { function((words *)arguments); } \
        return 0; \
    }
ENTRY(graphics_layer_library_tile_measures, tileMeasures, SeamsLibraryTileMeasures)
ENTRY(graphics_layer_library_streamed_texture, streamedTexture, SeamsLibraryStreamedTexture)
ENTRY(graphics_layer_library_texture_over_pages, textureOverPages, SeamsLibraryStreamedTexture)
ENTRY(graphics_layer_library_map_pages, mapPages, SeamsLibraryMapPages)
ENTRY(graphics_layer_library_tile_heap, tileHeap, SeamsLibraryTileHeap)
ENTRY(graphics_layer_library_change_tiles, changeTiles, SeamsLibraryTilesChange)
ENTRY(graphics_layer_library_streamed_view, streamedView, SeamsLibraryStreamedView)
ENTRY(graphics_layer_library_staging, staging, SeamsLibraryStaging)
ENTRY(graphics_layer_library_device_memory, deviceMemory, SeamsLibraryDeviceMemory)
ENTRY(graphics_layer_library_let_a_view_go, letAViewGo, SeamsLibraryView)
ENTRY(graphics_layer_library_texture_programs_write, textureProgramsWrite, SeamsLibraryTextureProgramsWrite)
