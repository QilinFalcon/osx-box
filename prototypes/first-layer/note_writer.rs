//! The first-use note writer 0x144DBD700 (SGA-LAYER-SPEC.md section 35): the first time a recording uses a resource, it gets a note in upload memory; later parts are added to the same note.
//! Compared first: the note's bytes, its place, the chain, the record and the upload position. When the upload block is full, the original does the call (it fetches a new block).
use super::barrier_builder::{ASK, CHANGING, explicit};
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 5000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
/// New note equal, added part equal, different, answered alone, left to the original.
pub static SEEN: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
const RECORDS: usize = 0xa943ac0;
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
struct Plan { fresh: bool, note: usize, size: usize, used: u32, own: usize, stamp_at: usize, stamp: u32, same_stamp: bool, tail: usize, bits: Vec<usize>, value: u32 }
unsafe fn plan(context: usize, flag: bool, res: usize, range: [u16; 3], state: u16) -> Option<Plan> { unsafe {
    let record: usize = get(get::<usize>(BASE.load(Relaxed) + RECORDS) + 8 * usize::from(get::<u16>(res + 0x12)) - 8);
    let parts = usize::from(get::<u16>(record + 0x80));
    let own = record + 8 * get::<u32>(context + 0x12300) as usize;
    let stamp_at = record + 0x50 + 4 * get::<u32>(context + 0x12190) as usize;
    let stamp: u32 = get(context + 0x12194);
    let same_stamp = get::<u32>(stamp_at) == stamp;
    let old: usize = get(own);
    let fresh = old == 0 || !same_stamp;
    let size = 0x10 + (10 * parts + 7) / 8;
    let mut used: u32 = get(context + 0x121c0);
    let mut note = old;
    if fresh {
        let base: usize = get(context + 0x121b0);
        note = (base + used as usize + 7) & !7;
        let end = (note + size + 4 - base) as u32;
        // A ring: free up to the limit, or, when we are past the limit already, up to the end of the block.
        let limit: u32 = get(context + 0x121d0);
        if limit <= end && !(used >= limit && note + size + 4 <= base + get::<u32>(context + 0x121b8) as usize) { return None; }
        used = end - 4;
    }
    let out = if parts == 1 { [0, 0x21, 0x1001] } else if range[2] > 0xefff { explicit(res) } else { range };
    let row = usize::from(out[2] >> 12);
    let mut bits = vec![];
    for l in 0..usize::from(out[1] >> 5) { for m in 0..usize::from(out[1] & 0xf) {
        let n = (usize::from(out[0] >> 5) + l) * row + usize::from(out[0] & 0xf) + m;
        if n >= parts { return None; }
        bits.push(10 * n);
    } }
    Some(Plan { fresh, note, size, used, own, stamp_at, stamp, same_stamp, tail: get(context + 0x12760), bits, value: u32::from(state) | u32::from(flag) << 9 })
} }
/// Writes 10 bits per part into note bytes that start at `at`. The offset in a byte is always even, so two bytes hold any of them and nothing past the note is touched.
unsafe fn fill(at: usize, p: &Plan) { unsafe {
    for bit in &p.bits {
        let byte = at + 0x10 + bit / 8;
        let shift = bit % 8;
        let old = u32::from(get::<u16>(byte));
        put(byte, (old & !(0x3ff << shift) | (p.value & 0x3ff) << shift) as u16);
    }
} }
pub unsafe fn serve(context: usize, flag: usize, res: usize, range: usize, state: u32, last: u32) -> usize { unsafe {
    let original = || { let f: extern "system" fn(usize, usize, usize, usize, u32, u32) -> usize = std::mem::transmute(ASK[0].load(Relaxed)); f(context, flag, res, range, state, last) };
    let add = |i: usize| SEEN[i].fetch_add(1, Relaxed);
    // Flag and state bits above the ten would spill into the next part; none seen, left alone.
    if SEEN[2].load(Relaxed) != 0 || CHANGING.load(Relaxed) || state as u16 > 0x1ff || flag as u8 > 1 { add(4); return original(); }
    let given: [u16; 3] = get(range);
    let Some(p) = plan(context, flag as u8 != 0, res, given, state as u16) else { add(4); return original() };
    if SEEN[usize::from(!p.fresh)].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        if p.fresh {
            std::ptr::write_bytes(p.note as *mut u8, 0, p.size);
            put(p.note + 8, res);
            put(context + 0x121c0, p.used);
            put(p.own, p.note);
            if !p.same_stamp { put(p.own + 0x28, 0usize); put(p.stamp_at, p.stamp); }
            put(p.tail, p.note);
            put(context + 0x12760, p.note);
        }
        fill(p.note, &p);
        add(3);
        return 0;
    }
    let mut want = if p.fresh { let mut v = vec![0u8; p.size]; v[8..16].copy_from_slice(&res.to_le_bytes()); v } else { std::slice::from_raw_parts(p.note as *const u8, p.size).to_vec() };
    fill(want.as_mut_ptr() as usize, &p);
    let second = if p.fresh && !p.same_stamp { 0 } else { get::<usize>(p.own + 0x28) };
    let answer = original();
    let has = std::slice::from_raw_parts(p.note as *const u8, p.size);
    let place = [get::<usize>(p.own), get::<u32>(p.stamp_at) as usize, get::<usize>(p.own + 0x28), get::<u32>(context + 0x121c0) as usize, get::<usize>(context + 0x12760), if p.fresh { get::<usize>(p.tail) } else { 0 }];
    let expect = [p.note, p.stamp as usize, second, p.used as usize, if p.fresh { p.note } else { p.tail }, if p.fresh { p.note } else { 0 }];
    if has == want && place == expect { add(usize::from(!p.fresh)); }
    else { add(2); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let at = has.iter().zip(&want).position(|(a, b)| a != b); let _ = writeln!(n, "note difference: new {} state {state:#x} flag {} range {given:x?} size {:#x}; byte {at:?}: {:x?} / {:x?}; place {place:x?} / {expect:x?}", p.fresh, flag as u8, p.size, at.map(|i| has[i]), at.map(|i| want[i])); } } }
    answer
} }
