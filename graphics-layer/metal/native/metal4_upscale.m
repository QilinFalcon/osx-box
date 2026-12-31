#import "metal4_upscale.h"
#import "metal4_queue_barrier.h"
#import "metal4_upscale_fsr4.h"
#import <MetalFX/MetalFX.h>
#include <string.h>
#include <unistd.h>

// The system's own question whether a process is validly signed; it has no public header.
extern int csops(pid_t process, unsigned int operation, void *answer, size_t answerByteCount);
enum { CODE_SIGNING_STATUS = 0, CODE_SIGNATURE_IS_VALID = 1 };

bool graphics_layer_metal4_the_scaler_may_be_used(void) {
    uint32_t flags = 0;
    return csops(getpid(), CODE_SIGNING_STATUS, &flags, sizeof flags) == 0 && (flags & CODE_SIGNATURE_IS_VALID);
}

// What a scaler is made for. Another one means another scaler, without history.
typedef struct ScalerKey {
    MTLPixelFormat colourFormat, depthFormat, motionFormat, outputFormat;
    NSUInteger inputWidth, inputHeight, outputWidth, outputHeight;
    NSUInteger findsTheExposure;
} ScalerKey;

@implementation SeamsUpscaler {
    id<MTLDevice> _device;
    id<MTL4CommandQueue> _metalQueue;
    id<MTL4Compiler> _compiler;
    id<MTL4FXTemporalScaler> _scaler, _scalerBefore;
    ScalerKey _key;
    id<MTLTexture> _exposure;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device queue:(SeamsQueue *)queue {
    if (!(self = [super init])) return nil;
    if (!graphics_layer_metal4_the_scaler_may_be_used() || ![MTLFXTemporalScalerDescriptor supportsMetal4FX:device]) return nil;
    _device = device;
    _metalQueue = queue.metalQueue;
    _compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:nil];
    MTLTextureDescriptor *oneTexel = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR16Float width:1 height:1 mipmapped:NO];
    oneTexel.usage = MTLTextureUsageShaderRead;
    oneTexel.storageMode = MTLStorageModeShared;
    _exposure = [device newTextureWithDescriptor:oneTexel];
    if (!_compiler || !_exposure) return nil;
    _Float16 one = (_Float16)1.0f;
    [_exposure replaceRegion:MTLRegionMake2D(0, 0, 1, 1) mipmapLevel:0 withBytes:&one bytesPerRow:sizeof one];
    [queue makeResident:_exposure];
    return self;
}

// The scaler for `key`: the one kept, or a new one. `*isNew` says which.
- (nullable id<MTL4FXTemporalScaler>)scalerFor:(ScalerKey)key isNew:(bool *)isNew {
    *isNew = !_scaler || memcmp(&_key, &key, sizeof key) != 0;
    if (!*isNew) return _scaler;
    MTLFXTemporalScalerDescriptor *descriptor = [MTLFXTemporalScalerDescriptor new];
    descriptor.colorTextureFormat = key.colourFormat;
    descriptor.depthTextureFormat = key.depthFormat;
    descriptor.motionTextureFormat = key.motionFormat;
    descriptor.outputTextureFormat = key.outputFormat;
    descriptor.inputWidth = key.inputWidth;
    descriptor.inputHeight = key.inputHeight;
    descriptor.outputWidth = key.outputWidth;
    descriptor.outputHeight = key.outputHeight;
    descriptor.autoExposureEnabled = key.findsTheExposure != 0;
    // The scaler is whole when it is given back: its first upscale is as every later one.
    descriptor.requiresSynchronousInitialization = YES;
    _scalerBefore = _scaler;
    _scaler = [descriptor newTemporalScalerWithDevice:_device compiler:_compiler];
    _key = key;
    return _scaler;
}

- (id<MTLTexture>)exposure {
    return _exposure;
}

- (id<MTLDevice>)device {
    return _device;
}

- (id<MTL4CommandQueue>)metalQueue {
    return _metalQueue;
}

@end

static bool refused(_Atomic(uint64_t) *results, int why) {
    atomic_fetch_add_explicit(&results[why], 1, memory_order_relaxed);
    return false;
}

static float floatOfTheBits(uint64_t bits) {
    uint32_t low = (uint32_t)bits;
    float value;
    memcpy(&value, &low, sizeof value);
    return value;
}

static bool hasTheUsage(id<MTLTexture> texture, MTLTextureUsage asked) { return (texture.usage & asked) == asked; }

// The depth and motion of an upscale, for who makes the frames in between.
static void keepForAFrameBetween(SeamsFramesBetweenOfAnUpscale between, id<MTL4CommandBuffer> commandBuffer, id<MTLTexture> depth,
                                 id<MTLTexture> motion, const uint64_t *words, bool historyIsDropped) {
    if (!between.framesBetween) return;
    const SeamsViewOfAFrame view = {
        .nearPlane = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_CAMERA_PLANES]),
        .farPlane = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_CAMERA_PLANES] >> 32),
        .verticalAngle = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_ANGLE_AND_FRAME_TIME]),
        .secondsSinceTheFrameBefore = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_ANGLE_AND_FRAME_TIME] >> 32),
        .motionScaleX = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_MOTION_SCALE]),
        .motionScaleY = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_MOTION_SCALE] >> 32),
        .depthIsReversed = (words[GRAPHICS_LAYER_UPSCALE_FLAGS] & GRAPHICS_LAYER_UPSCALE_DEPTH_IS_REVERSED) != 0,
        .historyIsDropped = historyIsDropped,
    };
    graphics_layer_metal4_keep_for_a_frame_between(between.framesBetween, commandBuffer, depth, motion, &view, between.results);
}

#if GRAPHICS_LAYER_FSR4
// FSR 4 upscales in place of Metal's scaler where it is asked for and takes the frame. False: nothing was encoded.
static bool encodeByFsr4(SeamsUpscaler *upscaler, id<MTL4CommandBuffer> commandBuffer, const uint64_t *words, id<MTLTexture> colour,
                         id<MTLTexture> depth, id<MTLTexture> motion, id<MTLTexture> output, SeamsFramesBetweenOfAnUpscale between) {
    // The frame before was not FSR 4's: its history does not go on.
    static bool theLastWasTaken = false;
    uint64_t flags = words[GRAPHICS_LAYER_UPSCALE_FLAGS];
    bool historyIsDropped = !theLastWasTaken || (flags & GRAPHICS_LAYER_UPSCALE_HISTORY_IS_DROPPED);
    const SeamsFsr4Frame frame = {
        .colour = colour,
        .depth = depth,
        .motion = motion,
        .output = output,
        .exposure = [upscaler exposure],
        .inputWidth = (uint32_t)words[GRAPHICS_LAYER_UPSCALE_INPUT_SIZE],
        .inputHeight = (uint32_t)(words[GRAPHICS_LAYER_UPSCALE_INPUT_SIZE] >> 32),
        .outputWidth = (uint32_t)words[GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE],
        .outputHeight = (uint32_t)(words[GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE] >> 32),
        .jitterX = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_JITTER]),
        .jitterY = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_JITTER] >> 32),
        .motionScaleX = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_MOTION_SCALE]),
        .motionScaleY = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_MOTION_SCALE] >> 32),
        .depthIsReversed = (flags & GRAPHICS_LAYER_UPSCALE_DEPTH_IS_REVERSED) != 0,
        .historyIsDropped = historyIsDropped,
        .findsTheExposure = (flags & GRAPHICS_LAYER_UPSCALE_EXPOSURE_IS_FOUND_BY_THE_SCALER) != 0,
    };
    theLastWasTaken = graphics_layer_fsr4_encode(commandBuffer, [upscaler metalQueue], [upscaler device], &frame);
    if (!theLastWasTaken) return false;
    keepForAFrameBetween(between, commandBuffer, depth, motion, words, historyIsDropped);
    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];
    return true;
}
#endif

bool graphics_layer_metal4_encode_upscale(SeamsUpscaler *upscaler, id<MTL4CommandBuffer> commandBuffer, const uint64_t *words, size_t wordCount,
                                 const SeamsUpscaleHost *host, SeamsFramesBetweenOfAnUpscale between, _Atomic(uint64_t) *results) {
    if (wordCount != GRAPHICS_LAYER_UPSCALE_WORD_COUNT) return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_WORDS);
    uint64_t flags = words[GRAPHICS_LAYER_UPSCALE_FLAGS];
    NSUInteger inputWidth = (uint32_t)words[GRAPHICS_LAYER_UPSCALE_INPUT_SIZE], inputHeight = words[GRAPHICS_LAYER_UPSCALE_INPUT_SIZE] >> 32;
    NSUInteger outputWidth = (uint32_t)words[GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE], outputHeight = words[GRAPHICS_LAYER_UPSCALE_OUTPUT_SIZE] >> 32;
    if (!inputWidth || !inputHeight || !outputWidth || !outputHeight) return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_WORDS);

    id<MTLTexture> colour = host->texture(host->context, words[GRAPHICS_LAYER_UPSCALE_COLOUR]);
    id<MTLTexture> depth = host->texture(host->context, words[GRAPHICS_LAYER_UPSCALE_DEPTH]);
    id<MTLTexture> motion = host->texture(host->context, words[GRAPHICS_LAYER_UPSCALE_MOTION]);
    id<MTLTexture> output = host->texture(host->context, words[GRAPHICS_LAYER_UPSCALE_OUTPUT]);
    if (!colour || !depth || !motion || !output) return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_NO_TEXTURE);
    // The scaler is made for whole textures: a part of one is another thing to ask of it.
    bool inputsAreOfTheSize = colour.width == inputWidth && colour.height == inputHeight && depth.width == inputWidth &&
                              depth.height == inputHeight && motion.width == inputWidth && motion.height == inputHeight;
    if (!inputsAreOfTheSize || output.width != outputWidth || output.height != outputHeight) {
        return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_SIZE_OF_A_TEXTURE);
    }

    ScalerKey key = {
        colour.pixelFormat, depth.pixelFormat, motion.pixelFormat, output.pixelFormat,
        inputWidth, inputHeight, outputWidth, outputHeight,
        (flags & GRAPHICS_LAYER_UPSCALE_EXPOSURE_IS_FOUND_BY_THE_SCALER) != 0,
    };
#if GRAPHICS_LAYER_FSR4
    if (graphics_layer_fsr4_is_asked() && encodeByFsr4(upscaler, commandBuffer, words, colour, depth, motion, output, between)) {
        atomic_fetch_add_explicit(&results[GRAPHICS_LAYER_UPSCALE_ENCODED], 1, memory_order_relaxed);
        return true;
    }
#endif
    bool theScalerIsNew;
    id<MTL4FXTemporalScaler> scaler = [upscaler scalerFor:key isNew:&theScalerIsNew];
    if (!scaler) return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_NO_SCALER);
    if (theScalerIsNew) atomic_fetch_add_explicit(&results[GRAPHICS_LAYER_UPSCALE_SCALERS_MADE], 1, memory_order_relaxed);
    if (!hasTheUsage(colour, scaler.colorTextureUsage) || !hasTheUsage(depth, scaler.depthTextureUsage) ||
        !hasTheUsage(motion, scaler.motionTextureUsage)) {
        return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_USAGE_OF_A_TEXTURE);
    }

    if (!hasTheUsage(output, scaler.outputTextureUsage)) return refused(results, GRAPHICS_LAYER_UPSCALE_REFUSED_USAGE_OF_A_TEXTURE);

    bool historyIsDropped = theScalerIsNew || (flags & GRAPHICS_LAYER_UPSCALE_HISTORY_IS_DROPPED);
    keepForAFrameBetween(between, commandBuffer, depth, motion, words, historyIsDropped);
    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];
    scaler.colorTexture = colour;
    scaler.depthTexture = depth;
    scaler.motionTexture = motion;
    scaler.exposureTexture = key.findsTheExposure ? nil : [upscaler exposure];
    scaler.outputTexture = output;
    scaler.inputContentWidth = inputWidth;
    scaler.inputContentHeight = inputHeight;
    scaler.jitterOffsetX = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_JITTER]);
    scaler.jitterOffsetY = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_JITTER] >> 32);
    scaler.motionVectorScaleX = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_MOTION_SCALE]);
    scaler.motionVectorScaleY = floatOfTheBits(words[GRAPHICS_LAYER_UPSCALE_MOTION_SCALE] >> 32);
    scaler.preExposure = 1.0f;
    scaler.depthReversed = (flags & GRAPHICS_LAYER_UPSCALE_DEPTH_IS_REVERSED) != 0;
    scaler.reset = historyIsDropped;
    [scaler encodeToCommandBuffer:commandBuffer];
    // The scaler keeps what it is given until it is given something else.
    scaler.colorTexture = nil;
    scaler.depthTexture = nil;
    scaler.motionTexture = nil;
    scaler.outputTexture = nil;

    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];
    atomic_fetch_add_explicit(&results[GRAPHICS_LAYER_UPSCALE_ENCODED], 1, memory_order_relaxed);
    return true;
}
