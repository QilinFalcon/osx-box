//! What the player used last: a controller, or the keys and the mouse.
use super::mouse::BEGIN;
use host_native::{Controller, MOST_CONTROLLERS};

#[derive(Default)]
pub struct LastUsed {
    before: [Controller; MOST_CONTROLLERS],
    /// Not before one was touched.
    pub is_a_controller: bool,
}

/// A button goes down, or a stick or a trigger goes to where the game listens to it.
fn is_used(before: &Controller, now: &Controller) -> bool {
    let axes = |seen: &Controller| [seen.triggers, seen.left_stick, seen.right_stick].concat();
    now.buttons & !before.buttons != 0 || axes(now).iter().zip(axes(before)).any(|(now, before)| now.abs() > BEGIN && before.abs() <= BEGIN)
}

impl LastUsed {
    pub fn see(&mut self, controllers: [Controller; MOST_CONTROLLERS]) {
        let is_used = controllers.iter().zip(&self.before).any(|(now, before)| now.name != 0 && is_used(before, now));
        let is_one_there = controllers.iter().any(|controller| controller.name != 0);
        self.is_a_controller = is_one_there && (self.is_a_controller || is_used);
        self.before = controllers;
    }

    /// A key was pressed, or the mouse moved something in the game.
    pub fn keys(&mut self) {
        self.is_a_controller = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_touched_last_counts_until_the_other_is() {
        let mut last = LastUsed::default();
        let mut seen = [Controller::default(); MOST_CONTROLLERS];
        let mut is_a_controller = |now: Controller, before: fn(&mut LastUsed)| {
            before(&mut last);
            seen[1] = now;
            last.see(seen);
            last.is_a_controller
        };
        let rest = Controller { name: 5, left_stick: [0.12, 0.0], ..Controller::default() };
        let pressed = Controller { buttons: 4, ..rest };
        assert!(!is_a_controller(rest, |_| {}));
        assert!(is_a_controller(pressed, |_| {}));
        assert!(is_a_controller(rest, |_| {}));
        assert!(is_a_controller(pressed, |_| {}));
        assert!(!is_a_controller(pressed, LastUsed::keys), "a button that is only held");
        assert!(is_a_controller(Controller { triggers: [0.0, 0.7], ..rest }, |_| {}));
        assert!(!is_a_controller(Controller::default(), |_| {}), "it is gone");
    }
}
