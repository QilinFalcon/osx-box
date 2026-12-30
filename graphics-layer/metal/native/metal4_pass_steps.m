#import "metal4_pass_steps.h"
#import <stdatomic.h>

uint64_t seamsWayOfTheTrial;

// The places of the argument table the kernels read.
enum {
    BINDING_STEPS = 0,
    BINDING_COUNTS = 1,
    BINDING_PLACE_OF_THE_WORK = 2,
    BINDING_COUNT = 3,
};

// The kernels' `Counts` begins with the words of the enum in metal4_pass_steps.h, in their order.
_Static_assert(GRAPHICS_LAYER_STEP_COUNT_OF_CUT_DRAWS == 0 && GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_OVER_THE_BOUND == 1 &&
                   GRAPHICS_LAYER_STEP_COUNT_OF_ROWS_ABOVE_THE_WATCHED == 2 && GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_BEYOND_THE_BUDGET == 3 &&
                   GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_RECORD == 4 && GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_LIST == 5 && GRAPHICS_LAYER_STEP_GREATEST_ROW == 6,
               "the kernels' Counts");
_Static_assert(GRAPHICS_LAYER_STEP_FIRST_ONES_FOUND == GRAPHICS_LAYER_STEP_GREATEST_ROW + 1 && GRAPHICS_LAYER_STEP_FIRST_ONES == GRAPHICS_LAYER_STEP_GREATEST_ROW + 2 &&
                   GRAPHICS_LAYER_STEP_MOST_FIRST_ONES == 8 && GRAPHICS_LAYER_STEP_WORDS_OF_A_FIRST_ONE == 8,
               "the kernels' FirstOnes");

// A rectangle is given by three corners: corners beyond the last whole rectangle draw nothing.
static NSString *const kernelSource =
    @"#include <metal_stdlib>\n"
     "using namespace metal;\n"
     // One run of a kernel: thread n of a dispatch takes the step n of its table.
     "struct Step { const device uint *reads; const device uint *parameters; device uint *results; device atomic_uint *threadsOfTheList; };\n"
     "struct FirstOnes { atomic_uint greatestRow; atomic_uint found; uint kept[64]; };\n"
     "struct Counts { atomic_uint cutDraws; atomic_uint recordsOverTheBound; atomic_uint rowsAboveTheWatched; atomic_uint recordsBeyondTheBudget;\n"
     "                atomic_uint mostThreadsOfARecord; atomic_uint mostThreadsOfAList; FirstOnes firstOnes;\n"
     "                uint placeOfNoWork[2]; atomic_uint drawsSeen; atomic_uint drawsOfNothing; };\n"
     // Most steps change nothing here, and a look is cheaper than a change all of them queue for.
     "static void raiseTo(device atomic_uint &greatest, uint number) {\n"
     "    if (number > atomic_load_explicit(&greatest, memory_order_relaxed)) atomic_fetch_max_explicit(&greatest, number, memory_order_relaxed);\n"
     "}\n"
     "static void countOne(device atomic_uint &count) { atomic_fetch_add_explicit(&count, 1, memory_order_relaxed); }\n"
     "struct DrawRecord { uint vertexCount; uint instanceCount; uint firstVertex; uint firstInstance; };\n"
     "struct RectangleParameters { uint cornersPerObjectThreadgroup; uint mostThreadgroupsInADirection; uint mostThreadgroups; };\n"
     "struct RectangleResults { uint threadgroups[3]; uint unused; uint numbersOfTheDraw[5]; };\n"
     "kernel void threadgroups_of_rectangles_in_order(constant Step *steps [[buffer(0)]], device Counts &counts [[buffer(1)]],\n"
     "    uint at [[thread_position_in_grid]]) {\n"
     "    const device DrawRecord &record = *(const device DrawRecord *)steps[at].reads;\n"
     "    const device RectangleParameters &parameters = *(const device RectangleParameters *)steps[at].parameters;\n"
     "    device RectangleResults &results = *(device RectangleResults *)steps[at].results;\n"
     "    const uint cornersGivenForARectangle = 3;\n"
     "    uint perThreadgroup = parameters.cornersPerObjectThreadgroup;\n"
     "    uint corners = record.vertexCount - record.vertexCount % cornersGivenForARectangle;\n"
     "    uint along = perThreadgroup == 0 ? 0 : corners / perThreadgroup + (corners % perThreadgroup != 0 ? 1 : 0);\n"
     "    uint rows = record.instanceCount;\n"
     "    bool drawsSomething = along != 0 && rows != 0;\n"
     "    uint most = parameters.mostThreadgroupsInADirection;\n"
     "    bool tooMany = drawsSomething && (along > most || rows > most || along > parameters.mostThreadgroups / rows);\n"
     "    if (tooMany) countOne(counts.cutDraws);\n"
     "    bool drawn = drawsSomething && !tooMany;\n"
     "#ifdef COUNTS_DRAWS_OF_NOTHING\n"
     "    countOne(counts.drawsSeen);\n"
     "    if (!drawn) countOne(counts.drawsOfNothing);\n"
     "#endif\n"
     "    results.threadgroups[0] = drawn ? along : 0;\n"
     "    results.threadgroups[1] = drawn ? rows : 0;\n"
     "    results.threadgroups[2] = drawn ? 1 : 0;\n"
     "    results.numbersOfTheDraw[0] = record.vertexCount;\n"
     "    results.numbersOfTheDraw[1] = record.instanceCount;\n"
     "    results.numbersOfTheDraw[2] = record.firstVertex;\n"
     "    results.numbersOfTheDraw[3] = record.firstInstance;\n"
     "    results.numbersOfTheDraw[4] = 0;\n"
     "}\n"
     "struct IndexedDrawRecord { uint indexCount; uint instanceCount; uint firstIndex; int baseVertex; uint firstInstance; };\n"
     "struct IndexedRectangleParameters { RectangleParameters threadgroups; uint indicesInTheList; };\n"
     "kernel void threadgroups_of_rectangles_by_indices(constant Step *steps [[buffer(0)]], device Counts &counts [[buffer(1)]],\n"
     "    uint at [[thread_position_in_grid]]) {\n"
     "    const device IndexedDrawRecord &record = *(const device IndexedDrawRecord *)steps[at].reads;\n"
     "    const device IndexedRectangleParameters &parameters = *(const device IndexedRectangleParameters *)steps[at].parameters;\n"
     "    device RectangleResults &results = *(device RectangleResults *)steps[at].results;\n"
     "    const uint cornersGivenForARectangle = 3;\n"
     "    uint perThreadgroup = parameters.threadgroups.cornersPerObjectThreadgroup;\n"
     "    uint corners = record.indexCount - record.indexCount % cornersGivenForARectangle;\n"
     "    uint along = perThreadgroup == 0 ? 0 : corners / perThreadgroup + (corners % perThreadgroup != 0 ? 1 : 0);\n"
     "    uint rows = record.instanceCount;\n"
     "    bool drawsSomething = along != 0 && rows != 0;\n"
     "    uint held = parameters.indicesInTheList;\n"
     "    bool outside = drawsSomething && (record.firstIndex > held || record.indexCount > held - record.firstIndex);\n"
     "    if (outside) countOne(counts.recordsOverTheBound);\n"
     "    uint most = parameters.threadgroups.mostThreadgroupsInADirection;\n"
     "    bool tooMany = drawsSomething && !outside\n"
     "        && (along > most || rows > most || along > parameters.threadgroups.mostThreadgroups / rows);\n"
     "    if (tooMany) countOne(counts.cutDraws);\n"
     "    bool drawn = drawsSomething && !outside && !tooMany;\n"
     "#ifdef COUNTS_DRAWS_OF_NOTHING\n"
     "    countOne(counts.drawsSeen);\n"
     "    if (!drawn) countOne(counts.drawsOfNothing);\n"
     "#endif\n"
     "    results.threadgroups[0] = drawn ? along : 0;\n"
     "    results.threadgroups[1] = drawn ? rows : 0;\n"
     "    results.threadgroups[2] = drawn ? 1 : 0;\n"
     "    results.numbersOfTheDraw[0] = record.indexCount;\n"
     "    results.numbersOfTheDraw[1] = record.instanceCount;\n"
     "    results.numbersOfTheDraw[2] = record.firstIndex;\n"
     "    results.numbersOfTheDraw[3] = uint(record.baseVertex);\n"
     "    results.numbersOfTheDraw[4] = record.firstInstance;\n"
     "}\n"
     // What was found beyond a bound, by the first eight (metal4_pass_steps.h).
     "static void noteOne(device FirstOnes &firstOnes, const device uint *placeOfTheWork, uint what, uint form,\n"
     "                    uint first, uint second, uint third, uint fourth) {\n"
     "    uint index = atomic_fetch_add_explicit(&firstOnes.found, 1, memory_order_relaxed);\n"
     "    if (index >= 8) return;\n"
     "    device uint *one = firstOnes.kept + index * 8;\n"
     "    one[0] = what; one[1] = form; one[2] = placeOfTheWork[0]; one[3] = placeOfTheWork[1];\n"
     "    one[4] = first; one[5] = second; one[6] = third; one[7] = fourth;\n"
     "}\n"
     // A product is tested by division, so that nothing overflows.
     "struct BoundedCopyParameters { uint form; uint mostMultiplied; uint indicesInTheBufferOrWatched; };\n"
     "kernel void bounded_copy_of_a_record(constant Step *steps [[buffer(0)]], device Counts &counts [[buffer(1)]],\n"
     "    const device uint *placeOfTheWork [[buffer(2)]], uint at [[thread_position_in_grid]]) {\n"
     "    const device uint *record = steps[at].reads;\n"
     "    const device BoundedCopyParameters &parameters = *(const device BoundedCopyParameters *)steps[at].parameters;\n"
     "    device uint *results = steps[at].results;\n"
     "    const uint wordsOfTheResults = 5;\n"
     "    uint form = parameters.form;\n"
     "    uint wordsOfTheRecord = form == 0 ? 3 : (form == 1 ? 4 : (form == 2 ? 5 : 1));\n"
     "    uint copy[5] = {0, 0, 0, 0, 0};\n"
     "    for (uint word = 0; word < wordsOfTheRecord; word++) copy[word] = record[word];\n"
     "    uint most = parameters.mostMultiplied;\n"
     "    bool within;\n"
     "    if (form == 3) {\n"
     "        within = copy[0] <= most;\n"
     "        if (copy[0] != 0) { copy[1] = 1; copy[2] = 1; }\n"
     "        if (within) raiseTo(counts.firstOnes.greatestRow, copy[0]);\n"
     "        if (within && copy[0] > parameters.indicesInTheBufferOrWatched) {\n"
     "            countOne(counts.rowsAboveTheWatched);\n"
     "            noteOne(counts.firstOnes, placeOfTheWork, 2, form, copy[0], 0, 0, 0);\n"
     "        }\n"
     "    } else if (form == 0) {\n"
     "        bool asksForNothing = copy[0] == 0 || copy[1] == 0 || copy[2] == 0;\n"
     "        within = asksForNothing || (copy[0] <= most / copy[1] && copy[0] * copy[1] <= most / copy[2]);\n"
     "    } else {\n"
     "        bool asksForNothing = copy[0] == 0 || copy[1] == 0;\n"
     "        within = asksForNothing || copy[0] <= most / copy[1];\n"
     "        uint held = parameters.indicesInTheBufferOrWatched;\n"
     "        if (form == 2 && !asksForNothing) within = within && copy[2] <= held && copy[0] <= held - copy[2];\n"
     "    }\n"
     "    if (!within) {\n"
     "        countOne(counts.recordsOverTheBound);\n"
     "        noteOne(counts.firstOnes, placeOfTheWork, 1, form, copy[0], form == 3 ? 0 : copy[1], form == 3 ? 0 : copy[2], copy[3]);\n"
     "    }\n"
     "#ifdef COUNTS_DRAWS_OF_NOTHING\n"
     "    countOne(counts.drawsSeen);\n"
     "    if (!within || copy[0] == 0 || (form != 3 && copy[1] == 0) || (form == 0 && copy[2] == 0)) countOne(counts.drawsOfNothing);\n"
     "#endif\n"
     "    for (uint word = 0; word < wordsOfTheResults; word++) results[word] = within ? copy[word] : 0;\n"
     "}\n"
     // The record of a dispatch: three threadgroup counts. Beyond the bound of one record, or
     // past the threads its list may run in all, the copy is zeros. The threads of a record
     // within the bound fit a number of 32 bits: whoever records the list sees to that.
     "struct DispatchRecordParameters { uint mostThreadgroups; uint threadsOfAThreadgroup; uint mostThreadsOfTheList; };\n"
     "kernel void bounded_copy_of_a_dispatch_record(constant Step *steps [[buffer(0)]], device Counts &counts [[buffer(1)]],\n"
     "    const device uint *placeOfTheWork [[buffer(2)]], uint at [[thread_position_in_grid]]) {\n"
     "    const device uint *record = steps[at].reads;\n"
     "    const device DispatchRecordParameters &parameters = *(const device DispatchRecordParameters *)steps[at].parameters;\n"
     "    device uint *results = steps[at].results;\n"
     "    device atomic_uint &threadsOfTheList = *steps[at].threadsOfTheList;\n"
     "    uint asked[3] = {record[0], record[1], record[2]};\n"
     "    bool asksForNothing = asked[0] == 0 || asked[1] == 0 || asked[2] == 0;\n"
     "    uint most = parameters.mostThreadgroups;\n"
     "    bool within = asksForNothing || (asked[0] <= most / asked[1] && asked[0] * asked[1] <= most / asked[2]);\n"
     "    if (!within) {\n"
     "        countOne(counts.recordsOverTheBound);\n"
     "        noteOne(counts.firstOnes, placeOfTheWork, 1, 4, asked[0], asked[1], asked[2], 0);\n"
     "    }\n"
     "    bool runs = within && !asksForNothing;\n"
     "    if (runs) {\n"
     "        uint threads = asked[0] * asked[1] * asked[2] * parameters.threadsOfAThreadgroup;\n"
     "        raiseTo(counts.mostThreadsOfARecord, threads);\n"
     "        uint budget = parameters.mostThreadsOfTheList;\n"
     // Steps of one list run side by side: a step adds its threads to what it has seen, or
     // looks again. It looks again only because another step added, so no oftener than the
     // list has steps, or because the exchange failed for no reason, which Metal allows.
     "        uint before = atomic_load_explicit(&threadsOfTheList, memory_order_relaxed);\n"
     "        do {\n"
     "            runs = before <= budget && threads <= budget - before;\n"
     "        } while (runs && !atomic_compare_exchange_weak_explicit(&threadsOfTheList, &before, before + threads,\n"
     "                                                                memory_order_relaxed, memory_order_relaxed));\n"
     "        if (runs) {\n"
     "            raiseTo(counts.mostThreadsOfAList, before + threads);\n"
     "        } else {\n"
     "            countOne(counts.recordsBeyondTheBudget);\n"
     "            noteOne(counts.firstOnes, placeOfTheWork, 3, 4, asked[0], asked[1], asked[2], before);\n"
     "        }\n"
     "    }\n"
     "    for (uint word = 0; word < 3; word++) results[word] = runs ? asked[word] : 0;\n"
     "}\n";

static NSString *const kernelNames[GRAPHICS_LAYER_STEP_KERNEL_COUNT_IN_ALL] = {
    [GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_IN_ORDER] = @"threadgroups_of_rectangles_in_order",
    [GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_RECORD] = @"bounded_copy_of_a_record",
    [GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_BY_INDICES] = @"threadgroups_of_rectangles_by_indices",
    [GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_DISPATCH_RECORD] = @"bounded_copy_of_a_dispatch_record",
};

static const size_t parametersByteCounts[GRAPHICS_LAYER_STEP_KERNEL_COUNT] = {
    [GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_IN_ORDER] = 3 * sizeof(uint32_t),
    [GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_RECORD] = 3 * sizeof(uint32_t),
    [GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_BY_INDICES] = 4 * sizeof(uint32_t),
};

static const size_t resultsByteCounts[GRAPHICS_LAYER_STEP_KERNEL_COUNT] = {
    [GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_IN_ORDER] = 9 * sizeof(uint32_t),
    [GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_RECORD] = 5 * sizeof(uint32_t),
    [GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_BY_INDICES] = 9 * sizeof(uint32_t),
};

size_t seamsStepParametersByteCount(uint64_t kernel) { return parametersByteCounts[kernel]; }
size_t seamsStepResultsByteCount(uint64_t kernel) { return resultsByteCounts[kernel]; }

const MTLStages seamsStageOfSteps = MTLStageDispatch;

@interface SeamsPassSteps ()
@property(nonatomic) NSArray<id<MTLComputePipelineState>> *kernels;
@property(nonatomic) SeamsMemoryForSteps memoryForSteps;
@property(nonatomic) id<MTL4ArgumentTable> argumentTable;
@property(nonatomic) id<MTLBuffer> countsMemory;
@property(nonatomic) id<MTLResidencySet> residencySet;
// Where the GPU finds the place of the piece of work the steps belong to.
@property(nonatomic) MTLGPUAddress placeOfTheWork;
@end

@implementation SeamsPassSteps
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device memoryForSteps:(SeamsMemoryForSteps)memoryForSteps {
    if (!(self = [super init])) return nil;
    _memoryForSteps = memoryForSteps;
    // GRAPHICS_LAYER_COUNT_DRAWS_OF_NOTHING=1: how many records of draws the steps read, and how many of them draw
    // nothing; said every 4096 passes with steps. Two more additions to one word a step, so only on request.
    MTLCompileOptions *options = nil;
    if (getenv("GRAPHICS_LAYER_COUNT_DRAWS_OF_NOTHING")) {
        options = [MTLCompileOptions new];
        options.preprocessorMacros = @{@"COUNTS_DRAWS_OF_NOTHING" : @1};
    }
    id<MTLLibrary> library = [device newLibraryWithSource:kernelSource options:options error:nil];
    NSMutableArray<id<MTLComputePipelineState>> *kernels = [NSMutableArray new];
    for (size_t kernel = 0; kernel < GRAPHICS_LAYER_STEP_KERNEL_COUNT_IN_ALL; kernel++) {
        id<MTLFunction> function = [library newFunctionWithName:kernelNames[kernel]];
        id<MTLComputePipelineState> state = function ? [device newComputePipelineStateWithFunction:function error:nil] : nil;
        if (!state) return nil;
        [kernels addObject:state];
    }
    _kernels = kernels;
    MTL4ArgumentTableDescriptor *table = [MTL4ArgumentTableDescriptor new];
    table.maxBufferBindCount = BINDING_COUNT;
    _argumentTable = [device newArgumentTableWithDescriptor:table error:nil];
    // Zeros when made.
    _countsMemory = [device newBufferWithLength:GRAPHICS_LAYER_STEP_WORD_COUNT * sizeof(uint32_t) options:MTLResourceStorageModeShared];
    _residencySet = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    if (!_argumentTable || !_countsMemory || !_residencySet) return nil;
    [_argumentTable setAddress:_countsMemory.gpuAddress atIndex:BINDING_COUNTS];
    [_residencySet addAllocation:_countsMemory];
    [_residencySet commit];
    _placeOfTheWork = _countsMemory.gpuAddress + GRAPHICS_LAYER_STEP_PLACE_OF_NO_WORK * sizeof(uint32_t);
    return self;
}

- (const uint32_t *)countsAndFirstOnes {
    return self.countsMemory.contents;
}

// The GPU adds to these words while it runs; a read sees what it has added so far.
- (uint32_t)countAt:(size_t)word {
    return atomic_load_explicit((_Atomic(uint32_t) *)self.countsMemory.contents + word, memory_order_relaxed);
}

- (uint32_t)cutDrawCount {
    return [self countAt:GRAPHICS_LAYER_STEP_COUNT_OF_CUT_DRAWS];
}

- (uint32_t)recordsOverTheBoundCount {
    return [self countAt:GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_OVER_THE_BOUND];
}

- (uint32_t)rowsAboveTheWatchedCount {
    return [self countAt:GRAPHICS_LAYER_STEP_COUNT_OF_ROWS_ABOVE_THE_WATCHED];
}

- (uint32_t)recordsBeyondTheBudgetCount {
    return [self countAt:GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_BEYOND_THE_BUDGET];
}

- (uint32_t)mostThreadsOfARecord {
    return [self countAt:GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_RECORD];
}

- (uint32_t)mostThreadsOfAList {
    return [self countAt:GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_LIST];
}
@end

id<MTL4ComputeCommandEncoder> _Nullable seamsBeginSteps(SeamsPassSteps *steps, id<MTL4CommandBuffer> commandBuffer) {
    id<MTL4ComputeCommandEncoder> encoder = [commandBuffer computeCommandEncoder];
    if (!encoder) return nil;
    static _Atomic(uint64_t) passes;
    static int says = -1;
    if (says < 0) says = getenv("GRAPHICS_LAYER_COUNT_DRAWS_OF_NOTHING") != NULL;
    if (says && (atomic_fetch_add_explicit(&passes, 1, memory_order_relaxed) + 1) % 4096 == 0) {
        fprintf(stderr, "graphics layer: DRAWS OF NOTHING: %u of %u records of draws read by the steps so far, in %llu passes\n",
                [steps countAt:GRAPHICS_LAYER_STEP_COUNT_OF_DRAWS_OF_NOTHING], [steps countAt:GRAPHICS_LAYER_STEP_COUNT_OF_DRAWS_SEEN],
                (unsigned long long)atomic_load_explicit(&passes, memory_order_relaxed));
    }
    [commandBuffer useResidencySet:steps.residencySet];
    // What a step reads was written by dispatches before it: a record of counts, which the
    // step reads at the layer's address of the game's memory and the dispatch may have
    // written through another buffer over the same pages.
    [encoder barrierAfterQueueStages:MTLStageDispatch
                        beforeStages:MTLStageDispatch
                   visibilityOptions:MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias];
    return encoder;
}

SeamsStepsOfAKernel seamsRoomForSteps(SeamsPassSteps *steps, size_t most) {
    SeamsMemoryOfSteps memory = steps.memoryForSteps(most * sizeof(SeamsStep));
    return (SeamsStepsOfAKernel){memory.bytes, memory.gpuAddress, 0};
}

void seamsEncodeSteps(SeamsPassSteps *steps, id<MTL4ComputeCommandEncoder> encoder, uint64_t kernel, const SeamsStepsOfAKernel *ofTheKernel) {
    if (ofTheKernel->count == 0) return;
    id<MTLComputePipelineState> state = steps.kernels[kernel];
    [steps.argumentTable setAddress:ofTheKernel->gpuAddress atIndex:BINDING_STEPS];
    [steps.argumentTable setAddress:steps.placeOfTheWork atIndex:BINDING_PLACE_OF_THE_WORK];
    [encoder setArgumentTable:steps.argumentTable];
    [encoder setComputePipelineState:state];
    [encoder dispatchThreads:MTLSizeMake(ofTheKernel->count, 1, 1) threadsPerThreadgroup:MTLSizeMake(state.threadExecutionWidth, 1, 1)];
}

void seamsStepsRunIn(SeamsPassSteps *steps, id<MTL4CommandBuffer> commandBuffer) { [commandBuffer useResidencySet:steps.residencySet]; }

void seamsStepsAreOfTheWorkAt(SeamsPassSteps *steps, MTLGPUAddress place) {
    steps.placeOfTheWork = place ?: steps.countsMemory.gpuAddress + GRAPHICS_LAYER_STEP_PLACE_OF_NO_WORK * sizeof(uint32_t);
}
