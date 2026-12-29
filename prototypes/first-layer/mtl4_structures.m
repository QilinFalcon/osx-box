#import "mtl4_structures.h"
#import <os/lock.h>
static os_unfair_lock lock = OS_UNFAIR_LOCK_INIT; static NSMutableDictionary<NSNumber *, id<MTLAccelerationStructure>> *named; static NSMutableArray *gone; static NSMutableArray<NSNumber *> *until; // gone[i] may go after until[i], in rising order
static void retire(id s, uint64_t now) { if (!s) return; [gone addObject:s]; [until addObject:@(now)]; }
void l4_structure_put(uint64_t a, id<MTLAccelerationStructure> s, uint64_t now) { os_unfair_lock_lock(&lock); if (!named) { named = [NSMutableDictionary new]; gone = [NSMutableArray new]; until = [NSMutableArray new]; } id<MTLAccelerationStructure> old = named[@(a)]; if (old != s) retire(old, now); named[@(a)] = s; os_unfair_lock_unlock(&lock); }
id<MTLAccelerationStructure> l4_structure_get(uint64_t a) { os_unfair_lock_lock(&lock); id<MTLAccelerationStructure> s = a ? named[@(a)] : nil; os_unfair_lock_unlock(&lock); return s; }
unsigned l4_structures_end(uint64_t from, uint64_t to, uint64_t now) { unsigned n = 0; os_unfair_lock_lock(&lock); for (NSNumber *k in named.allKeys) if (k.unsignedLongLongValue >= from && k.unsignedLongLongValue < to) { retire(named[k], now); [named removeObjectForKey:k]; n++; } os_unfair_lock_unlock(&lock); return n; }
void l4_structures_passed(uint64_t done) { NSArray *drop = nil; os_unfair_lock_lock(&lock); NSUInteger n = 0; while (n < until.count && until[n].unsignedLongLongValue <= done) n++; if (n) { NSRange r = NSMakeRange(0, n); drop = [gone subarrayWithRange:r]; [gone removeObjectsInRange:r]; [until removeObjectsInRange:r]; } os_unfair_lock_unlock(&lock); drop = nil; }
unsigned l4_structures_waiting(void) { os_unfair_lock_lock(&lock); unsigned n = (unsigned)gone.count; os_unfair_lock_unlock(&lock); return n; }
unsigned l4_instances(const TitleInstance *f, unsigned n, id<MTLAccelerationStructure> stand_in, MTLIndirectAccelerationStructureInstanceDescriptor *r, uint32_t *contributions) {
	unsigned missing = 0; os_unfair_lock_lock(&lock); for (unsigned i = 0; i < n; i++) { TitleInstance t = f[i]; id<MTLAccelerationStructure> s = t.structure ? named[@(t.structure)] : nil; missing += !s;
		MTLIndirectAccelerationStructureInstanceDescriptor d = {.options = t.contribution_flags >> 24 & 15, .mask = s ? t.id_mask >> 24 : 0, .userID = t.id_mask & 0xffffff, .accelerationStructureID = (s ?: stand_in).gpuResourceID}; memcpy(&d.transformationMatrix, t.transform, 48); r[i] = d; contributions[i] = t.contribution_flags & 0xffffff; }
	os_unfair_lock_unlock(&lock); return missing;
}
