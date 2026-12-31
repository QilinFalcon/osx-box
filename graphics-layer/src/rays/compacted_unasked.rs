//! Bottom levels the game never refits and did not ask to compact are compacted all the same: 158 MiB of them
//! stood in the city as the smaller console (flight s34-1), at the size of their build.
//!
//! Such a build has the GPU write its compacted size into the pool. Once the list of the build has run, a later
//! call of the game's copies the structure into one of that size, which stands at the game's address from then
//! on. A top level names a bottom level by its structure, so the next build of a top level the game asks for
//! finds other bytes and builds it anew.
//!
//! The old structure goes when nothing can name it any more: every top level that stands has been built since
//! the replacement, and the lists recorded by then have run. A top level the game never builds again keeps it.
//! `GRAPHICS_LAYER_RAYS_COMPACT_UNASKED=0` leaves them as they are built.

use super::base::{Base, Moment};
use super::builder::Rays;
use super::piece_of_work::PieceOfWork;
use super::structures::BottomLevel;
use graphics_layer_metal::fast_hash::Map as HashMap;
use graphics_layer_metal::ray_structures::StructureHandle;
use graphics_layer_metal::ray_words::RayCommand;
use std::collections::VecDeque;
use std::sync::OnceLock;

/// Copies recorded in one call of the game's at most: each costs the GPU a pass over the structure.
const MOST_IN_A_CALL: usize = 8;
/// A structure the copy would not make smaller by at least this part stays.
const LEAST_PART_SAVED: u64 = 8;

pub(super) fn is_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    // Not in the tests of the builds, which count what a build records.
    *ON.get_or_init(|| !cfg!(test) && std::env::var("GRAPHICS_LAYER_RAYS_COMPACT_UNASKED").map_or(true, |said| said != "0"))
}

#[derive(Default)]
pub(super) struct CompactedUnasked {
    /// The game's address, the revision built, and the moment after its build, oldest first.
    waiting: VecDeque<(u64, u64, Moment)>,
    /// How many bottom levels were replaced so far.
    replacements: u64,
    /// Old structures, each with the count of replacements that includes its own, oldest first.
    held: VecDeque<(StructureHandle, u64)>,
    /// Of each top level, by the game's address, the count of replacements at its last build.
    top_levels_built_at: HashMap<u64, u64>,
    pub(super) compacted: u64,
    pub(super) bytes_saved: u64,
}

impl Rays {
    /// A bottom level that is never refitted was built with a slot for its compacted size.
    pub(super) fn may_be_compacted_unasked(&mut self, game_address: u64, revision: u64, after: Moment) {
        self.unasked.waiting.push_back((game_address, revision, after));
    }

    /// The top level at `game_address` names the bottom levels that stand now: built of them, or left as it is
    /// because it already was. Old structures no standing top level can name go after the lists recorded so far.
    pub(super) fn a_top_level_is_built(&mut self, base: &mut (impl Base + ?Sized), game_address: u64) {
        let unasked = &mut self.unasked;
        unasked.top_levels_built_at.insert(game_address, unasked.replacements);
        if unasked.held.is_empty() {
            return;
        }
        let standing: HashMap<u64, u64> = self
            .structures
            .top_levels()
            .map(|(address, _)| (address, unasked.top_levels_built_at.get(&address).copied().unwrap_or(0)))
            .collect();
        let oldest_build = standing.values().copied().min().unwrap_or(u64::MAX);
        unasked.top_levels_built_at = standing;
        while let Some((old, _)) = unasked.held.pop_front_if(|(_, replaced_at)| *replaced_at <= oldest_build) {
            let after = base.moment();
            self.structures.structure_goes(old, after);
        }
    }

    /// Records the copies of those whose size the GPU has written, before the builds of the call in hand.
    pub(super) fn compact_what_is_ready(&mut self, base: &mut (impl Base + ?Sized), piece: &mut PieceOfWork) {
        let run = base.lists_run_up_to();
        for _ in 0..MOST_IN_A_CALL {
            let Some((game_address, revision, _)) = self.unasked.waiting.pop_front_if(|(_, _, after)| *after <= run) else {
                break;
            };
            // Built again, copied over or gone since: that one is not this.
            let Some(standing) = self.structures.bottom_level_at(game_address).filter(|standing| standing.revision == revision).cloned() else {
                continue;
            };
            let Some(slot) = standing.compacted_size else {
                continue;
            };
            let written = self.pool.buffer.u64_at(u64::from(slot.offset)).filter(|size| (1..=standing.structure_byte_count).contains(size));
            let Some(byte_count) = written.filter(|size| *size + standing.structure_byte_count / LEAST_PART_SAVED <= standing.structure_byte_count) else {
                continue;
            };
            let Some(structure) = base.make_structure(byte_count) else {
                continue;
            };
            piece.build([RayCommand::CopyStructure {
                source: standing.structure.handle,
                target: structure.handle,
                compacts: true,
            }]);
            let after = base.moment();
            self.pool.ranges.give_back_after(slot, after);
            let compacted = BottomLevel {
                structure,
                structure_byte_count: byte_count,
                compacted_size: None,
                revision: self.structures.next_revision(),
                ..standing.clone()
            };
            self.structures.stands_in_place_of(game_address, compacted);
            self.unasked.replacements += 1;
            self.unasked.held.push_back((standing.structure.handle, self.unasked.replacements));
            self.unasked.compacted += 1;
            self.unasked.bytes_saved += standing.structure_byte_count - byte_count;
        }
    }
}
