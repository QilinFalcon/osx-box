// A whole texture for colour targets, made from the description the layer hands over in
// words (`src/target_texture.rs`, `TargetTextureDescription::words`). Making a texture takes
// memory of the GPU and is no work of the GPU.
#pragma once
#import <Metal/Metal.h>

// The words of a description, in their order.
enum {
    GRAPHICS_LAYER_TARGET_TEXTURE_PIXEL_FORMAT = 0,
    GRAPHICS_LAYER_TARGET_TEXTURE_TYPE = 1,
    GRAPHICS_LAYER_TARGET_TEXTURE_WIDTH = 2,
    GRAPHICS_LAYER_TARGET_TEXTURE_HEIGHT = 3,
    GRAPHICS_LAYER_TARGET_TEXTURE_LAYER_COUNT = 4,
    GRAPHICS_LAYER_TARGET_TEXTURE_MIP_COUNT = 5,
    GRAPHICS_LAYER_TARGET_TEXTURE_USAGE = 6,
    GRAPHICS_LAYER_TARGET_TEXTURE_STORAGE_MODE = 7,
    GRAPHICS_LAYER_TARGET_TEXTURE_SAMPLE_COUNT = 8,
    GRAPHICS_LAYER_TARGET_TEXTURE_DEPTH = 9,
    // The buffer the texels lie in, in rows, or 0; the first byte and the bytes of a row.
    GRAPHICS_LAYER_TARGET_TEXTURE_BUFFER = 10,
    GRAPHICS_LAYER_TARGET_TEXTURE_FIRST_BYTE = 11,
    GRAPHICS_LAYER_TARGET_TEXTURE_ROW_BYTE_COUNT = 12,
    // A texture of the game's pool of targets, which takes turns with others: the pool counted from 1 (0 for
    // none), the first and the last stage of the frame it is used in. The last word is not used.
    GRAPHICS_LAYER_TARGET_TEXTURE_POOL = 13,
    GRAPHICS_LAYER_TARGET_TEXTURE_FIRST_STAGE = 14,
    GRAPHICS_LAYER_TARGET_TEXTURE_LAST_STAGE = 15,
    GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT = 17,
};

typedef enum SeamsTargetTextureStatus {
    SeamsTargetTextureMade = 0,
    // Neither a flat texture with one layer nor an array of flat ones nor a volume with one
    // layer; or a depth other than 1 of a texture that is no volume.
    SeamsTargetTextureOfATypeNotMade = 1,
    // No texel, or more mips than the extent has (of a volume, its depth counts).
    SeamsTargetTextureOfAnExtentNotMade = 2,
    // Not a render target, a usage this file does not know, or memory that is
    // neither the GPU's alone nor, of a texture in a buffer, the buffer's.
    SeamsTargetTextureOfAUsageOrStorageNotMade = 3,
    SeamsTargetTextureRefusedByTheDevice = 4,
    // Samples that are not 1, 2, 4 or 8 or that the device does not have; more than one with
    // several mips, written by programs or of a volume.
    SeamsTargetTextureOfSamplesNotMade = 6,
    // In rows of a buffer: not flat, of several mips or samples, past the end of the buffer, or
    // not where the device lets a row begin.
    SeamsTargetTextureOfRowsNotMade = 7,
} SeamsTargetTextureStatus;

// The texture of a description; of more than one sample a texel it is of Metal's
// type of samples for the flat type or the array the description names. Nothing is made of a
// description this file does not make whole; `status` says which part it was.
id<MTLTexture> seamsMakeTargetTexture(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT],
                                      SeamsTargetTextureStatus *status);
