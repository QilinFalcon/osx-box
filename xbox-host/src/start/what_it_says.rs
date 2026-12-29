//! What the game says to a debugger, and the libraries and functions it looks for by name and
//! does not find.
use crate::refusals::NOT_THERE;
use std::ffi::{CStr, c_char, c_void};
use windows_core::PCWSTR;
use windows_sys::Win32::Foundation::{GetLastError, HANDLE, HMODULE, SetLastError};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExA, LoadLibraryExW, LoadLibraryW};

/// # Safety
/// `text` ends with a zero.
unsafe fn narrow(text: *const u8) -> String {
    // SAFETY: as the caller says.
    unsafe { CStr::from_ptr(text.cast::<c_char>()) }.to_string_lossy().into_owned()
}

fn not_there(function: &'static str, name: impl FnOnce() -> String) {
    // SAFETY: Windows' reason stays what the game reads next.
    unsafe {
        let why = GetLastError();
        NOT_THERE.count(function, format_args!("{} (error {why})", name()));
        SetLastError(why);
    }
}

/// # Safety
/// As Windows' function of the name; so all below.
unsafe extern "system" fn say(text: *const u8) {
    // SAFETY: the game's text ends with a zero.
    let text = unsafe { narrow(text) };
    // What could hold a key of the user's is not said.
    if !["token", "auth", "backtrace.io", "xboxlive"].iter().any(|word| text.to_ascii_lowercase().contains(word)) {
        eprintln!("game: {}", text.trim_end());
    }
}

unsafe extern "system" fn load_library(name: *const u16) -> HMODULE {
    // SAFETY: the game's call, handed on; so below.
    unsafe {
        let module = LoadLibraryW(name);
        if module.is_null() {
            not_there("LoadLibrary", || PCWSTR(name).to_hstring().to_string_lossy());
        }
        module
    }
}

unsafe extern "system" fn load_library_with(name: *const u16, file: HANDLE, flags: u32) -> HMODULE {
    // SAFETY: as above.
    unsafe {
        let module = LoadLibraryExW(name, file, flags);
        if module.is_null() {
            not_there("LoadLibrary", || PCWSTR(name).to_hstring().to_string_lossy());
        }
        module
    }
}

unsafe extern "system" fn load_library_by_narrow_name(name: *const u8, file: HANDLE, flags: u32) -> HMODULE {
    // SAFETY: as above.
    unsafe {
        let module = LoadLibraryExA(name, file, flags);
        if module.is_null() {
            not_there("LoadLibrary", || narrow(name));
        }
        module
    }
}

unsafe extern "system" fn find_function(module: HMODULE, name: *const u8) -> *const c_void {
    // SAFETY: as above; a name below 64 KiB is a number.
    unsafe {
        let function = GetProcAddress(module, name);
        if function.is_none() {
            not_there("GetProcAddress", || if name.addr() < 0x1_0000 { format!("#{}", name.addr()) } else { narrow(name) });
        }
        function.map_or(std::ptr::null(), |function| function as *const c_void)
    }
}

pub const STAND_INS: [(&str, *const c_void); 5] = [
    ("OutputDebugStringA", say as *const c_void),
    ("LoadLibraryW", load_library as *const c_void),
    ("LoadLibraryExW", load_library_with as *const c_void),
    ("LoadLibraryExA", load_library_by_narrow_name as *const c_void),
    ("GetProcAddress", find_function as *const c_void),
];
