//! The ends of a run, and the messages of the game's window. The console ends a game from outside, so the game has no way out of its
//! own: it leaves every message of its window to Windows, which takes the window away and
//! lets the game run on. The host ends the process there. Where the game gives up it ends
//! itself; that is written down first.
use super::what_happened;
use crate::input::messages::is_kept_from_windows;
use std::ffi::c_void;
use std::sync::atomic::Ordering;
use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcA, SetWindowTextW, WM_DESTROY, WM_SHOWWINDOW};
use windows_sys::core::{BOOL, w};

/// Not `ExitProcess`: it would run the end of every library while the game's threads stop
/// wherever they are. What the host keeps on the disk is whole at any moment.
fn end(code: u32) -> ! {
    // SAFETY: the process's own handle.
    unsafe { TerminateProcess(GetCurrentProcess(), code) };
    std::process::abort()
}

pub fn the_host_gives_up(why: &str) -> ! {
    what_happened::the_run_ends("the host gives up", &format!("the host gives up: {why}"));
    end(4)
}

/// The game's name and the console it takes itself to be on, so the window says which one runs.
fn name_of_the_window() -> *const u16 {
    let small_sizes = std::env::var("HOST_BUDGETS").is_ok_and(|said| said == "s");
    match (crate::settings::smaller_console(), small_sizes) {
        (true, _) => w!("Grand Theft Auto VI (Series S)"),
        (false, true) => w!("Grand Theft Auto VI (Series X, small memory)"),
        (false, false) => w!("Grand Theft Auto VI (Series X)"),
    }
}

/// # Safety
/// A window procedure, which Windows calls.
unsafe extern "system" fn answer(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        what_happened::write_down_the_end();
        eprintln!("host: the window was closed, the run ends");
        end(0);
    }
    if message == WM_SHOWWINDOW {
        // The game gives it a name of its developers, which nobody sees on the console.
        // SAFETY: the window this message is for, and a name that ends.
        unsafe { SetWindowTextW(window, name_of_the_window()) };
        // SAFETY: the entry reads no words.
        if !unsafe { crate::native::enter(host_native::Entry::GiveName, &mut ()) } {
            eprintln!("host: the Dock had no name for the game before its window");
        }
    }
    // SAFETY: asks for a number.
    what_happened::THREAD_OF_THE_WINDOW.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    // The keys of the menu of settings are its own: the game hears none of them.
    #[cfg(not(feature = "without-the-layer"))]
    if super::settings_menu::heard(message, first, second) {
        return 0;
    }
    crate::input::watching::hear(message, first, second);
    #[cfg(not(feature = "without-the-layer"))]
    if crate::input::messages::turns_the_panel(message, first, second) {
        super::with_the_layer::turn_the_panel();
    }
    if is_kept_from_windows(message, first) {
        return 0;
    }
    // SAFETY: as Windows called.
    unsafe { DefWindowProcA(window, message, first, second) }
}

/// The game ends no process but its own.
extern "system" fn terminate_process(_: HANDLE, code: u32) -> BOOL {
    what_happened::the_game_ends("TerminateProcess", code);
    end(code)
}

extern "system" fn exit(code: u32) {
    what_happened::the_game_ends("exit", code);
    end(code)
}

extern "system" fn exit_at_once(code: u32) {
    what_happened::the_game_ends("_exit", code);
    end(code)
}

extern "system" fn abort() {
    what_happened::the_game_ends("abort", 0);
    end(3)
}

extern "system" fn terminate() {
    what_happened::the_game_ends("terminate", 0);
    end(3)
}

extern "system" fn wrong_argument() {
    what_happened::the_game_ends("_invalid_parameter_noinfo_noreturn", 0);
    end(3)
}

pub const STAND_INS: [(&str, *const c_void); 7] = [
    ("DefWindowProcA", answer as *const c_void),
    ("TerminateProcess", terminate_process as *const c_void),
    ("exit", exit as *const c_void),
    ("_exit", exit_at_once as *const c_void),
    ("abort", abort as *const c_void),
    ("terminate", terminate as *const c_void),
    ("_invalid_parameter_noinfo_noreturn", wrong_argument as *const c_void),
];
