//! What work in each sga resource state does to a resource, in Metal's terms: the stages it
//! runs in and whether it writes. This is the Metal path's whole knowledge of the states; it
//! holds no value of any other graphics API.
//!
//! WRITTEN DOWN, NOT DERIVED. The states are the meaning of sga's enum, not a place in the
//! image, but they were learned from the one build that was mapped. `tests/real_game_answers.rs`
//! checks every entry against what the game's own two state functions say about that state.
use crate::sga::{Plane, ResourceState};
use graphics_layer_metal::stages::Stages;

/// What work in a state does to a part of a resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateUse {
    pub stages: Stages,
    pub writes: bool,
}

/// The use on the first plane and on the stencil plane.
type UsePerPlane = [Option<StateUse>; 2];

const fn read_in(stages: Stages) -> Option<StateUse> {
    Some(StateUse { stages, writes: false })
}

const fn written_in(stages: Stages) -> Option<StateUse> {
    Some(StateUse { stages, writes: true })
}

const fn on_both_planes(state_use: Option<StateUse>) -> UsePerPlane {
    [state_use, state_use]
}

/// The game lets a context of the graphics queue read such a resource before rasterisation too;
/// a context of an async queue only dispatches, and the next command narrows the stages.
const SHADING_BEFORE_RASTERISATION: Stages = Stages::DISPATCH.with(Stages::GEOMETRY);
const INDIRECT_ARGUMENT_STAGES: Stages = Stages::GEOMETRY.with(Stages::DISPATCH);
/// Anything may happen in this state, writes included.
const ANY_USE: UsePerPlane = on_both_planes(written_in(Stages::ALL));
/// No work can use the resource in this state.
const NO_USE: UsePerPlane = on_both_planes(None);

/// The states the layer knows are the numbers below this.
pub const KNOWN_STATE_COUNT: usize = 0x23;

/// Indexed by state number.
const STATE_USES: [UsePerPlane; KNOWN_STATE_COUNT] = [
    /* 0x00 */ ANY_USE,
    /* 0x01 shader read */ on_both_planes(read_in(Stages::SHADING)),
    /* 0x02 compute read */ on_both_planes(read_in(SHADING_BEFORE_RASTERISATION)),
    /* 0x03 */ ANY_USE,
    /* 0x04 */ ANY_USE,
    /* 0x05 shader write */ on_both_planes(written_in(Stages::SHADING)),
    /* 0x06 indirect arguments */ on_both_planes(read_in(INDIRECT_ARGUMENT_STAGES)),
    /* 0x07 */ on_both_planes(read_in(Stages::SHADING)),
    /* 0x08 index buffer */ on_both_planes(read_in(Stages::GEOMETRY)),
    /* 0x09 vertex buffer */ on_both_planes(read_in(Stages::GEOMETRY)),
    /* 0x0a */ on_both_planes(read_in(Stages::SHADING)),
    /* 0x0b */ on_both_planes(read_in(Stages::SHADING)),
    /* 0x0c */ ANY_USE,
    /* 0x0d */ ANY_USE,
    /* 0x0e render target */ on_both_planes(written_in(Stages::FRAGMENT)),
    /* 0x0f depth and stencil written */ on_both_planes(written_in(Stages::FRAGMENT)),
    /* 0x10 depth and stencil tested */ on_both_planes(read_in(Stages::FRAGMENT)),
    /* 0x11 depth tested, stencil written */ [read_in(Stages::FRAGMENT), written_in(Stages::FRAGMENT)],
    /* 0x12 depth written, stencil tested */ [written_in(Stages::FRAGMENT), read_in(Stages::FRAGMENT)],
    /* 0x13 tested and read by shaders */ on_both_planes(read_in(Stages::SHADING)),
    /* 0x14 depth read by shaders, stencil written */ [read_in(Stages::SHADING), written_in(Stages::FRAGMENT)],
    /* 0x15 depth written, stencil read by shaders */ [written_in(Stages::FRAGMENT), read_in(Stages::SHADING)],
    /* 0x16 */ NO_USE,
    /* 0x17 shading rate */ on_both_planes(read_in(Stages::FRAGMENT)),
    /* 0x18 copy source */ on_both_planes(read_in(Stages::BLIT)),
    /* 0x19 copy destination */ on_both_planes(written_in(Stages::BLIT)),
    /* 0x1a copy source */ on_both_planes(read_in(Stages::BLIT)),
    /* 0x1b copy destination */ on_both_planes(written_in(Stages::BLIT)),
    /* 0x1c end of life */ NO_USE,
    /* 0x1d render target */ on_both_planes(written_in(Stages::FRAGMENT)),
    /* 0x1e depth and stencil written */ on_both_planes(written_in(Stages::FRAGMENT)),
    /* 0x1f */ ANY_USE,
    /* 0x20 resolve source */ on_both_planes(read_in(Stages::FRAGMENT)),
    /* 0x21 resolve destination */ on_both_planes(written_in(Stages::FRAGMENT)),
    /* 0x22 */ ANY_USE,
];

/// What a state lets work do, or nothing when no work can use the resource in it (or the
/// state is not one the layer knows).
pub fn use_in_state(state: ResourceState, plane: Plane) -> Option<StateUse> {
    STATE_USES.get(usize::from(state.0))?[plane as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_name_the_stages_where_metal_does_the_work() {
        const RENDER_TARGET: ResourceState = ResourceState(0x0e);
        assert_eq!(use_in_state(RENDER_TARGET, Plane::First), written_in(Stages::FRAGMENT));
        assert_eq!(
            use_in_state(ResourceState::COMPUTE_READ, Plane::First),
            read_in(SHADING_BEFORE_RASTERISATION)
        );
        assert_eq!(use_in_state(ResourceState::END_OF_LIFE, Plane::First), None);
    }

    #[test]
    fn an_unknown_state_has_no_use() {
        assert_eq!(use_in_state(ResourceState(STATE_USES.len() as u8), Plane::First), None);
        assert_eq!(use_in_state(ResourceState(u8::MAX), Plane::Stencil), None);
    }

    #[test]
    fn the_stencil_plane_can_differ_from_the_first() {
        const DEPTH_TESTED_STENCIL_WRITTEN: ResourceState = ResourceState(0x11);
        let first = use_in_state(DEPTH_TESTED_STENCIL_WRITTEN, Plane::First).unwrap();
        let stencil = use_in_state(DEPTH_TESTED_STENCIL_WRITTEN, Plane::Stencil).unwrap();
        assert!(!first.writes && stencil.writes);
    }
}
