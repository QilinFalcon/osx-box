// The textures of a heap of views, made on the test host's device by the layer's own native
// code and kept resident for its queue, for the test of what a program reads through them.
#pragma once
#include "test_host.h"
#include <stdbool.h>

// The resource id of a texture of nothing of that shape and kind of numbers
// (metal4_heap_textures.h); 0 with that code's status in `status` if it was not made.
uint64_t graphics_layer_test_host_texture_of_nothing(SeamsTestHost *host, uint32_t shape, uint32_t numbers, uint32_t *status);

// The resource id of a texture buffer of `texelCount` texels of that format over the first
// bytes of the buffer the host made with that handle (metal4_memory.h); 0 with that code's
// status if it was not made.
uint64_t graphics_layer_test_host_texture_buffer_over(SeamsTestHost *host, uint64_t bufferHandle, uint64_t texelCount, uint64_t texelByteCount,
                                             uint64_t pixelFormat, uint32_t *status);

// A commit as the game makes one: `byteCount` bytes of whole pages the host maps, with the
// buffer over them (metal4_memory.h), resident for the host's queue. False if it was not made; the bytes do not count against the memory cap, so the
// host takes none over GRAPHICS_LAYER_TEST_COMMIT_MOST_BYTE_COUNT.
enum { GRAPHICS_LAYER_TEST_COMMIT_MOST_BYTE_COUNT = 1 << 20 };
bool graphics_layer_test_host_commit(SeamsTestHost *host, uint64_t byteCount, void **memory, uint64_t *gpuAddress);

// The resource id of a new texture buffer over bytes of such a commit; 0 if there is none,
// with the status of metal4_memory.h in `status`, or this where no commit holds the first byte.
enum { GRAPHICS_LAYER_TEST_TYPED_VIEW_IN_NO_COMMIT = 100 };
uint64_t graphics_layer_test_host_typed_view(SeamsTestHost *host, uint64_t address, uint64_t texelCount, uint64_t texelByteCount,
                                    uint64_t pixelFormat, bool written, uint32_t *status);

// The game releases the commit at `memory` and its last list has run: the host lets go of
// the buffer and its views, the queue holds it resident no longer, the pages are unmapped.
void graphics_layer_test_host_commit_is_gone(SeamsTestHost *host, void *memory, uint64_t byteCount);
