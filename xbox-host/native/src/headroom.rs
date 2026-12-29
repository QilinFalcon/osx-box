//! How much brighter than the desktop's white the screen can show light. macOS gives more of it
//! the darker the player has set the screen, and takes it back when the screen gets warm.
use super::Headroom;
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use std::ffi::c_void;

/// Of the screen with the window that takes the keys. Asked before the first window too, when
/// Wine has not made its application object yet: so that one is not touched here.
fn headroom() -> Option<Headroom> {
    let screen = NSScreen::mainScreen(MainThreadMarker::new()?)?;
    Some(Headroom {
        now: screen.maximumExtendedDynamicRangeColorComponentValue(),
        most: screen.maximumPotentialExtendedDynamicRangeColorComponentValue(),
    })
}

/// # Safety
/// `words` is a `Headroom`.
pub unsafe extern "C" fn read_headroom(words: *mut c_void) -> i32 {
    let mut found = None;
    DispatchQueue::main().exec_sync(|| found = headroom());
    let Some(found) = found else { return 1 };
    // SAFETY: as the caller says.
    unsafe { words.cast::<Headroom>().write(found) };
    0
}
