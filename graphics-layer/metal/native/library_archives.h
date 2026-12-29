// Finished GPU code on the disk. What Metal's compiler builds is kept in archives and found there by every
// later run: building takes 80 ms for a usual program and seconds for some, finding 0.05 ms, and macOS
// keeps none of it for us.
#pragma once
#import <Metal/Metal.h>

enum { GRAPHICS_LAYER_ARCHIVE_PATH_BYTE_COUNT = 1024, GRAPHICS_LAYER_ARCHIVE_NAME_BYTE_COUNT = 128 };

typedef struct SeamsLibraryArchives {
    // The Mac's path of a folder that holds nothing else; it is made where it is missing.
    char folder[GRAPHICS_LAYER_ARCHIVE_PATH_BYTE_COUNT];
    // The folder in it for this GPU and this macOS, whose code no other can use; those of others go.
    char name[GRAPHICS_LAYER_ARCHIVE_NAME_BYTE_COUNT];
    // False: nothing is kept. An archive that cannot be read is removed and counted.
    uint64_t areKept, lostCount;
} SeamsLibraryArchives;

typedef struct SeamsLibraryArchivesWritten {
    // Pipelines built, not found, since the library was opened; false: some are not on the disk.
    uint64_t builtCount, allAreKept;
} SeamsLibraryArchivesWritten;

// False: the device has no Metal 4 compiler.
BOOL graphics_layer_library_archives_use(id<MTLDevice> device);

// Found in an archive, or built. For any number of threads at once.
id<MTLComputePipelineState> graphics_layer_finished_compute_pipeline(MTL4ComputePipelineDescriptor *descriptor, NSError **error);
id<MTLRenderPipelineState> graphics_layer_finished_render_pipeline(MTL4PipelineDescriptor *descriptor, NSError **error);

int32_t graphics_layer_library_keep_archives(void *words);
// Comes back when all that was built before the call is on the disk.
int32_t graphics_layer_library_write_archives(void *words);
