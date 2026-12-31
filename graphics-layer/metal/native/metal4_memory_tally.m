#import "metal4_memory_tally.h"
#import <mach/mach.h>
#import <objc/runtime.h>
#import <stdatomic.h>

static const char *const NAMES[SeamsMemoryKindCount] = {
    "sections", "ranges", "over the game's pages", "targets", "targets over buffers", "streamed textures", "tile heaps",
    "heap textures", "staging", "upload blocks", "scratch", "ray structures", "shared buffers", "frames between", "screen",
    "heaps of targets that take turns",
};

static _Atomic int64_t standingBytes[SeamsMemoryKindCount];
static _Atomic int64_t standingCount[SeamsMemoryKindCount];
static _Atomic int64_t madeCount[SeamsMemoryKindCount];
static FILE *report;
static id<MTLDevice> deviceOfTheReport;
static dispatch_source_t timer;

@interface SeamsMemoryCounted : NSObject
@end

@implementation SeamsMemoryCounted {
  @public
    SeamsMemoryKind _kind;
    int64_t _byteCount;
}
- (void)dealloc {
    atomic_fetch_sub_explicit(&standingBytes[_kind], _byteCount, memory_order_relaxed);
    atomic_fetch_sub_explicit(&standingCount[_kind], 1, memory_order_relaxed);
}
@end

static NSHashTable<id<MTL4CommandAllocator>> *allocators;
static NSLock *allocatorsLock;

static void writeALine(void) {
    task_vm_info_data_t info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    uint64_t footprint = task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) == KERN_SUCCESS ? info.phys_footprint : 0;
    static CFAbsoluteTime begun;
    if (begun == 0) begun = CFAbsoluteTimeGetCurrent();
    fprintf(report, "at %.0f s: footprint %llu MiB, the device says %llu MiB", CFAbsoluteTimeGetCurrent() - begun, footprint >> 20,
            (uint64_t)deviceOfTheReport.currentAllocatedSize >> 20);
    for (int kind = 0; kind < SeamsMemoryKindCount; kind++) {
        fprintf(report, "; %s %lld MiB in %lld (made %lld)", NAMES[kind], (long long)(atomic_load(&standingBytes[kind]) >> 20),
                (long long)atomic_load(&standingCount[kind]), (long long)atomic_load(&madeCount[kind]));
    }
    [allocatorsLock lock];
    uint64_t held = 0, most = 0;
    NSArray<id<MTL4CommandAllocator>> *standing = allocators.allObjects;
    [allocatorsLock unlock];
    for (id<MTL4CommandAllocator> allocator in standing) {
        uint64_t one = allocator.allocatedSize;
        held += one;
        most = MAX(most, one);
    }
    fprintf(report, "; command allocators %llu MiB in %lu, the largest %llu MiB", held >> 20, (unsigned long)standing.count, most >> 20);
    fputc('\n', report);
    fflush(report);
}

static bool isAsked(id<MTLDevice> device) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        const char *name = getenv("GRAPHICS_LAYER_MEMORY_REPORT");
        if (!name || !*name || !(report = fopen(name, "w"))) return;
        deviceOfTheReport = device;
        allocators = [NSHashTable weakObjectsHashTable];
        allocatorsLock = [NSLock new];
        timer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
        dispatch_source_set_timer(timer, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC), 10 * NSEC_PER_SEC, NSEC_PER_SEC);
        dispatch_source_set_event_handler(timer, ^{ writeALine(); });
        dispatch_resume(timer);
    });
    return report != NULL;
}

void seamsMemoryNote(SeamsMemoryKind kind, id made, id<MTLDevice> device, uint64_t byteCount) {
    if (!made || !isAsked(device)) return;
    SeamsMemoryCounted *counted = [SeamsMemoryCounted new];
    counted->_kind = kind;
    counted->_byteCount = (int64_t)byteCount;
    atomic_fetch_add_explicit(&standingBytes[kind], (int64_t)byteCount, memory_order_relaxed);
    atomic_fetch_add_explicit(&standingCount[kind], 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&madeCount[kind], 1, memory_order_relaxed);
    objc_setAssociatedObject(made, (__bridge void *)counted, counted, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

void seamsMemoryWatchAnAllocator(id<MTL4CommandAllocator> allocator, id<MTLDevice> device) {
    if (!allocator || !isAsked(device)) return;
    [allocatorsLock lock];
    [allocators addObject:allocator];
    [allocatorsLock unlock];
}
