// A frame made in between two pictures of the game, by Metal's frame interpolator for Metal 4.
//
// The interpolator reads the finished picture, and the depth and the motion the picture was
// drawn from. The game hands depth and motion to its upscale in mid-frame and may draw over
// them before the frame ends, so the upscale copies both aside (`graphics_layer_metal4_keep_for_a_frame
// _between`), with what the game said of the camera; the present has the frame made from them
// (`graphics_layer_metal4_encode_the_frame_between`). The picture of the frame before the interpolator
// keeps itself (`requiresPrevColorTexture` off, macOS 27).
//
// The textures of this file are resident on the layer's queue (metal4_queue.h) and given back
// to it when others take their place.
//
// The picture is the scene alone: the game hands its interface over in a picture of its own,
// which the present lays over the made frame and over the picture alike (metal4_present.h). So
// panels and writing stand still in a made frame, and the interpolator knows of none.
#pragma once
#import <Metal/Metal.h>
#import <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#import "metal4_queue.h"

NS_ASSUME_NONNULL_BEGIN

// What the game says of the frame its upscale is of.
typedef struct SeamsViewOfAFrame {
    float nearPlane, farPlane;
    // The camera's vertical angle of view, in radians.
    float verticalAngle;
    float secondsSinceTheFrameBefore;
    float motionScaleX, motionScaleY;
    bool depthIsReversed;
    // Nothing joins this frame to the one before: no frame is made between the two.
    bool historyIsDropped;
} SeamsViewOfAFrame;

// The words of the results, which only grow. The caller owns them; they outlive every frame.
enum {
    GRAPHICS_LAYER_BETWEEN_MADE = 0,
    GRAPHICS_LAYER_BETWEEN_INTERPOLATORS_MADE = 1,
    // Encoded, and not for showing: the first picture of a history has none before it.
    GRAPHICS_LAYER_BETWEEN_HISTORY_BEGUN = 2,
    // Nothing encoded: no upscale kept anything since the last frame; the device makes no
    // interpolator for these formats and sizes; a texture lacks a usage the interpolator asks;
    // a texture of this side's own was not made.
    GRAPHICS_LAYER_BETWEEN_NOTHING_KEPT = 3,
    GRAPHICS_LAYER_BETWEEN_NO_INTERPOLATOR = 4,
    GRAPHICS_LAYER_BETWEEN_USAGE_OF_A_TEXTURE = 5,
    GRAPHICS_LAYER_BETWEEN_NO_TEXTURE = 6,
    GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT = 7,
};

// One user at a time.
@interface SeamsFramesBetween : NSObject
// Nil where the process may not use Metal's scalers (metal4_upscale.h) or the device has no
// interpolator for Metal 4.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device queue:(SeamsQueue *)queue;
@end

// Copies `depth` and `motion`, two textures of one size, aside for the frame between, behind
// everything encoded before on the queue, and keeps `view` with them. `commandBuffer` has no
// encoder open. False, counted, when nothing was kept.
bool graphics_layer_metal4_keep_for_a_frame_between(SeamsFramesBetween *framesBetween, id<MTL4CommandBuffer> commandBuffer, id<MTLTexture> depth,
                                           id<MTLTexture> motion, const SeamsViewOfAFrame *view, _Atomic(uint64_t) *results);

// Encodes the frame between the picture before and `picture` into `commandBuffer`, which has
// no encoder open, from what the last upscale kept, and orders it before what is encoded
// behind. The texture of the made frame, of the picture's size and format; nil, counted by
// reason, when there is none to show.
// A texture without the usage asked is counted as
// GRAPHICS_LAYER_BETWEEN_USAGE_OF_A_TEXTURE.
id<MTLTexture> _Nullable graphics_layer_metal4_encode_the_frame_between(SeamsFramesBetween *framesBetween, id<MTL4CommandBuffer> commandBuffer,
                                                              id<MTLTexture> picture, _Atomic(uint64_t) *results);

NS_ASSUME_NONNULL_END
