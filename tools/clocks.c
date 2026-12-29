// clocks [seconds a row] [rows]: how busy the GPU is, its power, the share of its busy time in each performance state (a higher P is a higher clock),
// what held it down (CLTM: the limits for heat; PMU_RC: the power supply), the states of the fast cores, and two fixed pieces of work of one core.
// From the counters the system's drivers publish (IOReport, not a public interface): no password, no GPU work, no game touched. Ends by itself.
// cc -O2 clocks.c -framework CoreFoundation -framework IOKit -lIOReport -o clocks
#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
typedef struct IOReportSubscription *Sub;
extern CFMutableDictionaryRef IOReportCopyChannelsInGroup(CFStringRef, CFStringRef, uint64_t, uint64_t, uint64_t);
extern void IOReportMergeChannels(CFMutableDictionaryRef, CFDictionaryRef, CFTypeRef);
extern Sub IOReportCreateSubscription(void *, CFMutableDictionaryRef, CFMutableDictionaryRef *, uint64_t, CFTypeRef);
extern CFDictionaryRef IOReportCreateSamples(Sub, CFMutableDictionaryRef, CFTypeRef);
extern CFDictionaryRef IOReportCreateSamplesDelta(CFDictionaryRef, CFDictionaryRef, CFTypeRef);
extern CFStringRef IOReportChannelGetGroup(CFDictionaryRef), IOReportChannelGetSubGroup(CFDictionaryRef), IOReportChannelGetChannelName(CFDictionaryRef), IOReportChannelGetUnitLabel(CFDictionaryRef);
extern int IOReportStateGetCount(CFDictionaryRef);
extern CFStringRef IOReportStateGetNameForIndex(CFDictionaryRef, int);
extern int64_t IOReportStateGetResidency(CFDictionaryRef, int), IOReportSimpleGetIntegerValue(CFDictionaryRef, int);
static void text(CFStringRef s, char *to, int n) { to[0] = 0; if (s) CFStringGetCString(s, to, n, kCFStringEncodingUTF8); }
int main(int argc, char **argv) {
  double period = argc > 1 ? atof(argv[1]) : 2; int rows = argc > 2 ? atoi(argv[2]) : 5;
  CFMutableDictionaryRef all = IOReportCopyChannelsInGroup(CFSTR("GPU Stats"), 0, 0, 0, 0), more = IOReportCopyChannelsInGroup(CFSTR("CPU Stats"), 0, 0, 0, 0), power = IOReportCopyChannelsInGroup(CFSTR("Energy Model"), 0, 0, 0, 0);
  if (!all) { puts("no GPU Stats"); return 1; }
  if (more) IOReportMergeChannels(all, more, 0); if (power) IOReportMergeChannels(all, power, 0);
  CFMutableDictionaryRef used = 0; Sub sub = IOReportCreateSubscription(0, all, &used, 0, 0); if (!sub) { puts("no subscription"); return 1; }
  CFDictionaryRef before = IOReportCreateSamples(sub, used, 0);
  for (int row = 0; row < rows; row++) {
    usleep((useconds_t)(period * 1e6)); CFDictionaryRef after = IOReportCreateSamples(sub, used, 0), d = IOReportCreateSamplesDelta(before, after, 0); CFRelease(before); before = after;
    time_t now = time(0); char at[16]; strftime(at, 16, "%T", localtime(&now)); printf("%s ", at);
    CFArrayRef c = CFDictionaryGetValue(d, CFSTR("IOReportChannels")); char gpu[400] = "", held[200] = "", core[200] = ""; double watts = 0, busy = 0;
    for (CFIndex i = 0; c && i < CFArrayGetCount(c); i++) {
      CFDictionaryRef x = CFArrayGetValueAtIndex(c, i); char n[96], u[32]; text(IOReportChannelGetChannelName(x), n, 96); text(IOReportChannelGetUnitLabel(x), u, 32);
      char *to = !strcmp(n, "GPUPH") ? gpu : !strcmp(n, "GPU_CLTM") || !strcmp(n, "PMU_RC") ? held : !strcmp(n, "PACC0") ? core : 0; int k = IOReportStateGetCount(x);
      if (!strcmp(n, "GPU Energy")) watts = IOReportSimpleGetIntegerValue(x, 0) / period * (strstr(u, "nJ") ? 1e-9 : strstr(u, "uJ") ? 1e-6 : 1e-3);
      if (!to || k <= 0 || (to == core && core[0])) continue;
      double sum = 0, idle = 0; for (int j = 0; j < k; j++) { char w[48]; text(IOReportStateGetNameForIndex(x, j), w, 48); double r = IOReportStateGetResidency(x, j); sum += r; if (!strcmp(w, "OFF") || !strcmp(w, "IDLE")) idle += r; }
      if (sum - idle <= 0) continue; if (to == gpu) busy = 100 * (sum - idle) / sum;
      for (int j = 0; j < k; j++) { char w[48], one[64]; text(IOReportStateGetNameForIndex(x, j), w, 48); if (!strcmp(w, "OFF") || !strcmp(w, "IDLE")) continue; double p = 100 * IOReportStateGetResidency(x, j) / (sum - idle); if (p >= 1) { snprintf(one, 64, "%s:%.0f ", w, p); strlcat(to, one, to == gpu ? 400 : 200); } }
    }
    // The same copy every row, 32 MiB from memory to memory: what the memory gives a core beside the game.
    static char *from, *into; if (!from) { from = malloc(1 << 25); into = malloc(1 << 25); memset(from, 1, 1 << 25); memset(into, 2, 1 << 25); }
    uint64_t t = clock_gettime_nsec_np(CLOCK_UPTIME_RAW); memcpy(into, from, 1 << 25); __asm__ volatile("" ::: "memory"); double copy = (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t) / 1e6;
    volatile uint64_t v = 1; t = clock_gettime_nsec_np(CLOCK_UPTIME_RAW); for (int j = 0; j < 1000000; j++) v = v * 3 + 1; double count = (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t) / 1e6;
    printf("busy %.0f%% W %.1f | %s| %s| cores %s| copy %.2f ms, count %.2f ms\n", busy, watts, gpu, held, core, copy, count);
    CFRelease(d); fflush(stdout);
  }
}
