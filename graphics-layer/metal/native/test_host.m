#import "test_host_state.h"

@implementation SeamsTestHostState
@end

SeamsTestHostState *seamsTestStateOf(SeamsTestHost *host) { return (__bridge SeamsTestHostState *)(void *)host; }

SeamsTestHost *graphics_layer_test_host_create(uint64_t memoryCapByteCount) {
    SeamsTestHostState *state = [SeamsTestHostState new];
    state.device = MTLCreateSystemDefaultDevice();
    state.queue = [state.device newMTL4CommandQueueWithDescriptor:[MTL4CommandQueueDescriptor new] error:nil];
    if (!state.queue) return NULL;
    state.allocator = [state.device newCommandAllocator];
    state.commandBuffer = [state.device newCommandBuffer];
    MTL4ArgumentTableDescriptor *tableDescriptor = [MTL4ArgumentTableDescriptor new];
    tableDescriptor.maxBufferBindCount = GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT;
    state.argumentTable = [state.device newArgumentTableWithDescriptor:tableDescriptor error:nil];
    state.residencySet = [state.device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    state.listUpload = [state.device newBufferWithLength:GRAPHICS_LAYER_TEST_LIST_UPLOAD_CAPACITY_BYTE_COUNT
                                                 options:MTLResourceStorageModeShared];
    if (!state.allocator || !state.commandBuffer || !state.argumentTable || !state.residencySet || !state.listUpload) return NULL;
    [state.residencySet addAllocation:state.listUpload];
    [state.residencySet commit];
    [state.queue addResidencySet:state.residencySet];
    state.finished = [state.device newSharedEvent];
    state.buffers = [NSMutableArray new];
    state.pipelines = [NSMutableArray new];
    state.memoryCapByteCount = memoryCapByteCount;
    if (!seamsTestMakePassState(state)) return NULL;
    return (SeamsTestHost *)CFBridgingRetain(state);
}

void graphics_layer_test_host_destroy(SeamsTestHost *host) {
    if (host) CFBridgingRelease(host);
}

bool seamsTestTakeMemory(SeamsTestHostState *state, uint64_t byteCount) {
    if (byteCount == 0 || byteCount > state.memoryCapByteCount - state.memoryByteCount) return false;
    state.memoryByteCount += byteCount;
    return true;
}

bool graphics_layer_test_host_buffer(SeamsTestHost *host, uint64_t byteCount, void **contents, uint64_t *gpuAddress) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    if (!seamsTestTakeMemory(state, byteCount)) return false;
    id<MTLBuffer> buffer = [state.device newBufferWithLength:byteCount options:MTLResourceStorageModeShared];
    if (!buffer) return false;
    [state.buffers addObject:buffer];
    [state.residencySet addAllocation:buffer];
    [state.residencySet commit];
    *contents = buffer.contents;
    *gpuAddress = buffer.gpuAddress;
    return true;
}

uint64_t graphics_layer_test_host_handle_of_the_newest_buffer(SeamsTestHost *host) {
    return seamsTestStateOf(host).buffers.count;
}

void seamsTestCopyMessage(NSError *problem, char *error, size_t errorCapacity) {
    if (errorCapacity) strlcpy(error, problem.localizedDescription.UTF8String ?: "no message", errorCapacity);
}

uint64_t graphics_layer_test_host_pipeline(SeamsTestHost *host, const char *source, const char *functionName, char *error,
                                  size_t errorCapacity) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    NSError *problem = nil;
    id<MTLLibrary> library = [state.device newLibraryWithSource:@(source) options:nil error:&problem];
    id<MTLFunction> function = [library newFunctionWithName:@(functionName)];
    id<MTLComputePipelineState> pipeline =
        function ? [state.device newComputePipelineStateWithFunction:function error:&problem] : nil;
    if (!pipeline) {
        seamsTestCopyMessage(problem, error, errorCapacity);
        return 0;
    }
    [state.pipelines addObject:pipeline];
    return state.pipelines.count;
}

static id<MTLComputePipelineState> computePipeline(void *context, uint64_t handle) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    if (handle == 0 || handle > state.pipelines.count) return nil;
    return state.pipelines[handle - 1];
}
bool seamsTestPlaceListUpload(SeamsTestHostState *state, SeamsTestList list, size_t offset, SeamsTestRun *run,
                              SeamsListUpload *upload) {
    if (offset > GRAPHICS_LAYER_TEST_LIST_UPLOAD_CAPACITY_BYTE_COUNT || list.uploadByteCount > GRAPHICS_LAYER_TEST_LIST_UPLOAD_CAPACITY_BYTE_COUNT - offset) {
        run->listUploadDidNotFit = true;
        return false;
    }
    if (list.uploadByteCount) memcpy((uint8_t *)state.listUpload.contents + offset, list.uploadBytes, list.uploadByteCount);
    *upload = (SeamsListUpload){state.listUpload.gpuAddress + offset, list.uploadByteCount};
    return true;
}

static id<MTLTexture> textureOfAHandle(void *context, uint64_t handle) {
    return seamsTestTexture((__bridge SeamsTestHostState *)context, handle);
}

// One buffer, made larger when more is asked than it holds; nothing above the cap.
static id<MTLBuffer> scratchBuffer(void *context, size_t byteCount) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    if (byteCount > GRAPHICS_LAYER_TEST_COPY_SCRATCH_MOST_BYTE_COUNT) return nil;
    if (state.scratchOfCopies.length < byteCount) {
        if (state.scratchOfCopies) [state.residencySet removeAllocation:state.scratchOfCopies];
        state.scratchOfCopies = [state.device newBufferWithLength:byteCount options:MTLResourceStorageModePrivate];
        if (state.scratchOfCopies) [state.residencySet addAllocation:state.scratchOfCopies];
        [state.residencySet commit];
    }
    return state.scratchOfCopies;
}

// A buffer of `graphics_layer_test_host_buffer`: its handle is its place among them plus one.
static id<MTLBuffer> bufferOfAHandle(void *context, uint64_t handle) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    return handle == 0 || handle > state.buffers.count ? nil : state.buffers[handle - 1];
}

SeamsHost seamsTestComputeHost(SeamsTestHostState *state) {
    return (SeamsHost){(__bridge void *)state, computePipeline, textureOfAHandle, scratchBuffer, bufferOfAHandle, state.passSteps,
                       seamsTestRayStructure, seamsTestRayTriangles(state), NULL, NULL};
}

void seamsTestCommitAndWait(SeamsTestHostState *state, uint32_t timeoutMilliseconds, SeamsTestRun *run) {
    dispatch_semaphore_t feedbackCame = dispatch_semaphore_create(0);
    __block bool gpuReportedAnError = false;
    MTL4CommitOptions *options = [MTL4CommitOptions new];
    [options addFeedbackHandler:^(id<MTL4CommitFeedback> feedback) {
        gpuReportedAnError = feedback.error != nil;
        dispatch_semaphore_signal(feedbackCame);
    }];
    id<MTL4CommandBuffer> commandBuffer = state.commandBuffer;
    [state.queue commit:&commandBuffer count:1 options:options];
    state.finishedValue += 1;
    [state.queue signalEvent:state.finished value:state.finishedValue];
    run->sentToTheGpu = true;

    // The allocator may only be reset once the GPU is done; after a run that did not finish the
    // host is not used again.
    dispatch_time_t deadline = dispatch_time(DISPATCH_TIME_NOW, (int64_t)timeoutMilliseconds * NSEC_PER_MSEC);
    run->finishedInTime = [state.finished waitUntilSignaledValue:state.finishedValue timeoutMS:timeoutMilliseconds] &&
                          dispatch_semaphore_wait(feedbackCame, deadline) == 0;
    if (run->finishedInTime) {
        run->gpuReportedAnError = gpuReportedAnError;
        [state.allocator reset];
    }
}

SeamsTestRun graphics_layer_test_host_run_compute_list(SeamsTestHost *host, SeamsTestList list, uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    SeamsListUpload upload;
    if (!seamsTestPlaceListUpload(state, list, 0, &run, &upload)) return run;
    SeamsHost encoderHost = seamsTestComputeHost(state);

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    seamsStepsRunIn(state.passSteps, state.commandBuffer);
    id<MTL4ComputeCommandEncoder> encoder = [state.commandBuffer computeCommandEncoder];
    size_t skippedDispatchCount;
    run.listStatus = graphics_layer_metal4_encode_compute_list(encoder, state.argumentTable, list.words, list.wordCount, upload, &encoderHost,
                                                      &skippedDispatchCount);
    run.skippedCount = (uint32_t)skippedDispatchCount;
    [encoder endEncoding];
    [state.commandBuffer endCommandBuffer];
    if (run.listStatus != GRAPHICS_LAYER_LIST_OK) {
        [state.allocator reset];
        return run;
    }
    seamsTestCommitAndWait(state, timeoutMilliseconds, &run);
    return run;
}

SeamsTestBoundedRecords graphics_layer_test_host_bounded_records(SeamsTestHost *host) {
    SeamsPassSteps *steps = seamsTestStateOf(host).passSteps;
    return (SeamsTestBoundedRecords){steps.recordsOverTheBoundCount, steps.recordsBeyondTheBudgetCount, steps.mostThreadsOfARecord,
                                     steps.mostThreadsOfAList};
}
