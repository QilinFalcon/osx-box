// critical-thread.c: one thread a frame waits for (3 ms of work of a fast core) while a pool of 13 is busy all the time, all woken again and again, as a
// game's main or submitting thread stands beside its workers. How long does it take, by what macOS is told of it, and what does the pool lose?
//   as now     fixed priority 49, like the pool        real time     time limits: 8 ms in 16, may be preempted
// The pool sleeps 0.2 ms after every 1 ms job. Bounded: 2 x 2 x 1.5 s. clang -O2
#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
enum { POOL = 13, ROUNDS = 150 };
typedef struct { uint64_t i, c, u, s, e; } On; typedef struct { uint16_t n, a; uint32_t b; On on[4]; } Counts;
static atomic_int stop; static atomic_long jobs; static double perSpin; static mach_timebase_info_data_t tb;
static double ms(uint64_t t) { return (double)t * tb.numer / tb.denom / 1e6; }
static void work(double m) { volatile double x = 1; for (long i = 0, n = m / perSpin; i < n; i++) x = x * 1.0000001 + 1e-9; }
static void fixed(void) { thread_t t = pthread_mach_thread_np(pthread_self()); thread_extended_policy_data_t e = {0}; thread_policy_set(t, THREAD_EXTENDED_POLICY, (thread_policy_t)&e, THREAD_EXTENDED_POLICY_COUNT); thread_precedence_policy_data_t p = {18}; thread_policy_set(t, THREAD_PRECEDENCE_POLICY, (thread_policy_t)&p, THREAD_PRECEDENCE_POLICY_COUNT); }
static void *pool(void *u) { fixed(); while (!stop) { work(1); jobs++; usleep(200); } return 0; }
static int by(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }
static void *critical(void *real) {
  fixed(); if (real) { double k = 1 / ms(1); thread_time_constraint_policy_data_t r = {16 * k, 8 * k, 16 * k, 1}; if (thread_policy_set(pthread_mach_thread_np(pthread_self()), THREAD_TIME_CONSTRAINT_POLICY, (thread_policy_t)&r, THREAD_TIME_CONSTRAINT_POLICY_COUNT)) puts("refused"); }
  uint64_t id; pthread_threadid_np(0, &id); Counts a = {0}, b = {0}; static double v[ROUNDS]; proc_pidinfo(getpid(), 34, id, &a, sizeof a);
  for (int r = 0; r < ROUNDS; r++) { usleep(5000); uint64_t f = mach_absolute_time(); work(3); v[r] = ms(mach_absolute_time() - f); }
  proc_pidinfo(getpid(), 34, id, &b, sizeof b); qsort(v, ROUNDS, 8, by); double on[3], s = 0; for (int k = 0; k < 3; k++) s += on[k] = b.on[k].u - a.on[k].u;
  printf("%-10s middle %5.2f ms, nine of ten %5.2f, most %5.2f | super %2.0f%% performance %2.0f%% efficiency %2.0f%%", real ? "real time" : "as now", v[ROUNDS / 2], v[ROUNDS * 9 / 10], v[ROUNDS - 1], 100 * on[0] / s, 100 * on[1] / s, 100 * on[2] / s); return 0; }
int main(void) {
  mach_timebase_info(&tb); perSpin = 1e-6; pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0); double best = 1e9; for (int i = 0; i < 20; i++) { uint64_t f = mach_absolute_time(); work(1); double t = ms(mach_absolute_time() - f); if (t < best) best = t; } perSpin = best / 1e6;
  for (int r = 0; r < 2; r++) for (long real = 0; real < 2; real++) { stop = 0; jobs = 0; pthread_t p[POOL], c; for (int i = 0; i < POOL; i++) pthread_create(&p[i], 0, pool, 0); usleep(20000); uint64_t f = mach_absolute_time(); jobs = 0; pthread_create(&c, 0, critical, (void *)real); pthread_join(c, 0); printf(" | pool %.1f jobs a ms\n", jobs / ms(mach_absolute_time() - f)); stop = 1; for (int i = 0; i < POOL; i++) pthread_join(p[i], 0); } }
