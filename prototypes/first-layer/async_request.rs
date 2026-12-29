//! The async queue's state request 0x145464120(context, force, resource, range, state) (SGA-LAYER-SPEC.md section 44): the normal request for every part this recording knows already; unknown parts are left alone, without a note.
//! Compared first: the barriers built and the state words afterwards.
use super::{barrier_builder::{ASK, CHANGING, explicit}, state_request::{self, BUILDS, Build}};
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 1000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
/// Equal, different, answered alone, left; of all planned ones: nothing known, everything known, mixed.
pub static SEEN: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
/// The ranges to ask for, the first state word, how many parts, and the kind (as counted).
unsafe fn plan(c: usize, res: usize, range: [u16; 3]) -> Option<(Vec<[u16; 3]>, usize, usize, usize)> { unsafe {
    if get::<u8>(c + 0x1220c) != 1 { return Some((vec![], 0, 0, 0)); }
    let record: usize = get(get::<usize>(BASE.load(Relaxed) + 0xa943ac0) + 8 * usize::from(get::<u16>(res + 0x12)) - 8);
    let parts = usize::from(get::<u16>(record + 0x80));
    let first = record + 0x84 + 8 * get::<u32>(c + 0x12190) as usize * parts;
    let stamp: u32 = get(c + 0x12194);
    let known = |n: usize| get::<u32>(first + 8 * n + 4) == stamp;
    if parts == 1 { let k = known(0); return Some((if k { vec![[0xffff; 3]] } else { vec![] }, first, 1, usize::from(k))); }
    let whole = if range[2] > 0xefff { explicit(res) } else { range };
    let (l0, m0, row) = (usize::from(whole[0] >> 5), usize::from(whole[0] & 0xf), usize::from(whole[2] >> 12));
    let each: Vec<(usize, usize, usize)> = (l0..l0 + usize::from(whole[1] >> 5)).flat_map(|l| (m0..m0 + usize::from(whole[1] & 0xf)).map(move |m| (l, m, l * row + m))).collect();
    if each.is_empty() || each.iter().any(|e| e.2 >= parts) { return None; }
    let n = each.iter().filter(|e| known(e.2)).count();
    if n == 0 { return Some((vec![], first, parts, 0)); }
    if n == each.len() { return Some((vec![range], first, parts, 1)); }
    Some((each.iter().filter(|e| known(e.2)).map(|e| [(e.0 as u16) << 5 | e.1 as u16, 0x21, whole[2] & 0xf000]).collect(), first, parts, 2))
} }
pub unsafe fn serve(c: usize, force: usize, res: usize, range: usize, state: u32) -> usize { unsafe {
    let add = |i: usize| { SEEN[i].fetch_add(1, Relaxed); };
    let original = || { let f: extern "system" fn(usize, usize, usize, usize, u32) -> usize = std::mem::transmute(ASK[2].load(Relaxed)); f(c, force, res, range, state) };
    if SEEN[1].load(Relaxed) != 0 || CHANGING.load(Relaxed) { add(3); return original(); }
    let Some((asks, first, parts, kind)) = plan(c, res, get(range)) else { add(3); return original() };
    if SEEN[0].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        for r in &asks { state_request::serve(c, force, res, (r as *const [u16; 3]) as usize, state, 0); }
        add(4 + kind); add(2);
        return 0;
    }
    let mut builds: Vec<Build> = vec![];
    let read = || (0..parts).map(|n| get::<u32>(first + 8 * n)).collect::<Vec<_>>();
    let mut want = read();
    for r in &asks {
        let Some(p) = state_request::plan(c, force as u8 != 0, res, *r, state as u16, false) else { add(3); return original() };
        for n in &p.touched { want[*n] = p.word; }
        builds.extend(p.builds);
    }
    let before = BUILDS.replace(Some(vec![]));
    let answer = original();
    let has = BUILDS.replace(before).unwrap_or_default();
    if has == builds && read() == want { add(0); add(4 + kind); }
    else { add(1); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let _ = writeln!(n, "async request difference: state {state:#x} range {:x?} parts {parts} kind {kind}: {has:x?} / {builds:x?}", get::<[u16; 3]>(range)); } } }
    answer
} }
