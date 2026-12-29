//! The state request 0x144DBD6C0 (SGA-LAYER-SPEC.md section 34): compares the wanted state with the stored one, part by part, asks for barriers and stores the new state.
//! Every kind of call must first equal the original PROOF times: the answer, the barriers asked for, and all stored states of the resource. One call in 64 stays compared; one difference ends it.
//! The decision "is a barrier needed" (0x144DBE690) is `needed` below, used only after it gave the title's answer for every possible input (`check_all`).
//! Still the title's own: the extra call for context type 2, 0x144DBE2F0.
use super::barrier_builder::{ASK, CHANGING, asynchronous, explicit, graphics};
use std::{cell::RefCell, fmt::Write as _, sync::{Mutex, atomic::{AtomicU16, AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u16 = 300;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
/// Equal, different, answered alone, left to the original, barriers asked for by us.
pub static SEEN: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static PROVEN: [AtomicU16; 128] = [const { AtomicU16::new(0) }; 128];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
/// A call of a barrier builder: queue, resource, stored word before, after, range.
pub type Build = (usize, usize, u32, u32, [u16; 3]);
thread_local! { pub static BUILDS: RefCell<Option<Vec<Build>>> = const { RefCell::new(None) }; }
const RECORDS: usize = 0xa943ac0;
const STATE_WORDS: usize = 0x61e0760;
const NEEDED: usize = 0x4dbe690;
const TYPE_TWO: usize = 0x4dbe2f0;
const TRANSITION: [usize; 2] = [0x5eb2130, 0x5eb2170];
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
/// The title's 0x144DBE690: context type, planes asked for (1 depth or colour, 2 stencil, 3 both), stored word, wanted state with queue flags.
pub fn needed(kind: u8, planes: u32, stored: u32, wanted: u32) -> bool {
    // Who owned it last (bits 28, 29) against who wants it now.
    let owner = stored >> 28 & 3;
    if wanted & 0x40 != 0 && owner & 1 != 0 || wanted & 0x100 != 0 && matches!(owner, 0 | 3) || wanted & 0x80 != 0 && owner != 3 { return true; }
    let has = stored & 0xcfffffff;
    // Stored states that contain the wanted read already.
    let shader = |kind_two: bool| matches!(has, 1 | 0xa | 0xb) || kind_two && has == 2 || matches!(kind, 1 | 2) && (has == 0x13 || has == 0x14 && planes == 1 || has == 0x15 && planes == 2);
    !match wanted & 0x3f {
        3 => shader(!matches!(kind, 1 | 2)),
        4 => shader(true),
        0xc => matches!(has, 8 | 0xa),
        0xd => matches!(has, 9 | 0xb),
        0x1f => matches!(has, 0x1f | 5),
        w => has == w,
    }
}
/// 0 not checked yet, 1 checked and equal, 2 different; then inputs tried and how many differed.
pub static DECISION: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// Asks the title's function about every input there is: 4 context types, 3 plane masks, 35 states x 4 owners stored, 35 states x 8 flag sets wanted. It only reads.
unsafe fn check_all() { unsafe {
    let theirs: extern "system" fn(u32, u32, u32, u32) -> u8 = std::mem::transmute(BASE.load(Relaxed) + NEEDED);
    let (mut tried, mut bad) = (0u64, 0u64);
    for kind in 0..4u8 { for planes in 1..4u32 { for has in 0..35 * 4u32 { for want in 0..35 * 8u32 {
        let (stored, wanted) = (has % 35 | (has / 35) << 28, want % 35 | (want / 35 & 1) << 6 | (want / 35 >> 1 & 1) << 7 | (want / 35 >> 2) << 8);
        tried += 1;
        let answer = theirs(u32::from(kind), planes, stored, wanted) & 1 != 0;
        if answer != needed(kind, planes, stored, wanted) { bad += 1; if bad <= 12 { if let Ok(mut n) = NOTES.lock() { let _ = writeln!(n, "decision difference: type {kind} planes {planes} stored {stored:#x} wanted {wanted:#x} answer {answer}"); } } }
    } } } }
    DECISION[1].store(tried, Relaxed);
    DECISION[2].store(bad, Relaxed);
    DECISION[0].store(if bad == 0 { 1 } else { 2 }, Relaxed);
} }
static CHECKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// What one request does: stored words of the parts from `first` on, which parts get which barrier, and the answer.
pub struct Plan { key: usize, first: usize, parts: usize, queue: usize, wanted: u32, pub word: u32, whole: bool, pub builds: Vec<Build>, pub touched: Vec<usize>, answer: bool }
pub unsafe fn plan(context: usize, force: bool, res: usize, range: [u16; 3], state: u16, only_ask: bool) -> Option<Plan> { unsafe {
    let b = BASE.load(Relaxed);
    let kind: u8 = get(context + 0x12295);
    let low = match state & 0x3f { 3 | 4 => if kind == 0 { 2 } else { 1 }, 0xc => 8, 0xd => 9, s => s };
    let wanted = u32::from(low | state & !0x3f);
    let queue_bits = if state & 0x40 != 0 { if state & 0x100 != 0 { 0x20000000 } else { 0 } } else if state & 0x100 != 0 { 0x10000000 } else if state & 0x80 != 0 { 0x30000000 } else { 0 };
    let word = get::<u32>(b + STATE_WORDS + 4 * usize::from(low)) | queue_bits;
    // Another function in the context's table than the two known ones: leave it alone.
    let transition = get::<usize>(get::<usize>(context) + 0x10);
    let queue = TRANSITION.iter().position(|t| b + t == transition)?;
    let record: usize = get(get::<usize>(b + RECORDS) + 8 * usize::from(get::<u16>(res + 0x12)) - 8);
    let parts = usize::from(get::<u16>(record + 0x80));
    let first = record + 0x84 + 8 * get::<u32>(context + 0x12190) as usize * parts;
    // The range written out, as 0x144DBE170 does.
    let out = if range[2] <= 0xefff && get::<u16>(res + 0x10) & 0x1f80 == 0x980 { range } else if get::<u16>(res + 0x10) & 0x1f80 == 0x980 { explicit(res) } else { [0, 0x21, 0x1001] };
    let planes = ((2u32 << (out[1] >> 4 & 1)) - 1) << (out[0] >> 4 & 1);
    let theirs: extern "system" fn(u32, u32, u32, u32) -> u8 = std::mem::transmute(b + NEEDED);
    let ours = DECISION[0].load(Relaxed) == 1;
    let need = |stored: u32| force || if ours { needed(kind, planes, stored, u32::from(state)) } else { theirs(u32::from(kind), planes, stored, u32::from(state)) & 1 != 0 };
    let stored = |n: usize| get::<u32>(first + 8 * n);
    if parts == 0 { return None; }
    let mut p = Plan { key: 0, first, parts, queue, wanted, word, whole: false, builds: vec![], touched: vec![], answer: false };
    if range[2] >= 0xf000 && (1..parts).all(|n| stored(n) == stored(0)) {
        p.whole = true;
        p.answer = need(stored(0));
        if p.answer && !only_ask { p.builds.push((queue, res, stored(0), word, range)); p.touched.extend(0..parts); }
    } else {
        let (mip, layer, mips, layers, row) = (usize::from(out[0] & 0xf), usize::from(out[0] >> 5), usize::from(out[1] & 0xf), usize::from(out[1] >> 5), usize::from(out[2] >> 12));
        if mips == 0 { return None; }
        for l in layer..layer + layers { for m in mip..mip + mips {
            let n = l * row + m;
            if n >= parts { return None; }
            if need(stored(n)) { p.answer = true; if !only_ask { p.builds.push((queue, res, stored(n), word, [(l as u16) << 5 | m as u16 & 0xf, 0x21, out[2] & 0xf000])); p.touched.push(n); } }
        } }
    }
    let shape = if p.whole { usize::from(parts > 1) } else { 2 };
    p.key = shape + 4 * usize::from(p.answer) + 8 * usize::from(only_ask) + 16 * usize::from(force) + 32 * usize::from(kind.min(3));
    Some(p)
} }
pub unsafe fn serve(context: usize, force: usize, res: usize, range: usize, state: u32, last: u32) -> usize { unsafe {
    let original = || { let f: extern "system" fn(usize, usize, usize, usize, u32, u32) -> usize = std::mem::transmute(ASK[1].load(Relaxed)); f(context, force, res, range, state, last) };
    let add = |i: usize| SEEN[i].fetch_add(1, Relaxed);
    if SEEN[1].load(Relaxed) != 0 || CHANGING.load(Relaxed) { add(3); return original(); }
    if DECISION[0].load(Relaxed) == 0 && SEEN[0].load(Relaxed) >= 1000 && !CHECKING.swap(true, Relaxed) { check_all(); }
    let given: [u16; 3] = get(range);
    let Some(p) = plan(context, force as u8 != 0, res, given, state as u16, last as u8 != 0) else { add(3); return original() };
    let proven = &PROVEN[p.key];
    if proven.load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        let two: extern "system" fn(usize, usize, usize, u32) = std::mem::transmute(BASE.load(Relaxed) + TYPE_TWO);
        for (i, (queue, res, old, new, part)) in p.builds.iter().enumerate() {
            let at = (part as *const [u16; 3]) as usize;
            if *queue == 0 { graphics(context + 0x12780, *res, *old, *new, at) } else { asynchronous(context + 0x12300, *res, *old, *new, at) }
            if p.whole { for n in &p.touched { put(p.first + 8 * n, *new); } } else { put(p.first + 8 * p.touched[i], *new); }
            if get::<u8>(context + 0x12295) == 2 { two(context, *res, at, p.wanted); }
            add(4);
        }
        add(2);
        return usize::from(p.answer);
    }
    let read = || (0..p.parts).map(|n| get::<u32>(p.first + 8 * n)).collect::<Vec<_>>();
    let mut want = read();
    for n in &p.touched { want[*n] = p.word; }
    let before = BUILDS.replace(Some(vec![]));
    let answer = original();
    let builds = BUILDS.replace(before).unwrap_or_default();
    let has = read();
    if (answer as u8 != 0) == p.answer && builds == p.builds && has == want { add(0); let n = proven.load(Relaxed); if n < PROOF { proven.store(n + 1, Relaxed); } }
    else { add(1); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let at = has.iter().zip(&want).position(|(a, b)| a != b);
        let _ = writeln!(n, "request difference: key {} queue {} state {state:#x} range {given:x?} parts {} answer {} ours {}; {} barriers, ours {}: {:x?} / {:x?}; first other state at {at:?}: {:x?} / {:x?}", p.key, p.queue, p.parts, answer as u8, p.answer, builds.len(), p.builds.len(), builds.first(), p.builds.first(), at.map(|i| has[i]), at.map(|i| want[i])); } } }
    answer
} }
/// Kinds of calls seen: shape (0 one part, 1 whole, 2 per part) + 4 needed + 8 only asked + 16 forced + 32 x context type.
pub fn proven() -> String { let mut s = String::new(); for (i, v) in PROVEN.iter().enumerate() { let n = v.load(Relaxed); if n != 0 { let _ = write!(s, " {i}{}", if n < PROOF { "?" } else { "" }); } } s }
