// Present of sga on Metal 4 (SGA-LAYER-SPEC.md sections 47, 68). The engine's packet: a texture, a kind, a size, a frame time; it goes through the same ordered ring as the lists, and there is never more than one present waiting.
#pragma once
#import "mtl4_lists.h"
#import <QuartzCore/CAMetalLayer.h>
typedef struct { id<MTLTexture> __unsafe_unretained texture; unsigned width, height, microseconds; } Present; // microseconds: least time the picture before stays up, 0 = none (packet +0x3C)
typedef struct { unsigned presented, noDrawable, resized; } PresentCounts;
void l4_present_start(CAMetalLayer *layer, id<MTL4CommandQueue> queue);
uint64_t l4_present(Context *c, const Present *p); // on the submitting thread, after the frame's lists are committed; waits while the one before is not finished on the GPU
PresentCounts l4_present_counts(void);
