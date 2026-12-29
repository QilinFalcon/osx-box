#import "library_memory.h"
#import "library_objects.h"
#import "metal4_depth_stencil.h"
#import "metal4_heap_textures.h"
#import "metal4_memory.h"
#import "metal4_samplers.h"

_Static_assert(GRAPHICS_LAYER_LIBRARY_SAMPLER_WORD_COUNT == GRAPHICS_LAYER_SAMPLER_WORD_COUNT, "the words of the entry are the sampler's");
_Static_assert(GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_WORD_COUNT == GRAPHICS_LAYER_DEPTH_STENCIL_WORD_COUNT, "the words of the entry are the state's");

// The handle of an object, which holds it once for whoever asked. 0 for nothing.
static uint64_t handed(id object) { return (uint64_t)(uintptr_t)CFBridgingRetain(object); }

static void bufferOverPages(SeamsLibraryBufferOverPages *asked) {
    SeamsBufferOverPagesStatus status = SeamsBufferOverPagesRefusedByTheDevice;
    id<MTLBuffer> buffer = seamsMakeBufferOverPages(graphics_layer_library_device(), asked->address, asked->byteCount, &status);
    asked->status = status;
    asked->buffer = handed(buffer);
    asked->gpuAddress = buffer.gpuAddress;
}

static void section(SeamsLibrarySection *asked) {
    id<MTLBuffer> buffer = seamsMakeASection(graphics_layer_library_device(), asked->byteCount);
    asked->buffer = handed(buffer);
    asked->gpuAddress = buffer.gpuAddress;
    asked->bytes = (uint64_t)(uintptr_t)buffer.contents;
}

static void rangeOfAddresses(SeamsLibraryRangeOfAddresses *asked) {
    id<MTLDevice> device = graphics_layer_library_device();
    id<MTLBuffer> buffer = seamsMakeARangeOfAddresses(device, asked->byteCount);
    if (buffer) [graphics_layer_library_queue() makeResident:buffer];
    asked->buffer = handed(buffer);
    asked->gpuAddress = buffer.gpuAddress;
    asked->longest = device.maxBufferLength / GRAPHICS_LAYER_TILE_OF_A_RANGE_BYTE_COUNT * GRAPHICS_LAYER_TILE_OF_A_RANGE_BYTE_COUNT;
}

static void mapTiles(SeamsLibraryMapTiles *asked) {
    [graphics_layer_library_committing() lock];
    asked->areMapped = [graphics_layer_library_queue() mapPages:^(id<MTL4CommandQueue> queue) {
        return seamsMapTiles(queue, (__bridge id<MTLBuffer>)(void *)(uintptr_t)asked->range, (__bridge id<MTLBuffer>)(void *)(uintptr_t)asked->section,
                             (const SeamsTilesMapped *)(uintptr_t)asked->tiles, asked->count);
    }];
    [graphics_layer_library_committing() unlock];
}

static void textureBuffer(SeamsLibraryTextureBuffer *asked) {
    SeamsTextureBufferStatus status = SeamsTextureBufferOutsideItsBuffer;
    id<MTLBuffer> buffer = (__bridge id<MTLBuffer>)(void *)(uintptr_t)asked->buffer;
    id<MTLTexture> texture = nil;
    if (buffer) {
        texture = seamsMakeTextureBuffer(buffer, asked->byteOffset, asked->texelCount, asked->texelByteCount,
                                         (MTLPixelFormat)asked->pixelFormat, asked->written != 0, &status);
    }
    asked->status = status;
    asked->texture = handed(texture);
    asked->resourceId = texture.gpuResourceID._impl;
}

static void textureOfNothing(SeamsLibraryTextureOfNothing *asked) {
    SeamsHeapTextureStatus status = SeamsHeapTextureRefusedByTheDevice;
    id<MTLTexture> texture =
        seamsMakeTextureOfNothing(graphics_layer_library_device(), (SeamsHeapTextureShape)asked->shape, (SeamsHeapTextureNumbers)asked->numbers, &status);
    if (texture) [graphics_layer_library_queue() makeResident:texture];
    asked->status = status;
    asked->texture = handed(texture);
    asked->resourceId = texture.gpuResourceID._impl;
}

static void sampler(SeamsLibrarySampler *asked) {
    SeamsSamplerStatus status = SeamsSamplerRefusedByTheDevice;
    id<MTLSamplerState> made = seamsMakeSampler(graphics_layer_library_device(), asked->words, &status);
    asked->status = status;
    asked->sampler = handed(made);
    asked->resourceId = made.gpuResourceID._impl;
}

static void depthStencilState(SeamsLibraryDepthStencilState *asked) {
    SeamsDepthStencilStatus status = SeamsDepthStencilRefusedByTheDevice;
    id<MTLDepthStencilState> made = seamsMakeDepthStencilState(graphics_layer_library_device(), asked->words, &status);
    asked->status = status;
    asked->state = handed(made);
}

#define ENTRY(name, function, words) \
    int32_t name(void *arguments) { \
        @autoreleasepool { function((words *)arguments); } \
        return 0; \
    }
ENTRY(graphics_layer_library_buffer_over_pages, bufferOverPages, SeamsLibraryBufferOverPages)
ENTRY(graphics_layer_library_texture_buffer, textureBuffer, SeamsLibraryTextureBuffer)
ENTRY(graphics_layer_library_texture_of_nothing, textureOfNothing, SeamsLibraryTextureOfNothing)
ENTRY(graphics_layer_library_sampler, sampler, SeamsLibrarySampler)
ENTRY(graphics_layer_library_section, section, SeamsLibrarySection)
ENTRY(graphics_layer_library_range_of_addresses, rangeOfAddresses, SeamsLibraryRangeOfAddresses)
ENTRY(graphics_layer_library_map_tiles, mapTiles, SeamsLibraryMapTiles)
ENTRY(graphics_layer_library_depth_stencil_state, depthStencilState, SeamsLibraryDepthStencilState)
