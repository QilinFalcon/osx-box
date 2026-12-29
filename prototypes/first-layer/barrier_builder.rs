//! Second sga function in our own code: the normal barrier builder (SGA-LAYER-SPEC.md section 2), graphics 0x144DBF3C0 and async 0x144DC0070.
//! Every combination of (record shape, state before, state after) must first equal the original PROOF times; only then do we answer it,
//! and one call in 64 stays compared. One difference anywhere and all calls are forwarded for the rest of the run.
use super::{abi::STATES, state_request::BUILDS};
use std::{cell::RefCell, fmt::Write as _, sync::{Mutex, atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicUsize, Ordering::Relaxed}}};
const PROOF: u16 = 200;
/// Where the original starts after our jump, set at install.
pub static ORIGINAL: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Calls: equal, different, answered alone, left to the original (batch full, unknown state, or after a difference), no barrier needed, hand-over equal, hand-over answered alone.
pub static SEEN: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// Hand-overs that must be equal before we do them, per queue.
const HAND_PROOF: u64 = 5000;
static HAND: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Set while hooks are taken out or put back: a hand-over compared then would miss steps.
pub static CHANGING: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
/// The original first-use note, state request and async state request.
pub static ASK: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// One step of a hand-over or note chain: which function, resource, range, state (flag in bit 15).
pub type Step = (usize, usize, [u16; 3], u16);
thread_local! { pub static STEPS: RefCell<Option<Vec<Step>>> = const { RefCell::new(None) }; }
unsafe fn ask(which: usize, context: usize, flag: u8, res: usize, range: usize, state: u32, last: u32) -> usize { unsafe {
    if which == 0 { return super::note_writer::serve(context, usize::from(flag), res, range, state, last); }
    if which == 1 { return super::state_request::serve(context, usize::from(flag), res, range, state, last); }
    super::async_request::serve(context, usize::from(flag), res, range, state)
} }
/// The answer must go back to the caller: with `last` = 1 a state request only asks "is a barrier needed?", and the resolver between lists acts on it.
/// Hook body: notes the step if a hand-over is being compared on this thread; what the original calls in turn is not noted.
unsafe fn heard(which: usize, context: usize, flag: u8, res: usize, range: usize, state: u32, last: u32) -> usize { unsafe {
    let mut open = STEPS.take();
    if let Some(v) = &mut open { v.push((which, res, get(range), state as u16 | u16::from(flag & 1) << 15)); }
    let answer = ask(which, context, flag, res, range, state, last);
    if open.is_some() { STEPS.set(open); }
    answer
} }
pub extern "system" fn note(context: usize, flag: u8, res: usize, range: usize, state: u32) -> usize { unsafe { heard(0, context, flag, res, range, state, 0) } }
pub extern "system" fn request(context: usize, flag: u8, res: usize, range: usize, state: u32, last: u32) -> usize { unsafe { heard(1, context, flag, res, range, state, last) } }
pub extern "system" fn async_request(context: usize, flag: u8, res: usize, range: usize, state: u32) -> usize { unsafe { heard(2, context, flag, res, range, state, 0) } }
const ALL: [u16; 3] = [0xffff; 3];
/// "Everything" written out, as 0x144DBE210 does.
pub unsafe fn explicit(res: usize) -> [u16; 3] { unsafe {
    let (layers, mips) = (if get::<u8>(res + 0x3e) == 3 { 1 } else { get::<u16>(res + 0x3c) }, u16::from(get::<u8>(res + 0x42)));
    [0, (layers << 5) | (mips & 0xf) | if matches!(get::<u8>(res + 0x3f), 0x14 | 0x76) { 0x10 } else { 0 }, (layers & 0xfff) | (mips << 12)]
} }
/// The resources sharing memory with this one, if it is a hand-over the original acts on.
unsafe fn overlap(res: usize) -> Option<(usize, usize)> { unsafe {
    let mut list: usize = get(res + 0x30);
    while list != 0 { let head: usize = get(list); if head & 7 == 2 { return Some((list, get::<u32>(list + 0x14) as usize)); } list = head & !7; }
    None
} }
/// Moves everything that shares the memory to state 0x1C. With `act` false nothing is changed and the steps are only listed.
unsafe fn hand_over(which: usize, block: usize, res: usize, act: bool) -> Vec<Step> { unsafe {
    let mut steps = vec![];
    let Some((list, count)) = overlap(res) else { return steps };
    let context = block - [0x12780, 0x12300][which];
    let mut step = |kind: usize, r: usize, range: [u16; 3]| if act { ask(kind, context, 0, r, (&raw const range) as usize, 0x11c, 0); } else { steps.push((kind, r, range, 0x11c)) };
    if which == 1 { for i in 0..count { step(2, get(list + 0x18 + 8 * i), ALL); } return steps; }
    if get::<u8>(context + 0x1220c) != 1 { return steps; }
    let (slot, stamp): (u32, u32) = (get(context + 0x12190), get(context + 0x12194));
    for i in 0..count {
        let r: usize = get(list + 0x18 + 8 * i);
        let record: usize = get(get::<usize>(BASE.load(Relaxed) + 0xa943ac0) + 8 * usize::from(get::<u16>(r + 0x12)) - 8);
        let parts = usize::from(get::<u16>(record + 0x80));
        let first = record + 0x84 + 8 * slot as usize * parts;
        let known = |n: usize| get::<u32>(first + 8 * n + 4) == stamp;
        let settle = |n: usize| if act { put(first + 8 * n, 0x1000001cu32); put(first + 8 * n + 4, stamp); };
        if parts == 1 { if known(0) { step(1, r, ALL); } else { step(0, r, ALL); settle(0); } continue; }
        let whole = explicit(r);
        let (mips, layers) = (usize::from(whole[1] & 0xf), usize::from(whole[1] >> 5));
        if layers == 0 { continue; }
        let row = usize::from(whole[2] >> 12);
        let each = || (0..layers).flat_map(|l| (0..mips).map(move |m| (l, m, l * row + m)));
        let (old, new) = (each().any(|p| known(p.2)), each().any(|p| !known(p.2)));
        if !new { step(1, r, ALL); continue; }
        if !old { step(0, r, ALL); each().for_each(|p| settle(p.2)); continue; }
        let at = |l: usize, m: usize| (l as u16) << 5 | m as u16;
        for (l, m, n) in each() { if !known(n) { step(0, r, [at(l, m), whole[1] & 0x10 | 0x21, whole[2]]); settle(n); } }
        for (l, m, n) in each() { if !act || known(n) { step(1, r, [at(l, m), 0x21, whole[2] & 0xf000]); } }
    }
    steps
} }
static PROVEN: [AtomicU16; 4 * 64 * 64] = [const { AtomicU16::new(0) }; 4 * 64 * 64];
static TURN: AtomicU64 = AtomicU64::new(0);
pub static NOTES: Mutex<String> = Mutex::new(String::new());
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
unsafe fn put<T>(at: usize, v: T) { unsafe { (at as *mut T).write_unaligned(v) } }
type Texture = ([u32; 6], usize, [u32; 7]);
type Buffer = ([u32; 4], [usize; 3]);
#[derive(PartialEq, Debug)]
struct After { groups: u32, textures: u32, buffers: u32, group: (u32, u32, usize), flag: u8, texture: Vec<Texture>, buffer: Option<Buffer> }
struct Plan { shape: usize, texture_at: usize, buffer_at: usize, group_at: usize, after: After }
/// Texture record: a tuple in Rust has no fixed layout, so the parts are read and written one by one.
unsafe fn get_texture(at: usize) -> Texture { unsafe { (get(at), get(at + 24), get(at + 32)) } }
unsafe fn put_texture(at: usize, t: &Texture) { unsafe { put(at, t.0); put(at + 24, t.1); put(at + 32, t.2) } }
unsafe fn plan(block: usize, below: usize, graphics_flag: usize, res: usize, old: u16, new: u16, range: usize) -> Option<Plan> { unsafe {
    let (x, y) = (STATES.get(usize::from(old))?, STATES.get(usize::from(new))?);
    let kinds: u16 = get(res + 0x10);
    let graphics = get::<u8>(block + graphics_flag) != 0;
    let sync = |s: u16, t: &([u32; 2], [u32; 2], [u32; 2]), plane: usize| t.0[if s == 2 { usize::from(graphics) } else { plane }];
    let resource: usize = get(res + 0x20);
    let (mut groups, textures, buffers): (u32, u32, u32) = (get(block + 0x1b1a0), get(block + 0x1b1a8), get(block + 0x1b1ac));
    let is_texture = kinds & 0x1f80 == 0x980;
    let group_of = |n: u32| block + 0x90 + 16 * n as usize;
    let read_group = |n: u32| -> (u32, u32, usize) { (get(group_of(n)), get(group_of(n) + 4), get(group_of(n) + 8)) };
    let kind = if is_texture { 1 } else { 2 };
    let mut group = if groups != 0 { read_group(groups) } else { (0, 0, 0) };
    if groups == 0 || group.0 != kind {
        groups += 1;
        if groups > 0x100 { return None; }
        group = (kind, 0, read_group(groups).2);
    }
    let (texture_at, buffer_at) = (block + 0x1160 + 64 * (textures as usize + 1), block + 0x11178 + 40 * (buffers as usize + 1));
    if group.1 == 0 { group.2 = if is_texture { texture_at } else { buffer_at }; }
    let flag = get::<u8>(block - below) | 2;
    if !is_texture {
        if buffers + 1 > 0x400 { return None; }
        group.1 += 1;
        let r = ([sync(old, x, 0), sync(new, y, 0), x.1[0], y.1[0]], [resource, 0, usize::MAX]);
        return Some(Plan { shape: 0, texture_at, buffer_at, group_at: group_of(groups), after: After { groups, textures, buffers: buffers + 1, group, flag, texture: vec![], buffer: Some(r) } });
    }
    let of = |p: usize| [sync(old, x, p), sync(new, y, p), x.1[p], y.1[p], x.2[p], y.2[p]];
    let two_planes = get::<u8>(res + 0xe) & 0x40 != 0 && matches!(get::<u8>(res + 0x3f), 0x14 | 0x76);
    let (planes, records) = if two_planes { (2, if of(0) == of(1) { 1 } else { 2 }) } else { (1, 1) };
    let discard = u32::from(old == 0x1c && !matches!(new, 0x1d | 0x1e));
    let given: [u16; 3] = get(range);
    let everything = given[2] > 0xefff;
    let (first, count) = if everything {
        let layers = if get::<u8>(res + 0x3e) == 3 { 1 } else { u32::from(get::<u16>(res + 0x3c)) };
        // 16 bits, as the original keeps them.
        (0, (layers << 5 | u32::from(get::<u8>(res + 0x42)) & 0xf) & 0xffff)
    } else { (u32::from(given[0]), u32::from(given[1])) };
    if textures + records > 0x400 { return None; }
    let texture: Vec<Texture> = (0..records).map(|p| (of(p as usize), resource,
        if records == 1 && everything { [u32::MAX, 0, 0, 0, 0, 0, discard] } else { [first & 0xf, count & 0xf, first >> 5, count >> 5, p, if records < planes { 2 } else { 1 }, discard] })).collect();
    group.1 += records;
    Some(Plan { shape: if records == 2 { 3 } else if everything { 1 } else { 2 }, texture_at, buffer_at, group_at: group_of(groups), after: After { groups, textures: textures + records, buffers, group, flag, texture, buffer: None } })
} }
unsafe fn read(block: usize, below: usize, p: &Plan) -> After { unsafe {
    After { groups: get(block + 0x1b1a0), textures: get(block + 0x1b1a8), buffers: get(block + 0x1b1ac), group: (get(p.group_at), get(p.group_at + 4), get(p.group_at + 8)), flag: get(block - below),
        texture: (0..p.after.texture.len()).map(|i| get_texture(p.texture_at + 64 * i)).collect(), buffer: p.after.buffer.map(|_| (get(p.buffer_at), get(p.buffer_at + 16))) }
} }
unsafe fn write(block: usize, below: usize, p: &Plan) { unsafe {
    let a = &p.after;
    for (i, t) in a.texture.iter().enumerate() { put_texture(p.texture_at + 64 * i, t); }
    if let Some(b) = a.buffer { put(p.buffer_at, b.0); put(p.buffer_at + 16, b.1); }
    put(p.group_at, a.group.0); put(p.group_at + 4, a.group.1); put(p.group_at + 8, a.group.2);
    put(block + 0x1b1a0, a.groups); put(block + 0x1b1a8, a.textures); put(block + 0x1b1ac, a.buffers); put(block - below, a.flag);
} }
unsafe fn serve(which: usize, block: usize, res: usize, old: u32, new: u32, range: usize) { unsafe {
    let original: extern "system" fn(usize, usize, u32, u32, usize) = std::mem::transmute(ORIGINAL[which].load(Relaxed));
    let (below, graphics_flag) = [(0x1275c, 0x12295usize.wrapping_sub(0x12780)), (0x122dc, 0x12295usize.wrapping_sub(0x12300))][which];
    // A state request being compared wants to know which barriers are asked for; what this call sets off in turn is not part of that.
    if let Some(mut open) = BUILDS.take() { open.push((which, res, old, new, get(range))); serve(which, block, res, old, new, range); BUILDS.set(Some(open)); return; }
    let count = |i: usize| SEEN[i].fetch_add(1, Relaxed);
    let (a, b) = (old as u16, new as u16);
    if a == b && a != 5 { count(4); return original(block, res, old, new, range); }
    if SEEN[1].load(Relaxed) != 0 { count(3); return original(block, res, old, new, range); }
    // Shared temporary memory changes hands: the overlapping resources are moved first, then the normal barrier follows.
    if a == 0x1c && get::<u16>(res + 0x10) & 4 == 0 && overlap(res).is_some() {
        if CHANGING.load(Relaxed) { count(3); return original(block, res, old, new, range); }
        let ready = |p: &Plan| PROVEN[(p.shape * 64 + usize::from(a)) * 64 + usize::from(b)].load(Relaxed) >= PROOF;
        if HAND[which].load(Relaxed) >= HAND_PROOF && plan(block, below, graphics_flag, res, a, b, range).is_some_and(|p| ready(&p)) && TURN.fetch_add(1, Relaxed) % 64 != 0 {
            hand_over(which, block, res, true);
            // The moves may have filled or sent the batch, so plan again; if it is full now, the original sends it (its own moves then change nothing).
            match plan(block, below, graphics_flag, res, a, b, range) { Some(p) => { write(block, below, &p); count(6); } None => { count(3); original(block, res, old, new, range); } }
            return;
        }
        let want = hand_over(which, block, res, false);
        let before = STEPS.replace(Some(vec![]));
        original(block, res, old, new, range);
        let has = STEPS.replace(before).unwrap_or_default();
        // The barrier itself: the last records written must be the ones we would write.
        let last = plan(block, below, graphics_flag, res, a, b, range).map(|p| {
            let n = p.after.texture.len();
            let same = (0..n).all(|i| get_texture(p.texture_at - 64 * (n - i)) == p.after.texture[i]) && p.after.buffer.is_none_or(|b| (get(p.buffer_at - 40), get(p.buffer_at - 24)) == b);
            (same, (p.shape * 64 + usize::from(a)) * 64 + usize::from(b))
        });
        let Some((same, key)) = last else { count(3); return };
        if same && has == want { count(5); HAND[which].fetch_add(1, Relaxed); let n = PROVEN[key].load(Relaxed); if n < PROOF { PROVEN[key].store(n + 1, Relaxed); } }
        else { count(1); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let _ = writeln!(n, "hand-over difference: queue {which} states {a:#x} -> {b:#x} record same {same}\n  original {has:x?}\n  ours     {want:x?}"); } } }
        return;
    }
    let Some(p) = plan(block, below, graphics_flag, res, a, b, range) else { count(3); return original(block, res, old, new, range) };
    let proven = &PROVEN[(p.shape * 64 + usize::from(a)) * 64 + usize::from(b)];
    if proven.load(Relaxed) >= PROOF && TURN.fetch_add(1, Relaxed) % 64 != 0 { write(block, below, &p); count(2); return; }
    original(block, res, old, new, range);
    let has = read(block, below, &p);
    if has == p.after { count(0); let n = proven.load(Relaxed); if n < PROOF { proven.store(n + 1, Relaxed); } }
    else { count(1); if let Ok(mut n) = NOTES.lock() { if n.len() < 4000 { let _ = writeln!(n, "difference: queue {which} shape {} states {a:#x} -> {b:#x}\n  original {has:x?}\n  ours     {:x?}", p.shape, p.after); } } }
} }
pub extern "system" fn graphics(block: usize, res: usize, old: u32, new: u32, range: usize) { unsafe { serve(0, block, res, old, new, range) } }
pub extern "system" fn asynchronous(block: usize, res: usize, old: u32, new: u32, range: usize) { unsafe { serve(1, block, res, old, new, range) } }
/// Proven combinations, as "shape:before>after".
pub fn proven() -> String { let mut s = String::new(); for (i, v) in PROVEN.iter().enumerate() { let n = v.load(Relaxed); if n != 0 { let _ = write!(s, " {}:{:x}>{:x}{}", i / 4096, i / 64 % 64, i % 64, if n < PROOF { "?" } else { "" }); } } s }
