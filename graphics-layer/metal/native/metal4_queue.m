#import "metal4_queue.h"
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
    [open.commandBuffer endCommandBuffer];
    os_unfair_lock_lock(&_lock);
    [self letGoOfWhatHasRun];
    os_unfair_lock_unlock(&_lock);
    SeamsBeforeACommit before = _saysItsStalls ? seamsMappedSinceTheLastCommit() : (SeamsBeforeACommit){0};
    before.residency += [self commitResidency];
    os_unfair_lock_lock(&_lock);
    uint64_t number = ++_lastCommit;
    os_unfair_lock_unlock(&_lock);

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
    return _finished.signaledValue;
}

- (bool)waitForCommit:(uint64_t)number milliseconds:(uint64_t)milliseconds {
    return [_finished waitUntilSignaledValue:number timeoutMS:milliseconds];
}
@end
