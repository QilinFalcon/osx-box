// The program that draws a picture into a target: one triangle over the whole viewport, the
// picture read between its texels where the target has another size. Our own, of a few lines:
// no program of the game does this, the game hands its picture to the console.
#pragma once
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// The fragment stage reads the picture at texture binding 0 of its argument table.
enum { GRAPHICS_LAYER_PICTURE_PROGRAM_TEXTURE_BINDING_COUNT = 1 };

// What becomes of the colours on their way. A picture for sRGB in a layer of the wide range
// (BT.2100 PQ) is written with its white at the desktop's.
typedef enum SeamsColours {
    GRAPHICS_LAYER_COLOURS_AS_THEY_ARE,
    GRAPHICS_LAYER_COLOURS_FROM_SRGB_TO_PQ,
} SeamsColours;

// The pipeline for one colour target of `targetFormat`, drawn with three vertices. Nil if the
// device did not make it.
id<MTLRenderPipelineState> _Nullable graphics_layer_metal4_make_picture_pipeline(id<MTLDevice> device, MTLPixelFormat targetFormat,
                                                                                SeamsColours colours);

// The same triangle for a picture laid over the frame: colours multiplied by their alpha,
// blended over what the target holds.
id<MTLRenderPipelineState> _Nullable graphics_layer_metal4_make_overlay_pipeline(id<MTLDevice> device, MTLPixelFormat targetFormat,
                                                                                SeamsColours colours);

NS_ASSUME_NONNULL_END
