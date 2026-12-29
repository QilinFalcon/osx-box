// Two objects for the test of the library, each held once for whoever asked.
#import <Metal/Metal.h>
#import <mach/mach.h>
#import <mach/mach_vm.h>
#import <sys/mman.h>

typedef struct SeamsTestLibraryObjects {
    uint64_t texture, buffer;
    const uint8_t *bytes;
} SeamsTestLibraryObjects;

SeamsTestLibraryObjects graphics_layer_test_library_objects(void);
// Whole pages of that many bytes, readable and writable, as a commit of the game's is; nothing
// if the system gives none. And their end.
void *graphics_layer_test_library_pages(uint64_t byteCount);
void graphics_layer_test_library_pages_are_gone(void *pages, uint64_t byteCount);
// The two halves of `pages` shown again at new addresses side by side, the second half first:
// as the game maps pages of a section in an order of its own. Nothing if the system refuses.
void *graphics_layer_test_library_halves_shown_in_the_other_order(const void *pages, uint64_t byteCount);

void *graphics_layer_test_library_pages(uint64_t byteCount) {
    void *pages = mmap(NULL, byteCount, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    return pages == MAP_FAILED ? NULL : pages;
}

void graphics_layer_test_library_pages_are_gone(void *pages, uint64_t byteCount) { munmap(pages, byteCount); }

void *graphics_layer_test_library_halves_shown_in_the_other_order(const void *pages, uint64_t byteCount) {
    uint64_t half = byteCount / 2;
    void *shown = mmap(NULL, byteCount, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    if (shown == MAP_FAILED) return NULL;
    for (uint64_t index = 0; index < 2; index++) {
        mach_vm_address_t at = (mach_vm_address_t)shown + index * half;
        vm_prot_t now, most;
        kern_return_t answer = mach_vm_remap(mach_task_self(), &at, half, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE, mach_task_self(),
                                             (mach_vm_address_t)pages + (1 - index) * half, FALSE, &now, &most, VM_INHERIT_NONE);
        if (answer != KERN_SUCCESS) {
            munmap(shown, byteCount);
            return NULL;
        }
    }
    return shown;
}

SeamsTestLibraryObjects graphics_layer_test_library_objects(void) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                                          width:4
                                                                                         height:4
                                                                                      mipmapped:NO];
    descriptor.usage = MTLTextureUsageRenderTarget;
    descriptor.storageMode = MTLStorageModePrivate;
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    id<MTLBuffer> buffer = [device newBufferWithLength:4096 options:MTLResourceStorageModeShared];
    const uint8_t *bytes = buffer.contents;
    return (SeamsTestLibraryObjects){(uint64_t)CFBridgingRetain(texture), (uint64_t)CFBridgingRetain(buffer), bytes};
}
