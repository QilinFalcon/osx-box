// The test host making a texture of the layer's description and saying what Metal made.
#pragma once
#include "test_host.h"

// What Metal says of the texture made, read from the object; all zero but the status where
// none was made.
typedef struct SeamsTestTargetTexture {
    uint64_t status; // SeamsTargetTextureStatus
    uint64_t pixelFormat;
    uint64_t textureType;
    uint64_t width;
    uint64_t height;
    uint64_t depth;
    uint64_t layerCount;
    uint64_t mipCount;
    uint64_t sampleCount;
    uint64_t usage;
    uint64_t storageMode;
    uint64_t allocatedByteCount;
} SeamsTestTargetTexture;

// Makes the texture of `words` (GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT of them) on the host's
// device, reads it back and lets it go. No work of the GPU.
SeamsTestTargetTexture graphics_layer_test_host_make_target_texture(SeamsTestHost *host, const uint64_t *words);
