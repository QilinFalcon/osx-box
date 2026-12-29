#import "metal4_capture.h"

static NSString *folder(void) {
    static NSString *named;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        const char *asked = getenv("GRAPHICS_LAYER_METAL_CAPTURE");
        if (asked && *asked) named = @(asked);
    });
    return named;
}

BOOL graphics_layer_metal4_captures_are_asked_for(void) { return folder() != nil; }

static NSString *request(void) { return [folder() stringByAppendingPathComponent:@"now"]; }

// What the request names; zero: a whole frame. NO: nothing is asked for.
static BOOL isAskedFor(uint64_t *place) {
    NSString *asked = [NSString stringWithContentsOfFile:request() encoding:NSUTF8StringEncoding error:nil];
    *place = strtoull(asked.UTF8String ?: "", NULL, 16);
    return asked != nil;
}

static void begin(id<MTLDevice> device) {
    unlink(request().fileSystemRepresentation);
    MTLCaptureDescriptor *descriptor = [MTLCaptureDescriptor new];
    descriptor.captureObject = device;
    descriptor.destination = MTLCaptureDestinationGPUTraceDocument;
    NSString *name = [NSString stringWithFormat:@"frame-%lld.gputrace", (long long)NSDate.date.timeIntervalSince1970];
    descriptor.outputURL = [NSURL fileURLWithPath:[folder() stringByAppendingPathComponent:name]];
    NSError *error = nil;
    if ([MTLCaptureManager.sharedCaptureManager startCaptureWithDescriptor:descriptor error:&error]) fprintf(stderr, "graphics layer: a frame is captured into %s\n", name.UTF8String);
    else fprintf(stderr, "graphics layer: NO CAPTURE: %s\n", error.description.UTF8String);
}

void graphics_layer_metal4_end_a_capture(void) {
    if (!folder() || !MTLCaptureManager.sharedCaptureManager.isCapturing) return;
    [MTLCaptureManager.sharedCaptureManager stopCapture];
    fprintf(stderr, "graphics layer: the captured frame is written\n");
}

void graphics_layer_metal4_capture_between_frames(id<MTLDevice> device) {
    if (!folder()) return;
    graphics_layer_metal4_end_a_capture();
    uint64_t place = 0;
    if (isAskedFor(&place) && !place) begin(device);
}

BOOL graphics_layer_metal4_capture_a_commit_with(id<MTLDevice> device, uint64_t place) {
    uint64_t asked = 0;
    if (!folder() || !isAskedFor(&asked) || !asked || asked != place) return NO;
    begin(device);
    return YES;
}

void graphics_layer_metal4_name_a_piece(id<MTL4CommandBuffer> commandBuffer, NSString *kind, uint64_t place) {
    if (folder()) [commandBuffer pushDebugGroup:[NSString stringWithFormat:@"%@ +0x%llx", kind, place]];
}

void graphics_layer_metal4_end_of_a_named_piece(id<MTL4CommandBuffer> commandBuffer) {
    if (folder()) [commandBuffer popDebugGroup];
}
