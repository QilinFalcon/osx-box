//! The first sga function answered by our own code: the barrier on the one shared GPU buffer (SGA-LAYER-SPEC.md section 26).
//! Starts in shadow mode: predict what the original will write, let it run, compare every byte. After PROOF exact calls in a row with no
//! mismatch ever, our code answers alone. One mismatch and it only forwards for the rest of the run.
use super::abi::STATES;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
/// (entry, body, offset the entry adds to the context, offset of the list's "has barriers" byte below the block, hash of the entry)
pub const ENTRIES: [(usize, usize, usize, usize); 2] = [(0x36540, 0x36550, 0x12780, 0x1275c), (0x4e3a600, 0x4e3a610, 0x12300, 0x122dc)];
const SHARED: usize = 0x75df0e8;
const PROOF: u64 = 20_000;
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Calls: shadow and equal, shadow and different, answered alone, left to the original (full batch or unknown state), merged, appended.
pub static SEEN: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
pub fn set_base(b: usize) { BASE.store(b, Relaxed) }
unsafe fn r32(at: usize) -> u32 { unsafe { *(at as *const u32) } }
unsafe fn r64(at: usize) -> usize { unsafe { *(at as *const usize) } }
fn masks(old: u16, new: u16, graphics: bool) -> Option<[u32; 4]> {
    let state = |s: u16| match s & 0x3f { 3 | 4 => 1, 0xc => 8, 0xd => 9, s => usize::from(s) };
    let (a, b) = (state(old), state(new));
    let (x, y) = (STATES.get(a)?, STATES.get(b)?);
    let sync = |i: usize, s: &([u32; 2], [u32; 2], [u32; 2])| s.0[usize::from(i == 2 && graphics)];
    Some([sync(a, x), sync(b, y), x.1[0], y.1[0]])
}
#[derive(PartialEq)]
struct After { groups: u32, buffers: u32, pending: usize, group: (u32, u32, usize), record: [u32; 4], rest: [usize; 3], flag: u8 }
struct Plan { merged: bool, group_at: usize, after: After }
/// What the function will leave behind; None: a case we leave to the original.
unsafe fn plan(b: usize, block: usize, flag_below: usize, old: u16, new: u16) -> Option<Plan> { unsafe {
    let m = masks(old, new, *((block + 0x12295 - if flag_below == 0x1275c { 0x12780 } else { 0x12300 }) as *const u8) != 0)?;
    let (groups, buffers, pending) = (r32(block + 0x1b1a0), r32(block + 0x1b1ac), r64(block + 0x1b1b0));
    let flag = *((block - flag_below) as *const u8);
    let group_of = |n: u32| block + 0x90 + 16 * n as usize;
    if pending != 0 {
        let had: [u32; 4] = std::array::from_fn(|i| r32(pending + 4 * i));
        let g = group_of(groups);
        return Some(Plan { merged: true, group_at: g, after: After { groups, buffers, pending, group: (r32(g), r32(g + 4), r64(g + 8)), record: std::array::from_fn(|i| had[i] | m[i]), rest: std::array::from_fn(|i| r64(pending + 16 + 8 * i)), flag } });
    }
    let joins = groups != 0 && r32(group_of(groups)) == 2;
    let (groups, buffers) = (if joins { groups } else { groups + 1 }, buffers + 1);
    if groups > 0x100 || buffers > 0x400 { return None; }
    let (g, record) = (group_of(groups), block + 0x11178 + 40 * buffers as usize);
    let count = if joins { r32(g + 4) } else { 0 };
    let first = if count == 0 { record } else { r64(g + 8) };
    Some(Plan { merged: false, group_at: g, after: After { groups, buffers, pending: record, group: (2, count + 1, first), record: m, rest: [r64(b + SHARED + 0x20), 0, usize::MAX], flag: flag | 2 } })
} }
unsafe fn read(block: usize, flag_below: usize, p: &Plan) -> After { unsafe {
    let at = p.after.pending;
    After { groups: r32(block + 0x1b1a0), buffers: r32(block + 0x1b1ac), pending: r64(block + 0x1b1b0), group: (r32(p.group_at), r32(p.group_at + 4), r64(p.group_at + 8)), record: std::array::from_fn(|i| r32(at + 4 * i)), rest: std::array::from_fn(|i| r64(at + 16 + 8 * i)), flag: *((block - flag_below) as *const u8) }
} }
unsafe fn write(block: usize, flag_below: usize, p: &Plan) { unsafe {
    let (a, at) = (&p.after, p.after.pending);
    (at as *mut [u32; 4]).write(a.record);
    if p.merged { return; }
    ((at + 16) as *mut [usize; 3]).write(a.rest);
    (p.group_at as *mut (u32, u32)).write((a.group.0, a.group.1));
    ((p.group_at + 8) as *mut usize).write(a.group.2);
    ((block + 0x1b1a0) as *mut u32).write(a.groups);
    ((block + 0x1b1ac) as *mut u32).write(a.buffers);
    ((block + 0x1b1b0) as *mut usize).write(a.pending);
    ((block - flag_below) as *mut u8).write(a.flag);
} }
unsafe fn serve(which: usize, context: usize, old: u32, new: u32) { unsafe {
    let (_, body, adds, flag_below) = ENTRIES[which];
    let (b, block) = (BASE.load(Relaxed), context + adds);
    let original: extern "system" fn(usize, u32, u32) = std::mem::transmute(b + body);
    let count = |i: usize| SEEN[i].fetch_add(1, Relaxed);
    let Some(p) = plan(b, block, flag_below, old as u16, new as u16) else { count(3); return original(block, old, new) };
    count(if p.merged { 4 } else { 5 });
    if SEEN[1].load(Relaxed) == 0 && SEEN[0].load(Relaxed) >= PROOF { write(block, flag_below, &p); count(2); return; }
    original(block, old, new);
    count(usize::from(read(block, flag_below, &p) != p.after));
} }
pub extern "system" fn graphics(context: usize, old: u32, new: u32) { unsafe { serve(0, context, old, new) } }
pub extern "system" fn asynchronous(context: usize, old: u32, new: u32) { unsafe { serve(1, context, old, new) } }
