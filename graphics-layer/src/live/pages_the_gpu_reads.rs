//! The pages of the game's memory that textures of the layer lie on
//! (`crate::memory::pages_the_gpu_reads`), in the running game: whoever has read other bytes for
//! them waits here until no list can read the ones before.
//!
//! The game gives such memory up two frames after it wrote the view anew, so there is seldom
//! anything to wait for; each wait is counted. Nobody waits longer than `AT_MOST`: the bytes then
//! come all the same, and a texture may show some of them for a frame.
use super::memory_of_the_game::places_of;
use crate::memory::pages_the_gpu_reads::PagesTheGpuReads;
use crate::pass::host::BytesOfTheGame;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const AT_MOST: Duration = Duration::from_millis(250);

static PAGES: LazyLock<Mutex<PagesTheGpuReads>> = LazyLock::new(Mutex::default);
static SOME_ARE_FREE: Condvar = Condvar::new();

static WAITED: AtomicU64 = AtomicU64::new(0);
static MICROSECONDS_WAITED: AtomicU64 = AtomicU64::new(0);
static LONGEST_IN_MICROSECONDS: AtomicU64 = AtomicU64::new(0);
static NOT_FREE_IN_TIME: AtomicU64 = AtomicU64::new(0);
static MAPPED_ANEW: AtomicU64 = AtomicU64::new(0);

fn pages() -> MutexGuard<'static, PagesTheGpuReads> {
    PAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn are_read(places: &[Range<u64>]) {
    pages().are_read(places);
}

pub(super) fn are_read_no_more(places: &[Range<u64>]) {
    if !places.is_empty() {
        pages().are_read_no_more(places);
        SOME_ARE_FREE.notify_all();
    }
}

/// The host is about to put bytes of a file there, on a thread of its own.
pub(super) fn bytes_are_about_to_come(bytes: BytesOfTheGame) {
    let places = places_of(bytes);
    let are_read = |pages: &mut PagesTheGpuReads| places.iter().any(|place| pages.has_any_of(place));
    let mut now = pages();
    if !are_read(&mut now) {
        return;
    }
    let began = Instant::now();
    let (now, ended) = SOME_ARE_FREE.wait_timeout_while(now, AT_MOST, are_read).unwrap_or_else(PoisonError::into_inner);
    drop(now);
    let microseconds = began.elapsed().as_micros() as u64;
    WAITED.fetch_add(1, Ordering::Relaxed);
    MICROSECONDS_WAITED.fetch_add(microseconds, Ordering::Relaxed);
    LONGEST_IN_MICROSECONDS.fetch_max(microseconds, Ordering::Relaxed);
    NOT_FREE_IN_TIME.fetch_add(ended.timed_out().into(), Ordering::Relaxed);
}

/// The game shows these pages at another address: its own call, which does not wait.
pub(super) fn are_mapped_anew(place: Range<u64>) {
    if pages().has_any_of(&place) {
        MAPPED_ANEW.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn counts() -> [(&'static str, u64); 6] {
    let of = |count: &AtomicU64| count.load(Ordering::Relaxed);
    [
        ("pages of the game that are pages of a texture now", pages().count()),
        ("bytes of a file waited for the GPU to leave their pages", of(&WAITED)),
        ("such waits: microseconds in all", of(&MICROSECONDS_WAITED)),
        ("such waits: microseconds, the longest", of(&LONGEST_IN_MICROSECONDS)),
        ("BYTES THAT CAME WHILE A LIST COULD STILL READ THEIR PAGES", of(&NOT_FREE_IN_TIME)),
        ("the game mapped pages anew that a list could still read", of(&MAPPED_ANEW)),
    ]
}
