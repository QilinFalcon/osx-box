// A depth-stencil state made from the words of the layer's description of one
// (`DepthStencilDescription::words` of src/depth_stencil.rs): every number is Metal's own.
// Whoever records pass lists has it made once for each description and names it in a fixed
// state by the handle its host gave it.
#pragma once
#import <Metal/Metal.h>

// The words of a face: whether it tests stencil, then what the stencil does when its test
// fails, when the depth test fails, when both pass; its compare; its read mask and write mask.
// All zero behind a face that does not test.
enum { GRAPHICS_LAYER_STENCIL_FACE_WORD_COUNT = 7 };

// The words, in their order.
enum {
    GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_COMPARE = 0,
    GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_WRITE = 1,
    GRAPHICS_LAYER_DEPTH_STENCIL_FRONT_FACE = 2,
    GRAPHICS_LAYER_DEPTH_STENCIL_BACK_FACE = 9,
    GRAPHICS_LAYER_DEPTH_STENCIL_WORD_COUNT = 16,
};
_Static_assert(GRAPHICS_LAYER_DEPTH_STENCIL_BACK_FACE == GRAPHICS_LAYER_DEPTH_STENCIL_FRONT_FACE + GRAPHICS_LAYER_STENCIL_FACE_WORD_COUNT &&
                   GRAPHICS_LAYER_DEPTH_STENCIL_WORD_COUNT == GRAPHICS_LAYER_DEPTH_STENCIL_BACK_FACE + GRAPHICS_LAYER_STENCIL_FACE_WORD_COUNT,
               "a face follows the other");

typedef enum SeamsDepthStencilStatus {
    SeamsDepthStencilMade = 0,
    // A word is none of Metal's numbers for its place.
    SeamsDepthStencilWordsDescribeNone = 1,
    SeamsDepthStencilRefusedByTheDevice = 2,
} SeamsDepthStencilStatus;

id<MTLDepthStencilState> _Nullable seamsMakeDepthStencilState(id<MTLDevice> _Nonnull device,
                                                              const uint64_t words[_Nonnull GRAPHICS_LAYER_DEPTH_STENCIL_WORD_COUNT],
                                                              SeamsDepthStencilStatus *_Nonnull status);
