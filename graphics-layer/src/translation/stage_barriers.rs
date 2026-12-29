//! Resource states of sga to Metal 4 stage barriers, with no other graphics API in between.
//!
//! Metal has no layouts, and its barriers order only stages in which work was really encoded:
//! they do not chain through an empty stage. So "state before, state after" is not always
//! enough, and each part of a resource remembers who wrote it last and who already waited for
//! that (docs/graphics-interface/layer-spec.md section 58; same rules and results as `prototypes/first-layer/mtl4_barrier.rs`, which
//! `tests/stage_barriers_match_the_first_version.rs` checks).

use super::state_uses::use_in_state;
use crate::sga::{Plane, ResourceState};
use graphics_layer_metal::stages::Stages;

/// One Metal barrier: work in `before_stages` waits for work in `after_stages`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageBarrier {
    pub after_stages: Stages,
    pub before_stages: Stages,
    /// The memory had another owner: the barrier needs Metal's resource-alias option.
    pub memory_changed_owner: bool,
}

impl StageBarrier {
    pub const NONE: StageBarrier = StageBarrier {
        after_stages: Stages::NONE,
        before_stages: Stages::NONE,
        memory_changed_owner: false,
    };

    pub fn is_none(&self) -> bool {
        self.after_stages.is_empty() || self.before_stages.is_empty()
    }

    /// Several parts at one flush become one barrier: never fewer waits than the parts need.
    pub fn join(&mut self, other: StageBarrier) {
        if other.is_none() {
            return;
        }
        self.after_stages |= other.after_stages;
        self.before_stages |= other.before_stages;
        self.memory_changed_owner |= other.memory_changed_owner;
    }
}

/// What has happened to one part (mip, layer, plane) of a resource. The default: never used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartHistory {
    last_writer_stages: Stages,
    reader_stages_since_write: Stages,
    stages_that_waited_for_writer: Stages,
    /// Older work that nothing was ordered behind for sure yet; kept until work is encoded.
    unordered_older_stages: Stages,
    memory_changed_owner: bool,
}

impl PartHistory {
    /// The part is about to be used in `state`. `next_command_stages` are the stages the next
    /// command can use at all (a dispatch: `Stages::DISPATCH`); they narrow "all shading".
    pub fn enter_state(&mut self, state: ResourceState, plane: Plane, next_command_stages: Stages) -> StageBarrier {
        let Some(state_use) = use_in_state(state, plane) else {
            return StageBarrier::NONE;
        };
        let stages = if state_use.stages.intersects(next_command_stages) {
            state_use.stages & next_command_stages
        } else {
            state_use.stages
        };
        let earlier_writers = self.last_writer_stages | self.unordered_older_stages;
        if state_use.writes {
            let after_stages = earlier_writers | self.reader_stages_since_write;
            let barrier = StageBarrier {
                after_stages,
                before_stages: stages,
                memory_changed_owner: self.memory_changed_owner,
            };
            *self = PartHistory {
                last_writer_stages: stages,
                unordered_older_stages: after_stages,
                memory_changed_owner: self.memory_changed_owner && !after_stages.is_empty(),
                ..PartHistory::default()
            };
            return if barrier.is_none() { StageBarrier::NONE } else { barrier };
        }
        let stages_still_to_wait = stages & !self.stages_that_waited_for_writer;
        self.reader_stages_since_write |= stages;
        if earlier_writers.is_empty() || stages_still_to_wait.is_empty() {
            return StageBarrier::NONE;
        }
        self.stages_that_waited_for_writer |= stages_still_to_wait;
        StageBarrier {
            after_stages: earlier_writers,
            before_stages: stages_still_to_wait,
            memory_changed_owner: self.memory_changed_owner,
        }
    }

    /// Work that writes this part was encoded: older work is now ordered behind it.
    pub fn work_was_encoded(&mut self) {
        self.unordered_older_stages = Stages::NONE;
        self.memory_changed_owner = false;
    }

    /// End of life. Returns the stages the next owner of the memory has to wait for.
    pub fn end_of_life(&mut self) -> Stages {
        let all_users = self.last_writer_stages | self.reader_stages_since_write | self.unordered_older_stages;
        *self = PartHistory::default();
        all_users
    }

    /// This part takes its memory over from work in `previous_owner_stages` (what `end_of_life` returned).
    pub fn take_memory_over(&mut self, previous_owner_stages: Stages) {
        if previous_owner_stages.is_empty() {
            return;
        }
        self.unordered_older_stages |= previous_owner_stages;
        self.memory_changed_owner = true;
        self.stages_that_waited_for_writer = Stages::NONE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPUTE_WRITE: ResourceState = ResourceState(0x05);
    const COMPUTE_READ: ResourceState = ResourceState(0x02);
    const RENDER_TARGET: ResourceState = ResourceState(0x0e);
    const SHADER_READ: ResourceState = ResourceState(0x01);

    #[test]
    fn a_first_use_needs_no_barrier() {
        let mut part = PartHistory::default();
        assert!(part.enter_state(RENDER_TARGET, Plane::First, Stages::ALL).is_none());
    }

    #[test]
    fn a_reader_waits_for_the_writer_once_per_stage() {
        let mut part = PartHistory::default();
        part.enter_state(RENDER_TARGET, Plane::First, Stages::ALL);
        part.work_was_encoded();
        let first = part.enter_state(COMPUTE_READ, Plane::First, Stages::DISPATCH);
        assert_eq!(
            first,
            StageBarrier {
                after_stages: Stages::FRAGMENT,
                before_stages: Stages::DISPATCH,
                memory_changed_owner: false
            }
        );
        assert!(
            part.enter_state(COMPUTE_READ, Plane::First, Stages::DISPATCH).is_none(),
            "the dispatch stage already waited"
        );
    }

    #[test]
    fn a_second_reader_waits_for_the_writer_and_not_for_the_first_reader() {
        let mut part = PartHistory::default();
        part.enter_state(RENDER_TARGET, Plane::First, Stages::ALL);
        part.work_was_encoded();
        part.enter_state(COMPUTE_READ, Plane::First, Stages::DISPATCH);
        let second = part.enter_state(SHADER_READ, Plane::First, Stages::FRAGMENT);
        assert_eq!(second.after_stages, Stages::FRAGMENT);
        assert_eq!(second.before_stages, Stages::FRAGMENT);
    }

    #[test]
    fn a_writer_waits_for_the_last_writer_and_all_readers() {
        let mut part = PartHistory::default();
        part.enter_state(RENDER_TARGET, Plane::First, Stages::ALL);
        part.work_was_encoded();
        part.enter_state(SHADER_READ, Plane::First, Stages::GEOMETRY);
        let write = part.enter_state(COMPUTE_WRITE, Plane::First, Stages::DISPATCH);
        assert_eq!(write.after_stages, Stages::FRAGMENT | Stages::GEOMETRY);
        assert_eq!(write.before_stages, Stages::DISPATCH);
    }

    #[test]
    fn a_writer_that_encoded_nothing_does_not_hide_the_one_before_it() {
        let mut part = PartHistory::default();
        part.enter_state(RENDER_TARGET, Plane::First, Stages::ALL);
        part.work_was_encoded();
        part.enter_state(COMPUTE_WRITE, Plane::First, Stages::DISPATCH);
        // No dispatch was encoded. The next reader must still wait for the fragment work.
        let read = part.enter_state(SHADER_READ, Plane::First, Stages::FRAGMENT);
        assert!(read.after_stages.intersects(Stages::FRAGMENT));
    }

    #[test]
    fn the_next_owner_of_the_memory_waits_for_every_earlier_user_with_the_alias_option() {
        let mut old_owner = PartHistory::default();
        old_owner.enter_state(RENDER_TARGET, Plane::First, Stages::ALL);
        old_owner.work_was_encoded();
        old_owner.enter_state(COMPUTE_READ, Plane::First, Stages::DISPATCH);
        let users = old_owner.end_of_life();
        assert_eq!(users, Stages::FRAGMENT | Stages::DISPATCH);
        assert_eq!(old_owner, PartHistory::default());

        let mut new_owner = PartHistory::default();
        new_owner.take_memory_over(users);
        let first_write = new_owner.enter_state(COMPUTE_WRITE, Plane::First, Stages::DISPATCH);
        assert_eq!(
            first_write,
            StageBarrier {
                after_stages: users,
                before_stages: Stages::DISPATCH,
                memory_changed_owner: true
            }
        );
    }

    #[test]
    fn joined_barriers_never_wait_for_less() {
        let mut joined = StageBarrier {
            after_stages: Stages::FRAGMENT,
            before_stages: Stages::DISPATCH,
            memory_changed_owner: false,
        };
        joined.join(StageBarrier::NONE);
        joined.join(StageBarrier {
            after_stages: Stages::BLIT,
            before_stages: Stages::FRAGMENT,
            memory_changed_owner: true,
        });
        assert_eq!(
            joined,
            StageBarrier {
                after_stages: Stages::FRAGMENT | Stages::BLIT,
                before_stages: Stages::DISPATCH | Stages::FRAGMENT,
                memory_changed_owner: true
            }
        );
    }
}
