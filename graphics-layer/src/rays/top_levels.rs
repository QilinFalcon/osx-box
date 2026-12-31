//! A top level built: its instances written to a fresh buffer, built from there, and shown to
//! programs through a buffer that stays where it is.

use super::base::{Base, ListOfTheGame};
use super::builder::Rays;
use super::builder_formats::{BuildOptions, Inputs, instances};
use super::instances::{NamedBottomLevel, TopLevelLayout};
use super::memory::GameMemory;
use super::piece_of_work::PieceOfWork;
use super::refusal::Refusal;
use super::sizes::usage_of_a_top_level;
use super::structures::{Structure, TopLevel};
use graphics_layer_metal::list::{BufferBytes, Command};
use graphics_layer_metal::ray_structures::StructureShape;
use graphics_layer_metal::ray_words::RayCommand;

impl Rays {
    pub(super) fn build_top_level(
        &mut self,
        base: &mut (impl Base + ?Sized),
        memory: &(impl GameMemory + ?Sized),
        list: ListOfTheGame,
        piece: &mut PieceOfWork,
        target: u64,
        inputs: &Inputs,
    ) -> Result<(), Refusal> {
        let instances = instances(memory, inputs)?;
        let layout = TopLevelLayout::holding(inputs.count);
        let usage = usage_of_a_top_level(BuildOptions {
            may_be_updated: false,
            ..inputs.options
        });
        let sizes = self.sizes_of(
            base,
            &StructureShape::Top {
                usage,
                most_instance_count: layout.capacity,
            },
        )?;
        // The top level that stands is built over again where it is, if it is of this size:
        // its header then stays where programs were told it is.
        let standing = self
            .structures
            .top_level_at(target)
            .filter(|standing| standing.layout == layout && standing.usage == usage)
            .copied();
        let top = match standing {
            Some(standing) => standing,
            None => {
                let structure = base.make_structure(sizes.structure_byte_count).ok_or(Refusal::NoMemory)?;
                let Some(shown) = base.make_buffer(layout.shown_byte_count()) else {
                    base.give_back_structure(structure.handle);
                    return Err(Refusal::NoMemory);
                };
                TopLevel {
                    structure,
                    usage,
                    layout,
                    shown,
                    built_of: 0,
                }
            }
        };
        let structures = &self.structures;
        // A program finds a bottom level's triangles by the offset of its copy in the pool.
        let named = |address: u64| {
            let bottom = structures.bottom_level_at(address)?;
            Some(NamedBottomLevel {
                resource_id: bottom.structure.resource_id,
                pool_offset: bottom.triangles.offset,
            })
        };
        let (bytes, named_nothing) = layout.fresh_bytes(
            top.structure.resource_id,
            top.shown.address,
            &instances,
            named,
            self.stand_in_bottom_level.resource_id,
        );
        // The bytes name a bottom level, but not that it was built or refitted since.
        let revisions = instances.iter().map(|instance| structures.bottom_level_at(instance.bottom_level).map_or(0, |bottom| bottom.revision));
        let words = bytes.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word));
        let built_of = folded(words.chain(revisions));
        if standing.is_some_and(|standing| standing.built_of == built_of) {
            self.counts.top_levels_left += 1;
            self.counts.instances_left += instances.len() as u64;
            // Its bytes name the structures that stand now: it is as good as built of them.
            self.a_top_level_is_built(base, target);
            return Ok(());
        }
        let ready = piece
            .scratch(base, list, self.whole_scratch(), sizes.build_scratch_byte_count)
            .and_then(|scratch| {
                let fresh = self.structures.buffer_to_build_from(base, layout.fresh_byte_count());
                Ok((scratch, fresh.ok_or(Refusal::NoMemory)?))
            });
        let (scratch, fresh) = match ready {
            Ok(ready) => ready,
            Err(refusal) => {
                if standing.is_none() {
                    base.give_back_structure(top.structure.handle);
                    base.give_back_buffer(top.shown.handle);
                }
                return Err(refusal);
            }
        };
        fresh.write(0, &bytes);
        super::scene_written_down::a_top_level_is_built(target, &instances, &self.structures, &self.pool.buffer);
        super::solid_count::a_top_level_is_built(memory, &instances, &self.structures);
        self.counts.instances_naming_nothing += u64::from(named_nothing);
        piece.copy(Command::CopyBuffer {
            source: BufferBytes {
                buffer: fresh.handle,
                first_byte: 0,
            },
            target: BufferBytes {
                buffer: top.shown.handle,
                first_byte: 0,
            },
            byte_count: layout.shown_byte_count(),
        });
        piece.build([RayCommand::BuildTopLevel {
            structure: top.structure.handle,
            records: fresh.address.offset_by(layout.records_at()),
            instance_count: fresh.address.offset_by(layout.count_at()),
            most_instance_count: layout.capacity,
            usage,
            scratch,
        }]);
        let after = base.moment();
        self.structures.is_built_from(fresh, after);
        if standing.is_some() {
            self.structures.is_built_of(target, built_of);
        } else {
            let top = TopLevel { built_of, ..top };
            if let Some(stood) = self.structures.name(target, Structure::Top(top)) {
                self.structures.let_go_of(&mut self.pool.ranges, stood, after);
            }
        }
        self.counts.top_levels_built += 1;
        self.counts.instances_built += instances.len() as u64;
        self.a_top_level_is_built(base, target);
        Ok(())
    }
}

fn folded(words: impl Iterator<Item = u64>) -> u64 {
    words.fold(0, |sum, word| (sum ^ word).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::rays::pool::NO_TRIANGLES;
    use crate::rays::written_down::*;

    #[test]
    fn a_top_level_is_shown_through_a_copy_in_its_list_and_stays_where_it_was_shown() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        let bottom = rays.structures().bottom_level_at(0x7000).unwrap().clone();
        build_top(&mut rays, &mut base, &mut memory, 0x8000, &[0x7000, 0x7777]);
        let top = *rays.structures().top_level_at(0x8000).unwrap();
        let shown = rays.shown_at(Some(0x8000)).unwrap();
        assert_eq!(shown.header, top.shown.address);
        let fresh = match base.commands.iter().rev().find_map(|command| {
            if let Command::CopyBuffer {
                source,
                target,
                byte_count,
            } = command
            {
                Some((*source, *target, *byte_count))
            } else {
                None
            }
        }) {
            Some((source, target, byte_count)) => {
                assert_eq!((target.buffer, byte_count), (top.shown.handle, 128 + 8 * 64));
                source.buffer
            }
            None => panic!("no copy"),
        };
        let bytes = base.bytes_of(fresh);
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(u64::from_le_bytes(bytes[0..8].try_into().unwrap()), top.structure.resource_id);
        assert_eq!(
            (word(64), word(128 + 256), word(128 + 260)),
            (2, bottom.triangles.offset, NO_TRIANGLES)
        );
        assert_eq!(rays.counts().instances_naming_nothing, 1);
        assert!(
            base.bytes_of(top.shown.handle).iter().all(|byte| *byte == 0),
            "the CPU never writes what is shown"
        );
        // Built again at the same size: the same structure and the same shown buffer, another
        // one for the records while the GPU may still read the last.
        base.now = 6;
        build_top(&mut rays, &mut base, &mut memory, 0x8000, &[0x7000]);
        assert_eq!(rays.structures().top_level_at(0x8000).unwrap().structure, top.structure);
        assert_eq!(rays.shown_at(Some(0x8000)), Some(shown));
        base.has_run_up_to = 5;
        rays.commits_finished(&mut base);
        assert_eq!(base.given_back_buffers, vec![]);
        let built_from = |base: &WrittenDown| {
            base.commands.iter().rev().find_map(|command| match command {
                Command::CopyBuffer { source, .. } => Some(source.buffer),
                _ => None,
            })
        };
        assert_ne!(built_from(&base), Some(fresh));
        build_top(&mut rays, &mut base, &mut memory, 0x8000, &[0x7000, 0x7000]);
        assert_eq!(built_from(&base), Some(fresh), "nothing reads it any more");
        // A program that traces an address nothing stands at is shown the stand-in.
        assert_ne!(rays.shown_at(Some(0x1234)).unwrap().header, shown.header);
    }

    #[test]
    fn a_top_level_is_built_again_only_if_it_or_what_it_names_has_changed() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        const MAY_BE_UPDATED: u32 = 1;
        const UPDATE: u32 = 0x20;
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, MAY_BE_UPDATED, (0, 0));
        let mut is_built = |base: &mut WrittenDown, bottom_levels: &[u64], options: Option<u32>| {
            if let Some(options) = options {
                build_bottom(&mut rays, base, &mut memory, 0x7000, options, (0, 0));
            }
            let before = rays.counts();
            build_top(&mut rays, base, &mut memory, 0x8000, bottom_levels);
            let is_built = rays.counts().top_levels_built != before.top_levels_built;
            assert_ne!(is_built, rays.counts().top_levels_left != before.top_levels_left);
            is_built
        };
        assert!(is_built(&mut base, &[0x7000, 0x7777], None));
        assert!(!is_built(&mut base, &[0x7000, 0x7777], None));
        assert!(is_built(&mut base, &[0x7000, 0x7777], Some(MAY_BE_UPDATED | UPDATE)), "refitted, the same structure");
        assert!(!is_built(&mut base, &[0x7000, 0x7777], None));
        assert!(is_built(&mut base, &[0x7000, 0x7777], Some(MAY_BE_UPDATED)), "another structure");
        assert!(is_built(&mut base, &[0x7777, 0x7000], None), "another order");
        assert!(is_built(&mut base, &[0x7777], None), "another count");
    }
}
