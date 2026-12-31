//! What the dispatches of a run write, so that a dispatch waits for the ones before it where
//! the console's order decides what is left in memory.
//!
//! On the console the dispatches of a list run in the order recorded. The game counts on that
//! where it puts no barrier of its own: it clears the histogram of the exposure with one
//! program and counts into it with the next (`ClearHistogramDepthWeightedCS`, then
//! `ComputeSceneHistogramDepthWeightedCS`, seen on 31 Dec with no order asked between them).
//! Metal runs the dispatches between two barriers side by side, so there the layer says the
//! order itself.
//!
//! The one meeting that waits: a program whose instructions change what stands in a thing (an
//! atomic instruction) writes what another program only stores into, or the other way round.
//! What is left then depends on which ran first, whatever parts of the thing the two touch.
//! Everything else runs side by side, as the game sends it:
//! - programs that all change what stands leave the same in any order (sums, the greatest);
//! - programs that all store into one thing are sent for different parts of it (a tile, a
//!   light, a bin of rays), hundreds a frame;
//! - a read of what was written, and a write of what was read: the game puts its own barrier
//!   where it wants the new, and at the grain of whole buffers nearly every dispatch reads
//!   what another wrote (the game's pools are one buffer of 174 MB).
//! Waiting for all of these was measured at 17 ms of GPU time a frame on an M6, a wait in front
//! of every dispatch at 18 ms.
//!
//! What a program writes is what the written views of its tables show, of the classes (texture,
//! bytes) it has an instruction to write. A texture is one of the layer's own
//! (`super::textures_in_the_heap`), never bytes a view of a buffer shows, so the two do not
//! meet. What is not known waits: a table in no heap the layer knows that a program has views in.

/// One thing a program writes through a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    /// A texture of one of the layer's owners of textures, by the owner's name and number.
    /// `levels` and `slices`: the first and the count of those a view of it names.
    Texture {
        owner: &'static str,
        number: u64,
        levels: [u32; 2],
        slices: [u32; 2],
    },
    /// Bytes at the game's own addresses.
    Bytes { first: u64, count: u64 },
    /// Bytes that have only an address for the GPU.
    BytesOfTheLayer { first: u64, count: u64 },
}

impl Reached {
    /// A texture whose views do not say parts: all of it.
    pub fn whole_texture(owner: &'static str, number: u64) -> Reached {
        Reached::Texture {
            owner,
            number,
            levels: [0, u32::MAX],
            slices: [0, u32::MAX],
        }
    }

    fn is_a_texture(self) -> bool {
        matches!(self, Reached::Texture { .. })
    }

    /// Whether the two may be the same memory.
    fn may_be(self, other: Reached) -> bool {
        let overlap = |a: u64, a_count: u64, b: u64, b_count: u64| a < b.saturating_add(b_count) && b < a.saturating_add(a_count);
        match (self, other) {
            (
                Reached::Texture { owner, number, levels, slices },
                Reached::Texture {
                    owner: other_owner,
                    number: other_number,
                    levels: other_levels,
                    slices: other_slices,
                },
            ) => {
                let parts_overlap = |a: [u32; 2], b: [u32; 2]| overlap(a[0].into(), a[1].into(), b[0].into(), b[1].into());
                owner == other_owner && number == other_number && parts_overlap(levels, other_levels) && parts_overlap(slices, other_slices)
            }
            (Reached::Bytes { first, count }, Reached::Bytes { first: other_first, count: other_count })
            | (Reached::BytesOfTheLayer { first, count }, Reached::BytesOfTheLayer { first: other_first, count: other_count }) => {
                overlap(first, count, other_first, other_count)
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Written {
    what: Reached,
    /// The program that wrote it; 0 while the writes are of one dispatch.
    by: u64,
    /// The program may change what stands there, not only store over it.
    changes_what_stands: bool,
}

/// What one dispatch, or all since the last wait, write.
#[derive(Clone, Debug, Default)]
pub struct Writes {
    written: Vec<Written>,
    /// Something of it is not known: it meets everything.
    not_known: bool,
}

impl Writes {
    /// Through a written view. Until `of_a_program_that` says otherwise, the program may change
    /// what stands there.
    pub fn writes(&mut self, what: Reached) {
        self.written_by(Written { what, by: 0, changes_what_stands: true });
    }

    fn written_by(&mut self, written: Written) {
        if !self.written.contains(&written) {
            self.written.push(written);
        }
    }

    /// A written view says that the program may write through it, not that it does. Of each
    /// class, textures first and then bytes: whether the program has an instruction that writes
    /// it at all, and one that changes what stands in it.
    pub fn of_a_program_that(&mut self, writes: [bool; 2], changes_what_stands: [bool; 2]) {
        let class = |what: Reached| usize::from(!what.is_a_texture());
        self.written.retain(|written| writes[class(written.what)]);
        for written in &mut self.written {
            written.changes_what_stands = changes_what_stands[class(written.what)];
        }
    }

    pub fn is_not_known(&mut self) {
        self.not_known = true;
    }

    fn is_empty(&self) -> bool {
        !self.not_known && self.written.is_empty()
    }

    /// Whether a dispatch of `program` with these writes has to wait for the dispatches that
    /// wrote `before`.
    pub fn wait_for(&self, program: u64, before: &Writes) -> bool {
        if before.is_empty() || self.is_empty() {
            return false;
        }
        self.not_known || before.not_known || self.written.iter().any(|mine| before.written.iter().any(|theirs| mine.waits_for(program, theirs)))
    }

    /// The dispatch of `program` with the writes `other` runs beside the ones this holds.
    pub fn take_in(&mut self, program: u64, other: &Writes) {
        self.not_known |= other.not_known;
        for written in &other.written {
            self.written_by(Written { by: program, ..*written });
        }
    }

    pub fn clear(&mut self) {
        self.written.clear();
        self.not_known = false;
    }
}

impl Written {
    fn waits_for(&self, program: u64, theirs: &Written) -> bool {
        theirs.by != program && self.changes_what_stands != theirs.changes_what_stands && self.what.may_be(theirs.what)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [u32; 2] = [0, u32::MAX];
    const OWN: Reached = Reached::Texture {
        owner: "own",
        number: 1,
        levels: ALL,
        slices: ALL,
    };
    const OTHER_OWN: Reached = Reached::Texture {
        owner: "own",
        number: 2,
        levels: ALL,
        slices: ALL,
    };
    const CLEAR: u64 = 1;
    const FILL: u64 = 2;

    fn counts_into(written: &[Reached]) -> Writes {
        let mut writes = Writes::default();
        written.iter().for_each(|what| writes.writes(*what));
        writes
    }

    fn stores_into(written: &[Reached]) -> Writes {
        let mut writes = counts_into(written);
        writes.of_a_program_that([true; 2], [false; 2]);
        writes
    }

    /// What stands after one dispatch of `program` with `writes`.
    fn after(program: u64, writes: &Writes) -> Writes {
        let mut since = Writes::default();
        since.take_in(program, writes);
        since
    }

    #[test]
    fn the_counting_waits_for_the_clear_and_a_clear_for_the_counting() {
        assert!(counts_into(&[OWN]).wait_for(FILL, &after(CLEAR, &stores_into(&[OWN]))));
        assert!(stores_into(&[OWN]).wait_for(CLEAR, &after(FILL, &counts_into(&[OWN]))));
    }

    #[test]
    fn programs_that_all_count_or_all_store_run_side_by_side() {
        assert!(!counts_into(&[OWN]).wait_for(FILL, &after(CLEAR, &counts_into(&[OWN]))));
        assert!(!stores_into(&[OWN]).wait_for(FILL, &after(CLEAR, &stores_into(&[OWN]))));
    }

    #[test]
    fn one_program_sent_again_runs_beside_itself() {
        // Its views of two things, of which its instructions count into one class only.
        let bytes = Reached::Bytes { first: 0x1000, count: 16 };
        let mut both = counts_into(&[OWN, bytes]);
        both.of_a_program_that([true; 2], [false, true]);
        assert!(!both.wait_for(FILL, &after(FILL, &both)));
        assert!(both.wait_for(FILL, &after(CLEAR, &stores_into(&[bytes]))));
        assert!(!both.wait_for(FILL, &after(CLEAR, &stores_into(&[OWN]))));
    }

    #[test]
    fn a_view_of_a_class_the_program_has_no_instruction_to_write_is_no_write() {
        let mut reads_only = counts_into(&[OWN]);
        reads_only.of_a_program_that([false, true], [true; 2]);
        assert!(!reads_only.wait_for(FILL, &after(CLEAR, &stores_into(&[OWN]))));
    }

    #[test]
    fn different_things_and_different_parts_of_one_texture_do_not_meet() {
        assert!(!counts_into(&[OWN]).wait_for(FILL, &after(CLEAR, &stores_into(&[OTHER_OWN]))));
        let part = |levels, slices| Reached::Texture {
            owner: "own",
            number: 1,
            levels,
            slices,
        };
        assert!(!counts_into(&[part([1, 1], ALL)]).wait_for(FILL, &after(CLEAR, &stores_into(&[part([2, 1], ALL)]))));
        assert!(!counts_into(&[part([0, 1], [0, 1])]).wait_for(FILL, &after(CLEAR, &stores_into(&[part([0, 1], [1, 1])]))));
        assert!(counts_into(&[OWN]).wait_for(FILL, &after(CLEAR, &stores_into(&[part([0, 1], [1, 1])]))));
        let bytes = |first| Reached::Bytes { first, count: 0x100 };
        assert!(!counts_into(&[bytes(0x1000)]).wait_for(FILL, &after(CLEAR, &stores_into(&[bytes(0x1100)]))));
        assert!(counts_into(&[bytes(0x1000)]).wait_for(FILL, &after(CLEAR, &stores_into(&[bytes(0x10ff)]))));
    }

    #[test]
    fn a_texture_and_bytes_do_not_meet_nor_bytes_of_the_game_and_of_the_layer() {
        let bytes = Reached::Bytes { first: 0x1000, count: 16 };
        let of_the_layer = Reached::BytesOfTheLayer { first: 0x1000, count: 16 };
        assert!(!counts_into(&[bytes]).wait_for(FILL, &after(CLEAR, &stores_into(&[OWN]))));
        assert!(!counts_into(&[of_the_layer]).wait_for(FILL, &after(CLEAR, &stores_into(&[bytes]))));
        assert!(counts_into(&[of_the_layer]).wait_for(FILL, &after(CLEAR, &stores_into(&[of_the_layer]))));
    }

    #[test]
    fn the_first_dispatch_waits_for_nothing_and_what_is_not_known_waits() {
        let mut not_known = Writes::default();
        not_known.is_not_known();
        assert!(!not_known.wait_for(FILL, &Writes::default()));
        assert!(not_known.wait_for(FILL, &after(CLEAR, &stores_into(&[OWN]))));
        assert!(stores_into(&[OWN]).wait_for(FILL, &after(CLEAR, &not_known)));
    }

    #[test]
    fn what_ran_beside_is_taken_in_and_a_wait_forgets_it() {
        let mut since = after(CLEAR, &stores_into(&[OWN]));
        since.take_in(CLEAR, &stores_into(&[OTHER_OWN]));
        assert!(counts_into(&[OTHER_OWN]).wait_for(FILL, &since));
        since.clear();
        assert!(!counts_into(&[OTHER_OWN]).wait_for(FILL, &since));
    }
}
