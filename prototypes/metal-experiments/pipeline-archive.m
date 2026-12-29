// What an archive of finished GPU code saves: compute pipelines of kept programs, built with a serializer
// that is written to a file, then, in a process of its own, looked up there or built again.
//   [SKIP=<files>] pipeline-archive <folder of programs> <archive> <count> build|lookup|only|again
// build: a compiler with a serializer; lookup: lookupArchives; only: from the archive itself; again: neither.
// Compiles only; no work is given to the GPU.
#import <Metal/Metal.h>
#import <mach/mach.h>
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }
static double footprint(void) {
    task_vm_info_data_t info; mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count); return info.phys_footprint / 1048576.0;
}
static int byNumber(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }
int main(int argc, char **argv) { @autoreleasepool {
    if (argc < 5) return 1;
    alarm(100);
    id<MTLDevice> device = MTLCreateSystemDefaultDevice(); device.shouldMaximizeConcurrentCompilation = YES;
    NSString *folder = @(argv[1]), *mode = @(argv[4]); NSURL *file = [NSURL fileURLWithPath:@(argv[2])]; int wanted = atoi(argv[3]); NSError *error = nil;
    NSMutableArray *functions = [NSMutableArray new]; int skip = getenv("SKIP") ? atoi(getenv("SKIP")) : 0;
    for (NSString *name in [[NSFileManager.defaultManager contentsOfDirectoryAtPath:folder error:nil] sortedArrayUsingSelector:@selector(compare:)]) { @autoreleasepool {
        if ((int)functions.count >= wanted) break; if (skip-- > 0) continue;
        NSData *data = [NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:name]];
        NSRange at = [data rangeOfData:[NSData dataWithBytes:"MTLB" length:4] options:0 range:NSMakeRange(0, data.length)];
        if (at.location == NSNotFound || at.location + 24 > data.length) continue;
        uint64_t size; memcpy(&size, (char *)data.bytes + at.location + 16, 8); if (at.location + size > data.length) continue;
        id<MTLLibrary> library = [device newLibraryWithData:dispatch_data_create((char *)data.bytes + at.location, size, NULL, DISPATCH_DATA_DESTRUCTOR_DEFAULT) error:nil];
        for (NSString *function in library.functionNames) if ([library newFunctionWithName:function].functionType == MTLFunctionTypeKernel) {
            MTL4LibraryFunctionDescriptor *d = [MTL4LibraryFunctionDescriptor new]; d.library = library; d.name = function; [functions addObject:d]; break; }
    } }
    MTL4PipelineDataSetSerializerDescriptor *sd = [MTL4PipelineDataSetSerializerDescriptor new]; sd.configuration = MTL4PipelineDataSetSerializerConfigurationCaptureBinaries;
    id<MTL4PipelineDataSetSerializer> serializer = [mode isEqual:@"build"] ? [device newPipelineDataSetSerializerWithDescriptor:sd] : nil;
    MTL4CompilerDescriptor *cd = [MTL4CompilerDescriptor new]; cd.pipelineDataSetSerializer = serializer;
    id<MTL4Compiler> compiler = [device newCompilerWithDescriptor:cd error:&error];
    double t = now(); BOOL reads = [mode isEqual:@"lookup"] || [mode isEqual:@"only"];
    id<MTL4Archive> archive = reads ? [device newArchiveWithURL:file error:&error] : nil;
    if (reads) printf("opened in %.1f ms %s\n", now() - t, error ? error.localizedDescription.UTF8String : "");
    MTL4CompilerTaskOptions *options = [MTL4CompilerTaskOptions new]; if (archive) options.lookupArchives = @[ archive ];
    int count = (int)functions.count; double *each = calloc(count, 8); __block _Atomic int failed = 0; double before = footprint(); t = now();
    dispatch_queue_t queue = dispatch_queue_create("", DISPATCH_QUEUE_CONCURRENT); dispatch_semaphore_t room = dispatch_semaphore_create(6); dispatch_group_t group = dispatch_group_create();
    for (int i = 0; i < count; i++) { dispatch_semaphore_wait(room, DISPATCH_TIME_FOREVER); dispatch_group_async(group, queue, ^{ @autoreleasepool {
        MTL4ComputePipelineDescriptor *d = [MTL4ComputePipelineDescriptor new]; d.computeFunctionDescriptor = functions[i]; NSError *why = nil; double s = now();
        id made = [mode isEqual:@"only"] ? [archive newComputePipelineStateWithDescriptor:d error:&why] : [compiler newComputePipelineStateWithDescriptor:d compilerTaskOptions:options error:&why];
        each[i] = now() - s; if (!made && !failed++) printf("%s\n", why.localizedDescription.UTF8String); } dispatch_semaphore_signal(room); }); }
    dispatch_group_wait(group, DISPATCH_TIME_FOREVER); double all = now() - t; qsort(each, count, 8, byNumber); if (!count) return 2;
    printf("%s: %d pipelines, %d failed, %.0f ms on 6 threads; each: middle %.2f, 99th %.2f, longest %.1f ms; memory %+.0f MB\n", argv[4], count, failed, all, each[count / 2], each[count * 99 / 100], each[count - 1], footprint() - before);
    if (serializer) { t = now(); BOOL ok = [serializer serializeAsArchiveAndFlushToURL:file error:&error]; printf("written %d in %.0f ms, %.1f MB %s\n", ok, now() - t, [NSFileManager.defaultManager attributesOfItemAtPath:file.path error:nil].fileSize / 1048576.0, error ? error.localizedDescription.UTF8String : ""); }
} return 0; }
