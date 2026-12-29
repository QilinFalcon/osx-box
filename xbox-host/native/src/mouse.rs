//! How far the mouse moves while the game has the pointer. The pointer then stands still and is
//! not seen, so there is no place on the screen to compare; macOS says how far each event went.
use super::{HoldPointer, TakeMovement};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventMask};
use objc2_core_graphics::{CGAssociateMouseAndMouseCursorPosition, CGDisplayHideCursor, CGDisplayShowCursor, CGError, CGMainDisplayID};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Mutex, Once, PoisonError};

static MOVED: Mutex<[f64; 2]> = Mutex::new([0.0; 2]);

fn take() -> [f64; 2] {
    std::mem::take(&mut *MOVED.lock().unwrap_or_else(PoisonError::into_inner))
}

fn add(event: NonNull<NSEvent>) -> *mut NSEvent {
    // SAFETY: AppKit's event, which stands while it is handed round.
    let moved = unsafe { event.as_ref() };
    let mut all = MOVED.lock().unwrap_or_else(PoisonError::into_inner);
    *all = [all[0] + moved.deltaX(), all[1] + moved.deltaY()];
    event.as_ptr()
}

/// AppKit shows its events on the main thread, which is Wine's own loop. The monitor stays as
/// long as the process.
pub fn listen() {
    let moves = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged | NSEventMask::RightMouseDragged | NSEventMask::OtherMouseDragged;
    // SAFETY: the block answers with the event it was given.
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(moves, &RcBlock::new(add)) };
    let _ = monitor.map(Retained::into_raw);
}

/// # Safety
/// `words` is a `HoldPointer`.
pub unsafe extern "C" fn hold_pointer(words: *mut c_void) -> i32 {
    static LISTENING: Once = Once::new();
    // SAFETY: as the caller says.
    let HoldPointer { is_held } = unsafe { words.cast::<HoldPointer>().read() };
    LISTENING.call_once(|| DispatchQueue::main().exec_async(listen));
    let done = CGAssociateMouseAndMouseCursorPosition(is_held == 0);
    if is_held == 0 {
        CGDisplayShowCursor(CGMainDisplayID())
    } else {
        CGDisplayHideCursor(CGMainDisplayID())
    };
    take();
    i32::from(done != CGError::Success)
}

/// # Safety
/// `words` is a `TakeMovement`.
pub unsafe extern "C" fn take_movement(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    unsafe { words.cast::<TakeMovement>().write(TakeMovement { points: take() }) };
    0
}
