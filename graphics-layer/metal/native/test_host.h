// A host for the tests: its own device, one Metal 4 queue, and pipelines made from source.
// Every run is short and bounded: memory is capped, a run that does not finish in time is
// reported and nothing more is sent to the GPU.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct SeamsTestHost SeamsTestHost;

// A recorded list as it crosses: its words and its own upload bytes.
typedef struct SeamsTestList {
    const uint64_t *words;
    size_t wordCount;
    const uint8_t *uploadBytes;
    size_t uploadByteCount;
} SeamsTestList;

// How many upload bytes of a list the host has room for.
enum { GRAPHICS_LAYER_TEST_LIST_UPLOAD_CAPACITY_BYTE_COUNT = 64 << 10 };
// The most scratch the host gives the copies of a list that go through bytes.
enum { GRAPHICS_LAYER_TEST_COPY_SCRATCH_MOST_BYTE_COUNT = 1 << 20 };

typedef struct SeamsTestRun {
    // The list's upload bytes were more than the host has room for; nothing was encoded.
    bool listUploadDidNotFit;
    uint32_t listStatus; // SeamsListStatus of the list; anything but 0 means nothing was sent to the GPU
    // How many dispatches or draws the encoder left out because an address they read was not filled in.
    uint32_t skippedCount;
    bool sentToTheGpu;
    bool finishedInTime;
    bool gpuReportedAnError;
} SeamsTestRun;

// NULL if this Mac has no Metal 4 device.
SeamsTestHost *graphics_layer_test_host_create(uint64_t memoryCapByteCount);
void graphics_layer_test_host_destroy(SeamsTestHost *host);

// A buffer both sides see. False if it would go over the memory cap.
bool graphics_layer_test_host_buffer(SeamsTestHost *host, uint64_t byteCount, void **contents, uint64_t *gpuAddress);
// What a copy of a list names the buffer made last by (SeamsHost.buffer); 0 before the first.
uint64_t graphics_layer_test_host_handle_of_the_newest_buffer(SeamsTestHost *host);

// A compute pipeline from Metal shading language source. Returns its handle, or 0 with the
// compiler's message in `error`.
uint64_t graphics_layer_test_host_pipeline(SeamsTestHost *host, const char *source, const char *functionName, char *error,
                                  size_t errorCapacity);
// Encodes one list into a command buffer of its own, commits it and waits for the GPU.
SeamsTestRun graphics_layer_test_host_run_compute_list(SeamsTestHost *host, SeamsTestList list, uint32_t timeoutMilliseconds);

// What the kernel of the bound of a record of a dispatch has counted in everything the GPU has
// run: records copied as zeros because they were over the bound, or because their threads
// would have taken their list past its budget; the most threads one record within its bound
// asked for, and the most the dispatches by bounded records of one list ran together.
typedef struct SeamsTestBoundedRecords {
    uint32_t overTheBoundCount;
    uint32_t beyondTheBudgetCount;
    uint32_t mostThreadsOfARecord;
    uint32_t mostThreadsOfAList;
} SeamsTestBoundedRecords;
SeamsTestBoundedRecords graphics_layer_test_host_bounded_records(SeamsTestHost *host);
