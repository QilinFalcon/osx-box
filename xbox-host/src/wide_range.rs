//! Light above the desktop's white (`hdr` in `settings.toml`): what the game is asked to draw for,
//! so that its picture fits this screen as it is now. How the game is told: `start/wide_range.rs`.
use crate::settings;
use host_native::{Entry, Headroom};
use std::sync::OnceLock;

/// The desktop's white in the light of the game's picture, in nits (ITU-R BT.2408).
const WHITE_OF_THE_PICTURE: f64 = 203.0;
/// What a layer of BT.2100 PQ shows as the desktop's white.
const WHITE_OF_THE_LAYER: f64 = 100.0;
/// The game takes no lower white of paper, and no higher peak.
const LEAST_PAPER: u32 = 70;
const MOST_PEAK: f64 = 10_000.0;
/// macOS moves the headroom in small steps; the eye sees none below this.
const WORTH_A_CHANGE: f64 = 0.02;

pub fn read_headroom() -> Option<Headroom> {
    let mut headroom = Headroom::default();
    // SAFETY: the words are the entry's.
    unsafe { crate::native::enter(Entry::ReadHeadroom, &mut headroom) }.then_some(headroom)
}

/// It is wanted, and the screen has light above the desktop's white. Asked once: the window's
/// layer is made for one or the other.
pub fn is_shown() -> bool {
    static IS_SHOWN: OnceLock<bool> = OnceLock::new();
    *IS_SHOWN.get_or_init(|| settings::hdr() && read_headroom().is_some_and(|headroom| headroom.most > 1.0))
}

/// The brightest the screen shows, in the picture's light.
pub fn peak_for(headroom: f64) -> f64 {
    (WHITE_OF_THE_PICTURE * headroom.max(1.0)).min(MOST_PEAK)
}

/// The game's white of paper, in the light of the window's layer.
pub fn paper_for(the_games: u32) -> u32 {
    let paper = f64::from(the_games) * WHITE_OF_THE_LAYER / WHITE_OF_THE_PICTURE;
    (paper.round() as u32).max(LEAST_PAPER)
}

pub fn is_worth_a_change(from: u32, to: f64) -> bool {
    (f64::from(from) - to).abs() > to * WORTH_A_CHANGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brightest_light_of_the_picture_comes_out_at_the_screens_most() {
        for headroom in [1.0, 1.5, 3.2, 16.0] {
            // Where the slider is in the middle, the game's white of paper is what its curve makes
            // of it: the scale is the quotient of the two.
            let the_games = 600;
            let scale = f64::from(paper_for(the_games)) / f64::from(the_games);
            let brightest = peak_for(headroom) * scale / WHITE_OF_THE_LAYER;
            assert!((brightest / headroom - 1.0).abs() < 0.01, "{headroom}: {brightest}");
        }
    }

    #[test]
    fn the_game_is_asked_for_nothing_it_does_not_take() {
        assert_eq!(paper_for(20), LEAST_PAPER);
        assert_eq!(peak_for(100.0), MOST_PEAK);
        assert_eq!(peak_for(0.0), WHITE_OF_THE_PICTURE);
        assert!(!is_worth_a_change(1000, 1010.0));
        assert!(is_worth_a_change(1000, 1100.0));
    }
}
