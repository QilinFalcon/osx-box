//! What a run leaves behind in the host's own folder for whoever looks into it:
//!
//! - `refusals.txt`, `files_not_there.txt`, `calls.txt` (the last calls and how often each
//!   function was called), `input.txt` (what the controller did and how often the game took
//!   it), again every few seconds and once more at the end;
//! - `used_without_pages.txt`, at the end (`memory::edge`);
//! - `pool_use.txt`, a picture of the physical pages in use every few seconds, where `HOST_POOL_USE` is set;
//! - `stops/`, a file for each place in the program where a fault was first seen, for the call
//!   by which the game ended itself, and for each function that a thread did not come back from
//!   for five seconds, with the stack of that thread (`the_stop`).
//!
//! The program handles its faults itself; nothing is changed here.
use super::the_stop;
use crate::calls::open::OpenCalls;
use crate::{calls, refusals};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_BREAKPOINT, EXCEPTION_ILLEGAL_INSTRUCTION};
use windows_sys::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

const MOST_PLACES: usize = 32;
static PLACES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static FOLDER: OnceLock<PathBuf> = OnceLock::new();
/// Its number, once the window has heard a message.
pub static THREAD_OF_THE_WINDOW: AtomicU32 = AtomicU32::new(0);

fn stops(folder: &Path) -> PathBuf {
    folder.join("stops")
}

/// True once for each place, for the first of them. A thread that faults while it holds the
/// lock must not wait for itself.
fn is_new(place: usize) -> bool {
    let Ok(mut places) = PLACES.try_lock() else { return false };
    let is_new = places.len() < MOST_PLACES && !places.contains(&place);
    if is_new {
        places.push(place);
    }
    is_new
}

unsafe extern "system" fn see_a_fault(fault: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows hands the records of the fault, which stand during the call.
    let (record, context) = unsafe { (&*(*fault).ExceptionRecord, &*(*fault).ContextRecord) };
    let name = match record.ExceptionCode {
        EXCEPTION_ACCESS_VIOLATION => "memory it may not use",
        EXCEPTION_BREAKPOINT => "a stop the program put there",
        EXCEPTION_ILLEGAL_INSTRUCTION => "no instruction",
        _ => return EXCEPTION_CONTINUE_SEARCH,
    };
    let at = record.ExceptionAddress.addr();
    if is_new(at)
        && let Some(folder) = FOLDER.get()
    {
        let [kind, address, ..] = record.ExceptionInformation;
        let what = format!("a fault at {at:#x} ({name}, {kind} {address:#x})");
        eprintln!("host: {what}");
        if let Err(why) = the_stop::write_with_registers(&stops(folder).join(format!("{at:x}.txt")), &what, context) {
            eprintln!("host: its record cannot be written: {why}");
        }
        the_stop::the_game_is_lost();
        #[cfg(not(feature = "without-the-layer"))]
        let _ = std::fs::write(stops(folder).join(format!("{at:x} all threads.txt")), super::movies::now_waited_for());
        const A_WRITE: usize = 1;
        if (kind, address) == (A_WRITE, 0) {
            the_game_stopped_itself();
        } else if record.ExceptionCode == EXCEPTION_ACCESS_VIOLATION {
            where_the_other_threads_stand(&stops(folder).join(format!("{at:x} threads.txt")));
        }
        write_down_the_end();
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// A fault in the game's data is often the doing of another thread, which took away what this one read: where
/// each of the game's other threads stands at that moment, with the calls it is in.
fn where_the_other_threads_stand(file: &Path) {
    // SAFETY: asks for a number.
    let this = unsafe { GetCurrentThreadId() };
    let first = (THREAD_OF_THE_WINDOW.load(Ordering::Relaxed), "the first".to_string());
    let others = std::iter::once(first).chain(graphics_layer::live::threads_of_the_game::known()).filter(|(number, _)| *number != 0 && *number != this);
    let text: String = others.filter_map(|(number, name)| Some(format!("{name} {number:04x}\n{}", the_stop::short_stack(number)?))).collect();
    if let Err(why) = std::fs::write(file, text) {
        eprintln!("host: where the other threads stand cannot be written: {why}");
    }
}

/// The game writes to address 0 where it gives up, also on a thread that only looks after the
/// others and finds one standing still. What that one did is the question then.
fn the_game_stopped_itself() {
    let window = THREAD_OF_THE_WINDOW.load(Ordering::Relaxed);
    // SAFETY: asks for a number.
    if window != 0 && window != unsafe { GetCurrentThreadId() } {
        write_of_a_thread("the thread of the window", "the thread of the game's window, when another one stopped the game", window);
    }
}

fn write_of_a_thread(name: &str, what: &str, thread: u32) {
    let Some(folder) = FOLDER.get() else { return };
    eprintln!("host: {what}");
    if let Err(why) = the_stop::write_of_a_thread(&stops(folder).join(format!("{name}.txt")), what, thread) {
        eprintln!("host: its record cannot be written: {why}");
    }
}

/// Looks for calls that do not come back, as long as the process lives.
fn look_for_hanging_calls() {
    let (mut open, mut told) = (OpenCalls::default(), BTreeSet::new());
    loop {
        std::thread::sleep(Duration::from_millis(500));
        for (call, function) in calls::edge::too_long(&mut open) {
            if told.len() < MOST_PLACES && told.insert(call.function) {
                let given = call.given.map(|word| format!("{word:x}")).join(", ");
                let what = format!("call {}, {function}({given}) from {:x}, was not seen to come back for 5 s", call.number, call.from);
                let name = function.replace(|letter: char| !letter.is_ascii_alphanumeric(), "_");
                write_of_a_thread(&format!("not back from {name}"), &what, call.thread);
            }
        }
    }
}

/// The game ends itself by the function `name`.
pub fn the_game_ends(name: &str, code: u32) {
    the_run_ends(name, &format!("the game ends itself: {name}({code:#x})"));
}

/// The record of an end that is no fault, in a file called `name`.
pub fn the_run_ends(name: &str, what: &str) {
    let Some(folder) = FOLDER.get() else { return };
    eprintln!("host: {what}");
    super::prompts::say_if_never_seen();
    if let Err(why) = the_stop::write_of_a_call(&stops(folder).join(format!("{name}.txt")), what) {
        eprintln!("host: its record cannot be written: {why}");
    }
    write_down_the_end();
}

/// What takes too long for every few seconds.
pub fn write_down_the_end() {
    if let Some(folder) = FOLDER.get() {
        let _ = std::fs::write(folder.join("used_without_pages.txt"), crate::memory::edge::used_without_pages());
    }
    write_down();
}

/// Every few seconds, and once more when the run ends.
pub fn write_down() {
    // One at a time; at the end of the process a thread that is gone may have held the lock.
    static WRITTEN: Mutex<()> = Mutex::new(());
    let (Ok(_one), Some(folder)) = (WRITTEN.try_lock(), FOLDER.get()) else { return };
    if std::env::var_os("HOST_POOL_USE").is_some() {
        use std::io::Write;
        let lines = crate::memory::edge::pool_use();
        if let (false, Ok(mut file)) = (lines.is_empty(), std::fs::File::options().create(true).append(true).open(folder.join("pool_use.txt"))) {
            let _ = writeln!(file, "{}\n{lines}", super::pool_size::the_pager_says());
        }
        // Reads the whole pool: every twentieth time only. The game is closed from outside, so nothing is written at its end.
        static TIMES: AtomicU32 = AtomicU32::new(0);
        if TIMES.fetch_add(1, Ordering::Relaxed) % 20 == 19 {
            let _ = std::fs::write(folder.join("pool_written.txt"), crate::memory::edge::pool_written());
            if std::env::var_os("HOST_COMMITS_WRITTEN").is_some() {
                let _ = std::fs::write(folder.join("commits_written.txt"), crate::memory::edge::commits_written());
            }
        }
    }
    let calls = format!("{}\n{}", calls::edge::counted(), calls::edge::told(calls::CALL_COUNT, None));
    for (name, report) in [
        ("refusals", refusals::report()),
        ("files_not_there", refusals::NOT_THERE.report()),
        ("calls", calls),
        ("sound", crate::audio::speech_edge::report() + &crate::audio::sound_thread::report()),
        ("made_in_a_draw", crate::shader_conversion::edge::report()),
        ("input", crate::input::watching::report()),
    ] {
        // What cannot be written now is written the next time.
        let _ = std::fs::write(folder.join(name).with_extension("txt"), report);
    }
}

/// `folder` is the host's own. Records of the run before go.
pub fn keep(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(stops(folder))?;
    for old in std::fs::read_dir(stops(folder))? {
        std::fs::remove_file(old?.path())?;
    }
    let _ = FOLDER.set(folder.to_path_buf());
    const LAST: u32 = 0;
    // SAFETY: the handler has the signature Windows asks for and stands as long as the process.
    unsafe { AddVectoredExceptionHandler(LAST, Some(see_a_fault)) };
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(3));
            write_down();
        }
    });
    std::thread::spawn(look_for_hanging_calls);
    Ok(())
}
