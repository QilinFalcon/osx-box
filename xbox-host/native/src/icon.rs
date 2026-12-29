//! The game's icon in the Dock, and with it its name. The game's file has none, and Wine takes it from there.
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSApplicationDidBecomeActiveNotification, NSImage, NSWindowDidChangeOcclusionStateNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue, NSString};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Once;

fn show(file: &str) {
    let Some(main) = MainThreadMarker::new() else { return };
    super::name::give();
    let icon = NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(file));
    if icon.is_some() {
        // SAFETY: there is a picture.
        unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(icon.as_deref()) };
    }
}

/// Wine sets its own, or none, as the process gets its first window and just before it becomes
/// the active one; so once behind each: when a window is seen, and when it is active.
///
/// # Safety
/// It reads no words.
pub unsafe extern "C" fn show_icon(_: *mut c_void) -> i32 {
    let Ok(file) = std::env::var("HOST_ICON") else { return 1 };
    // SAFETY: AppKit's own names.
    for name in unsafe { [NSWindowDidChangeOcclusionStateNotification, NSApplicationDidBecomeActiveNotification] } {
        let (file, once) = (file.clone(), Once::new());
        let behind = RcBlock::new(move |_: NonNull<NSNotification>| once.call_once(|| show(&file)));
        // SAFETY: the block runs on the main thread, which the queue is of.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &behind,
            )
        };
        // As long as the process.
        let _ = Retained::into_raw(observer);
    }
    0
}
