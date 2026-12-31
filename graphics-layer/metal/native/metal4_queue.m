#import "metal4_memory_tally.h"
#import "metal4_queue.h"
#import "metal4_stalls.h"
#import <QuartzCore/CABase.h>
#import <os/lock.h>

// How many lists one after another are recorded into the memory of one allocator before it waits for the GPU
// to finish them and is emptied. The game sends about 90 lists a frame: an allocator for each kept the memory
// of the largest list it ever held, 175 of them 1.3 GiB after three minutes and growing (run memory-s-2).
// Metal takes a whole block for every command buffer, however little is recorded: 0.5 MiB with a compute encoder,
// 2.3 MiB with a render encoder (local/tools/work/memory/allocator_cost*.m; a recorded dispatch is 347 bytes). An
// allocator keeps its blocks when emptied, so each holds the blocks of this many lists, and so do those being
// filled by the game's threads. Fewer lists an allocator do not help: with 4 there were 44 allocators of 783 MiB
// together, with 16 there are 14 of 700 MiB (runs memory-17 and memory-15): about 200 lists are held either way.
// `GRAPHICS_LAYER_LISTS_OF_AN_ALLOCATOR` says another number.
static uint32_t listsOfAnAllocator(void) {
    static uint32_t lists;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        const char *said = getenv("GRAPHICS_LAYER_LISTS_OF_AN_ALLOCATOR");
        long asked = said ? strtol(said, NULL, 10) : 0;
        lists = asked >= 1 && asked <= 256 ? (uint32_t)asked : 16;
    });
    return lists;
}

// How many lists one after another are recorded into one command buffer before it goes to the GPU. Metal takes
// a block of command memory for every command buffer whatever it holds: 2.3 MiB with a render pass, 0.5 MiB with
// compute alone, and four passes in one buffer cost what one does (`local/tools/work/memory/alloc`). The game
// sends about 95 lists a frame and two to three frames are with the GPU: 610 MiB of blocks with a buffer for each
// list, 350 MiB with four lists in a buffer (flights s31-1 and s34-1).
//
// The lists keep their numbers and their order, and the queue's event reaches the number of the last list of a
// buffer when the buffer has run. A buffer goes to the GPU with its last list, with a list that shows a frame,
// before pages are mapped, when somebody waits for a commit, and when it has stood open for a millisecond.
// `GRAPHICS_LAYER_LISTS_IN_A_COMMAND_BUFFER=1` is a buffer for each list.
static uint32_t listsInACommandBuffer(void) {
    static uint32_t lists;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        const char *said = getenv("GRAPHICS_LAYER_LISTS_IN_A_COMMAND_BUFFER");
        long asked = said ? strtol(said, NULL, 10) : 0;
        lists = asked >= 1 && asked <= 64 ? (uint32_t)asked : 4;
    });
    return lists;
}
static const double kLongestABufferStandsOpen = 0.001;

@interface SeamsSharedAllocator : NSObject {
  @public
    id<MTL4CommandAllocator> allocator;
    // The last commit recorded into it, and how many lists were since it was emptied.
    uint64_t lastUse;
    uint32_t lists;
}
@end
@implementation SeamsSharedAllocator
@end

@interface SeamsOpenCommandBuffer ()
@property(nonatomic, nonnull) id<MTL4CommandBuffer> commandBuffer;
@property(nonatomic, nonnull) SeamsSharedAllocator *shared;
@property(nonatomic) uint64_t lastUse;
@property(nonatomic) double begunAt;
// The lists recorded into it since it was begun, the number of the last of them, and when the first was done.
@property(nonatomic) uint32_t merged;
@property(nonatomic) uint64_t lastMerged;
@property(nonatomic) double mergingSince;
@end
@implementation SeamsOpenCommandBuffer
@end

@interface SeamsGivenBack : NSObject {
  @public
    id<MTLAllocation> allocation;
    uint64_t lastCommit;
}
@end
@implementation SeamsGivenBack
@end

// Under the lock. What the list holds, for the caller alone: others go on adding to the list, an empty one too.
static NSArray<id<MTLAllocation>> *_Nullable takeAll(NSMutableArray<id<MTLAllocation>> *_Nonnull __strong *_Nonnull list) {
    if (!(*list).count) return nil;
    NSArray<id<MTLAllocation>> *all = *list;
    *list = [NSMutableArray new];
    return all;
}

@implementation SeamsQueue {
    id<MTLDevice> _device;
    // Changed and committed by the thread that commits or maps alone: a commit of it can take the kernel seconds.
    id<MTLResidencySet> _resident;
    id<MTLSharedEvent> _finished;
    // Maps pages beside the work: `_mapped` has the number of the last mapping that is done.
    id<MTL4CommandQueue> _mappingQueue;
    id<MTLSharedEvent> _mapped;
    uint64_t _lastMapping, _lastMappingWaitedFor;
    // Oldest use first.
    NSMutableArray<SeamsOpenCommandBuffer *> *_closed;
    // Allocators no list is being recorded into: those with room for more lists, and the full ones, the one
    // filled first in front, which wait for the GPU.
    NSMutableArray<SeamsSharedAllocator *> *_allocatorsWithRoom, *_fullAllocators;
    // The command buffer that is still open after its last list was committed, for the next list to follow in
    // it; whoever records next takes it out of here. Under `_mergeLock`, which is taken before `_lock`.
    SeamsOpenCommandBuffer *_waiting;
    os_unfair_lock _mergeLock;
    NSMutableArray<SeamsGivenBack *> *_givenBack;
    // What `_resident` is to take and to let go with its next commit, in this order.
    NSMutableArray<id<MTLAllocation>> *_toAdd, *_toRemove;
    uint64_t _lastCommit;
    NSError *_firstError;
    uint64_t _commitOfTheFirstError;
    double _gpuSeconds, _gpuBusyUntil, _slowestSeconds;
    uint64_t _slowestCommit;
    SeamsIdleSeconds _idle;
    os_unfair_lock _lock;
}

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self = [super init])) return nil;
    _device = device;
    _metalQueue = [device newMTL4CommandQueue];
    _resident = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    _finished = [device newSharedEvent];
    _mappingQueue = [device newMTL4CommandQueue];
    _mapped = [device newSharedEvent];
    if (!_metalQueue || !_resident || !_finished || !_mappingQueue || !_mapped) return nil;
    [_metalQueue addResidencySet:_resident];
    [_mappingQueue addResidencySet:_resident];
    _closed = [NSMutableArray new];
    _allocatorsWithRoom = [NSMutableArray new];
    _fullAllocators = [NSMutableArray new];
    _givenBack = [NSMutableArray new];
    _toAdd = [NSMutableArray new];
    _toRemove = [NSMutableArray new];
    _lock = OS_UNFAIR_LOCK_INIT;
    _mergeLock = OS_UNFAIR_LOCK_INIT;
    return self;
}

- (void)makeResident:(id<MTLAllocation>)allocation {
    os_unfair_lock_lock(&_lock);
    [_toAdd addObject:allocation];
    os_unfair_lock_unlock(&_lock);
}

- (void)giveBack:(id<MTLAllocation>)allocation {
    SeamsGivenBack *given = [SeamsGivenBack new];
    given->allocation = allocation;
    os_unfair_lock_lock(&_lock);
    given->lastCommit = _lastCommit + 1;
    [_givenBack addObject:given];
    os_unfair_lock_unlock(&_lock);
}

- (bool)mapPages:(bool (^)(id<MTL4CommandQueue>))map {
    // The lists recorded before the mapping read what was mapped before it.
    [self handOverWhatWaits];
    seamsNoteResidency([self commitResidency]);
    const bool isMapped = map(_mappingQueue);
    [_mappingQueue signalEvent:_mapped value:++_lastMapping];
    return isMapped;
}

// Not under the lock: whoever asks how far the GPU is does not wait for the kernel. The seconds it took.
- (double)commitResidency {
    os_unfair_lock_lock(&_lock);
    NSArray<id<MTLAllocation>> *toAdd = takeAll(&_toAdd), *toRemove = takeAll(&_toRemove);
    os_unfair_lock_unlock(&_lock);
    bool isChanged = toRemove.count != 0;
    for (id<MTLAllocation> allocation in toAdd) {
        if ([_resident containsAllocation:allocation]) continue;
        [_resident addAllocation:allocation];
        isChanged = true;
    }
    for (id<MTLAllocation> allocation in toRemove) [_resident removeAllocation:allocation];
    if (!isChanged) return 0;
    const double from = CACurrentMediaTime();
    [_resident commit];
    return CACurrentMediaTime() - from;
}

- (void)waitForMappings {
    if (_lastMappingWaitedFor == _lastMapping) return;
    [_metalQueue waitForEvent:_mapped value:_lastMapping];
    _lastMappingWaitedFor = _lastMapping;
}

- (nullable SeamsOpenCommandBuffer *)openCommandBuffer {
    os_unfair_lock_lock(&_mergeLock);
    SeamsOpenCommandBuffer *waiting = _waiting;
    _waiting = nil;
    os_unfair_lock_unlock(&_mergeLock);
    if (waiting) {
        waiting.shows = false;
        return waiting;
    }
    uint64_t finished = _finished.signaledValue;
    SeamsOpenCommandBuffer *open = nil;
    os_unfair_lock_lock(&_lock);
    if (_closed.count && _closed.firstObject.lastUse <= finished) {
        open = _closed.firstObject;
        [_closed removeObjectAtIndex:0];
    }
    // An allocator with room, or else the full one that waited longest if the GPU has finished all its lists.
    SeamsSharedAllocator *shared = _allocatorsWithRoom.lastObject;
    bool isToBeEmptied = false;
    if (shared) {
        [_allocatorsWithRoom removeLastObject];
    } else if (_fullAllocators.count && _fullAllocators.firstObject->lastUse <= finished) {
        shared = _fullAllocators.firstObject;
        [_fullAllocators removeObjectAtIndex:0];
        isToBeEmptied = true;
    }
    os_unfair_lock_unlock(&_lock);
    if (isToBeEmptied) {
        [shared->allocator reset];
        shared->lists = 0;
    }
    if (!shared) {
        shared = [SeamsSharedAllocator new];
        shared->allocator = [_device newCommandAllocator];
        seamsMemoryWatchAnAllocator(shared->allocator, _device);
    }
    if (!open) {
        open = [SeamsOpenCommandBuffer new];
        open.commandBuffer = [_device newCommandBuffer];
    }
    if (!open.commandBuffer || !shared->allocator) return nil;
    open.shared = shared;
    open.begunAt = open.handedInAt = CACurrentMediaTime();
    open.shows = false;
    [open.commandBuffer beginCommandBufferWithAllocator:shared->allocator];
    return open;
}

- (uint64_t)commit:(SeamsOpenCommandBuffer *)open {
    os_unfair_lock_lock(&_lock);
    [self letGoOfWhatHasRun];
    uint64_t number = ++_lastCommit;
    os_unfair_lock_unlock(&_lock);
    os_unfair_lock_lock(&_mergeLock);
    if (!open.merged) open.mergingSince = CACurrentMediaTime();
    open.merged += 1;
    open.lastMerged = number;
    // Another buffer waits only where two threads record at once: then both go, the older first.
    SeamsOpenCommandBuffer *other = _waiting;
    _waiting = nil;
    if (other) [self handOver:other];
    // Only the queue of the game's work shares buffers: the others commit a list now and then and wait for it.
    const uint32_t most = _saysItsStalls ? listsInACommandBuffer() : 1;
    if (!other && !open.shows && open.merged < most) _waiting = open;
    else [self handOver:open];
    os_unfair_lock_unlock(&_mergeLock);
    return number;
}

- (void)handOverWhatWaits {
    os_unfair_lock_lock(&_mergeLock);
    SeamsOpenCommandBuffer *waiting = _waiting;
    _waiting = nil;
    if (waiting) [self handOver:waiting];
    os_unfair_lock_unlock(&_mergeLock);
}

// Under `_mergeLock`. Ends the buffer and commits it to Metal: the event reaches the number of its last list.
- (void)handOver:(SeamsOpenCommandBuffer *)open {
    const uint64_t number = open.lastMerged;
    open.merged = 0;
    [open.commandBuffer endCommandBuffer];
    SeamsBeforeACommit before = _saysItsStalls ? seamsMappedSinceTheLastCommit() : (SeamsBeforeACommit){0};
    before.residency += [self commitResidency];

    const double handedInAt = open.handedInAt, begunAt = open.begunAt, committedAt = CACurrentMediaTime();
    const bool shows = open.shows;
    MTL4CommitOptions *options = [MTL4CommitOptions new];
    [options addFeedbackHandler:^(id<MTL4CommitFeedback> feedback) {
        if (feedback.error) [self keepError:feedback.error ofCommit:number];
        else {
            seamsSayTheGpuTimeOfACommit(number, feedback.GPUStartTime, feedback.GPUEndTime);
            [self theGpuWorkedOn:number from:feedback.GPUStartTime to:feedback.GPUEndTime handedIn:handedInAt begun:begunAt committed:committedAt before:before shows:shows];
        }
    }];
    id<MTL4CommandBuffer> commandBuffer = open.commandBuffer;
    [self waitForMappings];
    [_metalQueue commit:&commandBuffer count:1 options:options];
    [_metalQueue signalEvent:_finished value:number];

    os_unfair_lock_lock(&_lock);
    open.lastUse = number;
    [_closed addObject:open];
    open.shared->lastUse = number;
    [self noListIsRecordedInto:open.shared];
    os_unfair_lock_unlock(&_lock);
}

- (void)discard:(SeamsOpenCommandBuffer *)open {
    if (open.merged) {
        // Lists before this one are in the buffer and go to the GPU, and with them the whole pieces recorded of
        // this one before it was refused.
        os_unfair_lock_lock(&_mergeLock);
        [self handOver:open];
        os_unfair_lock_unlock(&_mergeLock);
        return;
    }
    [open.commandBuffer endCommandBuffer];
    os_unfair_lock_lock(&_lock);
    [_closed insertObject:open atIndex:0];
    [self noListIsRecordedInto:open.shared];
    os_unfair_lock_unlock(&_lock);
}

// Under the lock.
- (void)noListIsRecordedInto:(SeamsSharedAllocator *)shared {
    if (++shared->lists < listsOfAnAllocator()) [_allocatorsWithRoom addObject:shared];
    else [_fullAllocators addObject:shared];
}

// Under the lock.
- (void)letGoOfWhatHasRun {
    uint64_t finished = _finished.signaledValue;
    NSUInteger count = 0;
    while (count < _givenBack.count && _givenBack[count]->lastCommit <= finished) {
        [_toRemove addObject:_givenBack[count]->allocation];
        count += 1;
    }
    if (!count) return;
    [_givenBack removeObjectsInRange:NSMakeRange(0, count)];
}

// What of the time from `from` to `to` lies before `until`; `from` moves on by it.
static double partBefore(double until, double *from, double to) {
    double part = fmax(0, fmin(until, to) - *from);
    *from += part;
    return part;
}

- (void)theGpuWorkedOn:(uint64_t)commit
                  from:(double)start
                    to:(double)end
              handedIn:(double)handedInAt
                 begun:(double)begunAt
             committed:(double)committedAt
                before:(SeamsBeforeACommit)before
                 shows:(bool)shows {
    double stoodStill[4] = {0};
    os_unfair_lock_lock(&_lock);
    before.workAhead = fmax(0, _gpuBusyUntil - committedAt);
    if (_gpuBusyUntil > 0 && start > _gpuBusyUntil) {
        double from = _gpuBusyUntil;
        _idle.nothingHandedIn += stoodStill[0] = partBefore(handedInAt, &from, start);
        _idle.notBegun += stoodStill[1] = partBefore(begunAt, &from, start);
        _idle.encoded += stoodStill[2] = partBefore(committedAt, &from, start);
        _idle.notStarted += stoodStill[3] = start - from;
    }
    double seconds = fmax(0, end - fmax(start, _gpuBusyUntil));
    _gpuSeconds += seconds;
    if (seconds > _slowestSeconds) {
        _slowestSeconds = seconds;
        _slowestCommit = commit;
    }
    _gpuBusyUntil = fmax(_gpuBusyUntil, end);
    os_unfair_lock_unlock(&_lock);
    if (!_saysItsStalls) return;
    seamsSayAStall(commit, start, stoodStill, before);
    seamsSayACommit(commit, shows, start, end, stoodStill);
}

- (uint64_t)slowestCommitSinceAsked:(double *)seconds {
    os_unfair_lock_lock(&_lock);
    uint64_t commit = _slowestCommit;
    *seconds = _slowestSeconds;
    _slowestCommit = 0;
    _slowestSeconds = 0;
    os_unfair_lock_unlock(&_lock);
    return commit;
}

- (double)gpuSeconds {
    os_unfair_lock_lock(&_lock);
    double seconds = _gpuSeconds;
    os_unfair_lock_unlock(&_lock);
    return seconds;
}

- (SeamsIdleSeconds)idleSeconds {
    os_unfair_lock_lock(&_lock);
    SeamsIdleSeconds idle = _idle;
    os_unfair_lock_unlock(&_lock);
    return idle;
}

- (void)keepError:(NSError *)error ofCommit:(uint64_t)number {
    os_unfair_lock_lock(&_lock);
    if (!_firstError) {
        _firstError = error;
        _commitOfTheFirstError = number;
    }
    os_unfair_lock_unlock(&_lock);
}

- (uint64_t)commitOfTheFirstError {
    os_unfair_lock_lock(&_lock);
    uint64_t number = _commitOfTheFirstError;
    os_unfair_lock_unlock(&_lock);
    return number;
}

- (nullable NSError *)firstError {
    os_unfair_lock_lock(&_lock);
    NSError *error = _firstError;
    os_unfair_lock_unlock(&_lock);
    return error;
}

- (uint64_t)lastCommit {
    os_unfair_lock_lock(&_lock);
    uint64_t number = _lastCommit;
    os_unfair_lock_unlock(&_lock);
    return number;
}

- (uint64_t)finishedCommit {
    // Whoever asks may be waiting for a list that stands in the open buffer. Not while another thread hands a
    // buffer over: that can take the kernel long, and this is asked often.
    if (_waiting && os_unfair_lock_trylock(&_mergeLock)) {
        SeamsOpenCommandBuffer *waiting = _waiting;
        if (waiting && CACurrentMediaTime() - waiting.mergingSince > kLongestABufferStandsOpen) {
            _waiting = nil;
            [self handOver:waiting];
        }
        os_unfair_lock_unlock(&_mergeLock);
    }
    return _finished.signaledValue;
}

- (bool)waitForCommit:(uint64_t)number milliseconds:(uint64_t)milliseconds {
    [self handOverWhatWaits];
    return [_finished waitUntilSignaledValue:number timeoutMS:milliseconds];
}
@end
