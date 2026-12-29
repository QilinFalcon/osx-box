//! The game's three functions that hand work to the console's builder, heard around the game's
//! own code: build, copy, and build what was loaded ready-made.
//!
//! Each takes a list of structures, hands the builder at most sixteen at a time (a copy at a
//! time) and puts ONE barrier behind them all: they need no order among themselves. When the
//! scratch the game gave them is used up it puts another between two calls, for the scratch
//! alone, which the layer does not use. The builder's calls do not say that they belong
//! together, so the layer hears where the functions begin and end, and the calls of one are
//! one piece of work. Between two calls the game may close its list and go on with another, and
//! behind the builds it copies the compacted sizes: whoever hears that says so
//! (`something_else_follows`), and the piece ends.
use super::live;
use crate::sga::ContextKind;
use crate::takeover::Seam;
use std::cell::Cell;
use std::sync::OnceLock;

/// The seams of the functions, one for each kind of context.
pub const RAY_BUILD: &str = "ray_build";
pub const RAY_COPY: &str = "ray_copy";
pub const RAY_REHYDRATE: &str = "ray_rehydrate";

thread_local! {
    static CALLS_BELONG_TOGETHER: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread is inside one of the functions: another call may follow.
pub(super) fn another_may_follow() -> bool {
    CALLS_BELONG_TOGETHER.get()
}

/// The list this thread records closes, or goes on with something that is no builder's call.
pub fn something_else_follows() {
    if another_may_follow() {
        live::piece_ends();
    }
}

fn together(the_games_code: impl FnOnce()) {
    CALLS_BELONG_TOGETHER.set(true);
    the_games_code();
    CALLS_BELONG_TOGETHER.set(false);
    live::piece_ends();
}

/// One of the functions, by its arguments: whole words, passed on as they came. It gives nothing
/// back (read in the one build, as are the counts of arguments).
macro_rules! function_of_the_game {
    ($heard:ident, $route:ident, $($argument:ident)+) => {
        mod $heard {
            use super::*;

            type OfTheGame = extern "system" fn($(function_of_the_game!(@word $argument)),+);
            static GAMES: [OnceLock<OfTheGame>; 2] = [const { OnceLock::new() }; 2];

            extern "system" fn heard<const KIND: usize>($($argument: usize),+) {
                let the_games_code = GAMES[KIND].get().expect("the seam is routed here only after this was set");
                together(|| the_games_code($($argument),+));
            }

            /// # Safety
            /// `seam` must be the installed seam of the function of this kind of context in the
            /// running game.
            pub unsafe fn route(kind: ContextKind, seam: &Seam) -> Result<(), String> {
                let (place, heard): (usize, OfTheGame) = match kind {
                    ContextKind::Graphics => (0, heard::<0>),
                    ContextKind::Async => (1, heard::<1>),
                };
                // SAFETY: the seam keeps the way into the game's own function, which takes
                // these words and gives nothing back.
                let the_games_code = unsafe { std::mem::transmute::<usize, OfTheGame>(seam.original()) };
                GAMES[place].set(the_games_code).map_err(|_| "routed before".to_string())?;
                seam.route_to(heard as *const () as usize);
                Ok(())
            }
        }
        pub use $heard::route as $route;
    };
    (@word $argument:ident) => { usize };
}

function_of_the_game!(build, route_build, builder structures targets modes count scratch scratch_byte_count of_bottom_levels);
function_of_the_game!(copy, route_copy, builder sources targets count);
function_of_the_game!(rehydrate, route_rehydrate, builder stored targets structures count);
