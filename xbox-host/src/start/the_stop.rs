//! What is known at the moment the program stops or faults: where, the registers and what
//! they point at, who called, and the calls before it. In the addresses of the game's image,
//! as a disassembler shows them.
use super::image_of_the_game;
use crate::calls;
use std::fmt::Write;
use std::io::Write as _;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, ReadProcessMemory, RtlLookupFunctionEntry, RtlVirtualUnwind,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameA;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, GetThreadDescription, OpenThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn RtlIsEcCode(at: u64) -> u8;
}

/// A thread's number and the name it was given.
fn named(thread: HANDLE, number: u32) -> String {
    let mut name = std::ptr::null_mut();
    // SAFETY: Windows makes the name and leaves it to us; it ends with a zero.
    unsafe {
        if GetThreadDescription(thread, &mut name) < 0 || name.is_null() {
            return format!("{number:04x}, without a name");
        }
        let count = (0..).take_while(|place| *name.add(*place) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, count));
        LocalFree(name.cast());
        format!("{number:04x}, \"{text}\"")
    }
}

const MOST_FRAMES: usize = 96;
const STACK_WORDS: usize = 2048;

/// `COUNT` bytes at an address that may be none.
pub fn bytes_at<const COUNT: usize>(at: u64) -> Option<[u8; COUNT]> {
    let mut bytes = [0; COUNT];
    let mut read = 0;
    // SAFETY: Windows reads and says where it cannot.
    let is_read = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_mut_ptr().cast(), COUNT, &mut read) };
    (is_read != 0 && read == COUNT).then_some(bytes)
}

pub fn word_at(at: u64) -> Option<u64> {
    bytes_at(at).map(u64::from_le_bytes)
}

/// Text that `at` points to, of either width. What could be a key of the user's is left out.
fn text_at(at: u64) -> Option<String> {
    // Near the end of a page less can be read.
    let bytes = bytes_at::<160>(at).map(|bytes| bytes.to_vec()).or_else(|| bytes_at::<16>(at).map(|bytes| bytes.to_vec()))?;
    let is_plain = |byte: &u8| (0x20..0x7f).contains(byte);
    let narrow: Vec<u8> = bytes.iter().copied().take_while(is_plain).collect();
    let wide: Vec<u8> = bytes.chunks_exact(2).take_while(|pair| pair[1] == 0 && is_plain(&pair[0])).map(|pair| pair[0]).collect();
    let text = String::from_utf8(if wide.len() > narrow.len() { wide } else { narrow }).ok()?;
    let is_private = ["token", "auth", "backtrace.io", "xboxlive"].iter().any(|word| text.to_ascii_lowercase().contains(word));
    (text.len() >= 4 && !is_private).then_some(text)
}

fn size_of_the_game() -> u64 {
    // SAFETY: the headers of the loaded image.
    unsafe { (*super::headers(image_of_the_game())).OptionalHeader.SizeOfImage.into() }
}

fn is_the_games(at: u64) -> bool {
    at.checked_sub(image_of_the_game() as u64).is_some_and(|offset| offset < size_of_the_game())
}

/// The memory that `at` lies in. An address that a damaged pointer led to can be anything:
/// Windows' tables may only be asked about one where there is memory, as they read without
/// looking.
fn memory_of(at: u64) -> Option<MEMORY_BASIC_INFORMATION> {
    let mut region = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: Windows answers for any address, 0 for one that cannot be.
    let is_told = unsafe { VirtualQuery(at as *const _, &mut region, size_of_val(&region)) } != 0;
    (is_told && region.State == MEM_COMMIT).then_some(region)
}

/// The start of the module that `at` lies in.
fn module_of(at: u64) -> Option<u64> {
    memory_of(at).filter(|region| region.Type == MEM_IMAGE).map(|region| region.AllocationBase as u64)
}

/// `at` as the game's own address, or the module it lies in with the distance from its start.
fn place(at: u64) -> String {
    if is_the_games(at) {
        return format!("{at:x}");
    }
    let Some(base) = module_of(at) else { return format!("{at:x} (no module)") };
    let mut name = [0; 260];
    // SAFETY: a module, and the room for its name.
    let count = unsafe { GetModuleFileNameA(base as *mut _, name.as_mut_ptr(), name.len() as u32) };
    let name = String::from_utf8_lossy(&name[..count as usize]);
    match name.rsplit('\\').next() {
        Some(module) if !module.is_empty() => format!("{module}+{:x}", at - base),
        _ => format!("{at:x}, module {base:x} without a name"),
    }
}

/// Whether the game's instruction in front of `at` is a call.
fn is_behind_a_call(at: u64) -> bool {
    is_the_games(at)
        && bytes_at::<7>(at - 7).is_some_and(|code| {
            let is_indirect = |distance: usize| code[7 - distance] == 0xff && code[8 - distance] >> 3 & 7 == 2;
            code[2] == 0xe8 || [2, 3, 6, 7].into_iter().any(is_indirect)
        })
}

/// The callers by the tables of the image.
fn callers(context: &CONTEXT) -> String {
    #[repr(align(16))]
    struct Aligned(CONTEXT);
    let mut frame = Aligned(*context);
    let mut text = String::new();
    for _ in 0..MOST_FRAMES {
        let at = frame.0.Rip;
        let _ = writeln!(text, "  {}  stack {:x}", place(at), frame.0.Rsp);
        let Some(back) = word_at(frame.0.Rsp) else { break };
        if memory_of(at).is_none() {
            // Nothing is known of such code: as if it was called and had done nothing yet.
            frame.0.Rip = back;
            frame.0.Rsp += 8;
            continue;
        }
        let (mut base, mut data, mut establisher) = (0, std::ptr::null_mut(), 0);
        // Code of ARM64EC keeps the way back of a function without a frame in a register, which
        // Windows puts in this place of the record (`ARM64EC_NT_CONTEXT::Lr`).
        // SAFETY: a lookup of the address; the record has these words, whatever they hold.
        let (is_arm, link) = unsafe { (RtlIsEcCode(at) != 0, frame.0.Anonymous.FltSave.FloatRegisters[0].Low) };
        // SAFETY: the tables of loaded modules and the context of this thread's own stack,
        // which can be read, as was seen.
        unsafe {
            let entry = RtlLookupFunctionEntry(at, &mut base, std::ptr::null_mut());
            if entry.is_null() && is_arm {
                if link == at {
                    break;
                }
                frame.0.Rip = link;
            } else if entry.is_null() {
                frame.0.Rip = back;
                frame.0.Rsp += 8;
            } else {
                RtlVirtualUnwind(0, base, at, entry, &mut frame.0, &mut data, &mut establisher, std::ptr::null_mut());
            }
        }
        if frame.0.Rip == 0 {
            break;
        }
    }
    text
}

/// Every word on the stack that may be a way back into the game: the callers also where the
/// tables lead nowhere, among some that are left from calls before.
fn ways_back(stack: u64) -> String {
    let words = (0..STACK_WORDS as u64).map_while(|word| Some((word * 8, word_at(stack + word * 8)?)));
    words
        .filter(|(_, word)| is_behind_a_call(*word))
        .fold(String::new(), |text, (offset, word)| text + &format!("  +{offset:x}: {word:x}\n"))
}

fn registers(context: &CONTEXT) -> [(&'static str, u64); 16] {
    [
        ("rax", context.Rax),
        ("rbx", context.Rbx),
        ("rcx", context.Rcx),
        ("rdx", context.Rdx),
        ("rsi", context.Rsi),
        ("rdi", context.Rdi),
        ("rbp", context.Rbp),
        ("rsp", context.Rsp),
        ("r8", context.R8),
        ("r9", context.R9),
        ("r10", context.R10),
        ("r11", context.R11),
        ("r12", context.R12),
        ("r13", context.R13),
        ("r14", context.R14),
        ("r15", context.R15),
    ]
}

fn values(context: &CONTEXT) -> String {
    let mut text = format!("  rip {:016x}  flags {:x}\n", context.Rip, context.EFlags);
    for (name, value) in registers(context) {
        let _ = writeln!(text, "  {name:<3} {value:016x}");
    }
    // SAFETY: these words of the record are always there, whatever they hold.
    let vectors = unsafe { context.Anonymous.FltSave.XmmRegisters };
    for (number, vector) in vectors.iter().enumerate() {
        let _ = writeln!(text, "  xmm{number:<2} {:016x} {:016x}", vector.High, vector.Low);
    }
    text
}

/// The words from `at` on, four in a line, as far as they can be read.
fn words(at: u64, count: u64) -> String {
    let words: Vec<String> = (0..count).map_while(|word| Some(format!("{:x}", word_at(at.checked_add(word * 8)?)?))).collect();
    let lines = words.chunks(4).enumerate();
    lines.fold(String::new(), |text, (line, words)| text + &format!("    +{:<3x} {}\n", line * 32, words.join(" ")))
}

fn what_registers_point_to(context: &CONTEXT) -> String {
    const WORDS_OF_A_THING: u64 = 32;
    let mut text = String::new();
    for (name, value) in registers(context) {
        if let Some(said) = text_at(value) {
            let _ = writeln!(text, "  {name} \"{said}\"");
        } else if module_of(value).is_some() {
            let _ = writeln!(text, "  {name} {}", place(value));
        } else if word_at(value).is_some() {
            let _ = write!(text, "  {name}\n{}", words(value, WORDS_OF_A_THING));
        }
    }
    text
}

/// What the host last did to the memory a register points to, and to what the first words there point to: a
/// fault in the game's data is often two steps from a register (a table's entry, then the thing itself).
fn what_was_done_to_the_memory(context: &CONTEXT) -> String {
    const WORDS_FOLLOWED: u64 = 6;
    let done_at = |at: u64| crate::memory::history::of(crate::memory::Bytes { at, count: 8 });
    let mut text = String::new();
    for (name, value) in registers(context) {
        if module_of(value).is_some() || word_at(value).is_none() {
            continue;
        }
        let here = done_at(value);
        if !here.is_empty() {
            let _ = write!(text, "  {name} {value:x}\n{here}");
        }
        for offset in (0..WORDS_FOLLOWED).map(|word| word * 8) {
            let Some(pointed) = word_at(value + offset).filter(|pointed| module_of(*pointed).is_none() && word_at(*pointed).is_some()) else {
                continue;
            };
            let there = done_at(pointed);
            if !there.is_empty() {
                let _ = write!(text, "  {name}+{offset:x} -> {pointed:x}\n{there}");
            }
        }
    }
    text
}

/// Also what lies in front: a function that has just returned took its way back from there.
fn the_stack(stack: u64) -> String {
    const IN_FRONT: u64 = 0x80;
    const WORD_COUNT: u64 = 0x80;
    format!("  from {IN_FRONT:x} bytes in front\n{}", words(stack.saturating_sub(IN_FRONT), WORD_COUNT))
}

/// Text that lies on the stack or that a word there points to.
fn texts(stack: u64) -> String {
    let words = (0..256_u64).map_while(|word| Some((word * 8, word_at(stack + word * 8)?)));
    words.fold(String::new(), |mut text, (offset, word)| {
        if let Some(said) = text_at(word) {
            let _ = writeln!(text, "  +{offset:x} -> \"{said}\"");
        } else if let Some(said) = text_at(stack + offset).filter(|said| said.len() >= 8) {
            let _ = writeln!(text, "  +{offset:x}: \"{said}\"");
        }
        text
    })
}

/// Written part by part, each in the file before the next is asked for, the surest first: should
/// one fault again, only the rest is missing.
fn write(file: &Path, parts: &[&dyn Fn() -> String]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(file)?;
    parts.iter().try_for_each(|part| file.write_all(part().as_bytes()))
}

fn calls_before(thread: u32) -> String {
    let (own, all) = (calls::edge::told(150, Some(thread)), calls::edge::told(300, None));
    format!("\nthe last calls of this thread, {thread:04x}\n{own}\nthe last calls of all\n{all}")
}

/// A stop of this thread, with all that Windows knows of it.
pub fn write_with_registers(file: &Path, what: &str, context: &CONTEXT) -> std::io::Result<()> {
    // SAFETY: asks for this thread, twice.
    let (thread, number) = unsafe { (GetCurrentThread(), GetCurrentThreadId()) };
    write_of(file, what, context, thread, number)
}

/// Whether other threads may be stopped to see where they stand: only where the player asks (`HOST_STOP_THREADS`).
/// A thread stopped inside a call to Wine's server was twice seen never to go on (1 January 2027: a thread of the
/// pipelines on the M1 Max, and a thread of the game on the M6 right after the start screen, where `slow_frames`
/// stopped some eighty threads at each late frame of the loading): both stood in `wait_suspend`, stopped by nobody
/// any more. So what is only a look at a game that runs does not stop threads by itself.
pub fn may_stop_threads() -> bool {
    static MAY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    THE_GAME_IS_LOST.load(std::sync::atomic::Ordering::Relaxed) || *MAY.get_or_init(|| std::env::var_os("HOST_STOP_THREADS").is_some())
}

static THE_GAME_IS_LOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The game has faulted: nothing is lost any more by stopping its threads to see where they stand.
pub fn the_game_is_lost() {
    THE_GAME_IS_LOST.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Where the thread `number`, another one than this, stands now.
pub fn write_of_a_thread(file: &Path, what: &str, number: u32) -> std::io::Result<()> {
    if !may_stop_threads() {
        return Err(std::io::Error::other("threads are not stopped without HOST_STOP_THREADS"));
    }
    #[repr(align(16))]
    struct Aligned(CONTEXT);
    let mut context = Aligned(CONTEXT { ContextFlags: CONTEXT_FULL_AMD64, ..CONTEXT::default() });
    // SAFETY: the thread stands still only while its registers are read: it may hold a lock
    // that this one needs to go on.
    unsafe {
        let thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, number);
        if thread.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let is_read = SuspendThread(thread) != u32::MAX && {
            let is_read = GetThreadContext(thread, &mut context.0) != 0;
            ResumeThread(thread);
            is_read
        };
        let written = if is_read { write_of(file, what, &context.0, thread, number) } else { Err(std::io::Error::last_os_error()) };
        CloseHandle(thread);
        written
    }
}

/// Where the thread `number` stands and the calls of the game it is in, the innermost first; none
/// where it cannot be asked. Short, as many threads are asked while a frame waits.
pub fn short_stack(number: u32) -> Option<String> {
    const MOST_CALLS: usize = 14;
    const STACK_BYTES: usize = 4096;
    if !may_stop_threads() {
        return None;
    }
    #[repr(align(16))]
    struct Aligned(CONTEXT);
    let mut context = Aligned(CONTEXT { ContextFlags: CONTEXT_FULL_AMD64, ..CONTEXT::default() });
    // SAFETY: as in `write_of_a_thread`.
    let is_read = unsafe {
        let thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, number);
        if thread.is_null() {
            return None;
        }
        let is_read = SuspendThread(thread) != u32::MAX && {
            let is_read = GetThreadContext(thread, &mut context.0) != 0;
            ResumeThread(thread);
            is_read
        };
        CloseHandle(thread);
        is_read
    };
    is_read.then(|| {
        let stack = bytes_at::<STACK_BYTES>(context.0.Rsp).unwrap_or([0; STACK_BYTES]);
        let words = stack.as_chunks().0.iter().map(|word| u64::from_le_bytes(*word));
        let calls: Vec<String> = words.filter(|word| is_behind_a_call(*word)).take(MOST_CALLS).map(|word| format!("{word:x}")).collect();
        format!("  {} < {}\n", place(context.0.Rip), calls.join(" < "))
    })
}

fn write_of(file: &Path, what: &str, context: &CONTEXT, thread: HANDLE, number: u32) -> std::io::Result<()> {
    write(
        file,
        &[
            &|| format!("{what}\nthread {number:04x}\n\nregisters\n{}", values(context)),
            &|| format!("\nin {}, thread {}\n", place(context.Rip), named(thread, number)),
            &|| format!("\nthe stack\n{}", the_stack(context.Rsp)),
            &|| format!("\nwhat the registers point to\n{}", what_registers_point_to(context)),
            &|| format!("\nways back on the stack\n{}", ways_back(context.Rsp)),
            &|| format!("\ntext on the stack\n{}", texts(context.Rsp)),
            &|| calls_before(number),
            &|| format!("\ncallers\n{}", callers(context)),
            &|| format!("\nwhat was last done to the memory the registers lead to\n{}", what_was_done_to_the_memory(context)),
        ],
    )
}

/// The game ends itself by a call.
pub fn write_of_a_call(file: &Path, what: &str) -> std::io::Result<()> {
    let here = 0_u64;
    let stack = (&raw const here).addr() as u64;
    write(
        file,
        &[
            &|| format!("{what}\n\nways back on the stack\n{}", ways_back(stack)),
            &|| format!("\ntext on the stack\n{}", texts(stack)),
            // SAFETY: asks for a number.
            &|| calls_before(unsafe { GetCurrentThreadId() }),
        ],
    )
}
