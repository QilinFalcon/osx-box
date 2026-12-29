// A sampler made from the words of the layer's description of one
// (`SamplerDescription::words` of src/sampler.rs): every number is Metal's own.
#pragma once
#import <Metal/Metal.h>

enum { GRAPHICS_LAYER_SAMPLER_WORD_COUNT = 12 };

// The words, in their order.
enum {
    GRAPHICS_LAYER_SAMPLER_FILTER_WHEN_MINIFIED = 0,
    GRAPHICS_LAYER_SAMPLER_FILTER_WHEN_MAGNIFIED = 1,
    GRAPHICS_LAYER_SAMPLER_FILTER_BETWEEN_LEVELS = 2,
    GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_S = 3,
    GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_T = 4,
    GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_R = 5,
    GRAPHICS_LAYER_SAMPLER_COMPARE = 6,
    GRAPHICS_LAYER_SAMPLER_MOST_ANISOTROPY = 7,
    // The bits of three floats.
    GRAPHICS_LAYER_SAMPLER_FIRST_LEVEL = 8,
    GRAPHICS_LAYER_SAMPLER_LAST_LEVEL = 9,
    GRAPHICS_LAYER_SAMPLER_LEVEL_BIAS = 10,
    GRAPHICS_LAYER_SAMPLER_BORDER_COLOUR = 11,
};

typedef enum SeamsSamplerStatus {
    SeamsSamplerMade = 0,
    // The words have a bias and the GPU has no sampler bias.
    SeamsSamplerWithABiasTheGpuHasNot = 1,
    SeamsSamplerRefusedByTheDevice = 2,
} SeamsSamplerStatus;

// Whether the GPU adds a sampler's own bias (`MTLSamplerDescriptor.lodBias`). The device has
// no query of its own for it; the feature tables give it from Apple10.
bool graphics_layer_metal4_gpu_has_a_sampler_bias(id<MTLDevice> _Nonnull device);

// A sampler that a program reaches through an argument buffer, with normalized coordinates.
id<MTLSamplerState> _Nullable seamsMakeSampler(id<MTLDevice> _Nonnull device,
                                                const uint64_t words[_Nonnull GRAPHICS_LAYER_SAMPLER_WORD_COUNT],
                                                SeamsSamplerStatus *_Nonnull status);
