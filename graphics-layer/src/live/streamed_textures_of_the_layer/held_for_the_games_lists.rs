//! What the book lets go (levels that left, a texture given back) is held here until the
//! game's own lists recorded by then have run. The book waits for the layer's lists alone;
//! a list of the game's recorded before the letting go may name the texture too, in an entry
//! a program reads or as a side of a copy, and is committed whenever the game submits it.
//!
//! What only entries show (`textures_over_pages`) needs less: a list reads an entry when it
//! runs, so it waits by the numbers of the lists handed in, not by moments of the recording.
//!
//! The safety this keeps: no texture and no tile goes while a list can read it.
use crate::submission::lists_of_the_game::Moment;
use std::collections::VecDeque;

pub(super) struct HeldForTheGamesLists<Gone, When = Moment> {
    /// By the moment each was held at, the oldest first.
    held: VecDeque<(When, Gone)>,
}

impl<Gone, When> Default for HeldForTheGamesLists<Gone, When> {
    fn default() -> Self {
        Self { held: VecDeque::new() }
    }
}

impl<Gone, When: Copy + Ord> HeldForTheGamesLists<Gone, When> {
    /// Holds `may_go` from `now`, a moment taken after the book let them go, and gives what
    /// the lists that have `run` are past, in the order it was held.
    pub(super) fn hold_and_release(&mut self, may_go: Vec<Gone>, now: impl FnOnce() -> When, run: When) -> Vec<Gone> {
        if !may_go.is_empty() {
            let now = now();
            self.held.extend(may_go.into_iter().map(|may_go| (now, may_go)));
        }
        let mut released = Vec::new();
        while let Some((_, may_go)) = self.held.pop_front_if(|(moment, _)| *moment <= run) {
            released.push(may_go);
        }
        released
    }

    pub(super) fn held_count(&self) -> u64 {
        self.held.len() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::streamed_texture_book::MayGo;

    fn texture(texture: u64) -> MayGo {
        MayGo::Texture { texture }
    }

    #[test]
    fn nothing_goes_before_the_games_lists_recorded_by_then_have_run() {
        let mut held = HeldForTheGamesLists::default();
        assert!(held.hold_and_release(vec![texture(1)], || Moment(5), Moment(4)).is_empty());
        assert!(held.hold_and_release(vec![texture(2)], || Moment(7), Moment(4)).is_empty());
        assert_eq!(held.held_count(), 2);
        let never = || -> Moment { panic!("no moment is taken where nothing is held anew") };
        assert_eq!(held.hold_and_release(Vec::new(), never, Moment(5)), vec![texture(1)]);
        assert_eq!(held.hold_and_release(Vec::new(), never, Moment(9)), vec![texture(2)]);
        assert_eq!(held.held_count(), 0);
    }

    #[test]
    fn where_no_list_of_the_games_is_recorded_what_is_let_go_goes_at_once() {
        let mut held = HeldForTheGamesLists::default();
        let gone = held.hold_and_release(vec![texture(1)], || Moment::BEFORE_ALL_LISTS, Moment::BEFORE_ALL_LISTS);
        assert_eq!(gone, vec![texture(1)]);
    }
}
