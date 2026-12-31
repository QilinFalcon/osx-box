#import "metal4_memory_tally.h"
#import "metal4_work.h"
#import "metal4_capture.h"
#import "metal4_ray_structures.h"

enum { UPLOAD_BLOCK_BYTE_COUNT = 4 << 20, UPLOAD_ALIGNMENT_BYTE_COUNT = 256 };

static const MTLStages everyComputeStage = MTLStageDispatch | MTLStageBlit | MTLStageAccelerationStructure;
static const MTLStages everyRenderStage = MTLStageVertex | MTLStageFragment | MTLStageObject | MTLStageMesh;
static const MTL4VisibilityOptions everyWrite = MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias;

API_AVAILABLE(macos(26.0))
@interface SeamsUploadBlock : NSObject {
  @public
    id<MTLBuffer> buffer;
    size_t usedByteCount;
    uint64_t lastCommit;
}
@end
@implementation SeamsUploadBlock
@end

// The timestamps of one timed commit, until they are asked for.
API_AVAILABLE(macos(26.0))
@interface SeamsTimedCommit : NSObject {
  @public
    uint64_t commit;
    // Its entries of the queue's counter heap: two a piece.
    NSRange times;
    // Its entries of the heap for the commands inside pieces, one each.
    NSRange timesInside;
    // The step in front of each: its piece among the commit's, and how many commands ran with each pipeline.
    NSMutableArray<NSNumber *> *pieceOfAStep;
    NSMutableArray<NSCountedSet<NSNumber *> *> *inside;
}
@end
@implementation SeamsTimedCommit
@end

// How many upscales keep their stamps until they are read: a commit has run long before that many frames.
enum { kUpscalesTimed = 64 };

@implementation SeamsWorkQueue {
    NSMutableArray<SeamsTimedCommit *> *_timedCommits;
    id<MTL4CounterHeap> _timestamps;
    // The commit whose piece is being timed inside; nothing else has one.
    SeamsTimedCommit *_timedInside;
    size_t _pieceInside;
    // The commands since the last stamp of a piece timed inside.
    NSCountedSet<NSNumber *> *_sinceTheStamp;
    // The encoder open behind the last step of a piece timed inside.
    id<MTL4ComputeCommandEncoder> _encoderInside;
    // The first entry no commit has; from the first again when none waits.
    NSUInteger _timestampsTaken;
    // The same for the commands inside pieces. One heap for all commits: a process gets no more than 32.
    id<MTL4CounterHeap> _timestampsInside;
    NSUInteger _timestampsInsideTaken;
    // `GRAPHICS_LAYER_UPSCALE_TIMES=<file>`: the GPU's clock before and after every upscale, a row a frame
    // (`timeTheUpscale`). The stamps of the last kUpscalesTimed upscales, by turns, and the commit of each.
    FILE *_upscaleTimesFile;
    id<MTL4CounterHeap> _upscaleTimes;
    uint64_t _upscaleCommits[kUpscalesTimed];
    uint64_t _upscalesTimed;
    // The turn of the upscale encoded into the commit in hand, or -1.
    int _upscaleTurn;
    id<MTLDevice> _device;
    SeamsObjects _objects;
    id<MTL4ArgumentTable> _computeTable;
    NSArray<id<MTL4ArgumentTable>> *_stageTables;
    bool _hasDepthBoundsTest;
    bool _hasMeshDrawsByABuffer;
    // Of the pass being encoded.
    bool _waitsForRayStructures;
    // Nothing where the device builds no ray structures: a list that makes triangles is refused.
    SeamsRayTriangles *_rayTriangles;
    SeamsRayTimes *_rayTimes;
    // Oldest use first.
    NSMutableArray<SeamsUploadBlock *> *_usedBlocks;
    NSMutableArray<SeamsUploadBlock *> *_blocksOfThisCommit;
    // The last block of the commit before, which the next goes on filling.
    SeamsUploadBlock *_carried;
    // What keeping depth and motion counts; a present counts the rest in its own words.
    _Atomic(uint64_t) _resultsOfTheFramesBetween[GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT];
}

static id<MTL4ArgumentTable> newTable(id<MTLDevice> device, NSUInteger bufferCount, bool hasStrides) {
    MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
    descriptor.maxBufferBindCount = bufferCount;
    descriptor.supportAttributeStrides = hasStrides;
    return [device newArgumentTableWithDescriptor:descriptor error:nil];
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device queue:(SeamsQueue *)queue objects:(SeamsObjects)objects {
    if (!(self = [super init])) return nil;
    _device = device;
    _queue = queue;
    _objects = objects;
    _computeTable = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT, false);
    id<MTL4ArgumentTable> vertex = newTable(device, GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_BUFFER_BINDINGS, true);
    id<MTL4ArgumentTable> fragment = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT, false);
    id<MTL4ArgumentTable> mesh = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY, false);
    id<MTL4ArgumentTable> object = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY, false);
    __unsafe_unretained SeamsWorkQueue *works = self;
    _steps = [[SeamsPassSteps alloc] initWithDevice:device
                                     memoryForSteps:^(size_t byteCount) {
                                         return [works roomFor:byteCount];
                                     }];
    _sampleCounts = [[SeamsSampleCounts alloc] initWithDevice:device];
    if (!_computeTable || !vertex || !fragment || !mesh || !object || !_steps || !_sampleCounts) return nil;
    // At the place of each GRAPHICS_LAYER_RENDER_STAGE_*.
    _stageTables = @[ vertex, fragment, mesh, object ];
    _hasDepthBoundsTest = graphics_layer_metal4_gpu_has_depth_bounds_test(device);
    _hasMeshDrawsByABuffer = graphics_layer_metal4_gpu_has_mesh_draws_by_a_buffer(device);
    _rayTriangles = [[SeamsRayTriangles alloc] initWithDevice:device];
    _rayTimes = [[SeamsRayTimes alloc] initWithDevice:device];
    _usedBlocks = [NSMutableArray new];
    _blocksOfThisCommit = [NSMutableArray new];
    return self;
}

- (nullable SeamsUploadBlock *)blockWithRoomFor:(size_t)byteCount {
    SeamsUploadBlock *current = _blocksOfThisCommit.lastObject;
    if (current && current->buffer.length - current->usedByteCount >= byteCount) return current;
    // The block the commit before left room in. The game sends about 90 lists a frame and most upload little: a
    // block for each were 172 blocks, 688 MiB (run memory-s-2).
    if (!current && _carried) {
        SeamsUploadBlock *carried = _carried;
        _carried = nil;
        if (carried->buffer.length - carried->usedByteCount >= byteCount) {
            [_blocksOfThisCommit addObject:carried];
            return carried;
        }
        [_usedBlocks addObject:carried];
    }
    SeamsUploadBlock *oldest = _usedBlocks.firstObject;
    SeamsUploadBlock *block = nil;
    if (oldest && oldest->lastCommit <= _queue.finishedCommit && oldest->buffer.length >= byteCount) {
        block = oldest;
        [_usedBlocks removeObjectAtIndex:0];
        block->usedByteCount = 0;
    } else {
        block = [SeamsUploadBlock new];
        block->buffer = [_device newBufferWithLength:MAX(byteCount, (size_t)UPLOAD_BLOCK_BYTE_COUNT)
                                             options:MTLResourceStorageModeShared | MTLResourceCPUCacheModeWriteCombined];
        if (!block->buffer) return nil;
        seamsMemoryNote(SeamsMemoryUploadBlocks, block->buffer, _device, block->buffer.allocatedSize);
        [_queue makeResident:block->buffer];
    }
    [_blocksOfThisCommit addObject:block];
    return block;
}

// Bytes of a block for the commit being encoded; none and the address 0 where no block has room.
- (SeamsMemoryOfSteps)roomFor:(size_t)byteCount {
    SeamsUploadBlock *block = [self blockWithRoomFor:byteCount];
    if (!block) return (SeamsMemoryOfSteps){0};
    size_t start = block->usedByteCount;
    size_t aligned = (start + byteCount + UPLOAD_ALIGNMENT_BYTE_COUNT - 1) / UPLOAD_ALIGNMENT_BYTE_COUNT * UPLOAD_ALIGNMENT_BYTE_COUNT;
    block->usedByteCount = MIN(aligned, block->buffer.length);
    return (SeamsMemoryOfSteps){(uint8_t *)block->buffer.contents + start, block->buffer.gpuAddress + start};
}

// The place of `work` where the GPU reads it, for the steps that say where they found a
// record beyond a bound; 0 where no block has room.
- (MTLGPUAddress)addressOfThePlaceOf:(const SeamsWork *)work {
    SeamsMemoryOfSteps room = [self roomFor:sizeof(work->place)];
    if (room.bytes) memcpy(room.bytes, &work->place, sizeof(work->place));
    return room.gpuAddress;
}

- (MTLGPUAddress)addressOfUploadBytesOf:(const SeamsWork *)work {
    SeamsMemoryOfSteps room = [self roomFor:work->uploadByteCount];
    if (room.bytes) memcpy(room.bytes, work->uploadBytes, work->uploadByteCount);
    return room.gpuAddress;
}

// A block larger than the usual was made for one list and goes with it.
- (void)closeBlocksUsedBy:(uint64_t)commit {
    for (SeamsUploadBlock *block in _blocksOfThisCommit) {
        // A block carried on has bytes of earlier commits too; a list that was not committed has the number 0.
        block->lastCommit = MAX(block->lastCommit, commit);
        if (block->buffer.length > UPLOAD_BLOCK_BYTE_COUNT) [_queue giveBack:block->buffer];
        else if (block == _blocksOfThisCommit.lastObject) _carried = block;
        else [_usedBlocks addObject:block];
    }
    [_blocksOfThisCommit removeAllObjects];
}

static id<MTLBuffer> scratchBuffer(void *context, size_t byteCount) {
    SeamsWorkQueue *works = (__bridge SeamsWorkQueue *)context;
    id<MTLBuffer> scratch = [works->_device newBufferWithLength:byteCount options:MTLResourceStorageModePrivate];
    if (!scratch) return nil;
    seamsMemoryNote(SeamsMemoryScratch, scratch, works->_device, scratch.allocatedSize);
    [works->_queue makeResident:scratch];
    [works->_queue giveBack:scratch];
    return scratch;
}

static id<MTLComputePipelineState> computePipeline(void *context, uint64_t handle) {
    seamsNoteAHandle(handle);
    const SeamsObjects *objects = &((__bridge SeamsWorkQueue *)context)->_objects;
    return objects->computePipeline(objects->context, handle);
}

static id<MTLRenderPipelineState> renderPipeline(void *context, uint64_t handle) {
    seamsNoteAHandle(handle);
    const SeamsObjects *objects = &((__bridge SeamsWorkQueue *)context)->_objects;
    return objects->renderPipeline(objects->context, handle);
}

static id<MTLDepthStencilState> depthStencilState(void *context, uint64_t handle) {
    seamsNoteAHandle(handle);
    const SeamsObjects *objects = &((__bridge SeamsWorkQueue *)context)->_objects;
    return objects->depthStencilState(objects->context, handle);
}

static id<MTLTexture> texture(void *context, uint64_t handle) {
    seamsNoteAHandle(handle);
    const SeamsObjects *objects = &((__bridge SeamsWorkQueue *)context)->_objects;
    return objects->texture(objects->context, handle);
}

static id<MTLBuffer> buffer(void *context, uint64_t handle) {
    seamsNoteAHandle(handle);
    const SeamsObjects *objects = &((__bridge SeamsWorkQueue *)context)->_objects;
    return objects->buffer(objects->context, handle);
}

static id<MTLAccelerationStructure> accelerationStructure(void *context, uint64_t handle) {
    seamsNoteAHandle(handle);
    const SeamsObjects *objects = &((__bridge SeamsWorkQueue *)context)->_objects;
    return objects->accelerationStructure(objects->context, handle);
}

// Every piece waits for all stages before it but one: ray structures are built beside the work that
// does not read them.
static MTLStages stagesBefore(bool waitsForRayStructures) {
    return waitsForRayStructures ? MTLStageAll : MTLStageAll & ~MTLStageAccelerationStructure;
}

static void passOpened(void *context, id<MTL4RenderCommandEncoder> encoder) {
    [encoder barrierAfterQueueStages:stagesBefore(((__bridge SeamsWorkQueue *)context)->_waitsForRayStructures) beforeStages:everyRenderStage visibilityOptions:everyWrite];
}

static void passEnds(void *context, id<MTL4RenderCommandEncoder> encoder) {
    (void)context;
    (void)encoder;
}

- (SeamsListStatus)encodePass:(const SeamsWork *)work into:(id<MTL4CommandBuffer>)commandBuffer upload:(MTLGPUAddress)upload skipped:(size_t *)skipped {
    _waitsForRayStructures = work->waitsForRayStructures;
    SeamsPassHost host = {
        .context = (__bridge void *)self,
        .texture = texture,
        .renderPipeline = renderPipeline,
        .depthStencilState = depthStencilState,
        .device = _device,
        .vertexTableBufferBindingCount = GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_BUFFER_BINDINGS,
        .passOpened = passOpened,
        .passEnds = passEnds,
        .hasDepthBoundsTest = _hasDepthBoundsTest,
        .hasMeshDrawsByABuffer = _hasMeshDrawsByABuffer,
        .steps = _steps,
        .sampleCounts = _sampleCounts,
    };
    SeamsCheckedPassList checked;
    SeamsListStatus status = graphics_layer_metal4_check_pass_list(work->words, work->wordCount, work->uploadByteCount, &host, &checked);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    id<MTL4ArgumentTable> const tables[GRAPHICS_LAYER_RENDER_STAGE_COUNT] = {_stageTables[0], _stageTables[1], _stageTables[2], _stageTables[3]};
    return graphics_layer_metal4_encode_pass_list(commandBuffer, tables, &checked, upload, &host, skipped);
}

// `GRAPHICS_LAYER_TIME_INSIDE`: `all`, or the place of the one piece whose commands are timed.
static bool isTimedInside(uint64_t place) {
    static uint64_t wanted;
    static bool all;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        const char *asked = getenv("GRAPHICS_LAYER_TIME_INSIDE");
        all = asked && strcmp(asked, "all") == 0;
        wanted = asked && !all ? strtoull(asked, NULL, 16) : 0;
    });
    return all || (wanted && place && (uint16_t)place == (uint16_t)wanted);
}

// Between encoders: a stamp written inside one is often never written (0 when resolved).
- (void)noteTimeIn:(id<MTL4CommandBuffer>)commandBuffer {
    NSCountedSet<NSNumber *> *step = _sinceTheStamp;
    _sinceTheStamp = [NSCountedSet new];
    if (!_timestampsInside) _timestampsInside = [self heapOfTimestamps];
    if (!_timestampsInside || _timestampsInsideTaken == GRAPHICS_LAYER_MOST_TIMESTAMPS) return;
    if (!_timedInside->inside) {
        _timedInside->inside = [NSMutableArray new];
        _timedInside->pieceOfAStep = [NSMutableArray new];
        _timedInside->timesInside = NSMakeRange(_timestampsInsideTaken, 0);
    }
    [commandBuffer writeTimestampIntoHeap:_timestampsInside atIndex:_timestampsInsideTaken++];
    _timedInside->timesInside.length += 1;
    [_timedInside->inside addObject:step ?: [NSCountedSet new]];
    [_timedInside->pieceOfAStep addObject:@(_pieceInside)];
}

// A piece timed inside begins a new encoder only at its own barriers: what runs beside one another in the frame still does.
static id<MTL4ComputeCommandEncoder> encodedInside(void *context, id<MTL4ComputeCommandEncoder> encoder, uint64_t commandKind, uint64_t pipeline) {
    SeamsWorkQueue *queue = (__bridge SeamsWorkQueue *)context;
    if (commandKind != GRAPHICS_LAYER_COMMAND_BARRIER) [queue->_sinceTheStamp addObject:@(pipeline)];
    if (commandKind != GRAPHICS_LAYER_COMMAND_BARRIER || queue->_sinceTheStamp.count == 0) return encoder;
    id<MTL4CommandBuffer> commandBuffer = encoder.commandBuffer;
    [encoder endEncoding];
    [queue noteTimeIn:commandBuffer];
    queue->_encoderInside = [commandBuffer computeCommandEncoder];
    [queue->_encoderInside barrierAfterQueueStages:stagesBefore(true) beforeStages:everyComputeStage visibilityOptions:everyWrite];
    return queue->_encoderInside;
}

- (void)sayTheTimesInside:(SeamsTimedCommit *)timed {
    if (!timed->inside) return;
    NSData *resolved = [_timestampsInside resolveCounterRange:timed->timesInside];
    const uint64_t *ticks = resolved.bytes;
    double millisecondsATick = 1e3 / [_device queryTimestampFrequency];
    for (NSUInteger index = 0; ticks && index < timed->inside.count; index++) {
        double milliseconds = index ? ((double)ticks[index] - (double)ticks[index - 1]) * millisecondsATick : 0;
        if (timed->inside[index].count == 0) continue;
        NSMutableString *said = [NSMutableString new];
        for (NSNumber *pipeline in timed->inside[index]) [said appendFormat:@" 0x%llx*%lu", pipeline.unsignedLongLongValue, (unsigned long)[timed->inside[index] countForObject:pipeline]];
        fprintf(stderr, "graphics layer: INSIDE commit %llu piece %zu: %.4f ms,%s\n", timed->commit, timed->pieceOfAStep[index].unsignedLongValue, milliseconds, said.UTF8String);
    }
}

- (SeamsListStatus)encodeCompute:(const SeamsWork *)work into:(id<MTL4CommandBuffer>)commandBuffer upload:(MTLGPUAddress)upload skipped:(size_t *)skipped {
    SeamsHost host = {
        .context = (__bridge void *)self,
        .computePipeline = computePipeline,
        .texture = texture,
        .scratchBuffer = scratchBuffer,
        .buffer = buffer,
        .steps = _steps,
        .accelerationStructure = accelerationStructure,
        .rayTriangles = _rayTriangles,
        .rayTimes = _rayTimes,
        .encoded = _timedInside ? encodedInside : NULL,
    };
    if (_timedInside) [self noteTimeIn:commandBuffer];
    id<MTL4ComputeCommandEncoder> encoder = [commandBuffer computeCommandEncoder];
    [encoder barrierAfterQueueStages:stagesBefore(work->waitsForRayStructures) beforeStages:everyComputeStage visibilityOptions:everyWrite];
    SeamsListUpload bytes = {upload, work->uploadByteCount};
    SeamsListStatus status = graphics_layer_metal4_encode_compute_list(encoder, _computeTable, work->words, work->wordCount, bytes, &host, skipped);
    [_encoderInside ?: encoder endEncoding];
    if (_timedInside && _sinceTheStamp.count) [self noteTimeIn:commandBuffer];
    _encoderInside = nil;
    return status;
}

- (void)encodeUpscale:(const SeamsWork *)work into:(id<MTL4CommandBuffer>)commandBuffer {
    if (!_upscaler) {
        atomic_fetch_add_explicit(&work->results[GRAPHICS_LAYER_UPSCALE_REFUSED_NO_SCALER], 1, memory_order_relaxed);
        return;
    }
    NSError *failed = _queue.firstError;
    if (failed) {
        if (!atomic_fetch_add_explicit(&work->results[GRAPHICS_LAYER_UPSCALE_REFUSED_AFTER_A_FAILED_COMMIT], 1, memory_order_relaxed)) {
            fprintf(stderr, "graphics layer: NO UPSCALE from here on: the GPU reported an error for commit %llu: %s\n",
                    (unsigned long long)_queue.commitOfTheFirstError, failed.localizedDescription.UTF8String);
        }
        return;
    }
    SeamsUpscaleHost host = {(__bridge void *)self, texture};
    SeamsFramesBetweenOfAnUpscale between = {_framesBetween, _framesBetween ? _resultsOfTheFramesBetween : NULL};
    const int turn = [self turnToTimeAnUpscale];
    if (turn >= 0) [commandBuffer writeTimestampIntoHeap:_upscaleTimes atIndex:2 * turn];
    graphics_layer_metal4_encode_upscale(_upscaler, commandBuffer, work->words, work->wordCount, &host, between, work->results);
    if (turn >= 0) [commandBuffer writeTimestampIntoHeap:_upscaleTimes atIndex:2 * turn + 1];
    _upscaleTurn = turn;
}

// The turn whose two stamps the next upscale writes, or -1 where none is asked for. The upscale that had the
// turn before is written down first: its number and the milliseconds between its stamps. That is the time the
// GPU's clock moved from before the upscale to after it: other work of the frame that the GPU runs beside it
// counts too, so it is the most the upscale can have cost.
- (int)turnToTimeAnUpscale {
    static int isAsked = -1;
    if (isAsked < 0) {
        const char *path = getenv("GRAPHICS_LAYER_UPSCALE_TIMES");
        isAsked = path && [_device sizeOfCounterHeapEntry:MTL4CounterHeapTypeTimestamp] == sizeof(uint64_t);
        if (isAsked) {
            MTL4CounterHeapDescriptor *described = [MTL4CounterHeapDescriptor new];
            described.type = MTL4CounterHeapTypeTimestamp;
            described.count = 2 * kUpscalesTimed;
            _upscaleTimes = [_device newCounterHeapWithDescriptor:described error:NULL];
            _upscaleTimesFile = _upscaleTimes ? fopen(path, "w") : NULL;
            isAsked = _upscaleTimesFile != NULL;
            if (isAsked) fprintf(_upscaleTimesFile, "upscale,gpu ms\n");
        }
    }
    if (!isAsked) return -1;
    const int turn = (int)(_upscalesTimed % kUpscalesTimed);
    const uint64_t before = _upscaleCommits[turn];
    if (_upscalesTimed >= kUpscalesTimed && before && _queue.finishedCommit >= before) {
        NSData *resolved = [_upscaleTimes resolveCounterRange:NSMakeRange(2 * turn, 2)];
        if (resolved.length == 2 * sizeof(uint64_t)) {
            const uint64_t *stamps = resolved.bytes;
            const double milliseconds = 1000.0 * (double)(stamps[1] - stamps[0]) / (double)[_device queryTimestampFrequency];
            fprintf(_upscaleTimesFile, "%llu,%.3f\n", (unsigned long long)(_upscalesTimed - kUpscalesTimed), milliseconds);
            if (_upscalesTimed % kUpscalesTimed == 0) fflush(_upscaleTimesFile);
        }
    }
    _upscaleCommits[turn] = 0;
    _upscalesTimed += 1;
    return turn;
}

// Metal makes none of more than GRAPHICS_LAYER_MOST_TIMESTAMPS. Where the driver of macOS 27.3 makes none it writes the
// reason without looking whether anybody asked for it, and nil crashes the process.
- (nullable id<MTL4CounterHeap>)heapOfTimestamps {
    MTL4CounterHeapDescriptor *described = [MTL4CounterHeapDescriptor new];
    described.type = MTL4CounterHeapTypeTimestamp;
    described.count = GRAPHICS_LAYER_MOST_TIMESTAMPS;
    NSError *reason = nil;
    id<MTL4CounterHeap> heap = [_device newCounterHeapWithDescriptor:described error:&reason];
    if (!heap) fprintf(stderr, "graphics layer: no heap for timestamps: %s\n", reason.localizedDescription.UTF8String ?: "no reason given");
    return heap;
}

- (nullable SeamsTimedCommit *)timedCommitOf:(size_t)count {
    if (!_timedCommits) _timedCommits = [NSMutableArray new];
    // Times nobody has asked for would hold the heap for good: where it has no room for this commit and all in it have run, it begins anew.
    if (2 * count > GRAPHICS_LAYER_MOST_TIMESTAMPS - _timestampsTaken && _timedCommits.count && _queue.finishedCommit >= _timedCommits.lastObject->commit)
        [_timedCommits removeAllObjects];
    if (_timedCommits.count >= GRAPHICS_LAYER_MOST_TIMED_COMMITS || [_device sizeOfCounterHeapEntry:MTL4CounterHeapTypeTimestamp] != sizeof(uint64_t)) return nil;
    if (!_timestamps) _timestamps = [self heapOfTimestamps];
    if (_timedCommits.count == 0) _timestampsTaken = _timestampsInsideTaken = 0;
    if (!_timestamps || 2 * count > GRAPHICS_LAYER_MOST_TIMESTAMPS - _timestampsTaken) return nil;
    SeamsTimedCommit *timed = [SeamsTimedCommit new];
    timed->times = NSMakeRange(_timestampsTaken, 2 * count);
    _timestampsTaken = NSMaxRange(timed->times);
    return timed;
}

- (SeamsTimesStatus)timesOfCommit:(uint64_t)commit into:(uint64_t *)times capacity:(size_t)capacity count:(size_t *)count ticksASecond:(uint64_t *)ticksASecond {
    for (NSUInteger index = 0; index < _timedCommits.count; index++) {
        SeamsTimedCommit *timed = _timedCommits[index];
        if (timed->commit != commit) continue;
        if (_queue.finishedCommit < commit) return GRAPHICS_LAYER_TIMES_NOT_RUN_YET;
        [_timedCommits removeObjectAtIndex:index];
        NSData *resolved = [_timestamps resolveCounterRange:timed->times];
        if (timed->times.length > capacity || resolved.length != timed->times.length * sizeof(uint64_t)) return GRAPHICS_LAYER_TIMES_NONE;
        memcpy(times, resolved.bytes, resolved.length);
        [self sayTheTimesInside:timed];
        *count = timed->times.length;
        *ticksASecond = [_device queryTimestampFrequency];
        return GRAPHICS_LAYER_TIMES_GIVEN;
    }
    return GRAPHICS_LAYER_TIMES_NONE;
}

- (SeamsCommitResult)commit:(const SeamsWork *)works count:(size_t)count timed:(bool)isTimed where:(nullable SeamsWhereACommitIs *)where {
    seamsWhereACommitIs = where;
    seamsNoteAPiece(0);
    BOOL isCaptured = NO;
    for (size_t index = 0; index < count && !isCaptured; index++)
        isCaptured = graphics_layer_metal4_capture_a_commit_with(_device, works[index].place);
    SeamsCommitResult result = [self commit:works count:count timed:isTimed];
    if (isCaptured) graphics_layer_metal4_end_a_capture();
    seamsWhereACommitIs = NULL;
    return result;
}

- (SeamsCommitResult)commit:(const SeamsWork *)works count:(size_t)count timed:(bool)isTimed {
    SeamsTimedCommit *timed = isTimed && count ? [self timedCommitOf:count] : nil;
    SeamsCommitResult result = {.status = GRAPHICS_LAYER_LIST_OK};
    SeamsOpenCommandBuffer *open = [_queue openCommandBuffer];
    if (!open) return (SeamsCommitResult){.status = GRAPHICS_LAYER_LIST_PASS_NOT_OPENED};
    if (_handedInAt > 0) open.handedInAt = _handedInAt;
    _upscaleTurn = -1;
    seamsStepsRunIn(_steps, open.commandBuffer);
    for (size_t index = 0; index < count && result.status == GRAPHICS_LAYER_LIST_OK; index++) {
        const SeamsWork *work = &works[index];
        size_t skipped = 0;
        seamsNoteAPiece(index + 1);
        if (timed) [open.commandBuffer writeTimestampIntoHeap:_timestamps atIndex:timed->times.location + 2 * index];
        NSString *kind = work->kind == GRAPHICS_LAYER_WORK_UPSCALE ? @"upscale" : work->kind == GRAPHICS_LAYER_WORK_PASS ? @"pass" : @"dispatches";
        graphics_layer_metal4_name_a_piece(open.commandBuffer, kind, work->place);
        if (work->kind != GRAPHICS_LAYER_WORK_UPSCALE) seamsStepsAreOfTheWorkAt(_steps, [self addressOfThePlaceOf:work]);
        _timedInside = _timesEveryCommand || isTimedInside(work->place) ? timed : nil;
        _pieceInside = index;
        MTLGPUAddress upload = work->uploadByteCount ? [self addressOfUploadBytesOf:work] : 0;
        if (work->uploadByteCount && !upload) result.status = GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY;
        else if (work->kind == GRAPHICS_LAYER_WORK_UPSCALE) [self encodeUpscale:work into:open.commandBuffer];
        else if (work->kind == GRAPHICS_LAYER_WORK_PASS) result.status = [self encodePass:work into:open.commandBuffer upload:upload skipped:&skipped];
        else result.status = [self encodeCompute:work into:open.commandBuffer upload:upload skipped:&skipped];
        graphics_layer_metal4_end_of_a_named_piece(open.commandBuffer);
        if (timed) [open.commandBuffer writeTimestampIntoHeap:_timestamps atIndex:timed->times.location + 2 * index + 1];
        result.skippedCommandCount += skipped;
        result.refusedWork = index;
    }
    if (result.status == GRAPHICS_LAYER_LIST_OK) {
        seamsNoteAPiece(count + 1);
        result.commit = [_queue commit:open];
        if (_upscaleTurn >= 0) _upscaleCommits[_upscaleTurn] = result.commit;
        if (timed) {
            // Its times are read when its own number has run.
            [_queue handOverWhatWaits];
            timed->commit = result.commit;
            [_timedCommits addObject:timed];
        }
    } else {
        [_queue discard:open];
    }
    [_rayTimes theCommandsSinceAreOf:result.status == GRAPHICS_LAYER_LIST_OK ? result.commit : 0 finished:_queue.finishedCommit];
    [self closeBlocksUsedBy:result.commit];
    return result;
}
@end
