//! The way into the macOS half for the tests, which run on macOS themselves.
use host_native::Entry;

/// As `enter` of `native.rs`.
///
/// # Safety
/// As there.
pub unsafe fn enter<Words>(entry: Entry, words: &mut Words) -> bool {
    // SAFETY: as the caller says.
    unsafe { host_native::__wine_unix_call_funcs[entry as usize](std::ptr::from_mut(words).cast()) == 0 }
}
