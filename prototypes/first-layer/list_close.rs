//! Closing a graphics list, 0x140007270(barrier block) (SGA-LAYER-SPEC.md section 56): waiting barriers, Close, the list's record chain moved behind the finished ones, one use of the upload block given back.
//! Compared first: what the original leaves behind against what we expect. A Metal 4 layer replaces the one Close call.
use super::{barrier_builder::CHANGING, barrier_send};
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 1000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Equal, different, answered alone, left, no list, records moved, uses given back, blocks freed, Close errors.
pub static SEEN: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
/// The record of the upload block an address lies in: start of the upload memory, records, block size.
unsafe fn block_record(at: usize) -> usize { unsafe {
    let b = BASE.load(Relaxed);
    let n = (at - get::<usize>(b + 0x75df1b8)) / get::<u32>(b + 0x75df1cc) as usize;
    get::<usize>(b + 0x75df1c0) + 0x58 * n
} }
/// Everything the function changes, but for the list itself: places and the values they get, in order.
unsafe fn plan(block: usize) -> (Vec<(usize, usize)>, usize) { unsafe {
    let mut out = vec![(block + 0x48, 0)];
    let (mut link, mut record): (usize, usize) = (get(block + 0x58), get(block + 0x68));
    let mut moved = 0;
    while record != 0 {
        out.push((link, record));
        out.push((block + 0x60, link));
        link = record + 0x70;
        out.push((block + 0x58, link));
        record = get(link);
        moved += 1;
    }
    out.push((block + 0x68, 0));
    out.push((block + 0x70, block + 0x68));
    (out, moved)
} }
/// Use count, end of the chain of free blocks and its length after giving back a use.
unsafe fn after_use(block: usize) -> Option<(usize, u32, usize, u32)> { unsafe {
    let at: usize = get(block + 0x18);
    if at == 0 { return None; }
    let (record, c) = (block_record(at), block - 0x12780);
    let left = get::<u32>(record + 0x20).wrapping_sub(1);
    let freed = left == 0;
    Some((record, left, if freed { record + 0x38 } else { get(c + 0x12200) }, get::<u32>(c + 0x12208).wrapping_add(freed.into())))
} }
pub extern "system" fn close(block: usize) { unsafe {
    let add = |i: usize, n: u64| { SEEN[i].fetch_add(n, Relaxed); };
    let original = || { let f: extern "system" fn(usize) = std::mem::transmute(ORIGINAL.load(Relaxed)); f(block) };
    if SEEN[1].load(Relaxed) != 0 || CHANGING.load(Relaxed) { add(3, 1); return original(); }
    // The original's first step; its own send then finds nothing waiting.
    barrier_send::waiting(block);
    let list: usize = get(block + 0x48);
    if list == 0 { return add(4, 1); }
    let (writes, moved) = plan(block);
    let used = after_use(block);
    let c = block - 0x12780;
    let last = get::<usize>(block + 0x58) - 0x70;
    if SEEN[0].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        let close: extern "system" fn(usize) -> i32 = std::mem::transmute(get::<usize>(get::<usize>(list) + 0x48));
        if close(list) < 0 { put(last, 1u8); put(last + 0x20, usize::MAX); add(8, 1); }
        for (at, v) in writes { put(at, v); }
        if let Some((record, left, _, _)) = used {
            put(record + 0x20, left);
            add(6, 1);
            if left == 0 {
                put(record + 0x40, 0usize);
                put(get::<usize>(c + 0x12200), record);
                put(c + 0x12200, record + 0x38);
                put(c + 0x12208, get::<u32>(c + 0x12208).wrapping_add(1));
                add(7, 1);
            }
            put(block + 0x18, 0usize);
        }
        add(5, moved as u64);
        return add(2, 1);
    }
    original();
    // Only the last value of a place counts.
    let wrong = writes.iter().enumerate().find(|(i, (at, v))| !writes[i + 1..].iter().any(|w| w.0 == *at) && get::<usize>(*at) != *v).map(|(_, w)| *w);
    let given = used.is_none_or(|(record, left, end, n)| get::<u32>(record + 0x20) == left && get::<usize>(c + 0x12200) == end && get::<u32>(c + 0x12208) == n && get::<usize>(block + 0x18) == 0);
    if wrong.is_none() && given { add(0, 1); }
    else { add(1, 1); if let Ok(mut n) = NOTES.lock() && n.len() < 4000 { let _ = writeln!(n, "close difference: place {:x?} (block {block:x}) moved {moved} use {used:x?} right {given}", wrong); } }
} }
