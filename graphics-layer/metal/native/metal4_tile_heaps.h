// The memory the levels of streamed textures stand on: heaps of whole tiles, from which the
// pages of a sparse texture are given (`metal4_streamed_textures.h`). Which tiles of which heap
// are whose is kept by `src/tile_heaps.rs`; here a heap is only made. Making one takes memory
// of the GPU, all of it at once, and is no work of the GPU.
#pragma once
#import <Metal/Metal.h>

// The sizes of a page Metal knows, by their kibibytes: 16, 64 or 256. Anything else is none.
bool seamsSparsePageSizeOf(uint32_t pageKibibyteCount, MTLSparsePageSize *pageSize);

typedef struct SeamsTileMeasures {
    // Whether the device gives pages of a heap to a texture at all. Without it only textures no
    // larger than a tile can be made (`seamsMakeStreamedTexture`).
    bool givesPagesOfAHeap;
    // The bytes of one tile at this page size; 0 where the page size is none of Metal's.
    uint64_t tileByteCount;
} SeamsTileMeasures;

SeamsTileMeasures seamsTileMeasuresOf(id<MTLDevice> device, uint32_t pageKibibyteCount);

// A heap of `tileCount` tiles. Nil where the device refuses it (no memory, a page size it does
// not have, no tile); nothing else is changed then.
id<MTLHeap> seamsMakeTileHeap(id<MTLDevice> device, uint32_t tileCount, uint32_t pageKibibyteCount);
