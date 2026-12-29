#import "metal4_target_textures.h"

// The usages a texture of the layer is made with: every other bit is refused.
static const MTLTextureUsage kUsagesMade =
    MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsageRenderTarget | MTLTextureUsagePixelFormatView |
    MTLTextureUsageShaderAtomic;
// A texture of the layer is one the GPU writes: by draws, by programs, or by both.
static const MTLTextureUsage kUsagesThatWrite = MTLTextureUsageRenderTarget | MTLTextureUsageShaderWrite;

static NSUInteger mipCountOfAnExtent(NSUInteger width, NSUInteger height, NSUInteger depth) {
    NSUInteger longest = MAX(MAX(width, height), depth), count = 1;
    while (longest > 1) {
        longest >>= 1;
        count += 1;
    }
    return count;
}

static BOOL rowsLieIn(id<MTLBuffer> buffer, MTLPixelFormat format, NSUInteger firstByte, NSUInteger rowByteCount, NSUInteger rowCount) {
    NSUInteger alignment = [buffer.device minimumLinearTextureAlignmentForPixelFormat:format];
    return rowByteCount != 0 && firstByte % alignment == 0 && rowByteCount % alignment == 0 && firstByte <= buffer.length &&
           rowCount <= (buffer.length - firstByte) / rowByteCount;
}

id<MTLTexture> seamsMakeTargetTexture(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT],
                                      SeamsTargetTextureStatus *status) {
    MTLTextureType type = (MTLTextureType)words[GRAPHICS_LAYER_TARGET_TEXTURE_TYPE];
    NSUInteger width = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_WIDTH], height = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_HEIGHT];
    NSUInteger layerCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_LAYER_COUNT];
    NSUInteger mipCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_MIP_COUNT];
    MTLTextureUsage usage = (MTLTextureUsage)words[GRAPHICS_LAYER_TARGET_TEXTURE_USAGE];
    BOOL isFlat = type == MTLTextureType2D && layerCount == 1;
    BOOL isAnArray = type == MTLTextureType2DArray && layerCount >= 1;
    BOOL isAVolume = type == MTLTextureType3D && layerCount == 1;
    NSUInteger depth = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_DEPTH];
    if ((!isFlat && !isAnArray && !isAVolume) || (!isAVolume && depth != 1)) {
        *status = SeamsTargetTextureOfATypeNotMade;
        return nil;
    }
    if (width == 0 || height == 0 || depth == 0 || mipCount == 0 || mipCount > mipCountOfAnExtent(width, height, depth)) {
        *status = SeamsTargetTextureOfAnExtentNotMade;
        return nil;
    }
    id<MTLBuffer> buffer = (__bridge id<MTLBuffer>)(void *)(uintptr_t)words[GRAPHICS_LAYER_TARGET_TEXTURE_BUFFER];
    if (!(usage & kUsagesThatWrite) || (usage & ~kUsagesMade) ||
        words[GRAPHICS_LAYER_TARGET_TEXTURE_STORAGE_MODE] != (buffer ? buffer.storageMode : MTLStorageModePrivate)) {
        *status = SeamsTargetTextureOfAUsageOrStorageNotMade;
        return nil;
    }
    NSUInteger sampleCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_SAMPLE_COUNT];
    BOOL isACount = sampleCount == 1 || sampleCount == 2 || sampleCount == 4 || sampleCount == 8;
    BOOL ofSamples = sampleCount > 1;
    if (!isACount || (ofSamples && (isAVolume || mipCount != 1 || (usage & (MTLTextureUsageShaderWrite | MTLTextureUsageShaderAtomic)) ||
                                    ![device supportsTextureSampleCount:sampleCount]))) {
        *status = SeamsTargetTextureOfSamplesNotMade;
        return nil;
    }
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor new];
    descriptor.textureType = !ofSamples ? type : isFlat ? MTLTextureType2DMultisample : MTLTextureType2DMultisampleArray;
    descriptor.pixelFormat = (MTLPixelFormat)words[GRAPHICS_LAYER_TARGET_TEXTURE_PIXEL_FORMAT];
    descriptor.width = width;
    descriptor.height = height;
    descriptor.depth = depth;
    descriptor.arrayLength = layerCount;
    descriptor.mipmapLevelCount = mipCount;
    descriptor.sampleCount = sampleCount;
    descriptor.usage = usage;
    descriptor.storageMode = buffer ? buffer.storageMode : MTLStorageModePrivate;
    // The order of the work on a texture is said by whoever records it (barriers of the
    // lists), as for every texture a Metal 4 list names; Metal is not asked to track it.
    descriptor.hazardTrackingMode = MTLHazardTrackingModeUntracked;
    if (buffer) {
        NSUInteger firstByte = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_FIRST_BYTE];
        NSUInteger rowByteCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_ROW_BYTE_COUNT];
        if (!isFlat || mipCount != 1 || ofSamples || !rowsLieIn(buffer, descriptor.pixelFormat, firstByte, rowByteCount, height)) {
            *status = SeamsTargetTextureOfRowsNotMade;
            return nil;
        }
        id<MTLTexture> inItsRows = [buffer newTextureWithDescriptor:descriptor offset:firstByte bytesPerRow:rowByteCount];
        *status = inItsRows ? SeamsTargetTextureMade : SeamsTargetTextureRefusedByTheDevice;
        return inItsRows;
    }
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    *status = texture ? SeamsTargetTextureMade : SeamsTargetTextureRefusedByTheDevice;
    return texture;
}
