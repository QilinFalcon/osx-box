// Steps before a pass: small pieces of compute work of the layer's own that a pass list asks
// for (GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS in metal4_pass_encoder.h). Each runs one kernel of this
// file once: it reads memory at an address, and its parameters in the list's upload bytes, and
// writes its results into the list's upload bytes, where the pass reads them.
//
// The kernels, their argument table and the count of what they cut belong to one object, made
// once for a device by the host and handed to the pass encoder with the host's other services
// (SeamsPassHost.steps). One list at a time is encoded with it.
//
// All steps of a pass that run one kernel are one dispatch, a thread each: a pass has hundreds
// of them, and a dispatch each cost the GPU sixteen times as much.
//
// The upload bytes: the host puts a list's upload bytes, afresh for every encoding of the list,
// into memory the GPU may write, and keeps that memory for nothing else until the command
// buffer has finished. A step's results are zeros when the list is encoded.
#pragma once
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// Which way of doing the same is tried in the commit being encoded, on its thread; 0 is the way
// it is done without a trial. A question for it stands in the code only until its trial is decided.
extern uint64_t seamsWayOfTheTrial;
// Three savings on the submitting thread, each a trial of 29 Dec that won nothing while the GPU was the bound and
// 1 ms a frame together once the layer's own frame between had freed it: 1 dispatches share an encoder, 2 a second
// residency set, 4 the layer's buffers kept. `GRAPHICS_LAYER_SAVINGS=<their sum>` turns them on but in way 1 of a
// trial; without it they are on in way 2 alone.
bool seamsSaves(unsigned saving);

// The kernels, by the number a list names them with.
enum {
    // Reads the record of a draw (vertex count, instance count, first vertex, first instance:
    // four numbers of 32 bits). Parameters, numbers of 32 bits: the corners an object
    // threadgroup takes, the most threadgroups in one direction, the most threadgroups in all.
    // Results: the three threadgroup counts of a mesh draw of rectangles given by three
    // corners each (object threadgroups for the corners of the whole rectangles, one row an
    // instance, 1), and from byte 16 the four numbers of the record and a word of nothing. A
    // draw that would have more threadgroups than the parameters allow gets none, and is
    // counted (cutDrawCount).
    GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_IN_ORDER = 0,
    // Reads a record of counts, once, and writes a copy of it that a draw or a dispatch then
    // reads in place of the record. Parameters, numbers of 32 bits: the form of the record
    // (0: three counts that are multiplied, as of mesh threadgroups or of a dispatch; 1: a
    // draw, vertex count, instance count, first vertex, first instance; 2: an indexed draw,
    // index count, instance count, first index, base vertex, first instance; 3: a row of
    // mesh threadgroups, the first number alone is a count and what stands behind it in
    // the record is not read: the copy is that count, 1 and 1, or zeros for none), the most the
    // counts multiplied may be (form 0: all three; forms 1 and 2: the first two; form 3: the one), and for form 3 a
    // number to watch: a row within the bound and above that number is drawn as it is and
    // counted (rowsAboveTheWatchedCount); for
    // form 2 the indices the index buffer holds, which first index plus index count may not
    // pass. Results: five numbers, the record's as they are and zeros behind them. A record
    // beyond a bound gives five zeros, which draw nothing, and is counted
    // (recordsOverTheBoundCount); a record that asks for nothing is beyond no bound.
    GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_RECORD = 1,
    // As GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_IN_ORDER, for corners named by indices: reads the
    // record of an indexed draw (index count, instance count, first index, base vertex, first
    // instance) and gives its five numbers from byte 16. A fourth parameter: the indices the
    // index list holds, which first index plus index count may not pass; a record that passes
    // it gets no threadgroups and is counted (recordsOverTheBoundCount).
    GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_BY_INDICES = 2,
    // How many a list may name.
    GRAPHICS_LAYER_STEP_KERNEL_COUNT = 3,
    // The bound of one record of a dispatch, for GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD: reads the three
    // threadgroup counts of the record. Parameters, numbers of 32 bits: the most threadgroups, the
    // threads of one threadgroup, the most threads of the list. Results: the copy. Its threads are
    // added to the word at `threadsOfTheList`.
    GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_DISPATCH_RECORD = 3,
    GRAPHICS_LAYER_STEP_KERNEL_COUNT_IN_ALL = 4,
};

enum {
    // The results of a step start at a multiple of this in the upload bytes, and no other piece
    // of the upload bytes shares such a stretch with them.
    GRAPHICS_LAYER_STEP_RESULTS_ALIGNMENT_BYTE_COUNT = 64,
    // Where a step reads is a multiple of this.
    GRAPHICS_LAYER_STEP_READ_ALIGNMENT_BYTE_COUNT = 4,
    // The three threadgroup counts a draw reads at the start of the results of a step.
    GRAPHICS_LAYER_STEP_THREADGROUP_COUNTS_BYTE_COUNT = 12,
    // What a draw of primitives reads at the start of the results of a step: the four numbers
    // of MTLDrawPrimitivesIndirectArguments, the five of MTLDrawIndexedPrimitivesIndirectArguments.
    GRAPHICS_LAYER_STEP_DRAW_COUNTS_BYTE_COUNT = 16,
    GRAPHICS_LAYER_STEP_INDEXED_DRAW_COUNTS_BYTE_COUNT = 20,
};

// One run of a kernel, as the GPU reads it: where it reads, its parameters and its results.
typedef struct SeamsStep {
    MTLGPUAddress reads, parameters, results;
    // For GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_DISPATCH_RECORD, 0 for the others.
    MTLGPUAddress threadsOfTheList;
} SeamsStep;

// Memory the CPU writes steps into and the GPU reads them from; no bytes where there is none.
typedef struct SeamsMemoryOfSteps {
    void *_Nullable bytes;
    MTLGPUAddress gpuAddress;
} SeamsMemoryOfSteps;
// Asked for with the bytes needed, on the thread that encodes: memory at a multiple of 16 that
// stands until the command buffer being encoded has run, and is used for nothing else until then.
typedef SeamsMemoryOfSteps (^SeamsMemoryForSteps)(size_t byteCount);

@interface SeamsPassSteps : NSObject
// Nil if the device gives a kernel, the argument table or the memory of the count not.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device memoryForSteps:(SeamsMemoryForSteps)memoryForSteps;
// For another thread that encodes at the same time: the kernels and the counts of `other`, an argument table and
// memory of its own.
- (nullable instancetype)initBeside:(SeamsPassSteps *)other device:(id<MTLDevice>)device memoryForSteps:(SeamsMemoryForSteps)memoryForSteps;
// How many draws the kernels gave no threadgroups because they asked for more than a mesh draw
// may have, in everything the GPU has run so far.
@property(nonatomic, readonly) uint32_t cutDrawCount;
// How many records the kernels copied as zeros because they were beyond a bound, in everything
// the GPU has run so far.
@property(nonatomic, readonly) uint32_t recordsOverTheBoundCount;
// Rows of mesh threadgroups within the bound and above the number their step was told to watch.
@property(nonatomic, readonly) uint32_t rowsAboveTheWatchedCount;
// How many records of dispatches were copied as zeros because their threads would have taken
// their list past its budget, in everything the GPU has run so far.
@property(nonatomic, readonly) uint32_t recordsBeyondTheBudgetCount;
// The most threads one record of a dispatch within its bound asked for, and the most the
// dispatches by bounded records of one list ran together, so far. Both are there to check the
// two numbers of the bound against what is asked, and go when those numbers are settled.
@property(nonatomic, readonly) uint32_t mostThreadsOfARecord;
@property(nonatomic, readonly) uint32_t mostThreadsOfAList;
// All the kernels count, as words of 32 bits the GPU adds to while it runs
// (GRAPHICS_LAYER_STEP_WORD_COUNT of them, laid out as the enum below says), there as long as this.
@property(nonatomic, readonly) const uint32_t *countsAndFirstOnes;
@end

// The words of `countsAndFirstOnes`. The first ones: of the records the kernels found beyond a
// bound, beyond the budget or above the watched count, the first GRAPHICS_LAYER_STEP_MOST_FIRST_ONES,
// each as GRAPHICS_LAYER_STEP_WORDS_OF_A_FIRST_ONE words: what was found (1 beyond a bound, 2 a row above
// the watched count, 3 beyond the budget of its list), the form of the record (as the kernel of
// the bounded copy is told it; 4: the record of a dispatch), the place of the piece of work in
// two halves, the low first, and four numbers: those of the record, and for one beyond the
// budget its three counts and the threads its list had run before it.
enum {
    GRAPHICS_LAYER_STEP_COUNT_OF_CUT_DRAWS = 0,
    GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_OVER_THE_BOUND = 1,
    GRAPHICS_LAYER_STEP_COUNT_OF_ROWS_ABOVE_THE_WATCHED = 2,
    GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_BEYOND_THE_BUDGET = 3,
    GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_RECORD = 4,
    GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_LIST = 5,
    // The greatest row of mesh threadgroups within the bound.
    GRAPHICS_LAYER_STEP_GREATEST_ROW = 6,
    // How many were found in all; the first GRAPHICS_LAYER_STEP_MOST_FIRST_ONES of them are kept.
    GRAPHICS_LAYER_STEP_FIRST_ONES_FOUND = 7,
    GRAPHICS_LAYER_STEP_FIRST_ONES = 8,
    GRAPHICS_LAYER_STEP_MOST_FIRST_ONES = 8,
    GRAPHICS_LAYER_STEP_WORDS_OF_A_FIRST_ONE = 8,
    // Two words of zeros: the place of no piece of work.
    GRAPHICS_LAYER_STEP_PLACE_OF_NO_WORK = 72,
    GRAPHICS_LAYER_STEP_WORD_COUNT = 74,
};

// The steps encoded from here on belong to the piece of work whose place (a word of 64 bits)
// the GPU finds at `place`, in memory that stands until they have run; 0: to none.
void seamsStepsAreOfTheWorkAt(SeamsPassSteps *steps, MTLGPUAddress place);

// How many bytes the parameters and the results of a kernel are.
size_t seamsStepParametersByteCount(uint64_t kernel);
size_t seamsStepResultsByteCount(uint64_t kernel);

// For metal4_pass_encoder.m. A compute pass in `commandBuffer` for the steps of one list, which
// waits for the dispatches encoded before it; nil if Metal gives none.
id<MTL4ComputeCommandEncoder> _Nullable seamsBeginSteps(SeamsPassSteps *steps, id<MTL4CommandBuffer> commandBuffer);
// Steps of one kernel, which run side by side. The caller writes them at `steps` and counts them.
typedef struct SeamsStepsOfAKernel {
    SeamsStep *_Nullable steps;
    MTLGPUAddress gpuAddress;
    size_t count;
} SeamsStepsOfAKernel;
// Room for so many; no `steps` where the host has none.
SeamsStepsOfAKernel seamsRoomForSteps(SeamsPassSteps *steps, size_t most);
// All of them as one dispatch; nothing for none. The caller's barriers stand between what writes
// what they read and this, and between this and what reads their results. The encoder's argument
// table and pipeline are the steps' own afterwards: the caller sets its own again.
void seamsEncodeSteps(SeamsPassSteps *steps, id<MTL4ComputeCommandEncoder> encoder, uint64_t kernel, const SeamsStepsOfAKernel *ofTheKernel);
// The stage whose earlier work in the queue a pass waits for to read the results of its steps.
extern const MTLStages seamsStageOfSteps;

// For a list of dispatches (metal4_encoder.m). The host calls this for a command buffer before
// it has a list with GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD encoded into it: the memory the kernels count
// in is used by that command buffer.
void seamsStepsRunIn(SeamsPassSteps *steps, id<MTL4CommandBuffer> commandBuffer);

NS_ASSUME_NONNULL_END
