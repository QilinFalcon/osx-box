//! The game's window, taken for the layer's frames at the first present that finds it: the
//! game makes its window after its queues.
use super::system;
use graphics_layer_metal::native_library::NotOpened;
use std::sync::OnceLock;

#[derive(Debug, Default)]
pub struct GamesWindow {
    /// What became of taking the window that was found.
    taken: OnceLock<Result<(), NotOpened>>,
}

impl GamesWindow {
    /// Whether frames have a window to be shown in. `take` is asked once, with the first
    /// window `find` gives.
    pub fn is_there(&self, find: impl FnOnce() -> Option<u64>, take: impl FnOnce(u64) -> Result<(), NotOpened>) -> bool {
        if self.taken.get().is_none() {
            let Some(window) = find() else { return false };
            self.taken.get_or_init(|| {
                let taken = take(window);
                if let Err(why) = &taken {
                    system::say(&format!("no frame is shown, the game's window cannot be used: {why:?}"));
                }
                taken
            });
        }
        matches!(self.taken.get(), Some(Ok(())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_window_found_is_taken_once() {
        let window = GamesWindow::default();
        assert!(!window.is_there(|| None, |_| panic!("no window to take")));
        assert!(window.is_there(|| Some(7), |found| (found == 7).then_some(()).ok_or(NotOpened::NoLibrary)));
        assert!(window.is_there(|| panic!("found before"), |_| panic!("taken before")));
    }

    #[test]
    fn a_window_that_cannot_be_used_is_not_asked_again() {
        let window = GamesWindow::default();
        assert!(!window.is_there(|| Some(7), |_| Err(NotOpened::NoLibrary)));
        assert!(!window.is_there(|| panic!("found before"), |_| panic!("taken before")));
    }
}
