// What the files of the test host share: its state and the steps every run takes.
#pragma once
#import "metal4_encoder.h"
#import "metal4_pass_encoder.h"
#import "metal4_present.h"
#import "metal4_ray_structures.h"
#import "test_host.h"
#import "test_host_pass.h"

NS_ASSUME_NONNULL_BEGIN

@interface SeamsTestHostState : NSObject
@property(nonatomic) id<MTLDevice> device;
@property(nonatomic) id<MTL4CommandQueue> queue;
@property(nonatomic) id<MTL4CommandAllocator> allocator;
@property(nonatomic) id<MTL4CommandBuffer> commandBuffer;
@property(nonatomic) id<MTL4ArgumentTable> argumentTable;
@property(nonatomic) id<MTLResidencySet> residencySet;
// The scratch of the copies of a list that go through bytes (SeamsHost.scratchBuffer).
@property(nonatomic, nullable) id<MTLBuffer> scratchOfCopies;
// Where the upload bytes of the list being run are put for the GPU.
@property(nonatomic) id<MTLBuffer> listUpload;
@property(nonatomic) id<MTLSharedEvent> finished;
@property(nonatomic) uint64_t finishedValue;
@property(nonatomic) NSMutableArray<id<MTLBuffer>> *buffers;
// A handle of anything the host makes is its place in its array plus one, so that zero is nothing.
@property(nonatomic) NSMutableArray<id<MTLComputePipelineState>> *pipelines;
@property(nonatomic) uint64_t memoryCapByteCount;
@property(nonatomic) uint64_t memoryByteCount;
// For render passes (test_host_pass.m): one argument table per render stage, in the order of
// the stages of metal4_encoder.h.
@property(nonatomic) NSArray<id<MTL4ArgumentTable>> *stageTables;
@property(nonatomic) NSMutableArray<id<MTLTexture>> *textures;
@property(nonatomic) NSMutableArray<id<MTLRenderPipelineState>> *renderPipelines;
@property(nonatomic) NSMutableArray<id<MTLDepthStencilState>> *depthStencilStates;
// The order of the host's passes: every pass waits for this fence at its start and updates it
// at its end.
@property(nonatomic) id<MTLFence> passFence;
@property(nonatomic) SeamsTestPassOrder passOrder;
// The steps a pass list may ask for before its pass, and whether the host keeps them from the
// encoder, for the test of a list that is refused by a host without steps.
@property(nonatomic) SeamsPassSteps *passSteps;
@property(nonatomic) bool givesNoSteps;
// The counts of samples a pass list may count into.
@property(nonatomic) SeamsSampleCounts *sampleCounts;
// For the test of the heap of views (test_host_view_heap.m): the commits the host maps
// itself that stand, by the address of their memory: the buffer over each, then its views.
@property(nonatomic, nullable) NSMutableDictionary<NSNumber *, NSMutableArray *> *commits;
// For the test of a list that is refused where the GPU has no depth bounds test.
@property(nonatomic) bool saysTheGpuHasNoDepthBoundsTest;
// For ray structures (test_host_rays.m): the structures by handle, and the kernel that makes
// triangles, made when the first list asks for it.
@property(nonatomic, nullable) NSMutableArray<id<MTLAccelerationStructure>> *rayStructures;
@property(nonatomic, nullable) SeamsRayTriangles *rayTriangles;
@end

id<MTLAccelerationStructure> _Nullable seamsTestRayStructure(void *_Nullable context, uint64_t handle);
SeamsRayTriangles *_Nullable seamsTestRayTriangles(SeamsTestHostState *state);

SeamsTestHostState *seamsTestStateOf(SeamsTestHost *host);

void seamsTestCopyMessage(NSError *_Nullable problem, char *error, size_t errorCapacity);

// Takes `byteCount` bytes of the memory cap. False if that would go over it.
bool seamsTestTakeMemory(SeamsTestHostState *state, uint64_t byteCount);

// Makes what render passes need. False if the device gives it not.
bool seamsTestMakePassState(SeamsTestHostState *state);

// Puts the upload bytes of a list where the GPU sees them, `offset` bytes into the host's room
// for them (a multiple of the alignment of a piece). False, with the reason in `run`, if the
// host has no room for them there.
bool seamsTestPlaceListUpload(SeamsTestHostState *state, SeamsTestList list, size_t offset, SeamsTestRun *run,
                              SeamsListUpload *upload);

// The host of compute lists: it knows the pipelines of `graphics_layer_test_host_pipeline`.
SeamsHost seamsTestComputeHost(SeamsTestHostState *state);

// What the host is to the encoder of pass lists: its textures, pipelines and states by their
// handles, and its fence for the order of passes.
SeamsPassHost seamsTestPassHost(SeamsTestHostState *state);

id<MTLTexture> _Nullable seamsTestTexture(SeamsTestHostState *state, uint64_t handle);

// Encodes a pass list into the host's command buffer, which has begun, and notes its status
// and what it left out in `run`.
void seamsTestEncodePassList(SeamsTestHostState *state, SeamsTestList list, SeamsListUpload upload, SeamsTestRun *run);

// Ends the host's command buffer and, if every list was sound, sends it to the GPU and waits.
void seamsTestEndAndRun(SeamsTestHostState *state, uint32_t timeoutMilliseconds, SeamsTestRun *run);

// Commits the host's command buffer and waits for the GPU, no longer than the timeout.
void seamsTestCommitAndWait(SeamsTestHostState *state, uint32_t timeoutMilliseconds, SeamsTestRun *run);

NS_ASSUME_NONNULL_END
