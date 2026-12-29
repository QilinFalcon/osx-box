//! Opening 0x140188430(barrier block) and finishing 0x140057300(barrier block, packet, fix-up context) a graphics list (SGA-LAYER-SPEC.md sections 45 and 56). Only checked: the original always runs, and what it leaves behind is compared with the rules.
use std::{fmt::Write as _, sync::{Mutex, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}};
static BASE: AtomicUsize = AtomicUsize::new(0);
pub fn set_base(b: usize) { BASE.store(b, Relaxed); }
pub static ORIGINAL: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Open right, wrong, with a new allocator, list from the context's ring; finish right, wrong, without a list, allocator kept, with the extra record.
pub static SEEN: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
pub static NOTES: Mutex<String> = Mutex::new(String::new());
unsafe fn get<T: Copy>(at: usize) -> T { unsafe { (at as *const T).read_unaligned() } }
fn add(i: usize) { SEEN[i].fetch_add(1, Relaxed); }
/// Counts right or wrong; a wrong one is written down by the numbers of the rules that failed.
fn judge(at: usize, rules: &[bool], what: impl FnOnce() -> String) {
    if rules.iter().all(|r| *r) { return add(at); }
    add(at + 1);
    if let Ok(mut n) = NOTES.lock() && n.len() < 4000 { let failed: Vec<usize> = (0..rules.len()).filter(|i| !rules[*i]).collect(); let _ = writeln!(n, "{} difference: rules {failed:?} {}", if at == 0 { "open" } else { "finish" }, what()); }
}
pub extern "system" fn open(block: usize) { unsafe {
    let old: usize = get(block + 8);
    let link: usize = get(block + 0x58);
    let f: extern "system" fn(usize) = std::mem::transmute(ORIGINAL[0].load(Relaxed));
    f(block);
    let (list, entry, allocator): (usize, usize, usize) = (get(block + 0x48), get(block + 0x50), get(block + 8));
    let record = get::<usize>(block + 0x58) - 0x70;
    let ring = block + 0x20;
    let pool: usize = get(record + 0x18);
    if old == 0 { add(2); }
    if pool == ring { add(3); }
    let c = block - 0x12780;
    judge(0, &[
        list != 0 && get::<usize>(entry) == list,
        allocator != 0 && (old == 0 || allocator == old),
        get::<usize>(link) == record && get::<usize>(record + 0x70) == 0 && get::<usize>(block + 0x60) == link,
        get::<u8>(record) == 0 && get::<usize>(record + 8) == list && get::<usize>(record + 0x10) == entry && get::<u8>(record + 0x28) == 0,
        pool == ring || pool == get::<usize>(BASE.load(Relaxed) + 0x75e7360),
        get::<u64>(c + 0x12520) == 0x3FFFFFDFFFF,
        get::<u64>(c + 0x12528) == 0x3720002F0FF,
    ], || format!("list {list:x} entry {entry:x} record {record:x} link {link:x} block {block:x} pool {pool:x} dirty {:x} {:x} ends {:x} {:x}", get::<u64>(c + 0x12520), get::<u64>(c + 0x12528), get::<usize>(link), get::<usize>(block + 0x60)));
} }
pub extern "system" fn finish(block: usize, packet: usize, fix: usize) { unsafe {
    let list: usize = get(block + 0x48);
    let (at, left): (usize, u32) = (get(block + 0x90), get(block + 0x98));
    let cut = (at & 0x7f).min(left as usize);
    let (allocator, from, current): (usize, usize, usize) = (get(block + 8), get(block + 0x10), get(block + 0x88));
    let extra = get::<usize>(block + 0x80) != 0;
    let number: u32 = get(block - 0x5e0);
    let recording: usize = get(block - 0x590);
    let (size, start, piece): (u32, u32, u32) = (get(block - 0x5c8), get(block - 0x5c4), get(block - 0x5bc));
    let start = if start + 4 > size { 0 } else { start };
    let f: extern "system" fn(usize, usize, usize) = std::mem::transmute(ORIGINAL[1].load(Relaxed));
    f(block, packet, fix);
    let kept = list != 0 && from == current;
    if list == 0 { add(6); }
    if kept { add(7); }
    if extra { add(8); }
    let new: usize = get(block - 0x590);
    let (at2, left2): (usize, u32) = (get(block + 0x90), get(block + 0x98));
    judge(4, &[
        get::<u32>(block - 0x5e0) == number.wrapping_add(1),
        get::<usize>(block + 0x48) == 0,
        if list != 0 { at2 == at - cut && left2 == left - cut as u32 } else { at2 == at && left2 == left },
        get::<usize>(block + 8) == if kept { allocator } else { 0 },
        // The recording belongs to the submit side from here on; its memory is only given back much later.
        get::<u8>(recording + 0x10) == 1 && get::<u64>(recording + 8) == u64::from(piece) << 32 | u64::from(start),
        get::<u32>(block - 0x5bc) == piece + 1,
        get::<usize>(fix + 0x12760) == 0 && get::<usize>(fix + 0x12768) == 0 || fix + 0x12780 == block,
        new != recording && get::<usize>(block + 0x58) == new + 0x58,
    ], || format!("list {list:x} upload {at:x}+{left:x} -> {at2:x}+{left2:x} allocator {allocator:x} -> {:x} blocks {from:x} {current:x} token {:x} expected {piece:x}:{start:x} recording {recording:x} -> {new:x}", get::<usize>(block + 8), get::<u64>(recording + 8)));
} }
