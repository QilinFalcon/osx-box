// cores <pid> [seconds]: on which kind of core each thread of a process ran, from the kernel's counters; the process is never stopped.
// The two flavours are not in the public headers (xnu bsd/sys/proc_info_private.h): a kernel without it is said, nothing is guessed.
// "GHz" is cycles by time and shows which column is which kind of core.
#include <libproc.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/sysctl.h>
#include <unistd.h>
enum { THREAD_IDS = 28, THREAD_COUNTS = 34, KINDS = 4, MOST = 4096 };
typedef struct { uint64_t instructions, cycles, user, system, energy; } On;
typedef struct { uint16_t kinds, a; uint32_t b; On on[KINDS]; } Counts;
typedef struct { uint64_t id; Counts c; int priority; char name[64]; } T;
static T before[MOST], after[MOST];
static int all(int pid, T *t) {
  static uint64_t id[MOST]; int n = proc_pidinfo(pid, THREAD_IDS, 0, id, sizeof id) / 8, k = 0;
  for (int i = 0; i < n; i++) { struct proc_threadinfo f = {0}; T x = {.id = id[i]};
    if (proc_pidinfo(pid, THREAD_COUNTS, id[i], &x.c, sizeof x.c) < 8 + (int)sizeof(On)) continue;
    proc_pidinfo(pid, PROC_PIDTHREADID64INFO, id[i], &f, sizeof f); x.priority = f.pth_curpri; strlcpy(x.name, f.pth_name, 64); t[k++] = x; }
  return k; }
typedef struct { double on[KINDS], all; T *t; } R;
static int by(const void *x, const void *y) { double p = ((R *)x)->all, q = ((R *)y)->all; return p < q ? 1 : p > q ? -1 : 0; }
int main(int argc, char **argv) {
  int pid = atoi(argv[1]); double s = argc > 2 ? atof(argv[2]) : 5; mach_timebase_info_data_t tb; mach_timebase_info(&tb);
  int kinds = 0; size_t z = sizeof kinds; sysctlbyname("hw.nperflevels", &kinds, &z, 0, 0); if (kinds > KINDS) return 1;
  uint64_t from = mach_absolute_time(); int n = all(pid, before); if (!n) { puts("the kernel gives no counts for this process"); return 1; }
  usleep(s * 1e6); int m = all(pid, after); double span = mach_absolute_time() - from, sum[KINDS] = {0}, cycles[KINDS] = {0}, work[KINDS] = {0}; static R r[MOST]; int k = 0;
  for (int i = 0; i < m; i++) for (int j = 0; j < n; j++) if (before[j].id == after[i].id) { R x = {.t = &after[i]};
    for (int c = 0; c < kinds; c++) { On *a = &before[j].c.on[c], *b = &after[i].c.on[c]; double t = b->user + b->system - a->user - a->system; x.on[c] = 100 * t / span; x.all += x.on[c]; sum[c] += t; cycles[c] += b->cycles - a->cycles; work[c] += b->instructions - a->instructions; }
    r[k++] = x; break; }
  printf("%-22s", "kind of core"); for (int c = 0; c < kinds; c++) { char key[32], name[32] = ""; z = sizeof name; snprintf(key, sizeof key, "hw.perflevel%d.name", c); sysctlbyname(key, name, &z, 0, 0); printf("%12s", name); }
  printf("\n%-22s", "% of one core"); for (int c = 0; c < kinds; c++) printf("%12.0f", 100 * sum[c] / span);
  printf("\n%-22s", "GHz"); for (int c = 0; c < kinds; c++) printf("%12.2f", sum[c] ? cycles[c] / (sum[c] * tb.numer / tb.denom) : 0);
  printf("\n%-22s", "instructions a ns"); for (int c = 0; c < kinds; c++) printf("%12.2f", sum[c] ? work[c] / (sum[c] * tb.numer / tb.denom) : 0);
  qsort(r, k, sizeof *r, by); puts("\npriority, busy %, of it on each kind"); for (int i = 0; i < k && i < 34 && r[i].all > 2; i++) { printf("%4d %6.1f ", r[i].t->priority, r[i].all); for (int c = 0; c < kinds; c++) printf("%6.1f", r[i].on[c]); printf("  %llx %s\n", r[i].t->id, r[i].t->name); }
}
