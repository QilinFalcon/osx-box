// What the test host makes for render passes, and the run of a list that is a whole pass.
// Bounded as everything of the host: textures count against the memory cap.
#pragma once
#include "test_host.h"

// How many buffer bindings the argument table of the vertex stage has.
enum { GRAPHICS_LAYER_TEST_VERTEX_TABLE_BUFFER_BINDING_COUNT = 8 };

// How many texture bindings the argument table of the fragment stage has; the tables of the
// other stages have none.
enum { GRAPHICS_LAYER_TEST_FRAGMENT_TABLE_TEXTURE_BINDING_COUNT = 2 };

// How many colour targets a pipeline of the host can have.
enum { GRAPHICS_LAYER_TEST_MOST_COLOUR_TARGETS = 2 };

enum {
    GRAPHICS_LAYER_TEST_TEXTURE_COLOUR = 0,            // four bytes a pixel: red, green, blue, alpha
    GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_AND_STENCIL = 1, // what every pipeline of the host draws with
    GRAPHICS_LAYER_TEST_TEXTURE_DEPTH = 2,             // depth without stencil
    GRAPHICS_LAYER_TEST_TEXTURE_UNSIGNED_COLOUR = 3,   // four bytes a pixel, read and written as unsigned integers
    GRAPHICS_LAYER_TEST_TEXTURE_WIDE_UNSIGNED = 4,     // sixteen bytes a pixel: four unsigned integers
    GRAPHICS_LAYER_TEST_TEXTURE_BLOCKS = 5,            // BC3: sixteen bytes a block of four by four pixels; no render target
    GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_OF_16_BITS = 6,  // depth without stencil, two bytes a pixel
    GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_16_BITS = 7, // one number of two bytes a pixel
    GRAPHICS_LAYER_TEST_TEXTURE_FLOATS = 8,            // one float of four bytes a pixel
    GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_8_BITS = 9, // one unsigned integer of one byte a pixel
};

typedef struct SeamsTestTexture {
    uint32_t format;
    uint32_t width;
    uint32_t height;
    uint32_t layerCount;  // zero: no array
    uint32_t sampleCount; // one: not multisampled; more only without layers
    bool isRenderTarget;
    // Made without the usage that lets a shader read it.
    bool isNotReadByShaders;
    // Made with the usage that allows views of it in other formats.
    bool isViewedInOtherFormats;
} SeamsTestTexture;

// Returns the texture's handle, or 0 if it would go over the memory cap or the device refuses it.
uint64_t graphics_layer_test_host_texture(SeamsTestHost *host, const SeamsTestTexture *texture);

// The id a program finds a texture by in a table of entries: of the texture itself, or of its
// stencil plane seen as whole numbers (a view the host makes and keeps; the texture must allow
// views in other formats). 0 for no such texture or where the device makes no such view.
uint64_t graphics_layer_test_host_id_for_programs(SeamsTestHost *host, uint64_t texture, bool ofItsStencilPlane);

// The pixels of one layer of a colour texture that is not multisampled, rows from the top. False
// unless `pixelByteCount` is what the layer takes.
bool graphics_layer_test_host_read_colour(SeamsTestHost *host, uint64_t texture, uint32_t layer, uint8_t *pixels, size_t pixelByteCount);

// The pixels of a texture of GRAPHICS_LAYER_TEST_TEXTURE_WIDE_UNSIGNED with one layer, sixteen bytes
// each, rows from the top. False unless `pixelByteCount` is what the texture takes.
bool graphics_layer_test_host_read_wide_unsigned(SeamsTestHost *host, uint64_t texture, uint8_t *pixels, size_t pixelByteCount);

enum {
    GRAPHICS_LAYER_TEST_BLENDING_NONE = 0,
    // The colour written is the fragment's times the blend colour.
    GRAPHICS_LAYER_TEST_BLENDING_WITH_THE_BLEND_COLOUR = 1,
    // The colour written is the fragment's added to what the target holds.
    GRAPHICS_LAYER_TEST_BLENDING_ADDED_TO_THE_TARGET = 2,
};

// A render pipeline from Metal shading language source, for colour targets (unless it says
// otherwise, of GRAPHICS_LAYER_TEST_TEXTURE_COLOUR) and, unless it says otherwise, depth with stencil. It has a vertex function or a mesh function, never both.
typedef struct SeamsTestRenderPipeline {
    const char *source;
    const char *vertexFunction;
    const char *meshFunction;
    // Only with a mesh function, or null: one thread a threadgroup, which hands at most 16 bytes
    // on to at most 4 mesh threadgroups.
    const char *objectFunction;
    const char *fragmentFunction;
    // At most GRAPHICS_LAYER_TEST_MOST_COLOUR_TARGETS; none for a pipeline that draws into depth alone.
    uint32_t colourTargetCount;
    // The sample count of every target the pipeline draws into.
    uint32_t sampleCount;
    // With a vertex function: where it reads attribute 0, two floats, with the stride the draw sets.
    uint32_t vertexBufferBinding;
    // How the first colour target is written: GRAPHICS_LAYER_TEST_BLENDING_*.
    uint32_t blending;
    // The pipeline draws into colour targets alone; otherwise also into depth with stencil.
    bool hasNoDepthTarget;
    // Its depth target is a GRAPHICS_LAYER_TEST_TEXTURE_DEPTH: no stencil.
    bool depthTargetHasNoStencil;
    // With that: its depth target is a GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_OF_16_BITS.
    bool depthTargetIsOf16Bits;
    // Its first colour target is a GRAPHICS_LAYER_TEST_TEXTURE_UNSIGNED_COLOUR.
    bool firstColourIsUnsigned;
    // The vertex function picks the layer of each triangle.
    bool isLayered;
    // The vertex function reads no vertex buffer: it places its vertices by their numbers.
    bool readsNoVertexBuffer;
} SeamsTestRenderPipeline;

// Returns the pipeline's handle, or 0 with the compiler's message in `error`.
// A depth-stencil state of the words of metal4_depth_stencil.h (as many); 0 where none was made.
uint64_t graphics_layer_test_host_depth_stencil_state(SeamsTestHost *host, const uint64_t *words);

uint64_t graphics_layer_test_host_render_pipeline(SeamsTestHost *host, const SeamsTestRenderPipeline *pipeline, char *error,
                                         size_t errorCapacity);

// Encodes one list that is a whole render pass into a command buffer of its own, commits it and
// waits for the GPU. The host puts the pass into its order with a fence: the pass waits for it
// at its start and updates it at its end.
SeamsTestRun graphics_layer_test_host_run_pass_list(SeamsTestHost *host, SeamsTestList list, uint32_t timeoutMilliseconds);

// What the encoder of pass lists says a list's pass is opened on, without encoding anything.
typedef struct SeamsTestDescribedPass {
    uint32_t listStatus;
    // The rest is zero unless `listStatus` is GRAPHICS_LAYER_LIST_OK.
    uint32_t colourTargetCount;
    bool hasDepthTarget;
    // Whether the first colour slot holds the texture the host knows by `firstColourHandle`.
    bool firstColourIsTheTexture;
} SeamsTestDescribedPass;

SeamsTestDescribedPass graphics_layer_test_host_describe_pass_list(SeamsTestHost *host, SeamsTestList list, uint64_t firstColourHandle);

// Encodes two lists that are whole render passes into one command buffer, commits it and waits
// for the GPU. `listStatus` is that of the first list unless it is sound, and `skippedCount`
// counts both lists.
SeamsTestRun graphics_layer_test_host_run_two_pass_lists(SeamsTestHost *host, SeamsTestList first, SeamsTestList second,
                                               uint32_t timeoutMilliseconds);

// What the host's counts of samples hold at a place below GRAPHICS_LAYER_SAMPLE_COUNT_PLACES. Zero
// until a pass list has counted there.
uint64_t graphics_layer_test_host_sample_count(SeamsTestHost *host, uint32_t place);

// Encodes a compute list and then a list that is a whole render pass into one command buffer,
// commits it and waits for the GPU. The compute encoder is in the host's order as a pass is: it
// waits for the fence and updates it, so the pass waits for the dispatches. `listStatus` is that
// of the compute list unless it is sound, and `skippedCount` counts both lists.
SeamsTestRun graphics_layer_test_host_run_compute_list_then_pass_list(SeamsTestHost *host, SeamsTestList computeList, SeamsTestList passList,
                                                             uint32_t timeoutMilliseconds);

// The other way round: a list that is a whole render pass and then a compute list, in one
// command buffer. The compute encoder is in no order of the host's: what of the pass it waits
// for is what its own list says with a barrier.
SeamsTestRun graphics_layer_test_host_run_pass_list_then_compute_list(SeamsTestHost *host, SeamsTestList passList, SeamsTestList computeList,
                                                             uint32_t timeoutMilliseconds);

// How often the encoder of pass lists has called the host for the order of a pass.
typedef struct SeamsTestPassOrder {
    uint32_t openedCount;
    uint32_t endedCount;
    // An end without a start before it, or two starts without an end between them.
    bool outOfTurn;
} SeamsTestPassOrder;

SeamsTestPassOrder graphics_layer_test_host_pass_order(SeamsTestHost *host);

// Whether the host's GPU has the depth bounds test, which is what the host tells the encoder of
// pass lists; and a switch that makes the host tell it there is none.
bool graphics_layer_test_host_gpu_has_depth_bounds_test(SeamsTestHost *host);

// Whether the GPU has the BC formats (asked of the device), which GRAPHICS_LAYER_TEST_TEXTURE_BLOCKS needs.
bool graphics_layer_test_host_gpu_has_bc_textures(SeamsTestHost *host);
void graphics_layer_test_host_say_the_gpu_has_no_depth_bounds_test(SeamsTestHost *host, bool saysSo);

// A switch that makes the host give the encoder of pass lists no steps, and how many draws the
// kernels of the host's steps have cut so far.
void graphics_layer_test_host_give_no_steps(SeamsTestHost *host, bool givesNone);
uint32_t graphics_layer_test_host_cut_draw_count(SeamsTestHost *host);
// How many records the kernels of the host's steps have copied as zeros so far.
uint32_t graphics_layer_test_host_records_over_the_bound_count(SeamsTestHost *host);
uint32_t graphics_layer_test_host_rows_above_the_watched_count(SeamsTestHost *host);

// Resolves a multisampled colour texture into one that is not, in a pass of the host's own
// without a draw, and waits for the GPU. Nothing is sent unless both textures fit.
SeamsTestRun graphics_layer_test_host_resolve_colour(SeamsTestHost *host, uint64_t multisampled, uint64_t resolved,
                                            uint32_t timeoutMilliseconds);
