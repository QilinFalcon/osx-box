#import "test_host_fgng.h"
#import "metal4_frames_between.h"
#import "metal4_upscale.h"
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { STATUS_OF_A_STEP_NOT_FINISHED = 70, BACK_BUFFERS = 2 };

@interface FgngTest : NSObject
@property(nonatomic) id<MTLDevice> device;
@property(nonatomic) SeamsQueue *queue;
@property(nonatomic) SeamsOpenCommandBuffer *open;
// The planes of a frame as bytes for the GPU, and the made frame read back.
@property(nonatomic) id<MTLBuffer> pictureBytes, depthBytes, motionBytes, madeBytes;
@property(nonatomic) id<MTLTexture> depth, motion;
@property(nonatomic) NSMutableArray<id<MTLTexture>> *pictures;
@property(nonatomic) uint32_t stepTimeoutMilliseconds;
@property(nonatomic) uint64_t deadline; // of the whole test, in nanoseconds of the up-time clock
@property(nonatomic) SeamsFgngTestAnswers *answers;
@end

@implementation FgngTest
@end

static bool stop(FgngTest *test, SeamsFgngTestStopped why) {
    if (test.answers->stopped == GRAPHICS_LAYER_FGNG_TEST_RAN_TO_ITS_END) test.answers->stopped = why;
    return false;
}

static bool thereIsTimeLeft(FgngTest *test) {
    return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < test.deadline || stop(test, GRAPHICS_LAYER_FGNG_TEST_OUT_OF_TIME);
}

// Sends the command buffer and waits for the GPU. A wait that runs out ends the process: what the GPU still holds
// cannot be told, so nothing may follow it.
// `milliseconds`, where it is asked for, takes the GPU's time for this command buffer alone, or 0 where the queue
// did not tell it in 50 ms: the queue hears of a commit's time a moment after the event the wait is for, and tells
// the slowest commit since it was last asked, so it is asked until it names this one. Every commit of the test is
// asked for in its turn, and so none but this one is left to name.
static bool commitAndWait(FgngTest *test, double *_Nullable milliseconds) {
    uint64_t commit = [test.queue commit:test.open];
    test.open = nil;
    test.answers->stepsSentToTheGpu += 1;
    if (![test.queue waitForCommit:commit milliseconds:test.stepTimeoutMilliseconds]) {
        fprintf(stderr, "seams fgng test: step %u was not finished by the GPU in %u ms; the process ends here\n", test.answers->stepsSentToTheGpu,
                test.stepTimeoutMilliseconds);
        _exit(STATUS_OF_A_STEP_NOT_FINISHED);
    }
    double seconds = 0;
    for (int tries = 0; tries < 100; tries++) {
        double told = 0;
        if ([test.queue slowestCommitSinceAsked:&told] == commit) {
            seconds = told;
            break;
        }
        usleep(500);
    }
    if (milliseconds) *milliseconds = 1000.0 * seconds;
    return !test.queue.firstError || stop(test, GRAPHICS_LAYER_FGNG_TEST_GPU_ERROR);
}

static id<MTLTexture> texture(FgngTest *test, MTLPixelFormat format, NSUInteger width, NSUInteger height, MTLTextureUsage usage) {
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    descriptor.usage = usage;
    descriptor.storageMode = MTLStorageModePrivate;
    id<MTLTexture> made = [test.device newTextureWithDescriptor:descriptor];
    if (made) [test.queue makeResident:made];
    return made;
}

static id<MTLBuffer> buffer(FgngTest *test, NSUInteger byteCount) {
    id<MTLBuffer> made = [test.device newBufferWithLength:byteCount options:MTLResourceStorageModeShared];
    if (made) [test.queue makeResident:made];
    return made;
}

static bool isOf(id<MTLTexture> one, MTLPixelFormat format, NSUInteger width, NSUInteger height) {
    return one && one.pixelFormat == format && one.width == width && one.height == height;
}

// The textures and buffers of the test for this frame's sizes: those of the frame before where they fit, new ones
// where they do not, as the game makes new ones when its resolution changes.
static bool makeWhatTheFrameNeeds(FgngTest *test, const SeamsFgngTestFrame *frame) {
    const NSUInteger renderTexels = (NSUInteger)frame->renderWidth * frame->renderHeight, displayBytes = (NSUInteger)frame->displayWidth * frame->displayHeight * 4;
    const MTLPixelFormat depthFormat = frame->depthIsPlain ? MTLPixelFormatR32Float : MTLPixelFormatDepth32Float;
    if (!isOf(test.depth, depthFormat, frame->renderWidth, frame->renderHeight)) {
        if (test.depth) [test.queue giveBack:test.depth];
        if (test.motion) [test.queue giveBack:test.motion];
        if (test.depthBytes) [test.queue giveBack:test.depthBytes];
        if (test.motionBytes) [test.queue giveBack:test.motionBytes];
        test.depth = texture(test, depthFormat, frame->renderWidth, frame->renderHeight, MTLTextureUsageShaderRead);
        test.motion = texture(test, MTLPixelFormatRG16Float, frame->renderWidth, frame->renderHeight, MTLTextureUsageShaderRead);
        test.depthBytes = buffer(test, renderTexels * 4);
        test.motionBytes = buffer(test, renderTexels * 4);
    }
    if (!isOf(test.pictures.firstObject, MTLPixelFormatRGBA8Unorm, frame->displayWidth, frame->displayHeight)) {
        for (id<MTLTexture> picture in test.pictures) [test.queue giveBack:picture];
        if (test.pictureBytes) [test.queue giveBack:test.pictureBytes];
        if (test.madeBytes) [test.queue giveBack:test.madeBytes];
        test.pictures = [NSMutableArray array];
        // The usage of the game's back buffers.
        const MTLTextureUsage asTheGamesPicture = MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget | MTLTextureUsagePixelFormatView;
        for (int at = 0; at < BACK_BUFFERS; at++) {
            id<MTLTexture> picture = texture(test, MTLPixelFormatRGBA8Unorm, frame->displayWidth, frame->displayHeight, asTheGamesPicture);
            if (picture) [test.pictures addObject:picture];
        }
        test.pictureBytes = buffer(test, displayBytes);
        test.madeBytes = buffer(test, displayBytes);
    }
    return (test.depth && test.motion && test.depthBytes && test.motionBytes && test.pictures.count == BACK_BUFFERS && test.pictureBytes && test.madeBytes) ||
           stop(test, GRAPHICS_LAYER_FGNG_TEST_SOMETHING_WAS_NOT_MADE);
}

static void copyIntoATexture(id<MTL4ComputeCommandEncoder> encoder, id<MTLBuffer> bytes, id<MTLTexture> target) {
    [encoder copyFromBuffer:bytes
               sourceOffset:0
          sourceBytesPerRow:target.width * 4
        sourceBytesPerImage:target.width * target.height * 4
                 sourceSize:MTLSizeMake(target.width, target.height, 1)
                  toTexture:target
           destinationSlice:0
           destinationLevel:0
          destinationOrigin:MTLOriginMake(0, 0, 0)];
}

// One frame as the game's has it: the planes written, the upscale's keeping in the same command buffer; then, in a
// command buffer of its own as the present has it, the frame between; then the made frame read back.
static bool runAFrame(FgngTest *test, SeamsFramesBetween *framesBetween, SeamsFgngTestFrame *frame, _Atomic(uint64_t) *results) {
    if (!thereIsTimeLeft(test) || !makeWhatTheFrameNeeds(test, frame)) return false;
    const NSUInteger renderTexels = (NSUInteger)frame->renderWidth * frame->renderHeight, displayBytes = (NSUInteger)frame->displayWidth * frame->displayHeight * 4;
    id<MTLTexture> picture = test.pictures[frame->backBuffer % BACK_BUFFERS];
    memcpy(test.pictureBytes.contents, frame->picture, displayBytes);
    memcpy(test.depthBytes.contents, frame->depth, renderTexels * 4);
    memcpy(test.motionBytes.contents, frame->motion, renderTexels * 4);
    test.open = [test.queue openCommandBuffer];
    id<MTL4ComputeCommandEncoder> inFront = [test.open.commandBuffer computeCommandEncoder];
    copyIntoATexture(inFront, test.pictureBytes, picture);
    copyIntoATexture(inFront, test.depthBytes, test.depth);
    copyIntoATexture(inFront, test.motionBytes, test.motion);
    [inFront endEncoding];
    if (!frame->nothingIsKept) {
        // The planes and the angle of the game's own frames (a dump of the layer's: near 10000, far 0.05, reversed).
        const SeamsViewOfAFrame view = {.nearPlane = 10000.0f, .farPlane = 0.05f, .verticalAngle = 0.963f, .secondsSinceTheFrameBefore = 1.0f / 30.0f,
                                        .motionScaleX = frame->motionScaleX, .motionScaleY = frame->motionScaleY, .depthIsReversed = true,
                                        .historyIsDropped = frame->historyIsDropped != 0};
        graphics_layer_metal4_keep_for_a_frame_between(framesBetween, test.open.commandBuffer, test.depth, test.motion, &view, results);
    }
    if (!commitAndWait(test, NULL)) return false;

    test.open = [test.queue openCommandBuffer];
    id<MTLTexture> made = graphics_layer_metal4_encode_the_frame_between(framesBetween, test.open.commandBuffer, picture, results);
    double milliseconds = 0;
    if (!commitAndWait(test, &milliseconds)) return false;
    frame->wasMade = made != nil;
    frame->gpuMilliseconds = made ? milliseconds : 0;
    if (!made) return true;
    if (made.width != frame->displayWidth || made.height != frame->displayHeight || made.pixelFormat != MTLPixelFormatRGBA8Unorm) {
        return stop(test, GRAPHICS_LAYER_FGNG_TEST_SOMETHING_WAS_NOT_MADE);
    }
    test.open = [test.queue openCommandBuffer];
    id<MTL4ComputeCommandEncoder> behind = [test.open.commandBuffer computeCommandEncoder];
    [behind copyFromTexture:made
                sourceSlice:0
                sourceLevel:0
               sourceOrigin:MTLOriginMake(0, 0, 0)
                 sourceSize:MTLSizeMake(made.width, made.height, 1)
                   toBuffer:test.madeBytes
          destinationOffset:0
     destinationBytesPerRow:made.width * 4
   destinationBytesPerImage:displayBytes];
    [behind endEncoding];
    if (!commitAndWait(test, NULL)) return false;
    memcpy(frame->made, test.madeBytes.contents, displayBytes);
    return true;
}

// `FGNG_TIMING_ROUNDS=<n>`: after the last frame of a run, n more frames of the same planes, the picture by turns in
// the two back buffers, handed to the GPU one behind the other with no wait between, and the GPU's mean time for
// one said on stderr. A single frame's time says little: the GPU slows down while the test copies bytes between
// frames. What the upscale's keeping costs (two copies) is in the time.
static void timeRounds(FgngTest *test, SeamsFramesBetween *framesBetween, const SeamsFgngTestFrame *frame, _Atomic(uint64_t) *results) {
    const int rounds = getenv("FGNG_TIMING_ROUNDS") ? atoi(getenv("FGNG_TIMING_ROUNDS")) : 0;
    if (rounds <= 0 || !thereIsTimeLeft(test)) return;
    const SeamsViewOfAFrame view = {.nearPlane = 10000.0f, .farPlane = 0.05f, .verticalAngle = 0.963f, .secondsSinceTheFrameBefore = 1.0f / 30.0f,
                                    .motionScaleX = frame->motionScaleX, .motionScaleY = frame->motionScaleY, .depthIsReversed = true};
    double least = 1e9;
    for (int pass = 0; pass < 3; pass++) {
        usleep(20000);
        const double before = test.queue.gpuSeconds;
        uint64_t last = 0;
        for (int round = 0; round < rounds; round++) {
            SeamsOpenCommandBuffer *open = [test.queue openCommandBuffer];
            graphics_layer_metal4_keep_for_a_frame_between(framesBetween, open.commandBuffer, test.depth, test.motion, &view, results);
            graphics_layer_metal4_encode_the_frame_between(framesBetween, open.commandBuffer, test.pictures[(frame->backBuffer + 1 + round) % BACK_BUFFERS], results);
            last = [test.queue commit:open];
        }
        test.answers->stepsSentToTheGpu += rounds;
        if (![test.queue waitForCommit:last milliseconds:test.stepTimeoutMilliseconds]) {
            fprintf(stderr, "seams fgng test: the timed frames were not finished by the GPU in %u ms; the process ends here\n", test.stepTimeoutMilliseconds);
            _exit(STATUS_OF_A_STEP_NOT_FINISHED);
        }
        usleep(20000);
        least = MIN(least, 1000.0 * (test.queue.gpuSeconds - before) / rounds);
    }
    fprintf(stderr, "fgng timing %ux%u: %.3f ms\n", frame->displayWidth, frame->displayHeight, least);
}

SeamsFgngTestAnswers graphics_layer_fgng_test_run(SeamsFgngTestFrame *frames, uint32_t frameCount, const char *root, uint32_t stepTimeoutMilliseconds,
                                                  uint32_t wholeTimeoutMilliseconds) {
    SeamsFgngTestAnswers answers = {0};
    if (!graphics_layer_metal4_the_scaler_may_be_used()) {
        answers.stopped = GRAPHICS_LAYER_FGNG_TEST_NO_VALID_SIGNATURE;
        return answers;
    }
    // What makes the layer take these passes for its frames between; it is read once in a process.
    setenv("GRAPHICS_LAYER_FGNG_ROOT", root, 1);
    @autoreleasepool {
        FgngTest *test = [FgngTest new];
        test.answers = &answers;
        test.stepTimeoutMilliseconds = stepTimeoutMilliseconds;
        test.deadline = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + (uint64_t)wholeTimeoutMilliseconds * NSEC_PER_MSEC;
        test.device = MTLCreateSystemDefaultDevice();
        test.queue = [[SeamsQueue alloc] initWithDevice:test.device];
        if (!test.queue) {
            answers.stopped = GRAPHICS_LAYER_FGNG_TEST_NO_METAL4_DEVICE;
            return answers;
        }
        SeamsFramesBetween *framesBetween = [[SeamsFramesBetween alloc] initWithDevice:test.device queue:test.queue];
        if (!framesBetween) {
            answers.stopped = GRAPHICS_LAYER_FGNG_TEST_SOMETHING_WAS_NOT_MADE;
            return answers;
        }
        _Atomic(uint64_t) results[GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT] = {0};
        uint32_t ran = 0;
        while (ran < frameCount && runAFrame(test, framesBetween, &frames[ran], results)) ran++;
        if (ran == frameCount && frameCount > 0) timeRounds(test, framesBetween, &frames[frameCount - 1], results);
        for (int word = 0; word < GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT; word++) answers.results[word] = atomic_load(&results[word]);
    }
    return answers;
}
