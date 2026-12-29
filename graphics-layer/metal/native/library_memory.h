// The entries of the layer's native library (library.h) for what is made and kept by handle:
// buffers over pages that are somebody's already, the textures and samplers a heap of views and a heap
// of samplers hold, the depth-stencil states the passes name. Each entry makes one object as it is told and decides nothing. A handle
// holds its object once for whoever asked; GRAPHICS_LAYER_LIBRARY_GIVE_BACK takes that hold over, and an
// object that is never given back stands as long as the process.
#pragma once
#include <stdint.h>

enum {
    GRAPHICS_LAYER_LIBRARY_BUFFER_OVER_PAGES = 16,
    GRAPHICS_LAYER_LIBRARY_TEXTURE_BUFFER = 17,
    GRAPHICS_LAYER_LIBRARY_TEXTURE_OF_NOTHING = 18,
    GRAPHICS_LAYER_LIBRARY_SECTION = 20,
    GRAPHICS_LAYER_LIBRARY_SAMPLER = 19,
    GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_STATE = 23,
    GRAPHICS_LAYER_LIBRARY_RANGE_OF_ADDRESSES = 26,
    GRAPHICS_LAYER_LIBRARY_MAP_TILES = 27,
};

// The buffer over these pages (metal4_memory.h). It is in no residency set.
typedef struct SeamsLibraryBufferOverPages {
    uint64_t address, byteCount;
    // SeamsBufferOverPagesStatus; `buffer` is 0 unless it is 0.
    uint64_t status, buffer, gpuAddress;
} SeamsLibraryBufferOverPages;

// A texture buffer over a buffer the library made (metal4_memory.h).
typedef struct SeamsLibraryTextureBuffer {
    uint64_t buffer, byteOffset, texelCount, texelByteCount, pixelFormat, written;
    // SeamsTextureBufferStatus; `texture` is 0 unless it is 0.
    uint64_t status, texture, resourceId;
} SeamsLibraryTextureBuffer;

// A texture of one texel of zeros (metal4_heap_textures.h), resident from its making.
typedef struct SeamsLibraryTextureOfNothing {
    uint64_t shape, numbers;
    // SeamsHeapTextureStatus; `texture` is 0 unless it is 0.
    uint64_t status, texture, resourceId;
} SeamsLibraryTextureOfNothing;

// Pages of the game's (metal4_memory.h, seamsMakeASection), in no residency set.
typedef struct SeamsLibrarySection {
    uint64_t byteCount;
    // `buffer` is 0 where the device gave none; `bytes` is where the CPU has the pages.
    uint64_t buffer, gpuAddress, bytes;
} SeamsLibrarySection;

// Addresses for the GPU (metal4_memory.h, seamsMakeARangeOfAddresses), resident from their making.
typedef struct SeamsLibraryRangeOfAddresses {
    uint64_t byteCount;
    // `buffer` is 0 where the device gave none; `longest` is how long a range can be.
    uint64_t buffer, gpuAddress, longest;
} SeamsLibraryRangeOfAddresses;

// What tiles of a range show from the next commit on (metal4_memory.h, seamsMapTiles).
typedef struct SeamsLibraryMapTiles {
    // `section` 0: nothing. `tiles`: `count` SeamsTilesMapped.
    uint64_t range, section, tiles, count, areMapped;
} SeamsLibraryMapTiles;

enum { GRAPHICS_LAYER_LIBRARY_SAMPLER_WORD_COUNT = 12 };

// A sampler from the layer's words (metal4_samplers.h).
typedef struct SeamsLibrarySampler {
    uint64_t words[GRAPHICS_LAYER_LIBRARY_SAMPLER_WORD_COUNT];
    // SeamsSamplerStatus; `sampler` is 0 unless it is 0.
    uint64_t status, sampler, resourceId;
} SeamsLibrarySampler;

enum { GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_WORD_COUNT = 16 };

// A depth-stencil state from the layer's words (metal4_depth_stencil.h). It stands as long as
// the device: a list names it by the handle, and nobody gives it back.
typedef struct SeamsLibraryDepthStencilState {
    uint64_t words[GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_WORD_COUNT];
    // SeamsDepthStencilStatus; `state` is 0 unless it is 0.
    uint64_t status, state;
} SeamsLibraryDepthStencilState;

int32_t graphics_layer_library_buffer_over_pages(void *words);
int32_t graphics_layer_library_texture_buffer(void *words);
int32_t graphics_layer_library_texture_of_nothing(void *words);
int32_t graphics_layer_library_sampler(void *words);
int32_t graphics_layer_library_section(void *words);
int32_t graphics_layer_library_range_of_addresses(void *words);
int32_t graphics_layer_library_map_tiles(void *words);
int32_t graphics_layer_library_depth_stencil_state(void *words);
