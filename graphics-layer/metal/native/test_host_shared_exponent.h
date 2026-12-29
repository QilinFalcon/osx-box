// One bounded GPU case: whether a texture of 32-bit whole numbers, made with the usages the
// layer asks for one programs write (read, write, seen in another format, atomic), is read
// by a program as floats with a shared exponent through a view of the same texture: flat,
// six layers seen as a cube, and a volume. Each texture is two texels a side, filled by a
// copy of known words; one thread of a program without a loop reads one texel through the
// view and writes what it found, which a copy brings back.
#pragma once
#include <stdint.h>

enum {
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_RAN = 0,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_NO_DEVICE = 1,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SOMETHING_WAS_NOT_MADE = 2,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_PROGRAM_NOT_COMPILED = 3,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_GPU_ERROR = 4,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_OUT_OF_TIME = 5,
    // The device gave no view in the other format; `shape` says of which texture.
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_NO_VIEW = 6,
};

enum {
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_FLAT = 0,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_CUBE = 1,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_VOLUME = 2,
    GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SHAPE_COUNT = 3,
};

// The word the test puts at the texel (x, y) of the layer or slice of depth `slice`: red
// mantissa 16 * (1 + x + 2y + 4 * slice), green mantissa 256, blue 0, exponent 15, so red
// reads as its mantissa over 512, green as a half, blue as nothing.
static inline uint32_t seamsSharedExponentTestWord(uint32_t x, uint32_t y, uint32_t slice) {
    return 16u * (1u + x + 2u * y + 4u * slice) | 256u << 9 | 15u << 27;
}

typedef struct SeamsSharedExponentTestAnswers {
    uint32_t stopped;
    // The shape the test stopped at, where it did.
    uint32_t shape;
    // What the program read through each view at the texel (1, 0): of the flat texture, of
    // the second face of the cube, of the second slice of the volume. Red, green, blue, alpha.
    float read[GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SHAPE_COUNT][4];
} SeamsSharedExponentTestAnswers;

SeamsSharedExponentTestAnswers graphics_layer_shared_exponent_test_run(uint32_t timeoutMilliseconds);
