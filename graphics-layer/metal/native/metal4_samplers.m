#import "metal4_samplers.h"

bool graphics_layer_metal4_gpu_has_a_sampler_bias(id<MTLDevice> device) { return [device supportsFamily:MTLGPUFamilyApple10]; }

static float floatOfBits(uint64_t word) {
    const uint32_t bits = (uint32_t)word;
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

id<MTLSamplerState> seamsMakeSampler(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_SAMPLER_WORD_COUNT], SeamsSamplerStatus *status) {
    const float levelBias = floatOfBits(words[GRAPHICS_LAYER_SAMPLER_LEVEL_BIAS]);
    if (levelBias != 0 && !graphics_layer_metal4_gpu_has_a_sampler_bias(device)) {
        *status = SeamsSamplerWithABiasTheGpuHasNot;
        return nil;
    }
    MTLSamplerDescriptor *descriptor = [MTLSamplerDescriptor new];
    descriptor.minFilter = (MTLSamplerMinMagFilter)words[GRAPHICS_LAYER_SAMPLER_FILTER_WHEN_MINIFIED];
    descriptor.magFilter = (MTLSamplerMinMagFilter)words[GRAPHICS_LAYER_SAMPLER_FILTER_WHEN_MAGNIFIED];
    descriptor.mipFilter = (MTLSamplerMipFilter)words[GRAPHICS_LAYER_SAMPLER_FILTER_BETWEEN_LEVELS];
    descriptor.sAddressMode = (MTLSamplerAddressMode)words[GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_S];
    descriptor.tAddressMode = (MTLSamplerAddressMode)words[GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_T];
    descriptor.rAddressMode = (MTLSamplerAddressMode)words[GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_R];
    descriptor.compareFunction = (MTLCompareFunction)words[GRAPHICS_LAYER_SAMPLER_COMPARE];
    descriptor.maxAnisotropy = (NSUInteger)words[GRAPHICS_LAYER_SAMPLER_MOST_ANISOTROPY];
    descriptor.lodMinClamp = floatOfBits(words[GRAPHICS_LAYER_SAMPLER_FIRST_LEVEL]);
    descriptor.lodMaxClamp = floatOfBits(words[GRAPHICS_LAYER_SAMPLER_LAST_LEVEL]);
    if (levelBias != 0) descriptor.lodBias = levelBias;
    descriptor.borderColor = (MTLSamplerBorderColor)words[GRAPHICS_LAYER_SAMPLER_BORDER_COLOUR];
    descriptor.normalizedCoordinates = YES;
    descriptor.supportArgumentBuffers = YES;
    id<MTLSamplerState> sampler = [device newSamplerStateWithDescriptor:descriptor];
    *status = sampler ? SeamsSamplerMade : SeamsSamplerRefusedByTheDevice;
    return sampler;
}
