// The layer's native library: the one door between the game's process, which is a Windows
// program, and Metal. The Windows side (`src/native_library.rs`) calls an entry by its number
// with the address of its words; both sides see the same memory.
//
// A handle is the address of a Metal object. Whoever made the object holds it for as long as a
// list that is not committed names it, and gives it back through GRAPHICS_LAYER_LIBRARY_GIVE_BACK.
#pragma once
#include <stdint.h>

// Raised with every change of an entry or of its words.
enum { GRAPHICS_LAYER_LIBRARY_VERSION = 29 };

enum {
    GRAPHICS_LAYER_LIBRARY_OPEN = 0,
    GRAPHICS_LAYER_LIBRARY_USE_WINDOW = 1,
    GRAPHICS_LAYER_LIBRARY_COMMIT = 2,
    GRAPHICS_LAYER_LIBRARY_SHOW = 3,
    GRAPHICS_LAYER_LIBRARY_PROGRESS = 4,
    GRAPHICS_LAYER_LIBRARY_WAIT = 5,
    GRAPHICS_LAYER_LIBRARY_MAKE_RESIDENT = 6,
    GRAPHICS_LAYER_LIBRARY_GIVE_BACK = 7,
    GRAPHICS_LAYER_LIBRARY_RAY_STRUCTURE_SIZES = 8,
    GRAPHICS_LAYER_LIBRARY_MAKE_RAY_STRUCTURE = 9,
    GRAPHICS_LAYER_LIBRARY_MAKE_SHARED_BUFFER = 10,
    GRAPHICS_LAYER_LIBRARY_SAMPLE_COUNTS = 11,
    GRAPHICS_LAYER_LIBRARY_STEP_COUNTS = 12,
    GRAPHICS_LAYER_LIBRARY_SHOW_PANEL = 13,
    GRAPHICS_LAYER_LIBRARY_KEPT_RAY_STRUCTURES = 14,
    GRAPHICS_LAYER_LIBRARY_SHOW_MENU = 15,
    // 16 to 23: what is made and kept by handle (library_memory.h) and the textures the GPU writes
    // (library_target_textures.h).
    // Pipelines (`library_pipelines.h`), and their finished code on the disk (`library_archives.h`).
    GRAPHICS_LAYER_LIBRARY_MAKE_COMPUTE_PIPELINE = 24,
    GRAPHICS_LAYER_LIBRARY_MAKE_RENDER_PIPELINE = 25,
    GRAPHICS_LAYER_LIBRARY_KEEP_ARCHIVES = 28,
    GRAPHICS_LAYER_LIBRARY_WRITE_ARCHIVES = 29,
    // The streamed textures (`library_streamed_textures.h`); 62 and 63 are kept for them.
    GRAPHICS_LAYER_LIBRARY_TILE_MEASURES = 48,
    GRAPHICS_LAYER_LIBRARY_STREAMED_TEXTURE = 49,
    GRAPHICS_LAYER_LIBRARY_TILE_HEAP = 50,
    GRAPHICS_LAYER_LIBRARY_CHANGE_TILES = 51,
    GRAPHICS_LAYER_LIBRARY_STREAMED_VIEW = 52,
    GRAPHICS_LAYER_LIBRARY_STAGING = 53,
    GRAPHICS_LAYER_LIBRARY_DEVICE_MEMORY = 54,
    GRAPHICS_LAYER_LIBRARY_LET_A_VIEW_GO = 55,
    // A whole texture programs write (`library_streamed_textures.h`).
    GRAPHICS_LAYER_LIBRARY_TEXTURE_PROGRAMS_WRITE = 56,
    // The GPU's clock around the pieces of a timed commit (`SeamsLibraryTimes`).
    GRAPHICS_LAYER_LIBRARY_TIMES_OF_A_COMMIT = 57,
    GRAPHICS_LAYER_LIBRARY_SLOWEST_COMMIT = 58,
    GRAPHICS_LAYER_LIBRARY_A_THREAD_BEGINS = 59,
    GRAPHICS_LAYER_LIBRARY_TEXTURE_OVER_PAGES = 60,
    GRAPHICS_LAYER_LIBRARY_MAP_PAGES = 61,
    GRAPHICS_LAYER_LIBRARY_ENTRY_COUNT = 64,
};

enum { GRAPHICS_LAYER_LIBRARY_MESSAGE_BYTE_COUNT = 256, GRAPHICS_LAYER_LIBRARY_THREAD_NAME_BYTE_COUNT = 64 };

// What an entry answers where something may be missing. 0 is well.
enum {
    GRAPHICS_LAYER_LIBRARY_WELL = 0,
    GRAPHICS_LAYER_LIBRARY_OTHER_VERSION = 1,
    GRAPHICS_LAYER_LIBRARY_NO_METAL_4_QUEUE = 2,
    // The window system's functions, the window, its view, a Metal layer on the view.
    GRAPHICS_LAYER_LIBRARY_NO_WINDOW_FUNCTIONS = 3,
    GRAPHICS_LAYER_LIBRARY_NO_WINDOW = 4,
    GRAPHICS_LAYER_LIBRARY_NO_VIEW = 5,
    GRAPHICS_LAYER_LIBRARY_NO_METAL_LAYER = 6,
};

typedef struct SeamsLibraryOpen {
    // `inTheWideRange`: the window's layer takes light above the desktop's white (BT.2100 PQ).
    uint64_t version, withFramesBetween, withThePanel, inTheWideRange;
    uint64_t status;
    // What the device can do, asked of the device itself: whether it has the depth bounds test.
    uint64_t gpuTestsDepthBounds;
} SeamsLibraryOpen;

typedef struct SeamsLibraryWindow {
    uint64_t window;
    uint64_t status;
} SeamsLibraryWindow;

typedef struct SeamsLibraryCommit {
    // SeamsWork (metal4_work.h).
    uint64_t works, workCount;
    // As SeamsCommitResult has them.
    uint64_t status, refusedWork, commit, skippedCommandCount;
    // In: not 0 asks for the GPU's clock around each piece (metal4_work.h, `timed`).
    uint64_t timed;
    // In: how long before this call the work was handed in.
    uint64_t handedInMicrosecondsAgo;
    // In: seamsWayOfTheTrial while this commit is encoded.
    uint64_t wayOfTheTrial;
    // Out, while the commit is encoded: where it is, as SeamsWhereACommitIs has it
    // (metal4_where_a_commit_is.h). Read by the caller only when the call did not come back.
    uint64_t atWork, atWord, atCommand, atHandle;
} SeamsLibraryCommit;

typedef struct SeamsLibraryTimes {
    // In: the commit, and room for `capacity` words at `times`.
    uint64_t commit, times, capacity;
    // Out: SeamsTimesStatus, and where given the count of words and the ticks of a second.
    uint64_t status, count, ticksASecond;
} SeamsLibraryTimes;

typedef struct SeamsLibraryShow {
    // `interface`: the game's own picture of its interface, 0 for none.
    // `pictureIsPQ`: it is encoded for BT.2100 PQ, not for sRGB.
    uint64_t picture, interface, pictureIsPQ, words, wordCount, results;
    // As SeamsSaidOfAFrame has them (metal4_overlay.h).
    uint64_t draws, triangles, renderPasses, computePasses, pipelinesMade, pipelinesAsked;
    // 0: not shown, counted by reason in the results (metal4_present.h).
    uint64_t commit;
} SeamsLibraryShow;

typedef struct SeamsLibraryShowPanel {
    uint64_t isShown;
} SeamsLibraryShowPanel;

// The menu of settings (metal4_menu.h): `byteCount` bytes of UTF-8 at `text`, read before the call
// returns, and the row that is marked. No bytes: the menu goes.
typedef struct SeamsLibraryShowMenu {
    uint64_t text, byteCount, selected;
} SeamsLibraryShowMenu;

typedef struct SeamsLibraryProgress {
    // `lastCommit`: a commit with a greater number is handed to the GPU after this was asked.
    // `failedCommit`: the number of the first commit the GPU reported an error for.
    uint64_t finishedCommit, lastCommit, hasFailed, failedCommit;
    char message[GRAPHICS_LAYER_LIBRARY_MESSAGE_BYTE_COUNT];
} SeamsLibraryProgress;

// The commit the GPU worked on longest since this was last asked (metal4_queue.h); 0: none has run.
// `busyMicroseconds`: how long the GPU was busy with the commits of the whole run; the last four:
// how long it stood still, as SeamsIdleSeconds has it (metal4_queue.h).
typedef struct SeamsLibrarySlowestCommit {
    uint64_t commit, microseconds, busyMicroseconds;
    uint64_t nothingHandedIn, notBegun, encoded, notStarted;
} SeamsLibrarySlowestCommit;

// The name of the thread that calls, for tools that look at the threads.
typedef struct SeamsLibraryThreadBegins {
    char name[GRAPHICS_LAYER_LIBRARY_THREAD_NAME_BYTE_COUNT];
} SeamsLibraryThreadBegins;

typedef struct SeamsLibraryWait {
    uint64_t commit, milliseconds;
    uint64_t hasRun;
} SeamsLibraryWait;

typedef struct SeamsLibraryAllocation {
    uint64_t allocation;
} SeamsLibraryAllocation;

typedef struct SeamsLibraryRayStructureSizes {
    // The shape (src/ray_structures.rs, StructureShape::to_words).
    uint64_t words, wordCount;
    // 0: the words are no shape within the bounds, or the device builds no ray structures.
    uint64_t isAnswered;
    uint64_t structureByteCount, buildScratchByteCount, refitScratchByteCount;
} SeamsLibraryRayStructureSizes;

typedef struct SeamsLibraryRayStructure {
    uint64_t byteCount;
    // With nothing built in it, resident, held once for the caller. 0: the device made none.
    uint64_t structure;
    // What an instance record and a header name it by.
    uint64_t resourceId;
} SeamsLibraryRayStructure;

// Bottom levels kept as bytes (metal4_ray_structures.h, GRAPHICS_LAYER_COMMAND_KEEP_BOTTOM_LEVEL).
typedef struct SeamsLibraryKeptRayStructures {
    // The first eight bytes of kept bytes, as the GPU wrote them; anything where only `keeps` is asked.
    uint64_t firstBytes;
    // Whether the driver has the calls that keep a bottom level as bytes and load it again.
    uint64_t keeps;
    // Whether it keeps, and the device says it loads bytes that begin with `firstBytes`.
    uint64_t takesTheBytes;
} SeamsLibraryKeptRayStructures;

typedef struct SeamsLibrarySharedBuffer {
    uint64_t byteCount;
    // Zeroed, resident, held once for the caller. 0: the device made none.
    uint64_t buffer;
    // Where the GPU has it, and where the processor reads and writes the same bytes.
    uint64_t gpuAddress, bytes;
} SeamsLibrarySharedBuffer;

typedef struct SeamsLibraryStepCounts {
    // Where the processor reads what the steps count and the first records they found beyond
    // a bound (metal4_pass_steps.h, `countsAndFirstOnes`): `wordCount` words of 32 bits the
    // GPU adds to, there as long as the process. 0: the library is not open.
    uint64_t words, wordCount;
} SeamsLibraryStepCounts;

typedef struct SeamsLibrarySampleCounts {
    // Where the processor reads and writes the counts of samples the passes add to
    // (metal4_sample_counts.h): `placeCount` counts of 64 bits, there as long as the process.
    // 0: the library is not open.
    uint64_t counts, placeCount;
} SeamsLibrarySampleCounts;
