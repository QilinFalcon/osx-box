//! What the game does with files past DirectStorage, by Windows' own functions. Windows
//! answers; the host writes down which files are not there, and fills the holes of the game's
//! own files (`game_file`).
use super::game_file::GameFile;
use crate::refusals::{NOT_THERE, refuse};
use crate::settings;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::File;
use std::os::windows::io::BorrowedHandle;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use windows_core::PCWSTR;
use windows_sys::Win32::Foundation::{ERROR_READ_FAULT, FALSE, GetLastError, HANDLE, INVALID_HANDLE_VALUE, SetLastError};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_CURRENT, GetFileAttributesExW, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, ReadFile, SetFilePointerEx,
};
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::core::BOOL;

/// The open files with a light pack, by the game's handle. A handle that Windows gives again
/// takes the place of the one before it.
static WITH_A_LIGHT_PACK: Mutex<Option<HashMap<usize, Arc<GameFile>>>> = Mutex::new(None);

/// # Safety
/// `path` ends with a zero.
unsafe fn text(path: *const u16) -> PathBuf {
    // SAFETY: as the caller says.
    unsafe { PCWSTR(path).to_hstring() }.to_os_string().into()
}

/// Windows' reason stays what the game reads next.
///
/// # Safety
/// `path` ends with a zero.
unsafe fn not_there(function: &'static str, path: *const u16) {
    // SAFETY: as the caller says.
    unsafe {
        let why = GetLastError();
        NOT_THERE.count(function, format_args!("{} (error {why})", text(path).display()));
        SetLastError(why);
    }
}

/// # Safety
/// `handle` is an open file's.
unsafe fn remember(handle: HANDLE, path: PathBuf) {
    let packs = settings::light_packs();
    // SAFETY: as the caller says; the copy of the handle is a file of its own.
    let copy = unsafe { BorrowedHandle::borrow_raw(handle) }.try_clone_to_owned().map(File::from);
    let file = copy.and_then(|file| GameFile::of(file, &path, packs.as_deref()));
    let mut known = WITH_A_LIGHT_PACK.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    match file {
        Ok(file) if file.has_a_light_pack() => _ = known.insert(handle.addr(), Arc::new(file)),
        Ok(_) => _ = known.remove(&handle.addr()),
        Err(why) => {
            known.remove(&handle.addr());
            refuse("the light pack of a file", format_args!("{}: {why}", path.display()));
        }
    }
}

/// # Safety
/// As Windows' function of the name; so all below.
pub unsafe extern "system" fn create_file(
    path: *const u16,
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    how: u32,
    flags: u32,
    template: HANDLE,
) -> HANDLE {
    // SAFETY: the game's call, handed on.
    unsafe {
        let handle = CreateFileW(path, access, share, security, how, flags, template);
        if handle == INVALID_HANDLE_VALUE {
            not_there("CreateFile", path);
        } else {
            let after = GetLastError();
            remember(handle, text(path));
            SetLastError(after);
        }
        handle
    }
}

pub unsafe extern "system" fn read_file(handle: HANDLE, bytes: *mut u8, count: u32, read: *mut u32, place: *mut OVERLAPPED) -> BOOL {
    let known = WITH_A_LIGHT_PACK.lock().unwrap_or_else(PoisonError::into_inner);
    let file = known.as_ref().and_then(|known| known.get(&handle.addr()).cloned());
    drop(known);
    // SAFETY: the game's call, handed on; the game opens no file for reads that end later.
    unsafe {
        let Some(file) = file else { return ReadFile(handle, bytes, count, read, place) };
        let mut offset = 0;
        if let Some(place) = place.as_ref() {
            let place = place.Anonymous.Anonymous;
            offset = i64::from(place.OffsetHigh) << 32 | i64::from(place.Offset);
        } else {
            SetFilePointerEx(handle, 0, &mut offset, FILE_CURRENT);
        }
        let mut read_count = 0;
        let done = ReadFile(handle, bytes, count, &mut read_count, place);
        if let Some(read) = read.as_mut() {
            *read = read_count;
        }
        if done == FALSE {
            return done;
        }
        if let Err(why) = file.fill(std::slice::from_raw_parts_mut(bytes, read_count as usize), offset as u64) {
            refuse("a read over a hole", format_args!("{}: {why}", file.name()));
            SetLastError(ERROR_READ_FAULT);
            return FALSE;
        }
        done
    }
}

pub unsafe extern "system" fn file_attributes(path: *const u16) -> u32 {
    // SAFETY: the game's call, handed on.
    unsafe {
        let attributes = GetFileAttributesW(path);
        if attributes == INVALID_FILE_ATTRIBUTES {
            not_there("GetFileAttributes", path);
        }
        attributes
    }
}

pub unsafe extern "system" fn more_file_attributes(path: *const u16, level: i32, out: *mut c_void) -> BOOL {
    // SAFETY: the game's call, handed on.
    unsafe {
        let done = GetFileAttributesExW(path, level, out);
        if done == FALSE {
            not_there("GetFileAttributesEx", path);
        }
        done
    }
}

/// The game's imports these stand in for.
pub const STAND_INS: [(&str, *const c_void); 4] = [
    ("CreateFileW", create_file as *const c_void),
    ("ReadFile", read_file as *const c_void),
    ("GetFileAttributesW", file_attributes as *const c_void),
    ("GetFileAttributesExW", more_file_attributes as *const c_void),
];
