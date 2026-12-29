// One bounded GPU case: whether an atomic operation of a program works on a texture of
// 32-bit whole numbers made with the usages the layer asks for such a texture (read, write,
// atomic; `metal4_target_textures.m`), although the texture does not report the atomic usage
// back. One dispatch of 64 x 64 threads, each adding 1 to one texel; no loop in the program.
#pragma once
#include <stdint.h>

enum {
    GRAPHICS_LAYER_ATOMIC_TEST_RAN = 0,
    GRAPHICS_LAYER_ATOMIC_TEST_NO_DEVICE = 1,
    GRAPHICS_LAYER_ATOMIC_TEST_SOMETHING_WAS_NOT_MADE = 2,
    GRAPHICS_LAYER_ATOMIC_TEST_PROGRAM_NOT_COMPILED = 3,
    GRAPHICS_LAYER_ATOMIC_TEST_GPU_ERROR = 4,
    GRAPHICS_LAYER_ATOMIC_TEST_OUT_OF_TIME = 5,
};

typedef struct SeamsAtomicTestAnswers {
    uint32_t stopped;
    // The usage the texture reports, as Metal numbers it.
    uint32_t usageReported;
    // What the one texel holds after the dispatch: 4096 when every addition counted.
    uint32_t sum;
} SeamsAtomicTestAnswers;

SeamsAtomicTestAnswers graphics_layer_atomic_test_run(uint32_t timeoutMilliseconds);
