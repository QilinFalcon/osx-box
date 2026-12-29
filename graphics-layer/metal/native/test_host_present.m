#import "test_host_present.h"
#import "metal4_present.h"
#import "test_host_state.h"
#import <objc/runtime.h>

// The presenter of a host: one, made when first asked for, alive as long as the host.
static SeamsPresenter *presenterOf(SeamsTestHostState *state) {
    static const char key;
    SeamsPresenter *presenter = objc_getAssociatedObject(state, &key);
    if (!presenter) {
        presenter = [[SeamsPresenter alloc] initWithDevice:state.device];
        objc_setAssociatedObject(state, &key, presenter, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
    return presenter;
}

SeamsTestRun graphics_layer_test_host_draw_picture(SeamsTestHost *host, uint64_t picture, uint64_t target, SeamsTestList list,
                                          uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    id<MTLTexture> pictureTexture = seamsTestTexture(state, picture), targetTexture = seamsTestTexture(state, target);
    SeamsPresenter *presenter = presenterOf(state);
    if (!pictureTexture || !targetTexture || !presenter) return run;
    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    bool isDrawn = graphics_layer_metal4_draw_picture(presenter, state.commandBuffer, list.words, list.wordCount, pictureTexture,
                                                     GRAPHICS_LAYER_COLOURS_AS_THEY_ARE, targetTexture);
    [state.commandBuffer endCommandBuffer];
    if (isDrawn) {
        seamsTestCommitAndWait(state, timeoutMilliseconds, &run);
    } else {
        [state.allocator reset];
    }
    return run;
}

// The layer's queue of a host: one, made when first asked for, alive as long as the host.
static SeamsQueue *queueOf(SeamsTestHostState *state) {
    static const char key;
    SeamsQueue *queue = objc_getAssociatedObject(state, &key);
    if (!queue) {
        queue = [[SeamsQueue alloc] initWithDevice:state.device];
        objc_setAssociatedObject(state, &key, queue, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
    return queue;
}

SeamsTestFrameEnd graphics_layer_test_host_show_frame(SeamsTestHost *host, uint64_t picture, SeamsTestList list, uint64_t *results,
                                             uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestFrameEnd end = {0};
    id<MTLTexture> pictureTexture = seamsTestTexture(state, picture);
    SeamsPresenter *presenter = presenterOf(state);
    SeamsQueue *queue = queueOf(state);
    if (!pictureTexture || !presenter || !queue) return end;
    // The picture was drawn on the host's own queue, which has been waited for.
    [queue makeResident:pictureTexture];
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.device = state.device;
    layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
    layer.drawableSize = CGSizeMake(pictureTexture.width, pictureTexture.height);
    SeamsScreen *screen = [[SeamsScreen alloc] initWithDevice:state.device gamesQueue:queue];
    const SeamsFrameToShow frame = {.layer = layer, .screen = screen, .picture = pictureTexture};
    uint64_t commit = graphics_layer_metal4_show_frame(presenter, queue, &frame, list.words, list.wordCount, (_Atomic(uint64_t) *)results);
    end.saidShown = commit != 0;
    if (commit) end.ranInTime = [queue waitForCommit:commit milliseconds:timeoutMilliseconds];
    [screen waitUntilAllAreShown];
    end.gpuReportedAnError = queue.firstError != nil || screen.firstError != nil;
    return end;
}
