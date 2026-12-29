//! What a target of a pass holds when the pass starts and what becomes of it when it ends.
//!
//! "Kept" and "stored" are right for every pass: they are what the game's own list does with
//! targets, which only names them. The other three need a proof, and the proofs are these.
//!
//! **Cleared.** The game clears through one function. Read in its code and in the sequence
//! "begin targets" that calls it:
//! - it clears the views the context has bound at that moment, each colour slot named in a
//!   mask, and the depth target, with depth and stencil asked separately; the sequence sets
//!   its targets first and then clears every slot it was asked to;
//! - it always clears a whole view, never a rectangle, and neither the scissor nor the
//!   viewport bounds it; the load action of a Metal pass is the same in this;
//! - the value is the one the resource was made with, not one of the call;
//! - a stencil clear counts only for a texture that has stencil;
//! - it runs at once, before the draws, and leaves the target in the state of a target in
//!   use, with no state asked again by the first draw.
//!
//! So a clear can be the pass's own clear, but only under a condition, and the sequence does
//! not hold it by itself: its callers are free to do other work, or set other targets, before
//! they draw. The condition is [`ClearFacts`]; each part of it says why it is needed. When it
//! does not hold, the clear is not lost: it runs alone ([`clear_alone`]), as a pass without
//! draws, where the game ran it.
//!
//! **Undefined, discarded.** The game says of a part of a texture that its contents may be
//! lost by putting it in the state "not in use". A target whose last state before it became a
//! target was that one may start undefined; a target whose next state after the pass is that
//! one, with no use between, may be discarded. Nothing else proves either; in particular a
//! target the pass draws all over is not proof, since nothing here knows what the draws cover.
use crate::pass::bound::BoundTarget;
use graphics_layer_metal::render_pass::{AtEnd, AtStart};

/// A clear the game ran on a target and Metal was not told yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaitingClear<Value> {
    /// The target the context had bound in the slot when the game cleared.
    pub cleared: BoundTarget,
    pub value: Value,
}

/// What the recorder knows of the time between a clear and the pass that may take it over.
/// All of it has to hold. The view and its parts are compared by [`clear_at_start`] itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearFacts {
    /// The view names one level of one layer, the one part a target of a Metal pass is. The
    /// game clears a view of several layers whole; the pass would clear one of them.
    pub view_is_the_one_part_attached: bool,
    /// The pass is recorded in the list the clear was. In another list the clear would move
    /// to another place in the order the lists run.
    pub in_the_list_of_the_clear: bool,
    /// Nothing that ends a pass (a copy, a dispatch, another clear, the end of the list: the
    /// list of `render::pass_boundary`) and no draw came between. Any of them may read the
    /// target, or runs where the clear would otherwise have run before it.
    pub no_work_between: bool,
    /// The game asked no other state of the cleared parts between: a state asked means a use
    /// of the cleared contents that is not this pass.
    pub no_state_asked_between: bool,
    /// No other resource in the same memory started a life between (the lead's rule from the
    /// tracking, SGA-LAYER-SPEC 37).
    pub memory_not_given_away_between: bool,
}

/// Why a clear does not become the clear of a pass and runs alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClearRunsAlone {
    /// The pass has another view, or other parts, in the slot.
    AnotherTarget,
    ViewOfMoreThanOnePart,
    AnotherList,
    WorkBetween,
    StateAskedBetween,
    MemoryGivenAwayBetween,
}

/// The start of a target of a pass that a clear waits for: cleared, if the clear may be the
/// pass's own.
pub fn clear_at_start<Value: Copy>(
    clear: &WaitingClear<Value>,
    attached: &BoundTarget,
    facts: ClearFacts,
) -> Result<AtStart<Value>, ClearRunsAlone> {
    let refusals = [
        (clear.cleared != *attached, ClearRunsAlone::AnotherTarget),
        (!facts.view_is_the_one_part_attached, ClearRunsAlone::ViewOfMoreThanOnePart),
        (!facts.in_the_list_of_the_clear, ClearRunsAlone::AnotherList),
        (!facts.no_work_between, ClearRunsAlone::WorkBetween),
        (!facts.no_state_asked_between, ClearRunsAlone::StateAskedBetween),
        (!facts.memory_not_given_away_between, ClearRunsAlone::MemoryGivenAwayBetween),
    ];
    match refusals.iter().find(|(refused, _)| *refused) {
        Some((_, reason)) => Err(*reason),
        None => Ok(AtStart::Cleared(clear.value)),
    }
}

/// A clear as a pass of its own, without draws: cleared at the start and stored at the end.
pub fn clear_alone<Value>(value: Value) -> (AtStart<Value>, AtEnd) {
    (AtStart::Cleared(value), AtEnd::Stored)
}

/// What is proven of the contents of a target before a pass, clears apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContentsBefore {
    /// Nothing is proven: the pass may need them.
    MayBeNeeded,
    /// The last state of every part attached, before the game asked for a target, was "not in
    /// use": the game itself said the contents may be lost.
    SaidLostByTheGame,
}

pub fn start_without_a_clear<Value>(contents: ContentsBefore) -> AtStart<Value> {
    match contents {
        ContentsBefore::MayBeNeeded => AtStart::Kept,
        ContentsBefore::SaidLostByTheGame => AtStart::Undefined,
    }
}

/// What is proven of the use of a target after a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UseAfter {
    /// Nothing is proven: something may read what the pass drew.
    MayBeRead,
    /// The next state the game asks of every part attached is "not in use", and nothing used
    /// them between the pass and that.
    SaidLostByTheGame,
}

pub fn end(use_after: UseAfter) -> AtEnd {
    match use_after {
        UseAfter::MayBeRead => AtEnd::Stored,
        UseAfter::SaidLostByTheGame => AtEnd::Discarded,
    }
}

/// The game's value of a colour clear (four floats of the resource) as Metal takes it.
pub fn colour_clear_value(value: [f32; 4]) -> [f64; 4] {
    value.map(f64::from)
}

/// What a clear of the game asks of a depth target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthClearAsked {
    /// The depth value of the resource, if the depth is cleared.
    pub depth: Option<f32>,
    /// The stencil value of the resource, if the stencil is cleared.
    pub stencil: Option<u8>,
}

/// The values a depth clear of the game leaves to be told to Metal, plane by plane. A stencil
/// clear of a texture without stencil is nothing, as in the game's function.
pub fn depth_clear_values(asked: DepthClearAsked, texture_has_stencil: bool) -> (Option<f64>, Option<u32>) {
    (
        asked.depth.map(f64::from),
        asked.stencil.filter(|_| texture_has_stencil).map(u32::from),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::bound::{PartRange, ResourceObject, ViewObject, ViewOfTheHost};

    const TARGET: BoundTarget = BoundTarget {
        view: ViewObject(0x1000),
        of_the_host: ViewOfTheHost(0x1020),
        resource: ResourceObject(0x2000),
        parts: PartRange([0, 1, 1]),
    };

    const ALL_HOLD: ClearFacts = ClearFacts {
        view_is_the_one_part_attached: true,
        in_the_list_of_the_clear: true,
        no_work_between: true,
        no_state_asked_between: true,
        memory_not_given_away_between: true,
    };

    const CLEAR: WaitingClear<[f64; 4]> = WaitingClear {
        cleared: TARGET,
        value: [0.0, 0.25, 0.5, 1.0],
    };

    #[test]
    fn a_clear_of_the_target_drawn_into_next_is_the_clear_of_the_pass() {
        assert_eq!(
            clear_at_start(&CLEAR, &TARGET, ALL_HOLD),
            Ok(AtStart::Cleared([0.0, 0.25, 0.5, 1.0]))
        );
    }

    #[test]
    fn a_clear_of_another_view_or_of_other_parts_runs_alone() {
        let another_view = BoundTarget {
            view: ViewObject(0x1040),
            ..TARGET
        };
        let another_level = BoundTarget {
            parts: PartRange([1, 1, 1]),
            ..TARGET
        };
        let another_resource = BoundTarget {
            resource: ResourceObject(0x3000),
            ..TARGET
        };
        for attached in [another_view, another_level, another_resource] {
            assert_eq!(clear_at_start(&CLEAR, &attached, ALL_HOLD), Err(ClearRunsAlone::AnotherTarget));
        }
    }

    #[test]
    fn each_part_of_the_condition_alone_keeps_the_clear_out_of_the_pass() {
        let cases = [
            (
                ClearFacts {
                    view_is_the_one_part_attached: false,
                    ..ALL_HOLD
                },
                ClearRunsAlone::ViewOfMoreThanOnePart,
            ),
            (
                ClearFacts {
                    in_the_list_of_the_clear: false,
                    ..ALL_HOLD
                },
                ClearRunsAlone::AnotherList,
            ),
            (
                ClearFacts {
                    no_work_between: false,
                    ..ALL_HOLD
                },
                ClearRunsAlone::WorkBetween,
            ),
            (
                ClearFacts {
                    no_state_asked_between: false,
                    ..ALL_HOLD
                },
                ClearRunsAlone::StateAskedBetween,
            ),
            (
                ClearFacts {
                    memory_not_given_away_between: false,
                    ..ALL_HOLD
                },
                ClearRunsAlone::MemoryGivenAwayBetween,
            ),
        ];
        for (facts, reason) in cases {
            assert_eq!(clear_at_start(&CLEAR, &TARGET, facts), Err(reason));
        }
    }

    #[test]
    fn a_clear_that_runs_alone_is_cleared_and_stored() {
        assert_eq!(clear_alone(1.0f64), (AtStart::Cleared(1.0), AtEnd::Stored));
    }

    #[test]
    fn without_proof_a_target_is_kept_and_stored() {
        assert_eq!(start_without_a_clear::<f64>(ContentsBefore::MayBeNeeded), AtStart::Kept);
        assert_eq!(end(UseAfter::MayBeRead), AtEnd::Stored);
    }

    #[test]
    fn contents_the_game_said_lost_are_not_loaded_and_not_stored() {
        assert_eq!(start_without_a_clear::<u32>(ContentsBefore::SaidLostByTheGame), AtStart::Undefined);
        assert_eq!(end(UseAfter::SaidLostByTheGame), AtEnd::Discarded);
    }

    #[test]
    fn clear_values_go_over_unchanged() {
        assert_eq!(colour_clear_value([0.0, -1.5, 0.5, 1.0]), [0.0, -1.5, 0.5, 1.0]);
        let both = DepthClearAsked {
            depth: Some(0.0),
            stencil: Some(0x80),
        };
        assert_eq!(depth_clear_values(both, true), (Some(0.0), Some(0x80)));
    }

    #[test]
    fn a_stencil_clear_of_a_texture_without_stencil_is_nothing() {
        let both = DepthClearAsked {
            depth: Some(1.0),
            stencil: Some(0xff),
        };
        assert_eq!(depth_clear_values(both, false), (Some(1.0), None));
    }

    #[test]
    fn depth_and_stencil_are_cleared_each_only_when_asked() {
        let depth_only = DepthClearAsked {
            depth: Some(1.0),
            stencil: None,
        };
        let stencil_only = DepthClearAsked {
            depth: None,
            stencil: Some(0),
        };
        assert_eq!(depth_clear_values(depth_only, true), (Some(1.0), None));
        assert_eq!(depth_clear_values(stencil_only, true), (None, Some(0)));
        assert_eq!(depth_clear_values(stencil_only, false), (None, None));
    }
}
