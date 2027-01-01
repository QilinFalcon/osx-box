#import "metal4_film.h"
#import <AVFoundation/AVFoundation.h>
#import <CoreVideo/CoreVideo.h>
#import <stdatomic.h>
#import <stdio.h>
#import <stdlib.h>

// Megabits a second for each million pixels of the picture, at 30 pictures a second: sharp for a film of a game.
static const double MEGABITS_FOR_A_MILLION_PIXELS = 6.0;
static const double BETWEEN_LOOKS = 0.5;

// All of it is touched on this queue alone: drawables come on the screen on threads of Metal's.
static dispatch_queue_t filmQueue(void) {
    static dispatch_queue_t queue;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        queue = dispatch_queue_create("seams film", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    });
    return queue;
}

static AVAssetWriter *writer;
static AVAssetWriterInput *input;
static AVAssetWriterInputPixelBufferAdaptor *adaptor;
static double endsAt, lookedAt;
static uint64_t taken, leftOut;
static _Atomic bool isFilming;

static const char *request(void) {
    static const char *name;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ name = getenv("GRAPHICS_LAYER_FILM_REQUEST"); });
    return name;
}

static void endTheFilm(void) {
    AVAssetWriter *ended = writer;
    const uint64_t pictures = taken, missing = leftOut;
    [input markAsFinished];
    writer = nil, input = nil, adaptor = nil;
    atomic_store(&isFilming, false);
    [ended finishWritingWithCompletionHandler:^{
        if (ended.status == AVAssetWriterStatusCompleted) {
            fprintf(stderr, "layer: the film is written: %llu pictures, %llu left out, %s\n", pictures, missing, ended.outputURL.path.UTF8String);
        } else {
            fprintf(stderr, "layer: THE FILM IS NOT WRITTEN: %s\n", ended.error.localizedDescription.UTF8String ?: "no reason given");
        }
    }];
}

// True where the request is read and a film of `wide` by `high` pictures begins.
static bool beginAFilm(size_t wide, size_t high, double now) {
    char words[1200] = {0};
    FILE *asked = fopen(request(), "r");
    if (!asked) return false;
    const bool isRead = fgets(words, sizeof words, asked) != NULL;
    fclose(asked);
    remove(request());
    char *rest = NULL;
    const double seconds = isRead ? strtod(words, &rest) : 0;
    NSString *file = rest ? [[NSString stringWithUTF8String:rest] stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet] : @"";
    if (!(seconds > 0 && seconds <= 3600) || file.length == 0) {
        fprintf(stderr, "layer: no film: the request is not \"<seconds> <file.mp4>\"\n");
        return false;
    }
    NSError *why = nil;
    [NSFileManager.defaultManager removeItemAtPath:file error:nil];
    writer = [AVAssetWriter assetWriterWithURL:[NSURL fileURLWithPath:file] fileType:AVFileTypeMPEG4 error:&why];
    const double megabits = MEGABITS_FOR_A_MILLION_PIXELS * (double)(wide * high) / 1e6;
    NSDictionary *settings = @{
        AVVideoCodecKey : AVVideoCodecTypeHEVC,
        AVVideoWidthKey : @(wide),
        AVVideoHeightKey : @(high),
        AVVideoCompressionPropertiesKey : @{AVVideoAverageBitRateKey : @((NSInteger)(megabits * 1e6)), AVVideoExpectedSourceFrameRateKey : @30},
    };
    if (!writer || ![writer canApplyOutputSettings:settings forMediaType:AVMediaTypeVideo]) {
        fprintf(stderr, "layer: no film: %s\n", why.localizedDescription.UTF8String ?: "the Mac does not encode such pictures");
        writer = nil;
        return false;
    }
    input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:settings];
    input.expectsMediaDataInRealTime = YES;
    adaptor = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input sourcePixelBufferAttributes:nil];
    [writer addInput:input];
    if (![writer startWriting]) {
        fprintf(stderr, "layer: no film: %s\n", writer.error.localizedDescription.UTF8String ?: "the file cannot be written");
        writer = nil, input = nil, adaptor = nil;
        return false;
    }
    [writer startSessionAtSourceTime:CMTimeMakeWithSeconds(now, 1000000)];
    endsAt = now + seconds, taken = 0, leftOut = 0;
    atomic_store(&isFilming, true);
    fprintf(stderr, "layer: films %zu by %zu for %.0f s, straight from the pictures it shows\n", wide, high, seconds);
    return true;
}

// The picture that came on the screen at `at`, as the memory the drawable is.
static void take(IOSurfaceRef surface, double at) {
    if (!writer) {
        if (at - lookedAt < BETWEEN_LOOKS) return;
        lookedAt = at;
        if (!beginAFilm(IOSurfaceGetWidth(surface), IOSurfaceGetHeight(surface), at)) return;
    }
    if (at >= endsAt || writer.status != AVAssetWriterStatusWriting) {
        endTheFilm();
        return;
    }
    // A picture the encoder has no room for is left out: nobody waits for a film.
    if (!input.readyForMoreMediaData) {
        leftOut++;
        return;
    }
    CVPixelBufferRef picture = NULL;
    if (CVPixelBufferCreateWithIOSurface(kCFAllocatorDefault, surface, NULL, &picture) != kCVReturnSuccess || !picture) {
        leftOut++;
        return;
    }
    if ([adaptor appendPixelBuffer:picture withPresentationTime:CMTimeMakeWithSeconds(at, 1000000)]) taken++;
    else leftOut++;
    CVPixelBufferRelease(picture);
}

void seamsFilmWhenItIsOnTheScreen(id<CAMetalDrawable> drawable) {
    if (!request()) return;
    // The surface is kept from here on, so the layer does not draw the next picture into it before it is taken.
    IOSurfaceRef surface = drawable.texture.iosurface;
    if (!surface) return;
    CFRetain(surface);
    const bool isHeld = atomic_load(&isFilming);
    if (isHeld) IOSurfaceIncrementUseCount(surface);
    [drawable addPresentedHandler:^(id<MTLDrawable> shown) {
        const double at = shown.presentedTime;
        dispatch_async(filmQueue(), ^{
            if (at > 0) take(surface, at);
            if (isHeld) IOSurfaceDecrementUseCount(surface);
            CFRelease(surface);
        });
    }];
}
