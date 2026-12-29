// threads <pid> [seconds]: how busy each thread of a process is, from the kernel's counters: the process is never stopped
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <mach/mach_time.h>
typedef struct { uint64_t id, user, sys; char name[64]; } T;
static int all(int pid, T *t) {
  static uint64_t id[4096]; int n = proc_pidinfo(pid, PROC_PIDLISTTHREADS, 0, id, sizeof id) / 8;
  for (int i = 0; i < n; i++) { struct proc_threadinfo f = {0}; proc_pidinfo(pid, PROC_PIDTHREADINFO, id[i], &f, sizeof f); t[i] = (T){id[i], f.pth_user_time, f.pth_system_time}; strlcpy(t[i].name, f.pth_name, 64); }
  return n; }
static double part(T a, T b, double ns) { return 100.0 * (b.user + b.sys - a.user - a.sys) / ns; }
static T a[4096], b[4096]; static struct { double all, sys; int i; } r[4096];
static int by(const void *x, const void *y) { double p = *(double *)x, q = *(double *)y; return p < q ? 1 : p > q ? -1 : 0; }
int main(int c, char **v) { int pid = atoi(v[1]); double s = c > 2 ? atof(v[2]) : 5; uint64_t t0 = clock_gettime_nsec_np(CLOCK_UPTIME_RAW); int n = all(pid, a); usleep(s * 1e6); int m = all(pid, b); double ns = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t0;
  double sum = 0; int k = 0; for (int i = 0; i < m; i++) for (int j = 0; j < n; j++) if (a[j].id == b[i].id) { r[k].all = part(a[j], b[i], ns); r[k].sys = 100.0 * (b[i].sys - a[j].sys) / ns; r[k++].i = i; sum += r[k - 1].all; }
  qsort(r, k, sizeof *r, by); printf("%d threads, %.0f%% of a core in all\n", m, sum); for (int i = 0; i < k && i < 32 && r[i].all > 1; i++) printf("%5.1f%% (system %4.1f) %s\n", r[i].all, r[i].sys, b[r[i].i].name[0] ? b[r[i].i].name : "-"); }
