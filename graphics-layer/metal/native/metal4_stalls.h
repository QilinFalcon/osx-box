// Where the time of a frame goes that the GPU's own times do not tell.
//
// What came before the GPU stood still: a row for each commit in front of which it stood still for half a millisecond or
// that had pages mapped in front of it. Written where the environment names a file in GRAPHICS_LAYER_STALLS; costs nothing otherwise.
#pragma once
#import <Metal/Metal.h>

typedef struct SeamsBeforeACommit {
    // Calls of the queue that map pages since the commit before, and the operations in them.
    uint32_t textureCalls, textureOperations, bufferCalls, bufferOperations;
    // The seconds the commits of the residency set took since the commit before, those in front of mappings too.
    double residency;
    // The first call that mapped pages of a buffer; 0 without one.
    double buffersMappedAt;
    // The seconds of work the GPU still had when this was committed.
    double workAhead;
} SeamsBeforeACommit;

void seamsNoteMappedTextures(uint32_t operations);
void seamsNoteMappedBuffers(uint32_t operations);
void seamsNoteResidency(double seconds);
// What was noted since this was last asked.
SeamsBeforeACommit seamsMappedSinceTheLastCommit(void);
// The seconds stood still, by what the GPU waited for in the order of SeamsIdleSeconds.
void seamsSayAStall(uint64_t commit, double at, const double stoodStill[4], SeamsBeforeACommit before);

// A row for every commit: when the GPU ran it, and the four seconds above. `shows`: it brings a frame to the screen. Written where
// the environment names a file in GRAPHICS_LAYER_COMMITS.
void seamsSayACommit(uint64_t commit, bool shows, double start, double end, const double stoodStill[4]);

// Around the showing of a frame: a row for each, written where the environment names a file in GRAPHICS_LAYER_SHOWS. All of these are
// called with the library's lock of commits held; the times are CACurrentMediaTime's.
void seamsNoteWorkHandedIn(double at);
void seamsNoteAWaitForPictures(double seconds);
// The frame was asked to be shown at `asked`, had the lock at `locked` and is shown now.
void seamsSayAShow(double asked, double locked);

// A row once `drawable` is on the screen, with the picture or the made frame of the game's commit `commit`: the time, 0 where
// it never came. Called before it is presented; written where the environment names a file in GRAPHICS_LAYER_SCREEN.
void seamsSayWhenItIsOnTheScreen(id<MTLDrawable> drawable, uint64_t commit, bool isMade);
// GRAPHICS_LAYER_PRESENTS: `commit` is one of a present, with a frame in between or without, made the `way` of the
// trial; and the time the GPU worked on a commit, said for the commits noted so.
void seamsNoteACommitOfAPresent(uint64_t commit, bool withAMadeFrame, uint64_t way);
void seamsSayTheGpuTimeOfACommit(uint64_t commit, double start, double end);
