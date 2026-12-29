//! The descriptor table filler (SGA-LAYER-SPEC.md section 38): graphics 0x144D9EFC0 (draws and dispatches), async 0x144EEC8D0. Every table the GPU reads is written here, 32 bytes per entry; a Metal layer writes its argument buffers here instead.
//! Compared first: after the original ran, every entry must hold what our rules say. Views made on first use still come from the title's two makers.
use super::barrier_builder::CHANGING;
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u64 = 20000;
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The layer's cells for "this descriptor was written" (heap start, length, map of slots, map of 128 slots), 0 when it does not use them.
static MARKS: AtomicUsize = AtomicUsize::new(0);
/// WinMac learns of table writes only from the title's six store instructions, which it patches (WINMAC_HEAP_REPORTS). Our writes do not pass there, so we must mark the slots too:
/// in run standin14 we did not, and the layer was told of 4,600 slots a frame instead of 85,000.
/// The address comes from the patch: jmp to code that holds `mov rdx, cells`.
pub fn set_base(b: usize) -> Result<(), String> { unsafe {
    BASE.store(b, Relaxed);
    let store = b + 0x4d9f059;
    if get::<[u8; 5]>(store) == [0xc5, 0xfc, 0x11, 0x04, 0x31] { return Ok(()); }
    let failed = || Err("table filler: the layer's descriptor marks were not found".to_string());
    if get::<u8>(store) != 0xe9 { return failed(); }
    let code = std::slice::from_raw_parts((store as i64 + 5 + i64::from(get::<i32>(store + 1))) as *const u8, 32);
    let Some(at) = code.windows(4).position(|w| w == [0x52, 0x51, 0x48, 0xba]) else { return failed() };
    MARKS.store(usize::from_le_bytes(code[at + 4..at + 12].try_into().unwrap()), Relaxed);
    Ok(())
} }
unsafe fn mark(at: usize) { unsafe {
    let cells = MARKS.load(Relaxed);
    if cells == 0 { return; }
    let off = at.wrapping_sub(get::<usize>(cells));
    if off < get::<usize>(cells + 8) { put(get::<usize>(cells + 16) + (off >> 5), 1u8); put(get::<usize>(cells + 24) + (off >> 12), 1u8); }
} }
pub static ORIGINAL: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Per queue: tables equal, different, answered alone, left; then entries read-only, writable, constant, empty, made on first use (both queues).
pub static SEEN: [AtomicU64; 13] = [const { AtomicU64::new(0) }; 13];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
/// Read-only view and constant buffer from raw memory: (context, shadow index, memory, elements) -> object. Graphics, async.
const MAKERS: [[usize; 2]; 2] = [[0x4d9f1f0, 0x4d9f500], [0x4eecb20, 0x4eecb30]];
/// Per category: count in the layout, shadow array, array of element counts (0 none), where the object holds its descriptor, empty descriptors.
const KINDS: [(usize, usize, usize, usize, usize); 3] = [(0xb, 0x40, 0x6200, 0x18, 0x75e7540), (0xd, 0x39c0, 0, 0x18, 0x75e7570), (0xf, 0x5540, 0x70c0, 0x38, 0x75e7598)];
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
/// Where an entry's 32 bytes come from.
unsafe fn source(kind: usize, entry: u32, object: usize) -> usize { unsafe {
    let k = KINDS[kind];
    if object != 0 { return get(object + k.3); }
    let which = if kind == 2 { 0 } else if entry & 0x8000 != 0 { 4 } else { (entry >> 12 & 3) as usize };
    get(BASE.load(Relaxed) + k.4 + 8 * which)
} }
unsafe fn each(layout: usize, mut f: impl FnMut(usize, u32)) { unsafe {
    let mut at = layout + 0x18;
    for kind in 0..3 { for _ in 0..get::<u8>(layout + KINDS[kind].0) { f(kind, get(at)); at += 4; } }
} }
unsafe fn serve(queue: usize, context: usize, layout: usize, table: usize) { unsafe {
    let add = |i: usize, n: u64| { SEEN[i].fetch_add(n, Relaxed); };
    let original = || { let f: extern "system" fn(usize, usize, usize) = std::mem::transmute(ORIGINAL[queue].load(Relaxed)); f(context, layout, table) };
    if SEEN[1].load(Relaxed) + SEEN[5].load(Relaxed) != 0 || CHANGING.load(Relaxed) { add(4 * queue + 3, 1); return original(); }
    let place = |e: u32| table + (e >> 16 & 0x3ff) as usize * 32;
    let mut seen = [0u64; 5];
    if SEEN[4 * queue].load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 {
        each(layout, |kind, e| {
            let (i, k) = ((e & 0x7ff) as usize, KINDS[kind]);
            let mut object: usize = get(context + k.1 + 8 * i);
            let count: u16 = if k.2 != 0 { get(context + k.2 + 2 * i) } else { 0 };
            if count != 0 {
                put(context + k.2 + 2 * i, 0u16);
                let make: extern "system" fn(usize, usize, usize, u32) -> usize = std::mem::transmute(BASE.load(Relaxed) + MAKERS[queue][usize::from(kind == 2)]);
                object = make(context, i, object, u32::from(count));
                put(context + k.1 + 8 * i, object);
                seen[4] += 1;
            }
            seen[if object == 0 { 3 } else { kind }] += 1;
            put(place(e), get::<[u64; 4]>(source(kind, e, object)));
            mark(place(e));
        });
        add(4 * queue + 2, 1);
    } else {
        // Entries that must be made now: afterwards their count is 0 and the shadow array holds the new object.
        let mut raw = vec![];
        each(layout, |kind, e| { let (i, k) = ((e & 0x7ff) as usize, KINDS[kind]); if k.2 != 0 && get::<u16>(context + k.2 + 2 * i) != 0 { raw.push((kind, i, get::<usize>(context + k.1 + 8 * i))); } });
        original();
        let mut bad = String::new();
        each(layout, |kind, e| {
            let (i, k) = ((e & 0x7ff) as usize, KINDS[kind]);
            let object: usize = get(context + k.1 + 8 * i);
            seen[if object == 0 { 3 } else { kind }] += 1;
            let (want, has) = (get::<[u64; 4]>(source(kind, e, object)), get::<[u64; 4]>(place(e)));
            if want != has { let _ = write!(bad, " entry {e:#x} kind {kind} object {object:#x}: {has:x?} / {want:x?};"); }
        });
        for (kind, i, old) in raw { seen[4] += 1; let k = KINDS[kind]; if get::<u16>(context + k.2 + 2 * i) != 0 || get::<usize>(context + k.1 + 8 * i) == old { let _ = write!(bad, " index {i:#x} kind {kind} not made;"); } }
        if bad.is_empty() { add(4 * queue, 1); }
        else { add(4 * queue + 1, 1); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let _ = writeln!(n, "table difference: queue {queue}{}", &bad[..bad.len().min(900)]); } } }
    }
    for (i, n) in seen.into_iter().enumerate() { if n != 0 { add(8 + i, n); } }
} }
pub extern "system" fn graphics(context: usize, layout: usize, table: usize) { unsafe { serve(0, context, layout, table) } }
pub extern "system" fn asynchronous(context: usize, layout: usize, table: usize) { unsafe { serve(1, context, layout, table) } }
