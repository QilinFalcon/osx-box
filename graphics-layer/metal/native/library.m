#import "metal4_memory_tally.h"
#import "library.h"
#import <QuartzCore/CABase.h>
#import <pthread.h>
#import "library_memory.h"
#import "library_objects.h"
#import "library_archives.h"
#import "library_pipelines.h"
#import "library_streamed_textures.h"
#import "library_target_textures.h"
#import "library_window.h"
#import "metal4_capture.h"
#import "metal4_present.h"
#import "metal4_ray_structures.h"
#import "metal4_stalls.h"
#import "metal4_threads.h"
#import "metal4_work.h"

// Made once and never undone: they stand as long as the game's process.
static id<MTLDevice> device;
static SeamsQueue *queue;
static SeamsWorkQueue *works;
static SeamsPresenter *presenter;
static SeamsScreen *screen;
static SeamsOverlay *overlay;
static bool inTheWideRange;
// Commits, frames and changes of mappings, which come from more than one thread, one at a time.
static NSLock *committing;

id<MTLDevice> graphics_layer_library_device(void) { return device; }
SeamsQueue *graphics_layer_library_queue(void) { return queue; }
NSLock *graphics_layer_library_committing(void) { return committing; }

#define SAME_OBJECT(name, type) \
    static type name(void *context, uint64_t handle) { \
        (void)context; \
        return (__bridge type)(void *)handle; \
    }
SAME_OBJECT(computePipeline, id<MTLComputePipelineState>)
SAME_OBJECT(renderPipeline, id<MTLRenderPipelineState>)
SAME_OBJECT(depthStencilState, id<MTLDepthStencilState>)
SAME_OBJECT(texture, id<MTLTexture>)
SAME_OBJECT(buffer, id<MTLBuffer>)
SAME_OBJECT(accelerationStructure, id<MTLAccelerationStructure>)

static void openLibrary(SeamsLibraryOpen *asked) {
    asked->status = GRAPHICS_LAYER_LIBRARY_OTHER_VERSION;
    if (asked->version != GRAPHICS_LAYER_LIBRARY_VERSION) return;
    asked->status = GRAPHICS_LAYER_LIBRARY_WELL;
    asked->gpuTestsDepthBounds = works && graphics_layer_metal4_gpu_has_depth_bounds_test(device);
    if (works) return;
    asked->status = GRAPHICS_LAYER_LIBRARY_NO_METAL_4_QUEUE;
    device = MTLCreateSystemDefaultDevice();
    queue = [[SeamsQueue alloc] initWithDevice:device];
    presenter = [[SeamsPresenter alloc] initWithDevice:device];
    screen = [[SeamsScreen alloc] initWithDevice:device gamesQueue:queue];
    if (!queue || !presenter || !screen) return;
    queue.saysItsStalls = true;
    SeamsObjects objects = {NULL, computePipeline, renderPipeline, depthStencilState, texture, buffer, accelerationStructure};
    SeamsWorkQueue *made = [[SeamsWorkQueue alloc] initWithDevice:device queue:queue objects:objects];
    if (!made || !graphics_layer_library_pipelines_use(device)) return;
    made.upscaler = [[SeamsUpscaler alloc] initWithDevice:device queue:queue];
    if (asked->withFramesBetween) made.framesBetween = [[SeamsFramesBetween alloc] initWithDevice:device queue:queue];
    overlay = [[SeamsOverlay alloc] initWithDevice:device
                                             queue:queue
                              pathOfThePictureFile:getenv("WINMAC_METAL_PICTURE")
                                    withThePanel:asked->withThePanel != 0];
    inTheWideRange = asked->inTheWideRange != 0;
    committing = [NSLock new];
    graphics_layer_library_streamed_textures_use(device, queue, committing);
    works = made;
    asked->status = GRAPHICS_LAYER_LIBRARY_WELL;
    asked->gpuTestsDepthBounds = graphics_layer_metal4_gpu_has_depth_bounds_test(device);
}

static void useWindow(SeamsLibraryWindow *asked) {
    asked->status = graphics_layer_library_use_window(device, asked->window, inTheWideRange);
}

static void commitWorks(SeamsLibraryCommit *asked) {
    const double handedInAt = CACurrentMediaTime() - (double)asked->handedInMicrosecondsAgo / 1e6;
    [committing lock];
    seamsNoteWorkHandedIn(handedInAt);
    works.handedInAt = handedInAt;
    seamsWayOfTheTrial = asked->wayOfTheTrial & ~GRAPHICS_LAYER_EVERY_COMMAND_IS_TIMED;
    works.timesEveryCommand = (asked->wayOfTheTrial & GRAPHICS_LAYER_EVERY_COMMAND_IS_TIMED) != 0;
    _Static_assert(sizeof(SeamsWhereACommitIs) == 4 * sizeof(uint64_t), "the four words of SeamsLibraryCommit");
    SeamsCommitResult result = [works commit:(const SeamsWork *)asked->works
                                       count:asked->workCount
                                       timed:asked->timed != 0
                                       where:(SeamsWhereACommitIs *)&asked->atWork];
    [committing unlock];
    asked->status = result.status;
    asked->refusedWork = result.refusedWork;
    asked->commit = result.commit;
    asked->skippedCommandCount = result.skippedCommandCount;
}

static void timesOfACommit(SeamsLibraryTimes *asked) {
    size_t count = 0;
    uint64_t ticksASecond = 0;
    [committing lock];
    asked->status = [works timesOfCommit:asked->commit into:(uint64_t *)asked->times capacity:asked->capacity count:&count ticksASecond:&ticksASecond];
    [committing unlock];
    asked->count = count;
    asked->ticksASecond = ticksASecond;
}

static void showFrame(SeamsLibraryShow *asked) {
    _Atomic(uint64_t) *results = (_Atomic(uint64_t) *)asked->results;
    SeamsFrameToShow frame = {
        .layer = graphics_layer_library_layer(),
        .screen = screen,
        .picture = texture(NULL, asked->picture),
        .pictureIsPQ = asked->pictureIsPQ != 0,
        .framesBetween = works.framesBetween,
        .interface = asked->interface ? texture(NULL, asked->interface) : nil,
        .overlay = overlay,
        .said = {asked->draws, asked->triangles, asked->renderPasses, asked->computePasses, asked->pipelinesMade, asked->pipelinesAsked},
    };
    const double from = CACurrentMediaTime();
    [committing lock];
    const double locked = CACurrentMediaTime();
    asked->commit = graphics_layer_metal4_show_frame(presenter, queue, &frame, (const uint64_t *)asked->words, asked->wordCount, results);
    graphics_layer_metal4_capture_between_frames(device);
    seamsSayAShow(from, locked);
    seamsLookAtTheThreads();
    [committing unlock];
}

static void showPanel(const SeamsLibraryShowPanel *told) {
    overlay.panelIsShown = told->isShown != 0;
}

static void showMenu(const SeamsLibraryShowMenu *told) {
    NSString *text = told->byteCount ? [[NSString alloc] initWithBytes:(const void *)(uintptr_t)told->text length:told->byteCount encoding:NSUTF8StringEncoding] : nil;
    [overlay showTheMenu:text selected:(uint32_t)told->selected];
}

static void progress(SeamsLibraryProgress *asked) {
    asked->finishedCommit = queue.finishedCommit;
    asked->lastCommit = queue.lastCommit;
    // Asked after the number, so that an error of a commit up to it is seen.
    NSError *error = queue.firstError;
    asked->hasFailed = error != nil;
    asked->failedCommit = queue.commitOfTheFirstError;
    strlcpy(asked->message, error ? error.description.UTF8String : "", sizeof(asked->message));
}

static void aThreadBegins(const SeamsLibraryThreadBegins *told) {
    pthread_setname_np(told->name);
    seamsAThreadOfTheGameBegins(told->name);
}

static void slowestCommit(SeamsLibrarySlowestCommit *asked) {
    double seconds = 0;
    asked->commit = [queue slowestCommitSinceAsked:&seconds];
    asked->microseconds = (uint64_t)(seconds * 1e6);
    asked->busyMicroseconds = (uint64_t)(queue.gpuSeconds * 1e6);
    SeamsIdleSeconds idle = queue.idleSeconds;
    asked->nothingHandedIn = (uint64_t)(idle.nothingHandedIn * 1e6);
    asked->notBegun = (uint64_t)(idle.notBegun * 1e6);
    asked->encoded = (uint64_t)(idle.encoded * 1e6);
    asked->notStarted = (uint64_t)(idle.notStarted * 1e6);
}

static void waitForCommit(SeamsLibraryWait *asked) {
    asked->hasRun = [queue waitForCommit:asked->commit milliseconds:asked->milliseconds];
}

// The heap of a buffer that is placed in one: such a buffer is resident by it.
static id<MTLHeap> heapOf(id<MTLAllocation> allocation) {
    return [allocation conformsToProtocol:@protocol(MTLBuffer)] ? ((id<MTLBuffer>)allocation).heap : nil;
}

static void makeResident(SeamsLibraryAllocation *asked) {
    id<MTLAllocation> allocation = (__bridge id<MTLAllocation>)(void *)asked->allocation;
    [queue makeResident:heapOf(allocation) ?: allocation];
}

// Takes over the hold its maker had on it.
static void giveBack(SeamsLibraryAllocation *asked) {
    id<MTLAllocation> allocation = (__bridge_transfer id<MTLAllocation>)(void *)asked->allocation;
    id<MTLHeap> heap = heapOf(allocation);
    if (heap) [queue giveBack:heap];
    [queue giveBack:allocation];
}

static void rayStructureSizes(SeamsLibraryRayStructureSizes *asked) {
    uint64_t sizes[3] = {0};
    asked->isAnswered = graphics_layer_metal4_ray_structure_sizes(device, (const uint64_t *)asked->words, asked->wordCount, sizes);
    asked->structureByteCount = sizes[0];
    asked->buildScratchByteCount = sizes[1];
    asked->refitScratchByteCount = sizes[2];
}

static void makeRayStructure(SeamsLibraryRayStructure *asked) {
    asked->structure = 0;
    asked->resourceId = 0;
    if (!queue || !asked->byteCount || !graphics_layer_metal4_device_builds_ray_structures(device)) return;
    id<MTLAccelerationStructure> made = [device newAccelerationStructureWithSize:asked->byteCount];
    if (!made) return;
    seamsMemoryNote(SeamsMemoryRayStructures, made, device, made.size);
    [queue makeResident:made];
    asked->resourceId = made.gpuResourceID._impl;
    asked->structure = (uint64_t)CFBridgingRetain(made);
}

static void keptRayStructures(SeamsLibraryKeptRayStructures *asked) {
    asked->keeps = queue && graphics_layer_metal4_device_keeps_ray_structures(device);
    asked->takesTheBytes = asked->keeps && graphics_layer_metal4_device_takes_kept_bytes(device, asked->firstBytes);
}

static void makeSharedBuffer(SeamsLibrarySharedBuffer *asked) {
    asked->buffer = 0;
    asked->gpuAddress = 0;
    asked->bytes = 0;
    if (!queue || !asked->byteCount || asked->byteCount > device.maxBufferLength) return;
    // Metal hands out a new buffer zeroed.
    id<MTLBuffer> made = [device newBufferWithLength:asked->byteCount options:MTLResourceStorageModeShared];
    if (!made) return;
    seamsMemoryNote(SeamsMemorySharedBuffers, made, device, made.allocatedSize);
    [queue makeResident:made];
    asked->gpuAddress = made.gpuAddress;
    asked->bytes = (uint64_t)made.contents;
    asked->buffer = (uint64_t)CFBridgingRetain(made);
}

static void sampleCounts(SeamsLibrarySampleCounts *asked) {
    asked->counts = (uint64_t)works.sampleCounts.buffer.contents;
    asked->placeCount = asked->counts ? GRAPHICS_LAYER_SAMPLE_COUNT_PLACES : 0;
}

static void stepCounts(SeamsLibraryStepCounts *asked) {
    asked->words = (uint64_t)works.steps.countsAndFirstOnes;
    asked->wordCount = asked->words ? GRAPHICS_LAYER_STEP_WORD_COUNT : 0;
}

#define ENTRY(name, function, words) \
    static int32_t name(void *arguments) { \
        @autoreleasepool { function((words *)arguments); } \
        return 0; \
    }
ENTRY(openEntry, openLibrary, SeamsLibraryOpen)
ENTRY(windowEntry, useWindow, SeamsLibraryWindow)
ENTRY(commitEntry, commitWorks, SeamsLibraryCommit)
ENTRY(showEntry, showFrame, SeamsLibraryShow)
ENTRY(timesEntry, timesOfACommit, SeamsLibraryTimes)
ENTRY(showPanelEntry, showPanel, SeamsLibraryShowPanel)
ENTRY(showMenuEntry, showMenu, SeamsLibraryShowMenu)
ENTRY(progressEntry, progress, SeamsLibraryProgress)
ENTRY(waitEntry, waitForCommit, SeamsLibraryWait)
ENTRY(slowestCommitEntry, slowestCommit, SeamsLibrarySlowestCommit)
ENTRY(threadBeginsEntry, aThreadBegins, SeamsLibraryThreadBegins)
ENTRY(residentEntry, makeResident, SeamsLibraryAllocation)
ENTRY(giveBackEntry, giveBack, SeamsLibraryAllocation)
ENTRY(raySizesEntry, rayStructureSizes, SeamsLibraryRayStructureSizes)
ENTRY(rayStructureEntry, makeRayStructure, SeamsLibraryRayStructure)
ENTRY(keptRayStructuresEntry, keptRayStructures, SeamsLibraryKeptRayStructures)
ENTRY(sharedBufferEntry, makeSharedBuffer, SeamsLibrarySharedBuffer)
ENTRY(sampleCountsEntry, sampleCounts, SeamsLibrarySampleCounts)
ENTRY(stepCountsEntry, stepCounts, SeamsLibraryStepCounts)

// The name Wine looks for in the native half of a library.
extern int32_t (*const __wine_unix_call_funcs[GRAPHICS_LAYER_LIBRARY_ENTRY_COUNT])(void *);
__attribute__((visibility("default"))) int32_t (*const __wine_unix_call_funcs[GRAPHICS_LAYER_LIBRARY_ENTRY_COUNT])(void *) = {
    [GRAPHICS_LAYER_LIBRARY_OPEN] = openEntry,         [GRAPHICS_LAYER_LIBRARY_USE_WINDOW] = windowEntry,
    [GRAPHICS_LAYER_LIBRARY_COMMIT] = commitEntry,     [GRAPHICS_LAYER_LIBRARY_SHOW] = showEntry,
    [GRAPHICS_LAYER_LIBRARY_TIMES_OF_A_COMMIT] = timesEntry,
    [GRAPHICS_LAYER_LIBRARY_SLOWEST_COMMIT] = slowestCommitEntry,
    [GRAPHICS_LAYER_LIBRARY_A_THREAD_BEGINS] = threadBeginsEntry,
    [GRAPHICS_LAYER_LIBRARY_PROGRESS] = progressEntry, [GRAPHICS_LAYER_LIBRARY_WAIT] = waitEntry,
    [GRAPHICS_LAYER_LIBRARY_MAKE_RESIDENT] = residentEntry, [GRAPHICS_LAYER_LIBRARY_GIVE_BACK] = giveBackEntry,
    [GRAPHICS_LAYER_LIBRARY_RAY_STRUCTURE_SIZES] = raySizesEntry, [GRAPHICS_LAYER_LIBRARY_MAKE_RAY_STRUCTURE] = rayStructureEntry,
    [GRAPHICS_LAYER_LIBRARY_KEPT_RAY_STRUCTURES] = keptRayStructuresEntry,
    [GRAPHICS_LAYER_LIBRARY_MAKE_SHARED_BUFFER] = sharedBufferEntry,
    [GRAPHICS_LAYER_LIBRARY_SAMPLE_COUNTS] = sampleCountsEntry,
    [GRAPHICS_LAYER_LIBRARY_STEP_COUNTS] = stepCountsEntry,
    [GRAPHICS_LAYER_LIBRARY_SHOW_PANEL] = showPanelEntry,
    [GRAPHICS_LAYER_LIBRARY_SHOW_MENU] = showMenuEntry,
    [GRAPHICS_LAYER_LIBRARY_BUFFER_OVER_PAGES] = graphics_layer_library_buffer_over_pages,
    [GRAPHICS_LAYER_LIBRARY_TEXTURE_BUFFER] = graphics_layer_library_texture_buffer,
    [GRAPHICS_LAYER_LIBRARY_TEXTURE_OF_NOTHING] = graphics_layer_library_texture_of_nothing,
    [GRAPHICS_LAYER_LIBRARY_SAMPLER] = graphics_layer_library_sampler,
    [GRAPHICS_LAYER_LIBRARY_SECTION] = graphics_layer_library_section,
    [GRAPHICS_LAYER_LIBRARY_RANGE_OF_ADDRESSES] = graphics_layer_library_range_of_addresses,
    [GRAPHICS_LAYER_LIBRARY_MAP_TILES] = graphics_layer_library_map_tiles,
    [GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_STATE] = graphics_layer_library_depth_stencil_state,
    [GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE] = graphics_layer_library_target_texture,
    [GRAPHICS_LAYER_LIBRARY_VIEW_OF_A_TARGET_TEXTURE] = graphics_layer_library_view_of_a_target_texture,
    [GRAPHICS_LAYER_LIBRARY_MAKE_COMPUTE_PIPELINE] = graphics_layer_library_compute_pipeline,
    [GRAPHICS_LAYER_LIBRARY_MAKE_RENDER_PIPELINE] = graphics_layer_library_render_pipeline,
    [GRAPHICS_LAYER_LIBRARY_KEEP_ARCHIVES] = graphics_layer_library_keep_archives,
    [GRAPHICS_LAYER_LIBRARY_WRITE_ARCHIVES] = graphics_layer_library_write_archives,
    [GRAPHICS_LAYER_LIBRARY_TILE_MEASURES] = graphics_layer_library_tile_measures,
    [GRAPHICS_LAYER_LIBRARY_STREAMED_TEXTURE] = graphics_layer_library_streamed_texture,
    [GRAPHICS_LAYER_LIBRARY_TILE_HEAP] = graphics_layer_library_tile_heap,
    [GRAPHICS_LAYER_LIBRARY_CHANGE_TILES] = graphics_layer_library_change_tiles,
    [GRAPHICS_LAYER_LIBRARY_STREAMED_VIEW] = graphics_layer_library_streamed_view,
    [GRAPHICS_LAYER_LIBRARY_STAGING] = graphics_layer_library_staging,
    [GRAPHICS_LAYER_LIBRARY_DEVICE_MEMORY] = graphics_layer_library_device_memory,
    [GRAPHICS_LAYER_LIBRARY_LET_A_VIEW_GO] = graphics_layer_library_let_a_view_go,
    [GRAPHICS_LAYER_LIBRARY_TEXTURE_PROGRAMS_WRITE] = graphics_layer_library_texture_programs_write,
    [GRAPHICS_LAYER_LIBRARY_TEXTURE_OVER_PAGES] = graphics_layer_library_texture_over_pages,
    [GRAPHICS_LAYER_LIBRARY_MAP_PAGES] = graphics_layer_library_map_pages,
};
