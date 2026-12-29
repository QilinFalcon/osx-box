//! The raster and the depth-stencil state of a draw, from the game's numbers to what Metal
//! sets on a render encoder: the depth-stencil state, cull, winding, fill, depth clip and
//! depth bias.
//!
//! A number that is not known here is refused with its value, never given a meaning: the
//! draw is then not the layer's.
use crate::pass::bound::{BoundDepthStencilState, BoundRasterState, BoundStencilFace};
use graphics_layer_metal::render_pass::{
    CompareFunction, CullMode, DepthClip, DepthStencilDescription, FillMode, StencilFace, StencilOperation, Winding,
};

// WRITTEN DOWN, NOT DERIVED. sga's numbers for what a prepared state says: the meaning of its
// enums, not a place in the image. Not seen in the game's code, which only copies them to its
// list: taken from the shape of the states (the list's own description of such a state, byte
// for byte in its order), so they are held to be the list's numbers. A run that compares the
// result with the host's state is what shows them right or wrong.
const FILL_LINES: u8 = 2;
const FILL_SOLID: u8 = 3;
const CULL_NONE: u8 = 1;
const CULL_FRONT: u8 = 2;
const CULL_BACK: u8 = 3;
/// The compares in the order of their numbers, the first being this one.
const FIRST_COMPARE: u8 = 1;
const COMPARES: [CompareFunction; 8] = [
    CompareFunction::Never,
    CompareFunction::Less,
    CompareFunction::Equal,
    CompareFunction::LessEqual,
    CompareFunction::Greater,
    CompareFunction::NotEqual,
    CompareFunction::GreaterEqual,
    CompareFunction::Always,
];
/// What the stencil test can do, in the order of the numbers, the first being this one.
const FIRST_STENCIL_OPERATION: u8 = 1;
const STENCIL_OPERATIONS: [StencilOperation; 8] = [
    StencilOperation::Keep,
    StencilOperation::Zero,
    StencilOperation::Replace,
    StencilOperation::IncrementClamp,
    StencilOperation::DecrementClamp,
    StencilOperation::Invert,
    StencilOperation::IncrementWrap,
    StencilOperation::DecrementWrap,
];

/// A number of a prepared state that has no meaning known here, with the value read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumberNotKnown {
    Fill(u8),
    Cull(u8),
    /// A yes or no that is neither 0 nor 1.
    Winding(u8),
    DepthClip(u8),
    DepthTest(u8),
    DepthWrite(u8),
    StencilTest(u8),
    Compare(u8),
    StencilOperation(u8),
}

/// The planes the depth target of a pass has. A pass without a depth target has neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanesOfTheDepthTarget {
    pub depth: bool,
    pub stencil: bool,
}

/// What Metal sets on a render encoder for a draw's raster and depth-stencil state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedStateTold {
    pub depth_stencil: DepthStencilDescription,
    pub cull_mode: CullMode,
    pub front_facing: Winding,
    pub fill_mode: FillMode,
    pub depth_clip: DepthClip,
    /// Depth bias, slope scale, clamp.
    pub depth_bias: [f32; 3],
}

fn yes_or_no(number: u8, not_known: fn(u8) -> NumberNotKnown) -> Result<bool, NumberNotKnown> {
    match number {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(not_known(other)),
    }
}

fn compare(number: u8) -> Result<CompareFunction, NumberNotKnown> {
    number
        .checked_sub(FIRST_COMPARE)
        .and_then(|place| COMPARES.get(usize::from(place)).copied())
        .ok_or(NumberNotKnown::Compare(number))
}

fn stencil_operation(number: u8) -> Result<StencilOperation, NumberNotKnown> {
    number
        .checked_sub(FIRST_STENCIL_OPERATION)
        .and_then(|place| STENCIL_OPERATIONS.get(usize::from(place)).copied())
        .ok_or(NumberNotKnown::StencilOperation(number))
}

fn stencil_face(face: &BoundStencilFace, read_mask: u8, write_mask: u8) -> Result<StencilFace, NumberNotKnown> {
    Ok(StencilFace {
        when_the_stencil_test_fails: stencil_operation(face.when_the_stencil_test_fails)?,
        when_the_depth_test_fails: stencil_operation(face.when_the_depth_test_fails)?,
        when_both_pass: stencil_operation(face.when_both_pass)?,
        compare: compare(face.compare)?,
        read_mask: u32::from(read_mask),
        write_mask: u32::from(write_mask),
    })
}

/// The depth-stencil state Metal is asked for. With the depth test off nothing is compared
/// and nothing written, whatever the state's other bytes say; with the stencil test off its
/// faces and masks are not looked at. A test of a plane the pass has no target for is off: there
/// is nothing to test against and nothing to write.
pub fn depth_stencil_told(
    state: &BoundDepthStencilState,
    planes: PlanesOfTheDepthTarget,
) -> Result<DepthStencilDescription, NumberNotKnown> {
    let (depth_compare, depth_write) = match yes_or_no(state.depth_test, NumberNotKnown::DepthTest)? && planes.depth {
        false => (CompareFunction::Always, false),
        true => (
            compare(state.depth_compare)?,
            yes_or_no(state.depth_write, NumberNotKnown::DepthWrite)?,
        ),
    };
    let face = |face: &BoundStencilFace| stencil_face(face, state.stencil_read_mask, state.stencil_write_mask);
    let (front, back) = match yes_or_no(state.stencil_test, NumberNotKnown::StencilTest)? && planes.stencil {
        false => (None, None),
        true => (Some(face(&state.front)?), Some(face(&state.back)?)),
    };
    Ok(DepthStencilDescription {
        depth_compare,
        depth_write,
        front,
        back,
    })
}

/// Everything Metal sets on the encoder for the two states of a draw.
///
/// The depth bias: the game's is a whole number of the smallest steps the depth target can
/// tell apart, with a float for the slope and one for the clamp; Metal's three floats mean
/// the same, so the numbers go over as they are.
pub fn fixed_state_told(
    raster: &BoundRasterState,
    depth_stencil: &BoundDepthStencilState,
    planes: PlanesOfTheDepthTarget,
) -> Result<FixedStateTold, NumberNotKnown> {
    Ok(FixedStateTold {
        depth_stencil: depth_stencil_told(depth_stencil, planes)?,
        cull_mode: match raster.cull {
            CULL_NONE => CullMode::None,
            CULL_FRONT => CullMode::Front,
            CULL_BACK => CullMode::Back,
            other => return Err(NumberNotKnown::Cull(other)),
        },
        front_facing: match yes_or_no(raster.front_is_counter_clockwise, NumberNotKnown::Winding)? {
            true => Winding::CounterClockwise,
            false => Winding::Clockwise,
        },
        fill_mode: match raster.fill {
            FILL_SOLID => FillMode::Fill,
            FILL_LINES => FillMode::Lines,
            other => return Err(NumberNotKnown::Fill(other)),
        },
        depth_clip: match yes_or_no(raster.depth_clip, NumberNotKnown::DepthClip)? {
            true => DepthClip::Clip,
            false => DepthClip::Clamp,
        },
        depth_bias: [f32::from(raster.depth_bias), raster.depth_bias_slope_scale, raster.depth_bias_clamp],
    })
}

/// For tests elsewhere: prepared states of a draw that tests nothing and culls nothing.
#[cfg(test)]
pub fn prepared_states_that_test_nothing() -> crate::pass::bound::BoundPreparedStates {
    let face = BoundStencilFace {
        when_the_stencil_test_fails: FIRST_STENCIL_OPERATION,
        when_the_depth_test_fails: FIRST_STENCIL_OPERATION,
        when_both_pass: FIRST_STENCIL_OPERATION,
        compare: FIRST_COMPARE,
    };
    crate::pass::bound::BoundPreparedStates {
        raster: BoundRasterState {
            fill: FILL_SOLID,
            cull: CULL_NONE,
            front_is_counter_clockwise: 0,
            depth_bias: 0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_scale: 0.0,
            depth_clip: 1,
        },
        depth_stencil: BoundDepthStencilState {
            depth_test: 0,
            depth_write: 0,
            depth_compare: FIRST_COMPARE,
            stencil_test: 0,
            stencil_read_mask: 0,
            stencil_write_mask: 0,
            front: face,
            back: face,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEEPS: BoundStencilFace = BoundStencilFace {
        when_the_stencil_test_fails: 1,
        when_the_depth_test_fails: 1,
        when_both_pass: 1,
        compare: 8,
    };
    const RASTER: BoundRasterState = BoundRasterState {
        fill: FILL_SOLID,
        cull: CULL_BACK,
        front_is_counter_clockwise: 0,
        depth_bias: 0,
        depth_bias_clamp: 0.0,
        depth_bias_slope_scale: 0.0,
        depth_clip: 1,
    };
    const BOTH_PLANES: PlanesOfTheDepthTarget = PlanesOfTheDepthTarget {
        depth: true,
        stencil: true,
    };
    const DEPTH_STENCIL: BoundDepthStencilState = BoundDepthStencilState {
        depth_test: 1,
        depth_write: 1,
        depth_compare: 7,
        stencil_test: 0,
        stencil_read_mask: 0xff,
        stencil_write_mask: 0xff,
        front: KEEPS,
        back: KEEPS,
    };

    #[test]
    fn a_plain_state_is_told_in_metals_words() {
        assert_eq!(
            fixed_state_told(&RASTER, &DEPTH_STENCIL, BOTH_PLANES),
            Ok(FixedStateTold {
                depth_stencil: DepthStencilDescription {
                    depth_compare: CompareFunction::GreaterEqual,
                    depth_write: true,
                    front: None,
                    back: None,
                },
                cull_mode: CullMode::Back,
                front_facing: Winding::Clockwise,
                fill_mode: FillMode::Fill,
                depth_clip: DepthClip::Clip,
                depth_bias: [0.0, 0.0, 0.0],
            })
        );
    }

    #[test]
    fn every_number_of_the_raster_state_has_its_word() {
        let told = |raster: BoundRasterState| fixed_state_told(&raster, &DEPTH_STENCIL, BOTH_PLANES).unwrap();
        assert_eq!(told(BoundRasterState { cull: CULL_NONE, ..RASTER }).cull_mode, CullMode::None);
        assert_eq!(
            told(BoundRasterState {
                cull: CULL_FRONT,
                ..RASTER
            })
            .cull_mode,
            CullMode::Front
        );
        assert_eq!(
            told(BoundRasterState {
                fill: FILL_LINES,
                ..RASTER
            })
            .fill_mode,
            FillMode::Lines
        );
        let counter_clockwise = BoundRasterState {
            front_is_counter_clockwise: 1,
            ..RASTER
        };
        assert_eq!(told(counter_clockwise).front_facing, Winding::CounterClockwise);
        assert_eq!(told(BoundRasterState { depth_clip: 0, ..RASTER }).depth_clip, DepthClip::Clamp);
        let biased = BoundRasterState {
            depth_bias: -3,
            depth_bias_clamp: 0.5,
            depth_bias_slope_scale: 2.0,
            ..RASTER
        };
        assert_eq!(told(biased).depth_bias, [-3.0, 2.0, 0.5]);
    }

    #[test]
    fn without_the_depth_test_nothing_is_compared_or_written_whatever_else_the_state_says() {
        let off = BoundDepthStencilState {
            depth_test: 0,
            depth_compare: 99,
            depth_write: 1,
            ..DEPTH_STENCIL
        };
        let told = depth_stencil_told(&off, BOTH_PLANES).unwrap();
        assert_eq!((told.depth_compare, told.depth_write), (CompareFunction::Always, false));
    }

    #[test]
    fn the_stencil_test_gives_both_faces_the_states_masks() {
        let front = BoundStencilFace {
            when_the_stencil_test_fails: 2,
            when_the_depth_test_fails: 4,
            when_both_pass: 3,
            compare: 3,
        };
        let back = BoundStencilFace {
            when_the_stencil_test_fails: 6,
            when_the_depth_test_fails: 7,
            when_both_pass: 8,
            compare: 6,
        };
        let on = BoundDepthStencilState {
            stencil_test: 1,
            stencil_read_mask: 0x0f,
            stencil_write_mask: 0xf0,
            front,
            back,
            ..DEPTH_STENCIL
        };
        let told = depth_stencil_told(&on, BOTH_PLANES).unwrap();
        assert_eq!(
            told.front,
            Some(StencilFace {
                when_the_stencil_test_fails: StencilOperation::Zero,
                when_the_depth_test_fails: StencilOperation::IncrementClamp,
                when_both_pass: StencilOperation::Replace,
                compare: CompareFunction::Equal,
                read_mask: 0x0f,
                write_mask: 0xf0,
            })
        );
        assert_eq!(
            told.back,
            Some(StencilFace {
                when_the_stencil_test_fails: StencilOperation::Invert,
                when_the_depth_test_fails: StencilOperation::IncrementWrap,
                when_both_pass: StencilOperation::DecrementWrap,
                compare: CompareFunction::NotEqual,
                read_mask: 0x0f,
                write_mask: 0xf0,
            })
        );
        // With the test off the faces are not looked at, whatever they hold.
        let off = BoundStencilFace { compare: 0, ..front };
        assert_eq!(
            depth_stencil_told(
                &BoundDepthStencilState {
                    front: off,
                    ..DEPTH_STENCIL
                },
                BOTH_PLANES
            )
            .map(|told| told.front),
            Ok(None)
        );
    }

    #[test]
    fn a_test_of_a_plane_the_pass_has_no_target_for_is_off() {
        let both_tests = BoundDepthStencilState {
            stencil_test: 1,
            ..DEPTH_STENCIL
        };
        let told = |depth, stencil| depth_stencil_told(&both_tests, PlanesOfTheDepthTarget { depth, stencil }).unwrap();
        let nothing_tested = DepthStencilDescription {
            depth_compare: CompareFunction::Always,
            depth_write: false,
            front: None,
            back: None,
        };
        assert_eq!(told(false, false), nothing_tested);
        // Depth alone: the depth test stays, the stencil test is off.
        let depth_alone = told(true, false);
        assert_eq!(
            (depth_alone.depth_compare, depth_alone.depth_write),
            (CompareFunction::GreaterEqual, true)
        );
        assert_eq!(depth_alone.front, None);
        assert!(told(true, true).front.is_some());
    }

    #[test]
    fn a_number_outside_the_known_ones_is_refused_with_its_value() {
        let raster = |raster: BoundRasterState| fixed_state_told(&raster, &DEPTH_STENCIL, BOTH_PLANES);
        assert_eq!(raster(BoundRasterState { fill: 0, ..RASTER }), Err(NumberNotKnown::Fill(0)));
        assert_eq!(raster(BoundRasterState { fill: 4, ..RASTER }), Err(NumberNotKnown::Fill(4)));
        assert_eq!(raster(BoundRasterState { cull: 0, ..RASTER }), Err(NumberNotKnown::Cull(0)));
        assert_eq!(raster(BoundRasterState { cull: 4, ..RASTER }), Err(NumberNotKnown::Cull(4)));
        let winding = BoundRasterState {
            front_is_counter_clockwise: 2,
            ..RASTER
        };
        assert_eq!(raster(winding), Err(NumberNotKnown::Winding(2)));
        assert_eq!(
            raster(BoundRasterState { depth_clip: 7, ..RASTER }),
            Err(NumberNotKnown::DepthClip(7))
        );
        let depth = |state: BoundDepthStencilState| depth_stencil_told(&state, BOTH_PLANES);
        assert_eq!(
            depth(BoundDepthStencilState {
                depth_test: 2,
                ..DEPTH_STENCIL
            }),
            Err(NumberNotKnown::DepthTest(2))
        );
        assert_eq!(
            depth(BoundDepthStencilState {
                depth_write: 3,
                ..DEPTH_STENCIL
            }),
            Err(NumberNotKnown::DepthWrite(3))
        );
        assert_eq!(
            depth(BoundDepthStencilState {
                depth_compare: 0,
                ..DEPTH_STENCIL
            }),
            Err(NumberNotKnown::Compare(0))
        );
        assert_eq!(
            depth(BoundDepthStencilState {
                depth_compare: 9,
                ..DEPTH_STENCIL
            }),
            Err(NumberNotKnown::Compare(9))
        );
        assert_eq!(
            depth(BoundDepthStencilState {
                stencil_test: 5,
                ..DEPTH_STENCIL
            }),
            Err(NumberNotKnown::StencilTest(5))
        );
        let with_stencil = BoundDepthStencilState {
            stencil_test: 1,
            back: BoundStencilFace {
                when_both_pass: 9,
                ..KEEPS
            },
            ..DEPTH_STENCIL
        };
        assert_eq!(depth(with_stencil), Err(NumberNotKnown::StencilOperation(9)));
    }
}
