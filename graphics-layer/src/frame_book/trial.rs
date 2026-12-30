//! Two or more ways of doing the same thing, tried in turn while the game runs: the request
//! `trial of 3 ways every 60 frames` beside the book (`trial off` ends it). Two runs differ by
//! some percent for reasons of the Mac alone; the ways of one run share them.
//!
//! What is tried asks `way` where it does its work: 0 is the way it is done without a trial.
//! The rows of the frames say the way of each (`super::every_frame`). A question stands in the
//! code only until its trial is decided.
//!
//! What draws cost: `trial without <programs> <programs> ... every 24 frames`, the programs of a
//! pipeline as the book says them. Way 1 leaves out the draws of the first, way 2 those of the
//! second and so on, and between any two everything is drawn (way 0). `leave out <programs> ...`
//! leaves the draws of all of them out until `trial off`, for a picture without them.
//!
//! `commands timed` until `commands not timed`: in a frame written down whole the dispatches between
//! two barriers of a piece have their time on the error stream (`SeamsWorkQueue`).
use crate::pipelines::names::pipelines_of;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

static WAYS: AtomicU64 = AtomicU64::new(0);
static FRAMES_OF_A_WAY: AtomicU64 = AtomicU64::new(1);
static WAY: AtomicU64 = AtomicU64::new(0);
/// The request `way 1`: every frame goes that way until `trial off` or another request, a switch for the one who plays.
static HELD: AtomicU64 = AtomicU64::new(u64::MAX);

static WITHOUT: RwLock<Vec<String>> = RwLock::new(Vec::new());
/// The pipelines whose draws the frame that begins goes without.
static LEFT_OUT: RwLock<Vec<u64>> = RwLock::new(Vec::new());
static SOME_ARE_LEFT_OUT: AtomicBool = AtomicBool::new(false);

/// Told to the layer's native part with the way (`library.h`).
const EVERY_COMMAND_IS_TIMED: u64 = 1 << 63;
static COMMANDS_ARE_TIMED: AtomicBool = AtomicBool::new(false);
static WITHOUT_ALL_OF_THEM: AtomicBool = AtomicBool::new(false);

/// The way, and whether every command is timed, for the native part.
pub fn way_of_a_commit() -> u64 {
    way() | if COMMANDS_ARE_TIMED.load(Ordering::Relaxed) { EVERY_COMMAND_IS_TIMED } else { 0 }
}

/// Asked for every draw.
pub fn leaves_out(pipeline: u64) -> bool {
    SOME_ARE_LEFT_OUT.load(Ordering::Relaxed) && LEFT_OUT.read().unwrap_or_else(PoisonError::into_inner).contains(&pipeline)
}

/// Everything is drawn in every second turn.
fn way_without(turn: u64, count: u64) -> u64 {
    if turn.is_multiple_of(2) { 0 } else { turn / 2 % count + 1 }
}

pub fn way() -> u64 {
    WAY.load(Ordering::Relaxed)
}

/// The way after the one held now, of `ways`, is held from the next frame on; which it is. For a key of the one
/// who plays (the host's F10: the frames between by the layer, by Metal, none).
pub fn hold_the_next_of(ways: u64) -> u64 {
    let held = HELD.load(Ordering::Relaxed);
    let next = if held == u64::MAX { 1 } else { (held + 1) % ways.max(1) };
    HELD.store(next, Ordering::Relaxed);
    next
}

/// Whether `text` was a request for a trial.
pub(super) fn a_request_was_read(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words[..] {
        ["commands", "timed"] => COMMANDS_ARE_TIMED.store(true, Ordering::Relaxed),
        ["commands", "not", "timed"] => COMMANDS_ARE_TIMED.store(false, Ordering::Relaxed),
        _ => return a_trial_was_read(&words),
    }
    true
}

fn a_trial_was_read(words: &[&str]) -> bool {
    let said = |programs: &[&str]| programs.iter().map(|programs| programs.to_string()).collect();
    let mut without = Vec::new();
    let mut all_of_them = false;
    let (ways, frames) = match words[..] {
        ["trial", "off"] => (0, 1),
        ["way", way] => match way.parse::<u64>() {
            Ok(way) if way < 16 => {
                HELD.store(way, Ordering::Relaxed);
                return true;
            }
            _ => return false,
        },
        ["trial", "without", ref programs @ .., "every", frames, "frames"] => match frames.parse() {
            Ok(frames) if frames > 0 && !programs.is_empty() => {
                without = said(programs);
                (0, frames)
            }
            _ => return false,
        },
        ["leave", "out", ref programs @ ..] if !programs.is_empty() => {
            without = said(programs);
            all_of_them = true;
            (0, 1)
        }
        ["trial", "of", ways, "ways", "every", frames, "frames"] => match (ways.parse(), frames.parse()) {
            (Ok(ways), Ok(frames)) if frames > 0 => (ways, frames),
            _ => return false,
        },
        _ => return false,
    };
    HELD.store(u64::MAX, Ordering::Relaxed);
    *WITHOUT.write().unwrap_or_else(PoisonError::into_inner) = without;
    WITHOUT_ALL_OF_THEM.store(all_of_them, Ordering::Relaxed);
    WAYS.store(ways, Ordering::Relaxed);
    FRAMES_OF_A_WAY.store(frames, Ordering::Relaxed);
    true
}

pub(super) fn a_frame_begins(frame: u64) {
    let held = HELD.load(Ordering::Relaxed);
    if held != u64::MAX {
        WAY.store(held, Ordering::Relaxed);
        SOME_ARE_LEFT_OUT.store(false, Ordering::Relaxed);
        return;
    }
    let turn = frame / FRAMES_OF_A_WAY.load(Ordering::Relaxed);
    let without = WITHOUT.read().unwrap_or_else(PoisonError::into_inner);
    if without.is_empty() {
        WAY.store(turn % WAYS.load(Ordering::Relaxed).max(1), Ordering::Relaxed);
        SOME_ARE_LEFT_OUT.store(false, Ordering::Relaxed);
        return;
    }
    let all_of_them = WITHOUT_ALL_OF_THEM.load(Ordering::Relaxed);
    let way = if all_of_them { 1 } else { way_without(turn, without.len() as u64) };
    // Looked up in every frame: a pipeline may be made while its way runs.
    let left_out: Vec<u64> = match way {
        _ if all_of_them => without.iter().flat_map(|programs| pipelines_of(programs)).collect(),
        0 => Vec::new(),
        way => pipelines_of(&without[way as usize - 1]),
    };
    SOME_ARE_LEFT_OUT.store(!left_out.is_empty(), Ordering::Relaxed);
    *LEFT_OUT.write().unwrap_or_else(PoisonError::into_inner) = left_out;
    WAY.store(way, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ways_take_turns_and_end_with_the_trial() {
        assert!(a_request_was_read("trial of 3 ways every 2 frames\n"));
        let ways: Vec<u64> = (0..8)
            .map(|frame| {
                a_frame_begins(frame);
                way()
            })
            .collect();
        assert_eq!(ways, [0, 0, 1, 1, 2, 2, 0, 0]);
        assert!(!a_request_was_read("trial of 3 ways every 0 frames"));
        assert!(a_request_was_read("trial off"));
        a_frame_begins(3);
        assert_eq!(way(), 0);
        assert!(!a_request_was_read("trial without every 2 frames"));
        assert!(!a_request_was_read("trial without a+b every 0 frames"));
    }

    #[test]
    fn between_two_ways_without_something_everything_is_drawn() {
        let ways: Vec<u64> = (0..8).map(|turn| way_without(turn, 3)).collect();
        assert_eq!(ways, [0, 1, 0, 2, 0, 3, 0, 1]);
        assert!(!leaves_out(1));
        assert!(!a_request_was_read("leave out"));
        assert!(!a_request_was_read("commands"));
    }
}
