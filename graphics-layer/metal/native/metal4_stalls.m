#import "metal4_stalls.h"
#import <QuartzCore/QuartzCore.h>
#import <stdatomic.h>

static const double WORTH_A_ROW = 0.5e-3;
static _Atomic uint32_t textureCalls, textureOperations, bufferCalls, bufferOperations;
static _Atomic double buffersMappedAt, residencySeconds;

void seamsNoteMappedTextures(uint32_t operations) {
    atomic_fetch_add_explicit(&textureCalls, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&textureOperations, operations, memory_order_relaxed);
}

void seamsNoteMappedBuffers(uint32_t operations) {
    double none = 0;
    atomic_compare_exchange_strong(&buffersMappedAt, &none, CACurrentMediaTime());
    atomic_fetch_add_explicit(&bufferCalls, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&bufferOperations, operations, memory_order_relaxed);
}

// Called with the library's lock of commits held: one thread at a time adds.
void seamsNoteResidency(double seconds) {
    atomic_store(&residencySeconds, atomic_load(&residencySeconds) + seconds);
}

SeamsBeforeACommit seamsMappedSinceTheLastCommit(void) {
    return (SeamsBeforeACommit){
        .textureCalls = atomic_exchange_explicit(&textureCalls, 0, memory_order_relaxed),
        .textureOperations = atomic_exchange_explicit(&textureOperations, 0, memory_order_relaxed),
        .bufferCalls = atomic_exchange_explicit(&bufferCalls, 0, memory_order_relaxed),
        .bufferOperations = atomic_exchange_explicit(&bufferOperations, 0, memory_order_relaxed),
        .residency = atomic_exchange_explicit(&residencySeconds, 0, memory_order_relaxed),
        .buffersMappedAt = atomic_exchange_explicit(&buffersMappedAt, 0, memory_order_relaxed),
    };
}

static FILE *_Nullable fileOfRows(const char *variable, const char *heading) {
    const char *path = getenv(variable);
    FILE *file = path ? fopen(path, "w") : NULL;
    if (!file) return NULL;
    setvbuf(file, NULL, _IOLBF, 0);
    fputs(heading, file);
    return file;
}

static FILE *_Nullable rows(void) {
    static FILE *file;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        file = fileOfRows("GRAPHICS_LAYER_STALLS", "commit,at ms,nothing handed in,not begun,encoded,not started,texture calls,texture operations,buffer calls,buffer operations,residency ms,work ahead ms,first buffer mapped before the start ms\n");
    });
    return file;
}

void seamsSayAStall(uint64_t commit, double at, const double stoodStill[4], SeamsBeforeACommit before) {
    FILE *file = rows();
    double all = stoodStill[0] + stoodStill[1] + stoodStill[2] + stoodStill[3];
    if (!file || (all < WORTH_A_ROW && !before.textureCalls && !before.bufferCalls)) return;
    fprintf(file, "%llu,%.3f,%.3f,%.3f,%.3f,%.3f,%u,%u,%u,%u,%.3f,%.3f,%.3f\n", commit, at * 1e3, stoodStill[0] * 1e3, stoodStill[1] * 1e3, stoodStill[2] * 1e3,
            stoodStill[3] * 1e3, before.textureCalls, before.textureOperations, before.bufferCalls, before.bufferOperations, before.residency * 1e3, before.workAhead * 1e3,
            before.buffersMappedAt ? (at - before.buffersMappedAt) * 1e3 : 0);
}

void seamsSayACommit(uint64_t commit, bool shows, double start, double end, const double stoodStill[4]) {
    static FILE *file;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ file = fileOfRows("GRAPHICS_LAYER_COMMITS", "commit,shows,start ms,end ms,nothing handed in,not begun,encoded,not started\n"); });
    if (file) fprintf(file, "%llu,%d,%.4f,%.4f,%.4f,%.4f,%.4f,%.4f\n", commit, shows, start * 1e3, end * 1e3, stoodStill[0] * 1e3, stoodStill[1] * 1e3, stoodStill[2] * 1e3, stoodStill[3] * 1e3);
}

// Since the frame before was shown.
static struct {
    double shownAt, firstHandedIn, lastHandedIn, longestGap, longestGapFrom;
    double waitForPictures;
    uint32_t handedIn;
} sinceTheShow;

void seamsNoteWorkHandedIn(double at) {
    if (!sinceTheShow.handedIn++) sinceTheShow.firstHandedIn = sinceTheShow.lastHandedIn = at;
    if (at - sinceTheShow.lastHandedIn > sinceTheShow.longestGap) {
        sinceTheShow.longestGap = at - sinceTheShow.lastHandedIn;
        sinceTheShow.longestGapFrom = sinceTheShow.lastHandedIn;
    }
    sinceTheShow.lastHandedIn = MAX(at, sinceTheShow.lastHandedIn);
}

void seamsNoteAWaitForPictures(double seconds) { sinceTheShow.waitForPictures = seconds; }

void seamsSayAShow(double asked, double locked) {
    static FILE *file;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        file = fileOfRows("GRAPHICS_LAYER_SHOWS", "asked ms,lock ms,free pictures ms,whole ms,works handed in,first work after the show before ms,"
                                         "longest gap between works ms,which began after the show before ms,last work before asked ms\n");
    });
    const double now = CACurrentMediaTime();
    if (file && sinceTheShow.shownAt && sinceTheShow.handedIn)
        fprintf(file, "%.3f,%.3f,%.3f,%.3f,%u,%.3f,%.3f,%.3f,%.3f\n", asked * 1e3, (locked - asked) * 1e3, sinceTheShow.waitForPictures * 1e3,
                (now - asked) * 1e3, sinceTheShow.handedIn, (sinceTheShow.firstHandedIn - sinceTheShow.shownAt) * 1e3,
                sinceTheShow.longestGap * 1e3, sinceTheShow.longestGap ? (sinceTheShow.longestGapFrom - sinceTheShow.shownAt) * 1e3 : 0,
                (asked - sinceTheShow.lastHandedIn) * 1e3);
    memset(&sinceTheShow, 0, sizeof sinceTheShow);
    sinceTheShow.shownAt = now;
}

// GRAPHICS_LAYER_PRESENTS=<file>: a row for each commit of a present with the time the GPU worked on it. Such a
// commit holds the frame in between (where one is made) and the two small passes to the screen, so its time with
// a made frame less its time without one is what a frame in between costs.
enum { PRESENTS_KEPT = 64 };
static struct { _Atomic(uint64_t) commit; _Atomic(uint32_t) said; } presentsKept[PRESENTS_KEPT];
static FILE *_Nullable fileOfPresents(void) {
    static FILE *file;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ file = fileOfRows("GRAPHICS_LAYER_PRESENTS", "commit,frame in between,way,gpu ms\n"); });
    return file;
}
void seamsNoteACommitOfAPresent(uint64_t commit, bool withAMadeFrame, uint64_t way) {
    if (!fileOfPresents()) return;
    atomic_store(&presentsKept[commit % PRESENTS_KEPT].said, (uint32_t)(way << 1) | (withAMadeFrame ? 1 : 0));
    atomic_store(&presentsKept[commit % PRESENTS_KEPT].commit, commit);
}
void seamsSayTheGpuTimeOfACommit(uint64_t commit, double start, double end) {
    FILE *file = fileOfPresents();
    if (!file || atomic_load(&presentsKept[commit % PRESENTS_KEPT].commit) != commit) return;
    const uint32_t said = atomic_load(&presentsKept[commit % PRESENTS_KEPT].said);
    fprintf(file, "%llu,%u,%u,%.3f\n", commit, said & 1, said >> 1, (end - start) * 1e3);
}

void seamsSayWhenItIsOnTheScreen(id<MTLDrawable> drawable, uint64_t commit, bool isMade) {
    static FILE *file;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ file = fileOfRows("GRAPHICS_LAYER_SCREEN", "commit,made,on the screen ms\n"); });
    if (!file) return;
    [drawable addPresentedHandler:^(id<MTLDrawable> shown) { fprintf(file, "%llu,%d,%.3f\n", commit, isMade, shown.presentedTime * 1e3); }];
}
