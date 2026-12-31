// The one Metal queue all work of the layer goes to: command buffers, the numbers of their
// commits, and what stays resident until its last commit has run.
//
// Commits are numbered from 1 in the order they are made; the queue's event reaches a
// commit's number once it has run. One thread commits; any thread may ask how far the GPU is,
// add an allocation or give one back.
#pragma once
#import <Metal/Metal.h>

// The seconds the GPU stood still, by what it waited for: nothing was handed in yet, what was
// handed in was not begun, it was being encoded, it was committed and not started.
typedef struct SeamsIdleSeconds {
    double nothingHandedIn, notBegun, encoded, notStarted;
} SeamsIdleSeconds;

// A command buffer that is open, with the allocator it records into.
API_AVAILABLE(macos(26.0))
@interface SeamsOpenCommandBuffer : NSObject
@property(nonatomic, readonly, nonnull) id<MTL4CommandBuffer> commandBuffer;
// When its work was handed in, on the clock of CACurrentMediaTime; when it was opened, if not said.
@property(nonatomic) double handedInAt;
// It brings a frame to the screen.
@property(nonatomic) bool shows;
@end

API_AVAILABLE(macos(26.0))
@interface SeamsQueue : NSObject
// Nothing where the device has no Metal 4 queue.
- (nullable instancetype)initWithDevice:(nonnull id<MTLDevice>)device;
@property(nonatomic, readonly, nonnull) id<MTL4CommandQueue> metalQueue;
// Whether its commits are said to metal4_stalls.h: for the one queue of the game's work.
@property(nonatomic) bool saysItsStalls;

// Resident for every commit made from now on.
- (void)makeResident:(nonnull id<MTLAllocation>)allocation;
// Every list that names it is committed or is the next to be: the caller holds it back while
// more than one such list waits for its commit. It stays resident, and is held, until that next
// commit has run.
// Hands `map` the queue it is to map pages on. Everything committed from now on is behind the mapping, which itself waits for
// nothing committed before: a queue maps only when all its work so far has run, and the GPU would stand still meanwhile.
// Called where nothing is committed at the same time.
- (bool)mapPages:(bool (^_Nonnull)(id<MTL4CommandQueue> _Nonnull queue))map;
- (void)giveBack:(nonnull id<MTLAllocation>)allocation;

- (nullable SeamsOpenCommandBuffer *)openCommandBuffer;
// Commits it and returns the number of the commit. The GPU has it at the latest a millisecond later, or when
// somebody waits for the commit.
- (uint64_t)commit:(nonnull SeamsOpenCommandBuffer *)open;
// A list that was committed may still stand in an open command buffer, for the next list to follow it there
// (`listsInACommandBuffer` in the .m). This hands that buffer to the GPU now.
- (void)handOverWhatWaits;
// Ends it without a commit: nothing of it runs.
- (void)discard:(nonnull SeamsOpenCommandBuffer *)open;

@property(nonatomic, readonly) uint64_t lastCommit;
@property(nonatomic, readonly) uint64_t finishedCommit;
// Whether the commit has run within the time.
- (bool)waitForCommit:(uint64_t)number milliseconds:(uint64_t)milliseconds;
// The seconds the GPU has worked on the commits that have run; time two of them share counts once.
@property(nonatomic, readonly) double gpuSeconds;
@property(nonatomic, readonly) SeamsIdleSeconds idleSeconds;
// The commit the GPU worked on longest since this was last asked, and its seconds; 0 where none has
// run. Time two commits share counts for the one that ends first.
- (uint64_t)slowestCommitSinceAsked:(nonnull double *)seconds;
// The first error the GPU reported for a commit, or nothing.
@property(nonatomic, readonly, nullable) NSError *firstError;
// The number of the commit that error was reported for; 0 without one.
@property(nonatomic, readonly) uint64_t commitOfTheFirstError;
@end
