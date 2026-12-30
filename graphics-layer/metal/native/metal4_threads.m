#import "metal4_threads.h"
#import "metal4_pass_steps.h"
#import <QuartzCore/QuartzCore.h>
#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <os/lock.h>
#include <pthread.h>
#include <pthread/qos.h>
#include <stdlib.h>
#include <unistd.h>

// A flavour of proc_pidinfo that the SDK's header leaves out: a thread's time and cycles on each kind of core, the
// fastest kind first (read on the M6: Super, Performance, Efficiency).
enum { THREAD_COUNTS = 34, MOST_KINDS = 8 };
typedef struct {
    uint64_t instructions, cycles, userTime, systemTime, energy;
} CountsOfAKind;
typedef struct {
    uint16_t count, reserved0;
    uint32_t reserved1;
    CountsOfAKind kinds[MOST_KINDS];
} ThreadCounts;

// GRAPHICS_LAYER_THREADS_FIRST=<parts of names, | between>: the game's threads so named rank above the others,
// except in way 1 of a trial. On by default since 29 Dec for the threads that record and submit a frame. The game asks for cores of their own for its recorders (a mask of five cores) and gives
// its render thread a rank BELOW the others; macOS takes no mask, and Wine's server turns the rank into a Mach
// importance (which takes a thread out of the classes of service: so the rank is given the same way here).
enum { MOST_FIRST = 24, IMPORTANCE_OF_THE_FIRST = 16 };
static struct {
    thread_act_t thread;
    integer_t asBefore;
    bool isRaised;
} firstOnes[MOST_FIRST];
static size_t firstCount;
static os_unfair_lock firstLock = OS_UNFAIR_LOCK_INIT;

void seamsAThreadOfTheGameBegins(const char *name) {
    // Unset: the render thread, its five recorders and the thread that submits (the game's own name for it is the
    // hash ee295129). Set and empty: none.
    const char *asked = getenv("GRAPHICS_LAYER_THREADS_FIRST");
    if (!asked) asked = "render|Subrender|ee295129";
    char parts[256];
    strlcpy(parts, asked, sizeof parts);
    bool isOne = false;
    for (char *rest = parts, *part; (part = strsep(&rest, "|"));) isOne |= *part && strstr(name, part);
    if (!isOne) return;
    thread_precedence_policy_data_t now = {0};
    mach_msg_type_number_t size = THREAD_PRECEDENCE_POLICY_COUNT;
    boolean_t theDefault = FALSE;
    const thread_act_t thread = mach_thread_self();
    thread_policy_get(thread, THREAD_PRECEDENCE_POLICY, (thread_policy_t)&now, &size, &theDefault);
    os_unfair_lock_lock(&firstLock);
    if (firstCount < MOST_FIRST) {
        firstOnes[firstCount].thread = thread;
        firstOnes[firstCount++].asBefore = now.importance;
    }
    os_unfair_lock_unlock(&firstLock);
}

static void rank(void) {
    const bool wanted = seamsWayOfTheTrial != 1;
    os_unfair_lock_lock(&firstLock);
    for (size_t index = 0; index < firstCount; index++) {
        if (wanted == firstOnes[index].isRaised) continue;
        thread_precedence_policy_data_t policy = {.importance = wanted ? IMPORTANCE_OF_THE_FIRST : firstOnes[index].asBefore};
        thread_policy_set(firstOnes[index].thread, THREAD_PRECEDENCE_POLICY, (thread_policy_t)&policy, THREAD_PRECEDENCE_POLICY_COUNT);
        firstOnes[index].isRaised = wanted;
    }
    os_unfair_lock_unlock(&firstLock);
}

// GRAPHICS_LAYER_THREADS=<file>: every thread of the process, every 256 shown frames: its rank and what it has run on
// each kind of core since it began.
static void say(FILE *file) {
    static mach_timebase_info_data_t base;
    if (!base.denom) mach_timebase_info(&base);
    thread_act_array_t threads;
    mach_msg_type_number_t count;
    if (task_threads(mach_task_self(), &threads, &count) != KERN_SUCCESS) return;
    const double at = CACurrentMediaTime(), toMs = (double)base.numer / base.denom / 1e6;
    for (mach_msg_type_number_t index = 0; index < count; index++) {
        thread_identifier_info_data_t identity;
        thread_extended_info_data_t more;
        mach_msg_type_number_t identitySize = THREAD_IDENTIFIER_INFO_COUNT, moreSize = THREAD_EXTENDED_INFO_COUNT;
        ThreadCounts counts = {0};
        if (thread_info(threads[index], THREAD_IDENTIFIER_INFO, (thread_info_t)&identity, &identitySize) == KERN_SUCCESS &&
            thread_info(threads[index], THREAD_EXTENDED_INFO, (thread_info_t)&more, &moreSize) == KERN_SUCCESS &&
            proc_pidinfo(getpid(), THREAD_COUNTS, identity.thread_id, &counts, sizeof counts) > 0) {
            pthread_t thread = pthread_from_mach_thread_np(threads[index]);
            qos_class_t qos = QOS_CLASS_UNSPECIFIED;
            int relative = 0;
            if (thread) pthread_get_qos_class_np(thread, &qos, &relative);
            fprintf(file, "%.3f,%llu,%s,%#x,%d,%d", at, identity.thread_id, more.pth_name, qos, more.pth_priority, more.pth_curpri);
            for (int kind = 0; kind < 3; kind++)
                fprintf(file, ",%.1f,%.0f", (counts.kinds[kind].userTime + counts.kinds[kind].systemTime) * toMs, counts.kinds[kind].cycles / 1e6);
            fprintf(file, ",%llu\n", (unsigned long long)seamsWayOfTheTrial);
        }
        mach_port_deallocate(mach_task_self(), threads[index]);
    }
    vm_deallocate(mach_task_self(), (vm_address_t)threads, count * sizeof(thread_act_t));
    fflush(file);
}

void seamsLookAtTheThreads(void) {
    static FILE *file;
    static dispatch_once_t once;
    static uint64_t shows;
    dispatch_once(&once, ^{
        const char *path = getenv("GRAPHICS_LAYER_THREADS");
        file = path ? fopen(path, "w") : NULL;
        if (file) fputs("at s,thread,name,qos,priority,priority now,super ms,super Mcycles,performance ms,performance Mcycles,efficiency ms,efficiency Mcycles,way\n", file);
    });
    rank();
    if (file && shows++ % 256 == 0) say(file);
}
