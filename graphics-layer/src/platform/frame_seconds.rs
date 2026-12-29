//! The seconds between the last two frames shown, for a program whose translation reads
//! them in place of a step of the game's own timer (the program that adapts the exposure,
//! where the translation was made so).
//!
//! WRITTEN DOWN, NOT DERIVED (README, "Still written down"): the step is kept between a
//! sixtieth of a second and one second, and is a fifteenth until two frames were shown: the
//! greatest step the game's own timer gives.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

const LEAST_STEP: f32 = 1.0 / 60.0;
const GREATEST_STEP: f32 = 1.0;
const STEP_BEFORE_TWO_FRAMES: f32 = 1.0 / 15.0;

/// The nanoseconds since `START` at the frame shown last, and one more: 0 says none was.
static SHOWN_LAST: AtomicU64 = AtomicU64::new(0);
/// The bits of the step; 0 until two frames were shown.
static STEP: AtomicU32 = AtomicU32::new(0);
static START: OnceLock<Instant> = OnceLock::new();

fn step_between(shown_before: u64, shown_now: u64) -> Option<f32> {
    let nanoseconds = shown_now.checked_sub(shown_before).filter(|_| shown_before != 0)?;
    Some((nanoseconds as f64 / 1e9).clamp(f64::from(LEAST_STEP), f64::from(GREATEST_STEP)) as f32)
}

/// A frame is shown now.
pub fn a_frame_is_shown() {
    let now = START.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1;
    if let Some(step) = step_between(SHOWN_LAST.swap(now, Ordering::Relaxed), now) {
        STEP.store(step.to_bits(), Ordering::Relaxed);
    }
}

/// The step a program reads, as the bits of a number of 32 bits.
pub fn bits() -> u32 {
    match STEP.load(Ordering::Relaxed) {
        0 => STEP_BEFORE_TWO_FRAMES.to_bits(),
        bits => bits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_step_is_the_time_between_two_frames_kept_inside_its_bounds() {
        assert_eq!(step_between(0, 5_000_000_000), None, "one frame makes no step");
        assert_eq!(step_between(1, 500_000_001), Some(0.5));
        assert_eq!(step_between(1, 1_000_001), Some(LEAST_STEP));
        assert_eq!(step_between(1, 9_000_000_001), Some(GREATEST_STEP));
        assert_eq!(step_between(9, 3), None);
    }
}
