//! The last-state note 0x144DBE2F0(context, resource, range, state) (SGA-LAYER-SPEC.md section 36): lists of type 2 write down the state each part is left in, 9 bits a part, in a second chain of notes.
//! Compared first, like note_writer.rs; a full upload block stays with the original.
use super::barrier_builder::{CHANGING, explicit};
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 2000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// New note equal, added part equal, different, answered alone, left, nothing to do (not a type 2 list).
pub static SEEN: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
struct Plan { fresh: bool, note: usize, size: usize, used: u32, record: usize, index: usize, stamp_at: usize, stamp: u32, same_stamp: bool, tail: usize, bits: Vec<usize> }
unsafe fn plan(c: usize, res: usize, range: [u16; 3]) -> Option<Plan> { unsafe {
    let record: usize = get(get::<usize>(BASE.load(Relaxed) + 0xa943ac0) + 8 * usize::from(get::<u16>(res + 0x12)) - 8);
    let parts = usize::from(get::<u16>(record + 0x80));
    let index = 8 * get::<u32>(c + 0x12300) as usize;
    let stamp_at = record + 0x50 + 4 * get::<u32>(c + 0x12190) as usize;
    let stamp: u32 = get(c + 0x12194);
    let same_stamp = get::<u32>(stamp_at) == stamp;
    let old: usize = get(record + 0x28 + index);
    let fresh = old == 0 || !same_stamp;
    let size = 0x10 + (9 * parts + 7) / 8;
    let (mut used, mut note): (u32, usize) = (get(c + 0x121c0), old);
    if fresh {
        let base: usize = get(c + 0x121b0);
        note = (base + used as usize + 7) & !7;
        let end = (note + size + 4 - base) as u32;
        let limit: u32 = get(c + 0x121d0);
        if limit <= end && !(used >= limit && note + size + 4 <= base + get::<u32>(c + 0x121b8) as usize) { return None; }
        used = end - 4;
    }
    let out = if parts == 1 { [0, 0x21, 0x1001] } else if range[2] > 0xefff { explicit(res) } else { range };
    let row = usize::from(out[2] >> 12);
    let mut bits = vec![];
    for l in 0..usize::from(out[1] >> 5) { for m in 0..usize::from(out[1] & 0xf) {
        let n = (usize::from(out[0] >> 5) + l) * row + usize::from(out[0] & 0xf) + m;
        if n >= parts { return None; }
        bits.push(9 * n);
    } }
    Some(Plan { fresh, note, size, used, record, index, stamp_at, stamp, same_stamp, tail: get(c + 0x12768), bits })
} }
/// Shift at most 7 and 9 bits: two bytes always hold a part.
unsafe fn fill(at: usize, p: &Plan, state: u32) { unsafe { for bit in &p.bits {
    let byte = at + 0x10 + bit / 8;
    let shift = bit % 8;
    put(byte, (u32::from(get::<u16>(byte)) & !(0x1ff << shift) | state << shift) as u16);
} } }
pub extern "system" fn note(c: usize, res: usize, range: usize, state: u32) { unsafe {
    let add = |i: usize| { SEEN[i].fetch_add(1, Relaxed); };
    let original = || { let f: extern "system" fn(usize, usize, usize, u32) = std::mem::transmute(ORIGINAL.load(Relaxed)); f(c, res, range, state) };
    if get::<u8>(c + 0x12295) == 1 || get::<u8>(c + 0xd) != 0 { add(5); return; }
    let state16 = state & 0xffff;
    if SEEN[2].load(Relaxed) != 0 || CHANGING.load(Relaxed) || state16 > 0x1ff { add(4); return original(); }
    let given: [u16; 3] = get(range);
    let Some(p) = plan(c, res, given) else { add(4); return original() };
    if SEEN[usize::from(!p.fresh)].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        if p.fresh {
            std::ptr::write_bytes(p.note as *mut u8, 0, p.size);
            put(p.note + 8, res);
            put(c + 0x121c0, p.used);
            put(p.record + 0x28 + p.index, p.note);
            if !p.same_stamp { put(p.record + p.index, 0usize); put(p.stamp_at, p.stamp); }
            put(p.tail, p.note);
            put(c + 0x12768, p.note);
        }
        fill(p.note, &p, state16);
        return add(3);
    }
    let mut want = if p.fresh { let mut v = vec![0u8; p.size]; v[8..16].copy_from_slice(&res.to_le_bytes()); v } else { std::slice::from_raw_parts(p.note as *const u8, p.size).to_vec() };
    // A spare byte: the last part's second byte may lie just past the note, where nothing is changed.
    want.push(0);
    fill(want.as_mut_ptr() as usize, &p, state16);
    want.pop();
    let first = if p.fresh && !p.same_stamp { 0 } else { get::<usize>(p.record + p.index) };
    original();
    let has = std::slice::from_raw_parts(p.note as *const u8, p.size);
    let place = [get::<usize>(p.record + 0x28 + p.index), get::<u32>(p.stamp_at) as usize, get(p.record + p.index), get::<u32>(c + 0x121c0) as usize, get(c + 0x12768), if p.fresh { get(p.tail) } else { 0 }];
    let expect = [p.note, p.stamp as usize, first, p.used as usize, if p.fresh { p.note } else { p.tail }, if p.fresh { p.note } else { 0 }];
    if has == want && place == expect { add(usize::from(!p.fresh)); }
    else { add(2); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let at = has.iter().zip(&want).position(|(a, b)| a != b); let _ = writeln!(n, "last-state difference: new {} state {state:#x} range {given:x?} size {:#x} byte {at:?} place {place:x?} / {expect:x?}", p.fresh, p.size); } } }
} }
