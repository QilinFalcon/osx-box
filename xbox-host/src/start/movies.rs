//! The movies the game opens; `waits.txt`: where all of the game's threads stand while the memory for
//! the pictures of a movie does not come, for which the game waits without an end (143a158a9); and
//! `now.txt`: where they stand every few seconds, whatever they do.
use super::{image_of_the_game, import_slots, slow_frames, the_stop};
use crate::files;
use std::ffi::{CStr, c_char, c_void};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const OPEN: &str = "BinkOpenWithOptions";
type Open = unsafe extern "system" fn(*const c_char, *const c_void, u32) -> *mut c_void;
static GAMES_OPEN: OnceLock<Open> = OnceLock::new();

unsafe extern "system" fn open(name: *const c_char, options: *const c_void, flags: u32) -> *mut c_void {
    let games = GAMES_OPEN.get().expect("it is kept before the game can call");
    // SAFETY: the game's call, handed on.
    let movie = unsafe { games(name, options, flags) };
    // With this flag the name is no text but a handle or memory.
    const NAME_IS_NO_TEXT: u32 = 0x0080_0000 | 0x0400_0000;
    let named = if name.is_null() || flags & NAME_IS_NO_TEXT != 0 {
        "without a name".into()
    } else {
        // SAFETY: the game's text ends with a zero.
        unsafe { CStr::from_ptr(name) }.to_string_lossy()
    };
    eprintln!("host: a movie is opened: {named}, flags {flags:x}{}", if movie.is_null() { ", and is not there" } else { "" });
    movie
}

/// Before the imports are watched.
pub fn stand_in() -> Option<()> {
    let import = import_slots::all().into_iter().find(|import| import.name == OPEN)?;
    // SAFETY: the function of this name has this signature.
    GAMES_OPEN.set(unsafe { std::mem::transmute::<*const c_void, Open>(import.function()) }).ok()?;
    // SAFETY: as above, and no thread of the game runs yet.
    unsafe { import.lead_to(open as *const c_void) }.then_some(())
}

/// WRITTEN DOWN, NOT DERIVED: the two lists of pictures, by their distance from the image's
/// start (141b56030), and the game's streaming (144d9eda0).
const LISTS: [u64; 2] = [0x916_5a80, 0x916_5a90];
/// The step the game is at (141d83966).
const STEP: u64 = 0x98f_828c;
const STREAMING: u64 = 0x764_b240;
/// A bit for each streamed thing that is there.
const ARE_THERE: u64 = 0x16850;
const PICTURE_BYTE_COUNT: u64 = 0x30;
const HANDLE: u64 = 0x28;
const HAS_A_NUMBER: u32 = 0x1000_0000;
const NUMBER: u32 = 0xfff_ffff;

fn half_word_at(at: u64) -> Option<u32> {
    the_stop::bytes_at(at).map(u32::from_le_bytes)
}

fn is_there(number: u32) -> Option<bool> {
    let streaming = the_stop::word_at(image_of_the_game() as u64 + STREAMING)?;
    let bits = the_stop::word_at(streaming + ARE_THERE)?;
    Some(half_word_at(bits + u64::from(number / 32) * 4)? >> (number % 32) & 1 != 0)
}

struct Picture {
    number: u32,
    is_there: bool,
    told: String,
}

fn pictures() -> Vec<Picture> {
    let mut found = Vec::new();
    for list in LISTS.map(|list| image_of_the_game() as u64 + list) {
        let (Some(first), Some(count)) = (the_stop::word_at(list), half_word_at(list + 8)) else { continue };
        for at in (0..u64::from(count & 0xffff)).map(|index| first + index * PICTURE_BYTE_COUNT) {
            let Some(words) = the_stop::bytes_at::<{ PICTURE_BYTE_COUNT as usize }>(at) else { continue };
            let word = |place: u64| u32::from_le_bytes(words[place as usize..][..4].try_into().expect("four bytes"));
            let handle = word(HANDLE);
            if handle & HAS_A_NUMBER != 0 {
                let is_there = is_there(handle & NUMBER) == Some(true);
                let told = format!(
                    "{}x{}, {} bytes, kinds {:08x} {:08x}, handle {handle:08x}{}",
                    word(0),
                    word(4),
                    word(8),
                    word(0x10),
                    word(0x14),
                    if is_there { "" } else { ", NOT THERE" }
                );
                found.push(Picture { number: handle & NUMBER, is_there, told });
            }
        }
    }
    found
}

/// What is waited for, and where all threads stand.
pub fn now_waited_for() -> String {
    let at = |place: u64| half_word_at(image_of_the_game() as u64 + place).unwrap_or(u32::MAX);
    let mut text = format!("step {}\n", at(STEP));
    pictures().iter().for_each(|picture| _ = writeln!(text, "{}", picture.told));
    text + &format!("{}\n{}", files::edge::under_way(), slow_frames::where_the_threads_stand())
}

pub fn watch(folder: &Path) {
    const BETWEEN_LOOKS: Duration = Duration::from_millis(250);
    const LATE: Duration = Duration::from_millis(750);
    const RECORDS_OF_A_WAIT: u32 = 3;
    const MOST_RECORDS: u32 = 24;
    const BETWEEN_TELLINGS: Duration = Duration::from_secs(10);
    let (waits, now) = (folder.join("waits.txt"), folder.join("now.txt"));
    [&waits, &now].into_iter().for_each(|file| _ = std::fs::remove_file(file));
    std::thread::spawn(move || {
        let (mut waiting, mut since, mut of_this_wait, mut records) = (None, Instant::now(), 0, 0);
        let (mut text, mut told) = (String::new(), Instant::now());
        loop {
            std::thread::sleep(BETWEEN_LOOKS);
            if told.elapsed() >= BETWEEN_TELLINGS {
                told = Instant::now();
                let _ = std::fs::write(&now, now_waited_for());
            }
            let missing = pictures().into_iter().find(|picture| !picture.is_there).map(|picture| picture.number);
            if missing != waiting {
                (waiting, since, of_this_wait) = (missing, Instant::now(), 0);
            }
            let is_late = since.elapsed() >= LATE * (of_this_wait + 1);
            if missing.is_none() || of_this_wait == RECORDS_OF_A_WAIT || records == MOST_RECORDS || !is_late {
                continue;
            }
            of_this_wait += 1;
            records += 1;
            let _ = writeln!(text, "== a movie's picture is missing for {} ms", since.elapsed().as_millis());
            text += &now_waited_for();
            let _ = std::fs::write(&waits, &text);
        }
    });
}
