#import "test_host_queue.h"
#import "metal4_queue.h"
#import <stdatomic.h>

enum { WORDS_OF_A_BLOCK = 64, MOST_COMMITS = 512, MOST_MAPPINGS = 1 << 16 };

SeamsTestQueueRun graphics_layer_test_queue_runs_in_order(uint32_t commitCount, uint32_t timeoutMilliseconds) {
    SeamsTestQueueRun run = {0};
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    SeamsQueue *queue = [[SeamsQueue alloc] initWithDevice:device];
    size_t blockByteCount = WORDS_OF_A_BLOCK * sizeof(uint32_t);
    if (!queue || commitCount == 0 || commitCount > MOST_COMMITS) return run;
    id<MTLBuffer> source = [device newBufferWithLength:blockByteCount options:MTLResourceStorageModeShared];
    id<MTLBuffer> blocks = [device newBufferWithLength:blockByteCount * commitCount options:MTLResourceStorageModeShared];
    if (!source || !blocks) return run;
    for (uint32_t word = 0; word < WORDS_OF_A_BLOCK; word++) ((uint32_t *)source.contents)[word] = 0x5ea30000 + word;
    memset(blocks.contents, 0, blocks.length);
    [queue makeResident:source];
    [queue makeResident:blocks];

    for (uint32_t index = 0; index < commitCount; index++) {
        SeamsOpenCommandBuffer *open = [queue openCommandBuffer];
        if (!open) return run;
        id<MTL4ComputeCommandEncoder> encoder = [open.commandBuffer computeCommandEncoder];
        [encoder barrierAfterQueueStages:MTLStageBlit
                            beforeStages:MTLStageBlit
                       visibilityOptions:MTL4VisibilityOptionDevice];
        [encoder copyFromBuffer:index ? blocks : source
                   sourceOffset:index ? blockByteCount * (index - 1) : 0
                       toBuffer:blocks
              destinationOffset:blockByteCount * index
                           size:blockByteCount];
        [encoder endEncoding];
        if (index == 0) {
            [queue giveBack:source];
            source = nil;
        }
        run.lastCommit = [queue commit:open];
    }
    run.made = true;
    run.finishedInTime = [queue waitForCommit:run.lastCommit milliseconds:timeoutMilliseconds];
    if (!run.finishedInTime) return run;
    run.gpuReportedAnError = queue.firstError != nil;
    const uint32_t *last = (const uint32_t *)((const uint8_t *)blocks.contents + blockByteCount * (commitCount - 1));
    for (uint32_t word = 0; word < WORDS_OF_A_BLOCK; word++) run.wrongWords += last[word] != 0x5ea30000 + word;
    return run;
}

bool graphics_layer_test_queue_takes_allocations_while_it_maps(uint32_t mappingCount) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    SeamsQueue *queue = [[SeamsQueue alloc] initWithDevice:device];
    id<MTLBuffer> allocation = [device newBufferWithLength:WORDS_OF_A_BLOCK * sizeof(uint32_t) options:MTLResourceStorageModeShared];
    if (!queue || !allocation || mappingCount > MOST_MAPPINGS) return false;
    __block atomic_bool isDone = false;
    dispatch_group_t others = dispatch_group_create();
    dispatch_group_async(others, dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        // A few at once, then a pause in which the list is taken and is empty again.
        while (!atomic_load(&isDone)) {
            for (uint32_t index = 0; index < 8; index++) [queue makeResident:allocation];
            for (uint32_t turn = 0; turn < 2048; turn++) atomic_load(&isDone);
        }
    });
    bool isMapped = true;
    for (uint32_t index = 0; index < mappingCount; index++) isMapped &= [queue mapPages:^bool(id<MTL4CommandQueue> mapping) { return mapping != nil; }];
    atomic_store(&isDone, true);
    dispatch_group_wait(others, DISPATCH_TIME_FOREVER);
    return isMapped;
}
