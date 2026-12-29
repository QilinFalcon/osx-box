// Entry: how much macOS gives the calling thread.
#include "entries.h"
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <pthread.h>

// Its quality of service, and with `rt_period_ns` the time limits of a sound thread. Where the
// class is refused and no limits are asked, the highest importance in its place.
uint32_t set_thread_qos(void *p)
{
    struct thread_qos_args *a = p;
    thread_t self = pthread_mach_thread_np(pthread_self());
    int refused = pthread_set_qos_class_self_np((qos_class_t)a->qos_class, 0);
    kern_return_t kr = KERN_SUCCESS;
    if (a->rt_period_ns) {
        mach_timebase_info_data_t base;
        mach_timebase_info(&base);
        double ticks = (double)base.denom / base.numer;
        thread_time_constraint_policy_data_t limits = {
            .period = (uint32_t)(a->rt_period_ns * ticks),
            .computation = (uint32_t)(a->rt_comp_ns * ticks),
            .constraint = (uint32_t)(a->rt_constraint_ns * ticks),
            .preemptible = 1,
        };
        kr = thread_policy_set(self, THREAD_TIME_CONSTRAINT_POLICY, (thread_policy_t)&limits, THREAD_TIME_CONSTRAINT_POLICY_COUNT);
    } else if (refused) {
        thread_precedence_policy_data_t highest = {.importance = 31};
        kr = thread_policy_set(self, THREAD_PRECEDENCE_POLICY, (thread_policy_t)&highest, THREAD_PRECEDENCE_POLICY_COUNT);
    }
    a->qos_rc = (u64)(int64_t)refused;
    a->rt_kr = (u64)(int64_t)kr;
    a->ok = !refused || kr == KERN_SUCCESS;
    return 0;
}
