#import "test_host_upscale.h"
#import "metal4_upscale.h"
#import <Metal/Metal.h>
#import <MetalFX/MetalFX.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

// The sizes of the game's run divided by six: the same ratio, a few hundred kilobytes a texture.
enum { INPUT_WIDTH = 224, INPUT_HEIGHT = 140, OUTPUT_WIDTH = 384, OUTPUT_HEIGHT = 240 };
enum { OUTPUT_TEXEL_COUNT = OUTPUT_WIDTH * OUTPUT_HEIGHT, BYTES_OF_A_PICTURE = OUTPUT_TEXEL_COUNT * 4 };
enum { BYTES_OF_THE_PICTURES = BYTES_OF_A_PICTURE * GRAPHICS_LAYER_UPSCALE_TEST_FRAME_COUNT };
enum { STATUS_OF_A_STEP_NOT_FINISHED = 70 };

@interface UpscaleTest : NSObject
@property(nonatomic) id<MTLDevice> device;
// The layer's queue, and its command buffer that is open.
@property(nonatomic) SeamsQueue *queue;
@property(nonatomic) SeamsOpenCommandBuffer *open;
@property(nonatomic) id<MTL4Compiler> compiler;
// One frame of each input as bytes, the output read back, and a finished picture as bytes.
@property(nonatomic) id<MTLBuffer> colourBytes, depthBytes, motionBytes, outputBytes, pictureBytes;
@property(nonatomic) id<MTLTexture> colour, depth, motion, exposure;
@property(nonatomic) uint32_t stepTimeoutMilliseconds;
@property(nonatomic) uint64_t deadline; // of the whole test, in nanoseconds of the up-time clock
@property(nonatomic) SeamsUpscaleTestAnswers *answers;
@end

@implementation UpscaleTest
@end

static bool stop(UpscaleTest *test, SeamsUpscaleTestStopped why) {
    if (test.answers->stopped == GRAPHICS_LAYER_UPSCALE_TEST_RAN_TO_ITS_END) test.answers->stopped = why;
    return false;
}

static bool thereIsTimeLeft(UpscaleTest *test) {
    return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < test.deadline || stop(test, GRAPHICS_LAYER_UPSCALE_TEST_OUT_OF_TIME);
}

// The scaler alone, for the formats of the test and a shared-exponent output.
static id<MTL4FXTemporalScaler> scalerAlone(UpscaleTest *test, MTLPixelFormat depthFormat, bool findsTheExposure) {
    MTLFXTemporalScalerDescriptor *descriptor = [MTLFXTemporalScalerDescriptor new];
    descriptor.colorTextureFormat = MTLPixelFormatRGBA16Float;
    descriptor.depthTextureFormat = depthFormat;
    descriptor.motionTextureFormat = MTLPixelFormatRG16Float;
    descriptor.outputTextureFormat = MTLPixelFormatRGB9E5Float;
    descriptor.inputWidth = INPUT_WIDTH;
    descriptor.inputHeight = INPUT_HEIGHT;
    descriptor.outputWidth = OUTPUT_WIDTH;
    descriptor.outputHeight = OUTPUT_HEIGHT;
    descriptor.autoExposureEnabled = findsTheExposure;
    descriptor.requiresSynchronousInitialization = YES;
    return [descriptor newTemporalScalerWithDevice:test.device compiler:test.compiler];
}

static id<MTLTexture> texture(UpscaleTest *test, MTLPixelFormat format, NSUInteger width, NSUInteger height, MTLTextureUsage usage,
                              MTLStorageMode storage) {
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    descriptor.usage = usage;
    descriptor.storageMode = storage;
    id<MTLTexture> made = [test.device newTextureWithDescriptor:descriptor];
    if (made) [test.queue makeResident:made];
    return made;
}

static id<MTLBuffer> buffer(UpscaleTest *test, NSUInteger byteCount) {
    id<MTLBuffer> made = [test.device newBufferWithLength:byteCount options:MTLResourceStorageModeShared];
    if (made) [test.queue makeResident:made];
    return made;
}

// A frame of the inputs: a pattern that moves two texels right and one down a frame, the
// motion that says so, a depth that falls from left to right.
static void writeTheInputsOfFrame(UpscaleTest *test, uint32_t frame) {
    _Float16 *colour = test.colourBytes.contents, *motion = test.motionBytes.contents;
    float *depth = test.depthBytes.contents;
    for (uint32_t y = 0; y < INPUT_HEIGHT; y++) {
        for (uint32_t x = 0; x < INPUT_WIDTH; x++) {
            uint32_t at = y * INPUT_WIDTH + x;
            uint32_t u = x + 4 * INPUT_WIDTH - 2 * frame, v = y + 4 * INPUT_HEIGHT - frame;
            bool light = ((u / 12) + (v / 12)) % 2;
            colour[4 * at + 0] = (_Float16)(light ? 1.5f : 0.125f);
            colour[4 * at + 1] = (_Float16)((float)(u % 64) / 64.0f);
            colour[4 * at + 2] = (_Float16)((float)(v % 40) / 40.0f);
            colour[4 * at + 3] = (_Float16)1.0f;
            motion[2 * at + 0] = (_Float16)-2.0f;
            motion[2 * at + 1] = (_Float16)-1.0f;
            depth[at] = 0.25f + 0.5f * (float)x / (float)INPUT_WIDTH;
        }
    }
}

static float jitterOfFrame(uint32_t frame, uint32_t step) { return (float)((frame * step) % 8) / 8.0f - 0.5f; }

// Sends the command buffer and waits for the GPU. A wait that runs out ends the process: what
// the GPU still holds cannot be told, so nothing may follow it.
static bool commitAndWait(UpscaleTest *test) {
    uint64_t commit = [test.queue commit:test.open];
    test.open = nil;
    test.answers->stepsSentToTheGpu += 1;
    if (![test.queue waitForCommit:commit milliseconds:test.stepTimeoutMilliseconds]) {
        fprintf(stderr, "seams upscale test: step %u was not finished by the GPU in %u ms; the process ends here\n",
                test.answers->stepsSentToTheGpu, test.stepTimeoutMilliseconds);
        _exit(STATUS_OF_A_STEP_NOT_FINISHED);
    }
    return !test.queue.firstError || stop(test, GRAPHICS_LAYER_UPSCALE_TEST_GPU_ERROR);
}

static void copyIntoATexture(id<MTL4ComputeCommandEncoder> encoder, id<MTLBuffer> bytes, id<MTLTexture> target, NSUInteger texelByteCount) {
    [encoder copyFromBuffer:bytes
               sourceOffset:0
          sourceBytesPerRow:INPUT_WIDTH * texelByteCount
        sourceBytesPerImage:INPUT_WIDTH * INPUT_HEIGHT * texelByteCount
                 sourceSize:MTLSizeMake(INPUT_WIDTH, INPUT_HEIGHT, 1)
                  toTexture:target
           destinationSlice:0
           destinationLevel:0
          destinationOrigin:MTLOriginMake(0, 0, 0)];
}

static void encodeTheInputs(UpscaleTest *test, uint32_t frame) {
    writeTheInputsOfFrame(test, frame);
    id<MTL4ComputeCommandEncoder> inFront = [test.open.commandBuffer computeCommandEncoder];
    copyIntoATexture(inFront, test.colourBytes, test.colour, 8);
    copyIntoATexture(inFront, test.depthBytes, test.depth, 4);
    copyIntoATexture(inFront, test.motionBytes, test.motion, 4);
    [inFront endEncoding];
}

// `readFrom`, a texture of four bytes a texel, read into the test's buffer.
static void encodeTheReading(UpscaleTest *test, id<MTLTexture> readFrom) {
    id<MTL4ComputeCommandEncoder> behind = [test.open.commandBuffer computeCommandEncoder];
    [behind copyFromTexture:readFrom
                sourceSlice:0
                sourceLevel:0
               sourceOrigin:MTLOriginMake(0, 0, 0)
                 sourceSize:MTLSizeMake(OUTPUT_WIDTH, OUTPUT_HEIGHT, 1)
                   toBuffer:test.outputBytes
          destinationOffset:0
     destinationBytesPerRow:OUTPUT_WIDTH * 4
   destinationBytesPerImage:BYTES_OF_A_PICTURE];
    [behind endEncoding];
}

// One frame by the scaler alone: the inputs, the scaler and the reading each in a command
// buffer of its own, each waited for.
static bool runAFrameAlone(UpscaleTest *test, id<MTL4FXTemporalScaler> scaler, id<MTLTexture> output, bool findsTheExposure,
                           uint32_t frame, uint8_t *bytes) {
    if (!thereIsTimeLeft(test)) return false;
    test.open = [test.queue openCommandBuffer];
    encodeTheInputs(test, frame);
    if (!commitAndWait(test)) return false;
    test.open = [test.queue openCommandBuffer];
    scaler.colorTexture = test.colour;
    scaler.depthTexture = test.depth;
    scaler.motionTexture = test.motion;
    scaler.exposureTexture = findsTheExposure ? nil : test.exposure;
    scaler.outputTexture = output;
    scaler.inputContentWidth = INPUT_WIDTH;
    scaler.inputContentHeight = INPUT_HEIGHT;
    scaler.jitterOffsetX = jitterOfFrame(frame, 5);
    scaler.jitterOffsetY = jitterOfFrame(frame, 3);
    scaler.motionVectorScaleX = 1.0f;
    scaler.motionVectorScaleY = 1.0f;
    scaler.preExposure = 1.0f;
    scaler.depthReversed = NO;
    scaler.reset = frame == 0;
    [scaler encodeToCommandBuffer:test.open.commandBuffer];
    if (!commitAndWait(test)) return false;
    test.open = [test.queue openCommandBuffer];
    encodeTheReading(test, output);
    if (!commitAndWait(test)) return false;
    memcpy(bytes, test.outputBytes.contents, BYTES_OF_A_PICTURE);
    return true;
}

// The test as the host of the layer's encoder: its textures by the numbers 1 to 4.
typedef struct TexturesOfTheEncoder {
    __unsafe_unretained id<MTLTexture> byHandle[5];
} TexturesOfTheEncoder;

static id<MTLTexture> textureOfTheEncoder(void *context, uint64_t handle) {
    return handle < 5 ? ((TexturesOfTheEncoder *)context)->byHandle[handle] : nil;
}

static uint64_t bitsOfTwo(float x, float y) {
    uint32_t low, high;
    memcpy(&low, &x, sizeof low);
    memcpy(&high, &y, sizeof high);
    return (uint64_t)low | (uint64_t)high << 32;
}

// One frame by the layer's encoder: one command buffer, with the inputs written in front of
// the upscale and the output read behind it.
static bool runAFrameOfTheEncoder(UpscaleTest *test, SeamsUpscaler *upscaler, TexturesOfTheEncoder *textures, bool findsTheExposure,
                                  uint32_t frame, _Atomic(uint64_t) *results, uint8_t *bytes) {
    if (!thereIsTimeLeft(test)) return false;
    uint64_t words[GRAPHICS_LAYER_UPSCALE_WORD_COUNT] = {
        [GRAPHICS_LAYER_UPSCALE_COLOUR] = 1,
        [GRAPHICS_LAYER_UPSCALE_DEPTH] = 2,
        [GRAPHICS_LAYER_UPSCALE_MOTION] = 3,
        [GRAPHICS_LAYER_UPSCALE_OUTPUT] = 4,
        [GRAPHICS_LAYER_UPSCALE_INPUT_SIZE] = (uint64_t)INPUT_WIDTH | (uint64_t)INPUT_HEIGHT << 32,
        [GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE] = (uint64_t)OUTPUT_WIDTH | (uint64_t)OUTPUT_HEIGHT << 32,
        [GRAPHICS_LAYER_UPSCALE_JITTER] = bitsOfTwo(jitterOfFrame(frame, 5), jitterOfFrame(frame, 3)),
        [GRAPHICS_LAYER_UPSCALE_MOTION_SCALE] = bitsOfTwo(1.0f, 1.0f),
        [GRAPHICS_LAYER_UPSCALE_FLAGS] = (findsTheExposure ? GRAPHICS_LAYER_UPSCALE_EXPOSURE_IS_FOUND_BY_THE_SCALER : 0) |
                                (frame == 0 ? GRAPHICS_LAYER_UPSCALE_HISTORY_IS_DROPPED : 0),
    };
    SeamsUpscaleHost host = {textures, textureOfTheEncoder};
    test.open = [test.queue openCommandBuffer];
    encodeTheInputs(test, frame);
    const SeamsFramesBetweenOfAnUpscale noFramesBetween = {nil, NULL};
    bool encoded =
        graphics_layer_metal4_encode_upscale(upscaler, test.open.commandBuffer, words, GRAPHICS_LAYER_UPSCALE_WORD_COUNT, &host, noFramesBetween, results);
    encodeTheReading(test, textures->byHandle[4]);
    if (!commitAndWait(test)) return false;
    memcpy(bytes, test.outputBytes.contents, BYTES_OF_A_PICTURE);
    return encoded || stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);
}

static bool anyByteIsSet(const uint8_t *bytes, size_t byteCount) {
    for (size_t at = 0; at < byteCount; at++) {
        if (bytes[at]) return true;
    }
    return false;
}

// The frames by the scaler alone into a shared-exponent texture, then by the layer's encoder
// into another such texture.
static bool run(UpscaleTest *test, bool findsTheExposure, SeamsUpscaleTestRun *answers, uint8_t *alone, uint8_t *ofTheEncoder) {
    id<MTL4FXTemporalScaler> scaler = scalerAlone(test, MTLPixelFormatDepth32Float, findsTheExposure);
    SeamsUpscaler *upscaler = [[SeamsUpscaler alloc] initWithDevice:test.device queue:test.queue];
    if (!scaler || !upscaler) return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);
    MTLTextureUsage usage = MTLTextureUsageShaderRead | scaler.outputTextureUsage;
    id<MTLTexture> real = texture(test, MTLPixelFormatRGB9E5Float, OUTPUT_WIDTH, OUTPUT_HEIGHT, usage, MTLStorageModePrivate);
    id<MTLTexture> written = texture(test, MTLPixelFormatRGB9E5Float, OUTPUT_WIDTH, OUTPUT_HEIGHT, usage, MTLStorageModePrivate);
    if (!real || !written) return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);
    for (uint32_t frame = 0; frame < GRAPHICS_LAYER_UPSCALE_TEST_FRAME_COUNT; frame++) {
        if (!runAFrameAlone(test, scaler, real, findsTheExposure, frame, alone + (size_t)frame * BYTES_OF_A_PICTURE)) return false;
    }
    const uint8_t *last = alone + (size_t)(GRAPHICS_LAYER_UPSCALE_TEST_FRAME_COUNT - 1) * BYTES_OF_A_PICTURE;
    answers->thePictureIsWrittenAndChanges = anyByteIsSet(alone, BYTES_OF_A_PICTURE) && memcmp(alone, last, BYTES_OF_A_PICTURE) != 0;

    _Atomic(uint64_t) results[GRAPHICS_LAYER_UPSCALE_RESULT_WORD_COUNT] = {0};
    TexturesOfTheEncoder textures = {{nil, test.colour, test.depth, test.motion, written}};
    for (uint32_t frame = 0; frame < GRAPHICS_LAYER_UPSCALE_TEST_FRAME_COUNT; frame++) {
        uint8_t *picture = ofTheEncoder + (size_t)frame * BYTES_OF_A_PICTURE;
        if (!runAFrameOfTheEncoder(test, upscaler, &textures, findsTheExposure, frame, results, picture)) return false;
        answers->equalFrameCount += memcmp(picture, alone + (size_t)frame * BYTES_OF_A_PICTURE, BYTES_OF_A_PICTURE) == 0;
    }
    answers->encoded = atomic_load(&results[GRAPHICS_LAYER_UPSCALE_ENCODED]);
    answers->scalersMade = atomic_load(&results[GRAPHICS_LAYER_UPSCALE_SCALERS_MADE]);
    for (int why = GRAPHICS_LAYER_UPSCALE_REFUSED_WORDS; why <= GRAPHICS_LAYER_UPSCALE_REFUSED_USAGE_OF_A_TEXTURE; why++) {
        answers->refused += atomic_load(&results[why]);
    }
    return true;
}

// A finished picture of the frame: a pattern that moves as the inputs' does, at the output's size.
static void writeThePictureOfFrame(UpscaleTest *test, uint32_t frame) {
    uint8_t *picture = test.pictureBytes.contents;
    for (uint32_t y = 0; y < OUTPUT_HEIGHT; y++) {
        for (uint32_t x = 0; x < OUTPUT_WIDTH; x++) {
            uint32_t u = x * INPUT_WIDTH / OUTPUT_WIDTH + 4 * INPUT_WIDTH - 2 * frame;
            uint32_t v = y * INPUT_HEIGHT / OUTPUT_HEIGHT + 4 * INPUT_HEIGHT - frame;
            uint8_t *texel = picture + 4 * (y * OUTPUT_WIDTH + x);
            texel[0] = ((u / 12) + (v / 12)) % 2 ? 230 : 30;
            texel[1] = (uint8_t)(u % 64 * 4);
            texel[2] = (uint8_t)(v % 40 * 6);
            texel[3] = 255;
        }
    }
}

// Frames in between, as the game's frame has them: the upscale keeps depth and motion with
// what is said of the camera, and behind it, in a commit of its own as the present has it, the
// frame between the finished picture before and this one is made and read back.
static bool runTheFramesBetween(UpscaleTest *test, SeamsFramesBetweenTestRun *answers) {
    SeamsUpscaler *upscaler = [[SeamsUpscaler alloc] initWithDevice:test.device queue:test.queue];
    SeamsFramesBetween *framesBetween = [[SeamsFramesBetween alloc] initWithDevice:test.device queue:test.queue];
    MTLTextureUsage asTheGamesPicture = MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget | MTLTextureUsagePixelFormatView;
    id<MTLTexture> picture = texture(test, MTLPixelFormatRGBA8Unorm, OUTPUT_WIDTH, OUTPUT_HEIGHT, asTheGamesPicture, MTLStorageModePrivate);
    // The usage a scaler of these formats asks of its output.
    id<MTL4FXTemporalScaler> asked = scalerAlone(test, MTLPixelFormatDepth32Float, true);
    id<MTLTexture> written = texture(test, MTLPixelFormatRGB9E5Float, OUTPUT_WIDTH, OUTPUT_HEIGHT,
                                          MTLTextureUsageShaderRead | asked.outputTextureUsage, MTLStorageModePrivate);
    if (!upscaler || !framesBetween || !picture || !asked || !written) return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);
    _Atomic(uint64_t) resultsOfTheUpscale[GRAPHICS_LAYER_UPSCALE_RESULT_WORD_COUNT] = {0};
    _Atomic(uint64_t) results[GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT] = {0};
    TexturesOfTheEncoder textures = {{nil, test.colour, test.depth, test.motion, written}};
    SeamsUpscaleHost host = {&textures, textureOfTheEncoder};
    for (uint32_t frame = 0; frame < GRAPHICS_LAYER_FRAMES_BETWEEN_TEST_FRAME_COUNT; frame++) {
        if (!thereIsTimeLeft(test)) return false;
        uint64_t words[GRAPHICS_LAYER_UPSCALE_WORD_COUNT] = {
            [GRAPHICS_LAYER_UPSCALE_COLOUR] = 1,
            [GRAPHICS_LAYER_UPSCALE_DEPTH] = 2,
            [GRAPHICS_LAYER_UPSCALE_MOTION] = 3,
            [GRAPHICS_LAYER_UPSCALE_OUTPUT] = 4,
            [GRAPHICS_LAYER_UPSCALE_INPUT_SIZE] = (uint64_t)INPUT_WIDTH | (uint64_t)INPUT_HEIGHT << 32,
            [GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE] = (uint64_t)OUTPUT_WIDTH | (uint64_t)OUTPUT_HEIGHT << 32,
            [GRAPHICS_LAYER_UPSCALE_JITTER] = bitsOfTwo(jitterOfFrame(frame, 5), jitterOfFrame(frame, 3)),
            [GRAPHICS_LAYER_UPSCALE_MOTION_SCALE] = bitsOfTwo(1.0f, 1.0f),
            [GRAPHICS_LAYER_UPSCALE_FLAGS] = GRAPHICS_LAYER_UPSCALE_EXPOSURE_IS_FOUND_BY_THE_SCALER | (frame == 0 ? GRAPHICS_LAYER_UPSCALE_HISTORY_IS_DROPPED : 0),
            [GRAPHICS_LAYER_UPSCALE_CAMERA_PLANES] = bitsOfTwo(0.1f, 1000.0f),
            [GRAPHICS_LAYER_UPSCALE_ANGLE_AND_FRAME_TIME] = bitsOfTwo(1.0f, 1.0f / 30.0f),
        };
        test.open = [test.queue openCommandBuffer];
        encodeTheInputs(test, frame);
        writeThePictureOfFrame(test, frame);
        id<MTL4ComputeCommandEncoder> inFront = [test.open.commandBuffer computeCommandEncoder];
        [inFront copyFromBuffer:test.pictureBytes
                   sourceOffset:0
              sourceBytesPerRow:OUTPUT_WIDTH * 4
            sourceBytesPerImage:BYTES_OF_A_PICTURE
                     sourceSize:MTLSizeMake(OUTPUT_WIDTH, OUTPUT_HEIGHT, 1)
                      toTexture:picture
               destinationSlice:0
               destinationLevel:0
              destinationOrigin:MTLOriginMake(0, 0, 0)];
        [inFront endEncoding];
        const SeamsFramesBetweenOfAnUpscale between = {framesBetween, results};
        bool encoded = graphics_layer_metal4_encode_upscale(upscaler, test.open.commandBuffer, words, GRAPHICS_LAYER_UPSCALE_WORD_COUNT, &host, between,
                                                   resultsOfTheUpscale);
        if (!commitAndWait(test)) return false;
        if (!encoded) return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);

        test.open = [test.queue openCommandBuffer];
        id<MTLTexture> made = graphics_layer_metal4_encode_the_frame_between(framesBetween, test.open.commandBuffer, picture, results);
        memset(test.outputBytes.contents, 0, BYTES_OF_A_PICTURE);
        if (made) encodeTheReading(test, made);
        if (!commitAndWait(test)) return false;
        if (made) answers->theLastMadeFrameIsWritten = anyByteIsSet(test.outputBytes.contents, BYTES_OF_A_PICTURE);
    }
    answers->made = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_MADE]);
    answers->interpolatorsMade = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_INTERPOLATORS_MADE]);
    answers->historyBegun = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_HISTORY_BEGUN]);
    answers->nothingKept = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_NOTHING_KEPT]);
    answers->noInterpolator = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_NO_INTERPOLATOR]);
    answers->usageOfATexture = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_USAGE_OF_A_TEXTURE]);
    answers->noTexture = atomic_load(&results[GRAPHICS_LAYER_BETWEEN_NO_TEXTURE]);
    return true;
}

static bool makeTheQueueAndTheInputs(UpscaleTest *test) {
    test.device = MTLCreateSystemDefaultDevice();
    test.queue = [[SeamsQueue alloc] initWithDevice:test.device];
    if (!test.queue) return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_NO_METAL4_DEVICE);
    if (![MTLFXTemporalScalerDescriptor supportsMetal4FX:test.device]) {
        return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_DEVICE_HAS_NO_SCALER_FOR_METAL4);
    }
    test.compiler = [test.device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:nil];
    id<MTL4FXTemporalScaler> scaler = scalerAlone(test, MTLPixelFormatDepth32Float, true);
    if (!test.compiler || !scaler) {
        return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);
    }
    test.colourBytes = buffer(test, INPUT_WIDTH * INPUT_HEIGHT * 8);
    test.depthBytes = buffer(test, INPUT_WIDTH * INPUT_HEIGHT * 4);
    test.motionBytes = buffer(test, INPUT_WIDTH * INPUT_HEIGHT * 4);
    test.outputBytes = buffer(test, BYTES_OF_A_PICTURE);
    test.pictureBytes = buffer(test, BYTES_OF_A_PICTURE);
    MTLTextureUsage read = MTLTextureUsageShaderRead;
    test.colour = texture(test, MTLPixelFormatRGBA16Float, INPUT_WIDTH, INPUT_HEIGHT, read | scaler.colorTextureUsage, MTLStorageModePrivate);
    test.depth = texture(test, MTLPixelFormatDepth32Float, INPUT_WIDTH, INPUT_HEIGHT, read | scaler.depthTextureUsage, MTLStorageModePrivate);
    test.motion = texture(test, MTLPixelFormatRG16Float, INPUT_WIDTH, INPUT_HEIGHT, read | scaler.motionTextureUsage, MTLStorageModePrivate);
    test.exposure = texture(test, MTLPixelFormatR16Float, 1, 1, read, MTLStorageModeShared);
    if (!test.colourBytes || !test.depthBytes || !test.motionBytes || !test.outputBytes || !test.pictureBytes || !test.colour || !test.depth ||
        !test.motion || !test.exposure) {
        return stop(test, GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE);
    }
    _Float16 one = (_Float16)1.0f;
    [test.exposure replaceRegion:MTLRegionMake2D(0, 0, 1, 1) mipmapLevel:0 withBytes:&one bytesPerRow:sizeof one];
    return true;
}

SeamsUpscaleTestAnswers graphics_layer_upscale_test_run(uint32_t stepTimeoutMilliseconds, uint32_t wholeTimeoutMilliseconds) {
    SeamsUpscaleTestAnswers answers = {0};
    if (!graphics_layer_metal4_the_scaler_may_be_used()) {
        answers.stopped = GRAPHICS_LAYER_UPSCALE_TEST_NO_VALID_SIGNATURE;
        return answers;
    }
    @autoreleasepool {
        UpscaleTest *test = [UpscaleTest new];
        test.answers = &answers;
        test.stepTimeoutMilliseconds = stepTimeoutMilliseconds;
        test.deadline = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + (uint64_t)wholeTimeoutMilliseconds * NSEC_PER_MSEC;
        uint8_t *alone = malloc(BYTES_OF_THE_PICTURES), *ofTheEncoder = malloc(BYTES_OF_THE_PICTURES);
        if (!alone || !ofTheEncoder) answers.stopped = GRAPHICS_LAYER_UPSCALE_TEST_SOMETHING_WAS_NOT_MADE;
        else if (makeTheQueueAndTheInputs(test) && run(test, true, &answers.withTheExposureFound, alone, ofTheEncoder)) {
            if (run(test, false, &answers.withAnExposureOfOne, alone, ofTheEncoder)) runTheFramesBetween(test, &answers.framesBetween);
            // Asked of the device and nothing more: no frame goes through this scaler.
            @try {
                id<MTL4FXTemporalScaler> forADepthOf16Bits = scalerAlone(test, MTLPixelFormatDepth16Unorm, true);
                answers.aScalerIsMadeForADepthOf16Bits = forADepthOf16Bits != nil;
                answers.usageOfADepthOf16Bits = (uint32_t)forADepthOf16Bits.depthTextureUsage;
            } @catch (NSException *refused) {
                fprintf(stderr, "seams upscale test: no scaler for a depth of 16 bits: %s\n", refused.reason.UTF8String);
            }
        }
        free(alone);
        free(ofTheEncoder);
    }
    return answers;
}
