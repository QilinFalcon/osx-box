// The test of the frame between by ps5-fgng's passes (`encodeFgngBefore` in metal4_frames_between.m), through the
// two calls the game's frame makes: the upscale keeps depth and motion, the present has the frame made. The planes of
// every frame are the caller's bytes, and the made frame comes back as bytes, so a test holds it against a picture kept
// from before: whatever is changed behind the two calls (the passes, their buffers, how they are encoded), the same
// planes must give the same frame.
//
// Every command buffer is waited for before the next is sent, and one the GPU does not finish in time ends the
// process, as in test_host_upscale.h.
#pragma once
#include <stdbool.h>
#include <stdint.h>

typedef enum SeamsFgngTestStopped {
    GRAPHICS_LAYER_FGNG_TEST_RAN_TO_ITS_END = 0,
    // The process has no valid code signature: nothing was sent to the GPU.
    GRAPHICS_LAYER_FGNG_TEST_NO_VALID_SIGNATURE = 1,
    GRAPHICS_LAYER_FGNG_TEST_NO_METAL4_DEVICE = 2,
    GRAPHICS_LAYER_FGNG_TEST_SOMETHING_WAS_NOT_MADE = 3,
    GRAPHICS_LAYER_FGNG_TEST_GPU_ERROR = 4,
    GRAPHICS_LAYER_FGNG_TEST_OUT_OF_TIME = 5,
} SeamsFgngTestStopped;

// One frame of the game. A size may differ from the frame before's, as when the game changes its resolution.
typedef struct SeamsFgngTestFrame {
    // In: the finished picture, RGBA8 with the game's alpha marks, rows from the top (display size); the depth, a float
    // a texel, and the motion, two half floats a texel (render size).
    const uint8_t *picture;
    const float *depth;
    const uint16_t *motion;
    // Out: the made frame, RGBA8 of the display size, where one was made; the caller's room for it.
    uint8_t *made;
    // Out: the GPU's time for the command buffer that made it, in milliseconds (0 where it was not told).
    double gpuMilliseconds;
    uint32_t renderWidth, renderHeight, displayWidth, displayHeight;
    float motionScaleX, motionScaleY;
    // In: the depth is a plain texture of floats (R32Float), not a depth texture.
    uint8_t depthIsPlain;
    // In: the game says nothing joins this frame to the one before.
    uint8_t historyIsDropped;
    // In: no upscale ran in this frame, so nothing was kept for the frame between.
    uint8_t nothingIsKept;
    // In: which of the game's two back buffers the picture is in. The game uses them in turn; the same one twice
    // makes the layer copy the picture before.
    uint8_t backBuffer;
    // Out: a frame was made.
    uint32_t wasMade;
} SeamsFgngTestFrame;

typedef struct SeamsFgngTestAnswers {
    uint32_t stopped; // SeamsFgngTestStopped
    uint32_t stepsSentToTheGpu;
    // The words of the frames between's results (metal4_frames_between.h), in their order.
    uint64_t results[7];
} SeamsFgngTestAnswers;

// Runs `frames` in their order through one maker of frames between, with its passes read from `root` (a folder of
// Metal sources, as fgng-ps5/metal), which it puts into the environment's `GRAPHICS_LAYER_FGNG_ROOT`.
SeamsFgngTestAnswers graphics_layer_fgng_test_run(SeamsFgngTestFrame *frames, uint32_t frameCount, const char *root, uint32_t stepTimeoutMilliseconds,
                                                  uint32_t wholeTimeoutMilliseconds);
