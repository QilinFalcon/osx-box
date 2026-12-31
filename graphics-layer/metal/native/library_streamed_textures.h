// The entries of the layer's native library for the streamed textures (`library.h`, numbers 48
// to 55, 60 and 61): tiles, textures whose levels come and go, their views, and the shared memory bytes
// are staged in. Each only passes on to `metal4_streamed_textures.h` and `metal4_tile_heaps.h`.
// With them, 56: a whole texture programs write, which stands for a plane of a depth texture
// while programs write it (`metal4_target_textures.h` makes it).
//
// A texture, a heap and a staging are resident from their making and are given back through
// GRAPHICS_LAYER_LIBRARY_GIVE_BACK. A view is no allocation of its own: it is let go here, by whoever
// made it, when no list that names it can still run.
#pragma once
#import "metal4_queue.h"
#import <Metal/Metal.h>

// The most levels a streamed texture has: the answer has room for the tiles of each.
enum { GRAPHICS_LAYER_LIBRARY_STREAMED_MOST_LEVELS = 17 };

typedef struct SeamsLibraryTileMeasures {
    uint64_t pageKibibyteCount;
    uint64_t givesPagesOfAHeap, tileByteCount;
} SeamsLibraryTileMeasures;

typedef struct SeamsLibraryStreamedTexture {
    // As `metal4_streamed_textures.h` orders them.
    uint64_t description[6], pageKibibyteCount;
    // 0: not made. The count of levels where there is no tail.
    uint64_t texture, firstLevelInTheTail, tileCounts[GRAPHICS_LAYER_LIBRARY_STREAMED_MOST_LEVELS];
} SeamsLibraryStreamedTexture;

// Tiles of a level that are pages of a section (`library_memory.h`).
typedef struct SeamsLibraryPagesOfABox {
    uint32_t level, x, y, width, height, firstPage;
    uint64_t section;
} SeamsLibraryPagesOfABox;

typedef struct SeamsLibraryPagesOfATexture {
    // `boxes`: SeamsLibraryPagesOfABox.
    uint64_t texture, boxes, count;
    uint64_t areMapped;
} SeamsLibraryPagesOfATexture;

typedef struct SeamsLibraryMapPages {
    // `textures`: SeamsLibraryPagesOfATexture.
    uint64_t textures, count;
} SeamsLibraryMapPages;

typedef struct SeamsLibraryTileHeap {
    uint64_t tileCount, pageKibibyteCount;
    // 0: not made.
    uint64_t heap;
} SeamsLibraryTileHeap;

typedef struct SeamsLibraryTilesChange {
    // `heap` 0 where nothing is given. `gives`: pairs of 32-bit words, a level and the first of
    // its tiles; `takenLevels`: 32-bit words.
    uint64_t texture, heap, pageKibibyteCount, gives, giveCount, takenLevels, takenCount;
    uint64_t changedCount;
} SeamsLibraryTilesChange;

typedef struct SeamsLibraryStreamedView {
    uint64_t texture, firstLevel;
    // 0: not made. The id an entry of a heap of views names the view by.
    uint64_t view, resourceId;
} SeamsLibraryStreamedView;

typedef struct SeamsLibraryStaging {
    uint64_t byteCount;
    // 0: not made. Where its bytes are for the CPU.
    uint64_t buffer, bytes;
} SeamsLibraryStaging;

typedef struct SeamsLibraryDeviceMemory {
    uint64_t allocated, recommendedWorkingSet;
} SeamsLibraryDeviceMemory;

typedef struct SeamsLibraryTextureProgramsWrite {
    // As `metal4_target_textures.h` orders them.
    uint64_t description[17];
    // 0: not made, and `status` (SeamsTargetTextureStatus) says why. The id an entry of a heap
    // of views names the texture by.
    uint64_t texture, resourceId, status;
} SeamsLibraryTextureProgramsWrite;

typedef struct SeamsLibraryView {
    uint64_t view;
} SeamsLibraryView;

// Called once, when the library has its device and queue. Changes of pages are the queue's own
// work and go one at a time with its commits, under `committing`.
void graphics_layer_library_streamed_textures_use(id<MTLDevice> device, SeamsQueue *queue, NSLock *committing);

int32_t graphics_layer_library_tile_measures(void *words);
int32_t graphics_layer_library_streamed_texture(void *words);
// The words of the entry before. Sparse whatever its size: its tiles are pages that are there.
int32_t graphics_layer_library_texture_over_pages(void *words);
int32_t graphics_layer_library_map_pages(void *words);
int32_t graphics_layer_library_tile_heap(void *words);
int32_t graphics_layer_library_change_tiles(void *words);
int32_t graphics_layer_library_streamed_view(void *words);
int32_t graphics_layer_library_staging(void *words);
int32_t graphics_layer_library_device_memory(void *words);
int32_t graphics_layer_library_let_a_view_go(void *words);
int32_t graphics_layer_library_texture_programs_write(void *words);
