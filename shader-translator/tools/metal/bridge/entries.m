// The table Wine calls through (`__wine_unix_call`), in the order of bridge.rs's `Call`, and its
// first entry.
#import <Metal/Metal.h>
#include "converter.h"
#include "dualsense.h"
#include "entries.h"
#include "program-cache.h"

static int family_of_the_gpu(void)
{
    id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
    for (int family = MTLGPUFamilyApple10; gpu && family >= MTLGPUFamilyApple1; family--)
        if ([gpu supportsFamily:(MTLGPUFamily)family]) return family;
    return 0;
}

static uint32_t init(void *p)
{
    struct init_args *a = p;
    a->ok = 0;
    if (a->abi != ABI) {
        snprintf(a->err, sizeof a->err, "the library has ABI %d and the caller %llu: rebuild both", ABI, a->abi);
        return 0;
    }
    @autoreleasepool {
        int family = family_of_the_gpu();
        if (!family) {
            snprintf(a->err, sizeof a->err, "no Metal device of Apple's");
            return 0;
        }
        // Without this macOS may put the game to sleep as an app nobody looks at.
        static id<NSObject> activity;
        if (!activity)
            activity = [NSProcessInfo.processInfo
                beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical
                                  reason:@"WinMac frame loop"];
        convert_for_family(family);
        a->cache[sizeof a->cache - 1] = 0;
        if (a->cache[0]) keep_converted_programs_in(@(a->cache));
        a->samplers_have_a_bias = family >= MTLGPUFamilyApple10;
        a->ok = 1;
    }
    return 0;
}

__attribute__((visibility("default"))) uint32_t (*const __wine_unix_call_funcs[])(void *) = {
    init,
    converted_program,
    rectangle_stages,
    alias_title_memory,
    detach_title_memory,
    poll_mouse,
    wm_dualsense_call,
    set_thread_qos,
};
