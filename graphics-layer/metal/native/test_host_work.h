#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// One commit's lists, as the Rust side recorded them.
typedef struct SeamsTestWork {
    uint64_t kind;
    const uint64_t *words;
    size_t wordCount;
    const void *uploadBytes;
    size_t uploadByteCount;
    void *results;
    uint64_t place;
    uint64_t waitsForRayStructures;
} SeamsTestWork;

// Handles of the scene: 1 is the kernel (value = value * 3 + number, with the value's address and
// the number in the argument buffer), 2 the shared buffer, 3 a texture of 4 x 4 RGBA8Unorm.
typedef struct SeamsTestWorkScene {
    void *state;
    uint64_t bufferAddress;
    const uint32_t *bufferWords;
} SeamsTestWorkScene;

SeamsTestWorkScene graphics_layer_test_work_open(void);
// The status of the lists (0 is well); `commit` is set to the number.
int32_t graphics_layer_test_work_commit(void *state, const SeamsTestWork *works, size_t count, uint64_t *commit);
// 0 once all commits have run without an error, 1 if they did not in time, 2 after an error.
int32_t graphics_layer_test_work_finish(void *state, uint32_t timeoutMilliseconds);
void graphics_layer_test_work_close(void *state);
