// A list that is a whole render pass: its targets first, then everything inside it. One call
// opens the pass on those targets, encodes the commands and ends the pass.
//
// The format is written by src/pass_list.rs, src/target_words.rs and src/pass_words.rs; the
// numbers below are the same as there (tests/native_pass_header.rs compares the files). The values of Metal's own
// enumerations (load and store actions, primitive, index type, cull mode, winding, fill mode,
// depth clip mode) cross as Metal numbers them.
//
// The host owns the device, the command buffer and the order of submission, and knows the
// textures and the render pipelines by their handles. Depth and stencil states are the layer's
// own: a list describes them, and they are made of the host's device here.
//
// Order: Metal 4 orders nothing between two encoders by itself, and the encoder of the pass is
// opened and ended in here, so nothing the host encodes around the call can make the pass wait
// or be waited for. The host is therefore called twice with the encoder of the pass, at its
// start and at its end, to put the pass into its order (with fences, or queue barriers).
#pragma once
#import "metal4_encoder.h"
#import "metal4_pass_steps.h"
#import "metal4_sample_counts.h"

NS_ASSUME_NONNULL_BEGIN

enum { GRAPHICS_LAYER_MOST_SIDE_WITHOUT_TARGETS = 16384 };

// The commands only a pass list holds, each with its operands (one word each). It also takes
// the render commands of metal4_encoder.h: the arguments of a stage and mesh threadgroups.
enum {
    // The targets, once and first: array length (0: not layered), count of colour slots, then
    // GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT words for each slot and GRAPHICS_LAYER_DEPTH_WORD_COUNT words for depth.
    GRAPHICS_LAYER_COMMAND_BEGIN_PASS = 10,
    // In place of the targets, for a pass that has none (what its programs write to buffers
    // and textures is all it leaves): width, height, samples. A side from 1 to
    // GRAPHICS_LAYER_MOST_SIDE_WITHOUT_TARGETS; samples 1, 2, 4 or 8 that the device has.
    GRAPHICS_LAYER_COMMAND_BEGIN_PASS_WITHOUT_TARGETS = 37,
    // pipeline handle
    GRAPHICS_LAYER_COMMAND_SET_RENDER_PIPELINE = 11,
    // cull mode, front-facing winding, fill mode, depth clip mode, depth bias, slope scale,
    // clamp (float bits), then the handle of the depth-stencil state (0: none is set, and Metal
    // tests nothing). Whoever records the list had it made (metal4_depth_stencil.h).
    GRAPHICS_LAYER_COMMAND_SET_FIXED_STATE = 12,
    // origin x, y, width, height, nearest depth, farthest depth (double bits)
    GRAPHICS_LAYER_COMMAND_SET_VIEWPORT = 13,
    // x, y, width, height; inside the targets
    GRAPHICS_LAYER_COMMAND_SET_SCISSOR = 14,
    // reference value
    GRAPHICS_LAYER_COMMAND_SET_STENCIL_REFERENCE = 15,
    // red, green, blue, alpha (float bits)
    GRAPHICS_LAYER_COMMAND_SET_BLEND_COLOUR = 16,
    // buffer binding of the vertex stage's argument table, GPU address, stride
    GRAPHICS_LAYER_COMMAND_SET_VERTEX_BUFFER = 17,
    // primitive, first vertex, vertex count, instance count, first instance (a count of zero
    // draws nothing)
    GRAPHICS_LAYER_COMMAND_DRAW = 18,
    // primitive, index type, GPU address of the indices, their byte count, index count,
    // instance count, base vertex (the bits of a signed 32-bit number), first instance
    GRAPHICS_LAYER_COMMAND_DRAW_INDEXED = 19,
    // primitive, upload offset of the results of a step of this list, at whose start
    // MTLDrawPrimitivesIndirectArguments stands
    GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP = 20,
    // primitive, index type, GPU address of the indices, their byte count, upload offset of
    // the results of a step of this list, at whose start
    // MTLDrawIndexedPrimitivesIndirectArguments stands
    GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP = 21,
    // stages after, stages before, visibility options (all as Metal numbers them): the later
    // work of the stages before waits for the earlier work of the stages after, inside this
    // pass. Metal lets nothing in a pass wait for fragment work, so the stages after are among
    // vertex, object and mesh; the stages before may be fragment as well.
    GRAPHICS_LAYER_COMMAND_PASS_BARRIER = 23,
    // least, most (float bits): the bounds of the depth bounds test, both within 0 to 1 and the
    // least not above the most. A pass starts with the test off; 0 and 1 turn it off again.
    // Refused unless the host says the GPU has the test.
    GRAPHICS_LAYER_COMMAND_SET_DEPTH_BOUNDS = 24,
    // kernel (metal4_pass_steps.h), GPU address of what it reads, upload offset of its
    // parameters, upload offset of its results. A step runs once, in a compute pass in front of
    // the render pass, wherever in the list it stands, and the pass waits for it. Refused unless
    // the host gave steps. The results of the steps of a list rise through it, so no two have
    // the same; the draw by a step's results stands behind it, before the next step.
    GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS = 25,
    // upload offset of the results of a step of this list, at whose start the three threadgroup
    // counts stand, threads per object threadgroup x, y, z, threads per mesh threadgroup x, y, z
    GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP = 26,
    // render stage, texture binding of that stage's argument table, texture handle: the texture
    // the programs of the stage read at the binding
    GRAPHICS_LAYER_COMMAND_SET_STAGE_TEXTURE = 30,
    // place: from here to the end of the pass, or to the next such command, the samples of the
    // draws that pass the depth and stencil tests are added to the 64-bit count at that place
    // of the host's counts (SeamsPassHost.sampleCounts). One place is named once in a list.
    GRAPHICS_LAYER_COMMAND_COUNT_SAMPLES = 35,
};

// The words of the targets.
enum {
    GRAPHICS_LAYER_TARGETS_LEADING_WORD_COUNT = 2,
    // whether the slot holds a target, texture handle, mip level, layer, at start, at end,
    // clear red, green, blue, alpha (double bits; zero unless cleared). An empty slot is all zero.
    GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT = 10,
    // whether there is a depth target, texture handle, mip level, layer, depth at start, depth
    // at end, clear depth (double bits, 0 to 1; zero unless cleared), whether the texture has
    // stencil, stencil at start, stencil at end, clear stencil (zero unless cleared). No depth
    // target is all zero.
    GRAPHICS_LAYER_DEPTH_WORD_COUNT = 11,
    GRAPHICS_LAYER_MOST_COLOUR_TARGETS = 8,
};

// What a target holds when the pass starts (MTLLoadAction) and what becomes of it when the
// pass ends (MTLStoreAction).
enum { GRAPHICS_LAYER_AT_START_UNDEFINED = 0, GRAPHICS_LAYER_AT_START_KEPT = 1, GRAPHICS_LAYER_AT_START_CLEARED = 2 };
enum { GRAPHICS_LAYER_AT_END_DISCARDED = 0, GRAPHICS_LAYER_AT_END_STORED = 1 };

// Metal's limits of buffer bindings and of texture bindings in one argument table.
enum { GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_BUFFER_BINDINGS = 31, GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS = 128 };

typedef struct SeamsPassHost {
    void *_Nullable context;
    // What the host knows by a handle, or nil. Each must stay alive until the command buffer has
    // been committed.
    id<MTLTexture> _Nullable (*_Nonnull texture)(void *_Nullable context, uint64_t handle);
    id<MTLRenderPipelineState> _Nullable (*_Nonnull renderPipeline)(void *_Nullable context, uint64_t handle);
    id<MTLDepthStencilState> _Nullable (*_Nonnull depthStencilState)(void *_Nullable context, uint64_t handle);
    // The device the command buffers of the lists are of.
    __unsafe_unretained id<MTLDevice> _Nonnull device;
    // How many buffer bindings the argument table of the vertex stage has. For vertex buffers
    // that table must support attribute strides.
    size_t vertexTableBufferBindingCount;
    // How many texture bindings the argument table of each stage has, in the order of the
    // stages of metal4_encoder.h.
    size_t stageTableTextureBindingCount[GRAPHICS_LAYER_RENDER_STAGE_COUNT];
    // Called once when the pass has been opened, before any command of the list is encoded: the
    // host makes the pass wait for what it has to wait for.
    void (*_Nonnull passOpened)(void *_Nullable context, id<MTL4RenderCommandEncoder> encoder);
    // Called once after the last command of the list, before the pass is ended: the host makes
    // what comes later able to wait for the pass.
    void (*_Nonnull passEnds)(void *_Nullable context, id<MTL4RenderCommandEncoder> encoder);
    // Whether the GPU has the depth bounds test: `graphics_layer_metal4_gpu_has_depth_bounds_test` of
    // the device. The same answer must have reached whoever records the lists.
    bool hasDepthBoundsTest;
    // Whether the GPU reads the size of a mesh draw from a buffer. Without it those draws are left
    // out and counted as skipped.
    bool hasMeshDrawsByABuffer;
    // The steps a list may ask for before its pass, or nil: a list with a step is then refused.
    // Alive until the command buffer has been committed, and used for one list at a time.
    SeamsPassSteps *__unsafe_unretained _Nullable steps;
    // The counts a list may ask to count samples into (metal4_sample_counts.h), or nil: a list
    // that counts is then refused. Alive until the command buffer has been committed.
    SeamsSampleCounts *__unsafe_unretained _Nullable sampleCounts;
} SeamsPassHost;

// Whether the GPU of `device` has the depth bounds test. Apple's feature tables give it from GPU
// family Apple10; the device has no query of its own for it, so the family is asked for.
bool graphics_layer_metal4_gpu_has_depth_bounds_test(id<MTLDevice> device);
// "Indirect mesh draw arguments": the same tables give them from Apple9 (M3), but an M1 Max (Apple7)
// draws by them all the same, with and without an object stage and with Metal's validation on
// (macOS 27, asked on the Mac itself on 28 Dec 2026). Apple8 (M2) was not asked.
bool graphics_layer_metal4_gpu_has_mesh_draws_by_a_buffer(id<MTLDevice> device);

// A pass list that was checked. Only `graphics_layer_metal4_check_pass_list` fills one in, and what
// describes or encodes a pass takes nothing else: a list is checked once and never encoded
// unchecked. It holds the words it was made of and is good while they are as they were.
typedef struct SeamsCheckedPassList {
    const uint64_t *words;
    size_t wordCount;
    size_t uploadByteCount;
    bool countsSamples;
} SeamsCheckedPassList;

// Checks a pass list completely, in one walk, without encoding anything. Unless the result is
// GRAPHICS_LAYER_LIST_OK, `checked` is left as it was.
SeamsListStatus graphics_layer_metal4_check_pass_list(const uint64_t *words, size_t wordCount, size_t uploadByteCount,
                                             const SeamsPassHost *host, SeamsCheckedPassList *checked);

// The descriptor the pass of a list is opened with, for a host that keeps books on the targets
// of passes or has to encode something of its own before a pass on these targets.
MTL4RenderPassDescriptor *graphics_layer_metal4_descriptor_of_pass_list(const SeamsCheckedPassList *list, const SeamsPassHost *host);

// Opens a render pass in `commandBuffer` on the targets of the list, encodes the list's commands
// into it and ends it. `argumentTables` holds one table per render stage, in the order of the
// stages of metal4_encoder.h and with the buffer bindings that file asks of each; the tables of
// the stages the list names are set on the encoder. `uploadGpuAddress` is where the GPU finds
// the list's upload bytes. Unless the result is GRAPHICS_LAYER_LIST_OK, no pass was opened, nothing was
// encoded and the host was not called for the order.
//
// A list may hold an address nobody filled in (an empty word: the memory was not placed for the
// GPU). It is sound. A draw that would read such an address is left out and everything else
// is encoded: a draw with an unfilled index buffer or record, and every draw with a vertex
// stage while the list's last setting of some vertex buffer binding is unfilled (which
// bindings a pipeline reads is not known here). A step that would read such an address is left
// out as well: its results stay zeros, so the draw by them draws nothing. `skippedDrawCount`
// is how many draws and steps were left out.
//
// The steps of the list are encoded first, in a compute pass of their own, which waits for the
// dispatches the host encoded before the call; the render pass waits for the steps.
SeamsListStatus graphics_layer_metal4_encode_pass_list(id<MTL4CommandBuffer> commandBuffer,
                                              id<MTL4ArgumentTable> _Nonnull const argumentTables[_Nonnull GRAPHICS_LAYER_RENDER_STAGE_COUNT],
                                              const SeamsCheckedPassList *list, uint64_t uploadGpuAddress, const SeamsPassHost *host,
                                              size_t *skippedDrawCount);

NS_ASSUME_NONNULL_END
