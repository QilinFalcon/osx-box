// A host for the test of streamed textures (`metal4_streamed_textures.h`, `metal4_tile_heaps.h`):
// its own device and one Metal 4 queue. It makes heaps and textures through the layer's own
// functions, gives and takes pages, writes known bytes into levels and reads them back.
//
// Bounds: every command buffer is waited for, `stepTimeoutMilliseconds` at the most; where the
// GPU has not finished one by then the process ends at once (status 70), since what the GPU
// still holds cannot be told. The memory is what the test asks for: its heaps and textures.
#pragma once
#include <stdbool.h>
#include <stdint.h>

typedef struct SeamsStreamedHost SeamsStreamedHost;

// NULL if this Mac has no Metal 4 device.
SeamsStreamedHost *graphics_layer_streamed_host_create(uint32_t stepTimeoutMilliseconds);
void graphics_layer_streamed_host_destroy(SeamsStreamedHost *host);
uint32_t graphics_layer_streamed_host_command_buffers_sent(const SeamsStreamedHost *host);

typedef struct SeamsStreamedHostMeasures {
    uint64_t givesPagesOfAHeap; // 0 or 1
    uint64_t tileByteCount;
} SeamsStreamedHostMeasures;

SeamsStreamedHostMeasures graphics_layer_streamed_host_measures(SeamsStreamedHost *host, uint32_t pageKibibyteCount);

// A heap of the layer's making, by its handle; 0 where none was made.
uint64_t graphics_layer_streamed_host_heap(SeamsStreamedHost *host, uint32_t tileCount, uint32_t pageKibibyteCount);
void graphics_layer_streamed_host_let_a_heap_go(SeamsStreamedHost *host, uint64_t heap);
// The bytes of GPU memory the device says are allocated now.
uint64_t graphics_layer_streamed_host_allocated_byte_count(SeamsStreamedHost *host);

typedef struct SeamsStreamedHostTexture {
    uint64_t handle;   // 0 where none was made
    uint32_t status;   // SeamsStreamedTextureStatus
    uint32_t isSparse; // 0 or 1
    uint32_t tileWidth, tileHeight;
    uint32_t firstLevelInTheTail;
    uint32_t tailTileCount;
    uint32_t sparseTier;         // the texture's own number for what a sparse texture can do here; 0 for a plain one
    uint32_t unusedPadding;
    uint64_t allocatedByteCount; // of the texture itself, as Metal says it
} SeamsStreamedHostTexture;

SeamsStreamedHostTexture graphics_layer_streamed_host_texture(SeamsStreamedHost *host, const uint64_t *words, uint32_t pageKibibyteCount);
void graphics_layer_streamed_host_let_a_texture_go(SeamsStreamedHost *host, uint64_t texture);
uint32_t graphics_layer_streamed_host_tile_count_of_a_level(SeamsStreamedHost *host, uint64_t texture, uint32_t level);
// One change of the pages of a texture (`seamsChangeTheTilesOfATexture`): `gives` are pairs of a
// level and the first of its tiles in `heap`, `takenLevels` the levels that lose theirs.
// Returns how many levels changed.
uint32_t graphics_layer_streamed_host_change_the_tiles(SeamsStreamedHost *host, uint64_t texture, uint64_t heap, const uint32_t *gives,
                                              uint32_t giveCount, const uint32_t *takenLevels, uint32_t takeCount);

// Shared memory of `byteCount` bytes that a list names by the handle returned (a buffer of
// SeamsHost.buffer) and the caller fills at `*bytes`. 0 where the device gives none.
uint64_t graphics_layer_streamed_host_staging(SeamsStreamedHost *host, uint64_t byteCount, uint8_t **bytes);
void graphics_layer_streamed_host_let_a_staging_go(SeamsStreamedHost *host, uint64_t staging);

enum { SeamsStreamedHostListWithAGpuError = 1000 };
// Encodes a compute list of the layer's (`graphics_layer_metal4_encode_compute_list`: its copies name
// the textures and stagings of this host by their handles) into one command buffer, commits
// it and waits. A SeamsListStatus, or SeamsStreamedHostListWithAGpuError.
uint32_t graphics_layer_streamed_host_commit_a_list(SeamsStreamedHost *host, const uint64_t *words, uint64_t wordCount);

typedef struct SeamsStreamedHostView {
    uint32_t made; // 0 or 1
    uint32_t width, height, levelCount;
} SeamsStreamedHostView;

SeamsStreamedHostView graphics_layer_streamed_host_view_from(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel);

typedef enum SeamsStreamedHostLevelsStatus {
    SeamsStreamedHostLevelsDone = 0,
    SeamsStreamedHostLevelsOfNoSuchTexture = 1,
    SeamsStreamedHostLevelsOfAFormatTheHostCannotCount = 2,
    SeamsStreamedHostLevelsWithoutABuffer = 3,
    SeamsStreamedHostLevelsWithAGpuError = 4,
} SeamsStreamedHostLevelsStatus;

typedef struct SeamsStreamedHostLevels {
    uint32_t status; // SeamsStreamedHostLevelsStatus
    uint64_t byteCount;
    // For a reading: how many bytes are not the ones the writing of the same `seed` put there.
    uint64_t differentByteCount;
} SeamsStreamedHostLevels;

// Writes bytes made from `seed` into the levels from `firstLevel` up to `endLevel`, in one
// command buffer that waits for the changes of pages made before it.
SeamsStreamedHostLevels graphics_layer_streamed_host_write_levels(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel,
                                                         uint32_t endLevel, uint32_t seed);
// Copies the same levels out and compares them with what `seed` makes.
SeamsStreamedHostLevels graphics_layer_streamed_host_read_levels(SeamsStreamedHost *host, uint64_t texture, uint32_t firstLevel,
                                                        uint32_t endLevel, uint32_t seed);
