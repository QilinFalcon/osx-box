//! The way into the host's macOS half (`native/`): Wine loads it with `host.dll`, by its name.
use host_native::Entry;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::w;

type CallIntoNativeCode = unsafe extern "system" fn(handle: u64, entry: u32, words: *mut c_void) -> i32;
type QueryVirtualMemory = unsafe extern "system" fn(isize, *const c_void, u32, *mut u64, usize, *mut usize) -> i32;

/// `MemoryWineLoadUnixLib` of Wine's `winternl.h`: the module's native half, loaded if need be.
const LOAD_THE_NATIVE_HALF: u32 = 1000;

struct NativeHalf {
    call: CallIntoNativeCode,
    handle: u64,
}

static NATIVE_HALF: OnceLock<Option<NativeHalf>> = OnceLock::new();

fn load() -> Option<NativeHalf> {
    // SAFETY: names that end; the three words have the types of Wine's `winternl.h` and
    // `unixlib.h`, and the module is this one, which stays loaded.
    unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll"));
        let query: QueryVirtualMemory = std::mem::transmute(GetProcAddress(ntdll, c"NtQueryVirtualMemory".as_ptr().cast())?);
        let call = GetProcAddress(ntdll, c"__wine_unix_call_dispatcher".as_ptr().cast())?;
        let call = (call as *const Option<CallIntoNativeCode>).read()?;
        let this_module = GetModuleHandleW(w!("host.dll"));
        let mut handle = 0;
        let status = query(GetCurrentProcess() as isize, this_module, LOAD_THE_NATIVE_HALF, &mut handle, 8, std::ptr::null_mut());
        (status == 0).then_some(NativeHalf { call, handle })
    }
}

/// Whether the entry ran and said it went well.
///
/// # Safety
/// `Words` is the type of the words of `entry`, and what they name is as the entry asks.
pub unsafe fn enter<Words>(entry: Entry, words: &mut Words) -> bool {
    let Some(native) = NATIVE_HALF.get_or_init(load) else {
        return false;
    };
    // SAFETY: as the caller says.
    unsafe { (native.call)(native.handle, entry as u32, std::ptr::from_mut(words).cast()) == 0 }
}
