//! Which functions of sga set the targets of a graphics context, and the place of the game's code that set the targets a context draws into.
//!
//! Read in the game's code:
//!
//! - **Targets are set by two functions**, one for the colour views and one for the depth view
//!   (`TARGET_FUNCTIONS`). Nearly every caller is one sequence, "begin targets": colours,
//!   depth, then the clear when one was asked. That sequence stands in the game's code many
//!   times over, and also as several functions of its own that many callers share.
//! - **No function of sga ends a pass.** A clear, a copy, a dispatch and the end of a list
//!   can stand between two draws on the same targets in the game's list; a render pass of
//!   Metal cannot go on over them. Whoever of the layer records such work puts the pass held
//!   in front of it (`crate::live::render_pass::insert_the_pass_held_for`).
//!
//! `ContextPasses` keeps, for one context, the place that set its targets last: what a pass
//! is named by in a report. It copies nothing the game keeps. All of this is about contexts
//! of the graphics queue: no other context draws.

/// The functions of the game that set targets and that callers share, as discovery knows them
/// by name: the two that set (colours, depth), the one for a depth view alone, which calls
/// those two, and the copies of the whole sequence (colours, depth, the clear when asked)
/// that have several callers (in the one build read; a copy with one caller, and the sequence
/// inside a caller's own code, need no seam of their own, because there the two functions
/// that set already return to a place no other pass shares). A seam on each tells the layer
/// which place of the game's code set the targets a pass draws into
/// (`ContextPasses::target_function_entered`).
pub const TARGET_FUNCTIONS: [&str; 14] = [
    "targets_set_colours",
    "targets_set_depth",
    "targets_set_depth_alone",
    "targets_begin_a",
    "targets_begin_b",
    "targets_begin_c",
    "targets_begin_d",
    "targets_begin_e",
    "targets_begin_f",
    "targets_begin_g",
    "targets_begin_h",
    "targets_begin_i",
    "targets_begin_j",
    "targets_begin_k",
];

/// A place in the game's code that set targets: where the outermost function that sets targets
/// returned to. Learnt in the running game, never written down; it tells the passes of one
/// run apart and means nothing in another build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TargetSetSite(pub usize);

/// Where the targets of one graphics context were set last, from the calls the layer sees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextPasses {
    /// How many functions that set targets are running, one inside the other.
    target_functions_running: u32,
    site_of_targets: Option<TargetSetSite>,
}

impl ContextPasses {
    /// A function of `TARGET_FUNCTIONS` was entered for this context and will return to
    /// `returns_to`. Only the outermost one names the site: a function of the game that begins
    /// targets calls the two that set them, and its own callers are what differs between
    /// passes.
    pub fn target_function_entered(&mut self, returns_to: usize) {
        if self.target_functions_running == 0 {
            self.site_of_targets = Some(TargetSetSite(returns_to));
        }
        self.target_functions_running += 1;
    }

    /// The function entered last has returned.
    pub fn target_function_left(&mut self) {
        debug_assert!(self.target_functions_running > 0, "left without entering");
        self.target_functions_running = self.target_functions_running.saturating_sub(1);
    }

    /// Where the function that set this context's targets last returns to.
    pub fn site_of_targets(&self) -> Option<TargetSetSite> {
        self.site_of_targets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sga::direct_functions::DIRECT_FUNCTIONS;
    use graphics_layer_metal::fast_hash::{Set as HashSet};

    const SITE_A: usize = 0x1000;

    fn set_targets(passes: &mut ContextPasses, returns_to: usize) {
        passes.target_function_entered(returns_to);
        passes.target_function_left();
    }

    #[test]
    fn the_outermost_function_that_sets_targets_names_the_site() {
        let mut passes = ContextPasses::default();
        assert_eq!(passes.site_of_targets(), None);
        // A function that begins targets, called from A, calls the two that set them.
        passes.target_function_entered(SITE_A);
        set_targets(&mut passes, 0x7000);
        set_targets(&mut passes, 0x7010);
        passes.target_function_left();
        assert_eq!(passes.site_of_targets(), Some(TargetSetSite(SITE_A)));
    }

    #[test]
    fn where_the_sequence_stands_in_the_callers_code_the_last_function_names_the_site() {
        let mut passes = ContextPasses::default();
        set_targets(&mut passes, SITE_A);
        set_targets(&mut passes, SITE_A + 0x15);
        assert_eq!(passes.site_of_targets(), Some(TargetSetSite(SITE_A + 0x15)));
    }

    #[test]
    fn the_functions_that_set_targets_have_names_of_their_own() {
        let names: HashSet<&str> = TARGET_FUNCTIONS.into_iter().collect();
        assert_eq!(names.len(), TARGET_FUNCTIONS.len());
        for name in TARGET_FUNCTIONS {
            assert!(DIRECT_FUNCTIONS.iter().any(|function| function.name == name), "{name} is declared");
        }
    }
}
