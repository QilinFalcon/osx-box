// The Metal layer on the game's window, through the functions Wine's Mac driver offers for it.
#pragma once
#import <QuartzCore/CAMetalLayer.h>

NS_ASSUME_NONNULL_BEGIN

// Puts a Metal layer on the window, once: for BT.2100 PQ in the wide range, else for sRGB. The
// status as library.h has it.
uint64_t graphics_layer_library_use_window(id<MTLDevice> device, uint64_t window, bool inTheWideRange);

// Nil before there is a window: no drawable comes then. Each call also has the main thread fit
// the drawables to the window, for a later frame.
CAMetalLayer *_Nullable graphics_layer_library_layer(void);

NS_ASSUME_NONNULL_END
