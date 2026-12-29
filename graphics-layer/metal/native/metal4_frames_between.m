#import "metal4_frames_between.h"
#import "metal4_queue_barrier.h"
#import "metal4_upscale.h"
#import "metal4_pass_steps.h"
#import <MetalFX/MetalFX.h>
#include <string.h>

// The layer's own frame between (a trial, `GRAPHICS_LAYER_OWN_FRAMES_BETWEEN`): one pass over the picture in place of
// Metal's interpolator, which took 3.8 ms of the GPU a frame. A texel of the made frame takes the motion of the
// nearest surface about it, goes half of it back into the picture and half of it on into the picture before, and
// shows both alike; where the two are not one surface (another depth, another motion, or beyond the edge) it
// shows the one that is.
static NSString *const ownSource =
    @"#include <metal_stdlib>\n"
     "using namespace metal;\n"
     "struct Corner { float4 position [[position]]; float2 inThePicture; };\n"
     "vertex Corner cornerOfTheFrame(uint corner [[vertex_id]]) {\n"
     "    float2 at = float2((corner << 1) & 2, corner & 2);\n"
     "    return Corner{float4(at * float2(2, -2) + float2(-1, 1), 0, 1), at};\n"
     "}\n"
     "struct View { float2 motionToPicture; float2 texelOfDepth; float2 sizeOfThePicture; float near, far; uint depthIsReversed; };\n"
     "constexpr sampler atTexels(filter::nearest, address::clamp_to_edge);\n"
     "constexpr sampler betweenTexels(filter::linear, address::clamp_to_edge);\n"
     "static float distanceOf(float depth, View view) {\n"
     "    float far = min(view.far, 1e7f);\n"
     "    return view.depthIsReversed ? view.near * far / max(view.near + depth * (far - view.near), 1e-12f)\n"
     "                                : view.near * far / max(far - depth * (far - view.near), 1e-12f);\n"
     "}\n"
     "static float depthAt(DEPTH_TEXTURE depth, float2 at) { return DEPTH_READ(depth.sample(atTexels, at)); }\n"
     "// Where every texel of the picture stands half its motion on: the nearest that comes to a place of the made frame\n"
     "// leaves there how near it is and where it came from. Nothing comes to a place that the picture hides.\n"
     "kernel void placesOfTheFrame(uint2 from [[thread_position_in_grid]], texture2d<float> motion [[texture(2)]], DEPTH_TEXTURE depth [[texture(3)]],\n"
     "                             const device View &theView [[buffer(0)]], device atomic_uint *places [[buffer(1)]]) {\n"
     "    View view = theView;\n"
     "    uint2 size = uint2(depth.get_width(), depth.get_height());\n"
     "    if (any(from >= size)) return;\n"
     "    float2 moved = motion.read(from).xy * view.motionToPicture;\n"
     "    float distance = distanceOf(DEPTH_READ(depth.read(from)), view);\n"
     "    uint nearness = uint(clamp(511.0f - log2(max(distance / view.near, 1.0f)) * (511.0f / 24.0f), 1.0f, 511.0f));\n"
     "    uint word = nearness << 23 | (from.y & 2047) << 12 | (from.x & 4095);\n"
     "    float2 middle = ((float2(from) + 0.5f) / float2(size) + 0.5f * moved) * float2(size) - 0.5f;\n"
     "    int2 first = int2(floor(middle));\n"
     "    for (int corner = 0; corner < 4; corner++) {\n"
     "        int2 to = first + int2(corner & 1, corner >> 1);\n"
     "        if (all(to >= 0) && all(to < int2(size))) atomic_fetch_max_explicit(&places[to.y * int(size.x) + to.x], word, memory_order_relaxed);\n"
     "    }\n"
     "}\n"
     "static bool isInside(float2 at) { return all(at >= 0) && all(at <= 1); }\n"
     "static float2 motionOf(uint word, texture2d<float> motion, View view) {\n"
     "    return motion.read(uint2(word & 4095, (word >> 12) & 2047)).xy * view.motionToPicture;\n"
     "}\n"
     "fragment float4 texelOfTheFrame(Corner corner [[stage_in]], texture2d<float> picture [[texture(0)]], texture2d<float> before [[texture(1)]],\n"
     "                                texture2d<float> motion [[texture(2)]], DEPTH_TEXTURE depth [[texture(3)]],\n"
     "                                DEPTH_TEXTURE depthBefore [[texture(4)]], const device View &theView [[buffer(0)]],\n"
     "                                const device uint *places [[buffer(1)]]) {\n"
     "    View view = theView;\n"
     "    float2 at = corner.inThePicture;\n"
     "    int2 size = int2(depth.get_width(), depth.get_height());\n"
     "    int2 cell = min(int2(at * float2(size)), size - 1);\n"
     "    uint word = places[cell.y * size.x + cell.x];\n"
     "    if (word == 0) {\n"
     "        // Hidden in the picture, so seen in the one before: with the motion of the farthest thing about it.\n"
     "        // Gone over the edge of the picture since the one before: by the motion the picture has nearest to where it went.\n"
     "        float2 here = motion.sample(atTexels, at).xy * view.motionToPicture;\n"
     "        if (!isInside(at - 0.5 * here)) {\n"
     "            float2 gone = motion.sample(atTexels, saturate(at - 0.5 * here)).xy * view.motionToPicture;\n"
     "            float2 then = at + 0.5 * gone;\n"
     "            return isInside(then) ? before.sample(betweenTexels, then) : picture.sample(betweenTexels, at);\n"
     "        }\n"
     "        const int2 ways[4] = {int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1)};\n"
     "        const int steps[4] = {4, 12, 28, 60};\n"
     "        uint farthest = 0xffffffffu;\n"
     "        for (int step = 0; step < 16; step++) {\n"
     "            int2 other = clamp(cell + ways[step & 3] * steps[step >> 2], int2(0), size - 1);\n"
     "            uint there = places[other.y * size.x + other.x];\n"
     "            if (there != 0 && there < farthest) farthest = there;\n"
     "        }\n"
     "        float2 moved = farthest != 0xffffffffu ? motionOf(farthest, motion, view) : motion.sample(atTexels, at).xy * view.motionToPicture;\n"
     "        float2 then = at + 0.5 * moved;\n"
     "        if (isInside(then)) {\n"
     "            // A nearer thing stood there in the picture before: the far one is taken from the picture, if it shows there.\n"
     "            float2 now = at - 0.5 * moved;\n"
     "            float distanceThen = distanceOf(depthAt(depthBefore, then), view), distanceNow = distanceOf(depthAt(depth, now), view);\n"
     "            if (distanceThen < 0.9 * distanceNow && isInside(now)) return picture.sample(betweenTexels, now);\n"
     "            return before.sample(betweenTexels, then);\n"
     "        }\n"
     "        // Come in over the edge since the picture before: from the picture, by the motion it has at this place.\n"
     "        return picture.sample(betweenTexels, at - 0.5 * motion.sample(atTexels, at).xy * view.motionToPicture);\n"
     "    }\n"
     "    float2 moved = motionOf(word, motion, view);\n"
     "    float2 now = at - 0.5 * moved, then = at + 0.5 * moved;\n"
     "    float4 ofNow = picture.sample(betweenTexels, now);\n"
     "    if (!isInside(then)) return ofNow;\n"
     "    float distanceNow = distanceOf(depthAt(depth, now), view), distanceThen = distanceOf(depthAt(depthBefore, then), view);\n"
     "    // Another surface stood there in the picture before: this one was hidden then, or was not there.\n"
     "    if (abs(distanceNow - distanceThen) > 0.1 * min(distanceNow, distanceThen)) return ofNow;\n"
     "    return 0.5 * (ofNow + before.sample(betweenTexels, then));\n"
     "}\n";

typedef struct OwnView {
    float motionToPicture[2], texelOfDepth[2], sizeOfThePicture[2], nearPlane, farPlane;
    uint32_t depthIsReversed, unused[7];
} OwnView;
enum { OWN_VIEW_COUNT = 16 };

static bool isADepthFormat(MTLPixelFormat format) {
    return format == MTLPixelFormatDepth32Float || format == MTLPixelFormatDepth16Unorm || format == MTLPixelFormatDepth32Float_Stencil8;
}

static id<MTLRenderPipelineState> _Nullable ownPipeline(id<MTLDevice> device, MTLPixelFormat pictureFormat, bool depthIsADepth,
                                                        id<MTLComputePipelineState> _Nullable __strong *_Nonnull kernel) {
    MTLCompileOptions *options = [MTLCompileOptions new];
    options.preprocessorMacros = depthIsADepth ? @{@"DEPTH_TEXTURE" : @"depth2d<float>", @"DEPTH_READ(read)" : @"(read)"}
                                               : @{@"DEPTH_TEXTURE" : @"texture2d<float>", @"DEPTH_READ(read)" : @"(read).r"};
    NSError *reason = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:ownSource options:options error:&reason];
    if (!library) fprintf(stderr, "graphics layer: the layer's own frame between is not built: %s\n", reason.localizedDescription.UTF8String);
    MTLRenderPipelineDescriptor *descriptor = [MTLRenderPipelineDescriptor new];
    descriptor.vertexFunction = [library newFunctionWithName:@"cornerOfTheFrame"];
    descriptor.fragmentFunction = [library newFunctionWithName:@"texelOfTheFrame"];
    descriptor.colorAttachments[0].pixelFormat = pictureFormat;
    if (!descriptor.vertexFunction || !descriptor.fragmentFunction) return nil;
    id<MTLFunction> places = [library newFunctionWithName:@"placesOfTheFrame"];
    *kernel = places ? [device newComputePipelineStateWithFunction:places error:nil] : nil;
    return *kernel ? [device newRenderPipelineStateWithDescriptor:descriptor error:nil] : nil;
}

// What an interpolator is made for. Another one means another interpolator, without history.
typedef struct InterpolatorKey {
    MTLPixelFormat pictureFormat, depthFormat, motionFormat;
    NSUInteger inputWidth, inputHeight, outputWidth, outputHeight;
} InterpolatorKey;

@implementation SeamsFramesBetween {
    id<MTLDevice> _device;
    SeamsQueue *_queue;
    id<MTL4Compiler> _compiler;
    // Depth and motion as the last upscale had them, and whether a present has used them.
    id<MTLTexture> _keptDepth, _keptMotion;
    SeamsViewOfAFrame _view;
    bool _somethingIsKept;
    // The interpolator, and the one before it: a command buffer not yet run may hold its work.
    id<MTL4FXFrameInterpolator> _interpolator, _interpolatorBefore;
    InterpolatorKey _key;
    id<MTLTexture> _made;
    // A picture went by without being given to the interpolator: what it keeps of the
    // picture before is older than the frame before.
    bool _aPictureWasLeftOut;
    // The layer's own frame between: the picture and the depth of the frame before, and whether they are that.
    id<MTLTexture> _ownMade, _pictureBefore, _depthBefore;
    bool _ownHistory;
    id<MTLRenderPipelineState> _ownPipeline;
    id<MTLComputePipelineState> _ownKernel;
    // A word for every texel of the depth: what `placesOfTheFrame` leaves.
    id<MTLBuffer> _ownPlaces;
    MTLPixelFormat _ownPictureFormat, _ownDepthFormat;
    id<MTL4ArgumentTable> _ownTable;
    id<MTLBuffer> _ownViews;
    NSUInteger _ownViewNumber;
}

static bool isOf(id<MTLTexture> _Nullable texture, MTLPixelFormat format, NSUInteger width, NSUInteger height) {
    return texture && texture.pixelFormat == format && texture.width == width && texture.height == height;
}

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
    // Asked once for each pair of formats, built or not.
    if (_ownPictureFormat != picture.pixelFormat || _ownDepthFormat != depth.pixelFormat) {
        _ownPipeline = ownPipeline(_device, picture.pixelFormat, isADepthFormat(depth.pixelFormat), &_ownKernel);
        _ownPictureFormat = picture.pixelFormat;
        _ownDepthFormat = depth.pixelFormat;
    }
    if (!_ownTable) {
        MTL4ArgumentTableDescriptor *table = [MTL4ArgumentTableDescriptor new];
        table.maxBufferBindCount = 2;
        table.maxTextureBindCount = 5;
        _ownTable = [_device newArgumentTableWithDescriptor:table error:nil];
        _ownViews = [_device newBufferWithLength:OWN_VIEW_COUNT * sizeof(OwnView) options:MTLResourceStorageModeShared];
        if (_ownViews) [_queue makeResident:_ownViews];
    }
    if (!_ownPipeline || !_ownTable || !_ownViews) {
        counted(results, GRAPHICS_LAYER_BETWEEN_NO_INTERPOLATOR);
        return nil;
    }
    if (!isOf(_ownMade, picture.pixelFormat, picture.width, picture.height)) {
        _ownMade = [self textureOf:picture.pixelFormat width:picture.width height:picture.height usage:MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget inPlaceOf:_ownMade];
        _pictureBefore = [self textureOf:picture.pixelFormat width:picture.width height:picture.height usage:MTLTextureUsageShaderRead inPlaceOf:_pictureBefore];
        _ownHistory = false;
    }
    if (!isOf(_depthBefore, depth.pixelFormat, depth.width, depth.height)) {
        _depthBefore = [self textureOf:depth.pixelFormat width:depth.width height:depth.height usage:MTLTextureUsageShaderRead inPlaceOf:_depthBefore];
        _ownHistory = false;
    }
    const NSUInteger placesByteCount = depth.width * depth.height * sizeof(uint32_t);
    if (_ownPlaces.length != placesByteCount) {
        if (_ownPlaces) [_queue giveBack:_ownPlaces];
        _ownPlaces = [_device newBufferWithLength:placesByteCount options:MTLResourceStorageModePrivate];
        if (_ownPlaces) [_queue makeResident:_ownPlaces];
    }
    // A word holds a place of 4096 by 2048 texels at most.
    if (depth.width > 4096 || depth.height > 2048) _ownPlaces = nil;
    if (!_ownMade || !_pictureBefore || !_depthBefore || !_ownPlaces) {
        counted(results, GRAPHICS_LAYER_BETWEEN_NO_TEXTURE);
        return nil;
    }
    bool shows = _ownHistory && !_view.historyIsDropped;
    if (shows) {
        static float sign = 0;
        if (sign == 0) sign = getenv("GRAPHICS_LAYER_OWN_BETWEEN_THE_OTHER_WAY") ? -1 : 1;
        _ownViewNumber = (_ownViewNumber + 1) % OWN_VIEW_COUNT;
        OwnView *view = (OwnView *)_ownViews.contents + _ownViewNumber;
        *view = (OwnView){
            .motionToPicture = {sign * _view.motionScaleX / (float)depth.width, sign * _view.motionScaleY / (float)depth.height},
            .texelOfDepth = {1 / (float)depth.width, 1 / (float)depth.height},
            .sizeOfThePicture = {(float)picture.width, (float)picture.height},
            .nearPlane = _view.nearPlane,
            .farPlane = _view.farPlane,
            .depthIsReversed = _view.depthIsReversed,
        };
        [_ownTable setTexture:picture.gpuResourceID atIndex:0];
        [_ownTable setTexture:_pictureBefore.gpuResourceID atIndex:1];
        [_ownTable setTexture:motion.gpuResourceID atIndex:2];
        [_ownTable setTexture:depth.gpuResourceID atIndex:3];
        [_ownTable setTexture:_depthBefore.gpuResourceID atIndex:4];
        [_ownTable setAddress:_ownViews.gpuAddress + _ownViewNumber * sizeof(OwnView) atIndex:0];
        [_ownTable setAddress:_ownPlaces.gpuAddress atIndex:1];
        id<MTL4ComputeCommandEncoder> places = seamsEncoderBehindAQueueBarrier(commandBuffer);
        [places fillBuffer:_ownPlaces range:NSMakeRange(0, placesByteCount) value:0];
        [places barrierAfterEncoderStages:MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
        [places setComputePipelineState:_ownKernel];
        [places setArgumentTable:_ownTable];
        [places dispatchThreads:MTLSizeMake(depth.width, depth.height, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
        [places endEncoding];
        MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
        pass.colorAttachments[0].texture = _ownMade;
        pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
        pass.colorAttachments[0].storeAction = MTLStoreActionStore;
        id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
        [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
        [encoder setRenderPipelineState:_ownPipeline];
        [encoder setViewport:(MTLViewport){0, 0, (double)picture.width, (double)picture.height, 0, 1}];
        [encoder setArgumentTable:_ownTable atStages:MTLRenderStageFragment];
        [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [encoder endEncoding];
    }
    id<MTL4ComputeCommandEncoder> keeps = seamsEncoderBehindAQueueBarrier(commandBuffer);
    copyWhole(keeps, picture, _pictureBefore);
    [keeps endEncoding];
    // The next upscale copies its depth over the one of the frame before this.
    _keptDepth = _depthBefore;
    _depthBefore = depth;
    _ownHistory = true;
    [seamsEncoderBehindAQueueBarrier(commandBuffer) endEncoding];
    if (!shows) {
        counted(results, GRAPHICS_LAYER_BETWEEN_HISTORY_BEGUN);
        return nil;
    }
    counted(results, GRAPHICS_LAYER_BETWEEN_MADE);
    return _ownMade;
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
    _somethingIsKept = true;
    return true;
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

- (nullable id<MTLTexture>)encodeTheFrameBefore:(id<MTLTexture>)picture
                                             in:(id<MTL4CommandBuffer>)commandBuffer
                                        results:(_Atomic(uint64_t) *)results {
    static int ownIsAsked = -1;
    if (ownIsAsked < 0) ownIsAsked = getenv("GRAPHICS_LAYER_OWN_FRAMES_BETWEEN") != NULL;
    // Way 1 of a trial: Metal's interpolator.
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
    id<MTL4FXFrameInterpolator> interpolator = [self interpolatorFor:key isNew:&theInterpolatorIsNew];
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
