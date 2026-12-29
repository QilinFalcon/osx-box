// What does a second MTL4CommandQueue cost in memory? Bounded: 4 queues, tiny work, 30 s.
#import <Metal/Metal.h>
#import <IOKit/IOKitLib.h>
#import <mach/mach.h>
static id<MTLDevice> d; static id<MTLComputePipelineState> p; static id<MTLBuffer> b;
static long gpu(NSString *k){io_iterator_t i;long r=0;IOServiceGetMatchingServices(kIOMainPortDefault,IOServiceMatching("IOAccelerator"),&i);io_object_t s;while((s=IOIteratorNext(i))){CFTypeRef c=IORegistryEntryCreateCFProperty(s,CFSTR("PerformanceStatistics"),NULL,0);if(c){r+=[((__bridge NSDictionary*)c)[k] longValue];CFRelease(c);}IOObjectRelease(s);}IOObjectRelease(i);return r>>20;}
static void say(const char *w){usleep(700000);vm_statistics64_data_t v;mach_msg_type_number_t n=HOST_VM_INFO64_COUNT;host_statistics64(mach_host_self(),HOST_VM_INFO64,(host_info64_t)&v,&n);task_vm_info_data_t t;mach_msg_type_number_t m=TASK_VM_INFO_COUNT;task_info(mach_task_self(),TASK_VM_INFO,(task_info_t)&t,&m);
 printf("%-46s wired %6ld MB | GPU in use %5ld alloc %5ld MB | this process %5llu MB | device says %4lu MB\n",w,(long)((v.wire_count*(uint64_t)vm_page_size)>>20),gpu(@"In use system memory"),gpu(@"Alloc system memory"),t.phys_footprint>>20,(unsigned long)d.currentAllocatedSize>>20);}
static void work(id<MTL4CommandQueue> q){static uint64_t v;id<MTLSharedEvent> e=[d newSharedEvent];id<MTL4CommandAllocator> a=[d newCommandAllocator];id<MTL4CommandBuffer> c=[d newCommandBuffer];MTL4ArgumentTableDescriptor *ad=[MTL4ArgumentTableDescriptor new];ad.maxBufferBindCount=1;id<MTL4ArgumentTable> t=[d newArgumentTableWithDescriptor:ad error:nil];[t setAddress:b.gpuAddress atIndex:0];
 [c beginCommandBufferWithAllocator:a];id<MTL4ComputeCommandEncoder> x=[c computeCommandEncoder];[x setComputePipelineState:p];[x setArgumentTable:t];[x dispatchThreads:MTLSizeMake(65536,1,1) threadsPerThreadgroup:MTLSizeMake(64,1,1)];[x endEncoding];[c endCommandBuffer];[q commit:&c count:1];[q signalEvent:e value:++v];if(![e waitUntilSignaledValue:v timeoutMS:3000]){printf("timeout\n");exit(1);}}
int main(void){@autoreleasepool{alarm(30);d=MTLCreateSystemDefaultDevice();NSError*er=nil;say("device");
 id<MTLLibrary> l=[d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal; kernel void k(device float*o [[buffer(0)]],uint i [[thread_position_in_grid]]){threadgroup_barrier(mem_flags::mem_none);float a[256];for(int n=0;n<256;n++)a[n]=o[(i+n)&65535]*n;float s=0;for(int n=0;n<256;n++)s+=a[(n*7+int(o[i&65535]))&255];o[i]=s;}" options:nil error:&er];
 p=[d newComputePipelineStateWithFunction:[l newFunctionWithName:@"k"] error:&er];b=[d newBufferWithLength:65536*4 options:MTLResourceStorageModeShared];MTLResidencySetDescriptor*rd=[MTLResidencySetDescriptor new];id<MTLResidencySet> r=[d newResidencySetWithDescriptor:rd error:&er];[r addAllocation:b];[r commit];if(!p){NSLog(@"%@",er);return 1;}
 id<MTL4CommandQueue> q1=[d newMTL4CommandQueue];[q1 addResidencySet:r];say("queue 1 made");for(int i=0;i<20;i++)work(q1);say("queue 1 worked (spilling dispatches)");
 id<MTL4CommandQueue> q2=[d newMTL4CommandQueue];[q2 addResidencySet:r];say("queue 2 made");
 id<MTLSharedEvent> e=[d newSharedEvent];[q2 signalEvent:e value:1];[e waitUntilSignaledValue:1 timeoutMS:3000];
 id<MTLBuffer> sp=[d newBufferWithLength:64<<20 options:MTLResourceStorageModePrivate placementSparsePageSize:MTLSparsePageSize16];MTLHeapDescriptor*hd=[MTLHeapDescriptor new];hd.type=MTLHeapTypePlacement;hd.storageMode=MTLStorageModePrivate;hd.size=64<<20;hd.maxCompatiblePlacementSparsePageSize=MTLSparsePageSize16;id<MTLHeap> h=[d newHeapWithDescriptor:hd];
 [r addAllocation:h];[r addAllocation:sp];[r commit];MTL4UpdateSparseBufferMappingOperation o={.mode=MTLSparseTextureMappingModeMap,.bufferRange=NSMakeRange(0,4096),.heapOffset=0};say("  + a 64 MB heap and a sparse buffer");
 for(int i=0;i<50;i++)[q2 updateBufferMappings:sp heap:h operations:&o count:1];[q2 signalEvent:e value:2];printf("mapped: %d\n",[e waitUntilSignaledValue:2 timeoutMS:3000]);say("queue 2 only maps pages, as ours does");
 for(int i=0;i<20;i++)work(q2);say("queue 2 dispatches too");
 id<MTL4CommandQueue> q3=[d newMTL4CommandQueue];[q3 addResidencySet:r];for(int i=0;i<20;i++)work(q3);say("queue 3 dispatches");
}}
