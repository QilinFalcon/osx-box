//! The stage barrier rules were first written as `prototypes/first-layer/mtl4_barrier.rs` and tested there against
//! a model of what Metal promises. This runs both versions through the same random lives of a
//! part and requires the same answer at every step.

// The first version stays as it is in layer/: rustfmt must not follow this include and rewrite it.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../prototypes/first-layer/mtl4_barrier.rs"]
mod first_version;

use graphics_layer::sga::{Plane, ResourceState};
use graphics_layer::translation::stage_barriers::{PartHistory, StageBarrier};
use graphics_layer::translation::state_uses::use_in_state;
use graphics_layer_metal::stages::Stages;

const STATE_COUNT: u8 = 0x23;
/// The one state where the versions differ on purpose. The first version took a column of the
/// game's table for the stencil plane that is in truth the graphics queue's; the game's own
/// functions say a graphics context may read such a resource before rasterisation on either
/// plane (`tests/real_game_answers.rs`), and the new table says so too.
const COMPUTE_READ: u8 = 0x02;
const LIFE_COUNT: usize = 20_000;
const STEPS_PER_LIFE: usize = 40;

/// A small generator with a fixed seed, so a failure can be repeated.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % bound
    }
}

fn as_new(barrier: first_version::Barrier) -> StageBarrier {
    if barrier.is_none() {
        return StageBarrier::NONE;
    }
    StageBarrier {
        after_stages: stages(barrier.after),
        before_stages: stages(barrier.before),
        memory_changed_owner: barrier.alias,
    }
}

fn stages(bits: u64) -> Stages {
    let named = [
        Stages::VERTEX,
        Stages::FRAGMENT,
        Stages::OBJECT,
        Stages::MESH,
        Stages::DISPATCH,
        Stages::BLIT,
        Stages::ACCELERATION_STRUCTURE,
    ];
    let rebuilt = named
        .iter()
        .filter(|stage| bits & stage.bits() != 0)
        .fold(Stages::NONE, |all, stage| all | *stage);
    assert_eq!(rebuilt.bits(), bits, "a stage bit without a name");
    rebuilt
}

#[test]
fn every_state_means_the_same_in_both_versions() {
    for state in (0..=u8::MAX).filter(|state| *state != COMPUTE_READ) {
        for (plane, is_stencil) in [(Plane::First, false), (Plane::Stencil, true)] {
            let new = use_in_state(ResourceState(state), plane).map(|state_use| (state_use.stages.bits(), state_use.writes));
            assert_eq!(new, first_version::meaning(state, is_stencil), "state {state:#x}");
        }
    }
}

#[test]
fn compute_read_differs_only_as_meant() {
    const FIRST_VERSION_STENCIL_PLANE: bool = true;
    for plane in Plane::ALL {
        let new = use_in_state(ResourceState(COMPUTE_READ), plane).map(|state_use| (state_use.stages.bits(), state_use.writes));
        assert_eq!(new, first_version::meaning(COMPUTE_READ, FIRST_VERSION_STENCIL_PLANE));
    }
}

/// Any state but the one that differs on purpose.
fn compared_state(sequence: &mut Sequence) -> u8 {
    loop {
        let state = sequence.next(u64::from(STATE_COUNT)) as u8;
        if state != COMPUTE_READ {
            return state;
        }
    }
}

#[test]
fn random_lives_of_a_part_give_the_same_barriers_in_both_versions() {
    let mut sequence = Sequence(0x5ea5);
    let narrowings = [Stages::ALL, Stages::DISPATCH, Stages::GEOMETRY | Stages::FRAGMENT, Stages::BLIT];
    for _ in 0..LIFE_COUNT {
        let (mut new, mut old) = (PartHistory::default(), first_version::Part::default());
        for _ in 0..STEPS_PER_LIFE {
            match sequence.next(8) {
                0 => {
                    new.work_was_encoded();
                    old.worked();
                }
                1 => assert_eq!(new.end_of_life().bits(), old.end()),
                2 => {
                    let previous_owner = narrowings[sequence.next(narrowings.len() as u64) as usize];
                    new.take_memory_over(previous_owner);
                    old.take_over(previous_owner.bits());
                }
                _ => {
                    let state = compared_state(&mut sequence);
                    let is_stencil = sequence.next(2) == 1;
                    let plane = if is_stencil { Plane::Stencil } else { Plane::First };
                    let narrowing = narrowings[sequence.next(narrowings.len() as u64) as usize];
                    let new_barrier = new.enter_state(ResourceState(state), plane, narrowing);
                    assert_eq!(
                        new_barrier,
                        as_new(old.enter(state, is_stencil, narrowing.bits())),
                        "state {state:#x}"
                    );
                }
            }
        }
    }
}
