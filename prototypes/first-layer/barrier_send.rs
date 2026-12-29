//! The one place where sga's barriers leave for the graphics API (SGA-LAYER-SPEC.md section 31): graphics 0x1400320E0, async 0x144DA61B0.
//! Same steps as the original: open the list if there is none, ID3D12GraphicsCommandList7::Barrier (+0x490), clear the counters. A Metal 4 layer replaces the call in the middle.
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
/// Sends, lists opened, groups, texture records, buffer records, sends whose counts do not add up, sends with nothing in them (must stay 0: each one ends an encoder below us).
pub static SEEN: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// The original "open a list" of each queue kind.
const OPEN: [usize; 2] = [0x188430, 0x2474a90];
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
unsafe fn send(which: usize, block: usize) { unsafe {
    let add = |i: usize, n: u32| SEEN[i].fetch_add(u64::from(n), Relaxed);
    let mut list: usize = get(block + 0x48);
    if list == 0 {
        let open: extern "system" fn(usize) = std::mem::transmute(BASE.load(Relaxed) + OPEN[which]);
        open(block);
        list = get(block + 0x48);
        add(1, 1);
    }
    let (groups, textures, buffers): (u32, u32, u32) = (get(block + 0x1b1a0), get(block + 0x1b1a8), get(block + 0x1b1ac));
    let mut sum = [0u32; 3];
    for g in 0..groups.min(0x100) as usize { let kind: u32 = get(block + 0xa0 + 16 * g); if kind < 3 { sum[kind as usize] += get::<u32>(block + 0xa4 + 16 * g); } }
    if groups == 0 { add(6, 1); }
    add(0, 1); add(2, groups); add(3, textures); add(4, buffers);
    if sum[1] != textures || sum[2] != buffers { add(5, 1); }
    let barrier: extern "system" fn(usize, u32, usize) = std::mem::transmute(get::<usize>(get::<usize>(list) + 0x490));
    barrier(list, groups, block + 0xa0);
    put(block + 0x1b1a0, 0u128);
    put(block + 0x1b1b0, 0usize);
} }
pub extern "system" fn graphics(block: usize) { unsafe { send(0, block) } }
pub extern "system" fn asynchronous(block: usize) { unsafe { send(1, block) } }
/// 0x144E34010: sends only if something waits.
pub unsafe fn waiting(block: usize) { unsafe { if get::<u32>(block + 0x1b1a0) != 0 { send(0, block); } } }
/// The graphics list of a barrier block, opened if there is none.
pub unsafe fn list(block: usize) -> usize { unsafe {
    if get::<usize>(block + 0x48) == 0 { let open: extern "system" fn(usize) = std::mem::transmute(BASE.load(Relaxed) + OPEN[0]); open(block); SEEN[1].fetch_add(1, Relaxed); }
    get(block + 0x48)
} }
