// Does CAMetalLayer's private lowLatency show a finished picture sooner? Presents the way the layer
// does (Metal 4, a drawable asked for once the frame is finished), 24 frames a second with a second
// picture half a frame later, blocks with the switch off and on in turn. Ends by itself.
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <stdatomic.h>
@interface CAMetalLayer (Private)
@property BOOL lowLatency;
@end
enum { BLOCKS = 12, FRAMES = 48, SKIPPED = 8, ALLOCATORS = 8 };
static const double FRAME = 1.0 / 24;
typedef struct { double asked, shown; bool second; } Row;
static Row rows[BLOCKS][FRAMES * 2];
static id<MTL4CommandQueue> queue; static id<MTL4CommandBuffer> buffer; static id<MTL4CommandAllocator> allocators[ALLOCATORS];
static id<MTLSharedEvent> done; static uint64_t commits; static _Atomic int noDrawable;
static void put(CAMetalLayer *layer, double after, float shade, Row *row) {
    id<CAMetalDrawable> drawable = [layer nextDrawable];
    if (!drawable) { atomic_fetch_add(&noDrawable, 1); return; }
    uint64_t commit = ++commits;
    if (commit > ALLOCATORS) [done waitUntilSignaledValue:commit - ALLOCATORS timeoutMS:1000];
    id<MTL4CommandAllocator> allocator = allocators[commit % ALLOCATORS]; [allocator reset];
    [buffer beginCommandBufferWithAllocator:allocator]; [buffer useResidencySet:layer.residencySet];
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    pass.colorAttachments[0].texture = drawable.texture; pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore; pass.colorAttachments[0].clearColor = MTLClearColorMake(shade, shade, shade, 1);
    [[buffer renderCommandEncoderWithDescriptor:pass] endEncoding]; [buffer endCommandBuffer];
    [queue waitForDrawable:drawable]; [queue commit:&buffer count:1]; [queue signalEvent:done value:commit]; [queue signalDrawable:drawable];
    [drawable addPresentedHandler:^(id<MTLDrawable> shown) { row->shown = shown.presentedTime; }];
    row->asked = CACurrentMediaTime(); row->second = after > 0;
    if (after > 0) [drawable presentAfterMinimumDuration:after]; else [drawable present];
}
static int upwards(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return (x > 0) - (x < 0); }
static void say(int on) {
    static double late[BLOCKS * FRAMES], apart[BLOCKS * FRAMES * 2]; int n = 0, m = 0, lost = 0;
    for (int b = on; b < BLOCKS; b += 2) for (int i = SKIPPED * 2; i < FRAMES * 2; i++) {
        Row r = rows[b][i]; if (r.shown <= 0) { lost++; continue; }
        if (!r.second) late[n++] = (r.shown - r.asked) * 1e3;
        if (rows[b][i - 1].shown > 0) apart[m++] = (r.shown - rows[b][i - 1].shown) * 1e3;
    }
    if (!n || !m) { printf("lowLatency %d: nothing shown, lost %d\n", on, lost); return; }
    double sum = 0, mean = 0, spread = 0; for (int i = 0; i < n; i++) sum += late[i]; for (int i = 0; i < m; i++) mean += apart[i] / m; for (int i = 0; i < m; i++) spread += (apart[i] - mean) * (apart[i] - mean) / m;
    qsort(late, n, sizeof(double), upwards);
    printf("lowLatency %d: present to screen mean %.2f ms, middle %.2f, 95%% under %.2f, most %.2f (%d); pictures apart %.2f ms +- %.2f; not shown %d\n", on, sum / n, late[n / 2], late[n * 95 / 100], late[n - 1], n, mean, sqrt(spread), lost);
}
int main(int count, char **words) { @autoreleasepool {
    NSApplication *app = NSApplication.sharedApplication; app.activationPolicy = NSApplicationActivationPolicyRegular;
    id<MTLDevice> device = MTLCreateSystemDefaultDevice(); queue = [device newMTL4CommandQueue]; buffer = [device newCommandBuffer]; done = [device newSharedEvent];
    for (int i = 0; i < ALLOCATORS; i++) allocators[i] = [device newCommandAllocator];
    int mode = count > 1 ? atoi(words[1]) : 0;
    NSWindow *window = [[NSWindow alloc] initWithContentRect:mode == 2 ? NSScreen.mainScreen.frame : NSMakeRect(100, 100, 1280, 720) styleMask:mode == 2 ? NSWindowStyleMaskBorderless : NSWindowStyleMaskTitled | NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    window.title = @"low latency test, closes by itself"; CAMetalLayer *layer = [CAMetalLayer layer]; layer.device = device; layer.pixelFormat = MTLPixelFormatBGRA8Unorm; layer.drawableSize = CGSizeMake(2560, 1440);
    if (![layer respondsToSelector:@selector(setLowLatency:)]) { puts("no such switch"); return 1; }
    window.contentView.layer = layer; window.contentView.wantsLayer = YES; [window makeKeyAndOrderFront:nil]; [app activateIgnoringOtherApps:YES]; layer.opaque = YES;
    if (mode == 1) { window.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary; dispatch_async(dispatch_get_main_queue(), ^{ [window toggleFullScreen:nil]; }); }
    if (mode == 2) { app.presentationOptions = NSApplicationPresentationHideDock | NSApplicationPresentationHideMenuBar; window.level = NSMainMenuWindowLevel + 1; }
    printf("display %ld Hz\n", (long)NSScreen.mainScreen.maximumFramesPerSecond);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC), dispatch_get_global_queue(0, 0), ^{ puts("gave up"); exit(1); });
    dispatch_async(dispatch_queue_create("frames", DISPATCH_QUEUE_SERIAL), ^{
        [NSThread sleepForTimeInterval:3]; dispatch_sync(dispatch_get_main_queue(), ^{ CGSize size = [window.contentView convertSizeToBacking:window.contentView.bounds.size]; layer.contentsScale = window.backingScaleFactor; layer.drawableSize = size; printf("mode %d, picture %.0fx%.0f\n", mode, size.width, size.height); }); srand48(1);
        for (int b = 0; b < BLOCKS; b++) {
            dispatch_sync(dispatch_get_main_queue(), ^{ layer.lowLatency = b % 2; }); double next = CACurrentMediaTime();
            for (int i = 0; i < FRAMES; i++) @autoreleasepool {
                next += FRAME + (drand48() - 0.5) * 0.004; double wait = next - CACurrentMediaTime(); if (wait > 0) [NSThread sleepForTimeInterval:wait];
                put(layer, 0, 0.40, &rows[b][i * 2]); put(layer, 2.5 / 120, 0.42, &rows[b][i * 2 + 1]);
            }
        }
        [NSThread sleepForTimeInterval:0.5]; dispatch_sync(dispatch_get_main_queue(), ^{ printf("in front at the end: %d, no drawable %d\n", app.isActive, atomic_load(&noDrawable)); say(0); say(1); exit(0); });
    });
    [app run];
} }
