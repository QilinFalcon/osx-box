// The test of the layer's upscale (`metal4_upscale.h`) on a queue of the layer's (`metal4_queue.h`): small
// textures, every command buffer waited for before the next is sent, and one the GPU does not
// finish in time ends the process.
//
// What it holds the layer's encoder against is Metal's scaler alone, on a road where every
// step has a command buffer of its own: the inputs, the scaler, the reading. The encoder gets
// one command buffer a frame, with the inputs written by an encoder in front of it and the
// output read by an encoder behind it, and neither of those two orders anything: the order is
// the encoder's own.
#pragma once
#include <stdbool.h>
#include <stdint.h>

enum { GRAPHICS_LAYER_UPSCALE_TEST_FRAME_COUNT = 8, GRAPHICS_LAYER_FRAMES_BETWEEN_TEST_FRAME_COUNT = 4 };

typedef enum SeamsUpscaleTestStopped {
    GRAPHICS_LAYER_UPSCALE_TEST_RAN_TO_ITS_END = 0,
    // The process has no valid code signature: nothing was sent to the GPU.
    GRAPHICS_LAYER_UPSCALE_TEST_NO_VALID_SIGNATURE = 1,
    GRAPHICS_LAYER_UPSCALE_TEST_NO_METAL4_DEVICE = 2,
    GRAPHICS_LAYER_UPSCALE_TEST_DEVICE_HAS_NO_SCALER_FOR_METAL4 = 3,
    GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE = 4,
    GRAPHICS_LAYER_UPSCALE_TEST_GPU_ERROR = 5,
    GRAPHICS_LAYER_UPSCALE_TEST_OUT_OF_TIME = 6,
} SeamsUpscaleTestStopped;

// The frames of the test through the layer's encoder, into a texture of words (R32Uint) that
// the scaler writes as shared-exponent colour, as the game's output is kept.
typedef struct SeamsUpscaleTestRun {
    // The scaler alone wrote something, and its last picture is unlike its first.
    bool thePictureIsWrittenAndChanges;
    // Frames whose bytes equal those of the scaler alone.
    uint32_t equalFrameCount;
    uint64_t encoded, scalersMade, refused;
} SeamsUpscaleTestRun;

// The frames in between (`metal4_frames_between.h`) over GRAPHICS_LAYER_FRAMES_BETWEEN_TEST_FRAME_COUNT
// frames of the same inputs and a finished picture of bytes: the words of its results, and
// whether the last made frame holds anything.
typedef struct SeamsFramesBetweenTestRun {
    uint64_t made, interpolatorsMade, historyBegun, nothingKept, noInterpolator, usageOfATexture, noTexture;
    bool theLastMadeFrameIsWritten;
} SeamsFramesBetweenTestRun;

typedef struct SeamsUpscaleTestAnswers {
    uint32_t stopped; // SeamsUpscaleTestStopped
    uint32_t stepsSentToTheGpu;
    // As the game asks: the scaler finds the exposure. And without that: an exposure of one.
    SeamsUpscaleTestRun withTheExposureFound, withAnExposureOfOne;
    SeamsFramesBetweenTestRun framesBetween;
    // A question beside the test: does the device make a scaler whose depth input is a depth
    // of 16 bits, and with which usage of that texture. No frame is run with it.
    bool aScalerIsMadeForADepthOf16Bits;
    uint32_t usageOfADepthOf16Bits;
} SeamsUpscaleTestAnswers;

// A step the GPU does not finish in `stepTimeoutMilliseconds` ends the process with status 70
// and a line on stderr; nothing more is sent before that.
SeamsUpscaleTestAnswers graphics_layer_upscale_test_run(uint32_t stepTimeoutMilliseconds, uint32_t wholeTimeoutMilliseconds);
