//! Who touches which memory of the game's, and in which order: for two frames on request
//! (`uses of memory` beside the book), to `<book>.uses`. One line per dispatch with the
//! game's addresses in its arguments, per bottom level built with its vertices, and per list
//! handed in, as they come: a dispatch and a build are RECORDED at their line, and run in the
//! order in which their lists are handed in.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

const FRAMES: u32 = 2;

static ON: AtomicBool = AtomicBool::new(false);
static FRAMES_LEFT: AtomicU32 = AtomicU32::new(0);
static TEXT: Mutex<String> = Mutex::new(String::new());

pub(super) fn ask() {
    crate::live::memory_of_the_game::say_what_is_seen_twice(say);
    FRAMES_LEFT.store(FRAMES, Ordering::Relaxed);
    ON.store(true, Ordering::Relaxed);
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn say(line: std::fmt::Arguments<'_>) {
    let mut text = TEXT.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = writeln!(text, "{line}");
}

pub(super) fn a_frame_begins(frame: u64) {
    if !is_on() {
        return;
    }
    if FRAMES_LEFT.fetch_sub(1, Ordering::Relaxed) == 0 {
        ON.store(false, Ordering::Relaxed);
        let text = std::mem::take(&mut *TEXT.lock().unwrap_or_else(PoisonError::into_inner));
        if let Some(file) = super::file_beside_the_book("uses") {
            let _ = std::fs::write(file, text);
        }
        return;
    }
    say(format_args!("FRAME {frame} was shown"));
}
