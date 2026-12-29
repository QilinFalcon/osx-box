//! What a clear of sga asks. One function makes every clear: `clear` (context, colour slots,
//! clear depth, clear stencil), on a graphics context only. It names no resource and no value:
//! it clears targets the context has bound, each whole view to the value its resource was made
//! with (`super::tracking::clear_value`), never a rectangle.
//!
//! What the function does around the clears (read in its code in the one build there is): it
//! asks the clear states of sga for the parts of every target it clears, opens a list when the
//! context has none, sends the gathered barriers, clears, and then writes the states of draw
//! targets for those parts itself, without a barrier: the game counts on a cleared target
//! being ready to draw into.
use crate::pass::bound::{BoundDepthTarget, BoundTarget, BoundTargets, ResourceObject};

/// The arguments of `clear` after the context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AskedClear {
    /// Bit n asks for the colour target in slot n.
    pub colour_slots: u32,
    pub depth: bool,
    pub stencil: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClearedColour {
    pub slot: usize,
    pub target: BoundTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClearedDepth {
    pub target: BoundTarget,
    pub depth: bool,
    pub stencil: bool,
}

/// The targets a clear reaches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClearedTargets {
    /// In slot order.
    pub colours: Vec<ClearedColour>,
    pub depth: Option<ClearedDepth>,
}

impl ClearedTargets {
    pub fn is_nothing(&self) -> bool {
        self.colours.is_empty() && self.depth.is_none()
    }
}

/// The targets `asked` reaches among those the context has `bound`, by the game's own rules: a
/// slot that is asked and holds no target is passed over, and stencil is cleared only where
/// the depth target's format has a stencil plane (`has_stencil_plane`, from
/// `super::texture::TextureFacts`).
pub fn cleared_targets(asked: AskedClear, bound: &BoundTargets, has_stencil_plane: impl Fn(ResourceObject) -> bool) -> ClearedTargets {
    let is_asked = |slot: usize| {
        u32::try_from(slot)
            .ok()
            .and_then(|slot| asked.colour_slots.checked_shr(slot))
            .unwrap_or(0)
            & 1
            != 0
    };
    let colours = bound
        .colours
        .iter()
        .enumerate()
        .filter(|(slot, _)| is_asked(*slot))
        .filter_map(|(slot, target)| target.map(|target| ClearedColour { slot, target }))
        .collect();
    let depth = bound.depth.and_then(|BoundDepthTarget { target, .. }| {
        let stencil = asked.stencil && has_stencil_plane(target.resource);
        (asked.depth || stencil).then_some(ClearedDepth {
            target,
            depth: asked.depth,
            stencil,
        })
    });
    ClearedTargets { colours, depth }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::bound::{PartRange, ReadOnlyPlanes, ViewObject, ViewOfTheHost};

    fn target(number: usize) -> BoundTarget {
        BoundTarget {
            view: ViewObject(0x100 * number),
            of_the_host: ViewOfTheHost(0x100 * number as u64 + 0x20),
            resource: ResourceObject(0x1000 * number),
            parts: PartRange([0, 0x21, 0x1001]),
        }
    }

    const WRITABLE: ReadOnlyPlanes = ReadOnlyPlanes {
        depth: false,
        stencil: false,
    };

    fn bound() -> BoundTargets {
        BoundTargets {
            colours: vec![Some(target(1)), None, Some(target(3))],
            depth: Some(BoundDepthTarget {
                target: target(9),
                read_only: WRITABLE,
                read_by_shaders: false,
            }),
        }
    }

    fn asked(colour_slots: u32, depth: bool, stencil: bool) -> AskedClear {
        AskedClear {
            colour_slots,
            depth,
            stencil,
        }
    }

    #[test]
    fn only_asked_slots_that_hold_a_target_are_cleared() {
        // Slot 1 is empty, slot 5 is not bound at all.
        let cleared = cleared_targets(asked(0b10_0110, false, false), &bound(), |_| true);
        let third = ClearedColour {
            slot: 2,
            target: target(3),
        };
        assert_eq!(cleared.colours, [third]);
        assert_eq!(cleared.depth, None);
    }

    #[test]
    fn stencil_is_cleared_only_where_the_format_has_it() {
        let with_stencil = cleared_targets(asked(0, true, true), &bound(), |resource| resource == target(9).resource);
        let both = ClearedDepth {
            target: target(9),
            depth: true,
            stencil: true,
        };
        assert_eq!(with_stencil.depth, Some(both));
        let without = cleared_targets(asked(0, true, true), &bound(), |_| false);
        assert_eq!(without.depth.map(|cleared| (cleared.depth, cleared.stencil)), Some((true, false)));
        // Stencil alone on a format without it clears nothing.
        assert!(cleared_targets(asked(0, false, true), &bound(), |_| false).is_nothing());
    }

    #[test]
    fn a_context_without_a_depth_target_clears_no_depth() {
        let colours_only = BoundTargets {
            colours: vec![Some(target(1))],
            depth: None,
        };
        let cleared = cleared_targets(asked(1, true, true), &colours_only, |_| true);
        assert_eq!(cleared.colours.len(), 1);
        assert_eq!(cleared.depth, None);
    }
}
