//! Clearing the bound targets, 0x1450A5EB0(context, colour mask, depth, stencil) (SGA-LAYER-SPEC.md section 41). The clear values belong to the resource.
//! Compared first with the listening list of draw_flush.rs.
use super::{barrier_builder::{CHANGING, STEPS, explicit}, barrier_send, draw_flush::{self, Call, Plan}};
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 2000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Equal, different, answered alone, left; colour clears, depth clears, of them with stencil, groups of three or more.
pub static SEEN: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
pub const DEPTH: u32 = 0x198; pub const COLOUR: u32 = 0x1a0; pub const HINT: u32 = 0x328;
const BLOCK: usize = 0x12780;
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
unsafe fn record(res: usize) -> usize { unsafe { get(get::<usize>(BASE.load(Relaxed) + 0xa943ac0) + 8 * usize::from(get::<u16>(res + 0x12)) - 8) } }
/// The clear value of a resource: 96 bytes a part behind the start of the state words.
unsafe fn value_at(res: usize) -> usize { unsafe { let r = record(res); r + 0x84 + 96 * usize::from(get::<u16>(r + 0x80)) } }
/// What is cleared: view, resource, state afterwards.
struct Work { plan: Plan, calls: Vec<Call>, after: Vec<(usize, usize, u16)> }
/// Nothing: a resource without a record, which the original would follow into other memory.
unsafe fn work(c: usize, mask: u32, depth: bool, stencil: bool) -> Option<Work> { unsafe {
    let known = |res: usize| res != 0 && get::<u16>(res + 0x12).wrapping_sub(1) < get::<u16>(BASE.load(Relaxed) + 0xa943ab8);
    let mut w = Work { plan: Plan::default(), calls: vec![], after: vec![] };
    for i in 0..get::<u32>(c + 0x1268c).min(8) as usize {
        if mask >> i & 1 == 0 { continue; }
        let view: usize = get(c + 0x12640 + 8 * i);
        if view == 0 { continue; }
        let res: usize = get(view + 8);
        if !known(res) { return None; }
        draw_flush::touch(&mut w.plan, c, view, 0x1d);
        let from = value_at(res);
        w.calls.push(Call { method: COLOUR, at: 0, value: get(view + 0x20), data: vec![get(from), get(from + 8)] });
        w.after.push((view, res, 0x10e));
    }
    let view: usize = get(c + 0x12680);
    if view != 0 && (depth || stencil) {
        let res: usize = get(view + 8);
        if !known(res) { return None; }
        let stencil = stencil && matches!(get::<u8>(res + 0x3f), 0x14 | 0x76);
        if depth || stencil {
            draw_flush::touch(&mut w.plan, c, view, 0x1e);
            let from = value_at(res);
            w.calls.push(Call { method: DEPTH, at: u32::from(depth) | u32::from(stencil) << 1, value: get(view + 0x20), data: vec![get::<u32>(from).into(), get::<u8>(from + 4).into()] });
            w.after.push((view, res, 0x10f));
        }
    }
    if w.calls.len() >= 3 {
        let hint = |on: u64| Call { method: HINT, at: 2, value: on, data: vec![] };
        w.calls.insert(0, hint(1));
        w.calls.push(hint(0));
    }
    Some(w)
} }
/// The state words of a view's parts.
unsafe fn words(c: usize, view: usize, res: usize) -> Vec<usize> { unsafe {
    let r = record(res);
    let parts = usize::from(get::<u16>(r + 0x80));
    let first = r + 0x84 + 8 * get::<u32>(c + 0x12190) as usize * parts;
    if parts == 1 { return vec![first]; }
    let range: [u16; 3] = get(view + 0x18);
    let whole = if range[2] > 0xefff { explicit(res) } else { range };
    let (l0, m0, row) = (usize::from(whole[0] >> 5), usize::from(whole[0] & 0xf), usize::from(whole[2] >> 12));
    (l0..l0 + usize::from(whole[1] >> 5)).flat_map(|l| (m0..m0 + usize::from(whole[1] & 0xf)).map(move |m| first + 8 * (l * row + m))).collect()
} }
unsafe fn send(list: usize, s: &Call) { unsafe {
    let f: usize = get(get::<usize>(list) + s.method as usize);
    match s.method {
        COLOUR => { let f: extern "system" fn(usize, u64, usize, u32, usize) = std::mem::transmute(f); f(list, s.value, s.data.as_ptr() as usize, 0, 0) }
        DEPTH => { let f: extern "system" fn(usize, u64, u32, f32, u8, u32, usize) = std::mem::transmute(f); f(list, s.value, s.at, f32::from_bits(s.data[0] as u32), s.data[1] as u8, 0, 0) }
        _ => { let f: extern "system" fn(usize, u32, u32) = std::mem::transmute(f); f(list, s.at, s.value as u32) }
    }
} }
fn count(calls: &[Call]) { for s in calls { let one = |i: usize| { SEEN[i].fetch_add(1, Relaxed); }; match s.method { COLOUR => one(4), DEPTH => { one(5); if s.at & 2 != 0 { one(6); } } _ => if s.value != 0 { one(7) } } } }
pub extern "system" fn clear(c: usize, mask: u32, depth: u32, stencil: u32) { unsafe {
    let add = |i: usize| { SEEN[i].fetch_add(1, Relaxed); };
    let original = || { let f: extern "system" fn(usize, u32, u32, u32) = std::mem::transmute(ORIGINAL.load(Relaxed)); f(c, mask, depth, stencil) };
    let list: usize = get(c + BLOCK + 0x48);
    let table = draw_flush::methods();
    let fast = |l: usize| get::<usize>(l + 0x18) < get::<usize>(l + 0x30);
    if SEEN[1].load(Relaxed) != 0 || CHANGING.load(Relaxed) || table == 0 || list != 0 && (get::<usize>(list) == table || fast(list)) || depth as u8 > 1 || stencil as u8 > 1 { add(3); return original(); }
    let Some(w) = work(c, mask, depth as u8 != 0, stencil as u8 != 0) else { add(3); return original() };
    if SEEN[0].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        draw_flush::settle(c, &w.plan);
        if !w.calls.is_empty() {
            let list = barrier_send::list(c + BLOCK);
            barrier_send::waiting(c + BLOCK);
            for s in &w.calls { send(list, s); }
        }
        let stamp = u64::from(get::<u32>(c + 0x12194)) << 32;
        let last: extern "system" fn(usize, usize, usize, u32) = std::mem::transmute(BASE.load(Relaxed) + 0x4dbe2f0);
        for (view, res, state) in &w.after {
            for at in words(c, *view, *res) { put(at, stamp | 0x10000000 | u64::from(state & 0x3f)); }
            last(c, *res, view + 0x18, u32::from(*state));
        }
        count(&w.calls);
        return add(2);
    }
    if list == 0 { add(3); return original(); }
    let outer = STEPS.replace(Some(vec![]));
    let heard = draw_flush::listen(c, list, table, original);
    let steps = STEPS.replace(outer).unwrap_or_default();
    let Some((calls, _)) = heard else { return add(3) };
    let mut bad = String::new();
    let mine: Vec<&Call> = calls.iter().filter(|d| d.method != draw_flush::BARRIER).collect();
    if calls.iter().skip(1).any(|d| d.method == draw_flush::BARRIER) { bad.push_str("a barrier after the first call; "); }
    if mine.len() != w.calls.len() || mine.iter().zip(&w.calls).any(|(a, b)| *a != b) { let _ = write!(bad, "calls {mine:x?} / {:x?}; ", w.calls); }
    if steps != w.plan.touches { let _ = write!(bad, "states {steps:x?} / {:x?}; ", w.plan.touches); }
    if w.plan.mark_used && get::<u8>(c + 0x121a4) != 1 { bad.push_str("not marked; "); }
    let stamp = u64::from(get::<u32>(c + 0x12194)) << 32;
    for (view, res, state) in &w.after { for at in words(c, *view, *res) { let (has, want): (u64, u64) = (get(at), stamp | 0x10000000 | u64::from(state & 0x3f)); if has != want { let _ = write!(bad, "part {has:x} / {want:x}; "); } } }
    if bad.is_empty() { add(0); count(&w.calls); }
    else { add(1); if let Ok(mut n) = NOTES.lock() { if n.len() < 5000 { let _ = writeln!(n, "clear difference: mask {mask:x} depth {depth:x} stencil {stencil:x}: {}", &bad[..bad.len().min(1500)]); } } }
} }
