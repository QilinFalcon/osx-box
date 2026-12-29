#import "library_window.h"
#import "library.h"
#import <AppKit/AppKit.h>
#include <dlfcn.h>
#include <stdatomic.h>

// The first entries of the table Wine's Mac driver exports as `macdrv_functions`.
struct WindowFunctions {
    void (*initDisplayDevices)(int);
    void *(*dataOfWindow)(void *window);
    void (*releaseData)(void *data);
    void *(*cocoaWindow)(void *window, int onScreen);
    void *(*createMetalDevice)(void);
    void (*releaseMetalDevice)(void *device);
    void *(*createMetalView)(void *view, void *device);
    void *(*metalLayer)(void *metalView);
    void (*releaseMetalView)(void *metalView);
    // Returns when the block has run.
    void (*onMainThread)(dispatch_block_t block);
};
// Where a window's data holds the view of its client area.
enum { CLIENT_VIEW_AT = 24 };

static CAMetalLayer *layer;
static NSView *metalView;
static atomic_bool fitIsUnderWay;

// Wine keeps the size and may hide the view that holds ours when the window goes full screen,
// so both follow the window's content here. On the main thread.
static void fitToTheWindow(void) {
    NSView *holder = metalView.superview;
    NSView *content = holder.window.contentView;
    if (!content) return;
    if (holder != content) {
        if (holder.hidden) holder.hidden = NO;
        if (!NSEqualRects(holder.frame, content.bounds)) holder.frame = content.bounds;
        if (!NSEqualRects(metalView.frame, holder.bounds)) metalView.frame = holder.bounds;
    }
    CGFloat scale = content.window.backingScaleFactor;
    CGSize size = CGSizeMake(round(layer.bounds.size.width * scale), round(layer.bounds.size.height * scale));
    if (layer.contentsScale != scale) layer.contentsScale = scale;
    if (size.width >= 1 && size.height >= 1 && !CGSizeEqualToSize(size, layer.drawableSize)) layer.drawableSize = size;
}

uint64_t graphics_layer_library_use_window(id<MTLDevice> device, uint64_t window, bool inTheWideRange) {
    if (layer) return GRAPHICS_LAYER_LIBRARY_WELL;
    const struct WindowFunctions *functions = dlsym(RTLD_DEFAULT, "macdrv_functions");
    if (!functions) return GRAPHICS_LAYER_LIBRARY_NO_WINDOW_FUNCTIONS;
    void *data = functions->dataOfWindow((void *)window);
    if (!data) return GRAPHICS_LAYER_LIBRARY_NO_WINDOW;
    void *view = *(void **)((char *)data + CLIENT_VIEW_AT);
    void *made = view ? functions->createMetalView(view, (__bridge void *)device) : NULL;
    CAMetalLayer *madeLayer = made ? (__bridge CAMetalLayer *)functions->metalLayer(made) : nil;
    functions->releaseData(data);
    if (!madeLayer) return view ? GRAPHICS_LAYER_LIBRARY_NO_METAL_LAYER : GRAPHICS_LAYER_LIBRARY_NO_VIEW;
    functions->onMainThread(^{
        metalView = (__bridge NSView *)made;
        layer = madeLayer;
        layer.pixelFormat = inTheWideRange ? MTLPixelFormatBGR10A2Unorm : MTLPixelFormatBGRA8Unorm;
        layer.wantsExtendedDynamicRangeContent = inTheWideRange;
        // Wine asks for drawables programs may read and see in other formats, which Metal does
        // not compress; ours are only drawn into.
        layer.framebufferOnly = YES;
        // Without a colour space a wide display oversaturates the game's picture.
        CGColorSpaceRef colours = CGColorSpaceCreateWithName(inTheWideRange ? kCGColorSpaceITUR_2100_PQ : kCGColorSpaceSRGB);
        layer.colorspace = colours;
        CGColorSpaceRelease(colours);
        fitToTheWindow();
    });
    return GRAPHICS_LAYER_LIBRARY_WELL;
}

CAMetalLayer *graphics_layer_library_layer(void) {
    if (layer && !atomic_exchange(&fitIsUnderWay, true)) {
        dispatch_async(dispatch_get_main_queue(), ^{
            fitToTheWindow();
            atomic_store(&fitIsUnderWay, false);
        });
    }
    return layer;
}
