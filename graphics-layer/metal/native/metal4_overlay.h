// What the layer itself lays over a frame it shows, the made frames too: the picture another
// process of the user's writes into a shared file (the trainer menu), and the panel of figures
// (metal4_panel.h). Neither is asked by the game.
//
// The file (named by the environment, WINMAC_METAL_PICTURE, as the host of the game had it):
// 4096 bytes of words of 32 bits (magic, sequence, x, y, width, height, the drawable's width
// and height, slot), then two slots of 3840 x 2160 texels of BGRA, 8 bits each, colours
// multiplied by alpha. The writer makes the sequence odd while it writes; an even sequence
// that differs from the last one read is a new picture, in the slot named, at x and y in the
// drawable's pixels; width or height 0 is no picture. The drawable's size is written back.
//
// The panel says twice a second what was counted since; it is drawn on a thread of its own.
//
// The textures are resident on the layer's queue and given back when replaced.
#pragma once
#import <Metal/Metal.h>
#include <stdbool.h>
#include <stdint.h>
#import "metal4_queue.h"

NS_ASSUME_NONNULL_BEGIN

enum { GRAPHICS_LAYER_OVERLAY_MOST_PICTURES = 3 };

typedef struct SeamsOverlayPicture {
    __unsafe_unretained id<MTLTexture> texture;
    // The top left corner, in the drawable's pixels.
    uint32_t x, y;
} SeamsOverlayPicture;

// What the layer knows of the game's last frame. The pipelines are those of the panel.
typedef struct SeamsSaidOfAFrame {
    uint64_t draws, triangles, renderPasses, computePasses;
    uint64_t pipelinesMade, pipelinesAsked;
} SeamsSaidOfAFrame;

// One user at a time: the thread that shows the frames.
@interface SeamsOverlay : NSObject
// `pathOfThePictureFile` nil: no picture of another process. `withThePanel`: the panel is shown
// from the start.
- (instancetype)initWithDevice:(id<MTLDevice>)device
                         queue:(SeamsQueue *)queue
          pathOfThePictureFile:(nullable const char *)pathOfThePictureFile
                withThePanel:(bool)withThePanel;
// Any thread may change it; the next frame follows. Hidden, nothing is counted or drawn for it.
@property(atomic) bool panelIsShown;
// The menu of settings (metal4_menu.h) in the middle of the frames from the next one on, with the
// row `selected` marked; nil takes it away. Any thread.
- (void)showTheMenu:(nullable NSString *)text selected:(uint32_t)selected;
// A frame of the game's is shown at `seconds` of any clock that only grows, with or without a
// made frame in front of it.
- (void)aFrameIsShownAt:(double)seconds withAMadeFrame:(bool)withAMadeFrame said:(SeamsSaidOfAFrame)said;
// The pictures to lay over a drawable of this size, in their order. They stay alive until the
// next call.
- (NSUInteger)pictures:(SeamsOverlayPicture[_Nonnull GRAPHICS_LAYER_OVERLAY_MOST_PICTURES])pictures
    forADrawableOfWidth:(uint32_t)width
                 height:(uint32_t)height;
@end

NS_ASSUME_NONNULL_END
