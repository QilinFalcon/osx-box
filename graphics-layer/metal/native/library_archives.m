#import "library_archives.h"
#import "metal4_capture.h"
#import <stdatomic.h>
#import <sys/sysctl.h>

// A serializer holds what it has captured in memory until it is written.
enum { PIPELINES_IN_AN_ARCHIVE = 1000 };

// One compiler and what it has built since the last archive.
@interface SeamsBuilder : NSObject {
@public
    id<MTL4Compiler> compiler;
    id<MTL4PipelineDataSetSerializer> serializer;
    dispatch_group_t atWork;
    _Atomic uint64_t builtCount;
}
@end
@implementation SeamsBuilder
@end

static id<MTLDevice> device;
static NSLock *lock;
// Under the lock.
static SeamsBuilder *builder;
static NSArray<id<MTL4Archive>> *archives;
static NSURL *folder;
static uint64_t nextNumber;
static dispatch_group_t beingWritten;
static _Atomic uint64_t builtCount;
static _Atomic bool isOneLost;

static SeamsBuilder *newBuilder(BOOL keeps) {
    SeamsBuilder *made = [SeamsBuilder new];
    MTL4CompilerDescriptor *descriptor = [MTL4CompilerDescriptor new];
    if (keeps) {
        MTL4PipelineDataSetSerializerDescriptor *captured = [MTL4PipelineDataSetSerializerDescriptor new];
        captured.configuration = MTL4PipelineDataSetSerializerConfigurationCaptureBinaries;
        made->serializer = [device newPipelineDataSetSerializerWithDescriptor:captured];
        descriptor.pipelineDataSetSerializer = made->serializer;
    }
    made->compiler = [device newCompilerWithDescriptor:descriptor error:nil];
    made->atWork = dispatch_group_create();
    return made->compiler ? made : nil;
}

BOOL graphics_layer_library_archives_use(id<MTLDevice> theDevice) {
    device = theDevice;
    lock = [NSLock new];
    archives = @[];
    beingWritten = dispatch_group_create();
    builder = newBuilder(NO);
    return builder != nil;
}

// Takes the builder out of use and puts its archive on the disk, whole or not at all.
static void writeArchive(SeamsBuilder *full, NSURL *file) {
    dispatch_group_wait(full->atWork, DISPATCH_TIME_FOREVER);
    NSError *error = nil;
    NSURL *beside = [file URLByAppendingPathExtension:@"new"];
    BOOL isWritten = [full->serializer serializeAsArchiveAndFlushToURL:beside error:&error] &&
                     [NSFileManager.defaultManager moveItemAtURL:beside toURL:file error:&error];
    id<MTL4Archive> archive = isWritten ? [device newArchiveWithURL:file error:&error] : nil;
    if (archive) {
        [lock lock];
        archives = [archives arrayByAddingObject:archive];
        [lock unlock];
    } else {
        isOneLost = true;
        fprintf(stderr, "graphics layer: an archive of pipelines is not kept: %s\n", error.localizedDescription.UTF8String);
    }
    dispatch_group_leave(beingWritten);
}

// The lock is held. Nil: nothing to write.
static SeamsBuilder *takeFullBuilder(uint64_t leastCount, NSURL **file) {
    if (!folder || builder->builtCount < leastCount) return nil;
    SeamsBuilder *fresh = newBuilder(YES);
    if (!fresh) return nil;
    SeamsBuilder *full = builder;
    builder = fresh;
    *file = [folder URLByAppendingPathComponent:[NSString stringWithFormat:@"%06llu.archive", nextNumber++]];
    dispatch_group_enter(beingWritten);
    return full;
}

static id finished(id (^find)(id<MTL4Archive>), id (^build)(id<MTL4Compiler>)) {
    [lock lock];
    NSArray<id<MTL4Archive>> *kept = archives;
    [lock unlock];
    for (id<MTL4Archive> archive in kept) {
        id found = find(archive);
        if (found) return found;
    }
    [lock lock];
    SeamsBuilder *mine = builder;
    dispatch_group_enter(mine->atWork);
    [lock unlock];
    id made = build(mine->compiler);
    if (made) {
        mine->builtCount++;
        builtCount++;
    }
    dispatch_group_leave(mine->atWork);
    NSURL *file = nil;
    [lock lock];
    SeamsBuilder *full = takeFullBuilder(PIPELINES_IN_AN_ARCHIVE, &file);
    [lock unlock];
    if (full) writeArchive(full, file);
    return made;
}

id<MTLComputePipelineState> graphics_layer_finished_compute_pipeline(MTL4ComputePipelineDescriptor *descriptor, NSError **error) {
    __block NSError *why = nil;
    id made = finished(^id(id<MTL4Archive> archive) {
        return [archive newComputePipelineStateWithDescriptor:descriptor error:nil];
    }, ^id(id<MTL4Compiler> compiler) {
        NSError *said = nil;
        id built = [compiler newComputePipelineStateWithDescriptor:descriptor compilerTaskOptions:nil error:&said];
        why = said;
        return built;
    });
    if (!made) *error = why;
    return made;
}

id<MTLRenderPipelineState> graphics_layer_finished_render_pipeline(MTL4PipelineDescriptor *descriptor, NSError **error) {
    __block NSError *why = nil;
    id made = finished(^id(id<MTL4Archive> archive) {
        return [archive newRenderPipelineStateWithDescriptor:descriptor error:nil];
    }, ^id(id<MTL4Compiler> compiler) {
        NSError *said = nil;
        id built = [compiler newRenderPipelineStateWithDescriptor:descriptor compilerTaskOptions:nil error:&said];
        why = said;
        return built;
    });
    if (!made) *error = why;
    return made;
}

static NSString *nameOfThisMac(void) {
    char system[64] = "";
    size_t byteCount = sizeof system - 1;
    if (sysctlbyname("kern.osversion", system, &byteCount, NULL, 0)) return nil;
    return [[NSString stringWithFormat:@"%@-%s", device.name, system] stringByReplacingOccurrencesOfString:@" " withString:@"-"];
}

int32_t graphics_layer_library_keep_archives(void *words) {
    SeamsLibraryArchives *asked = words;
    asked->areKept = asked->lostCount = 0;
    // Metal captures no frame of a process that has opened an archive.
    if (graphics_layer_metal4_captures_are_asked_for()) return 0;
    @autoreleasepool {
        NSFileManager *files = NSFileManager.defaultManager;
        NSString *name = nameOfThisMac();
        if (!name) return 0;
        NSURL *all = [NSURL fileURLWithPath:@(asked->folder) isDirectory:YES];
        NSURL *ours = [all URLByAppendingPathComponent:name isDirectory:YES];
        if (![files createDirectoryAtURL:ours withIntermediateDirectories:YES attributes:nil error:nil]) return 0;
        for (NSString *other in [files contentsOfDirectoryAtPath:all.path error:nil])
            if ([other hasPrefix:@"Apple-"] && ![other isEqual:name])
                [files removeItemAtURL:[all URLByAppendingPathComponent:other] error:nil];
        NSMutableArray<id<MTL4Archive>> *found = [NSMutableArray new];
        uint64_t next = 0;
        for (NSString *file in [[files contentsOfDirectoryAtPath:ours.path error:nil] sortedArrayUsingSelector:@selector(compare:)]) {
            BOOL isHalfWritten = [file hasSuffix:@".archive.new"];
            if (!isHalfWritten && ![file hasSuffix:@".archive"]) continue;
            NSURL *at = [ours URLByAppendingPathComponent:file];
            id<MTL4Archive> archive = isHalfWritten ? nil : [device newArchiveWithURL:at error:nil];
            if (archive) {
                [found addObject:archive];
                next = MAX(next, (uint64_t)file.longLongValue + 1);
            } else {
                asked->lostCount += !isHalfWritten;
                [files removeItemAtURL:at error:nil];
            }
        }
        SeamsBuilder *keeps = newBuilder(YES);
        if (!keeps) return 0;
        [lock lock];
        folder = ours;
        archives = found;
        nextNumber = next;
        builder = keeps;
        [lock unlock];
        strlcpy(asked->name, name.UTF8String, sizeof asked->name);
        asked->areKept = 1;
    }
    return 0;
}

int32_t graphics_layer_library_write_archives(void *words) {
    SeamsLibraryArchivesWritten *said = words;
    @autoreleasepool {
        NSURL *file = nil;
        [lock lock];
        SeamsBuilder *full = takeFullBuilder(1, &file);
        [lock unlock];
        if (full) writeArchive(full, file);
        dispatch_group_wait(beingWritten, DISPATCH_TIME_FOREVER);
        said->builtCount = builtCount;
        said->allAreKept = folder && !isOneLost;
    }
    return 0;
}
