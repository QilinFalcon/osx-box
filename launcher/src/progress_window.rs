//! A window for work that is done before the game has one: the game's splash, a bar, and how
//! long it still takes. Work of under a second shows nothing.
use objc2::rc::{Retained, autoreleasepool};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};
use splash_screen::{SplashScreen, picture, with_commas};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// In the game's folder.
pub const SPLASH: &str = "xbs_splash.png";
const TITLE: &str = "Step 1 of 2: converting the shaders. Only needed once.";
const WIDTH: f64 = 960.0;

const SHOWN_AFTER: Duration = Duration::from_secs(1);
const BETWEEN_LOOKS: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub all: usize,
}

impl Progress {
    /// From `12500 of 30824`.
    pub fn of(line: &str) -> Option<Self> {
        let (done, all) = line.split_once(" of ")?;
        let progress = Self { done: done.parse().ok()?, all: all.parse().ok()? };
        (progress.done <= progress.all && progress.all > 0).then_some(progress)
    }

    /// `since` is when the work began.
    pub fn in_words(self, since: Duration) -> String {
        let left = since.as_secs_f64() * (self.all - self.done) as f64 / self.done.max(1) as f64;
        let left = match left {
            left if left < 60.0 => "less than a minute left".to_owned(),
            left => format!("about {} min left", (left / 60.0).ceil()),
        };
        format!("{} of {}  ·  {left}", with_commas(self.done), with_commas(self.all))
    }
}

struct Window {
    app: Retained<NSApplication>,
    window: Retained<NSWindow>,
    splash: SplashScreen,
}

impl Window {
    fn open(main: MainThreadMarker, game: &Path, icon: Option<&Path>) -> Self {
        let app = NSApplication::sharedApplication(main);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        if let Some(icon) = icon.and_then(picture) {
            // SAFETY: there is a picture.
            unsafe { app.setApplicationIconImage(Some(&icon)) };
        }
        app.finishLaunching();
        let size = NSSize::new(WIDTH, splash_screen::height_for(WIDTH));
        // SAFETY: a window that is not released by its closing, as AppKit's own reference counts ask.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(main),
                NSRect::new(NSPoint::ZERO, size),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&NSString::from_str("Grand Theft Auto VI"));
        let splash = SplashScreen::new(main, size, Some(&game.join(SPLASH)), TITLE);
        window.setContentView(Some(&splash.view));
        window.center();
        window.makeKeyAndOrderFront(None);
        app.activate();
        Self { app, window, splash }
    }

    fn show(&self, progress: Progress, since: Duration) {
        self.splash.show(progress.done, progress.all, &progress.in_words(since));
    }

    /// What the user does with the window, for a moment.
    fn answer(&self) {
        let until = NSDate::dateWithTimeIntervalSinceNow(BETWEEN_LOOKS);
        // SAFETY: AppKit's own constant.
        let mode = unsafe { NSDefaultRunLoopMode };
        while let Some(event) = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) {
            self.app.sendEvent(&event);
        }
    }

    /// The game's process is the one in the Dock from here on.
    fn close(self) {
        self.window.close();
        self.app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        self.answer();
    }
}

/// Shows what comes from `progress` until its sender is gone. On the main thread.
pub fn show_until_the_end(progress: &Receiver<Progress>, game: &Path, icon: Option<&Path>) {
    let Some(main) = MainThreadMarker::new() else { return };
    let begin = Instant::now();
    let mut last = None;
    loop {
        match progress.recv_timeout(SHOWN_AFTER.saturating_sub(begin.elapsed())) {
            Ok(progress) => last = Some(progress),
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => break,
        }
    }
    let window = autoreleasepool(|_| Window::open(main, game, icon));
    loop {
        if let Some(progress) = last.take() {
            window.show(progress, begin.elapsed());
        }
        autoreleasepool(|_| window.answer());
        loop {
            match progress.try_recv() {
                Ok(progress) => last = Some(progress),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return window.close(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_progress_or_something_else() {
        assert_eq!(Progress::of("12500 of 30824"), Some(Progress { done: 12_500, all: 30_824 }));
        for other in ["23310 parts: 0 were there", "9 of 8", "0 of 0", "one of two", ""] {
            assert_eq!(Progress::of(other), None, "{other}");
        }
    }

    #[test]
    fn the_time_left_follows_from_what_was_done() {
        let words = |done, seconds| Progress { done, all: 30_824 }.in_words(Duration::from_secs(seconds));
        assert_eq!(words(7_706, 60), "7,706 of 30,824  ·  about 3 min left");
        assert_eq!(words(30_000, 200), "30,000 of 30,824  ·  less than a minute left");
    }
}
