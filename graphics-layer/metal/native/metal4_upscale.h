// One upscale by Metal's temporal scaler for Metal 4, as its words say (`src/upscale.rs`).
//
// The scaler takes a command buffer and gives no encoder, so this encodes with no encoder
// open: an empty encoder with a queue barrier of device visibility, the scaler, another such
// encoder. The first makes the scaler's work wait for everything encoded before on the queue
// and see what it wrote; the second does the same for everything encoded behind. Held on this
// Mac by the test (`test_host_upscale.h`): eight frames equal by bytes to the scaler alone on a
// road where every step is waited for.
//
// The scaler is kept with its history from one upscale to the next and made anew when formats
// or sizes differ (the one before lives until the next is replaced: a command buffer not yet
// run may hold its work), or when the words ask otherwise who finds the exposure: the scaler in the
// picture, or nobody, and it is given one texel holding 1.0.
#pragma once

#import <Metal/Metal.h>
#import <stdatomic.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#import "metal4_frames_between.h"

NS_ASSUME_NONNULL_BEGIN

enum {
    GRAPHICS_LAYER_UPSCALE_COLOUR = 0,
    GRAPHICS_LAYER_UPSCALE_DEPTH = 1,
    GRAPHICS_LAYER_UPSCALE_MOTION = 2,
    GRAPHICS_LAYER_UPSCALE_OUTPUT = 3,
    // Width in the low half, height in the high half.
    GRAPHICS_LAYER_UPSCALE_INPUT_SIZE = 4,
    GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE = 5,
    // Two floats by their bits: x in the low half, y in the high half.
    GRAPHICS_LAYER_UPSCALE_JITTER = 6,
    GRAPHICS_LAYER_UPSCALE_MOTION_SCALE = 7,
    GRAPHICS_LAYER_UPSCALE_FLAGS = 8,
    // What the game says of the camera and the frame, which the scaler takes none of and a
    // frame in between is made with (metal4_frames_between.h). Floats by their bits: the near
    // plane in the low half, the far plane in the high half;
    GRAPHICS_LAYER_UPSCALE_CAMERA_PLANES = 9,
    // the vertical angle of view in radians in the low half, the seconds since the frame
    // before in the high half.
    GRAPHICS_LAYER_UPSCALE_ANGLE_AND_FRAME_TIME = 10,
    GRAPHICS_LAYER_UPSCALE_WORD_COUNT = 11,
};

enum {
    GRAPHICS_LAYER_UPSCALE_HISTORY_IS_DROPPED = 1,
    GRAPHICS_LAYER_UPSCALE_DEPTH_IS_REVERSED = 2,
    // The scaler finds the exposure in the picture; without this it is given a texel of 1.0.
    GRAPHICS_LAYER_UPSCALE_EXPOSURE_IS_FOUND_BY_THE_SCALER = 4,
};

// The words of the results, which only grow. The caller owns them; they outlive every upscale.
enum {
    GRAPHICS_LAYER_UPSCALE_ENCODED = 0,
    GRAPHICS_LAYER_UPSCALE_SCALERS_MADE = 1,
    // Not encoded: nothing of the upscale reached the GPU.
    GRAPHICS_LAYER_UPSCALE_REFUSED_WORDS = 2,
    GRAPHICS_LAYER_UPSCALE_REFUSED_NO_TEXTURE = 3,
    GRAPHICS_LAYER_UPSCALE_REFUSED_SIZE_OF_A_TEXTURE = 4,
    GRAPHICS_LAYER_UPSCALE_REFUSED_NO_SCALER = 5,
    GRAPHICS_LAYER_UPSCALE_REFUSED_USAGE_OF_A_TEXTURE = 6,
    // The GPU reported an error for a commit before this one. The scaler's network asserts, and the
    // process ends, where it is run after that: nothing of the scaler is encoded from then on.
    GRAPHICS_LAYER_UPSCALE_REFUSED_AFTER_A_FAILED_COMMIT = 7,
    GRAPHICS_LAYER_UPSCALE_RESULT_WORD_COUNT = 8,
};

typedef struct SeamsUpscaleHost {
    void *_Nullable context;
    // The texture of a handle; nil for one the host does not know.
    id<MTLTexture> _Nullable (*_Nonnull texture)(void *_Nullable context, uint64_t handle);
} SeamsUpscaleHost;

// Whether this process may use the scaler: it has a valid code signature. The host of the game
// found GPU work of the scaler that never ended in a process without one, and a hung GPU takes
// the window server with it. Asked before anything of the scaler's is made.
bool graphics_layer_metal4_the_scaler_may_be_used(void);

// The scaler and what it is given beside the game's textures, resident on the layer's queue.
// One user at a time.
@interface SeamsUpscaler : NSObject
// Nil where the process may not use the scaler or the device has none for Metal 4.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device queue:(SeamsQueue *)queue;
@property(nonatomic, readonly) id<MTLDevice> device;
@property(nonatomic, readonly) id<MTL4CommandQueue> metalQueue;
@end

// Who makes the frames in between, with the words of its results; `framesBetween` nil where
// none are made.
typedef struct SeamsFramesBetweenOfAnUpscale {
    SeamsFramesBetween *__unsafe_unretained _Nullable framesBetween;
    _Atomic(uint64_t) *_Nullable results;
} SeamsFramesBetweenOfAnUpscale;

// Encodes the upscale of `words` into `commandBuffer`, which has no encoder open. False, with
// the reason counted in `results`, when nothing was encoded. Where `between` names who makes
// frames in between, the depth and motion of the upscale are kept there.
bool graphics_layer_metal4_encode_upscale(SeamsUpscaler *upscaler, id<MTL4CommandBuffer> commandBuffer, const uint64_t *words, size_t wordCount,
                                 const SeamsUpscaleHost *host, SeamsFramesBetweenOfAnUpscale between, _Atomic(uint64_t) *results);

NS_ASSUME_NONNULL_END
