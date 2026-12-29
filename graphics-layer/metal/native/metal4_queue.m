#import "metal4_queue.h"
#import "metal4_pass_steps.h"
#import "metal4_stalls.h"
#import <QuartzCore/CABase.h>
#import <os/lock.h>

@interface SeamsOpenCommandBuffer ()
@property(nonatomic, nonnull) id<MTL4CommandBuffer> commandBuffer;
@property(nonatomic, nonnull) id<MTL4CommandAllocator> allocator;
@property(nonatomic) uint64_t lastUse;
@property(nonatomic) double begunAt;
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

// Lengths of pooled buffers: a power of two from 16 KB times 4, 5, 6 or 7 quarters, up to 16 MB.
enum { POOL_FIRST_POWER = 14, POOL_LAST_POWER = 24, POOL_CLASS_COUNT = (POOL_LAST_POWER - POOL_FIRST_POWER) * 4 + 1, POOL_MOST_BYTES = 128 << 20 };
static size_t poolLength(int class) { return ((size_t)1 << (POOL_FIRST_POWER + class / 4)) / 4 * (4 + class % 4); }
static int poolClass(size_t byteCount) {
    for (int class = 0; class < POOL_CLASS_COUNT; class++)
        if (poolLength(class) >= byteCount) return class;
    return -1;
}

@implementation SeamsQueue {
    id<MTLDevice> _device;
    // Changed and committed by the thread that commits or maps alone: a commit of it can take the kernel seconds.
    id<MTLResidencySet> _resident;
    // What became resident lately: a small set that is cheap to commit, moved into `_resident` in one go now and
    // then, with what is to be let go (`_removeLater`). A commit of `_resident` took 0.1 ms, in over half the commits.
    // Buffers of the layer's own that were given back and have run, kept resident for the next that asks for as
    // many bytes (`sharedBufferOf:`): the layer made and let go about 46 a frame, 13 MB.
    NSMutableArray<id<MTLBuffer>> *_pool[POOL_CLASS_COUNT];
    NSHashTable<id<MTLAllocation>> *_pooled;
    size_t _poolByteCount;
    id<MTLResidencySet> _young;
    NSMutableArray<id<MTLAllocation>> *_removeLater;
    size_t _bytesToRemoveLater;
    id<MTLSharedEvent> _finished;
    // Maps pages beside the work: `_mapped` has the number of the last mapping that is done.
    id<MTL4CommandQueue> _mappingQueue;
    id<MTLSharedEvent> _mapped;
    uint64_t _lastMapping, _lastMappingWaitedFor;
    // Oldest use first.
    NSMutableArray<SeamsOpenCommandBuffer *> *_closed;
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
    _young = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    _removeLater = [NSMutableArray new];
    if (_young) {
        [_metalQueue addResidencySet:_young];
        [_mappingQueue addResidencySet:_young];
    }
    _closed = [NSMutableArray new];
    _givenBack = [NSMutableArray new];
    _toAdd = [NSMutableArray new];
    _toRemove = [NSMutableArray new];
    _lock = OS_UNFAIR_LOCK_INIT;
    return self;
}

- (void)makeResident:(id<MTLAllocation>)allocation {
    os_unfair_lock_lock(&_lock);
    [_toAdd addObject:allocation];
    os_unfair_lock_unlock(&_lock);
}

- (nullable id<MTLBuffer>)sharedBufferOf:(NSUInteger)byteCount {
    int class = poolClass(byteCount);
    if (class < 0) return nil;
    os_unfair_lock_lock(&_lock);
    id<MTLBuffer> kept = _pool[class].lastObject;
    if (kept) {
        [_pool[class] removeLastObject];
        _poolByteCount -= kept.length;
    }
    os_unfair_lock_unlock(&_lock);
    if (kept) {
        // As Metal hands out a new one.
        memset(kept.contents, 0, byteCount);
        return kept;
    }
    id<MTLBuffer> made = [_device newBufferWithLength:poolLength(class) options:MTLResourceStorageModeShared];
    if (!made) return nil;
    os_unfair_lock_lock(&_lock);
    if (!_pooled) _pooled = [NSHashTable hashTableWithOptions:NSPointerFunctionsObjectPointerPersonality | NSPointerFunctionsStrongMemory];
    [_pooled addObject:made];
    [_toAdd addObject:made];
    os_unfair_lock_unlock(&_lock);
    return made;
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
    // Everything through the one set at once, but in way 2 of a trial: the second set was tried on 29 Dec (`young-1`)
    // and won nothing (-0.42 +- 0.39 ms): a commit of a small set costs about what one of the large set does.
    if (!_young || (!seamsSaves(2) && !_young.allocationCount && !_removeLater.count)) {
        bool isChanged = toRemove.count != 0;
        for (id<MTLAllocation> allocation in toAdd) {
            if ([_resident containsAllocation:allocation]) continue;
            [_resident addAllocation:allocation];
            isChanged = true;
            seamsCountResident(allocation, 0);
        }
        for (id<MTLAllocation> allocation in toRemove) {
            [_resident removeAllocation:allocation];
            seamsCountResident(allocation, 1);
        }
        seamsResidencyChanges[isChanged ? (toRemove.count ? (toAdd.count ? 2 : 1) : 0) : 3] += 1;
        if (!isChanged) return 0;
        const double from = CACurrentMediaTime();
        [_resident commit];
        return CACurrentMediaTime() - from;
    }
    enum { MOST_YOUNG = 256, MOST_TO_REMOVE = 128, MOST_BYTES_TO_REMOVE = 32 << 20 };
    bool isChanged = false;
    for (id<MTLAllocation> allocation in toAdd) {
        // Wanted again before it was let go.
        [_removeLater removeObjectIdenticalTo:allocation];
        if ([_resident containsAllocation:allocation] || [_young containsAllocation:allocation]) continue;
        [_young addAllocation:allocation];
        isChanged = true;
    }
    for (id<MTLAllocation> allocation in toRemove) {
        [_removeLater addObject:allocation];
        _bytesToRemoveLater += allocation.allocatedSize;
    }
    bool settles = _young.allocationCount >= MOST_YOUNG || _removeLater.count >= MOST_TO_REMOVE || _bytesToRemoveLater >= MOST_BYTES_TO_REMOVE ||
                   !seamsSaves(2);
    if (!isChanged && !settles) return 0;
    const double from = CACurrentMediaTime();
    if (settles) {
        for (id<MTLAllocation> allocation in _young.allAllocations) [_resident addAllocation:allocation];
        for (id<MTLAllocation> allocation in _removeLater) [_resident removeAllocation:allocation];
        [_resident commit];
        [_young removeAllAllocations];
        [_removeLater removeAllObjects];
        _bytesToRemoveLater = 0;
    }
    [_young commit];
    return CACurrentMediaTime() - from;
}

- (void)waitForMappings {
    if (_lastMappingWaitedFor == _lastMapping) return;
    [_metalQueue waitForEvent:_mapped value:_lastMapping];
    _lastMappingWaitedFor = _lastMapping;
}

- (nullable SeamsOpenCommandBuffer *)openCommandBuffer {
    uint64_t finished = _finished.signaledValue;
    SeamsOpenCommandBuffer *open = nil;
    os_unfair_lock_lock(&_lock);
    if (_closed.count && _closed.firstObject.lastUse <= finished) {
        open = _closed.firstObject;
        [_closed removeObjectAtIndex:0];
    }
    os_unfair_lock_unlock(&_lock);
    if (open) {
        [open.allocator reset];
    } else {
        id<MTL4CommandBuffer> commandBuffer = [_device newCommandBuffer];
        id<MTL4CommandAllocator> allocator = [_device newCommandAllocator];
        if (!commandBuffer || !allocator) return nil;
        open = [SeamsOpenCommandBuffer new];
        open.commandBuffer = commandBuffer;
        open.allocator = allocator;
    }
    open.begunAt = open.handedInAt = CACurrentMediaTime();
    open.shows = false;
    [open.commandBuffer beginCommandBufferWithAllocator:open.allocator];
    return open;
}

- (uint64_t)commit:(SeamsOpenCommandBuffer *)open {
    return [self commitInTheirOrder:@[ open ]];
}

// A count of 29 Dec: what enters and leaves the residency set, by kind (heap, buffer, texture, ray structure, other),
// with MiB, and commits of it that only added, only removed, did both, or had nothing new.
uint64_t seamsResidentCount[2][5], seamsResidentBytes[2][5], seamsResidencyChanges[4];
static void seamsCountResident(id<MTLAllocation> allocation, int leaves) {
    int kind = [allocation conformsToProtocol:@protocol(MTLHeap)] ? 0
               : [allocation conformsToProtocol:@protocol(MTLAccelerationStructure)] ? 3
               : [allocation conformsToProtocol:@protocol(MTLBuffer)] ? 1
               : [allocation conformsToProtocol:@protocol(MTLTexture)] ? 2 : 4;
    seamsResidentCount[leaves][kind] += 1;
    seamsResidentBytes[leaves][kind] += allocation.allocatedSize;
}

// A count of 29 Dec: nanoseconds of ending the buffers, letting go, residency, Metal's commit, the event.
uint64_t seamsCommitTimeOf[5], seamsResidencyCommits;

- (uint64_t)commitInTheirOrder:(NSArray<SeamsOpenCommandBuffer *> *)opens {
    uint64_t at = clock_gettime_nsec_np(CLOCK_UPTIME_RAW), then;
#define SEAMS_TOOK(part) (then = clock_gettime_nsec_np(CLOCK_UPTIME_RAW), seamsCommitTimeOf[part] += then - at, at = then)
    for (SeamsOpenCommandBuffer *open in opens) [open.commandBuffer endCommandBuffer];
    SEAMS_TOOK(0);
    os_unfair_lock_lock(&_lock);
    [self letGoOfWhatHasRun];
    os_unfair_lock_unlock(&_lock);
    SeamsBeforeACommit before = _saysItsStalls ? seamsMappedSinceTheLastCommit() : (SeamsBeforeACommit){0};
    SEAMS_TOOK(1);
    double residency = [self commitResidency];
    seamsResidencyCommits += residency > 0;
    before.residency += residency;
    SEAMS_TOOK(2);
    os_unfair_lock_lock(&_lock);
    uint64_t number = ++_lastCommit;
    os_unfair_lock_unlock(&_lock);

    SeamsOpenCommandBuffer *first = opens.firstObject;
    const double handedInAt = first.handedInAt, begunAt = first.begunAt, committedAt = CACurrentMediaTime();
    bool shows = false;
    for (SeamsOpenCommandBuffer *open in opens) shows = shows || open.shows;
    MTL4CommitOptions *options = [MTL4CommitOptions new];
    [options addFeedbackHandler:^(id<MTL4CommitFeedback> feedback) {
        if (feedback.error) [self keepError:feedback.error ofCommit:number];
        else [self theGpuWorkedOn:number from:feedback.GPUStartTime to:feedback.GPUEndTime handedIn:handedInAt begun:begunAt committed:committedAt before:before shows:shows];
    }];
    enum { MOST_AT_ONCE = 64 };
    [self waitForMappings];
    if (opens.count <= MOST_AT_ONCE) {
        __unsafe_unretained id<MTL4CommandBuffer> commandBuffers[MOST_AT_ONCE];
        for (NSUInteger index = 0; index < opens.count; index++) commandBuffers[index] = opens[index].commandBuffer;
        [_metalQueue commit:commandBuffers count:opens.count options:options];
    } else {
        // More than fit: all but the last without feedback, in their order, and the last tells when all have run.
        for (NSUInteger index = 0; index + 1 < opens.count; index++) {
            id<MTL4CommandBuffer> commandBuffer = opens[index].commandBuffer;
            [_metalQueue commit:&commandBuffer count:1];
        }
        id<MTL4CommandBuffer> last = opens.lastObject.commandBuffer;
        [_metalQueue commit:&last count:1 options:options];
    }
    SEAMS_TOOK(3);
    [_metalQueue signalEvent:_finished value:number];
    SEAMS_TOOK(4);

    os_unfair_lock_lock(&_lock);
    for (SeamsOpenCommandBuffer *open in opens) {
        open.lastUse = number;
        [_closed addObject:open];
    }
    os_unfair_lock_unlock(&_lock);
    return number;
}

- (void)discard:(SeamsOpenCommandBuffer *)open {
    [open.commandBuffer endCommandBuffer];
    os_unfair_lock_lock(&_lock);
    [_closed insertObject:open atIndex:0];
    os_unfair_lock_unlock(&_lock);
}

// Under the lock.
- (void)letGoOfWhatHasRun {
    uint64_t finished = _finished.signaledValue;
    NSUInteger count = 0;
    while (count < _givenBack.count && _givenBack[count]->lastCommit <= finished) {
        id<MTLAllocation> allocation = _givenBack[count]->allocation;
        count += 1;
        if ([_pooled containsObject:allocation]) {
            id<MTLBuffer> buffer = (id<MTLBuffer>)allocation;
            int class = poolClass(buffer.length);
            if (seamsSaves(4) && class >= 0 && _poolByteCount + buffer.length <= POOL_MOST_BYTES) {
                if (!_pool[class]) _pool[class] = [NSMutableArray new];
                [_pool[class] addObject:buffer];
                _poolByteCount += buffer.length;
                continue;
            }
            [_pooled removeObject:allocation];
        }
        [_toRemove addObject:allocation];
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
    return _finished.signaledValue;
}

- (bool)waitForCommit:(uint64_t)number milliseconds:(uint64_t)milliseconds {
    return [_finished waitUntilSignaledValue:number timeoutMS:milliseconds];
}
@end
