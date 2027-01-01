#import "metal4_memory_tally.h"
#import "metal4_screen.h"
#import "metal4_picture_program.h"
#import "metal4_stalls.h"
#import "metal4_film.h"
#import <CoreGraphics/CoreGraphics.h>

// One is on its way to the screen, one is drawn by the GPU, one is asked for.
enum { FRAMES_OF_PICTURES = 3 };
static const uint64_t kLongestWaitInMilliseconds = 1000;
// A choice, not measured: a longer time between two frames is a halt (a loading screen, a
// pause of the process) and no pace.
static const double kLongestTimeBetweenFrames = 0.1;
// A choice: how many frames the pace is averaged over.
static const double kFramesOfThePace = 8;

@interface SeamsPicturesOfAFrame ()
@property(nonatomic, nullable) id<MTLTexture> made, picture;
// The last commit of the screen's queue that reads them.
@property(nonatomic) uint64_t lastRead;
@end
@implementation SeamsPicturesOfAFrame
@end

// The shortest wait after which a picture has stood for the whole steps of the main display
// nearest to `seconds`. A picture changes only at a step: 18 ms asked for as they are stand
// for 25 on a display of 120 Hz, and the frame before for the 8 left.
static double inStepsOfTheDisplay(double seconds) {
    CGDisplayModeRef mode = CGDisplayCopyDisplayMode(CGMainDisplayID());
    double stepsASecond = mode ? CGDisplayModeGetRefreshRate(mode) : 0;
    CGDisplayModeRelease(mode);
    if (stepsASecond <= 0 || seconds <= 0) return seconds;
    return (fmax(round(seconds * stepsASecond), 1) - 0.5) / stepsASecond;
}

@implementation SeamsScreen {
    id<MTLDevice> _device;
    SeamsQueue *_gamesQueue, *_queue;
    id<MTL4ArgumentTable> _table;
    // Taken by one thread and given back by the other, under the object's lock; `_isFree`
    // counts them.
    NSMutableArray<SeamsPicturesOfAFrame *> *_free;
    dispatch_semaphore_t _isFree;
    dispatch_queue_t _showing;
    _Atomic(uint64_t) _lastHandedOver;
    // Of the showing thread.
    id<MTLRenderPipelineState> _pipeline;
    MTLPixelFormat _formatOfThePipeline;
    double _theFrameBeforeWasFinishedAt, _pace;
    // GRAPHICS_LAYER_PACE_BY_THE_SCREEN=1: the time a made frame is asked to stand is set right by what the screen
    // did. `presentAfterMinimumDuration` counts from when the present is scheduled, not from when the made frame
    // was lit, so the two can come out closer or farther than asked. The times both were on the screen
    // (`presentedTime`) say by how much; the next pair is asked for that much more or less, a millisecond at most
    // a pair, never under -4 ms nor over 10 ms or half of what is wanted.
    _Atomic(double) _correctionOfThePace;
    _Atomic(double) _madeWasOnTheScreenAt;
    _Atomic(double) _wantedBetweenThePair;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device gamesQueue:(SeamsQueue *)gamesQueue {
    if (!(self = [super init])) return nil;
    _device = device;
    _gamesQueue = gamesQueue;
    _queue = [[SeamsQueue alloc] initWithDevice:device];
    MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
    descriptor.maxTextureBindCount = GRAPHICS_LAYER_PICTURE_PROGRAM_TEXTURE_BINDING_COUNT;
    _table = [device newArgumentTableWithDescriptor:descriptor error:nil];
    if (!_queue || !_table) return nil;
    _free = [NSMutableArray new];
    for (int frame = 0; frame < FRAMES_OF_PICTURES; frame++) [_free addObject:[SeamsPicturesOfAFrame new]];
    // Made empty and raised: a semaphore must not go below the count it was made with.
    _isFree = dispatch_semaphore_create(0);
    for (int frame = 0; frame < FRAMES_OF_PICTURES; frame++) dispatch_semaphore_signal(_isFree);
    _showing = dispatch_queue_create(
        "seams screen", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL_WITH_AUTORELEASE_POOL, QOS_CLASS_USER_INTERACTIVE, 0));
    return self;
}

- (nullable NSError *)firstError { return _queue.firstError; }

- (nullable id<MTLTexture>)textureOf:(MTLPixelFormat)format size:(CGSize)size inPlaceOf:(nullable id<MTLTexture>)before {
    if (before) {
        [_gamesQueue giveBack:before];
        [_queue giveBack:before];
    }
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
                                                                                          width:(NSUInteger)size.width
                                                                                         height:(NSUInteger)size.height
                                                                                      mipmapped:NO];
    descriptor.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
    descriptor.storageMode = MTLStorageModePrivate;
    id<MTLTexture> texture = [_device newTextureWithDescriptor:descriptor];
    seamsMemoryNote(SeamsMemoryScreen, texture, _device, texture.allocatedSize);
    if (texture) {
        [_gamesQueue makeResident:texture];
        [_queue makeResident:texture];
    }
    return texture;
}

- (nullable SeamsPicturesOfAFrame *)picturesFor:(CAMetalLayer *)layer {
    const CGSize size = layer.drawableSize;
    if (size.width < 1 || size.height < 1) return nil;
    const double from = CACurrentMediaTime();
    long isLate = dispatch_semaphore_wait(_isFree, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(kLongestWaitInMilliseconds * NSEC_PER_MSEC)));
    if (isLate) return nil;
    SeamsPicturesOfAFrame *pictures;
    @synchronized(self) {
        pictures = _free.firstObject;
        [_free removeObjectAtIndex:0];
    }
    bool isStillRead = ![_queue waitForCommit:pictures.lastRead milliseconds:kLongestWaitInMilliseconds];
    seamsNoteAWaitForPictures(CACurrentMediaTime() - from);
    id<MTLTexture> before = pictures.picture;
    if (!isStillRead && (before.width != (NSUInteger)size.width || before.height != (NSUInteger)size.height || before.pixelFormat != layer.pixelFormat)) {
        pictures.picture = [self textureOf:layer.pixelFormat size:size inPlaceOf:before];
        pictures.made = [self textureOf:layer.pixelFormat size:size inPlaceOf:pictures.made];
    }
    if (isStillRead || !pictures.picture || !pictures.made) {
        [self giveBack:pictures];
        return nil;
    }
    return pictures;
}

- (void)giveBack:(SeamsPicturesOfAFrame *)pictures {
    @synchronized(self) {
        [_free addObject:pictures];
    }
    dispatch_semaphore_signal(_isFree);
}

- (void)show:(SeamsPicturesOfAFrame *)pictures
    withAMadeFrame:(bool)withAMadeFrame
                on:(CAMetalLayer *)layer
            behind:(uint64_t)commit
             shown:(_Atomic(uint64_t) *)shown
          notShown:(_Atomic(uint64_t) *)notShown
        noDrawable:(_Atomic(uint64_t) *)noDrawable {
    atomic_store(&_lastHandedOver, commit);
    dispatch_async(_showing, ^{
        // One the GPU does not finish has an error, which the game's queue says.
        if ([self->_gamesQueue waitForCommit:commit milliseconds:kLongestWaitInMilliseconds]) {
            double aMadeFrameStands = inStepsOfTheDisplay([self halfThePaceAt:CACurrentMediaTime()]);
            uint64_t last = atomic_load(&self->_lastHandedOver);
            bool theNextIsFinished = last > commit && self->_gamesQueue.finishedCommit >= last;
            static int byTheScreen = -1;
            if (byTheScreen < 0) byTheScreen = getenv("GRAPHICS_LAYER_PACE_BY_THE_SCREEN") != NULL;
            if (byTheScreen && aMadeFrameStands > 0) {
                atomic_store(&self->_wantedBetweenThePair, aMadeFrameStands);
                aMadeFrameStands = fmax(0.004, fmin(0.035, aMadeFrameStands + atomic_load(&self->_correctionOfThePace)));
            }
            bool madeIsShown = withAMadeFrame && !theNextIsFinished && [self put:pictures.made of:pictures on:layer after:0 commit:commit];
            if (withAMadeFrame) atomic_fetch_add_explicit(madeIsShown ? shown : notShown, 1, memory_order_relaxed);
            if (![self put:pictures.picture of:pictures on:layer after:madeIsShown ? aMadeFrameStands : 0 commit:commit])
                atomic_fetch_add_explicit(noDrawable, 1, memory_order_relaxed);
        }
        [self giveBack:pictures];
    });
}

- (void)waitUntilAllAreShown {
    dispatch_sync(_showing, ^{
        [self->_queue waitForCommit:self->_queue.lastCommit milliseconds:kLongestWaitInMilliseconds];
    });
}

// Half the time between two frames, averaged, with one finished at `now`; 0 for the first.
- (double)halfThePaceAt:(double)now {
    if (_theFrameBeforeWasFinishedAt > 0) {
        double since = fmin(now - _theFrameBeforeWasFinishedAt, kLongestTimeBetweenFrames);
        _pace = _pace > 0 ? _pace + (since - _pace) / kFramesOfThePace : since;
    }
    _theFrameBeforeWasFinishedAt = now;
    return _pace / 2;
}

// Presents `texture`, one of `pictures`, once the picture before has stood for `seconds`.
// False where there is no drawable, pipeline or command buffer for it.
- (bool)put:(id<MTLTexture>)texture
         of:(SeamsPicturesOfAFrame *)pictures
         on:(CAMetalLayer *)layer
      after:(double)seconds
     commit:(uint64_t)commit {
    id<CAMetalDrawable> drawable = [layer nextDrawable];
    if (!drawable) return false;
    MTLPixelFormat format = drawable.texture.pixelFormat;
    if (!_pipeline || _formatOfThePipeline != format) {
        _pipeline = graphics_layer_metal4_make_picture_pipeline(_device, format, GRAPHICS_LAYER_COLOURS_AS_THEY_ARE);
        _formatOfThePipeline = format;
    }
    SeamsOpenCommandBuffer *open = _pipeline ? [_queue openCommandBuffer] : nil;
    if (!open) return false;
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    pass.colorAttachments[0].texture = drawable.texture;
    pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    // What a drawable is rendered into and presented with (CAMetalLayer.h).
    if (layer.residencySet) [open.commandBuffer useResidencySet:layer.residencySet];
    id<MTL4RenderCommandEncoder> encoder = [open.commandBuffer renderCommandEncoderWithDescriptor:pass];
    [encoder setRenderPipelineState:_pipeline];
    [_table setTexture:texture.gpuResourceID atIndex:0];
    [encoder setArgumentTable:_table atStages:MTLRenderStageFragment];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
    // The queue waits for a drawable in front of the commit and hands it on behind it.
    [_queue.metalQueue waitForDrawable:drawable];
    pictures.lastRead = [_queue commit:open];
    [_queue.metalQueue signalDrawable:drawable];
    seamsSayWhenItIsOnTheScreen(drawable, commit, texture == pictures.made);
    seamsFilmWhenItIsOnTheScreen(drawable);
    if (atomic_load(&_wantedBetweenThePair) > 0) {
        const bool isMade = texture == pictures.made;
        __weak SeamsScreen *weak = self;
        [drawable addPresentedHandler:^(id<MTLDrawable> shown) {
            SeamsScreen *screen = weak;
            const double at = shown.presentedTime;
            if (!screen || at <= 0) return;
            if (isMade) {
                atomic_store(&screen->_madeWasOnTheScreenAt, at);
                return;
            }
            const double madeAt = atomic_exchange(&screen->_madeWasOnTheScreenAt, 0.0), wanted = atomic_load(&screen->_wantedBetweenThePair);
            const double stood = at - madeAt;
            if (madeAt <= 0 || !(stood > 0 && stood < 2 * wanted)) return;
            const double off = wanted - stood;
            if (fabs(off) < 0.0005) return;
            const double step = fmax(-0.001, fmin(0.001, off * 0.2));
            atomic_store(&screen->_correctionOfThePace, fmax(-0.004, fmin(fmin(0.010, wanted * 0.5), atomic_load(&screen->_correctionOfThePace) + step)));
        }];
    }
    if (seconds > 0) [drawable presentAfterMinimumDuration:seconds];
    else [drawable present];
    return true;
}
@end
