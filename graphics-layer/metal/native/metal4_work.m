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
@interface SeamsMeshDraw : NSObject {
  @public
    uint64_t place, pipeline;
    size_t piece;
    // Where the GPU leaves the three numbers, or nothing for a draw that came with its count.
    const uint32_t *threadgroups;
    uint64_t count;
}
@end
@implementation SeamsMeshDraw
@end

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
    // Where the GPU leaves how many mesh threadgroups each draw has, and the blocks that lie in, which no other commit gets.
    NSMutableArray<SeamsMeshDraw *> *meshDraws;
    NSArray<SeamsUploadBlock *> *blocks;
}
@end
@implementation SeamsTimedCommit
@end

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
    // The compute encoder that pieces of dispatches following each other in a commit share, while one is open
    // (`_sharesComputeEncoders`): an encoder a piece cost the processor about 16 microseconds.
    id<MTL4ComputeCommandEncoder> _sharedCompute;
    bool _sharesComputeEncoders;
    // The first entry no commit has; from the first again when none waits.
    NSUInteger _timestampsTaken;
    // The same for the commands inside pieces. One heap for all commits: a process gets no more than 32.
    id<MTL4CounterHeap> _timestampsInside;
    NSUInteger _timestampsInsideTaken;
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
    // Oldest use first.
    NSMutableArray<SeamsUploadBlock *> *_usedBlocks;
    NSMutableArray<SeamsUploadBlock *> *_blocksOfThisCommit;
    // Others like this one, each with tables, steps and blocks of its own, which encode passes on threads of their
    // own while this one encodes the rest; made when first wanted. Nothing in one of them.
    NSArray<SeamsWorkQueue *> *_beside;
    NSArray<dispatch_queue_t> *_threadsBeside;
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
    _usedBlocks = [NSMutableArray new];
    _blocksOfThisCommit = [NSMutableArray new];
    return self;
}

// One that encodes passes beside `main`: the counts of its steps and of its samples are main's.
- (nullable instancetype)initBeside:(SeamsWorkQueue *)main {
    if (!(self = [super init])) return nil;
    id<MTLDevice> device = main->_device;
    _device = device;
    _queue = main->_queue;
    _objects = main->_objects;
    id<MTL4ArgumentTable> vertex = newTable(device, GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_BUFFER_BINDINGS, true);
    id<MTL4ArgumentTable> fragment = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT, false);
    id<MTL4ArgumentTable> mesh = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY, false);
    id<MTL4ArgumentTable> object = newTable(device, GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY, false);
    __unsafe_unretained SeamsWorkQueue *works = self;
    _steps = [[SeamsPassSteps alloc] initBeside:main->_steps
                                         device:device
                                 memoryForSteps:^(size_t byteCount) {
                                     return [works roomFor:byteCount];
                                 }];
    _sampleCounts = main->_sampleCounts;
    if (!vertex || !fragment || !mesh || !object || !_steps) return nil;
    _stageTables = @[ vertex, fragment, mesh, object ];
    _hasDepthBoundsTest = main->_hasDepthBoundsTest;
    _hasMeshDrawsByABuffer = main->_hasMeshDrawsByABuffer;
    _usedBlocks = [NSMutableArray new];
    _blocksOfThisCommit = [NSMutableArray new];
    return self;
}

// `GRAPHICS_LAYER_ENCODERS_BESIDE=<count>`; none where nothing is said: tried on 29 Dec, slower by about 1 ms a frame, the fast cores being full.
- (NSArray<SeamsWorkQueue *> *)beside {
    if (_beside) return _beside;
    const char *asked = getenv("GRAPHICS_LAYER_ENCODERS_BESIDE");
    long count = asked ? strtol(asked, NULL, 10) : 0;
    NSMutableArray<SeamsWorkQueue *> *beside = [NSMutableArray new];
    NSMutableArray<dispatch_queue_t> *threads = [NSMutableArray new];
    for (long index = 0; index < count && index < 8; index++) {
        SeamsWorkQueue *one = [[SeamsWorkQueue alloc] initBeside:self];
        if (!one) break;
        [beside addObject:one];
        [threads addObject:dispatch_queue_create("seams encodes a pass", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL_WITH_AUTORELEASE_POOL, QOS_CLASS_USER_INTERACTIVE, 0))];
    }
    _beside = beside;
    _threadsBeside = threads;
    return _beside;
}

- (nullable SeamsUploadBlock *)blockWithRoomFor:(size_t)byteCount {
    SeamsUploadBlock *current = _blocksOfThisCommit.lastObject;
    if (current && current->buffer.length - current->usedByteCount >= byteCount) return current;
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
        block->lastCommit = commit;
        if (block->buffer.length > UPLOAD_BLOCK_BYTE_COUNT) [_queue giveBack:block->buffer];
        else [_usedBlocks addObject:block];
    }
    [_blocksOfThisCommit removeAllObjects];
}

static id<MTLBuffer> scratchBuffer(void *context, size_t byteCount) {
    SeamsWorkQueue *works = (__bridge SeamsWorkQueue *)context;
    id<MTLBuffer> scratch = [works->_device newBufferWithLength:byteCount options:MTLResourceStorageModePrivate];
    if (!scratch) return nil;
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

// `GRAPHICS_LAYER_COUNT_MESH_THREADGROUPS`: a timed commit says how many each pipeline of a pass drew.
static bool areMeshThreadgroupsCounted(void) {
    static bool asked;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        asked = getenv("GRAPHICS_LAYER_COUNT_MESH_THREADGROUPS") != NULL;
    });
    return asked;
}

- (void)noteMeshDrawsOf:(const SeamsWork *)work piece:(size_t)piece upload:(MTLGPUAddress)upload for:(SeamsTimedCommit *)timed {
    const uint8_t *bytes = NULL;
    for (SeamsUploadBlock *block in _blocksOfThisCommit)
        if (upload >= block->buffer.gpuAddress && upload < block->buffer.gpuAddress + block->buffer.length)
            bytes = (const uint8_t *)block->buffer.contents + (upload - block->buffer.gpuAddress);
    if (!bytes) return;
    if (!timed->meshDraws) timed->meshDraws = [NSMutableArray new];
    SeamsReader reader;
    SeamsCommand command;
    uint64_t pipeline = 0;
    for (seamsOpenList(work->words, work->wordCount, &reader); !seamsAtEnd(&reader);) {
        seamsNextCommand(&reader, &command);
        if (command.kind == GRAPHICS_LAYER_COMMAND_SET_RENDER_PIPELINE) pipeline = command.operands[0];
        bool isOfAStep = command.kind == GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP;
        if (!isOfAStep && command.kind != GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS) continue;
        SeamsMeshDraw *draw = [SeamsMeshDraw new];
        draw->place = work->place;
        draw->pipeline = pipeline;
        draw->piece = piece;
        if (isOfAStep) {
            draw->threadgroups = (const uint32_t *)(bytes + command.operands[0]);
        } else {
            MTLSize size = seamsSizeOf(command.operands);
            draw->count = (uint64_t)size.width * size.height * size.depth;
        }
        [timed->meshDraws addObject:draw];
    }
}

- (void)sayTheMeshDrawsOf:(SeamsTimedCommit *)timed {
    NSMutableString *said = [NSMutableString new];
    for (NSUInteger index = 0; index < timed->meshDraws.count; index++) {
        SeamsMeshDraw *draw = timed->meshDraws[index];
        const uint32_t *counts = draw->threadgroups;
        [said appendFormat:@" 0x%llx:%llu", draw->pipeline, counts ? (uint64_t)counts[0] * counts[1] * counts[2] : draw->count];
        if (index + 1 < timed->meshDraws.count && timed->meshDraws[index + 1]->piece == draw->piece) continue;
        fprintf(stderr, "graphics layer: MESH commit %llu place 0x%llx:%s\n", timed->commit, draw->place, said.UTF8String);
        [said setString:@""];
    }
    for (SeamsUploadBlock *block in timed->blocks) [_queue giveBack:block->buffer];
    timed->meshDraws = nil;
    timed->blocks = nil;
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
        .encoded = _timedInside ? encodedInside : NULL,
    };
    if (_timedInside) [self noteTimeIn:commandBuffer];
    bool shares = _sharesComputeEncoders && !_timedInside;
    id<MTL4ComputeCommandEncoder> encoder = shares ? _sharedCompute : nil;
    if (encoder) {
        // What the pieces before it in this encoder did, as the barrier of a new encoder says it of the queue.
        MTLStages before = work->waitsForRayStructures ? everyComputeStage : everyComputeStage & ~MTLStageAccelerationStructure;
        [encoder barrierAfterEncoderStages:before beforeEncoderStages:everyComputeStage visibilityOptions:everyWrite];
    } else {
        encoder = [commandBuffer computeCommandEncoder];
    }
    [encoder barrierAfterQueueStages:stagesBefore(work->waitsForRayStructures) beforeStages:everyComputeStage visibilityOptions:everyWrite];
    SeamsListUpload bytes = {upload, work->uploadByteCount};
    SeamsListStatus status = graphics_layer_metal4_encode_compute_list(encoder, _computeTable, work->words, work->wordCount, bytes, &host, skipped);
    if (shares) {
        _sharedCompute = encoder;
        return status;
    }
    [_encoderInside ?: encoder endEncoding];
    if (_timedInside && _sinceTheStamp.count) [self noteTimeIn:commandBuffer];
    _encoderInside = nil;
    return status;
}

- (void)endTheSharedCompute {
    [_sharedCompute endEncoding];
    _sharedCompute = nil;
}

- (void)encodeUpscale:(const SeamsWork *)work into:(id<MTL4CommandBuffer>)commandBuffer {
    if (!_upscaler) {
        atomic_fetch_add_explicit(&work->results[GRAPHICS_LAYER_UPSCALE_REFUSED_NO_SCALER], 1, memory_order_relaxed);
        return;
    }
    SeamsUpscaleHost host = {(__bridge void *)self, texture};
    SeamsFramesBetweenOfAnUpscale between = {_framesBetween, _framesBetween ? _resultsOfTheFramesBetween : NULL};
    graphics_layer_metal4_encode_upscale(_upscaler, commandBuffer, work->words, work->wordCount, &host, between, work->results);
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

- (void)forgetTheTimedCommits {
    for (SeamsTimedCommit *timed in _timedCommits)
        for (SeamsUploadBlock *block in timed->blocks) [_queue giveBack:block->buffer];
    [_timedCommits removeAllObjects];
}

- (nullable SeamsTimedCommit *)timedCommitOf:(size_t)count {
    if (!_timedCommits) _timedCommits = [NSMutableArray new];
    // Times nobody has asked for would hold the heap for good: where it has no room for this commit and all in it have run, it begins anew.
    if (2 * count > GRAPHICS_LAYER_MOST_TIMESTAMPS - _timestampsTaken && _timedCommits.count && _queue.finishedCommit >= _timedCommits.lastObject->commit)
        [self forgetTheTimedCommits];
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
        [self sayTheMeshDrawsOf:timed];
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

// One piece that is not timed, into a command buffer that is open: as the pieces of `commit:count:timed:` are encoded.
- (SeamsListStatus)encode:(const SeamsWork *)work into:(id<MTL4CommandBuffer>)commandBuffer skipped:(size_t *)skipped {
    NSString *kind = work->kind == GRAPHICS_LAYER_WORK_UPSCALE ? @"upscale" : work->kind == GRAPHICS_LAYER_WORK_PASS ? @"pass" : @"dispatches";
    graphics_layer_metal4_name_a_piece(commandBuffer, kind, work->place);
    if (work->kind != GRAPHICS_LAYER_WORK_UPSCALE) seamsStepsAreOfTheWorkAt(_steps, [self addressOfThePlaceOf:work]);
    _timedInside = nil;
    SeamsListStatus status = GRAPHICS_LAYER_LIST_OK;
    MTLGPUAddress upload = work->uploadByteCount ? [self addressOfUploadBytesOf:work] : 0;
    if (work->uploadByteCount && !upload) status = GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY;
    else if (work->kind == GRAPHICS_LAYER_WORK_UPSCALE) [self encodeUpscale:work into:commandBuffer];
    else if (work->kind == GRAPHICS_LAYER_WORK_PASS) status = [self encodePass:work into:commandBuffer upload:upload skipped:skipped];
    else status = [self encodeCompute:work into:commandBuffer upload:upload skipped:skipped];
    graphics_layer_metal4_end_of_a_named_piece(commandBuffer);
    return status;
}

// A run of pieces that one of us encodes into a command buffer of its own.
typedef struct SeamsPart {
    size_t first, count;
    // Which of `_beside`, or -1 for this one.
    long by;
    SeamsListStatus status;
    size_t refused, skipped;
} SeamsPart;

enum { MOST_PARTS = 48, WORDS_WORTH_A_THREAD = 2048 };

// The same commit as `commit:count:timed:` makes of pieces that are not timed, with the passes encoded on other threads
// while this one encodes the rest: every part into a command buffer of its own, and all committed in the order of
// the pieces. No commit is made, and `result` not touched, where that is not worth it or does not fit.
- (bool)commitInParts:(const SeamsWork *)works count:(size_t)count result:(SeamsCommitResult *)result {
    if (seamsWayOfTheTrial == 2 || count < 2) return false;
    size_t passWords = 0, passCount = 0;
    for (size_t index = 0; index < count; index++)
        if (works[index].kind == GRAPHICS_LAYER_WORK_PASS) passWords += works[index].wordCount, passCount += 1;
    if (passCount < 2 || passWords < 2 * WORDS_WORTH_A_THREAD) return false;
    NSArray<SeamsWorkQueue *> *beside = [self beside];
    if (!beside.count) return false;
    // Passes that follow each other are shared out by their words; what is not a pass stays here.
    size_t wordsOfAPart = MAX(passWords / (beside.count + 1), (size_t)WORDS_WORTH_A_THREAD);
    SeamsPart parts[MOST_PARTS];
    size_t partCount = 0, wordsInThePart = 0;
    long next = 0;
    for (size_t index = 0; index < count; index++) {
        bool isPass = works[index].kind == GRAPHICS_LAYER_WORK_PASS;
        SeamsPart *last = partCount ? &parts[partCount - 1] : NULL;
        bool goesOn = last && (last->by >= 0) == isPass && (!isPass || wordsInThePart < wordsOfAPart);
        if (!goesOn) {
            if (partCount == MOST_PARTS) return false;
            parts[partCount++] = (SeamsPart){.first = index, .by = isPass ? next++ % (long)beside.count : -1, .status = GRAPHICS_LAYER_LIST_OK};
            last = &parts[partCount - 1];
            wordsInThePart = 0;
        }
        last->count += 1;
        wordsInThePart += works[index].wordCount;
    }
    NSMutableArray<SeamsOpenCommandBuffer *> *opens = [NSMutableArray new];
    for (size_t index = 0; index < partCount; index++) {
        SeamsOpenCommandBuffer *open = [_queue openCommandBuffer];
        if (!open) {
            for (SeamsOpenCommandBuffer *opened in opens) [_queue discard:opened];
            return false;
        }
        if (_handedInAt > 0) open.handedInAt = _handedInAt;
        [opens addObject:open];
    }
    SeamsPart *const all = parts;
    dispatch_group_t others = dispatch_group_create();
    void (^encodePart)(size_t) = ^(size_t index) {
        SeamsPart *part = &all[index];
        SeamsWorkQueue *one = part->by < 0 ? self : beside[part->by];
        id<MTL4CommandBuffer> commandBuffer = opens[index].commandBuffer;
        seamsStepsRunIn(one->_steps, commandBuffer);
        for (size_t piece = part->first; piece < part->first + part->count && part->status == GRAPHICS_LAYER_LIST_OK; piece++) {
            size_t skipped = 0;
            part->status = [one encode:&works[piece] into:commandBuffer skipped:&skipped];
            part->skipped += skipped;
            part->refused = piece;
        }
    };
    for (size_t index = 0; index < partCount; index++)
        if (parts[index].by >= 0) dispatch_group_async(others, _threadsBeside[parts[index].by], ^{ encodePart(index); });
    for (size_t index = 0; index < partCount; index++)
        if (parts[index].by < 0) encodePart(index);
    dispatch_group_wait(others, DISPATCH_TIME_FOREVER);
    *result = (SeamsCommitResult){.status = GRAPHICS_LAYER_LIST_OK};
    for (size_t index = 0; index < partCount; index++) {
        result->skippedCommandCount += parts[index].skipped;
        result->refusedWork = parts[index].refused;
        if (parts[index].status != GRAPHICS_LAYER_LIST_OK) {
            result->status = parts[index].status;
            break;
        }
    }
    if (result->status == GRAPHICS_LAYER_LIST_OK) {
        result->commit = [_queue commitInTheirOrder:opens];
    } else {
        for (SeamsOpenCommandBuffer *open in opens) [_queue discard:open];
    }
    [self closeBlocksUsedBy:result->commit];
    for (SeamsWorkQueue *one in beside) [one closeBlocksUsedBy:result->commit];
    return true;
}

// Where the time of encoding goes (a count of 29 Dec, said every 4,096 commits): nanoseconds by part.
enum { T_OPEN, T_UPLOAD, T_PASS, T_COMPUTE, T_UPSCALE, T_COMMIT, T_CLOSE, T_PARTS };
static uint64_t seamsTimeOf[T_PARTS], seamsWordsOf[T_PARTS], seamsPiecesOf[T_PARTS], seamsCommitsTimed;
static inline uint64_t seamsNow(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }

- (SeamsCommitResult)commit:(const SeamsWork *)works count:(size_t)count timed:(bool)isTimed {
    SeamsCommitResult inParts;
    if (!isTimed && !_timesEveryCommand && [self commitInParts:works count:count result:&inParts]) return inParts;
    SeamsTimedCommit *timed = isTimed && count ? [self timedCommitOf:count] : nil;
    SeamsCommitResult result = {.status = GRAPHICS_LAYER_LIST_OK};
    uint64_t at = seamsNow(), then;
    SeamsOpenCommandBuffer *open = [_queue openCommandBuffer];
    if (!open) return (SeamsCommitResult){.status = GRAPHICS_LAYER_LIST_PASS_NOT_OPENED};
    if (_handedInAt > 0) open.handedInAt = _handedInAt;
    seamsStepsRunIn(_steps, open.commandBuffer);
    then = seamsNow(), seamsTimeOf[T_OPEN] += then - at, at = then;
    static int capturing = -1;
    if (capturing < 0) capturing = getenv("GRAPHICS_LAYER_METAL_CAPTURE") != NULL;
    // Only in way 2 of a trial: tried on 29 Dec (`shared-1`), 90 encoders a frame fewer and no time won (-0.38 +- 0.41 ms).
    _sharesComputeEncoders = !timed && !_timesEveryCommand && !capturing && seamsSaves(1);
    for (size_t index = 0; index < count && result.status == GRAPHICS_LAYER_LIST_OK; index++) {
        const SeamsWork *work = &works[index];
        size_t skipped = 0;
        if (work->kind != GRAPHICS_LAYER_WORK_COMPUTE) [self endTheSharedCompute];
        seamsNoteAPiece(index + 1);
        if (timed) [open.commandBuffer writeTimestampIntoHeap:_timestamps atIndex:timed->times.location + 2 * index];
        NSString *kind = work->kind == GRAPHICS_LAYER_WORK_UPSCALE ? @"upscale" : work->kind == GRAPHICS_LAYER_WORK_PASS ? @"pass" : @"dispatches";
        graphics_layer_metal4_name_a_piece(open.commandBuffer, kind, work->place);
        if (work->kind != GRAPHICS_LAYER_WORK_UPSCALE) seamsStepsAreOfTheWorkAt(_steps, [self addressOfThePlaceOf:work]);
        _timedInside = _timesEveryCommand || isTimedInside(work->place) ? timed : nil;
        _pieceInside = index;
        MTLGPUAddress upload = work->uploadByteCount ? [self addressOfUploadBytesOf:work] : 0;
        then = seamsNow(), seamsTimeOf[T_UPLOAD] += then - at, at = then;
        seamsWordsOf[T_UPLOAD] += work->uploadByteCount;
        if (work->uploadByteCount && !upload) result.status = GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY;
        else if (work->kind == GRAPHICS_LAYER_WORK_UPSCALE) [self encodeUpscale:work into:open.commandBuffer];
        else if (work->kind == GRAPHICS_LAYER_WORK_PASS) result.status = [self encodePass:work into:open.commandBuffer upload:upload skipped:&skipped];
        else result.status = [self encodeCompute:work into:open.commandBuffer upload:upload skipped:&skipped];
        graphics_layer_metal4_end_of_a_named_piece(open.commandBuffer);
        int part = work->kind == GRAPHICS_LAYER_WORK_UPSCALE ? T_UPSCALE : work->kind == GRAPHICS_LAYER_WORK_PASS ? T_PASS : T_COMPUTE;
        then = seamsNow(), seamsTimeOf[part] += then - at, at = then;
        seamsWordsOf[part] += work->wordCount, seamsPiecesOf[part] += 1;
        if (timed && work->kind == GRAPHICS_LAYER_WORK_PASS && areMeshThreadgroupsCounted()) [self noteMeshDrawsOf:work piece:index upload:upload for:timed];
        if (timed) [open.commandBuffer writeTimestampIntoHeap:_timestamps atIndex:timed->times.location + 2 * index + 1];
        result.skippedCommandCount += skipped;
        result.refusedWork = index;
    }
    [self endTheSharedCompute];
    _sharesComputeEncoders = false;
    if (result.status == GRAPHICS_LAYER_LIST_OK) {
        seamsNoteAPiece(count + 1);
        result.commit = [_queue commit:open];
        if (timed) {
            timed->commit = result.commit;
            [_timedCommits addObject:timed];
            if (timed->meshDraws) {
                timed->blocks = [_blocksOfThisCommit copy];
                [_blocksOfThisCommit removeAllObjects];
            }
        }
    } else {
        [_queue discard:open];
    }
    then = seamsNow(), seamsTimeOf[T_COMMIT] += then - at, at = then;
    [self closeBlocksUsedBy:result.commit];
    seamsTimeOf[T_CLOSE] += seamsNow() - at;
    if (++seamsCommitsTimed % 4096 == 0)
        fprintf(stderr,
                "graphics layer: of %llu commits, ms: opening %llu, upload bytes %llu (%llu MiB), passes %llu (%llu pieces, %llu k words), compute %llu (%llu pieces, %llu k words), upscale %llu, committing %llu, closing %llu\n",
                seamsCommitsTimed, seamsTimeOf[T_OPEN] / 1000000, seamsTimeOf[T_UPLOAD] / 1000000, seamsWordsOf[T_UPLOAD] >> 20, seamsTimeOf[T_PASS] / 1000000,
                seamsPiecesOf[T_PASS], seamsWordsOf[T_PASS] / 1000, seamsTimeOf[T_COMPUTE] / 1000000, seamsPiecesOf[T_COMPUTE], seamsWordsOf[T_COMPUTE] / 1000,
                seamsTimeOf[T_UPSCALE] / 1000000, seamsTimeOf[T_COMMIT] / 1000000, seamsTimeOf[T_CLOSE] / 1000000);
    if (seamsCommitsTimed % 4096 == 0) {
        extern uint64_t seamsCommitTimeOf[5], seamsResidencyCommits;
        fprintf(stderr, "graphics layer: of committing, ms: ending the buffers %llu, letting go %llu, residency %llu (%llu times), Metal's commit %llu, the event %llu\n",
                seamsCommitTimeOf[0] / 1000000, seamsCommitTimeOf[1] / 1000000, seamsCommitTimeOf[2] / 1000000, seamsResidencyCommits, seamsCommitTimeOf[3] / 1000000,
                seamsCommitTimeOf[4] / 1000000);
        extern uint64_t seamsResidentCount[2][5], seamsResidentBytes[2][5], seamsResidencyChanges[4];
        for (int leaves = 0; leaves < 2; leaves++)
            fprintf(stderr, "graphics layer: %s the residency set: heaps %llu (%llu MiB), buffers %llu (%llu MiB), textures %llu (%llu MiB), ray structures %llu (%llu MiB), other %llu\n",
                    leaves ? "left" : "entered", seamsResidentCount[leaves][0], seamsResidentBytes[leaves][0] >> 20, seamsResidentCount[leaves][1],
                    seamsResidentBytes[leaves][1] >> 20, seamsResidentCount[leaves][2], seamsResidentBytes[leaves][2] >> 20, seamsResidentCount[leaves][3],
                    seamsResidentBytes[leaves][3] >> 20, seamsResidentCount[leaves][4]);
        fprintf(stderr, "graphics layer: residency commits that only added %llu, only removed %llu, both %llu; looks with nothing new %llu\n", seamsResidencyChanges[0],
                seamsResidencyChanges[1], seamsResidencyChanges[2], seamsResidencyChanges[3]);
    }
    return result;
}
@end
