//! What the builder's calls that belong together record into one list, as one piece of work.
//!
//! The game hands the console's builder up to sixteen structures a call, lets them be built side
//! by side, and puts one barrier behind all calls of one of its functions. So the structures of
//! a piece name nothing of each other, and the only order inside it is ours: the triangles
//! are made, then everything is built, then the compacted sizes are written. Each of the three
//! waits once for all of the one before. A wait for each structure would keep the GPU at one
//! small build at a time.
//!
//! **Scratch** is handed out by a running sum. Used up, it starts again behind the builds that
//! have it.

use super::base::{Base, ListOfTheGame};
use super::builder::barrier;
use super::refusal::Refusal;
use super::sizes::SCRATCH_STEP_BYTE_COUNT;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::{BarrierScope, Command};
use graphics_layer_metal::ray_structures::StructureHandle;
use graphics_layer_metal::ray_words::{RayCommand, Scratch};
use graphics_layer_metal::stages::Stages;

#[derive(Default)]
pub(super) struct PieceOfWork {
    /// Copies between buffers that nothing of the piece reads.
    copies: Vec<Command>,
    triangles: Vec<RayCommand>,
    builds: Vec<RayCommand>,
    sizes_to_write: Vec<RayCommand>,
    scratch_byte_count_used: u64,
}

impl PieceOfWork {
    pub(super) fn copy(&mut self, copy: Command) {
        self.copies.push(copy);
    }

    pub(super) fn make_triangles(&mut self, made: RayCommand) {
        self.triangles.push(made);
    }

    /// A build, with its geometries in front, a copy of a structure, or a save or load of one as bytes.
    pub(super) fn build(&mut self, commands: impl IntoIterator<Item = RayCommand>) {
        self.builds.extend(commands);
    }

    pub(super) fn write_the_compacted_size(&mut self, structure: StructureHandle, at: GpuAddress) {
        self.sizes_to_write.push(RayCommand::WriteCompactedSize { structure, at });
    }

    /// A size the GPU writes behind the builds of the piece, of something one of them made.
    pub(super) fn write_behind_the_builds(&mut self, size: RayCommand) {
        self.sizes_to_write.push(size);
    }

    /// `byte_count` bytes of `whole` for the next build.
    pub(super) fn scratch(
        &mut self,
        base: &mut (impl Base + ?Sized),
        list: ListOfTheGame,
        whole: Scratch,
        byte_count: u64,
    ) -> Result<Scratch, Refusal> {
        let step_count = byte_count
            .max(1)
            .checked_next_multiple_of(SCRATCH_STEP_BYTE_COUNT)
            .filter(|step_count| *step_count <= whole.byte_count)
            .ok_or(Refusal::ScratchTooSmall)?;
        if self.scratch_byte_count_used + step_count > whole.byte_count {
            self.record_the_builds(base, list);
            base.record(list, builds_wait_for_builds());
            self.scratch_byte_count_used = 0;
        }
        let scratch = Scratch {
            address: whole.address.offset_by(self.scratch_byte_count_used),
            byte_count: step_count,
        };
        self.scratch_byte_count_used += step_count;
        Ok(scratch)
    }

    fn record_the_builds(&mut self, base: &mut (impl Base + ?Sized), list: ListOfTheGame) {
        for copy in self.copies.drain(..) {
            base.record(list, copy);
        }
        if !self.triangles.is_empty() {
            for made in self.triangles.drain(..) {
                base.record(list, Command::Ray(made));
            }
            base.record(
                list,
                barrier(BarrierScope::EncoderToEncoder, Stages::DISPATCH, Stages::ACCELERATION_STRUCTURE),
            );
        }
        for build in self.builds.drain(..) {
            base.record(list, Command::Ray(build));
        }
    }

    /// Everything of the piece into the list, in its order.
    pub(super) fn record(mut self, base: &mut (impl Base + ?Sized), list: ListOfTheGame) {
        self.record_the_builds(base, list);
        if !self.sizes_to_write.is_empty() {
            base.record(list, builds_wait_for_builds());
            for size in self.sizes_to_write {
                base.record(list, Command::Ray(size));
            }
        }
    }
}

/// Also a compacted size is written by the stage that builds.
fn builds_wait_for_builds() -> Command {
    barrier(
        BarrierScope::EncoderToEncoder,
        Stages::ACCELERATION_STRUCTURE,
        Stages::ACCELERATION_STRUCTURE,
    )
}
