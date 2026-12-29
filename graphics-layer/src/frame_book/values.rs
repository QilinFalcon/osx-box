//! Values of the game put to others for one way of a trial (`super::trial`), to learn what a
//! setting of the engine costs: lines `in way 1 put whole 128 at +0x6b4de10` beside the book
//! (`float` for a fraction; `put back` ends them all). The game's own value stands in every
//! other way. Where a setting lies comes from the request alone.
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Value {
    way: u64,
    place: usize,
    word: u32,
}

struct Put {
    value: Value,
    the_games_own: u32,
}

/// Where the game's own data lies that it may write: address of its image, and the parts.
static DATA: OnceLock<(usize, Vec<Range<usize>>)> = OnceLock::new();
static PUT: Mutex<(u64, Vec<Put>)> = Mutex::new((0, Vec::new()));

/// # Safety
/// The game's image is mapped at `base` for good, and `writable` are places in it that may be
/// read and written as long as it runs.
pub unsafe fn lie_in(base: usize, writable: Vec<Range<usize>>) {
    let _ = DATA.set((base, writable));
}

fn value_of(line: &str) -> Option<Value> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let ["in", "way", way, "put", kind, value, "at", place] = words[..] else { return None };
    let word = match kind {
        "whole" => value.parse::<i32>().ok()?.cast_unsigned(),
        "float" => value.parse::<f32>().ok()?.to_bits(),
        _ => return None,
    };
    let place = usize::from_str_radix(place.strip_prefix("+0x")?, 16).ok()?;
    Some(Value { way: way.parse().ok()?, place, word })
}

/// The word at `place` of the game, if its own code may write there.
fn word_at(place: usize) -> Option<&'static AtomicU32> {
    let (base, writable) = DATA.get()?;
    let lies_in = |part: &Range<usize>| part.contains(&place) && part.contains(&(place + 3));
    let is_one = place.is_multiple_of(4) && writable.iter().any(lies_in);
    // SAFETY: as `lie_in` was told, and the place is on a boundary of its size.
    is_one.then(|| unsafe { AtomicU32::from_ptr((base + place) as *mut u32) })
}

fn end(put: &mut Vec<Put>) {
    for put in put.drain(..).rev() {
        if let Some(word) = word_at(put.value.place) {
            word.store(put.the_games_own, Ordering::Relaxed);
        }
    }
}

/// Whether `text` was a request of this kind. One whose places are not all the game's data is
/// taken and does nothing.
pub(super) fn a_request_was_read(text: &str) -> bool {
    let mut now = PUT.lock().unwrap_or_else(PoisonError::into_inner);
    if text.trim() == "put back" {
        end(&mut now.1);
        return true;
    }
    let Some(values) = text.lines().map(value_of).collect::<Option<Vec<Value>>>() else { return false };
    if values.is_empty() {
        return false;
    }
    end(&mut now.1);
    now.0 = 0;
    let own = |value: Value| word_at(value.place).map(|word| Put { value, the_games_own: word.load(Ordering::Relaxed) });
    now.1 = values.into_iter().map(own).collect::<Option<Vec<Put>>>().unwrap_or_default();
    true
}

/// A frame of `way` begins.
pub(super) fn a_frame_begins(way: u64) {
    let mut now = PUT.lock().unwrap_or_else(PoisonError::into_inner);
    if now.0 == way || now.1.is_empty() {
        return;
    }
    now.0 = way;
    let (others, mine): (Vec<&Put>, Vec<&Put>) = now.1.iter().partition(|put| put.value.way != way);
    for (put, word) in others.iter().map(|put| (put, put.the_games_own)).chain(mine.iter().map(|put| (put, put.value.word))) {
        if let Some(place) = word_at(put.value.place) {
            place.store(word, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_has_its_values_and_every_other_the_games_own() {
        let game: &'static mut [u32; 4] = Box::leak(Box::new([7, 256, 0.5_f32.to_bits(), 9]));
        // SAFETY: the words live as long as the program and are read below as they are written.
        unsafe { lie_in(game.as_ptr() as usize, vec![4..12]) };
        let words = || [0, 1, 2, 3].map(|at| unsafe { AtomicU32::from_ptr(game.as_ptr().add(at).cast_mut()) }.load(Ordering::Relaxed));
        let own = [7, 256, 0.5_f32.to_bits(), 9];

        assert!(a_request_was_read("in way 1 put whole 128 at +0x4\nin way 2 put whole 64 at +0x4\nin way 2 put float 0.25 at +0x8\n"));
        assert_eq!(words(), own, "nothing before a way begins");
        a_frame_begins(1);
        assert_eq!(words(), [7, 128, own[2], 9]);
        a_frame_begins(2);
        assert_eq!(words(), [7, 64, 0.25_f32.to_bits(), 9]);
        a_frame_begins(0);
        assert_eq!(words(), own);
        a_frame_begins(2);
        assert!(a_request_was_read("put back"));
        assert_eq!(words(), own);

        assert!(a_request_was_read("in way 1 put whole 1 at +0x4\nin way 1 put whole 1 at +0xc"), "taken, but not all is data");
        a_frame_begins(1);
        assert_eq!(words(), own);
        assert!(!a_request_was_read("in way 1 put half 1 at +0x4"));
        assert!(!a_request_was_read("trial off"));
    }
}
