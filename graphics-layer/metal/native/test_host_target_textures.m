#import "test_host_target_textures.h"
#import "metal4_target_textures.h"
#import "test_host_state.h"

SeamsTestTargetTexture graphics_layer_test_host_make_target_texture(SeamsTestHost *host, const uint64_t *words) {
    @autoreleasepool {
        SeamsTargetTextureStatus status = SeamsTargetTextureRefusedByTheDevice;
        id<MTLTexture> texture = seamsMakeTargetTexture(seamsTestStateOf(host).device, words, &status);
        if (!texture) {
            return (SeamsTestTargetTexture){.status = status};
        }
        return (SeamsTestTargetTexture){
            .status = status,
            .pixelFormat = texture.pixelFormat,
            .textureType = texture.textureType,
            .width = texture.width,
            .height = texture.height,
            .depth = texture.depth,
            .layerCount = texture.arrayLength,
            .mipCount = texture.mipmapLevelCount,
            .sampleCount = texture.sampleCount,
            .usage = texture.usage,
            .storageMode = texture.storageMode,
            .allocatedByteCount = texture.allocatedSize,
        };
    }
}
