#import "library_target_textures.h"
#import "library_objects.h"
#import "metal4_target_textures.h"

_Static_assert(GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE_WORD_COUNT == GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT, "the words of the entry are the description's");

// The handle of an object, which holds it once for whoever asked. 0 for nothing.
static uint64_t handed(id object) { return (uint64_t)(uintptr_t)CFBridgingRetain(object); }

static void targetTexture(SeamsLibraryTargetTexture *asked) {
    SeamsTargetTextureStatus status = SeamsTargetTextureRefusedByTheDevice;
    id<MTLTexture> texture = seamsMakeTargetTexture(graphics_layer_library_device(), asked->words, &status);
    // One in rows of a buffer has no memory but the buffer's, which its owner makes resident.
    if (texture && !texture.buffer) [graphics_layer_library_queue() makeResident:texture];
    asked->status = status;
    asked->texture = handed(texture);
    asked->resourceId = texture.gpuResourceID._impl;
}

// The format whose bytes an sRGB form has: Metal makes a view in the one of a texture of the
// other without the texture being told.
static MTLPixelFormat asStored(MTLPixelFormat format) {
    switch (format) {
        case MTLPixelFormatRGBA8Unorm_sRGB: return MTLPixelFormatRGBA8Unorm;
        case MTLPixelFormatBGRA8Unorm_sRGB: return MTLPixelFormatBGRA8Unorm;
        default: return format;
    }
}

static SeamsLibraryTargetViewStatus viewOf(id<MTLTexture> texture, const SeamsLibraryViewOfATargetTexture *asked,
                                           id<MTLTexture> __strong *view) {
    uint64_t levelsEnd = asked->firstLevel + asked->levelCount, slicesEnd = asked->firstSlice + asked->sliceCount;
    BOOL levelsInside = asked->levelCount != 0 && levelsEnd >= asked->firstLevel && levelsEnd <= texture.mipmapLevelCount;
    BOOL slicesInside = asked->sliceCount != 0 && slicesEnd >= asked->firstSlice && slicesEnd <= texture.arrayLength;
    if (!texture || !levelsInside || !slicesInside) return SeamsLibraryTargetViewOutsideItsTexture;
    BOOL isFlat = asked->textureType == MTLTextureType2D && asked->sliceCount == 1;
    BOOL isACube = asked->textureType == MTLTextureTypeCube && asked->sliceCount == 6;
    BOOL isCubes = asked->textureType == MTLTextureTypeCubeArray && asked->sliceCount % 6 == 0;
    BOOL isAnArray = asked->textureType == MTLTextureType2DArray;
    BOOL ofSamples = texture.sampleCount > 1;
    // A volume is seen as a volume and nothing else is; its depth is no slices.
    BOOL ofAVolume = texture.textureType == MTLTextureType3D;
    BOOL isAVolume = asked->textureType == MTLTextureType3D && asked->sliceCount == 1;
    BOOL isOfItsTexture = ofAVolume ? isAVolume : ofSamples ? isFlat || isAnArray : isFlat || isACube || isCubes || isAnArray;
    if (!isOfItsTexture) return SeamsLibraryTargetViewOfATypeNotMade;
    MTLTextureType type = !ofSamples ? (MTLTextureType)asked->textureType
                                     : isFlat ? MTLTextureType2DMultisample : MTLTextureType2DMultisampleArray;
    if (asked->pixelFormat == MTLPixelFormatInvalid) return SeamsLibraryTargetViewRefusedByTheDevice;
    if (asStored((MTLPixelFormat)asked->pixelFormat) != asStored(texture.pixelFormat) && !(texture.usage & MTLTextureUsagePixelFormatView)) {
        return SeamsLibraryTargetViewOfATextureSeenInItsFormatOnly;
    }
    MTLTextureSwizzleChannels components =
        asked->firstComponentAsTheSecond
            ? MTLTextureSwizzleChannelsMake(MTLTextureSwizzleZero, MTLTextureSwizzleRed, MTLTextureSwizzleZero, MTLTextureSwizzleOne)
            : MTLTextureSwizzleChannelsDefault;
    *view = [texture newTextureViewWithPixelFormat:(MTLPixelFormat)asked->pixelFormat
                                       textureType:type
                                            levels:NSMakeRange(asked->firstLevel, asked->levelCount)
                                            slices:NSMakeRange(asked->firstSlice, asked->sliceCount)
                                           swizzle:components];
    return *view ? SeamsLibraryTargetViewMade : SeamsLibraryTargetViewRefusedByTheDevice;
}

static void viewOfATargetTexture(SeamsLibraryViewOfATargetTexture *asked) {
    id<MTLTexture> view = nil;
    asked->status = viewOf((__bridge id<MTLTexture>)(void *)(uintptr_t)asked->texture, asked, &view);
    asked->view = handed(view);
    asked->resourceId = view.gpuResourceID._impl;
}

#define ENTRY(name, function, words) \
    int32_t name(void *arguments) { \
        @autoreleasepool { function((words *)arguments); } \
        return 0; \
    }
ENTRY(graphics_layer_library_target_texture, targetTexture, SeamsLibraryTargetTexture)
ENTRY(graphics_layer_library_view_of_a_target_texture, viewOfATargetTexture, SeamsLibraryViewOfATargetTexture)
