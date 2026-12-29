//! A structure copied to another address of the game's, compacted where the game asked for
//! that: the size the copy needs is the one the GPU wrote when the source was built.

use super::base::{Base, ListOfTheGame, Moment};
use super::builder::Rays;
use super::builder_formats::CopyMode;
use super::piece_of_work::PieceOfWork;
use super::refusal::Refusal;
use super::structures::{BottomLevel, Structure};
use graphics_layer_metal::list::{BufferBytes, Command};
use graphics_layer_metal::ray_words::RayCommand;

impl Rays {
    /// The game copies the structure at `source` to `target`.
    pub fn copy_called(&mut self, base: &mut (impl Base + ?Sized), list: ListOfTheGame, target: u64, source: u64, mode: CopyMode) {
        self.counts.copy_calls += 1;
        let Some(mut piece) = self.take_the_piece(base, list) else {
            return;
        };
        if let Err(refusal) = self.copy(base, &mut piece, target, source, mode) {
            self.refuse(base, target, refusal);
        }
        self.put_the_piece_back(list, piece);
    }

    fn copy(
        &mut self,
        base: &mut (impl Base + ?Sized),
        piece: &mut PieceOfWork,
        target: u64,
        source: u64,
        mode: CopyMode,
    ) -> Result<(), Refusal> {
        let standing = self
            .structures
            .bottom_level_at(source)
            .filter(|_| source != target)
            .ok_or(Refusal::NothingToCopy)?
            .clone();
        // The size the GPU wrote, if it has: within the structure's own, or it is not one.
        let compacted_byte_count = standing
            .compacted_size
            .filter(|_| mode == CopyMode::Compact)
            .and_then(|slot| self.pool.buffer.u64_at(u64::from(slot.offset)))
            .filter(|byte_count| (1..=standing.structure_byte_count).contains(byte_count));
        let structure_byte_count = compacted_byte_count.unwrap_or(standing.structure_byte_count);
        let triangles = self
            .pool
            .ranges
            .take(u64::from(standing.triangles.byte_count))
            .ok_or(Refusal::PoolFull)?;
        let Some(structure) = base.make_structure(structure_byte_count) else {
            self.pool.ranges.give_back_after(triangles, Moment::BEFORE_ALL_LISTS);
            return Err(Refusal::NoMemory);
        };
        piece.copy(Command::CopyBuffer {
            source: BufferBytes {
                buffer: self.pool.buffer.handle,
                first_byte: u64::from(standing.triangles.offset),
            },
            target: BufferBytes {
                buffer: self.pool.buffer.handle,
                first_byte: u64::from(triangles.offset),
            },
            byte_count: u64::from(standing.triangles.byte_count),
        });
        piece.build([RayCommand::CopyStructure {
            source: standing.structure.handle,
            target: structure.handle,
            compacts: compacted_byte_count.is_some(),
        }]);
        let triangle_count: u64 = standing.geometries.iter().map(|geometry| u64::from(geometry.triangle_count)).sum();
        let copy = BottomLevel {
            structure,
            structure_byte_count,
            triangles,
            compacted_size: None,
            revision: self.structures.next_revision(),
            ..standing
        };
        if let Some(stood) = self.structures.name(target, Structure::Bottom(copy)) {
            let after = base.moment();
            self.structures.let_go_of(&mut self.pool.ranges, stood, after);
        }
        self.counts.copies += 1;
        self.counts.triangles_copied += triangle_count;
        self.counts.compactions += u64::from(compacted_byte_count.is_some());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::base::*;

    use crate::rays::memory::GameRange;

    use crate::rays::written_down::*;
    use graphics_layer_metal::GpuAddress;

    #[test]
    fn a_compacted_size_is_written_for_the_game_and_for_the_layer_and_the_copy_reads_the_layers() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        let mut asked = Vec::new();
        asked.extend(0xA000u64.to_le_bytes());
        asked.extend(0u64.to_le_bytes());
        memory.put(0x400, asked);
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 2, (1, 0x400));
        let stood = rays.structures().bottom_level_at(0x7000).unwrap().clone();
        let slot = stood.compacted_size.unwrap();
        let written: Vec<GpuAddress> = base
            .ray_commands()
            .iter()
            .filter_map(|command| {
                if let RayCommand::WriteCompactedSize { at, .. } = command {
                    Some(*at)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            written,
            vec![
                rays.pool_of_triangles().offset_by(u64::from(slot.offset)),
                GpuAddress(0x7000_0000_A000)
            ]
        );
        assert!(base.asked_resident.contains(&(
            GameRange {
                address: 0xA000,
                byte_count: 8
            },
            UseOnTheGpu::Written
        )));
        // Before the GPU has written the size the copy is a plain one of the same size.
        rays.copy_called(&mut base, LIST, 0x7100, 0x7000, CopyMode::Compact);
        rays.piece_ends(&mut base);
        assert_eq!(base.made_structures.last().unwrap().1, stood.structure_byte_count);
        assert!(matches!(
            base.ray_commands().last(),
            Some(RayCommand::CopyStructure { compacts: false, .. })
        ));
        // The GPU wrote 700: the copy compacts into a structure of that size, with triangles
        // of its own in the pool.
        base.buffers[0].1[slot.offset as usize..][..8].copy_from_slice(&700u64.to_le_bytes());
        rays.copy_called(&mut base, LIST, 0x7200, 0x7000, CopyMode::Compact);
        rays.piece_ends(&mut base);
        assert_eq!(base.made_structures.last().unwrap().1, 700);
        let copy = rays.structures().bottom_level_at(0x7200).unwrap();
        assert!(
            matches!(base.ray_commands().last(), Some(RayCommand::CopyStructure { source, target, compacts: true }) if *source == stood.structure.handle && *target == copy.structure.handle)
        );
        assert_ne!(copy.triangles, stood.triangles);
        assert_eq!((rays.counts().copies, rays.counts().compactions), (2, 1));
        // A size beyond the structure's own is no size.
        base.buffers[0].1[slot.offset as usize..][..8].copy_from_slice(&u64::MAX.to_le_bytes());
        rays.copy_called(&mut base, LIST, 0x7300, 0x7000, CopyMode::Compact);
        rays.piece_ends(&mut base);
        assert!(matches!(
            base.ray_commands().last(),
            Some(RayCommand::CopyStructure { compacts: false, .. })
        ));
        rays.copy_called(&mut base, LIST, 0x7300, 0x9999, CopyMode::Clone);
        rays.piece_ends(&mut base);
        assert!(rays.structures().at(0x7300).is_none());
        assert_eq!(rays.counts().refused[Refusal::NothingToCopy.index()], 1);
    }

    #[test]
    fn copies_that_belong_together_are_one_piece_and_whatever_comes_next_ends_it() {
        const ANOTHER: ListOfTheGame = ListOfTheGame(0x77);
        let (mut rays, mut base) = started();
        let mut memory = scene();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 2, (0, 0));
        let barriers = |base: &WrittenDown| base.commands.iter().filter(|command| matches!(command, Command::Barrier(_))).count();
        base.commands.clear();
        base.calls_ended.clear();
        rays.copy_called(&mut base, LIST, 0x7100, 0x7000, CopyMode::Clone);
        rays.copy_called(&mut base, LIST, 0x7200, 0x7000, CopyMode::Clone);
        assert_eq!((barriers(&base), base.calls_ended.len()), (2, 0), "one wait in front of both");
        rays.piece_ends(&mut base);
        rays.piece_ends(&mut base);
        assert_eq!((barriers(&base), &base.calls_ended[..]), (4, &[LIST][..]), "ended once");
        // The game's list was closed between two copies.
        rays.copy_called(&mut base, LIST, 0x7300, 0x7000, CopyMode::Clone);
        rays.copy_called(&mut base, ANOTHER, 0x7400, 0x7000, CopyMode::Clone);
        assert_eq!(base.calls_ended, [LIST, LIST]);
        rays.piece_ends(&mut base);
        assert_eq!(base.calls_ended, [LIST, LIST, ANOTHER]);
    }
}
