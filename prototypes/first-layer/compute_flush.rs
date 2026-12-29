//! The compute flush (SGA-LAYER-SPEC.md section 38): graphics queue 0x14248C2A0, async 0x14248C6B0. Turns what the engine bound into list calls just before a dispatch.
//! Compared first: the original gets a stand-in list that notes each call and passes it on to the real one; the calls, their order and the context afterwards must be what our rules say.
use super::{barrier_builder::CHANGING, table_filler};
use std::{cell::Cell, fmt::Write as _, sync::{Mutex, OnceLock, atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::{AcqRel, Relaxed}}}};
const PROOF: u64 = 5000;
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
pub static ORIGINAL: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Per queue: equal, different, answered alone, left; then calls made: pipeline, root signature, new table, table again, root buffer, constants.
pub static SEEN: [AtomicU64; 14] = [const { AtomicU64::new(0) }; 14];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
struct Queue { block: usize, dirty: usize, pipeline: usize, root: usize, prepared: usize, tables: usize, constants: usize, allocate: usize, fill: extern "system" fn(usize, usize, usize) }
static QUEUES: [Queue; 2] = [
    Queue { block: 0x12780, dirty: 0x12528, pipeline: 0x32148, root: 0x32150, prepared: 0x32160, tables: 0x479e0, constants: 0x475a0, allocate: 0x2484aa0, fill: table_filler::graphics },
    Queue { block: 0x12300, dirty: 0x20, pipeline: 0x31cc8, root: 0x31cd0, prepared: 0x31ce0, tables: 0x31d00, constants: 0x47120, allocate: 0x248ca60, fill: table_filler::asynchronous },
];
const HEAP_BASE: usize = 0x75e73b0;
/// List methods used: pipeline, root signature, table, constants, root buffer to read, root buffer to write, barrier groups.
const PIPELINE: u32 = 0xc8; const ROOT: u32 = 0x108; const TABLE: u32 = 0x118; const CONSTANTS: u32 = 0x138; const READ: u32 = 0x158; const WRITE: u32 = 0x168; const BARRIER: u32 = 0x490;
const NEW: u64 = u64::MAX;
type Step = (u32, u32, u64);
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
/// What the flush will do, from the state before it. A new table's address is not known yet (`NEW`).
unsafe fn plan(q: &Queue, graphics: bool, c: usize) -> Vec<Step> { unsafe {
    let mut s = vec![];
    let p: usize = get(c + 0x10);
    let mut dirty: u64 = get(c + q.dirty);
    let pipeline: usize = get(p + 0x120);
    if pipeline != get::<usize>(c + q.pipeline) && !(graphics && get::<u64>(p + 0x50) >> 56 & 3 == 2) { s.push((PIPELINE, 0, pipeline as u64)); }
    let root: usize = get(p + 0x118);
    if root != get::<usize>(c + q.root) { s.push((ROOT, 0, root as u64)); dirty |= 0x70 << 32; }
    let groups: u32 = get(c + q.block + 0x1b1a0);
    if groups != 0 { s.push((BARRIER, groups, 0)); }
    for bank in 0..4 {
        let at: u8 = get(p + 0x108 + bank);
        if at == 0xff { continue; }
        let (made, prepared) = (get::<u64>(c + q.tables + 8 * bank), get::<u64>(c + q.prepared + 8 * bank));
        if dirty >> bank & 0x1011 != 0 || made == 0 { s.push((TABLE, at.into(), if prepared != 0 { prepared } else { NEW })); }
        else if dirty >> 17 & 1 != 0 { s.push((TABLE, at.into(), made)); }
    }
    for (bit, method, first, from) in [(36, READ, 0x110, 0xdac0), (37, WRITE, 0x112, 0xdb00)] {
        if dirty >> bit & 1 != 0 { for i in 0..u32::from(get::<u8>(p + first + 1)) { s.push((method, u32::from(get::<u8>(p + first)) + i, get(c + from + 8 * i as usize))); } }
    }
    let count: u8 = get(p + 0x10f);
    if dirty >> 38 & 1 != 0 && count != 0 {
        s.push((CONSTANTS, get::<u8>(p + 0x10e).into(), count.into()));
        for i in 0..u32::from(count) { s.push((0, i, get::<u32>(c + q.constants + 4 * i as usize).into())); }
    }
    s
} }
fn count(steps: &[Step]) { for s in steps { let i = match s.0 { PIPELINE => 8, ROOT => 9, TABLE => if s.2 == NEW { 10 } else { 11 }, READ | WRITE => 12, CONSTANTS => 13, _ => continue }; SEEN[i].fetch_add(1, Relaxed); } }
unsafe fn act(q: &Queue, graphics: bool, c: usize, list: usize, steps: &[Step]) { unsafe {
    let b = BASE.load(Relaxed);
    let p: usize = get(c + 0x10);
    let method = |m: u32| get::<usize>(get::<usize>(list) + m as usize);
    let mut bank_of = (0..4).filter(|k| get::<u8>(p + 0x108 + k) != 0xff);
    for &(m, at, v) in steps { match m {
        PIPELINE => {
            put(c + q.pipeline, v);
            put(list + 0x544, get::<[u64; 4]>(v as usize + 0x10));
            let f: extern "system" fn(usize, u64) = std::mem::transmute(method(m)); f(list, v);
            if graphics { put(c + 0x123b0, 0u64); put(c + 0x12520, 0x3fffffdffffu64); }
        }
        ROOT => { let f: extern "system" fn(usize, u64) = std::mem::transmute(method(m)); f(list, v); put(c + q.root, v); }
        BARRIER => { if graphics { super::barrier_send::graphics(c + q.block); } else { super::barrier_send::asynchronous(c + q.block); } }
        TABLE => {
            // The bank this parameter belongs to: steps come in bank order, unchanged banks have none.
            let bank = bank_of.by_ref().find(|k| u32::from(get::<u8>(p + 0x108 + k)) == at).unwrap_or(0);
            let mut handle = v;
            if v == NEW {
                let layout: usize = get(p + 0xe8 + 8 * bank);
                let mut place = 0usize;
                let allocate: extern "system" fn(usize, *mut usize, u32) = std::mem::transmute(b + q.allocate);
                allocate(c + q.block, &raw mut place, get::<u16>(layout + 8).into());
                (q.fill)(c, layout, place);
                handle = place as u64 + get::<u64>(b + HEAP_BASE);
            }
            put(c + q.tables + 8 * bank, handle);
            let f: extern "system" fn(usize, u32, u64) = std::mem::transmute(method(m)); f(list, at, handle);
        }
        READ | WRITE => { let f: extern "system" fn(usize, u32, u64) = std::mem::transmute(method(m)); f(list, at, v); }
        CONSTANTS => { let f: extern "system" fn(usize, u32, u32, usize, u32) = std::mem::transmute(method(m)); f(list, at, v as u32, c + q.constants, 0); }
        _ => {}
    } }
    put(c + q.dirty, 0u64);
} }
/// The stand-in list: vtable at 0, zeros where the title's inline packet code looks, the real list and the notes far behind.
const REAL: usize = 0xf00;
#[repr(C)]
struct Fake { words: [usize; REAL / 8], real: usize, steps: Vec<Step> }
#[link(name = "kernel32")]
unsafe extern "system" { fn VirtualAlloc(at: usize, n: usize, kind: u32, protect: u32) -> usize; }
unsafe fn note(this: usize, s: Step) -> (usize, usize) { unsafe { let f = &mut *(this as *mut Fake); f.steps.push(s); (f.real, get(get::<usize>(f.real) + s.0 as usize)) } }
extern "system" fn one<const M: u32>(this: usize, v: u64) { unsafe { let (l, f) = note(this, (M, 0, v)); let f: extern "system" fn(usize, u64) = std::mem::transmute(f); f(l, v) } }
extern "system" fn two<const M: u32>(this: usize, at: u32, v: u64) { unsafe { let (l, f) = note(this, (M, at, v)); let f: extern "system" fn(usize, u32, u64) = std::mem::transmute(f); f(l, at, v) } }
extern "system" fn barriers(this: usize, n: u32, groups: usize) { unsafe { let (l, f) = note(this, (BARRIER, n, 0)); let f: extern "system" fn(usize, u32, usize) = std::mem::transmute(f); f(l, n, groups) } }
extern "system" fn constants(this: usize, at: u32, n: u32, from: usize, offset: u32) { unsafe {
    let (l, f) = note(this, (CONSTANTS, at, u64::from(n) | u64::from(offset) << 32));
    for i in 0..n { (*(this as *mut Fake)).steps.push((0, i, get::<u32>(from + 4 * i as usize).into())); }
    let f: extern "system" fn(usize, u32, u32, usize, u32) = std::mem::transmute(f); f(l, at, n, from, offset)
} }
/// 160 methods. Those not noted: mov rcx, [rcx+REAL]; mov rax, [rcx]; jmp [rax+8*i].
fn methods() -> usize { static M: OnceLock<usize> = OnceLock::new(); *M.get_or_init(|| unsafe {
    let page = VirtualAlloc(0, 0x2000, 0x3000, 0x40);
    if page == 0 { return 0; }
    for i in 0..160usize {
        let mut c = vec![0x48, 0x8b, 0x89]; c.extend((REAL as u32).to_le_bytes()); c.extend([0x48, 0x8b, 0x01, 0xff, 0xa0]); c.extend((8 * i as u32).to_le_bytes());
        std::ptr::copy_nonoverlapping(c.as_ptr(), (page + 16 * i) as *mut u8, 16);
        put(page + 0x1000 + 8 * i, page + 16 * i);
    }
    for (m, f) in [(PIPELINE, one::<PIPELINE> as *const () as usize), (ROOT, one::<ROOT> as *const () as usize), (TABLE, two::<TABLE> as *const () as usize), (READ, two::<READ> as *const () as usize), (WRITE, two::<WRITE> as *const () as usize), (CONSTANTS, constants as *const () as usize), (BARRIER, barriers as *const () as usize)] { put(page + 0x1000 + m as usize, f); }
    page + 0x1000
}) }
// One per thread, never freed: nothing can be left pointing at freed memory.
thread_local! { static FAKE: Cell<usize> = const { Cell::new(0) }; }
unsafe fn serve(which: usize, c: usize, second: usize) { unsafe {
    let q = &QUEUES[which];
    let add = |i: usize| { SEEN[4 * which + i].fetch_add(1, Relaxed); };
    let original = || { let f: extern "system" fn(usize, usize) = std::mem::transmute(ORIGINAL[which].load(Relaxed)); f(c, second) };
    let list: usize = get(c + q.block + 0x48);
    if SEEN[1].load(Relaxed) + SEEN[5].load(Relaxed) != 0 || CHANGING.load(Relaxed) || list == 0 || get::<usize>(list + 0x18) < get::<usize>(list + 0x30) { add(3); return original(); }
    let steps = plan(q, which == 0, c);
    if SEEN[4 * which].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 { act(q, which == 0, c, list, &steps); count(&steps); return add(2); }
    let table = methods();
    if table == 0 { add(3); return original(); }
    let mut fake = FAKE.get();
    if fake == 0 { fake = Box::into_raw(Box::new(Fake { words: [0; REAL / 8], real: 0, steps: vec![] })) as usize; put(fake, table); FAKE.set(fake); }
    let f = &mut *(fake as *mut Fake);
    f.real = list;
    f.steps.clear();
    let old: [u64; 2] = [get(c + 0x123b0), get(c + 0x12520)];
    // The title's own "do not split this list now" count (slot 8), so that the stand-in is never submitted.
    let hold = &*(get::<usize>(c + 0x12198) as *const AtomicU32);
    hold.fetch_add(0x4000000, AcqRel);
    put(c + q.block + 0x48, fake);
    original();
    let kept = get::<usize>(c + q.block + 0x48) == fake;
    if kept { put(c + q.block + 0x48, list); }
    hold.fetch_sub(0x4000000, AcqRel);
    let done = std::mem::take(&mut (*(fake as *mut Fake)).steps);
    let p: usize = get(c + 0x10);
    let set = steps.first().is_some_and(|s| s.0 == PIPELINE);
    if set { put(list + 0x544, get::<[u64; 4]>(fake + 0x544)); }
    let stored = |at: u32| (0..4).find(|k| u32::from(get::<u8>(p + 0x108 + k)) == at).map_or(0, |k| get::<u64>(c + q.tables + 8 * k));
    let same = done.len() == steps.len() && done.iter().zip(&steps).all(|(d, s)| d.0 == s.0 && d.1 == s.1 && (d.2 == s.2 && s.2 != NEW || s.2 == NEW && d.2 == stored(d.1)));
    let mut state = kept && get::<u64>(c + q.dirty) == 0 && get::<usize>(c + q.root) == get::<usize>(p + 0x118);
    if set { state &= get::<u64>(c + q.pipeline) == steps[0].2 && get::<[u64; 4]>(list + 0x544) == get::<[u64; 4]>(steps[0].2 as usize + 0x10); }
    if which == 0 { state &= [get::<u64>(c + 0x123b0), get::<u64>(c + 0x12520)] == if set { [0, 0x3fffffdffff] } else { old }; }
    if same && state { add(0); count(&steps); } else { add(1); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let _ = writeln!(n, "flush difference: queue {which} list kept {kept} state {state}: {done:x?} / {steps:x?}"); } } }
} }
pub extern "system" fn graphics(context: usize, second: usize) { unsafe { serve(0, context, second) } }
pub extern "system" fn asynchronous(context: usize, second: usize) { unsafe { serve(1, context, second) } }
