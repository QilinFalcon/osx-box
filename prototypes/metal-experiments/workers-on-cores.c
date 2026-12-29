// workers-on-cores.c: a frame's jobs, done by a pool that wakes at once, as the game's 13 workers do. How long until the last job is done, and which
// part of the time was on efficiency cores, by what macOS is told of the workers and by how many there are? Own thread counts (proc flavour 34).
//   as now     fixed priority 49, no class (what the game's workers have)      class      QOS_CLASS_USER_INTERACTIVE
//   real time  THREAD_TIME_CONSTRAINT_POLICY, 8 ms in 16                       group      class + os_workgroup_parallel joined
// Bounded: batches of about 10 ms of work of one fast core each, some seconds in all. clang -O2
#include <dispatch/dispatch.h>
#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <os/workgroup.h>
#include <pthread.h>
#include <pthread/qos.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
enum { MOST = 13, ROUNDS = 60 };
typedef struct { uint64_t i, c, u, s, e; } On; typedef struct { uint16_t n, a; uint32_t b; On on[4]; } Counts;
static dispatch_semaphore_t go, all; static atomic_int next, left, stop; static int jobs, way; static long spins; static os_workgroup_parallel_t group; static Counts sums; static pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
static double ms(uint64_t t) { static mach_timebase_info_data_t b; if (!b.denom) mach_timebase_info(&b); return (double)t * b.numer / b.denom / 1e6; }
static void work(long n) { volatile double x = 1; for (long i = 0; i < n; i++) x = x * 1.0000001 + 1e-9; }
static void *worker(void *u) {
  thread_t t = pthread_mach_thread_np(pthread_self()); os_workgroup_join_token_s token; int joined = 0;
  if (way == 0) { thread_extended_policy_data_t e = {0}; thread_policy_set(t, THREAD_EXTENDED_POLICY, (thread_policy_t)&e, THREAD_EXTENDED_POLICY_COUNT); thread_precedence_policy_data_t p = {18}; thread_policy_set(t, THREAD_PRECEDENCE_POLICY, (thread_policy_t)&p, THREAD_PRECEDENCE_POLICY_COUNT); }
  if (way == 1 || way == 3) pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
  if (way == 2) { double k = 1 / ms(1); thread_time_constraint_policy_data_t r = {16 * k, 8 * k, 16 * k, 1}; thread_policy_set(t, THREAD_TIME_CONSTRAINT_POLICY, (thread_policy_t)&r, THREAD_TIME_CONSTRAINT_POLICY_COUNT); }
  if (way == 3) joined = !os_workgroup_join(group, &token);
  uint64_t id; pthread_threadid_np(0, &id); Counts a = {0}, b = {0}; proc_pidinfo(getpid(), 34, id, &a, sizeof a);
  for (;;) { dispatch_semaphore_wait(go, DISPATCH_TIME_FOREVER); if (stop) break; while (atomic_fetch_add(&next, 1) < jobs) { work(spins); if (atomic_fetch_sub(&left, 1) == 1) dispatch_semaphore_signal(all); } }
  proc_pidinfo(getpid(), 34, id, &b, sizeof b); pthread_mutex_lock(&m); for (int k = 0; k < 4; k++) sums.on[k].u += b.on[k].u + b.on[k].s - a.on[k].u - a.on[k].s; pthread_mutex_unlock(&m); if (joined) os_workgroup_leave(group, &token); return 0; }
static int by(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }
int main(void) {
  pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0); group = os_workgroup_parallel_create("frame", 0); uint64_t t = mach_absolute_time(); work(2000000); work(2000000); t = mach_absolute_time(); work(2000000); double perSpin = ms(mach_absolute_time() - t) / 2e6;
  const char *names[] = {"as now", "class", "real time", "group"}; double grains[] = {0.1, 1.0}; int counts[] = {5, 6, 8, 13};
  for (int g = 0; g < 2; g++) { jobs = 20 / grains[g]; spins = grains[g] / perSpin; printf("== %d jobs of %.1f ms\n", jobs, grains[g]);
    for (way = 0; way < 4; way++) for (int c = 0; c < 4; c++) { int n = counts[c]; pthread_t p[MOST]; double v[ROUNDS]; go = dispatch_semaphore_create(0); all = dispatch_semaphore_create(0); stop = 0; next = jobs; memset(&sums, 0, sizeof sums);
      for (int i = 0; i < n; i++) pthread_create(&p[i], 0, worker, 0); usleep(5000);
      for (int r = 0; r < ROUNDS; r++) { left = jobs; next = 0; uint64_t b = mach_absolute_time(); for (int i = 0; i < n; i++) dispatch_semaphore_signal(go); dispatch_semaphore_wait(all, DISPATCH_TIME_FOREVER); v[r] = ms(mach_absolute_time() - b); usleep(6000); }
      stop = 1; for (int i = 0; i < n; i++) dispatch_semaphore_signal(go); for (int i = 0; i < n; i++) pthread_join(p[i], 0); qsort(v, ROUNDS, 8, by); double s = sums.on[0].u + sums.on[1].u + sums.on[2].u;
      printf("%-10s %2d workers: middle %5.2f ms, nine of ten %5.2f, most %5.2f | super %2.0f%% performance %2.0f%% efficiency %2.0f%%\n", names[way], n, v[ROUNDS / 2], v[ROUNDS * 9 / 10], v[ROUNDS - 1], 100 * sums.on[0].u / s, 100 * sums.on[1].u / s, 100 * sums.on[2].u / s); } } }
