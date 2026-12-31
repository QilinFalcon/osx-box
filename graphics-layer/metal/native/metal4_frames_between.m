#import "metal4_memory_tally.h"
#import "metal4_frames_between.h"
#import "metal4_frames_between_own.h"
#import "metal4_frames_between_flow.h"
#import "metal4_pass_steps.h"
#import "metal4_queue_barrier.h"
#import "metal4_upscale.h"
#import <MetalFX/MetalFX.h>
#include <string.h>

// The dump, by default 3 bursts of 5 presents in a row, the first at present 3200, then every 400. Another plan:
// `GRAPHICS_LAYER_BETWEEN_DUMP_PLAN=<first>,<presents from burst to burst>,<bursts>,<presents of a burst>`, e.g.
// `3200,300,12,5` for twelve bursts over 3,300 presents of driving. Whatever is asked, never more than
// DUMP_MOST_BURSTS bursts, DUMP_HELD presents of a burst, DUMP_MOST_FRAMES frames or DUMP_MOST_BYTES bytes in a run.
// A frame is written DUMP_WAIT presents after it was copied, when the GPU has long run its copy, from a utility queue.
// Five of a burst and not three: Metal's interpolator shows nothing true for the first picture of a history and is
// still poor on the second, so a burst of three leaves the bench one frame to compare, a burst of five three.
enum { DUMP_HELD = 8, DUMP_MOST_BURSTS = 16, DUMP_MOST_FRAMES = 64, DUMP_WAIT = 20 };
static const uint64_t DUMP_MOST_BYTES = 4ull << 30, DUMP_MOST_BYTES_OF_A_FRAME = 200ull << 20;

// What an interpolator is made for. Another one means another interpolator, without history.
typedef struct InterpolatorKey {
    MTLPixelFormat pictureFormat, depthFormat, motionFormat;
    NSUInteger inputWidth, inputHeight, outputWidth, outputHeight;
} InterpolatorKey;

// GRAPHICS_LAYER_DUMP_MEMORY=<address>:<length>[,<address>:<length>...] (hex): bytes of the game for the dump, read
// when the upscale kept the planes and when the picture is shown. For the engine's cameras, in this game:
// 14A02CF40:60 the "final rendered camera" (three vectors, at +0x30 the place packed with its tile of 32 units, at
// +0x50 the angle in degrees; stored by 0x145DB2BD0, whose one caller 0x140A81900.. also fills what follows),
// 14A210D10:10 the number of the slot that caller writes, 14A94BBB0:1CC0 four views of 0x730 bytes by slot,
// 14A94D870:2C0 four camera frames of 0xB0 bytes by slot. Which slot the pictures at hand are of is found from the
// dump. The read asks the kernel, so a wrong address says no and stops nothing.
#import <mach/mach.h>
#import <mach/mach_vm.h>
#include <stdlib.h>
#define MEMORY_REGIONS 6
#define MEMORY_BYTES 12288
static struct { uint64_t at[MEMORY_REGIONS], length[MEMORY_REGIONS]; int count; } memoryAsked = {.count = -1};
static bool memoryOfTheEngine(uint8_t bytes[MEMORY_BYTES]) {
    if (memoryAsked.count < 0) {
        memoryAsked.count = 0;
        const char *said = getenv("GRAPHICS_LAYER_DUMP_MEMORY");
        uint64_t sum = 0;
        while (said && *said && memoryAsked.count < MEMORY_REGIONS) {
            char *end = NULL;
            const uint64_t at = strtoull(said, &end, 16);
            if (!end || *end != ':') break;
            const uint64_t length = strtoull(end + 1, &end, 16);
            if (!at || !length || sum + length > MEMORY_BYTES) break;
            memoryAsked.at[memoryAsked.count] = at;
            memoryAsked.length[memoryAsked.count++] = length;
            sum += length;
            said = *end == ',' ? end + 1 : end;
        }
    }
    uint64_t offset = 0;
    for (int region = 0; region < memoryAsked.count; region++) {
        mach_vm_size_t got = 0;
        if (mach_vm_read_overwrite(mach_task_self(), memoryAsked.at[region], memoryAsked.length[region], (mach_vm_address_t)(bytes + offset), &got) != KERN_SUCCESS ||
            got != memoryAsked.length[region])
            memset(bytes + offset, 0xEE, memoryAsked.length[region]);
        offset += memoryAsked.length[region];
    }
    return memoryAsked.count > 0;
}
static NSString *hexOfTheMemory(const uint8_t *_Nullable bytes) {
    if (!bytes) return @"";
    NSMutableString *hex = [NSMutableString new];
    uint64_t offset = 0;
    for (int region = 0; region < memoryAsked.count; region++) {
        [hex appendFormat:@"%s%llx:", region ? "," : "", memoryAsked.at[region]];
        for (uint64_t byte = 0; byte < memoryAsked.length[region]; byte++) [hex appendFormat:@"%02x", bytes[offset + byte]];
        offset += memoryAsked.length[region];
    }
    return hex;
}

// The camera frame in the slot of the side that draws, in the game of 30 Dec 2026 (metal4_frames_between_own.h).
// Not known where the environment does not ask, the read fails or the words are no camera.
static SeamsCameraOfTheEngine cameraOfTheSideThatDraws(void) {
    SeamsCameraOfTheEngine none = {.known = false};
    static int asked = -1;
    if (asked < 0) asked = getenv("GRAPHICS_LAYER_ENGINE_CAMERAS") != NULL;
    if (!asked) return none;
    int32_t slot = -1;
    mach_vm_size_t got = 0;
    if (mach_vm_read_overwrite(mach_task_self(), 0x14A210D14ull, 4, (mach_vm_address_t)&slot, &got) != KERN_SUCCESS || got != 4 || slot < 0 || slot > 3) return none;
    uint8_t frame[0xB0];
    if (mach_vm_read_overwrite(mach_task_self(), 0x14A94D870ull + (uint64_t)slot * 0xB0, sizeof frame, (mach_vm_address_t)frame, &got) != KERN_SUCCESS || got != sizeof frame) return none;
    return seamsCameraFrom(frame);
}

@implementation SeamsFramesBetween {
    id<MTLDevice> _device;
    SeamsQueue *_queue;
    id<MTL4Compiler> _compiler;
    // Depth and motion as the last upscale had them, and whether a present has used them.
    id<MTLTexture> _keptDepth, _keptMotion;
    SeamsViewOfAFrame _view;
    // The engine's camera of the rendered picture as it stood when the upscale kept the planes (see memoryOfTheEngine).
    uint8_t _memoryWhenKept[MEMORY_BYTES];
    bool _memoryWasRead;
    // GRAPHICS_LAYER_ENGINE_CAMERAS=1: the engine's camera of the picture whose planes the upscale kept, and of the
    // picture before (cameraOfTheSideThatDraws), for SEAMS_OWN_BETWEEN_VARIANT_CAMERAS.
    SeamsCameraOfTheEngine _cameraKept, _cameraOfThePictureBefore;
    bool _somethingIsKept;
    // The interpolator, and the one before it: a command buffer not yet run may hold its work.
    id<MTL4FXFrameInterpolator> _interpolator, _interpolatorBefore;
    InterpolatorKey _key;
    id<MTLTexture> _made;
    // A picture went by without being given to the interpolator: what it keeps of the
    // picture before is older than the frame before.
    bool _aPictureWasLeftOut;
    // The layer's own frame between (metal4_frames_between_own.h), all of it made at the first frame that asks.
    // Asked once for each pair of formats, built or not.
    MTLPixelFormat _ownPictureFormat, _ownDepthFormat;
    id<MTLRenderPipelineState> _ownPipeline, _ownInpainted;
    id<MTLComputePipelineState> _ownDilated, _ownFused, _ownField, _ownFirstVectors, _ownNextVectors, _ownMask, _ownFirstColours, _ownNextColours, _ownQuads, _ownInpaintedByAKernel, _ownPrimaries, _ownSecondaries;
    id<MTLBuffer> _ownFieldBuffer, _ownViews;
    NSUInteger _ownViewNumber;
    // The picture before, and whether it and the dilated distance of its frame are that.
    id<MTLTexture> _ownMade, _ownPictureBefore, _ownWeights, _ownDilatedMotion[2], _ownMaskTexture;
    bool _ownHistory;
    // GRAPHICS_LAYER_OWN_BETWEEN_OTHER_PICTURE=1: the game has two back buffers and uses them in turn
    // (docs/graphics-interface/present.md), so the picture before still stands in the other one when this frame is
    // made, and nothing writes to it before the game's next frame, which is later on the queue. Then it is read
    // where it is and not copied (30 MB a frame of 2560 x 1440). The same picture twice in a row: no frame is made
    // of the second, and it is copied as before.
    id<MTLTexture> _ownLastPicture;
    bool _ownCopyStands;
    // The dilated distance of this frame and of the one before, by turns; the tables by turns too, so that none is
    // written anew while a command buffer of the frame before may still read it.
    id<MTLTexture> _ownDilatedDistance[2];
    NSUInteger _ownTurn;
    id<MTLTexture> _ownVectors[SEAMS_OWN_BETWEEN_VECTOR_LEVELS], _ownColours[SEAMS_OWN_BETWEEN_COLOUR_LEVELS];
    id<MTL4ArgumentTable> _ownTable[2], _ownTablesOfVectors[2][SEAMS_OWN_BETWEEN_VECTOR_LEVELS], _ownTablesOfColours[2][SEAMS_OWN_BETWEEN_COLOUR_LEVELS];
    // Their optical flow beside the game's vectors, where `GRAPHICS_LAYER_OWN_BETWEEN_FLOW` asks for it
    // (metal4_frames_between_flow.h): built with the rest, whether the luminance of the picture before is that, and
    // how many frames were made in a row.
    SeamsFlow _flow;
    bool _flowIsBuilt, _flowHasTheLuminanceBefore;
    uint32_t _ownFramesInARow;
    // The dump of what an interpolator is given (`GRAPHICS_LAYER_BETWEEN_DUMP`, below).
    NSString *_dumpFolder;
    bool _dumpIsAskedFor;
    uint64_t _dumpPresents, _dumpFirst, _dumpBetweenBursts, _dumpBursts, _dumpFramesOfABurst, _dumpBytes;
    int _dumpFrames;
    // The frames copied and not yet written: the buffer, its parts, what is said of it, and the present it is written at.
    id<MTLBuffer> _dumpBuffers[DUMP_HELD];
    NSMutableArray<NSDictionary *> *_dumpParts[DUMP_HELD];
    NSString *_dumpSaid[DUMP_HELD], *_dumpNames[DUMP_HELD];
    uint64_t _dumpDue[DUMP_HELD];
    // The frame being copied in this present, or -1; where the made frame goes in its buffer.
    int _dumpNow;
    NSUInteger _dumpOffsetOfMade;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device queue:(SeamsQueue *)queue {
    if (!(self = [super init])) return nil;
    if (!graphics_layer_metal4_the_scaler_may_be_used() || ![MTLFXFrameInterpolatorDescriptor supportsMetal4FX:device]) return nil;
    _device = device;
    _queue = queue;
    _compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:nil];
    return _compiler ? self : nil;
}

static bool counted(_Atomic(uint64_t) *results, int word) {
    atomic_fetch_add_explicit(&results[word], 1, memory_order_relaxed);
    return false;
}

static bool hasTheUsage(id<MTLTexture> texture, MTLTextureUsage asked) { return (texture.usage & asked) == asked; }

// A private texture of this file's, resident on the queue, in place of `before`, which is
// given back.
- (nullable id<MTLTexture>)textureOf:(MTLPixelFormat)format
                               width:(NSUInteger)width
                              height:(NSUInteger)height
                               usage:(MTLTextureUsage)usage
                           inPlaceOf:(nullable id<MTLTexture>)before {
    if (before) [_queue giveBack:before];
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    descriptor.usage = usage;
    descriptor.storageMode = MTLStorageModePrivate;
    id<MTLTexture> texture = [_device newTextureWithDescriptor:descriptor];
    seamsMemoryNote(SeamsMemoryFramesBetween, texture, _device, texture.allocatedSize);
    if (texture) [_queue makeResident:texture];
    return texture;
}

static void copyWhole(id<MTL4ComputeCommandEncoder> encoder, id<MTLTexture> from, id<MTLTexture> to) {
    [encoder copyFromTexture:from sourceSlice:0 sourceLevel:0 toTexture:to destinationSlice:0 destinationLevel:0 sliceCount:1 levelCount:1];
}

- (bool)keepDepth:(id<MTLTexture>)depth
           motion:(id<MTLTexture>)motion
             view:(const SeamsViewOfAFrame *)view
               in:(id<MTL4CommandBuffer>)commandBuffer
          results:(_Atomic(uint64_t) *)results {
    _somethingIsKept = false;
    if (depth.width != motion.width || depth.height != motion.height) return counted(results, GRAPHICS_LAYER_BETWEEN_NO_TEXTURE);
    bool fits = _keptDepth && _keptMotion && _keptDepth.pixelFormat == depth.pixelFormat &&
                _keptMotion.pixelFormat == motion.pixelFormat && _keptDepth.width == depth.width && _keptDepth.height == depth.height;
    if (!fits) {
        // Read by the interpolator; whether it asks more of them is found when it is made.
        NSUInteger width = depth.width, height = depth.height;
        _keptDepth = [self textureOf:depth.pixelFormat width:width height:height usage:MTLTextureUsageShaderRead inPlaceOf:_keptDepth];
        _keptMotion = [self textureOf:motion.pixelFormat width:width height:height usage:MTLTextureUsageShaderRead inPlaceOf:_keptMotion];
        if (!_keptDepth || !_keptMotion) return counted(results, GRAPHICS_LAYER_BETWEEN_NO_TEXTURE);
    }
    id<MTL4ComputeCommandEncoder> encoder = seamsEncoderBehindAQueueBarrier(commandBuffer);
    copyWhole(encoder, depth, _keptDepth);
    copyWhole(encoder, motion, _keptMotion);
    [encoder endEncoding];
    _view = *view;
    _memoryWasRead = memoryOfTheEngine(_memoryWhenKept);
    _cameraKept = cameraOfTheSideThatDraws();
    _somethingIsKept = true;
    return true;
}

// --- The dump -----------------------------------------------------------------------------------------------
// `GRAPHICS_LAYER_BETWEEN_DUMP=<folder>`: what the interpolator is given, for the bench that runs Metal's and ours on
// it away from the game (prototypes/metal-experiments/frames-between.m, `real`). For a present number N of a burst:
//   N.json          every number (below), written last: a frame without it is not whole
//   N-colour.raw    the picture, rows from the top, texels as the format has them, no padding
//   N-depth.raw     the depth the upscale kept (of a depth and stencil format: the depth alone, 32-bit floats)
//   N-motion.raw    the motion the upscale kept
//   N-made.raw      the frame the layer's own path made between this picture and the one before, if it made one
// The picture before is the colour of N-1 in the same burst. The jitter is not here: the layer is not told it where
// the frame between is made (Metal's interpolator is given 0 for it).

static NSUInteger bytesOfATexel(MTLPixelFormat format) {
    switch (format) {
    case MTLPixelFormatRGBA8Unorm: case MTLPixelFormatRGBA8Unorm_sRGB: case MTLPixelFormatBGRA8Unorm: case MTLPixelFormatBGRA8Unorm_sRGB:
    case MTLPixelFormatRGB10A2Unorm: case MTLPixelFormatBGR10A2Unorm: case MTLPixelFormatRG11B10Float: case MTLPixelFormatRG16Float:
    case MTLPixelFormatR32Float: case MTLPixelFormatDepth32Float: case MTLPixelFormatDepth32Float_Stencil8: case MTLPixelFormatRG16Snorm:
    case MTLPixelFormatRG16Unorm:
        return 4;
    case MTLPixelFormatRGBA16Float: case MTLPixelFormatRG32Float:
        return 8;
    case MTLPixelFormatRGBA32Float:
        return 16;
    case MTLPixelFormatR16Float: case MTLPixelFormatDepth16Unorm:
        return 2;
    default:
        return 0;
    }
}

static void copyForTheDump(id<MTL4ComputeCommandEncoder> encoder, id<MTLTexture> from, id<MTLBuffer> to, NSUInteger offset) {
    NSUInteger row = from.width * bytesOfATexel(from.pixelFormat);
    MTLBlitOption option = from.pixelFormat == MTLPixelFormatDepth32Float_Stencil8 ? MTLBlitOptionDepthFromDepthStencil : MTLBlitOptionNone;
    [encoder copyFromTexture:from sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(from.width, from.height, 1)
                    toBuffer:to destinationOffset:offset destinationBytesPerRow:row destinationBytesPerImage:row * from.height options:option];
}

// Writes the frames whose time has come, each from a utility queue; the buffer goes back to the queue here.
- (void)writeTheDumpsDue {
    for (int slot = 0; slot < DUMP_HELD; slot++) {
        if (!_dumpBuffers[slot] || _dumpDue[slot] > _dumpPresents) continue;
        id<MTLBuffer> buffer = _dumpBuffers[slot];
        NSArray<NSDictionary *> *parts = [_dumpParts[slot] copy];
        NSString *said = _dumpSaid[slot], *name = _dumpNames[slot], *folder = _dumpFolder;
        _dumpBuffers[slot] = nil;
        _dumpParts[slot] = nil;
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
            NSMutableString *files = [NSMutableString string];
            for (NSDictionary *part in parts) {
                NSString *path = [NSString stringWithFormat:@"%@/%@-%@.raw", folder, name, part[@"what"]];
                NSData *data = [NSData dataWithBytesNoCopy:(uint8_t *)buffer.contents + [part[@"offset"] unsignedIntegerValue]
                                                    length:[part[@"length"] unsignedIntegerValue]
                                              freeWhenDone:NO];
                if ([data writeToFile:path atomically:NO]) [files appendFormat:@"%@ ", part[@"what"]];
            }
            NSString *whole = [NSString stringWithFormat:@"{%@, \"written\": \"%@\"}\n", said, files];
            [whole writeToFile:[NSString stringWithFormat:@"%@/%@.json", folder, name] atomically:YES encoding:NSUTF8StringEncoding error:nil];
        });
        [_queue giveBack:buffer];
    }
}

// Copies the picture and what the upscale kept aside, where this present is one of a burst. Before either interpolator.
- (void)dumpWhatIsGiven:(id<MTLTexture>)picture in:(id<MTL4CommandBuffer>)commandBuffer {
    _dumpNow = -1;
    if (!_dumpIsAskedFor) {
        _dumpIsAskedFor = true;
        const char *folder = getenv("GRAPHICS_LAYER_BETWEEN_DUMP"), *plan = getenv("GRAPHICS_LAYER_BETWEEN_DUMP_PLAN");
        if (folder && *folder) {
            _dumpFolder = @(folder);
            [[NSFileManager defaultManager] createDirectoryAtPath:_dumpFolder withIntermediateDirectories:YES attributes:nil error:nil];
        }
        unsigned long long first = 3200, between = 400, bursts = 3, ofABurst = 5;
        if (plan) sscanf(plan, "%llu,%llu,%llu,%llu", &first, &between, &bursts, &ofABurst);
        _dumpFirst = first;
        _dumpBursts = MIN(MAX(bursts, 1ull), (unsigned long long)DUMP_MOST_BURSTS);
        _dumpFramesOfABurst = MIN(MAX(ofABurst, 2ull), (unsigned long long)DUMP_HELD);
        // A burst is over and written before the next begins.
        _dumpBetweenBursts = MAX(between, _dumpFramesOfABurst + DUMP_WAIT + 1);
    }
    if (!_dumpFolder) return;
    _dumpPresents++;
    // A file named `now` in the folder asks for the bursts from here on, as often as it is put there: looked for
    // every 30 presents, and taken away.
    if (_dumpPresents % 30 == 0) {
        NSString *now = [_dumpFolder stringByAppendingPathComponent:@"now"];
        if ([[NSFileManager defaultManager] fileExistsAtPath:now]) {
            [[NSFileManager defaultManager] removeItemAtPath:now error:nil];
            _dumpFirst = _dumpPresents + 5;
            _dumpFrames = 0;
        }
    }
    [self writeTheDumpsDue];
    if (_dumpPresents < _dumpFirst || !_somethingIsKept) return;
    uint64_t since = _dumpPresents - _dumpFirst, burst = since / _dumpBetweenBursts, inBurst = since % _dumpBetweenBursts;
    if (burst >= _dumpBursts || inBurst >= _dumpFramesOfABurst || _dumpFrames >= DUMP_MOST_FRAMES) return;
    id<MTLTexture> depth = _keptDepth, motion = _keptMotion;
    NSUInteger ofPicture = picture.width * picture.height * bytesOfATexel(picture.pixelFormat);
    NSUInteger ofDepth = depth.width * depth.height * bytesOfATexel(depth.pixelFormat), ofMotion = motion.width * motion.height * bytesOfATexel(motion.pixelFormat);
    // The made frame is of the picture's size and format.
    NSUInteger length = 2 * ofPicture + ofDepth + ofMotion;
    int slot = -1;
    for (int i = 0; i < DUMP_HELD; i++) {
        if (!_dumpBuffers[i]) slot = i;
    }
    if (!ofPicture || !ofDepth || !ofMotion || slot < 0 || length > DUMP_MOST_BYTES_OF_A_FRAME || _dumpBytes + length > DUMP_MOST_BYTES) {
        fprintf(stderr, "graphics layer: present %llu is not dumped (formats %lu %lu %lu, %lu bytes)\n", _dumpPresents, (unsigned long)picture.pixelFormat,
                (unsigned long)depth.pixelFormat, (unsigned long)motion.pixelFormat, (unsigned long)length);
        return;
    }
    id<MTLBuffer> buffer = [_device newBufferWithLength:length options:MTLResourceStorageModeShared];
    if (!buffer) return;
    [_queue makeResident:buffer];
    id<MTL4ComputeCommandEncoder> encoder = seamsEncoderBehindAQueueBarrier(commandBuffer);
    copyForTheDump(encoder, picture, buffer, 0);
    copyForTheDump(encoder, depth, buffer, ofPicture);
    copyForTheDump(encoder, motion, buffer, ofPicture + ofDepth);
    [encoder endEncoding];
    _dumpBuffers[slot] = buffer;
    _dumpParts[slot] = [NSMutableArray arrayWithArray:@[
        @{@"what" : @"colour", @"offset" : @0, @"length" : @(ofPicture)}, @{@"what" : @"depth", @"offset" : @(ofPicture), @"length" : @(ofDepth)},
        @{@"what" : @"motion", @"offset" : @(ofPicture + ofDepth), @"length" : @(ofMotion)}
    ]];
    static uint8_t shownBytes[MEMORY_BYTES];
    const uint8_t *shown = memoryOfTheEngine(shownBytes) ? shownBytes : NULL;
    _dumpNames[slot] = [NSString stringWithFormat:@"%llu", _dumpPresents];
    _dumpSaid[slot] = [NSString
        stringWithFormat:@"\"present\": %llu, \"burst\": %llu, \"in_burst\": %llu, \"width\": %lu, \"height\": %lu, \"colour_format\": %lu, "
                         @"\"depth_width\": %lu, \"depth_height\": %lu, \"depth_format\": %lu, \"depth_bytes_of_a_texel\": %lu, \"motion_format\": %lu, "
                         @"\"near\": %.9g, \"far\": %.9g, \"vertical_angle\": %.9g, \"seconds\": %.9g, \"motion_scale_x\": %.9g, \"motion_scale_y\": %.9g, "
                         @"\"depth_is_reversed\": %d, \"history_is_dropped\": %d, \"jitter\": \"not told\", \"memory_when_kept\": \"%@\", \"memory_when_shown\": \"%@\"",
                         _dumpPresents, burst, inBurst, (unsigned long)picture.width, (unsigned long)picture.height, (unsigned long)picture.pixelFormat,
                         (unsigned long)depth.width, (unsigned long)depth.height, (unsigned long)depth.pixelFormat,
                         (unsigned long)bytesOfATexel(depth.pixelFormat), (unsigned long)motion.pixelFormat, _view.nearPlane, _view.farPlane,
                         _view.verticalAngle, _view.secondsSinceTheFrameBefore, _view.motionScaleX, _view.motionScaleY, (int)_view.depthIsReversed,
                         (int)_view.historyIsDropped, hexOfTheMemory(_memoryWasRead ? _memoryWhenKept : NULL), hexOfTheMemory(shown)];
    _dumpDue[slot] = _dumpPresents + DUMP_WAIT;
    _dumpNow = slot;
    _dumpOffsetOfMade = ofPicture + ofDepth + ofMotion;
    _dumpBytes += length;
    _dumpFrames++;
}

// More of this present into what its dump says: which interpolator had it, and why no made frame is beside it.
- (void)dumpSays:(NSString *)more {
    if (_dumpNow < 0 || !_dumpBuffers[_dumpNow] || !_dumpSaid[_dumpNow]) return;
    _dumpSaid[_dumpNow] = [_dumpSaid[_dumpNow] stringByAppendingFormat:@", %@", more];
}

// The frame the layer's own path made in this present, into the dump of the present.
- (void)dumpTheMade:(id<MTLTexture>)made in:(id<MTL4CommandBuffer>)commandBuffer {
    if (_dumpNow < 0 || !_dumpBuffers[_dumpNow]) return;
    NSUInteger length = made.width * made.height * bytesOfATexel(made.pixelFormat);
    if (!length || _dumpOffsetOfMade + length > _dumpBuffers[_dumpNow].length) return;
    id<MTL4ComputeCommandEncoder> encoder = seamsEncoderBehindAQueueBarrier(commandBuffer);
    copyForTheDump(encoder, made, _dumpBuffers[_dumpNow], _dumpOffsetOfMade);
    [encoder endEncoding];
    [_dumpParts[_dumpNow] addObject:@{@"what" : @"made", @"offset" : @(_dumpOffsetOfMade), @"length" : @(length)}];
}

enum { OWN_VIEW_COUNT = 16 };

static bool isOf(id<MTLTexture> _Nullable texture, MTLPixelFormat format, NSUInteger width, NSUInteger height) {
    return texture && texture.pixelFormat == format && texture.width == width && texture.height == height;
}

static bool isADepthFormat(MTLPixelFormat format) {
    return format == MTLPixelFormatDepth32Float || format == MTLPixelFormatDepth16Unorm || format == MTLPixelFormatDepth32Float_Stencil8;
}

// The numbers of such a picture are light as it is, and not sRGB's curve in plain bytes.
static bool isLinear(MTLPixelFormat format) {
    return format == MTLPixelFormatRGBA16Float || format == MTLPixelFormatRGBA32Float || format == MTLPixelFormatRG11B10Float ||
           format == MTLPixelFormatRGBA8Unorm_sRGB || format == MTLPixelFormatBGRA8Unorm_sRGB;
}

- (void)buildOurOwnFor:(MTLPixelFormat)pictureFormat depthIsADepth:(bool)depthIsADepth {
    _ownPipeline = nil;
    MTLCompileOptions *options = [MTLCompileOptions new];
    if (!depthIsADepth) options.preprocessorMacros = @{@"DEPTH_IS_PLAIN" : @"1"};
    NSError *reason = nil;
    id<MTLLibrary> library = [_device newLibraryWithSource:seamsOwnBetweenSource options:options error:&reason];
    if (!library) {
        fprintf(stderr, "graphics layer: the layer's own frame between is not built: %s\n", reason.localizedDescription.UTF8String);
        return;
    }
    id<MTLComputePipelineState> (^kernel)(NSString *) = ^id<MTLComputePipelineState>(NSString *name) {
        id<MTLFunction> function = [library newFunctionWithName:name];
        return function ? [self->_device newComputePipelineStateWithFunction:function error:nil] : nil;
    };
    _ownDilated = kernel(@"dilatedOfTheFrame");
    _ownField = kernel(@"fieldOfTheFrame");
    _ownFirstVectors = kernel(@"firstOfTheVectorPyramid");
    _ownNextVectors = kernel(@"nextOfTheVectorPyramid");
    _ownMask = kernel(@"maskOfTheFrame");
    _ownFirstColours = kernel(@"firstOfTheColourPyramid");
    _ownNextColours = kernel(@"nextOfTheColourPyramid");
    _ownQuads = kernel(@"quadsOfTheFrame");
    _ownInpaintedByAKernel = kernel(@"inpaintedOfTheFrame");
    _ownPrimaries = kernel(@"primariesOfTheField");
    // GRAPHICS_LAYER_OWN_BETWEEN_FUSED=1: the dilation and the primaries in one kernel (with the two fields); the
    // same pictures to the byte on the bench, 0.03 to 0.07 ms less.
    if (getenv("GRAPHICS_LAYER_OWN_BETWEEN_FUSED")) _ownFused = kernel(@"dilatedWithPrimaries");
    _ownSecondaries = kernel(@"secondariesOfTheField");
    if (!_ownDilated || !_ownField || !_ownFirstVectors || !_ownNextVectors || !_ownMask || !_ownFirstColours || !_ownNextColours) return;
    // `GRAPHICS_LAYER_OWN_BETWEEN_FLOW=1` theirs, `2` and `3` the search ends at half and at a quarter of the picture;
    // `..._FLOW_LEFT_OUT=<n>` top levels left out, `..._FLOW_HALF_ROWS` every other row of a block compared.
    _flowIsBuilt = getenv("GRAPHICS_LAYER_OWN_BETWEEN_FLOW") != NULL && seamsFlowBuild(&_flow, _device, library);
    seamsFlowChoose(&_flow, getenv("GRAPHICS_LAYER_OWN_BETWEEN_FLOW"), getenv("GRAPHICS_LAYER_OWN_BETWEEN_FLOW_LEFT_OUT"), getenv("GRAPHICS_LAYER_OWN_BETWEEN_FLOW_HALF_ROWS"));
    _flowHasTheLuminanceBefore = false;
    MTLRenderPipelineDescriptor *descriptor = [MTLRenderPipelineDescriptor new];
    descriptor.vertexFunction = [library newFunctionWithName:@"cornerOfTheFrame"];
    descriptor.fragmentFunction = [library newFunctionWithName:@"texelInpainted"];
    descriptor.colorAttachments[0].pixelFormat = pictureFormat;
    if (!descriptor.vertexFunction || !descriptor.fragmentFunction) return;
    _ownInpainted = [_device newRenderPipelineStateWithDescriptor:descriptor error:nil];
    descriptor.fragmentFunction = [library newFunctionWithName:@"texelOfTheFrame"];
    descriptor.colorAttachments[1].pixelFormat = MTLPixelFormatR8Unorm;
    if (!descriptor.fragmentFunction || !_ownInpainted) return;
    _ownPipeline = [_device newRenderPipelineStateWithDescriptor:descriptor error:nil];
}

static void dispatchOver(id<MTL4ComputeCommandEncoder> encoder, id<MTLComputePipelineState> kernel, id<MTL4ArgumentTable> table, NSUInteger width, NSUInteger height) {
    [encoder barrierAfterEncoderStages:MTLStageDispatch | MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setComputePipelineState:kernel];
    [encoder setArgumentTable:table];
    [encoder dispatchThreads:MTLSizeMake(width, height, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
}

// The layer's own frame between in place of Metal's: the steps of metal4_frames_between_own.h, as the bench
// encodes them (prototypes/metal-experiments/frames-between.m).
- (nullable id<MTLTexture>)encodeOurOwnBefore:(id<MTLTexture>)picture in:(id<MTL4CommandBuffer>)commandBuffer results:(_Atomic(uint64_t) *)results {
    // Metal's interpolator sees none of these pictures.
    _aPictureWasLeftOut = true;
    if (!_somethingIsKept) {
        _ownHistory = false;
        counted(results, GRAPHICS_LAYER_BETWEEN_NOTHING_KEPT);
        return nil;
    }
    _somethingIsKept = false;
    id<MTLTexture> depth = _keptDepth, motion = _keptMotion;
    const NSUInteger width = depth.width, height = depth.height;
    if (_ownPictureFormat != picture.pixelFormat || _ownDepthFormat != depth.pixelFormat) {
        [self buildOurOwnFor:picture.pixelFormat depthIsADepth:isADepthFormat(depth.pixelFormat)];
        _ownPictureFormat = picture.pixelFormat;
        _ownDepthFormat = depth.pixelFormat;
    }
    if (!_ownViews) {
        MTL4ArgumentTableDescriptor *whole = [MTL4ArgumentTableDescriptor new], *ofALevel = [MTL4ArgumentTableDescriptor new];
        whole.maxBufferBindCount = SEAMS_OWN_BETWEEN_BUFFER_COUNT;
        whole.maxTextureBindCount = SEAMS_OWN_BETWEEN_TEXTURE_COUNT;
        ofALevel.maxBufferBindCount = SEAMS_OWN_BETWEEN_BUFFER_COUNT;
        ofALevel.maxTextureBindCount = 3;
        for (int turn = 0; turn < 2; turn++) {
            _ownTable[turn] = [_device newArgumentTableWithDescriptor:whole error:nil];
            for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) _ownTablesOfVectors[turn][level] = [_device newArgumentTableWithDescriptor:ofALevel error:nil];
            for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) _ownTablesOfColours[turn][level] = [_device newArgumentTableWithDescriptor:ofALevel error:nil];
        }
        _ownViews = [_device newBufferWithLength:OWN_VIEW_COUNT * sizeof(SeamsOwnBetweenView) options:MTLResourceStorageModeShared];
        if (_ownViews) [_queue makeResident:_ownViews];
    }
    bool tablesAreMade = _ownTable[0] && _ownTable[1];
    for (int turn = 0; turn < 2; turn++) {
        for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) tablesAreMade = tablesAreMade && _ownTablesOfVectors[turn][level];
        for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) tablesAreMade = tablesAreMade && _ownTablesOfColours[turn][level];
    }
    if (!_ownPipeline || !tablesAreMade || !_ownViews) {
        counted(results, GRAPHICS_LAYER_BETWEEN_NO_INTERPOLATOR);
        return nil;
    }
    // GRAPHICS_LAYER_OWN_BETWEEN_BY_KERNELS=1: the frame, the first level of its pyramid and the inpainting are made by
    // kernels in the one encoder of the other steps (quadsOfTheFrame, inpaintedOfTheFrame): no pass that loads and
    // stores the whole picture for the few texels inpainted, and the made picture is not read again for the pyramid.
    // GRAPHICS_LAYER_OWN_BETWEEN_TWO_FIELDS=1: primaries, then secondaries (primariesOfTheField): the same pictures
    // give the same frame.
    static int byKernels = -1, twoFields = -1;
    if (byKernels < 0) {
        byKernels = getenv("GRAPHICS_LAYER_OWN_BETWEEN_BY_KERNELS") != NULL && _ownQuads && _ownInpaintedByAKernel;
        twoFields = getenv("GRAPHICS_LAYER_OWN_BETWEEN_TWO_FIELDS") != NULL && _ownPrimaries && _ownSecondaries;
        fprintf(stderr, "layer: own frames between: by kernels %d, the field in two %d\n", byKernels, twoFields);
    }
    const MTLTextureUsage written = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite,
                          drawn = MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget | (byKernels ? MTLTextureUsageShaderWrite : 0);
    if (!isOf(_ownMade, picture.pixelFormat, picture.width, picture.height)) {
        _ownMade = [self textureOf:picture.pixelFormat width:picture.width height:picture.height usage:drawn inPlaceOf:_ownMade];
        _ownPictureBefore = [self textureOf:picture.pixelFormat width:picture.width height:picture.height usage:MTLTextureUsageShaderRead inPlaceOf:_ownPictureBefore];
        _ownWeights = [self textureOf:MTLPixelFormatR8Unorm width:picture.width height:picture.height usage:drawn inPlaceOf:_ownWeights];
        for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
            NSUInteger w = MAX(picture.width >> (level + 1), 1), h = MAX(picture.height >> (level + 1), 1);
            _ownColours[level] = [self textureOf:MTLPixelFormatRGBA16Float width:w height:h usage:written inPlaceOf:_ownColours[level]];
        }
        _ownHistory = false;
    }
    if (!isOf(_ownDilatedMotion[0], MTLPixelFormatRG16Float, width, height)) {
        _ownDilatedMotion[0] = [self textureOf:MTLPixelFormatRG16Float width:width height:height usage:written inPlaceOf:_ownDilatedMotion[0]];
        _ownDilatedMotion[1] = [self textureOf:MTLPixelFormatRG16Float width:width height:height usage:written inPlaceOf:_ownDilatedMotion[1]];
        _ownDilatedDistance[0] = [self textureOf:MTLPixelFormatRG32Float width:width height:height usage:written inPlaceOf:_ownDilatedDistance[0]];
        _ownDilatedDistance[1] = [self textureOf:MTLPixelFormatRG32Float width:width height:height usage:written inPlaceOf:_ownDilatedDistance[1]];
        _ownMaskTexture = [self textureOf:MTLPixelFormatRG8Unorm width:width height:height usage:written inPlaceOf:_ownMaskTexture];
        for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
            NSUInteger w = MAX(width >> (level + 1), 1), h = MAX(height >> (level + 1), 1);
            _ownVectors[level] = [self textureOf:MTLPixelFormatRGBA16Float width:w height:h usage:written inPlaceOf:_ownVectors[level]];
        }
        if (_ownFieldBuffer) [_queue giveBack:_ownFieldBuffer];
        _ownFieldBuffer = [_device newBufferWithLength:seamsOwnBetweenPlacesOf(width, height) * sizeof(uint32_t) * SEAMS_OWN_BETWEEN_WORDS_OF_A_PLACE options:MTLResourceStorageModePrivate];
        if (_ownFieldBuffer) [_queue makeResident:_ownFieldBuffer];
        _ownHistory = false;
    }
    bool texturesAreMade = _ownMade && _ownPictureBefore && _ownWeights && _ownDilatedMotion[0] && _ownDilatedMotion[1] && _ownDilatedDistance[0] && _ownDilatedDistance[1] && _ownMaskTexture &&
                           _ownFieldBuffer;
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) texturesAreMade = texturesAreMade && _ownColours[level];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) texturesAreMade = texturesAreMade && _ownVectors[level];
    if (!texturesAreMade) {
        _ownHistory = false;
        counted(results, GRAPHICS_LAYER_BETWEEN_NO_TEXTURE);
        return nil;
    }
    static int asTheirs = -1;
    if (asTheirs < 0) asTheirs = getenv("GRAPHICS_LAYER_OWN_BETWEEN_AS_THEIRS") != NULL;
    // `GRAPHICS_LAYER_OWN_BETWEEN_VARIANT=<bits>`: what is tried beside the plain port (SEAMS_OWN_BETWEEN_VARIANT_...).
    static int variant = -1;
    if (variant < 0) variant = getenv("GRAPHICS_LAYER_OWN_BETWEEN_VARIANT") ? atoi(getenv("GRAPHICS_LAYER_OWN_BETWEEN_VARIANT")) & 0xffff : 0;
    const NSUInteger turn = _ownTurn;
    _ownTurn ^= 1;
    _ownViewNumber = (_ownViewNumber + 1) % OWN_VIEW_COUNT;
    SeamsOwnBetweenView *view = (SeamsOwnBetweenView *)_ownViews.contents + _ownViewNumber;
    const float tanHalf = tanf((_view.verticalAngle > 0.01f && _view.verticalAngle < 3.0f ? _view.verticalAngle : 0.87f) / 2);
    const float aspect = (float)picture.width / (float)picture.height;
    *view = (SeamsOwnBetweenView){
        .motionToPicture = {_view.motionScaleX / (float)width, _view.motionScaleY / (float)height},
        .sizeOfDepth = {(float)width, (float)height},
        .sizeOfThePicture = {(float)picture.width, (float)picture.height},
        .nearPlane = _view.nearPlane,
        .farPlane = _view.farPlane,
        .depthIsReversed = _view.depthIsReversed,
        .colourIsLinear = isLinear(picture.pixelFormat),
        .cornerOverCentre = sqrtf(1 + tanHalf * tanHalf * (1 + aspect * aspect)),
        .hiddenFromBefore = !asTheirs,
        .variant = (uint32_t)variant,
    };
    // The angle the engine's camera has must be the one the game told its upscale, or the words are of something else.
    if (_cameraKept.known && fabsf(_cameraKept.angle * (float)(M_PI / 180) - _view.verticalAngle) > 0.01f) _cameraKept.known = false;
    seamsCamerasInto(view, _cameraKept, _ownHistory ? _cameraOfThePictureBefore : (SeamsCameraOfTheEngine){.known = false}, aspect);
    _cameraOfThePictureBefore = _cameraKept;
    const uint64_t viewAddress = _ownViews.gpuAddress + _ownViewNumber * sizeof(SeamsOwnBetweenView);
    id<MTL4ArgumentTable> table = _ownTable[turn];
    [table setTexture:picture.gpuResourceID atIndex:0];
    static int otherPicture = -1;
    if (otherPicture < 0) otherPicture = getenv("GRAPHICS_LAYER_OWN_BETWEEN_OTHER_PICTURE") != NULL;
    const bool otherStands = otherPicture && _ownHistory && _ownLastPicture && _ownLastPicture != picture && _ownLastPicture.pixelFormat == picture.pixelFormat &&
                             _ownLastPicture.width == picture.width && _ownLastPicture.height == picture.height;
    id<MTLTexture> before = otherStands ? _ownLastPicture : _ownPictureBefore;
    [table setTexture:before.gpuResourceID atIndex:1];
    [table setTexture:motion.gpuResourceID atIndex:2];
    [table setTexture:depth.gpuResourceID atIndex:3];
    [table setTexture:_ownDilatedMotion[turn].gpuResourceID atIndex:4];
    [table setTexture:_ownDilatedDistance[turn].gpuResourceID atIndex:5];
    [table setTexture:_ownDilatedDistance[turn ^ 1].gpuResourceID atIndex:6];
    [table setTexture:_ownDilatedMotion[turn ^ 1].gpuResourceID atIndex:9];
    [table setTexture:_ownMaskTexture.gpuResourceID atIndex:7];
    [table setTexture:_ownWeights.gpuResourceID atIndex:8];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) [table setTexture:_ownVectors[level].gpuResourceID atIndex:10 + level];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) [table setTexture:_ownColours[level].gpuResourceID atIndex:20 + level];
    [table setAddress:viewAddress atIndex:0];
    [table setAddress:_ownFieldBuffer.gpuAddress atIndex:1];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
        id<MTL4ArgumentTable> ofLevel = _ownTablesOfVectors[turn][level];
        if (level > 0) [ofLevel setTexture:_ownVectors[level - 1].gpuResourceID atIndex:0];
        [ofLevel setTexture:_ownVectors[level].gpuResourceID atIndex:1];
        [ofLevel setAddress:viewAddress atIndex:0];
        [ofLevel setAddress:_ownFieldBuffer.gpuAddress atIndex:1];
    }
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
        id<MTL4ArgumentTable> ofLevel = _ownTablesOfColours[turn][level];
        [ofLevel setTexture:(level > 0 ? _ownColours[level - 1] : _ownMade).gpuResourceID atIndex:0];
        [ofLevel setTexture:_ownColours[level].gpuResourceID atIndex:1];
        [ofLevel setTexture:_ownWeights.gpuResourceID atIndex:2];
    }
    bool shows = _ownHistory && (otherStands || _ownCopyStands) && !_view.historyIsDropped;
    // The flow's textures for this size of the picture; it is left out of a frame whose picture before it has no
    // luminance of.
    bool flowIsSized = _flowIsBuilt &&
                       seamsFlowSize(
                           &_flow, picture.width, picture.height,
                           ^id<MTLTexture>(MTLPixelFormat format, NSUInteger w, NSUInteger h) { return [self textureOf:format width:w height:h usage:written inPlaceOf:nil]; },
                           ^id<MTLBuffer>(NSUInteger length, bool shared) {
                               id<MTLBuffer> buffer = [self->_device newBufferWithLength:length options:shared ? MTLResourceStorageModeShared : MTLResourceStorageModePrivate];
                               seamsMemoryNote(SeamsMemoryFramesBetween, buffer, self->_device, buffer.allocatedSize);
                               if (buffer) [self->_queue makeResident:buffer];
                               return buffer;
                           },
                           ^(id<MTLAllocation> allocation) {
                               self->_flowHasTheLuminanceBefore = false;
                               [self->_queue giveBack:allocation];
                           });
    const bool flowIsOn = flowIsSized && shows && _flowHasTheLuminanceBefore;
    _ownFramesInARow = shows ? _ownFramesInARow + 1 : 0;
    view->flowIsOn = flowIsOn ? 1 + (uint32_t)_flow.first : 0;
    view->framesSinceReset = _ownFramesInARow;
    [table setAddress:(flowIsOn ? _flow.fieldBuffer : _ownFieldBuffer).gpuAddress atIndex:2];
    [self dumpSays:[NSString stringWithFormat:@"\"own_has_a_picture_before\": %d, \"own_made_a_frame\": %d", (int)_ownHistory, (int)shows]];
    id<MTL4ComputeCommandEncoder> kernels = seamsEncoderBehindAQueueBarrier(commandBuffer);
    // The dilated distance is made for every picture: the next frame needs this one's.
    if (shows) [kernels fillBuffer:_ownFieldBuffer range:NSMakeRange(0, _ownFieldBuffer.length) value:0];
    const bool fused = shows && twoFields && _ownFused;
    dispatchOver(kernels, fused ? _ownFused : _ownDilated, table, width, height);
    if (shows) {
        if (twoFields) {
            if (!fused) dispatchOver(kernels, _ownPrimaries, table, width, height);
            dispatchOver(kernels, _ownSecondaries, table, width, height);
        } else {
            dispatchOver(kernels, _ownField, table, width, height);
        }
        for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
            dispatchOver(kernels, level ? _ownNextVectors : _ownFirstVectors, _ownTablesOfVectors[turn][level], _ownVectors[level].width, _ownVectors[level].height);
        }
        dispatchOver(kernels, _ownMask, table, width, height);
    }
    // The luminance is made for every picture, as the dilated distance is.
    if (flowIsSized) seamsFlowEncodeLuma(&_flow, kernels, (int)turn, picture);
    if (flowIsOn) seamsFlowEncode(&_flow, kernels, (int)turn, viewAddress, picture, before);
    _flowHasTheLuminanceBefore = flowIsSized;
    if (shows && byKernels) {
        [table setTexture:_ownMade.gpuResourceID atIndex:30];
        dispatchOver(kernels, _ownQuads, table, _ownColours[0].width, _ownColours[0].height);
        for (int level = 1; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
            dispatchOver(kernels, _ownNextColours, _ownTablesOfColours[turn][level], _ownColours[level].width, _ownColours[level].height);
        }
        dispatchOver(kernels, _ownInpaintedByAKernel, table, picture.width, picture.height);
    }
    [kernels endEncoding];
    if (shows && !byKernels) {
        const MTLViewport viewport = {0, 0, (double)picture.width, (double)picture.height, 0, 1};
        MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
        pass.colorAttachments[0].texture = _ownMade;
        pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
        pass.colorAttachments[0].storeAction = MTLStoreActionStore;
        pass.colorAttachments[1].texture = _ownWeights;
        pass.colorAttachments[1].loadAction = MTLLoadActionDontCare;
        pass.colorAttachments[1].storeAction = MTLStoreActionStore;
        id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
        [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
        [encoder setRenderPipelineState:_ownPipeline];
        [encoder setViewport:viewport];
        [encoder setArgumentTable:table atStages:MTLRenderStageFragment];
        [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [encoder endEncoding];
        id<MTL4ComputeCommandEncoder> pyramid = seamsEncoderBehindAQueueBarrier(commandBuffer);
        for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
            dispatchOver(pyramid, level ? _ownNextColours : _ownFirstColours, _ownTablesOfColours[turn][level], _ownColours[level].width, _ownColours[level].height);
        }
        [pyramid endEncoding];
        MTL4RenderPassDescriptor *last = [MTL4RenderPassDescriptor new];
        last.colorAttachments[0].texture = _ownMade;
        last.colorAttachments[0].loadAction = MTLLoadActionLoad;
        last.colorAttachments[0].storeAction = MTLStoreActionStore;
        id<MTL4RenderCommandEncoder> inpainting = [commandBuffer renderCommandEncoderWithDescriptor:last];
        [inpainting barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
        [inpainting setRenderPipelineState:_ownInpainted];
        [inpainting setViewport:viewport];
        [inpainting setArgumentTable:table atStages:MTLRenderStageFragment];
        [inpainting drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [inpainting endEncoding];
    }
    if (shows) [self dumpTheMade:_ownMade in:commandBuffer];
    id<MTL4ComputeCommandEncoder> keeps = seamsEncoderBehindAQueueBarrier(commandBuffer);
    const bool copies = !otherPicture || _ownLastPicture == picture;
    if (copies) copyWhole(keeps, picture, _ownPictureBefore);
    _ownCopyStands = copies;
    _ownLastPicture = picture;
    [keeps endEncoding];
    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];
    _ownHistory = true;
    if (!shows) {
        counted(results, GRAPHICS_LAYER_BETWEEN_HISTORY_BEGUN);
        return nil;
    }
    counted(results, GRAPHICS_LAYER_BETWEEN_MADE);
    return _ownMade;
}

// The interpolator for `key`: the one kept, or a new one with a texture for its frames.
- (nullable id<MTL4FXFrameInterpolator>)interpolatorFor:(InterpolatorKey)key isNew:(bool *)isNew {
    *isNew = !_interpolator || memcmp(&_key, &key, sizeof key) != 0;
    if (!*isNew) return _interpolator;
    MTLFXFrameInterpolatorDescriptor *descriptor = [MTLFXFrameInterpolatorDescriptor new];
    descriptor.colorTextureFormat = key.pictureFormat;
    descriptor.outputTextureFormat = key.pictureFormat;
    descriptor.depthTextureFormat = key.depthFormat;
    descriptor.motionTextureFormat = key.motionFormat;
    descriptor.inputWidth = key.inputWidth;
    descriptor.inputHeight = key.inputHeight;
    descriptor.outputWidth = key.outputWidth;
    descriptor.outputHeight = key.outputHeight;
    descriptor.requiresPrevColorTexture = NO;
    _interpolatorBefore = _interpolator;
    _interpolator = [descriptor newFrameInterpolatorWithDevice:_device compiler:_compiler];
    _key = key;
    id<MTLTexture> madeBefore = _made;
    _made = nil;
    if (madeBefore && !_interpolator) [_queue giveBack:madeBefore];
    if (!_interpolator) return nil;
    _made = [self textureOf:key.pictureFormat
                      width:key.outputWidth
                     height:key.outputHeight
                      usage:MTLTextureUsageShaderRead | _interpolator.outputTextureUsage
                  inPlaceOf:madeBefore];
    return _interpolator;
}

// No frame between is made (F10's third way): the textures of our own interpolator go back, about 80 MiB at
// 2560 x 1440. Each is made again by its first use, and the tables are written from them in every frame, so the
// way back needs nothing. Given back through the queue: a list on its way to the GPU may still read them.
- (void)letGoOfOurOwnTextures {
    if (!_ownMade && !_ownDilatedMotion[0]) return;
    id<MTLTexture> __strong *single[] = {&_ownMade, &_ownPictureBefore, &_ownWeights, &_ownMaskTexture,     &_ownDilatedMotion[0],
                                         &_ownDilatedMotion[1], &_ownDilatedDistance[0], &_ownDilatedDistance[1]};
    for (size_t at = 0; at < sizeof single / sizeof *single; at++) {
        if (*single[at]) [_queue giveBack:*single[at]];
        *single[at] = nil;
    }
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
        if (_ownVectors[level]) [_queue giveBack:_ownVectors[level]];
        _ownVectors[level] = nil;
    }
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
        if (_ownColours[level]) [_queue giveBack:_ownColours[level]];
        _ownColours[level] = nil;
    }
    _ownLastPicture = nil;
    _ownCopyStands = false;
    _ownHistory = false;
}

- (nullable id<MTLTexture>)encodeTheFrameBefore:(id<MTLTexture>)picture
                                             in:(id<MTL4CommandBuffer>)commandBuffer
                                        results:(_Atomic(uint64_t) *)results {
    [self dumpWhatIsGiven:picture in:commandBuffer];
    // The layer's own in place of Metal's, where the environment asks for it; way 1 of a trial stays Metal's.
    static int ownIsAsked = -1;
    if (ownIsAsked < 0) {
        ownIsAsked = getenv("GRAPHICS_LAYER_OWN_FRAMES_BETWEEN") != NULL;
        fprintf(stderr, "layer: frames between are made by %s, said once\n", ownIsAsked ? "the layer's own interpolator" : "MetalFX");
    }
    [self dumpSays:[NSString stringWithFormat:@"\"interpolator\": \"%s\", \"way_of_the_trial\": %llu", ownIsAsked && seamsWayOfTheTrial != 1 ? "own" : "metal",
                                              (unsigned long long)seamsWayOfTheTrial]];
    // Way 2 (held by the host's F10): no frame between at all. What was kept is let go, so neither history joins on.
    if (seamsWayOfTheTrial == 2) {
        _somethingIsKept = false;
        _ownHistory = false;
        _aPictureWasLeftOut = true;
        [self letGoOfOurOwnTextures];
        counted(results, GRAPHICS_LAYER_BETWEEN_NOTHING_KEPT);
        return nil;
    }
    if (ownIsAsked && seamsWayOfTheTrial != 1) return [self encodeOurOwnBefore:picture in:commandBuffer results:results];
    _ownHistory = false;
    if (!_somethingIsKept) {
        _aPictureWasLeftOut = true;
        counted(results, GRAPHICS_LAYER_BETWEEN_NOTHING_KEPT);
        return nil;
    }
    _somethingIsKept = false;
    id<MTLTexture> depth = _keptDepth, motion = _keptMotion;
    InterpolatorKey key;
    memset(&key, 0, sizeof key);
    key.pictureFormat = picture.pixelFormat;
    key.depthFormat = depth.pixelFormat;
    key.motionFormat = motion.pixelFormat;
    key.inputWidth = depth.width;
    key.inputHeight = depth.height;
    key.outputWidth = picture.width;
    key.outputHeight = picture.height;
    bool theInterpolatorIsNew;
    // After a commit the GPU reported an error for, the interpolator's network is not run: it asserts there.
    id<MTL4FXFrameInterpolator> interpolator = _queue.firstError ? nil : [self interpolatorFor:key isNew:&theInterpolatorIsNew];
    if (!interpolator) {
        counted(results, GRAPHICS_LAYER_BETWEEN_NO_INTERPOLATOR);
        return nil;
    }
    if (theInterpolatorIsNew) counted(results, GRAPHICS_LAYER_BETWEEN_INTERPOLATORS_MADE);
    if (!_made) {
        counted(results, GRAPHICS_LAYER_BETWEEN_NO_TEXTURE);
        return nil;
    }
    if (!hasTheUsage(picture, interpolator.colorTextureUsage) || !hasTheUsage(depth, interpolator.depthTextureUsage) ||
        !hasTheUsage(motion, interpolator.motionTextureUsage)) {
        _aPictureWasLeftOut = true;
        counted(results, GRAPHICS_LAYER_BETWEEN_USAGE_OF_A_TEXTURE);
        return nil;
    }
    id<MTLTexture> made = _made;

    bool theHistoryBegins = theInterpolatorIsNew || _view.historyIsDropped || _aPictureWasLeftOut;
    _aPictureWasLeftOut = false;
    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];
    interpolator.colorTexture = picture;
    interpolator.depthTexture = depth;
    interpolator.motionTexture = motion;
    interpolator.outputTexture = made;
    interpolator.motionVectorScaleX = _view.motionScaleX;
    interpolator.motionVectorScaleY = _view.motionScaleY;
    // The picture is the finished one: nothing of the jitter it was drawn with is left in it.
    interpolator.jitterOffsetX = 0;
    interpolator.jitterOffsetY = 0;
    interpolator.deltaTime = _view.secondsSinceTheFrameBefore;
    interpolator.nearPlane = _view.nearPlane;
    interpolator.farPlane = _view.farPlane;
    interpolator.fieldOfView = _view.verticalAngle * (float)(180.0 / M_PI);
    interpolator.aspectRatio = (float)picture.width / (float)picture.height;
    interpolator.depthReversed = _view.depthIsReversed;
    interpolator.shouldResetHistory = theHistoryBegins;
    [interpolator encodeToCommandBuffer:commandBuffer];
    // The interpolator keeps what it is given until it is given something else.
    interpolator.colorTexture = nil;
    interpolator.depthTexture = nil;
    interpolator.motionTexture = nil;
    interpolator.outputTexture = nil;
    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];

    if (theHistoryBegins) {
        counted(results, GRAPHICS_LAYER_BETWEEN_HISTORY_BEGUN);
        return nil;
    }
    counted(results, GRAPHICS_LAYER_BETWEEN_MADE);
    return made;
}

@end

bool graphics_layer_metal4_keep_for_a_frame_between(SeamsFramesBetween *framesBetween, id<MTL4CommandBuffer> commandBuffer, id<MTLTexture> depth,
                                           id<MTLTexture> motion, const SeamsViewOfAFrame *view, _Atomic(uint64_t) *results) {
    return [framesBetween keepDepth:depth motion:motion view:view in:commandBuffer results:results];
}

id<MTLTexture> _Nullable graphics_layer_metal4_encode_the_frame_between(SeamsFramesBetween *framesBetween, id<MTL4CommandBuffer> commandBuffer,
                                                              id<MTLTexture> picture, _Atomic(uint64_t) *results) {
    return [framesBetween encodeTheFrameBefore:picture in:commandBuffer results:results];
}
