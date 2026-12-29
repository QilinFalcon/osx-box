//! Steps 1 and 2 of a direct sga layer: hooks both slot tables (95 each) and the direct functions, forwards every call and counts it; one function is answered by our own code (shared_barrier.rs).
//! Nothing is hooked unless every function in memory has the expected hash. Counts go to %SGA_STANDIN_OUT% every 5 s.
//! Build: layer/build.sh. Loaded by WinMac through WINMAC_MODS_DIR.
use std::{ffi::c_void, fmt::Write as _, fs, sync::atomic::{AtomicU64, Ordering::Relaxed}, thread::sleep, time::Duration};
mod abi { include!("sga_abi.rs"); }
use abi::*;
mod shared_barrier;
mod barrier_builder;
mod barrier_send;
mod first_use;
mod state_request;
mod note_writer;
mod table_filler;
mod compute_flush;
mod draw_flush;
mod clear_targets;
mod last_state;
mod async_request;
mod list_close;
mod list_life;
#[repr(C)]
#[derive(Default)]
struct Region { base: usize, alloc: usize, alloc_protect: u32, partition: u32, size: usize, state: u32, protect: u32, kind: u32, pad: u32 }
#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualQuery(at: usize, r: *mut Region, n: usize) -> usize;
    fn VirtualAlloc(at: usize, n: usize, kind: u32, protect: u32) -> usize;
    fn VirtualProtect(at: usize, n: usize, protect: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: isize, at: usize, n: usize) -> i32;
}
const TEXT_SIZE: usize = 0x5f40000;
const STUB: usize = 48;
/// Where the switch pointers start, behind the counters. A counter must never reach them: every stub counts, the ways into the originals too.
const SWITCHES: usize = 0xc00;
const COUNT: usize = 2 * SLOTS.len() + HOOKS.len();
/// The title's image, found by the size of its code section.
fn image() -> Option<usize> {
    let mut at = 0x10000;
    while at < 0x7ffffff00000 {
        let mut r = Region::default();
        if unsafe { VirtualQuery(at, &mut r, size_of::<Region>()) } == 0 { return None; }
        if r.state == 0x1000 && r.size == TEXT_SIZE { return Some(r.alloc); }
        at = r.base + r.size;
    }
    None
}
fn hash(at: usize) -> u64 {
    let mut c = unsafe { *(at as *const [u8; 32]) };
    // The loader's one rewrite, `mov rax, gs:[0x58]` to `call thunk; nop4`, is undone before hashing (join_notes has it at +0xE).
    if c[0xe] == 0xe8 && c[0x13..0x17] == [0x0f, 0x1f, 0x40, 0] { c[0xe..0x17].copy_from_slice(&[0x65, 0x48, 0x8b, 4, 0x25, 0x58, 0, 0, 0]); }
    c.iter().fold(0xcbf29ce484222325, |h, v| (h ^ u64::from(*v)).wrapping_mul(0x100000001b3))
}
fn check(b: usize) -> Result<(), String> {
    for (i, s) in SLOTS.iter().enumerate() {
        for (table, at, want) in [(GRAPHICS_TABLE, s.0, s.2), (ASYNC_TABLE, s.1, s.3)] {
            let has = unsafe { *((b + table + 8 * i) as *const usize) };
            if has != b + at { return Err(format!("slot {i} of table {table:#x} holds {has:#x}, not {:#x}", b + at)); }
            if hash(b + at) != want { return Err(format!("slot {i}: other code at {at:#x}")); }
        }
    }
    HOOKS.iter().find(|h| hash(b + h.1) != h.2 || h.1 % 8 != 0).map_or(Ok(()), |h| Err(format!("{}: other code or not aligned", h.0)))
}
/// Memory for the stubs and counters, near enough for 32-bit jumps.
fn near(b: usize) -> Option<usize> { (1..0x4000).map(|i| b + 0xc000000 + i * 0x10000).find_map(|at| { let p = unsafe { VirtualAlloc(at, 0x8000, 0x3000, 0x40) }; (p != 0).then_some(p) }).filter(|p| p.abs_diff(b) < 0x60000000) }
/// Address, original 8 bytes, our 8 bytes of every change.
type Change = (usize, u64, u64);
/// Each change is one aligned 8-byte write.
fn write(at: usize, v: u64) -> Result<(), String> { unsafe {
    let mut old = 0;
    if VirtualProtect(at, 8, 0x40, &mut old) == 0 { return Err(format!("cannot write {at:#x}")); }
    (*(at as *const AtomicU64)).store(v, Relaxed);
    VirtualProtect(at, 8, old, &mut old);
    FlushInstructionCache(-1, at, 8);
    Ok(())
} }
fn install(b: usize) -> Result<(usize, Vec<Change>), String> {
    check(b)?;
    let page = near(b).ok_or("no memory near the image")?;
    let counters = page + 0x7000;
    let _: () = const { assert!((COUNT + 23) * STUB <= 0x7000 && (COUNT + 23) * 8 <= SWITCHES && SWITCHES + 8 * 32 <= 0x1000) };
    // lock inc [counter]; moved instructions; jmp [address]
    let stub = |i: usize, moved: &[u8], to: usize| {
        let at = page + i * STUB;
        let mut c = vec![0xf0, 0x48, 0xff, 0x05];
        c.extend(((counters + 8 * i) as i64 - (at + 8) as i64).to_le_bytes()[..4].iter());
        c.extend(moved);
        c.extend([0xff, 0x25, 0, 0, 0, 0]);
        c.extend(to.to_le_bytes());
        assert!(c.len() <= STUB);
        unsafe { std::ptr::copy_nonoverlapping(c.as_ptr(), at as *mut u8, c.len()) };
        at
    };
    // A stub whose target can be switched while the game runs: it jumps through a pointer in the data page. Code itself is never changed after the start:
    // in run standin7 another thread read a half-changed jump and the game crashed.
    let switches = std::cell::RefCell::new(Vec::<Change>::new());
    let switched = |i: usize, ours: usize, original: usize| {
        let (at, slot) = (page + i * STUB, counters + SWITCHES + 8 * switches.borrow().len());
        let mut c = vec![0xf0, 0x48, 0xff, 0x05];
        c.extend(((counters + 8 * i) as i64 - (at + 8) as i64).to_le_bytes()[..4].iter());
        c.extend([0xff, 0x25]);
        c.extend((slot as i64 - (at + 14) as i64).to_le_bytes()[..4].iter());
        unsafe { std::ptr::copy_nonoverlapping(c.as_ptr(), at as *mut u8, c.len()); *(slot as *mut usize) = ours };
        assert!(switches.borrow().len() < 32);
        switches.borrow_mut().push((slot, original as u64, ours as u64));
        at
    };
    let n = SLOTS.len();
    let table: Vec<(usize, usize)> = SLOTS.iter().enumerate().flat_map(|(i, s)| [(b + GRAPHICS_TABLE + 8 * i, stub(i, &[], b + s.0)), (b + ASYNC_TABLE + 8 * i, stub(n + i, &[], b + s.1))]).collect();
    let direct: Vec<(usize, usize)> = HOOKS.iter().enumerate().map(|(i, h)| {
        let moved = unsafe { std::slice::from_raw_parts((b + h.1) as *const u8, h.3) };
        // Answered (builders) or listened to (state requests) by our code; a second stub keeps the way into the original.
        let own = match h.0 {
            "barrier_build" => Some((0, barrier_builder::graphics as *const () as usize)), "async_barrier_build" => Some((1, barrier_builder::asynchronous as *const () as usize)),
            "first_use_note" => Some((2, barrier_builder::note as *const () as usize)), "state_request" => Some((3, barrier_builder::request as *const () as usize)), "async_state_request" => Some((4, barrier_builder::async_request as *const () as usize)), "join_notes" => Some((5, first_use::resolve as *const () as usize)),
            "table_fill" => Some((10, table_filler::graphics as *const () as usize)), "async_table_fill" => Some((11, table_filler::asynchronous as *const () as usize)),
            "compute_flush" => Some((12, compute_flush::graphics as *const () as usize)), "async_compute_flush" => Some((13, compute_flush::asynchronous as *const () as usize)),
            "draw_flush" => Some((14, draw_flush::full as *const () as usize)), "draw_flush_arguments" => Some((15, draw_flush::light as *const () as usize)), "clear" => Some((16, clear_targets::clear as *const () as usize)), "last_state_note" => Some((17, last_state::note as *const () as usize)), "list_close" => Some((18, list_close::close as *const () as usize)), "list_open" => Some((19, list_life::open as *const () as usize)), "list_finish" => Some((20, list_life::finish as *const () as usize)), _ => None };
        // Sent by our code; the original is not needed any more.
        let sender = match h.0 { "barriers_send" => Some(barrier_send::graphics as *const () as usize), "async_barriers_send" => Some(barrier_send::asynchronous as *const () as usize), _ => None };
        let to = if let Some(f) = sender { switched(2 * n + i, f, stub(COUNT + 8 + usize::from(h.0 != "barriers_send"), moved, b + h.1 + h.3)) } else if let Some((k, f)) = own {
            let way = stub(COUNT + 2 + k, moved, b + h.1 + h.3);
            (match k { 0 | 1 => &barrier_builder::ORIGINAL[k], 5 => &first_use::ORIGINAL, 10 | 11 => &table_filler::ORIGINAL[k - 10], 12 | 13 => &compute_flush::ORIGINAL[k - 12], 14 | 15 => &draw_flush::ORIGINAL[k - 14], 16 => &clear_targets::ORIGINAL, 17 => &last_state::ORIGINAL, 18 => &list_close::ORIGINAL, 19 | 20 => &list_life::ORIGINAL[k - 19], _ => &barrier_builder::ASK[k - 2] }).store(way, Relaxed);
            switched(2 * n + i, f, way)
        } else { stub(2 * n + i, moved, b + h.1 + h.3) };
        (b + h.1, to)
    }).collect();
    unsafe { FlushInstructionCache(-1, page, 0x7000) };
    shared_barrier::set_base(b);
    barrier_builder::set_base(b);
    barrier_send::set_base(b);
    first_use::set_base(b)?;
    state_request::set_base(b);
    note_writer::set_base(b);
    table_filler::set_base(b)?;
    compute_flush::set_base(b);
    draw_flush::set_base(b);
    clear_targets::set_base(b);
    last_state::set_base(b);
    async_request::set_base(b);
    list_close::set_base(b);
    list_life::set_base(b);
    let way = |k: usize| { let e = shared_barrier::ENTRIES[k].0; stub(COUNT + 10 + k, unsafe { std::slice::from_raw_parts((b + e) as *const u8, 7) }, b + e + 7) };
    let own = [switched(COUNT, shared_barrier::graphics as *const () as usize, way(0)), switched(COUNT + 1, shared_barrier::asynchronous as *const () as usize, way(1))];
    // Both entries start with "add rcx, constant" (7 bytes) and a jump to the body.
    for e in shared_barrier::ENTRIES { let want = [0x48, 0x81, 0xc1]; let has = unsafe { *((b + e.0) as *const [u8; 7]) }; if has[..3] != want || has[3..] != (e.2 as u32).to_le_bytes() { return Err(format!("{:#x}: not the expected entry", e.0)); } }
    let mut changes: Vec<Change> = table.into_iter().map(|(at, to)| (at, unsafe { *(at as *const u64) }, to as u64)).collect();
    let entries = shared_barrier::ENTRIES.iter().zip(own).map(|(e, to)| (b + e.0, to));
    for (at, to) in direct.into_iter().chain(entries) {
        let mut v = unsafe { *(at as *const [u8; 8]) };
        v[0] = 0xe9;
        v[1..5].copy_from_slice(&(to as i64 - (at + 5) as i64).to_le_bytes()[..4]);
        changes.push((at, unsafe { *(at as *const u64) }, u64::from_le_bytes(v)));
    }
    for c in &changes { write(c.0, c.2)?; }
    Ok((counters, switches.into_inner()))
}
/// Every place where the title's code in memory differs from its file (what WinMac patched), before our own changes: "address length", one a line.
fn patched(b: usize) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(path) = std::env::var("SGA_STANDIN_EXE") else { return "SGA_STANDIN_EXE not set\n".into() };
    let mut file = vec![0u8; 0x5f3fa00];
    let read = fs::File::open(&path).and_then(|mut f| { f.seek(SeekFrom::Start(0x400))?; f.read_exact(&mut file) });
    if let Err(e) = read { return format!("{path}: {e}\n"); }
    let memory = unsafe { std::slice::from_raw_parts((b + 0x1000) as *const u8, file.len()) };
    let (mut out, mut i) = (String::new(), 0);
    while i < file.len() {
        if i % 4096 == 0 && i + 4096 <= file.len() && file[i..i + 4096] == memory[i..i + 4096] { i += 4096; continue; }
        if file[i] == memory[i] { i += 1; continue; }
        // One place ends after 8 equal bytes.
        let (from, mut last) = (i, i);
        while i < file.len() && i - last <= 8 { if file[i] != memory[i] { last = i; } i += 1; }
        let _ = writeln!(out, "{:x} {} {:02x?}", 0x140001000usize + from, last + 1 - from, &memory[from..(last + 1).min(from + 12)]);
        i = last + 1;
    }
    out
}
fn serve() {
    let Ok(out) = std::env::var("SGA_STANDIN_OUT") else { return };
    let b = loop { if let Some(b) = image() { break b; } sleep(Duration::from_millis(20)); };
    let _ = fs::write(format!("{out}.patched"), patched(b));
    let (counters, changes) = match install(b) { Ok(c) => c, Err(e) => { let _ = fs::write(out, format!("not installed: {e}\n")); return; } };
    let mut text = format!("installed: {} slots, {} functions\n", 2 * SLOTS.len(), HOOKS.len());
    let mut last = [0u64; COUNT];
    // SGA_STANDIN_AB=<n>: every n x 5 s send the calls we answer back to the original code, or to ours again (the counting stubs stay); the times go to <out>.ab. SGA_STANDIN_AB_LATE=1 swaps the sides in time (the first switch is left out), against effects of what the scene does at a given second.
    let every: u64 = std::env::var("SGA_STANDIN_AB").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let late = std::env::var("SGA_STANDIN_AB_LATE").is_ok_and(|v| v == "1");
    let (mut round, mut ours, mut flips) = (0u64, true, String::new());
    loop {
        round += 1;
        if every != 0 && round % every == 0 && !(late && round == every) {
            ours = !ours;
            barrier_builder::CHANGING.store(true, Relaxed);
            sleep(Duration::from_millis(50));
            for c in &changes { unsafe { (*(c.0 as *const AtomicU64)).store(if ours { c.2 } else { c.1 }, Relaxed) }; }
            sleep(Duration::from_millis(50));
            barrier_builder::CHANGING.store(false, Relaxed);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            let _ = writeln!(flips, "{now:.3} {}", if ours { 'A' } else { 'B' });
            let _ = fs::write(format!("{out}.ab"), &flips);
        }
        let notes = [&barrier_builder::NOTES, &first_use::NOTES, &state_request::NOTES, &note_writer::NOTES, &table_filler::NOTES, &compute_flush::NOTES, &draw_flush::NOTES, &clear_targets::NOTES, &last_state::NOTES, &async_request::NOTES, &list_close::NOTES, &list_life::NOTES].map(|n| n.lock().map(|n| n.clone()).unwrap_or_default()).concat();
        let _ = fs::write(&out, format!("{text}{notes}builder combinations equal (? = fewer than 200 times):{}\nrequest kinds equal (? = fewer than 300 times):{}\n", barrier_builder::proven(), state_request::proven()));
        sleep(Duration::from_secs(5));
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = write!(text, "{at}");
        for (i, l) in last.iter_mut().enumerate() {
            let v = unsafe { (*((counters + 8 * i) as *const AtomicU64)).load(Relaxed) };
            if v != *l { let n = SLOTS.len(); let _ = if i < n { write!(text, " G{i}={}", v - *l) } else if i < 2 * n { write!(text, " A{}={}", i - n, v - *l) } else { write!(text, " {}={}", HOOKS[i - 2 * n].0, v - *l) }; }
            *l = v;
        }
        let s: Vec<String> = shared_barrier::SEEN.iter().map(|v| v.load(Relaxed).to_string()).collect();
        let v: Vec<u64> = barrier_builder::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("own_builder=equal:{},different:{},answered:{},left:{},none:{},handover_equal:{},handover_answered:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
        let v: Vec<u64> = barrier_send::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_send=sends:{},opened:{},groups:{},textures:{},buffers:{},bad:{},empty:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
        let v: Vec<u64> = first_use::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_join=equal:{},different:{},answered:{},left:{},parts:{},barriers:{},lists:{},us:{},open_us:{},close_us:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], first_use::LISTS[0].load(Relaxed) / 1000, first_use::LISTS[1].load(Relaxed) / 1000);
        let v: Vec<u64> = state_request::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_request=equal:{},different:{},answered:{},left:{},barriers:{},decision:{},tried:{},wrong:{}", v[0], v[1], v[2], v[3], v[4], state_request::DECISION[0].load(Relaxed), state_request::DECISION[1].load(Relaxed), state_request::DECISION[2].load(Relaxed));
        let v: Vec<u64> = note_writer::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_note=new_equal:{},added_equal:{},different:{},answered:{},left:{}", v[0], v[1], v[2], v[3], v[4]);
        let v: Vec<u64> = table_filler::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_table=equal:{},different:{},answered:{},left:{},async_equal:{},async_different:{},async_answered:{},async_left:{},reads:{},writes:{},constants:{},empty:{},made:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12]);
        let v: Vec<u64> = compute_flush::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_flush=equal:{},different:{},answered:{},left:{},async_equal:{},async_different:{},async_answered:{},async_left:{},pipelines:{},roots:{},new_tables:{},tables_again:{},root_buffers:{},constants:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12], v[13]);
        let v: Vec<u64> = draw_flush::SEEN.iter().chain(&draw_flush::ASKED).map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_draw=equal:{},different:{},answered:{},left:{},args_equal:{},args_different:{},args_answered:{},args_left:{},targets:{},rates:{},coarse:{},bounds:{},narrow_bounds:{},sample_masks:{},pipelines:{},index:{},vertex:{},viewports:{},new_tables:{},root_buffers:{},first_use:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12], v[13], v[14], v[15], v[16], v[17], v[18], v[19], v[20]);
        let v: Vec<u64> = clear_targets::SEEN.iter().chain(&last_state::SEEN).map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_clear=equal:{},different:{},answered:{},left:{},colour:{},depth:{},stencil:{},groups:{} own_last_state=new_equal:{},part_equal:{},different:{},answered:{},left:{},not_type_2:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12], v[13]);
        let builder = format!("{builder} own_masks={}", draw_flush::masks().trim().replace(' ', ","));
        let v: Vec<u64> = async_request::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_async_request=equal:{},different:{},answered:{},left:{},unknown:{},known:{},mixed:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
        let v: Vec<u64> = list_life::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_life=open_right:{},open_wrong:{},new_allocator:{},from_ring:{},finish_right:{},finish_wrong:{},no_list:{},allocator_kept:{},extra_record:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]);
        let v: Vec<u64> = list_close::SEEN.iter().map(|v| v.load(Relaxed)).collect();
        let builder = format!("{builder} own_close=equal:{},different:{},answered:{},left:{},no_list:{},records:{},uses:{},freed:{},errors:{}", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]);
        let _ = writeln!(text, " own_shared_barrier=equal:{},different:{},answered:{},left:{},merged:{},appended:{} {builder}", s[0], s[1], s[2], s[3], s[4], s[5]);
    }
}
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_: *mut c_void, reason: u32, _: *mut c_void) -> i32 { if reason == 1 { std::thread::spawn(serve); } 1 }
