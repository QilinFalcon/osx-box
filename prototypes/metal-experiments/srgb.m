// Which views a texture WITHOUT the format-view flag allows, and whether one made still compresses. Runs nothing long.
#import <Metal/Metal.h>
int main() { @autoreleasepool { id<MTLDevice> d = MTLCreateSystemDefaultDevice();
  struct { const char *n; MTLPixelFormat a, b; } t[] = {{"RGBA8 seen as sRGB", 70, 71}, {"sRGB seen as RGBA8", 71, 70}, {"BGRA8 seen as sRGB", 80, 81}};
  for (int i = 0; i < 3; i++) { MTLTextureDescriptor *x = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:t[i].a width:256 height:256 mipmapped:NO]; x.storageMode = 2; x.usage = 1 | 4 | (i == 0 ? 2 : 0); id<MTLTexture> q = [d newTextureWithDescriptor:x]; id<MTLTexture> v = [q newTextureViewWithPixelFormat:t[i].b]; printf("%s: %s\n", t[i].n, v ? "made" : "refused"); }
  int fs[] = {10, 13, 20, 23, 25, 30, 53, 55, 65, 70, 71, 90, 92, 103, 105, 115, 125}; for (int i = 0; i < 17; i++) { unsigned long s[3]; for (int k = 0; k < 3; k++) { MTLTextureDescriptor *x = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:fs[i] width:2048 height:2048 mipmapped:NO]; x.storageMode = 2; x.usage = 1 | 4 | (k > 0 && fs[i] != 71 ? 2 : 0) | (k > 1 ? 16 : 0); s[k] = [d heapTextureSizeAndAlignWithDescriptor:x].size; } printf("format %d: extra bytes kept for compression: target %ld, +write %ld, +view %ld\n", fs[i], s[0] % 4194304, s[1] % 4194304, s[2] % 4194304); }
}}
