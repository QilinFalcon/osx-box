// Every selector of the graphics classes in use here, one a line: class, selector, types.
#import <Metal/Metal.h>
#import <MetalFX/MetalFX.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
static NSMutableSet *said;
static void of(Class c) { for (; c && c != NSObject.class; c = class_getSuperclass(c)) { NSString *name = @(class_getName(c)); if ([said containsObject:name]) return; [said addObject:name];
    unsigned n; for (int meta = 0; meta < 2; meta++) { Method *m = class_copyMethodList(meta ? object_getClass(c) : c, &n); for (unsigned i = 0; i < n; i++) printf("%s\t%s%s\t%s\n", class_getName(c), meta ? "+" : "", sel_getName(method_getName(m[i])), method_getTypeEncoding(m[i]) ?: ""); free(m); } } }
static void with(id o) { if (o) of(object_getClass(o)); }
int main(void) { @autoreleasepool { said = [NSMutableSet new]; id<MTLDevice> d = MTLCreateSystemDefaultDevice(); with(d);
    id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; with(q); with([d newCommandQueue]); with([d newCommandBuffer]); with([d newCommandAllocator]); with([d newSharedEvent]); with([d newBufferWithLength:16384 options:0]);
    MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:64 height:64 mipmapped:NO]; with([d newTextureWithDescriptor:t]);
    with([d newSamplerStateWithDescriptor:[MTLSamplerDescriptor new]]); with([d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]); with([CAMetalLayer layer]);
    int n = objc_getClassList(NULL, 0); Class *all = (Class *)malloc(sizeof(Class) * n); n = objc_getClassList(all, n);
    for (int i = 0; i < n; i++) { const char *s = class_getName(all[i]); if (!strncmp(s, "MTL", 3) || !strncmp(s, "_MTL", 4) || !strncmp(s, "MTLFX", 5) || !strncmp(s, "_MFX", 4) || !strncmp(s, "CAMetal", 7) || !strncmp(s, "AGX", 3)) of(all[i]); }
} }
