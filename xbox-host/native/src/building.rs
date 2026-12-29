//! The splash over the game's window while the pipelines are built for the first time.
use super::ShowBuilding;
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSWindow};
use splash_screen::{SplashScreen, with_commas};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;

const TITLE: &str = "Step 2 of 2: building the shaders for this Mac. Only needed once.";

thread_local! {
    /// On the main thread, as all of AppKit.
    static SPLASH: RefCell<Option<SplashScreen>> = const { RefCell::new(None) };
}

/// The largest one that is seen: Wine has small ones that are not.
fn window_of_the_game(main: MainThreadMarker) -> Option<Retained<NSWindow>> {
    let windows = NSApplication::sharedApplication(main).windows();
    windows.iter().filter(|window| window.isVisible()).max_by_key(|window| window.frame().size.width as u64)
}

fn over_the_game(main: MainThreadMarker) -> Option<SplashScreen> {
    let content = window_of_the_game(main)?.contentView()?;
    let picture = std::env::var_os("HOST_SPLASH").map(PathBuf::from);
    let splash = SplashScreen::new(main, content.bounds().size, picture.as_deref(), TITLE);
    content.addSubview(&splash.view);
    Some(splash)
}

fn show(ShowBuilding { built, all }: ShowBuilding) {
    let Some(main) = MainThreadMarker::new() else { return };
    SPLASH.with_borrow_mut(|splash| {
        if built >= all {
            if let Some(splash) = splash.take() {
                splash.view.removeFromSuperview();
            }
            return;
        }
        if splash.is_none() {
            *splash = over_the_game(main);
        }
        if let Some(splash) = splash {
            let [built, all] = [built, all].map(|count| count as usize);
            splash.show(built, all, &format!("{} of {}", with_commas(built), with_commas(all)));
        }
    });
}

/// # Safety
/// `words` is a `ShowBuilding`.
pub unsafe extern "C" fn show_building(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let words = unsafe { words.cast::<ShowBuilding>().read() };
    DispatchQueue::main().exec_async(move || show(words));
    0
}
