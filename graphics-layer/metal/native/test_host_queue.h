#pragma once
#include <stdbool.h>
#include <stdint.h>

typedef struct SeamsTestQueueRun {
    bool made;
    bool finishedInTime;
    bool gpuReportedAnError;
    uint32_t wrongWords;
    uint64_t lastCommit;
} SeamsTestQueueRun;

// `commitCount` lists of one small copy each: every list copies the block the list before it
// wrote, so one list out of order or without its barrier leaves a wrong word. The source of the
// first copy is given back as soon as it is recorded.
SeamsTestQueueRun graphics_layer_test_queue_runs_in_order(uint32_t commitCount, uint32_t timeoutMilliseconds);

// One thread hands over allocations while this one takes them, `mappingCount` times, as a mapping of pages does.
bool graphics_layer_test_queue_takes_allocations_while_it_maps(uint32_t mappingCount);
