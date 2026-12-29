// The way of finished pictures to the screen, apart from the thread that commits the game's work.
//
// A layer has three drawables and a frame with a made frame in front of it takes two, so
// whoever takes them waits for the display. That must not be the thread the game hands its
// work to: the wait of one frame would then end the next one late. So a frame is drawn into
// pictures of this file's, in the game's queue; once the GPU has run it, a thread of this file
// takes the drawables, draws the pictures into them on a queue of its own (on the game's they
// would stand behind the work of the next frame) and presents them.
//
// The made frame comes first and stands for half the time between two frames, averaged: that
// is the pace the GPU finishes them at. Where the next frame is finished already, the made
// frame is left out and the picture comes at once, so that nothing piles up.
#pragma once
#import <QuartzCore/CAMetalLayer.h>
#include <stdatomic.h>
#import "metal4_queue.h"

NS_ASSUME_NONNULL_BEGIN

// The pictures of one frame, as large as the drawables and of their format.
API_AVAILABLE(macos(26.0))
@interface SeamsPicturesOfAFrame : NSObject
@property(nonatomic, readonly) id<MTLTexture> made, picture;
@end

// `picturesFor:` and what follows it for a frame: one thread at a time.
API_AVAILABLE(macos(26.0))
@interface SeamsScreen : NSObject
// `gamesQueue` is the queue the pictures are drawn in. Nil where the device gives no second queue.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device gamesQueue:(SeamsQueue *)gamesQueue;
// Pictures nobody reads or writes any more, resident on the game's queue. Waits a second at
// most for a frame to leave the screen's thread; nil then, and where the layer has no size.
- (nullable SeamsPicturesOfAFrame *)picturesFor:(CAMetalLayer *)layer;
// They were not drawn into.
- (void)giveBack:(SeamsPicturesOfAFrame *)pictures;
// Shows them on `layer` once the game's queue has run `commit`. A made frame counts in `shown`
// or `notShown`, a picture no drawable came for in `noDrawable`: words that live as long as the process.
- (void)show:(SeamsPicturesOfAFrame *)pictures
    withAMadeFrame:(bool)withAMadeFrame
                on:(CAMetalLayer *)layer
            behind:(uint64_t)commit
             shown:(_Atomic(uint64_t) *)shown
          notShown:(_Atomic(uint64_t) *)notShown
        noDrawable:(_Atomic(uint64_t) *)noDrawable;
// Returns when every frame handed over has gone its way. For tests.
- (void)waitUntilAllAreShown;
// The first error the GPU reported for showing a picture, or nothing.
@property(nonatomic, readonly, nullable) NSError *firstError;
@end

NS_ASSUME_NONNULL_END
