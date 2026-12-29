// What the two replays (replay.mm: dispatches, replay_draw.mm: draws) share: the kept files' lines and formats.
#pragma once
extern "C" {
#import "mtl4_render.h"
}
#include <dlfcn.h>
#include <algorithm>
#include <iterator>
#include <map>
#include <string>
#include <vector>
static MTLPixelFormat pixel(unsigned dxgi, unsigned *bytes) { static const struct { uint8_t dxgi, bytes, metal; } T[] = {{2, 16, 125}, {3, 16, 123}, {4, 16, 124}, {10, 8, 115}, {11, 8, 110}, {12, 8, 113}, {13, 8, 112}, {14, 8, 114}, {16, 8, 105}, {17, 8, 103}, {18, 8, 104}, {24, 4, 90}, {25, 4, 91}, {26, 4, 92}, {28, 4, 70}, {30, 4, 73}, {31, 4, 72}, {32, 4, 74}, {34, 4, 65}, {35, 4, 60}, {36, 4, 63}, {37, 4, 62}, {38, 4, 64}, {41, 4, 55}, {42, 4, 53}, {43, 4, 54}, {49, 2, 30}, {50, 2, 33}, {54, 2, 25}, {56, 2, 20}, {57, 2, 23}, {58, 2, 22}, {59, 2, 24}, {61, 1, 10}, {62, 1, 13}, {63, 1, 12}, {64, 1, 14}}; for (auto &k : T) if (k.dxgi == dxgi) { *bytes = k.bytes; return (MTLPixelFormat)k.metal; } *bytes = 0; return MTLPixelFormatInvalid; }
typedef struct { uint64_t offset, bytes; uint32_t stride, typed, has; } Seen;
extern "C" Seen own_buffer(const uint32_t *words, bool write, uint64_t length);
extern "C" HeapEntry own_entry(uint64_t bytes, uint64_t address, uint64_t left, uint64_t texture);
typedef void *P;
#define F(r, n, ...) r (*n)(__VA_ARGS__) = (r(*)(__VA_ARGS__))dlsym(d, #n)
struct Slot { unsigned index; std::string kind; uint64_t length, at, bytes, before, after; uint32_t words[10]; uint64_t address; };
static bool in_heap(const Slot &s) { return s.kind == "read" || s.kind == "write" || s.kind == "constant" || s.kind == "none"; }
struct Image { unsigned index; bool write; unsigned format, kind, w, h, d, mips, drop, usage, asks, opaque; uint32_t words[10]; };
struct Part { unsigned slot, level, slice, w, h, d; uint64_t row, image, before; long long after; uint64_t used; unsigned rows; }; // used: bytes of a row that are texels, the rest is padding
struct StaticSampler { unsigned long long v[13]; };
typedef struct { uint32_t kind, level, levels, slice, slices, least, has; } SeenTexture;
extern "C" SeenTexture own_texture(const uint32_t *words, bool write, uint32_t mips, uint32_t layers, bool volume);
extern "C" uint32_t own_view_format(uint32_t of, uint32_t asks); extern "C" uint32_t own_swizzle(uint32_t format, uint32_t mapping, uint32_t opaque);
static unsigned texel(unsigned f, unsigned *block) { *block = 1; if (f == 130 || f == 131 || f == 140 || f == 141) { *block = 4; return 8; } if (f >= 130 && f <= 153) { *block = 4; return 16; } if (f == 252 || f == 260) return 4; if (f == 250) return 2; if (f <= 14) return 1; if (f <= 43) return 2; if (f <= 94) return 4; if (f <= 115) return 8; return 16; }
// One slot, image, part or sampler line; false if it is another line. Exits on a line it cannot read.
static bool kept_line(NSString *line, std::vector<Slot> &slots, std::vector<Image> &images, std::vector<Part> &parts, std::vector<StaticSampler> &fixed) {
	NSArray *w = [line componentsSeparatedByString:@" "]; auto words = [&](uint32_t *to) { for (int i = 0; i < 10; i++) to[i] = (uint32_t)strtoul([w[w.count - 10 + i] UTF8String], 0, 16); }; auto need = [&](bool ok) { if (!ok) { printf("cannot read: %s\n", line.UTF8String); exit(2); } };
	if ([line hasPrefix:@"image"]) { Image m; char k[8]; need(sscanf(line.UTF8String, "image %u %7s format %u kind %u size %u %u %u mips %u drop %u usage %u asks %u opaque %u", &m.index, k, &m.format, &m.kind, &m.w, &m.h, &m.d, &m.mips, &m.drop, &m.usage, &m.asks, &m.opaque) == 12); m.write = !strcmp(k, "write"); words(m.words); images.push_back(m); }
	else if ([line hasPrefix:@"part"]) { Part p; need(sscanf(line.UTF8String, "part %u level %u slice %u size %u %u %u row %llu image %llu before %llu after %lld", &p.slot, &p.level, &p.slice, &p.w, &p.h, &p.d, &p.row, &p.image, &p.before, &p.after) == 10); parts.push_back(p); }
	else if ([line hasPrefix:@"sampler"]) { StaticSampler s; for (int i = 0; i < 13; i++) s.v[i] = strtoull([w[i + 1] UTF8String], 0, i >= 9 && i < 12 ? 16 : 10); fixed.push_back(s); }
	else if ([line hasPrefix:@"slot"]) { Slot s; char kind[16]; unsigned long long b, l, a, y, x, z; need(sscanf(line.UTF8String, "slot %u %15s base %llx length %llu at %llx bytes %llu before %llu after %llu", &s.index, kind, &b, &l, &a, &y, &x, &z) == 8); s.kind = kind; s.length = l; s.at = a - b; s.address = a; s.bytes = y; s.before = x; s.after = z; words(s.words); slots.push_back(s); }
	else return false; return true;
}
struct HeapSampler { unsigned index; StaticSampler s; };
static float bits(unsigned long long w) { float y; uint32_t u = (uint32_t)w; memcpy(&y, &u, 4); return y; }
static id<MTLSamplerState> sampler(id<MTLDevice> dev, const unsigned long long *w, bool other) { MTLSamplerDescriptor *x = [MTLSamplerDescriptor new]; x.minFilter = (MTLSamplerMinMagFilter)(other ? !w[0] : w[0]); x.magFilter = (MTLSamplerMinMagFilter)(other ? !w[1] : w[1]); x.mipFilter = (MTLSamplerMipFilter)w[2]; x.sAddressMode = (MTLSamplerAddressMode)w[3]; x.tAddressMode = (MTLSamplerAddressMode)w[4]; x.rAddressMode = (MTLSamplerAddressMode)w[5]; x.compareFunction = (MTLCompareFunction)w[6]; x.reductionMode = (MTLSamplerReductionMode)w[7]; x.maxAnisotropy = w[8]; x.lodMinClamp = bits(w[9]); x.lodMaxClamp = bits(w[10]); x.lodBias = bits(w[11]); x.borderColor = (MTLSamplerBorderColor)w[12]; x.supportArgumentBuffers = YES; return [dev newSamplerStateWithDescriptor:x]; }
// Some draws read past the end of a view (a blur asks for 23 weights of a view that holds 6): the room after each view gets what followed it in the game's memory, where another view shows it.
static void beside(NSMutableData *all, const std::vector<Slot> &slots) {
	uint8_t *m = (uint8_t *)all.mutableBytes; for (auto &s : slots) if (s.bytes) { uint64_t end = s.before + s.bytes, room = std::min<uint64_t>((end + 255) & ~255ull, all.length) - end, next = s.address + s.bytes; memset(m + end, 0, room); if (getenv("L4_ZERO")) continue; for (auto &o : slots) if (o.bytes && o.address <= next && next < o.address + o.bytes) memcpy(m + end, m + o.before + (next - o.address), std::min(room, o.address + o.bytes - next)); else if (o.bytes && o.address > next && o.address < next + room) memcpy(m + end + (o.address - next), m + o.before, std::min(room - (o.address - next), o.bytes)); }
}
// The views and samplers a program took from the heaps itself, copied some frames after it ran (<name>.late): added to the lists, their bytes after the first file's.
static NSData *late(NSString *path, std::vector<Slot> &slots, std::vector<Image> &images, std::vector<Part> &parts, std::vector<HeapSampler> &heap, bool *there) {
	NSString *base = [path stringByDeletingPathExtension], *more = [base stringByAppendingString:@".late"]; NSMutableData *all = [NSMutableData dataWithContentsOfFile:[base stringByAppendingString:@".bin"]]; [all setLength:(all.length + 255) & ~255ul]; uint64_t first = all.length; *there = false;
	for (NSString *file in @[path, [more stringByAppendingString:@".txt"]]) { bool second = file != path; NSString *text = [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil]; if (!text) continue; if (second) [all appendData:[NSData dataWithContentsOfFile:[more stringByAppendingString:@".bin"]]]; std::vector<StaticSampler> none; size_t s = slots.size(), p = parts.size();
		for (NSString *line in [text componentsSeparatedByString:@"\n"]) { if ([line hasPrefix:@"logged"]) *there = true; else if ([line hasPrefix:@"heapsampler"]) { NSArray *w = [line componentsSeparatedByString:@" "]; HeapSampler h; h.index = [w[1] intValue]; for (int i = 0; i < 13; i++) h.s.v[i] = strtoull([w[i + 2] UTF8String], 0, i >= 9 && i < 12 ? 16 : 10); heap.push_back(h); } else if (second) kept_line(line, slots, images, parts, none); }
		if (second) { for (; s < slots.size(); s++) slots[s].before += first; for (; p < parts.size(); p++) parts[p].before += first; } }
	if (!getenv("L4_ALONE")) beside(all, slots);
	return all;
}
// What a program logged of the heap indices it used (winmac_shader::emit::HEAP_LOG), and those among them we were not given.
enum : uint64_t { LOG_SAMPLERS = (1u << 22) / 8, LOG_VIEWS = ((1u << 22) + (1u << 21)) / 8 + 4 * (1u << 16) + 4, LOG_PAGES = (LOG_VIEWS + (1u << 21) / 8 + 255) & ~255u, LOG_BYTES = LOG_PAGES + 513 * 4096 / 8 };
enum : unsigned { ROOT_VIEWS = 2000000 }; // heap slots from here on: root views given as an index and an offset (kind rootview)
static unsigned missing(const uint8_t *log, const std::vector<Slot> &slots, const std::vector<Image> &images, unsigned *used) { unsigned n = 0; *used = 0; for (unsigned i = 0; i < ROOT_VIEWS; i++) if (log[LOG_VIEWS + i / 8] >> (i & 7) & 1) { ++*used; bool has = false; for (auto &s : slots) has |= s.index == i && in_heap(s) && s.kind != "none"; for (auto &m : images) has |= m.index == i; n += !has; if (!has && getenv("L4_MISSING")) printf("  not kept: %u\n", i); } return n; }
