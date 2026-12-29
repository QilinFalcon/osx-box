// The textures a heap of views holds where the game names nothing a program could read:
// a texture of one texel of zeros for every shape and kind of numbers a program can declare.
// (The texture buffer over zeros of the layer's is a texture buffer as any, metal4_memory.h.)
// A program that makes a typed read through an entry whose texture id is 0 faults the GPU.
#pragma once
#import <Metal/Metal.h>

typedef enum SeamsHeapTextureStatus {
    SeamsHeapTextureMade = 0,
    SeamsHeapTextureRefusedByTheDevice = 1,
} SeamsHeapTextureStatus;

typedef enum SeamsHeapTextureShape {
    SeamsHeapTextureFlat = 0,
    SeamsHeapTextureFlatLayers = 1,
    SeamsHeapTextureFlatOfSamples = 2,
    SeamsHeapTextureFlatLayersOfSamples = 3,
    SeamsHeapTextureVolume = 4,
    SeamsHeapTextureCube = 5,
    SeamsHeapTextureCubeLayers = 6,
} SeamsHeapTextureShape;
enum { GRAPHICS_LAYER_HEAP_TEXTURE_SHAPE_COUNT = 7 };

typedef enum SeamsHeapTextureNumbers {
    SeamsHeapTextureFractions = 0,
    SeamsHeapTextureWholeWithoutSign = 1,
    SeamsHeapTextureWholeWithSign = 2,
} SeamsHeapTextureNumbers;
enum { GRAPHICS_LAYER_HEAP_TEXTURE_NUMBERS_COUNT = 3 };

// A texture of that shape with one texel of four zeros of that kind in every layer, read by
// programs. A shape of samples has two samples a texel and cannot be written by the CPU: its
// texels are whatever the device gives a new texture.
id<MTLTexture> _Nullable seamsMakeTextureOfNothing(id<MTLDevice> _Nonnull device, SeamsHeapTextureShape shape,
                                                    SeamsHeapTextureNumbers numbers, SeamsHeapTextureStatus *_Nonnull status);
