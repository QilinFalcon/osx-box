//! The draw flush (SGA-LAYER-SPEC.md section 40): full 0x140032520 and arguments only 0x140032130. Turns what the engine bound into list calls just before a draw, moves the targets to their states and starts what is a render pass on Metal.
//! Compared first, like compute_flush.rs: the original gets a stand-in list that notes each call with the memory it points to; state requests and first-use notes are heard; the context's "last set" area must be as our rules say.
use super::{barrier_builder::{self, CHANGING, STEPS, Step, explicit}, barrier_send, clear_targets, table_filler};
use std::{cell::Cell, fmt::Write as _, sync::{Mutex, OnceLock, atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::{AcqRel, Relaxed}}}};
const PROOF: u64 = 20000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
/// Full, arguments only.
pub static ORIGINAL: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Full: equal, different, answered alone, left. Arguments only (called on its own): the same four.
pub static SEEN: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
/// What the game asks for: target sets; shading rate set, of them coarser than 1x1; depth bounds set, of them not 0 to 1; sample mask set; pipelines; index buffers; vertex buffers; viewports; new tables; root buffers; first-use targets.
pub static ASKED: [AtomicU64; 13] = [const { AtomicU64::new(0) }; 13];
/// Sample masks sent by our side: value, first target format, depth state; how often.
pub static MASKS: Mutex<Vec<([u64; 3], u64)>> = Mutex::new(vec![]);
pub fn masks() -> String { let Ok(m) = MASKS.lock() else { return String::new() }; let mut m = m.clone(); m.sort_by_key(|e| std::cmp::Reverse(e.1)); m.iter().take(40).map(|e| format!(" {:x}/{:x}/{:x}:{}", e.0[0], e.0[1], e.0[2], e.1)).collect() }
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
const BLOCK: usize = 0x12780;
const TOPOLOGY: u32 = 0xa0; const VIEWPORT: u32 = 0xa8; const SCISSOR: u32 = 0xb0; const BLEND: u32 = 0xb8; const STENCIL: u32 = 0xc0; const PIPELINE: u32 = 0xc8; const ROOT: u32 = 0x110;
const TABLE: u32 = 0x120; const CONSTANTS: u32 = 0x140; const READ: u32 = 0x160; const WRITE: u32 = 0x170; const INDEX: u32 = 0x178; const VERTEX: u32 = 0x180; const TARGETS: u32 = 0x190;
const BOUNDS: u32 = 0x230; const DEPTH_ORDER: u32 = 0x258; const RATE: u32 = 0x3f0; const SAMPLES: u32 = 0x470; pub const BARRIER: u32 = 0x490;
/// Not known before (a new table's address) or not defined by the title (a target after an empty one).
const ANY: u64 = u64::MAX - 1;
/// One list call: method, number, value, the memory it points to.
#[derive(Clone, Debug, PartialEq)]
pub struct Call { pub method: u32, pub at: u32, pub value: u64, pub data: Vec<u64> }
fn call(method: u32, at: u32, value: u64) -> Call { Call { method, at, value, data: vec![] } }
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
unsafe fn words(at: usize, n: usize) -> Vec<u64> { unsafe { (0..n).map(|i| get(at + 8 * i)).collect() } }

#[derive(Default)]
pub struct Plan {
    before: Vec<Call>, after: Vec<Call>, targets: Option<Call>, pub touches: Vec<Step>, settled: Vec<(usize, u64)>,
    /// Context fields that remember what was set: offset, value, bytes.
    fields: Vec<(usize, u64, usize)>, pipeline: bool, object: usize, pub mark_used: bool, states: bool, arguments: Option<u64>,
}
/// Moves a target to its state: a request where the recording knows the part, else a first-use note and the state stored directly.
pub unsafe fn touch(p: &mut Plan, c: usize, view: usize, state: u16) { unsafe {
    let b = BASE.load(Relaxed);
    let res: usize = get(view + 8);
    if res == 0 || get::<u16>(res + 0x12).wrapping_sub(1) >= get::<u16>(b + 0xa943ab8) { return; }
    p.mark_used = true;
    if get::<u8>(c + 0x1220c) != 1 { return; }
    let range: [u16; 3] = get(view + 0x18);
    let record: usize = get(get::<usize>(b + 0xa943ac0) + 8 * usize::from(get::<u16>(res + 0x12)) - 8);
    let parts = usize::from(get::<u16>(record + 0x80));
    let stamp: u32 = get(c + 0x12194);
    let first = record + 0x84 + 8 * get::<u32>(c + 0x12190) as usize * parts;
    let word = u64::from(0x10000000 | u32::from(state)) | u64::from(stamp) << 32;
    let asked = state | 0x100;
    let known = |n: usize| get::<u32>(first + 8 * n + 4) == stamp;
    const ALL: [u16; 3] = [0xffff; 3];
    if parts == 1 { if known(0) { p.touches.push((1, res, ALL, asked)); } else { p.touches.push((0, res, ALL, asked)); p.settled.push((first, word)); } return; }
    let whole = if range[2] > 0xefff { explicit(res) } else { range };
    let row = usize::from(whole[2] >> 12);
    let (l0, m0) = (usize::from(whole[0] >> 5), usize::from(whole[0] & 0xf));
    let each: Vec<(usize, usize, usize)> = (l0..l0 + usize::from(whole[1] >> 5)).flat_map(|l| (m0..m0 + usize::from(whole[1] & 0xf)).map(move |m| (l, m, l * row + m))).collect();
    if each.is_empty() { return; }
    let new = each.iter().filter(|e| !known(e.2)).count();
    if new == 0 { p.touches.push((1, res, range, asked)); return; }
    if new == each.len() { p.touches.push((0, res, range, asked)); p.settled.extend(each.iter().map(|e| (first + 8 * e.2, word))); return; }
    let at = |e: &(usize, usize, usize)| (e.0 as u16) << 5 | e.1 as u16;
    for e in &each { if !known(e.2) { p.touches.push((0, res, [at(e) | whole[0] & 0x10, whole[1] & 0x10 | 0x21, whole[2]], asked)); p.settled.push((first + 8 * e.2, word)); } }
    for e in &each { p.touches.push((1, res, [at(e), 0x21, whole[2] & 0xf000], asked)); }
} }
/// State of a depth target from the view's read-only planes (0x20 depth, 0x40 stencil) and the context's "read only" byte.
fn depth_state(flags: u8, read_only: bool) -> u16 { match (flags & 0x20 != 0, flags & 0x40 != 0, read_only) {
    (_, true, true) => 0x13, (_, false, true) => 0x14, (true, true, false) => 0x10, (true, false, false) => 0x11, (false, true, false) => 0x12, (false, false, false) => 0xf,
} }
/// The arguments: tables, root buffers, constants.
unsafe fn arguments(c: usize, dirty: u64) -> Vec<Call> { unsafe {
    let mut s = vec![];
    let p: usize = get(c + 0x12328);
    for bank in 0..4 {
        let at: u8 = get(p + 0x50 + bank);
        if at == 0xff { continue; }
        let (made, prepared) = (get::<u64>(c + 0x32180 + 8 * bank), get::<u64>(c + 0x32160 + 8 * bank));
        if dirty >> bank & 0x1011 != 0 || made == 0 {
            if prepared != 0 { s.push(call(TABLE, at.into(), prepared)); }
            else if get::<u16>(get::<usize>(p + 0x30 + 8 * bank) + 8) != 0 { s.push(call(TABLE, at.into(), ANY)); }
        } else if dirty >> 16 & 1 != 0 { s.push(call(TABLE, at.into(), made)); }
    }
    for (bit, method, first, from) in [(36, READ, 0x58, 0xda40), (37, WRITE, 0x5a, 0xda80)] {
        if dirty >> bit & 1 != 0 { for i in 0..u32::from(get::<u8>(p + first + 1)) { s.push(call(method, u32::from(get::<u8>(p + first)) + i, get(c + from + 8 * i as usize))); } }
    }
    let count: u8 = get(p + 0x57);
    if dirty >> 38 & 1 != 0 && count != 0 { s.push(Call { method: CONSTANTS, at: get::<u8>(p + 0x56).into(), value: count.into(), data: (0..usize::from(count)).map(|i| get::<u32>(c + 0x47a48 + 4 * i).into()).collect() }); }
    s
} }
unsafe fn plan(c: usize, mut dirty: u64) -> Plan { unsafe {
    let b = BASE.load(Relaxed);
    let mut p = Plan::default();
    let program: usize = get(c + 0x12328);
    let topology: u8 = get(c + 0x1237d);
    if topology != get(c + 0x123fd) { p.before.push(call(TOPOLOGY, if matches!(topology, 6 | 0x13) { 4 } else { topology.into() }, 0)); p.fields.push((0x123fd, topology.into(), 1)); }
    let rate: u32 = get(c + 0x12380);
    if (rate ^ get::<u32>(c + 0x12400)) & 0xffffff != 0 { p.before.push(Call { method: RATE, at: rate & 0xff, value: 0, data: vec![u64::from(rate >> 8 & 0xff) | u64::from(rate >> 16 & 0xff) << 32] }); p.fields.push((0x12400, rate.into(), 4)); }
    let ready: usize = get(c + 0x12330);
    let mut root = 0;
    if ready != 0 { if ready != get::<usize>(c + 0x123b0) {
        while std::ptr::read_volatile((c + 0x126e2) as *const u8) == 1 && std::ptr::read_volatile((ready + 0x1d) as *const i8) >= 0 { std::hint::spin_loop(); }
        (p.object, root) = (ready, get(program + 0x80));
    } } else if dirty & 0x80fd0000 != 0 {
        let mut key = [0u64; 4];
        let k = key.as_mut_ptr() as usize;
        put(k, program); put(k + 8, get::<u64>(c + 0x12320)); put(k + 0x10, get::<u16>(c + 0x12378)); put(k + 0x12, get::<u16>(c + 0x1236e)); put(k + 0x14, get::<u8>(c + 0x1236c)); put(k + 0x15, get::<u8>(c + 0x1237a) & 0x7f);
        put(k + 0x16, match topology { 1 => 1u8, 2 | 3 => 2, 0x11 => 0x11, t if t < 0x20 => 4, _ => 0x20 });
        put(k + 0x17, get::<u64>(c + 0x12410)); put(k + 0x1f, get::<u8>(c + 0x12418));
        let find: extern "system" fn(usize, u8) -> usize = std::mem::transmute(b + 0xb5a5d0);
        p.object = find(k, get(c + 0x126e2));
        root = get(get::<usize>(p.object + 8) + 0x80);
    }
    if p.object != 0 {
        let pipeline: u64 = get(p.object + 0x38);
        p.fields.extend([(0x123b0, p.object as u64, 8), (0x32148, pipeline, 8)]);
        p.pipeline = true;
        if pipeline != 0 { p.before.push(call(PIPELINE, 0, pipeline)); }
        p.before.push(call(ROOT, 0, root));
        dirty |= 0x70_0001_0000;
        if get::<u64>(c + 0x12360) != u64::MAX { dirty |= 0x200000; p.fields.push((0x123e0, u64::MAX, 8)); }
        let shader: usize = get(program + 0x10);
        let order = if shader == 0 { 0 } else { get::<u8>(shader + 0x55) >> 6 & 1 };
        if order != get(c + 0x47a88) { p.before.push(call(DEPTH_ORDER, order.into(), 0)); p.fields.push((0x47a88, order.into(), 1)); }
    }
    let size = |buffer: usize| get::<u32>(buffer + 8).wrapping_mul(u32::from(get::<u16>(buffer + 0xc) & 0xfff));
    if dirty >> 24 & 1 != 0 {
        let buffer: usize = get(c + 0x12638);
        let data = if buffer == 0 { vec![] } else { vec![get(buffer + 0x38), u64::from(size(buffer)) | if get::<u16>(buffer + 0xc) & 0xfff == 4 { 0x2a } else { 0x39 } << 32] };
        p.before.push(Call { method: INDEX, at: 0, value: 0, data });
    }
    if dirty >> 29 & 1 != 0 {
        let mut data = vec![];
        for i in 0..get::<u32>(c + 0x12530) as usize {
            let buffer: usize = get(c + 0x12420 + 8 * i);
            if buffer == 0 { continue; }
            let v: u64 = get(c + 0x12538 + 8 * i);
            data.extend([get::<u64>(buffer + 0x38).wrapping_add(v >> 32), u64::from(size(buffer).wrapping_sub((v >> 32) as u32)) | v << 32]);
        }
        if !data.is_empty() { p.before.push(Call { method: VERTEX, at: 0, value: data.len() as u64 / 2, data }); }
    }
    if dirty >> 25 & 1 != 0 { let v: u32 = get(c + 0x12368); p.before.push(call(STENCIL, v, 0)); p.fields.push((0x123e8, v.into(), 4)); }
    if dirty >> 21 & 1 != 0 {
        let (v, last): (u64, u64) = (get(c + 0x12360), p.fields.iter().find(|f| f.0 == 0x123e0).map_or_else(|| get(c + 0x123e0), |f| f.1));
        if v != last { p.before.push(call(SAMPLES, 0, v)); p.fields.push((0x123e0, v, 8)); }
    }
    let keep = |p: &mut Plan, from: usize, to: usize, n: usize| for i in 0..n { p.fields.push((to + 8 * i, get(c + from + 8 * i), 8)); };
    if dirty >> 26 & 1 != 0 { p.before.push(Call { method: BLEND, at: 0, value: 0, data: words(c + 0x12310, 2) }); keep(&mut p, 0x12310, 0x12390, 2); }
    if dirty & 0x500000 != 0 {
        p.states = true;
        let n: u32 = get(c + 0x1268c);
        let mut data = vec![ANY; n as usize + 1];
        for i in 0..n as usize { let view: usize = get(c + 0x12640 + 8 * i); if view == 0 { break; } data[i + 1] = get(view + 0x20); touch(&mut p, c, view, 0xe); }
        let depth: usize = get(c + 0x12680);
        data[0] = 0;
        if depth != 0 { touch(&mut p, c, depth, depth_state(get(depth + 0x12), get::<u8>(c + 0x12688) & 1 != 0)); data[0] = get(depth + 0x20); }
        if dirty >> 22 & 1 != 0 { p.targets = Some(Call { method: TARGETS, at: n, value: u64::from(depth != 0), data }); }
        p.fields.push((0x123ee, get::<u16>(c + 0x1236e).into(), 2));
    }
    if dirty & 0x40500000 != 0 {
        let state: usize = get(b + 0x75a58d0 + 8 * usize::from(get::<u16>(c + 0x1236e)));
        let v: u64 = if get::<u32>(state + 0x44) != 0 { get(c + 0x12370) } else { get(b + 0x6159bc0) };
        let float = |v: u64| [f32::from_bits(v as u32), f32::from_bits((v >> 32) as u32)];
        if dirty >> 22 & 1 != 0 || float(v) != float(get(c + 0x123f0)) { p.after.push(call(BOUNDS, 0, v)); p.fields.push((0x123f0, v, 8)); }
    }
    if dirty & 0x18000000 != 0 {
        let view: [f32; 4] = get(c + 0x12338);
        let cut: [i32; 4] = get(c + 0x12350);
        let (low, high) = ([view[0] as i32, view[1] as i32], [(view[2] + view[0]) as i32, (view[3] + view[1]) as i32]);
        let s = [cut[0], cut[1], cut[2].wrapping_add(cut[0]), cut[3].wrapping_add(cut[1])];
        let r: [u64; 4] = std::array::from_fn(|i| u64::from((if low[i & 1] > s[i] { low[i & 1] } else { s[i].min(high[i & 1]) }) as u32));
        p.after.push(Call { method: SCISSOR, at: 1, value: 0, data: vec![r[0] | r[1] << 32, r[2] | r[3] << 32] });
        keep(&mut p, 0x12350, 0x123d0, 2);
    }
    if dirty >> 27 & 1 != 0 { p.after.push(Call { method: VIEWPORT, at: 1, value: 0, data: words(c + 0x12338, 3) }); keep(&mut p, 0x12338, 0x123b8, 3); }
    if dirty & 0x70_0000_f0ff != 0 { p.arguments = Some(dirty); }
    p
} }
fn count(calls: &[Call]) { for s in calls {
    let one = |i: usize| { ASKED[i].fetch_add(1, Relaxed); };
    match s.method {
        TARGETS => one(0), RATE => { one(1); if s.at != 0 || s.data[0] != 0 { one(2); } } BOUNDS => { one(3); if s.value != 0x3f800000_00000000 { one(4); } } SAMPLES => one(5), PIPELINE => one(6), INDEX => one(7), VERTEX => one(8), VIEWPORT => one(9),
        TABLE if s.value == ANY => one(10), READ | WRITE => one(11), _ => {}
    }
} }
unsafe fn send(list: usize, s: &Call) { unsafe {
    let f: usize = get(get::<usize>(list) + s.method as usize);
    let data = if s.data.is_empty() { 0 } else { s.data.as_ptr() as usize };
    match s.method {
        TOPOLOGY | STENCIL | DEPTH_ORDER => { let f: extern "system" fn(usize, u32) = std::mem::transmute(f); f(list, s.at) }
        PIPELINE | ROOT | SAMPLES => { let f: extern "system" fn(usize, u64) = std::mem::transmute(f); f(list, s.value) }
        INDEX | BLEND => { let f: extern "system" fn(usize, usize) = std::mem::transmute(f); f(list, data) }
        RATE | SCISSOR | VIEWPORT => { let f: extern "system" fn(usize, u32, usize) = std::mem::transmute(f); f(list, s.at, data) }
        VERTEX => { let f: extern "system" fn(usize, u32, u32, usize) = std::mem::transmute(f); f(list, 0, s.value as u32, data) }
        TARGETS => { let handles: Vec<u64> = s.data[1..].iter().map(|h| if *h == ANY { 0 } else { *h }).collect(); let f: extern "system" fn(usize, u32, usize, u32, usize) = std::mem::transmute(f); f(list, s.at, handles.as_ptr() as usize, 0, if s.value != 0 { data } else { 0 }) }
        BOUNDS => { let f: extern "system" fn(usize, f32, f32) = std::mem::transmute(f); f(list, f32::from_bits(s.value as u32), f32::from_bits((s.value >> 32) as u32)) }
        TABLE | READ | WRITE => { let f: extern "system" fn(usize, u32, u64) = std::mem::transmute(f); f(list, s.at, s.value) }
        _ => {}
    }
} }
unsafe fn act_arguments(c: usize, list: usize, calls: &mut [Call]) { unsafe {
    let b = BASE.load(Relaxed);
    let p: usize = get(c + 0x12328);
    count(calls);
    for s in calls {
        if s.method == CONSTANTS { let f: extern "system" fn(usize, u32, u32, usize, u32) = std::mem::transmute(get::<usize>(get::<usize>(list) + CONSTANTS as usize)); f(list, s.at, s.value as u32, c + 0x47a48, 0); continue; }
        if s.method == TABLE {
            let bank = (0..4).find(|k| u32::from(get::<u8>(p + 0x50 + k)) == s.at).unwrap_or(0);
            if s.value == ANY {
                let layout: usize = get(p + 0x30 + 8 * bank);
                let mut place = 0usize;
                let allocate: extern "system" fn(usize, *mut usize, u32) = std::mem::transmute(b + 0x2484aa0);
                allocate(c + BLOCK, &raw mut place, get::<u16>(layout + 8).into());
                table_filler::graphics(c, layout, place);
                s.value = place as u64 + get::<u64>(b + 0x75e73b0);
            }
            put(c + 0x32180 + 8 * bank, s.value);
        }
        send(list, s);
    }
} }
/// Does what `touch` planned.
pub unsafe fn settle(c: usize, p: &Plan) { unsafe {
    if p.mark_used { put(c + 0x121a4, 1u8); }
    // A first-use note stores no state itself: its parts are settled right after it.
    let mut settled = p.settled.iter().peekable();
    for t in &p.touches {
        let range = (&raw const t.2) as usize;
        if t.0 == 0 {
            barrier_builder::note(c, 0, t.1, range, t.3.into());
            ASKED[12].fetch_add(1, Relaxed);
        } else {
            for s in settled.by_ref() { put(s.0, s.1); }
            barrier_builder::request(c, 0, t.1, range, t.3.into(), 0);
        }
    }
    for s in settled { put(s.0, s.1); }
} }
unsafe fn act(c: usize, list: usize, p: &Plan) { unsafe {
    if p.pipeline { let v = p.before.iter().find(|s| s.method == PIPELINE).map_or(0, |s| s.value as usize); if v != 0 { put(list + 0x544, get::<[u64; 4]>(v + 0x10)); } }
    for s in &p.before { send(list, s); }
    settle(c, p);
    if p.states { barrier_send::waiting(c + BLOCK); }
    if let Some(t) = &p.targets { send(barrier_send::list(c + BLOCK), t); }
    for s in &p.after { send(list, s); }
    for f in &p.fields { match f.2 { 1 => put(c + f.0, f.1 as u8), 2 => put(c + f.0, f.1 as u16), 4 => put(c + f.0, f.1 as u32), _ => put(c + f.0, f.1) } }
    if let Some(s) = p.before.iter().find(|s| s.method == SAMPLES) && let Ok(mut m) = MASKS.try_lock() {
        let key = [s.value, get(c + 0x12410), get::<u16>(c + 0x1236e).into()];
        if let Some(e) = m.iter_mut().find(|e| e.0 == key) { e.1 += 1; } else if m.len() < 400 { m.push((key, 1)); }
    }
    barrier_send::waiting(c + BLOCK);
    count(&p.before); count(&p.after); if p.targets.is_some() { ASKED[0].fetch_add(1, Relaxed); }
    if let Some(dirty) = p.arguments { act_arguments(c, barrier_send::list(c + BLOCK), &mut arguments(c, dirty)); }
} }
/// The stand-in list, as in compute_flush.rs.
const REAL: usize = 0xf00;
#[repr(C)]
struct Fake { words: [usize; REAL / 8], real: usize, calls: Vec<Call> }
#[link(name = "kernel32")]
unsafe extern "system" { fn VirtualAlloc(at: usize, n: usize, kind: u32, protect: u32) -> usize; }
unsafe fn noted(this: usize, s: Call) -> (usize, usize) { unsafe { let f = &mut *(this as *mut Fake); let m = s.method as usize; f.calls.push(s); (f.real, get(get::<usize>(f.real) + m)) } }
extern "system" fn number<const M: u32>(this: usize, at: u32) { unsafe { let (l, f) = noted(this, call(M, at, 0)); let f: extern "system" fn(usize, u32) = std::mem::transmute(f); f(l, at) } }
extern "system" fn value<const M: u32>(this: usize, v: u64) { unsafe { let (l, f) = noted(this, call(M, 0, v)); let f: extern "system" fn(usize, u64) = std::mem::transmute(f); f(l, v) } }
extern "system" fn memory<const M: u32, const N: usize>(this: usize, at: usize) { unsafe { let (l, f) = noted(this, Call { method: M, at: 0, value: 0, data: if at == 0 { vec![] } else { words(at, N) } }); let f: extern "system" fn(usize, usize) = std::mem::transmute(f); f(l, at) } }
extern "system" fn sized<const M: u32, const N: usize>(this: usize, n: u32, at: usize) { unsafe { let (l, f) = noted(this, Call { method: M, at: n, value: 0, data: words(at, N) }); let f: extern "system" fn(usize, u32, usize) = std::mem::transmute(f); f(l, n, at) } }
extern "system" fn vertices(this: usize, first: u32, n: u32, at: usize) { unsafe { let (l, f) = noted(this, Call { method: VERTEX, at: first, value: n.into(), data: words(at, 2 * n as usize) }); let f: extern "system" fn(usize, u32, u32, usize) = std::mem::transmute(f); f(l, first, n, at) } }
extern "system" fn targets(this: usize, n: u32, handles: usize, one: u32, depth: usize) { unsafe {
    let mut data = vec![if depth == 0 { 0 } else { get(depth) }]; data.extend(words(handles, n as usize));
    let (l, f) = noted(this, Call { method: TARGETS, at: n | one << 16, value: u64::from(depth != 0), data }); let f: extern "system" fn(usize, u32, usize, u32, usize) = std::mem::transmute(f); f(l, n, handles, one, depth)
} }
extern "system" fn bounds(this: usize, low: f32, high: f32) { unsafe { let (l, f) = noted(this, call(BOUNDS, 0, u64::from(low.to_bits()) | u64::from(high.to_bits()) << 32)); let f: extern "system" fn(usize, f32, f32) = std::mem::transmute(f); f(l, low, high) } }
extern "system" fn argument<const M: u32>(this: usize, at: u32, v: u64) { unsafe { let (l, f) = noted(this, call(M, at, v)); let f: extern "system" fn(usize, u32, u64) = std::mem::transmute(f); f(l, at, v) } }
extern "system" fn constants(this: usize, at: u32, n: u32, from: usize, offset: u32) { unsafe { let (l, f) = noted(this, Call { method: CONSTANTS, at, value: u64::from(n) | u64::from(offset) << 32, data: (0..n as usize).map(|i| get::<u32>(from + 4 * i).into()).collect() }); let f: extern "system" fn(usize, u32, u32, usize, u32) = std::mem::transmute(f); f(l, at, n, from, offset) } }
extern "system" fn barriers(this: usize, n: u32, groups: usize) { unsafe { let (l, f) = noted(this, call(BARRIER, n, 0)); let f: extern "system" fn(usize, u32, usize) = std::mem::transmute(f); f(l, n, groups) } }
extern "system" fn clear_colour(this: usize, view: u64, colour: usize, n: u32, rects: usize) { unsafe { let (l, f) = noted(this, Call { method: clear_targets::COLOUR, at: n, value: view, data: words(colour, 2) }); let f: extern "system" fn(usize, u64, usize, u32, usize) = std::mem::transmute(f); f(l, view, colour, n, rects) } }
extern "system" fn clear_depth(this: usize, view: u64, flags: u32, depth: f32, stencil: u8, n: u32, rects: usize) { unsafe { let (l, f) = noted(this, Call { method: clear_targets::DEPTH, at: flags | n << 8, value: view, data: vec![depth.to_bits().into(), stencil.into()] }); let f: extern "system" fn(usize, u64, u32, f32, u8, u32, usize) = std::mem::transmute(f); f(l, view, flags, depth, stencil, n, rects) } }
extern "system" fn hint(this: usize, what: u32, on: u32) { unsafe { let (l, f) = noted(this, call(clear_targets::HINT, what, on.into())); let f: extern "system" fn(usize, u32, u32) = std::mem::transmute(f); f(l, what, on) } }
pub fn methods() -> usize { static M: OnceLock<usize> = OnceLock::new(); *M.get_or_init(|| unsafe {
    let page = VirtualAlloc(0, 0x2000, 0x3000, 0x40);
    if page == 0 { return 0; }
    for i in 0..160usize {
        let mut c = vec![0x48, 0x8b, 0x89]; c.extend((REAL as u32).to_le_bytes()); c.extend([0x48, 0x8b, 0x01, 0xff, 0xa0]); c.extend((8 * i as u32).to_le_bytes());
        std::ptr::copy_nonoverlapping(c.as_ptr(), (page + 16 * i) as *mut u8, 16);
        put(page + 0x1000 + 8 * i, page + 16 * i);
    }
    let own: [(u32, *const ()); 22] = [
        (clear_targets::COLOUR, clear_colour as _), (clear_targets::DEPTH, clear_depth as _), (clear_targets::HINT, hint as _),
        (TOPOLOGY, number::<TOPOLOGY> as _), (STENCIL, number::<STENCIL> as _), (DEPTH_ORDER, number::<DEPTH_ORDER> as _), (PIPELINE, value::<PIPELINE> as _), (ROOT, value::<ROOT> as _), (SAMPLES, value::<SAMPLES> as _),
        (INDEX, memory::<INDEX, 2> as _), (BLEND, memory::<BLEND, 2> as _), (RATE, sized::<RATE, 1> as _), (SCISSOR, sized::<SCISSOR, 2> as _), (VIEWPORT, sized::<VIEWPORT, 3> as _), (VERTEX, vertices as _), (TARGETS, targets as _), (BOUNDS, bounds as _),
        (TABLE, argument::<TABLE> as _), (READ, argument::<READ> as _), (WRITE, argument::<WRITE> as _), (CONSTANTS, constants as _), (BARRIER, barriers as _),
    ];
    for (m, f) in own { put(page + 0x1000 + m as usize, f as usize); }
    page + 0x1000
}) }
thread_local! { static FAKE: Cell<usize> = const { Cell::new(0) }; }
/// Runs the original with the stand-in list in place. Returns its calls and the stand-in, or nothing if the list was replaced meanwhile.
pub unsafe fn listen(c: usize, list: usize, table: usize, original: impl FnOnce()) -> Option<(Vec<Call>, usize)> { unsafe {
    let mut fake = FAKE.get();
    if fake == 0 { fake = Box::into_raw(Box::new(Fake { words: [0; REAL / 8], real: 0, calls: vec![] })) as usize; put(fake, table); FAKE.set(fake); }
    let f = &mut *(fake as *mut Fake);
    f.real = list;
    f.calls.clear();
    let hold = &*(get::<usize>(c + 0x12198) as *const AtomicU32);
    hold.fetch_add(0x4000000, AcqRel);
    put(c + BLOCK + 0x48, fake);
    original();
    let kept = get::<usize>(c + BLOCK + 0x48) == fake;
    if kept { put(c + BLOCK + 0x48, list); }
    hold.fetch_sub(0x4000000, AcqRel);
    let calls = std::mem::take(&mut (*(fake as *mut Fake)).calls);
    kept.then_some((calls, fake))
} }
unsafe fn same(c: usize, done: &Call, want: &Call) -> bool { unsafe {
    if want.method == TABLE && want.value == ANY {
        let p: usize = get(c + 0x12328);
        return done.method == TABLE && done.at == want.at && (0..4).any(|k| u32::from(get::<u8>(p + 0x50 + k)) == want.at && get::<u64>(c + 0x32180 + 8 * k) == done.value);
    }
    if want.method == TARGETS { return done.method == TARGETS && done.at == want.at && done.value == want.value && done.data.len() == want.data.len() && done.data.iter().zip(&want.data).all(|(a, b)| a == b || *b == ANY); }
    done == want
} }
fn differs(text: String) { if let Ok(mut n) = NOTES.lock() { if n.len() < 5000 { let _ = writeln!(n, "draw difference: {}", &text[..text.len().min(1500)]); } } }
pub extern "system" fn full(c: usize, dirty: u64) { unsafe {
    let add = |i: usize| { SEEN[i].fetch_add(1, Relaxed); };
    let original = || { let f: extern "system" fn(usize, u64) = std::mem::transmute(ORIGINAL[0].load(Relaxed)); f(c, dirty) };
    let list: usize = get(c + BLOCK + 0x48);
    let table = methods();
    if SEEN[1].load(Relaxed) + SEEN[5].load(Relaxed) != 0 || CHANGING.load(Relaxed) || table == 0 || list == 0 || get::<usize>(list) == table || get::<usize>(list + 0x18) < get::<usize>(list + 0x30) || get::<u32>(c + 0x1268c) > 8 { add(3); return original(); }
    let mut p = plan(c, dirty);
    if SEEN[0].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 { act(c, list, &p); return add(2); }
    // The remembered settings: everything between the first and the last of them must be as before but for our fields.
    const AREA: (usize, usize) = (0x12390, 0x12404);
    let mut area: Vec<u8> = std::slice::from_raw_parts((c + AREA.0) as *const u8, AREA.1 - AREA.0).to_vec();
    let last = p.arguments.map_or_else(Vec::new, |d| arguments(c, d));
    let outer = STEPS.replace(Some(vec![]));
    let heard = listen(c, list, table, original);
    let steps = STEPS.replace(outer).unwrap_or_default();
    let Some((calls, fake)) = heard else { return add(3) };
    if p.pipeline {
        // Another thread may have finished the pipeline between our look and the title's.
        let now: u64 = get(c + 0x32148);
        for f in &mut p.fields { if f.0 == 0x32148 { f.1 = now; } }
        p.before.retain(|s| s.method != PIPELINE);
        if now != 0 { let at = p.before.iter().position(|s| s.method == ROOT).unwrap_or(0); p.before.insert(at, call(PIPELINE, 0, now)); put(list + 0x544, get::<[u64; 4]>(fake + 0x544)); }
    }
    let settings = p.before.len();
    let mut want = p.before.clone();
    want.extend(p.targets.clone()); want.extend(p.after.clone());
    let end = want.len();
    want.extend(last);
    let mut bad = String::new();
    let mut k = 0;
    for d in &calls {
        // Barriers are sent just before the targets and just before the arguments, nowhere else.
        if d.method == BARRIER { if d.at == 0 { bad.push_str("an empty barrier; "); } if k != settings && k != end { let _ = write!(bad, "barrier at {k}, not {settings} or {end}; "); } continue; }
        match want.get(k) { Some(w) if same(c, d, w) => {} w => { let _ = write!(bad, "call {k}: {d:x?} / {w:x?}; "); break; } }
        k += 1;
    }
    if bad.is_empty() && k != want.len() { let _ = write!(bad, "{k} calls of {}: missing {:x?}; ", want.len(), want[k]); }
    if steps != p.touches { let _ = write!(bad, "states {steps:x?} / {:x?}; ", p.touches); }
    for s in &p.settled { if get::<u64>(s.0) != s.1 { let _ = write!(bad, "part {:x} / {:x}; ", get::<u64>(s.0), s.1); } }
    for f in &p.fields {
        if f.0 >= AREA.0 && f.0 + f.2 <= AREA.1 { area[f.0 - AREA.0..][..f.2].copy_from_slice(&f.1.to_le_bytes()[..f.2]); }
        else { let has: u64 = if f.2 == 1 { get::<u8>(c + f.0).into() } else { get(c + f.0) }; if has != f.1 { let _ = write!(bad, "field {:x}: {has:x} / {:x}; ", f.0, f.1); } }
    }
    let now = std::slice::from_raw_parts((c + AREA.0) as *const u8, area.len());
    if let Some(i) = now.iter().zip(&area).position(|(a, b)| a != b) { let _ = write!(bad, "settings at {:x}: {:x} / {:x}; ", AREA.0 + i, now[i], area[i]); }
    if bad.is_empty() { add(0); count(&want); } else { add(1); differs(format!("full, dirty {dirty:x}: {bad}")); }
} }
pub extern "system" fn light(c: usize, dirty: u64) { unsafe {
    let add = |i: usize| { SEEN[4 + i].fetch_add(1, Relaxed); };
    let original = || { let f: extern "system" fn(usize, u64) = std::mem::transmute(ORIGINAL[1].load(Relaxed)); f(c, dirty) };
    let list: usize = get(c + BLOCK + 0x48);
    let table = methods();
    // Inside a compared full flush: its calls are noted there.
    if table != 0 && list != 0 && get::<usize>(list) == table { return original(); }
    if SEEN[1].load(Relaxed) + SEEN[5].load(Relaxed) != 0 || CHANGING.load(Relaxed) || table == 0 || list == 0 || get::<usize>(list + 0x18) < get::<usize>(list + 0x30) { add(3); return original(); }
    let mut want = arguments(c, dirty);
    if SEEN[4].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 { act_arguments(c, list, &mut want); return add(2); }
    let Some((calls, _)) = listen(c, list, table, original) else { return add(3) };
    if calls.len() == want.len() && calls.iter().zip(&want).all(|(d, w)| same(c, d, w)) { add(0); count(&want); } else { add(1); differs(format!("arguments, dirty {dirty:x}: {calls:x?} / {want:x?}")); }
} }
