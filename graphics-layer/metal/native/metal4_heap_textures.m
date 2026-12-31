#import "metal4_memory_tally.h"
#import "metal4_heap_textures.h"

// Four numbers of 32 bits a texel, in each kind.
static const MTLPixelFormat seamsHeapTextureFormats[GRAPHICS_LAYER_HEAP_TEXTURE_NUMBERS_COUNT] = {
    [SeamsHeapTextureFractions] = MTLPixelFormatRGBA32Float,
    [SeamsHeapTextureWholeWithoutSign] = MTLPixelFormatRGBA32Uint,
    [SeamsHeapTextureWholeWithSign] = MTLPixelFormatRGBA32Sint,
};

id<MTLTexture> seamsMakeTextureOfNothing(id<MTLDevice> device, SeamsHeapTextureShape shape, SeamsHeapTextureNumbers numbers,
                                         SeamsHeapTextureStatus *status) {
    static const MTLTextureType types[GRAPHICS_LAYER_HEAP_TEXTURE_SHAPE_COUNT] = {
        [SeamsHeapTextureFlat] = MTLTextureType2D,
        [SeamsHeapTextureFlatLayers] = MTLTextureType2DArray,
        [SeamsHeapTextureFlatOfSamples] = MTLTextureType2DMultisample,
        [SeamsHeapTextureFlatLayersOfSamples] = MTLTextureType2DMultisampleArray,
        [SeamsHeapTextureVolume] = MTLTextureType3D,
        [SeamsHeapTextureCube] = MTLTextureTypeCube,
        [SeamsHeapTextureCubeLayers] = MTLTextureTypeCubeArray,
    };
    if ((unsigned)shape >= GRAPHICS_LAYER_HEAP_TEXTURE_SHAPE_COUNT || (unsigned)numbers >= GRAPHICS_LAYER_HEAP_TEXTURE_NUMBERS_COUNT) {
        *status = SeamsHeapTextureRefusedByTheDevice;
        return nil;
    }
    const BOOL ofSamples = shape == SeamsHeapTextureFlatOfSamples || shape == SeamsHeapTextureFlatLayersOfSamples;
    const BOOL ofACube = shape == SeamsHeapTextureCube || shape == SeamsHeapTextureCubeLayers;
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor new];
    descriptor.textureType = types[shape];
    descriptor.pixelFormat = seamsHeapTextureFormats[numbers];
    descriptor.width = 1;
    descriptor.height = 1;
    descriptor.depth = 1;
    descriptor.mipmapLevelCount = 1;
    descriptor.arrayLength = 1;
    descriptor.sampleCount = ofSamples ? 2 : 1;
    descriptor.usage = MTLTextureUsageShaderRead;
    // The CPU cannot write a texture of samples, and such a one cannot be shared.
    descriptor.storageMode = ofSamples ? MTLStorageModePrivate : MTLStorageModeShared;
    descriptor.hazardTrackingMode = MTLHazardTrackingModeUntracked;
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    seamsMemoryNote(SeamsMemoryHeapTextures, texture, device, texture.allocatedSize);
    if (!texture) {
        *status = SeamsHeapTextureRefusedByTheDevice;
        return nil;
    }
    if (!ofSamples) {
        // Sixteen bytes of zeros are four zeros of each of the three kinds.
        const uint32_t zeros[4] = {0, 0, 0, 0};
        const NSUInteger faces = ofACube ? 6 : 1;
        for (NSUInteger face = 0; face < faces; face++) {
            [texture replaceRegion:MTLRegionMake3D(0, 0, 0, 1, 1, 1)
                       mipmapLevel:0
                             slice:face
                         withBytes:zeros
                       bytesPerRow:sizeof zeros
                     bytesPerImage:sizeof zeros];
        }
    }
    *status = SeamsHeapTextureMade;
    return texture;
}
