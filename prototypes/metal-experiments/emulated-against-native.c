// emulated-against-native.c: the same work as an x86-64 program under the emulator and as an ARM64 one, under one Wine.
// Each kind runs for a while first, so that it is translated; the best of nine is said. Built twice, see run/poc.
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#ifdef __aarch64__
#include <arm_neon.h>
typedef float32x4_t V; static inline V load(const float *p) { return vld1q_f32(p); } static inline V mul(V a, V b) { return vmulq_f32(a, b); } static inline V add(V a, V b) { return vaddq_f32(a, b); } static inline V all(float f) { return vdupq_n_f32(f); } static inline void store(float *p, V v) { vst1q_f32(p, v); }
#else
#include <immintrin.h>
typedef __m128 V; static inline V load(const float *p) { return _mm_loadu_ps(p); } static inline V mul(V a, V b) { return _mm_mul_ps(a, b); } static inline V add(V a, V b) { return _mm_add_ps(a, b); } static inline V all(float f) { return _mm_set1_ps(f); } static inline void store(float *p, V v) { _mm_storeu_ps(p, v); }
#endif
typedef struct Thing { struct Thing *next; int (*call)(struct Thing *, int); uint32_t flags, a, b; float box[8]; char fill[8]; } Thing;
static volatile uint64_t sink; static Thing *things; static float *m; static uint8_t *bytes; enum { N = 1 << 14, BYTES = 1 << 18 };
#define F(n, e) __attribute__((noinline)) static int n(Thing *t, int x) { return e; }
F(c0, x + t->a) F(c1, x ^ t->b) F(c2, x - (int)(t->flags & 7)) F(c3, x * 3 + 1)
static void objects(void) { int x = 1; for (int r = 0; r < 20; r++) for (Thing *t = things; t; t = t->next) if (t->flags & 1) x = t->call(t, x); else if (t->a > t->b) x += t->a; else x ^= t->flags >> 3; sink += x; }
static void matrices(void) { for (int r = 0; r < 40; r++) for (int i = 0; i + 32 <= N * 4; i += 32) { V a = load(m + i), b = load(m + i + 4), c = load(m + i + 8), d = load(m + i + 12); for (int k = 16; k < 32; k += 4) { const float *q = m + i + k; store(m + i + k, add(add(mul(a, all(q[0] * .25f)), mul(b, all(q[1] * .25f))), add(mul(c, all(q[2] * .25f)), mul(d, all(q[3] * .25f))))); } } sink += (uint64_t)m[17]; }
static void hashes(void) { uint32_t h = 0; for (int r = 0; r < 4; r++) for (int i = 0; i < BYTES; i++) { h += bytes[i]; h += h << 10; h ^= h >> 6; } sink += h; }
static void unpacking(void) { uint64_t bits = 0, out = 0; int have = 0; for (int r = 0; r < 4; r++) for (int i = 0; i < BYTES;) { while (have <= 56 && i < BYTES) { bits |= (uint64_t)bytes[i++] << have; have += 8; } while (have >= 12) { int n = 3 + (bits & 7); out = out * 31 + ((bits >> 3) & ((1u << n) - 1)); bits >>= n; have -= n; } } sink += out; }
static void atomics(void) { static volatile LONG64 v; static volatile LONG lock; for (int i = 0; i < 400000; i++) { while (InterlockedCompareExchange(&lock, 1, 0)) ; InterlockedAdd64(&v, i); lock = 0; } sink += v; }
int main(void) { things = malloc(sizeof(Thing) * N); m = malloc(N * 16); bytes = malloc(BYTES); uint32_t s = 7; int *o = malloc(N * 4); for (int i = 0; i < N; i++) o[i] = i; for (int i = N - 1; i > 0; i--) { s = s * 1664525 + 1013904223; int j = (s >> 8) % (i + 1), t = o[i]; o[i] = o[j]; o[j] = t; }
    int (*calls[])(Thing *, int) = {c0, c1, c2, c3}; for (int i = 0; i < N; i++) { s = s * 1664525 + 1013904223; Thing *t = things + o[i]; t->next = i + 1 < N ? things + o[i + 1] : 0; t->flags = s >> 9; t->a = s >> 5 & 1023; t->b = s >> 15 & 1023; t->call = calls[s >> 13 & 3]; } things = things + o[0]; for (int i = 0; i < N * 4; i++) m[i] = (i % 17) * .1f; for (int i = 0; i < BYTES; i++) { s = s * 1664525 + 1013904223; bytes[i] = s >> 16; }
    struct { const char *n; void (*f)(void); } w[] = {{"objects, branches, calls", objects}, {"matrices, four at a time", matrices}, {"hash of bytes", hashes}, {"unpacking of bits", unpacking}, {"atomics", atomics}}; LARGE_INTEGER q, a, b; QueryPerformanceFrequency(&q);
    for (int k = 0; k < 5; k++) { double best = 1e9; for (int r = 0; r < 60; r++) { QueryPerformanceCounter(&a); w[k].f(); QueryPerformanceCounter(&b); double t = (b.QuadPart - a.QuadPart) * 1e3 / q.QuadPart; if (r >= 20 && t < best) best = t; } printf("%-26s %8.3f ms\n", w[k].n, best); } return 0; }
