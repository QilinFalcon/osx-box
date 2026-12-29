//! Joining first-use notes with what was submitted before (SGA-LAYER-SPEC.md section 32): 0x142474F80 with 0x144E3B090, called by the resolver 0x1402A42D0 for every finished list, in submission order.
//! For PROOF chains the original runs and the requests it makes must be the ones we read from the notes; then we do it, one chain in 64 stays compared, and one difference ends it.
use super::barrier_builder::{CHANGING, STEPS, Step, explicit};
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 5000;
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Bytes from the start of a thread's TLS array to the title's entry.
static ENTRY: AtomicUsize = AtomicUsize::new(0);
/// WinMac maps the exe as a DLL, so its loader turns `mov r64, gs:[0x58]` into `call thunk; nop4`, where the thunk also adds the title's index (winmac-loader/src/tls.rs). Here at 0x142474F8E, register rax.
const LOAD: usize = 0x2474f8e;
pub fn set_base(b: usize) -> Result<(), String> { unsafe {
    BASE.store(b, Relaxed);
    let at = b + LOAD;
    if get::<u8>(at) == 0xe8 {
        let thunk = (at + 5).wrapping_add_signed(get::<i32>(at + 1) as isize);
        if get::<[u8; 12]>(thunk) != [0x65, 0x48, 0x8b, 4, 0x25, 0x58, 0, 0, 0, 0x48, 0x8d, 0x80] || get::<u8>(thunk + 16) != 0xc3 { return Err("unknown thread block thunk".into()); }
        ENTRY.store(get::<u32>(thunk + 12) as usize, Relaxed);
    }
    Ok(())
} }
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Chains equal, different, done by us, left; by us: parts asked, parts that needed a barrier, fix-up lists opened, microseconds spent (opening, recording and closing those lists included).
pub static SEEN: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static NANOS: AtomicU64 = AtomicU64::new(0);
/// Nanoseconds of that in opening and in closing the fix-up lists.
pub static LISTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
pub static NOTES: Mutex<String> = Mutex::new(String::new());
/// Places in the image: the fix-up context pointer, "its list is open", open it, close it, the record table.
const FIX: usize = 0x75defe8;
const IS_OPEN: usize = 0x75deff0;
const OPEN: usize = 0x36bc0;
const CLOSE: usize = 0x4e9e100;
const RECORDS: usize = 0xa943ac0;
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
fn add(i: usize) { SEEN[i].fetch_add(1, Relaxed); }
/// The requests one note asks for: 10 bits per part, state (9) and flag (1); state 0 means the part was not used.
unsafe fn read(note: usize, steps: &mut Vec<Step>) { unsafe {
    let res: usize = get(note + 8);
    let record: usize = get(get::<usize>(BASE.load(Relaxed) + RECORDS) + 8 * usize::from(get::<u16>(res + 0x12)) - 8);
    let word = |part: usize| { let bit = 10 * part; let v = get::<u32>(note + 0x10 + bit / 8) >> (bit % 8); (v & 0x1ff) as u16 | ((v >> 9 & 1) as u16) << 15 };
    if get::<u16>(record + 0x80) == 1 { steps.push((1, res, [0xffff; 3], word(0))); return; }
    let whole = explicit(res);
    let row = usize::from(whole[2] >> 12);
    for layer in 0..usize::from(whole[1] >> 5) { for mip in 0..usize::from(whole[1] & 0xf) {
        let state = word(layer * row + mip);
        if state & 0x1ff != 0 { steps.push((1, res, [(layer as u16) << 5 | mip as u16, whole[1] & 0x10 | 0x21, whole[2]], state)); }
    } }
} }
unsafe fn all(chain: usize) -> Vec<Step> { unsafe { let (mut v, mut n) = (vec![], chain); while n != 0 { read(n, &mut v); n = get(n); } v } }
/// The title's "current context" of this thread.
unsafe fn current() -> usize { let block: usize; unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) block, options(nostack, readonly, preserves_flags)); get::<usize>(block + ENTRY.load(Relaxed)) + 0x12a8 } }
unsafe fn join(chain: usize) { unsafe {
    let b = BASE.load(Relaxed);
    let is_open = || get::<u8>(b + IS_OPEN) == 1;
    if chain == 0 && !is_open() { return; }
    let context: usize = get(b + FIX);
    let place = current();
    let before: usize = get(place);
    put(place, context);
    let call = |at: usize| { let f: extern "system" fn(usize) = std::mem::transmute(at); f(context) };
    let (mut note, mut steps) = (chain, vec![]);
    while note != 0 {
        steps.clear();
        read(note, &mut steps);
        for (_, res, range, state) in &steps {
            add(4);
            let ask = |only: u32| super::state_request::serve(context, usize::from(state >> 15), *res, (range as *const [u16; 3]) as usize, u32::from(state & 0x1ff), only) as u8 != 0;
            // Without an open list, first ask if a barrier is needed at all; most are not.
            if !is_open() { if !ask(1) { continue; } let s = std::time::Instant::now(); call(b + OPEN); LISTS[0].fetch_add(s.elapsed().as_nanos() as u64, Relaxed); add(6); }
            if ask(0) { add(5); }
        }
        note = get(note);
    }
    let s = std::time::Instant::now();
    call(b + CLOSE);
    LISTS[1].fetch_add(s.elapsed().as_nanos() as u64, Relaxed);
    put(place, before);
} }
pub extern "system" fn resolve(chain: usize) { unsafe {
    let original = || { let f: extern "system" fn(usize) = std::mem::transmute(ORIGINAL.load(Relaxed)); f(chain) };
    if SEEN[1].load(Relaxed) != 0 || CHANGING.load(Relaxed) { add(3); return original(); }
    let done = SEEN[0].load(Relaxed) + SEEN[2].load(Relaxed);
    if SEEN[0].load(Relaxed) >= PROOF && done % 64 != 0 {
        let start = std::time::Instant::now();
        join(chain);
        let all = NANOS.fetch_add(start.elapsed().as_nanos() as u64, Relaxed);
        SEEN[7].store(all / 1000, Relaxed);
        add(2);
        return;
    }
    let want = all(chain);
    let before = STEPS.replace(Some(vec![]));
    original();
    let mut has = STEPS.replace(before).unwrap_or_default();
    // "Is it needed?" and "do it" are two calls with the same arguments.
    has.dedup();
    if has == want { add(0); } else { add(1); if let Ok(mut n) = NOTES.lock() { let at = has.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(has.len().min(want.len())); let _ = writeln!(n, "first-use difference: {} steps, ours {}; at {at}: {:x?} ours {:x?}", has.len(), want.len(), has.get(at), want.get(at)); } }
} }
